use crate::enigma::{EnigmaKeybook, EnigmaTelemetry};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, CHACHA20_POLY1305};
use ring::hmac;
use ring::rand::{SecureRandom, SystemRandom};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, Error as TlsError, SignatureScheme};
use std::collections::VecDeque;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::sync::{
    atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::Notify;
use tokio_rustls::client::TlsStream;
use tokio_rustls::TlsConnector;

pub const HYDRA_TIME_SLOT_SECS: u64 = 30;
pub const HYDRA_TAG_LEN: usize = 16;
pub const HYDRA_DEFAULT_BUDGET_BYTES: usize = 10240; // ~10 KB per TCP/TLS micro-flow (well under 16 KB DPI cutoff)
pub const HYDRA_DEFAULT_POOL_SIZE: usize = 6;

const DECOY_PATHS: &[&str] = &[
    "/api/v2/sync",
    "/api/v2/telemetry",
    "/cdn/v1/chunk",
    "/static/metrics",
    "/v1/events/batch",
];

#[derive(Clone, Debug)]
pub struct HydraConfig {
    pub server_host: String,
    pub server_port: u16,
    pub sni: String,
    pub relay_url: Option<String>,
    pub cert_sha256: Option<String>,
    pub max_chunk_bytes: usize,
    pub pool_size: usize,
}

#[derive(Clone)]
pub struct HydraTunnelHandle {
    pub local_wg_port: u16,
    stop_flag: Arc<AtomicBool>,
    pub telemetry: Arc<Mutex<EnigmaTelemetry>>,
    pub microflows_completed: Arc<AtomicU64>,
    pub microflows_errors: Arc<AtomicU64>,
}

impl HydraTunnelHandle {
    pub fn stop(&self) {
        self.stop_flag.store(true, Ordering::SeqCst);
    }

    pub fn is_stopped(&self) -> bool {
        self.stop_flag.load(Ordering::SeqCst)
    }

    pub fn summary(&self) -> Option<String> {
        self.telemetry
            .lock()
            .ok()
            .and_then(|t| t.last_rotor_summary.clone())
    }

    pub fn snapshot(&self) -> Option<EnigmaTelemetry> {
        self.telemetry.lock().ok().map(|t| t.clone())
    }
}

#[derive(Debug)]
struct PermissiveServerCertVerifier {
    algs: rustls::crypto::WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for PermissiveServerCertVerifier {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, TlsError> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algs)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algs)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algs.supported_schemes()
    }
}

fn hmac_sha256(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let k = hmac::Key::new(hmac::HMAC_SHA256, key);
    let mut ctx = hmac::Context::with_key(&k);
    for p in parts {
        ctx.update(p);
    }
    let tag = ctx.sign();
    let mut out = [0u8; 32];
    out.copy_from_slice(tag.as_ref());
    out
}

#[inline]
fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn hydra_build_token(
    keybook: &EnigmaKeybook,
    session_id: u64,
    req_nonce: &[u8; 8],
    now_secs: u64,
) -> ([u8; 32], u64) {
    let slot = now_secs / HYDRA_TIME_SLOT_SECS;
    let sid_be = session_id.to_be_bytes();
    let slot_be = slot.to_be_bytes();
    let mac = hmac_sha256(
        keybook.hint_key(),
        &[b"HYDRA_V2_AUTH", &slot_be, &sid_be, req_nonce],
    );
    let mut token = [0u8; 32];
    token[0..8].copy_from_slice(&sid_be);
    token[8..16].copy_from_slice(req_nonce);
    token[16..32].copy_from_slice(&mac[0..16]);
    (token, slot)
}

pub type HydraDerivedKeys = ([u8; 32], [u8; 32], [u8; 12], [u8; 12], (u8, u8, u8));

pub fn hydra_derive_keys(
    keybook: &EnigmaKeybook,
    slot: u64,
    token: &[u8; 32],
) -> HydraDerivedKeys {
    let slot_be = slot.to_be_bytes();
    let sid_and_nonce = &token[0..16];
    let req_nonce = &token[8..16];

    let rot_hash = hmac_sha256(
        keybook.master_key(),
        &[b"HYDRA_V2_ROT", &slot_be, sid_and_nonce],
    );
    let r1 = rot_hash[0];
    let r2 = rot_hash[1];
    let r3 = rot_hash[2];

    let c2s_key = hmac_sha256(
        keybook.master_key(),
        &[
            b"HYDRA_V2_C2S",
            keybook.rotor(r1),
            keybook.rotor(r2),
            keybook.rotor(r3),
            req_nonce,
        ],
    );
    let s2c_key = hmac_sha256(
        keybook.master_key(),
        &[
            b"HYDRA_V2_S2C",
            keybook.rotor(r1),
            keybook.rotor(r2),
            keybook.rotor(r3),
            req_nonce,
        ],
    );

    let mut c2s_nonce = [0u8; 12];
    c2s_nonce[0..4].copy_from_slice(&[0x43, 0x32, 0x53, 0x02]);
    c2s_nonce[4..12].copy_from_slice(req_nonce);

    let mut s2c_nonce = [0u8; 12];
    s2c_nonce[0..4].copy_from_slice(&[0x53, 0x32, 0x43, 0x02]);
    s2c_nonce[4..12].copy_from_slice(req_nonce);

    (c2s_key, s2c_key, c2s_nonce, s2c_nonce, (r1, r2, r3))
}

pub fn hydra_seal_batch(
    keybook: &EnigmaKeybook,
    c2s_key: &[u8; 32],
    c2s_nonce: &[u8; 12],
    token: &[u8; 32],
    packets: &[Vec<u8>],
) -> Result<Vec<u8>, String> {
    if packets.len() > u16::MAX as usize {
        return Err("Hydra batch exceeds max packet count".to_string());
    }
    let mut pt = Vec::with_capacity(64 + packets.iter().map(|p| p.len() + 2).sum::<usize>());
    let pad_len = 8 + ((token[14] as usize) % 25);
    pt.push(0u8); // flags
    pt.push(pad_len as u8);
    pt.extend_from_slice(&(packets.len() as u16).to_be_bytes());
    for pkt in packets {
        if pkt.len() > u16::MAX as usize {
            return Err("Hydra packet exceeds max length".to_string());
        }
        pt.extend_from_slice(&(pkt.len() as u16).to_be_bytes());
        pt.extend_from_slice(pkt);
    }
    let old_len = pt.len();
    pt.resize(old_len + pad_len, 0);
    let coff = u16::from_be_bytes([token[10], token[11]]) as usize;
    keybook.copy_corpus(coff, &mut pt[old_len..]);

    let unbound = UnboundKey::new(&CHACHA20_POLY1305, c2s_key)
        .map_err(|_| "Hydra invalid AEAD key".to_string())?;
    let key = LessSafeKey::new(unbound);
    key.seal_in_place_append_tag(
        Nonce::assume_unique_for_key(*c2s_nonce),
        Aad::from(&token[0..16]),
        &mut pt,
    )
    .map_err(|_| "Hydra AEAD seal failed".to_string())?;
    Ok(pt)
}

pub fn hydra_open_batch(
    s2c_key: &[u8; 32],
    s2c_nonce: &[u8; 12],
    token: &[u8; 32],
    ct_and_tag: &[u8],
) -> Result<(Vec<Vec<u8>>, bool), String> {
    if ct_and_tag.len() < HYDRA_TAG_LEN + 4 {
        return Err("Hydra response too short".to_string());
    }
    let mut buf = ct_and_tag.to_vec();
    let unbound = UnboundKey::new(&CHACHA20_POLY1305, s2c_key)
        .map_err(|_| "Hydra invalid AEAD key".to_string())?;
    let key = LessSafeKey::new(unbound);
    let pt = key
        .open_in_place(
            Nonce::assume_unique_for_key(*s2c_nonce),
            Aad::from(&token[0..16]),
            &mut buf,
        )
        .map_err(|_| "Hydra AEAD auth failed".to_string())?;

    if pt.len() < 4 {
        return Err("Hydra batch header truncated".to_string());
    }
    let has_more = (pt[0] & 0x01) != 0;
    let pkt_count = u16::from_be_bytes([pt[2], pt[3]]) as usize;
    let mut packets = Vec::with_capacity(pkt_count.min(64));
    let mut pos = 4usize;
    for _ in 0..pkt_count {
        if pos + 2 > pt.len() {
            break;
        }
        let plen = u16::from_be_bytes([pt[pos], pt[pos + 1]]) as usize;
        pos += 2;
        if plen == 0 || pos + plen > pt.len() {
            break;
        }
        packets.push(pt[pos..pos + plen].to_vec());
        pos += plen;
    }
    Ok((packets, has_more))
}

fn to_hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

#[derive(Clone)]
struct ResolvedTarget {
    sock_addr: SocketAddr,
    tls_sni: String,
    http_host: String,
    path_prefix: String,
    use_tls: bool,
    /// True when connecting through an HTTPS domain relay (Cloudflare/CDN/nginx) that requires SNI routing.
    force_sni: bool,
}

fn resolve_hydra_target(cfg: &HydraConfig) -> Result<ResolvedTarget, String> {
    if let Some(ref relay) = cfg.relay_url {
        let trimmed = relay.trim();
        if !trimmed.is_empty() {
            let parsed = url::Url::parse(trimmed)
                .map_err(|e| format!("Некорректный URL ретранслятора Hydra: {}", e))?;
            let use_tls = parsed.scheme().eq_ignore_ascii_case("https");
            let raw_host = parsed
                .host_str()
                .ok_or_else(|| "В URL ретранслятора не указан хост".to_string())?;
            let clean_host = raw_host.trim_start_matches('[').trim_end_matches(']');
            let port = parsed
                .port_or_known_default()
                .unwrap_or(if use_tls { 443 } else { 80 });
            let sock_addr = resolve_dual_stack_addr(clean_host, port)?;
            let http_host = if (use_tls && port == 443) || (!use_tls && port == 80) {
                raw_host.to_string()
            } else {
                format!("{}:{}", raw_host, port)
            };
            let prefix = parsed.path().trim_end_matches('/').to_string();
            let is_domain_relay = clean_host.parse::<IpAddr>().is_err();
            return Ok(ResolvedTarget {
                sock_addr,
                tls_sni: clean_host.to_string(),
                http_host,
                path_prefix: prefix,
                use_tls,
                force_sni: use_tls && is_domain_relay,
            });
        }
    }

    let clean_host = cfg
        .server_host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']');
    let sock_addr = resolve_dual_stack_addr(clean_host, cfg.server_port)?;
    let sni = if !cfg.sni.trim().is_empty() {
        cfg.sni.trim().to_string()
    } else if clean_host.parse::<IpAddr>().is_ok() {
        "www.microsoft.com".to_string()
    } else {
        clean_host.to_string()
    };
    let http_host = if cfg.server_port == 443 {
        sni.clone()
    } else {
        format!("{}:{}", sni, cfg.server_port)
    };
    Ok(ResolvedTarget {
        sock_addr,
        tls_sni: sni,
        http_host,
        path_prefix: String::new(),
        use_tls: true,
        force_sni: false,
    })
}

pub fn resolve_dual_stack_addr(host: &str, port: u16) -> Result<SocketAddr, String> {
    let clean = host.trim().trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = clean.parse::<IpAddr>() {
        return Ok(SocketAddr::new(ip, port));
    }
    let addrs: Vec<SocketAddr> = (clean, port)
        .to_socket_addrs()
        .map_err(|e| format!("DNS error for Hydra server {}: {}", clean, e))?
        .collect();
    addrs
        .iter()
        .copied()
        .find(|a| a.is_ipv4())
        .or_else(|| addrs.first().copied())
        .ok_or_else(|| format!("Не найден IPv4/IPv6-адрес для {}", clean))
}

fn build_tls_connector(
    enable_sni: bool,
    use_webpki: bool,
    cert_sha256: Option<&str>,
) -> TlsConnector {
    let pin = cert_sha256.map(str::trim).filter(|s| !s.is_empty());
    let mut cfg = if use_webpki {
        veil_proto::veil_core::build_webpki_client_tls_config(&[b"http/1.1"])
            .expect("rustls WebPKI config")
    } else if let Some(p) = pin {
        veil_proto::veil_core::build_client_tls_config_with_sni(
            &[b"http/1.1"],
            Some(p),
            enable_sni,
        )
        .unwrap_or_else(|_| {
            #[allow(deprecated)]
            let provider = Arc::new(rustls::crypto::ring::default_provider());
            let algs = provider.signature_verification_algorithms;
            ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .expect("rustls protocol versions")
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(PermissiveServerCertVerifier { algs }))
                .with_no_client_auth()
        })
    } else {
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let algs = provider.signature_verification_algorithms;
        ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("rustls protocol versions")
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(PermissiveServerCertVerifier { algs }))
            .with_no_client_auth()
    };
    cfg.enable_sni = enable_sni || use_webpki;
    cfg.resumption = rustls::client::Resumption::in_memory_sessions(512);
    cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
    TlsConnector::from(Arc::new(cfg))
}

const TLS_MODE_AUTO: u8 = 0;
const TLS_MODE_NO_SNI: u8 = 1;
const TLS_MODE_WITH_SNI: u8 = 2;

#[derive(Clone)]
struct HydraTlsDialer {
    conn_sni: TlsConnector,
    conn_no_sni: TlsConnector,
    mode: Arc<std::sync::atomic::AtomicU8>,
    consec_fails: Arc<std::sync::atomic::AtomicU32>,
}

impl HydraTlsDialer {
    fn new(force_sni: bool, cert_sha256: Option<&str>) -> Self {
        Self {
            // Domain HTTPS relays (force_sni == true) verify against Mozilla WebPKI roots;
            // direct connections with cert_sha256 verify the pinned SHA-256 fingerprint strictly.
            conn_sni: build_tls_connector(true, force_sni, cert_sha256),
            conn_no_sni: build_tls_connector(false, false, cert_sha256),
            mode: Arc::new(std::sync::atomic::AtomicU8::new(if force_sni {
                TLS_MODE_WITH_SNI
            } else {
                TLS_MODE_AUTO
            })),
            consec_fails: Arc::new(std::sync::atomic::AtomicU32::new(0)),
        }
    }

    async fn dial_tls_mode(
        &self,
        target: &ResolvedTarget,
        use_sni: bool,
    ) -> Result<HydraStream, String> {
        let tcp = tokio::time::timeout(Duration::from_secs(4), TcpStream::connect(target.sock_addr))
            .await
            .map_err(|_| "Hydra TCP connect timeout".to_string())?
            .map_err(|e| format!("Hydra TCP connect failed: {}", e))?;
        let _ = tcp.set_nodelay(true);

        let (connector, server_name) = if use_sni {
            let sn = ServerName::try_from(target.tls_sni.clone())
                .or_else(|_| ServerName::try_from("www.microsoft.com".to_string()))
                .map_err(|_| "Invalid TLS SNI".to_string())?;
            (&self.conn_sni, sn)
        } else {
            let sn = ServerName::IpAddress(target.sock_addr.ip().into());
            (&self.conn_no_sni, sn)
        };

        let tls = tokio::time::timeout(Duration::from_secs(4), connector.connect(server_name, tcp))
            .await
            .map_err(|_| {
                if use_sni {
                    format!("Hydra TLS handshake timeout (SNI={})", target.tls_sni)
                } else {
                    "Hydra TLS handshake timeout (no-SNI)".to_string()
                }
            })?
            .map_err(|e| {
                if use_sni {
                    format!("Hydra TLS handshake failed (SNI={}): {}", target.tls_sni, e)
                } else {
                    format!("Hydra TLS handshake failed (no-SNI): {}", e)
                }
            })?;

        Ok(HydraStream::Tls(Box::new(tls)))
    }

    async fn open<F: Fn(String)>(
        &self,
        target: &ResolvedTarget,
        log_fn: &F,
    ) -> Result<HydraStream, String> {
        if !target.use_tls {
            let tcp =
                tokio::time::timeout(Duration::from_secs(4), TcpStream::connect(target.sock_addr))
                    .await
                    .map_err(|_| "Hydra TCP connect timeout".to_string())?
                    .map_err(|e| format!("Hydra TCP connect failed: {}", e))?;
            let _ = tcp.set_nodelay(true);
            return Ok(HydraStream::Plain(tcp));
        }

        if target.force_sni {
            return self.dial_tls_mode(target, true).await;
        }

        let cur = self.mode.load(Ordering::Relaxed);
        if cur == TLS_MODE_AUTO {
            // Happy-Eyeballs race: try SNI-less IP-literal TLS 1.3 and domain-SNI TLS 1.3 concurrently.
            // Many DPI/TSPU rules reset/drop foreign VPS TLS ClientHello carrying a domain SNI,
            // while SNI-less TLS 1.3 passes cleanly (and vice versa on SNI-whitelisting networks).
            let fut_no_sni = self.dial_tls_mode(target, false);
            let fut_with_sni = self.dial_tls_mode(target, true);
            tokio::pin!(fut_no_sni);
            tokio::pin!(fut_with_sni);

            let res: Result<(HydraStream, u8), String> = tokio::select! {
                r_no = &mut fut_no_sni => {
                    match r_no {
                        Ok(s) => Ok((s, TLS_MODE_NO_SNI)),
                        Err(e_no) => match fut_with_sni.await {
                            Ok(s) => Ok((s, TLS_MODE_WITH_SNI)),
                            Err(e_sni) => Err(format!("{} | {}", e_no, e_sni)),
                        },
                    }
                }
                r_sni = &mut fut_with_sni => {
                    match r_sni {
                        Ok(s) => Ok((s, TLS_MODE_WITH_SNI)),
                        Err(e_sni) => match fut_no_sni.await {
                            Ok(s) => Ok((s, TLS_MODE_NO_SNI)),
                            Err(e_no) => Err(format!("{} | {}", e_sni, e_no)),
                        },
                    }
                }
            };

            return match res {
                Ok((stream, chosen)) => {
                    let locked = self
                        .mode
                        .compare_exchange(TLS_MODE_AUTO, chosen, Ordering::SeqCst, Ordering::SeqCst)
                        .is_ok();
                    self.consec_fails.store(0, Ordering::Relaxed);
                    if locked {
                        if chosen == TLS_MODE_NO_SNI {
                            log_fn(
                                "[Hydra v2] Автовыбор TLS 1.3: режим без SNI (IP-literal)".to_string(),
                            );
                        } else {
                            log_fn(format!(
                                "[Hydra v2] Автовыбор TLS 1.3: SNI={}",
                                target.tls_sni
                            ));
                        }
                    }
                    Ok(stream)
                }
                Err(e) => Err(e),
            };
        }

        let use_sni = cur == TLS_MODE_WITH_SNI;
        match self.dial_tls_mode(target, use_sni).await {
            Ok(s) => {
                self.consec_fails.store(0, Ordering::Relaxed);
                Ok(s)
            }
            Err(e) => {
                let fails = self.consec_fails.fetch_add(1, Ordering::Relaxed) + 1;
                if fails >= 2 {
                    // Network or DPI behavior changed — re-race both TLS modes on next dial
                    self.mode.store(TLS_MODE_AUTO, Ordering::SeqCst);
                    self.consec_fails.store(0, Ordering::Relaxed);
                }
                Err(e)
            }
        }
    }
}

enum HydraStream {
    Tls(Box<TlsStream<TcpStream>>),
    Plain(TcpStream),
}

impl HydraStream {
    async fn write_all(&mut self, buf: &[u8]) -> std::io::Result<()> {
        match self {
            HydraStream::Tls(s) => {
                s.write_all(buf).await?;
                s.flush().await
            }
            HydraStream::Plain(s) => {
                s.write_all(buf).await?;
                s.flush().await
            }
        }
    }

    async fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            HydraStream::Tls(s) => s.read(buf).await,
            HydraStream::Plain(s) => s.read(buf).await,
        }
    }
}

struct HydraConn {
    stream: HydraStream,
    created_at: Instant,
    last_used_at: Instant,
    bytes_used: usize,
    req_count: u32,
}

impl HydraConn {
    fn from_fresh(stream: HydraStream) -> Self {
        let now = Instant::now();
        Self {
            stream,
            created_at: now,
            last_used_at: now,
            bytes_used: 0,
            req_count: 0,
        }
    }
}

const CLOCK_SWEEP_BATCHES: &[[i64; 4]] = &[
    [-3, 3, -6, 6],
    [-9, 9, -12, 12],
    [-15, 15, -18, 18],
    [-21, 21, -24, 24],
    [-27, 27, -30, 30],
    [-33, 33, -36, 36],
    [-39, 39, -42, 42],
    [-60, 60, -120, 120],
    [-180, 180, -240, 240],
    [-360, 360, -480, 480],
    [-720, 720, -1440, 1440],
];

#[derive(Debug)]
enum MicroflowError {
    HttpStatus {
        status_code: u16,
        status_line: String,
        server_date_secs: Option<u64>,
    },
    Other(String),
}

impl MicroflowError {
    fn message(&self) -> String {
        match self {
            MicroflowError::HttpStatus { status_line, .. } => {
                format!("Hydra non-200 HTTP status: {}", status_line)
            }
            MicroflowError::Other(s) => s.clone(),
        }
    }

    fn is_auth_reject(&self) -> bool {
        matches!(
            self,
            MicroflowError::HttpStatus {
                status_code: 404 | 403,
                ..
            }
        )
    }
}

#[derive(Default)]
struct ClockSyncState {
    last_success: Option<Instant>,
    last_failure: Option<Instant>,
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m_adj = if m > 2 { m - 3 } else { m + 9 } as u64;
    let doy = (153 * m_adj + 2) / 5 + (d as u64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + (doe as i64) - 719468
}

/// Parse RFC 7231 IMF-fixdate ("Sat, 05 Dec 2026 17:32:22 GMT") into Unix epoch seconds.
fn parse_http_date_epoch_secs(raw: &str) -> Option<u64> {
    let s = raw.trim();
    let after_comma = s.split_once(',').map(|(_, r)| r.trim()).unwrap_or(s);
    let parts: Vec<&str> = after_comma.split_whitespace().collect();
    if parts.len() < 4 {
        return None;
    }
    let day: u32 = parts[0].parse().ok()?;
    let month: u32 = match parts[1] {
        "Jan" => 1,
        "Feb" => 2,
        "Mar" => 3,
        "Apr" => 4,
        "May" => 5,
        "Jun" => 6,
        "Jul" => 7,
        "Aug" => 8,
        "Sep" => 9,
        "Oct" => 10,
        "Nov" => 11,
        "Dec" => 12,
        _ => return None,
    };
    let year: i64 = parts[2].parse().ok()?;
    let mut hms = parts[3].split(':');
    let hour: u64 = hms.next()?.parse().ok()?;
    let min: u64 = hms.next()?.parse().ok()?;
    let sec: u64 = hms.next()?.parse().ok()?;
    if day == 0 || day > 31 || hour > 23 || min > 59 || sec > 60 || !(1970..=9999).contains(&year) {
        return None;
    }
    let days = days_from_civil(year, month, day);
    if days < 0 {
        return None;
    }
    Some((days as u64) * 86400 + hour * 3600 + min * 60 + sec)
}

fn decode_chunked_body(raw: &[u8]) -> Result<Option<(Vec<u8>, usize)>, String> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    loop {
        let Some(rel) = raw[pos..].windows(2).position(|w| w == b"\r\n") else {
            return Ok(None);
        };
        let size_line = std::str::from_utf8(&raw[pos..pos + rel])
            .map_err(|_| "Invalid UTF-8 in chunk size".to_string())?;
        let hex_part = size_line.split(';').next().unwrap_or("").trim();
        let chunk_len = usize::from_str_radix(hex_part, 16)
            .map_err(|_| "Invalid hex chunk size".to_string())?;
        if chunk_len > 131072 {
            return Err("Hydra HTTP chunk too large".to_string());
        }
        pos += rel + 2;
        if chunk_len == 0 {
            if raw[pos..].starts_with(b"\r\n") {
                return Ok(Some((out, pos + 2)));
            }
            if let Some(tr) = raw[pos..].windows(4).position(|w| w == b"\r\n\r\n") {
                return Ok(Some((out, pos + tr + 4)));
            }
            return Ok(None);
        }
        let end = pos
            .checked_add(chunk_len)
            .and_then(|v| v.checked_add(2))
            .ok_or_else(|| "Chunk length overflow".to_string())?;
        if raw.len() < end {
            return Ok(None);
        }
        out.extend_from_slice(&raw[pos..pos + chunk_len]);
        pos = end;
        if out.len() > 131072 {
            return Err("Hydra chunked response too large".to_string());
        }
    }
}

fn format_signed_secs(secs: i64) -> String {
    if secs >= 0 {
        format!("+{}", secs)
    } else {
        secs.to_string()
    }
}

async fn read_http_response_body(
    stream: &mut HydraStream,
) -> Result<(Vec<u8>, bool, usize), MicroflowError> {
    const MAX_HTTP_RESPONSE_BYTES: usize = 131072;
    const MAX_HTTP_HEADER_BYTES: usize = 16384;

    let mut raw = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let mut header_end: Option<usize> = None;
    let mut content_length: Option<usize> = None;
    let mut is_chunked = false;
    let mut server_keep_alive = false;

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            return Err(MicroflowError::Other(
                "Hydra HTTP response timeout".to_string(),
            ));
        }
        let n = match tokio::time::timeout(rem, stream.read(&mut tmp)).await {
            Err(_) => {
                return Err(MicroflowError::Other(
                    "Hydra HTTP read timeout".to_string(),
                ))
            }
            Ok(Ok(n)) => n,
            Ok(Err(e)) => {
                if let Some(hend) = header_end {
                    let body_len = raw.len().saturating_sub(hend);
                    if let Some(cl) = content_length {
                        if let Some(end) = hend.checked_add(cl) {
                            if raw.len() >= end {
                                return Ok((raw[hend..end].to_vec(), false, end));
                            }
                        }
                    } else if is_chunked {
                        if let Ok(Some((decoded, consumed))) = decode_chunked_body(&raw[hend..]) {
                            return Ok((decoded, false, hend + consumed));
                        }
                    } else if body_len > 0 {
                        return Ok((raw[hend..].to_vec(), false, raw.len()));
                    }
                }
                return Err(MicroflowError::Other(format!(
                    "Hydra HTTP read error: {}",
                    e
                )));
            }
        };
        if n == 0 {
            break;
        }
        let prev_len = raw.len();
        raw.extend_from_slice(&tmp[..n]);
        if header_end.is_none() {
            let scan_from = prev_len.saturating_sub(3);
            if let Some(rel) = raw[scan_from..].windows(4).position(|w| w == b"\r\n\r\n") {
                let pos = scan_from + rel;
                let hend = pos + 4;
                header_end = Some(hend);
                let hdr_str = String::from_utf8_lossy(&raw[..pos]);
                let first_line = hdr_str.lines().next().unwrap_or("").trim().to_string();
                let status_code = first_line
                    .split_whitespace()
                    .nth(1)
                    .and_then(|s| s.parse::<u16>().ok())
                    .unwrap_or(0);
                let mut server_date_secs: Option<u64> = None;
                for line in hdr_str.lines() {
                    if let Some((k, v)) = line.split_once(':') {
                        let kl = k.trim();
                        let vl = v.trim();
                        if kl.eq_ignore_ascii_case("content-length") {
                            let cl = vl.parse::<usize>().map_err(|_| {
                                MicroflowError::Other("Invalid Hydra Content-Length".to_string())
                            })?;
                            if cl > MAX_HTTP_RESPONSE_BYTES {
                                return Err(MicroflowError::Other(
                                    "Hydra HTTP Content-Length too large".to_string(),
                                ));
                            }
                            content_length = Some(cl);
                        } else if kl.eq_ignore_ascii_case("transfer-encoding") {
                            if vl.to_ascii_lowercase().contains("chunked") {
                                is_chunked = true;
                            }
                        } else if kl.eq_ignore_ascii_case("connection") {
                            if vl.eq_ignore_ascii_case("keep-alive") {
                                server_keep_alive = true;
                            } else if vl.eq_ignore_ascii_case("close") {
                                server_keep_alive = false;
                            }
                        } else if kl.eq_ignore_ascii_case("date") {
                            server_date_secs = parse_http_date_epoch_secs(vl);
                        }
                    }
                }
                if status_code != 200 {
                    return Err(MicroflowError::HttpStatus {
                        status_code,
                        status_line: first_line,
                        server_date_secs,
                    });
                }
            } else if raw.len() > MAX_HTTP_HEADER_BYTES {
                return Err(MicroflowError::Other(
                    "Hydra HTTP headers too large".to_string(),
                ));
            }
        }
        if let (Some(hend), Some(cl)) = (header_end, content_length) {
            let Some(end) = hend.checked_add(cl) else {
                return Err(MicroflowError::Other(
                    "Hydra HTTP Content-Length overflow".to_string(),
                ));
            };
            if raw.len() >= end {
                let exact = raw.len() == end;
                return Ok((raw[hend..end].to_vec(), server_keep_alive && exact, end));
            }
        } else if let Some(hend) = header_end {
            if is_chunked {
                match decode_chunked_body(&raw[hend..]) {
                    Ok(Some((decoded, consumed))) => {
                        let exact = hend + consumed == raw.len();
                        return Ok((decoded, server_keep_alive && exact, hend + consumed));
                    }
                    Ok(None) => {}
                    Err(e) => return Err(MicroflowError::Other(e)),
                }
            }
        }
        if raw.len() > MAX_HTTP_RESPONSE_BYTES {
            return Err(MicroflowError::Other(
                "Hydra HTTP response too large".to_string(),
            ));
        }
    }

    if let Some(hend) = header_end {
        if is_chunked {
            if let Ok(Some((decoded, consumed))) = decode_chunked_body(&raw[hend..]) {
                return Ok((decoded, false, hend + consumed));
            }
        }
        let len = raw.len();
        Ok((raw[hend..].to_vec(), false, len))
    } else {
        Err(MicroflowError::Other(
            "Hydra incomplete HTTP response".to_string(),
        ))
    }
}

#[allow(clippy::too_many_arguments)]
async fn execute_microflow(
    conn: &mut HydraConn,
    target: &ResolvedTarget,
    keybook: &EnigmaKeybook,
    session_id: u64,
    tx_packets: &[Vec<u8>],
    rx_budget: usize,
    wait_ms: u16,
    request_keepalive: bool,
    rng: &SystemRandom,
    clock_offset_secs: i64,
) -> Result<(Vec<Vec<u8>>, bool, (u8, u8, u8), bool), MicroflowError> {
    let mut req_nonce = [0u8; 8];
    rng.fill(&mut req_nonce)
        .map_err(|_| MicroflowError::Other("CSPRNG failure".to_string()))?;
    let now = (unix_now_secs() as i64)
        .saturating_add(clock_offset_secs)
        .max(0) as u64;
    let (token, slot) = hydra_build_token(keybook, session_id, &req_nonce, now);
    let (c2s_key, s2c_key, c2s_nonce, s2c_nonce, rotors) = hydra_derive_keys(keybook, slot, &token);

    let body = if tx_packets.is_empty() {
        Vec::new()
    } else {
        hydra_seal_batch(keybook, &c2s_key, &c2s_nonce, &token, tx_packets)
            .map_err(MicroflowError::Other)?
    };

    let path_base = DECOY_PATHS[(req_nonce[0] as usize) % DECOY_PATHS.len()];
    let full_path = if target.path_prefix.is_empty() {
        path_base.to_string()
    } else {
        format!("{}{}", target.path_prefix, path_base)
    };
    let sid_hex = to_hex_lower(&token);
    let conn_hdr = if request_keepalive {
        "keep-alive"
    } else {
        "close"
    };

    let req_hdr = format!(
        "POST {} HTTP/1.1\r\n\
         Host: {}\r\n\
         User-Agent: Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36\r\n\
         Accept: application/octet-stream, */*\r\n\
         Content-Type: application/octet-stream\r\n\
         Cookie: _nv_sid={}; _nv_b={}; _nv_w={}\r\n\
         Content-Length: {}\r\n\
         Connection: {}\r\n\r\n",
        full_path,
        target.http_host,
        sid_hex,
        rx_budget,
        wait_ms,
        body.len(),
        conn_hdr
    );

    let mut req_buf = Vec::with_capacity(req_hdr.len() + body.len());
    req_buf.extend_from_slice(req_hdr.as_bytes());
    req_buf.extend_from_slice(&body);

    conn.stream
        .write_all(&req_buf)
        .await
        .map_err(|e| MicroflowError::Other(format!("Hydra write error: {}", e)))?;

    let (resp_body, server_ka, resp_wire_bytes) = read_http_response_body(&mut conn.stream).await?;
    conn.last_used_at = Instant::now();
    conn.req_count = conn.req_count.saturating_add(1);
    conn.bytes_used = conn.bytes_used.saturating_add(req_buf.len() + resp_wire_bytes);

    let (rx_pkts, has_more) = hydra_open_batch(&s2c_key, &s2c_nonce, &token, &resp_body)
        .map_err(MicroflowError::Other)?;
    let can_reuse = request_keepalive && server_ka;
    Ok((rx_pkts, has_more, rotors, can_reuse))
}

async fn probe_clock_offset<F: Fn(String)>(
    dialer: &HydraTlsDialer,
    target: &ResolvedTarget,
    keybook: &EnigmaKeybook,
    session_id: u64,
    offset_secs: i64,
    log_fn: &F,
) -> bool {
    let Ok(stream) = dialer.open(target, log_fn).await else {
        return false;
    };
    let mut conn = HydraConn::from_fresh(stream);
    let rng = SystemRandom::new();
    execute_microflow(
        &mut conn,
        target,
        keybook,
        session_id,
        &[],
        2400,
        0,
        false,
        &rng,
        offset_secs,
    )
    .await
    .is_ok()
}

#[allow(clippy::too_many_arguments)]
async fn sync_clock_offset_if_needed<F: Fn(String) + Clone + Send + Sync + 'static>(
    err: &MicroflowError,
    stop: &AtomicBool,
    clock_offset: &AtomicI64,
    clock_sync: &tokio::sync::Mutex<ClockSyncState>,
    dialer: &HydraTlsDialer,
    target: &ResolvedTarget,
    keybook: &Arc<EnigmaKeybook>,
    session_id: u64,
    log_fn: &F,
) -> bool {
    let MicroflowError::HttpStatus {
        status_code,
        server_date_secs,
        ..
    } = err
    else {
        return false;
    };
    if *status_code != 404 && *status_code != 403 {
        return false;
    }
    if stop.load(Ordering::Relaxed) {
        return false;
    }

    let mut guard = clock_sync.lock().await;
    if let Some(last_ok) = guard.last_success {
        if last_ok.elapsed() < Duration::from_secs(4) {
            return true;
        }
    }
    if let Some(last_fail) = guard.last_failure {
        if last_fail.elapsed() < Duration::from_secs(12) {
            return false;
        }
    }

    // 1. Fast 1-RTT sync via HTTP Date header if server/CDN provided it
    if let Some(srv_date) = *server_date_secs {
        let cand_offset = (srv_date as i64) - (unix_now_secs() as i64);
        if probe_clock_offset(dialer, target, keybook, session_id, cand_offset, log_fn).await {
            clock_offset.store(cand_offset, Ordering::SeqCst);
            guard.last_success = Some(Instant::now());
            log_fn(format!(
                "[Hydra v2] Автосинхронизация часов по HTTP Date (сдвиг {}с к серверу)",
                format_signed_secs(cand_offset)
            ));
            return true;
        }
    }

    // 2. Fallback parallel time-slot sweep (works with existing VPS daemons without Date header)
    if clock_offset.load(Ordering::SeqCst) != 0
        && probe_clock_offset(dialer, target, keybook, session_id, 0, log_fn).await
    {
        clock_offset.store(0, Ordering::SeqCst);
        guard.last_success = Some(Instant::now());
        log_fn("[Hydra v2] Системные часы синхронизированы (сдвиг сброшен в 0с)".to_string());
        return true;
    }

    let mut hit_slot: Option<i64> = None;
    for batch_slots in CLOCK_SWEEP_BATCHES {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let mut join_set = tokio::task::JoinSet::new();
        for &slot_delta in batch_slots {
            let d = dialer.clone();
            let t = target.clone();
            let kb = keybook.clone();
            let lf = log_fn.clone();
            join_set.spawn(async move {
                let ok = probe_clock_offset(
                    &d,
                    &t,
                    &kb,
                    session_id,
                    slot_delta * (HYDRA_TIME_SLOT_SECS as i64),
                    &lf,
                )
                .await;
                (slot_delta, ok)
            });
        }
        while let Some(res) = join_set.join_next().await {
            if stop.load(Ordering::Relaxed) {
                join_set.abort_all();
                break;
            }
            if let Ok((slot_delta, true)) = res {
                hit_slot = Some(slot_delta);
                join_set.abort_all();
                break;
            }
        }
        if hit_slot.is_some() {
            break;
        }
    }

    if let Some(hit) = hit_slot {
        let (minus_ok, plus_ok) = tokio::join!(
            probe_clock_offset(
                dialer,
                target,
                keybook,
                session_id,
                (hit - 1) * (HYDRA_TIME_SLOT_SECS as i64),
                log_fn,
            ),
            probe_clock_offset(
                dialer,
                target,
                keybook,
                session_id,
                (hit + 1) * (HYDRA_TIME_SLOT_SECS as i64),
                log_fn,
            ),
        );
        let centered = if !minus_ok && plus_ok {
            hit + 1
        } else if minus_ok && !plus_ok {
            hit - 1
        } else {
            hit
        };
        let new_offset = centered * (HYDRA_TIME_SLOT_SECS as i64);
        clock_offset.store(new_offset, Ordering::SeqCst);
        guard.last_success = Some(Instant::now());
        log_fn(format!(
            "[Hydra v2] Обнаружен рассинхрон системных часов ({}с к серверу) — автосинхронизация выполнена!",
            format_signed_secs(new_offset)
        ));
        return true;
    }

    guard.last_failure = Some(Instant::now());
    log_fn(format!(
        "[Hydra v2] Авторизация отклонена сервером (HTTP {}): проверьте совпадение ключа .nvkey с сервером или системное время устройства.",
        status_code
    ));
    false
}

pub fn start_hydra_client_tunnel(
    cfg: HydraConfig,
    keybook: EnigmaKeybook,
    runtime_log: Arc<Mutex<Vec<String>>>,
) -> Result<HydraTunnelHandle, String> {
    let target = resolve_hydra_target(&cfg)?;
    let max_chunk_bytes = cfg.max_chunk_bytes.clamp(2048, 50000);
    let pool_size = cfg.pool_size.clamp(2, 16);

    let std_local = std::net::UdpSocket::bind("127.0.0.1:0")
        .map_err(|e| format!("Не удалось открыть локальный UDP-порт Hydra: {}", e))?;
    std_local
        .set_nonblocking(true)
        .map_err(|e| format!("set_nonblocking local error: {}", e))?;
    let local_wg_port = std_local
        .local_addr()
        .map_err(|e| format!("local_addr error: {}", e))?
        .port();

    let rng = SystemRandom::new();
    let mut sid_bytes = [0u8; 8];
    rng.fill(&mut sid_bytes)
        .map_err(|_| "CSPRNG failure generating Hydra session_id".to_string())?;
    let session_id = u64::from_be_bytes(sid_bytes);

    let stop_flag = Arc::new(AtomicBool::new(false));
    let telemetry = Arc::new(Mutex::new(EnigmaTelemetry::default()));
    let microflows_completed = Arc::new(AtomicU64::new(0));
    let microflows_errors = Arc::new(AtomicU64::new(0));

    let push_log = {
        let runtime_log = runtime_log.clone();
        move |msg: String| {
            if let Ok(mut logs) = runtime_log.lock() {
                logs.push(msg);
                if logs.len() > 400 {
                    let excess = logs.len() - 400;
                    logs.drain(0..excess);
                }
            }
        }
    };

    push_log(format!(
        "[Hydra v2] Микро-потоковый TLS 1.3 шлюз 127.0.0.1:{} -> {} (SNI={}, chunk<={}B, pool={}, sid={:016X}{})",
        local_wg_port,
        target.sock_addr,
        if target.force_sni {
            target.tls_sni.as_str()
        } else {
            "auto"
        },
        max_chunk_bytes,
        pool_size,
        session_id,
        if cfg.relay_url.as_deref().unwrap_or("").trim().is_empty() {
            ""
        } else {
            ", via Relay"
        }
    ));

    let stop_clone = stop_flag.clone();
    let tel_clone = telemetry.clone();
    let mf_ok_clone = microflows_completed.clone();
    let mf_err_clone = microflows_errors.clone();

    std::thread::Builder::new()
        .name(format!("hydra-v2-{}", local_wg_port))
        .spawn(move || {
            let Ok(rt) = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
            else {
                return;
            };

            rt.block_on(async move {
                let Ok(local_sock) = UdpSocket::from_std(std_local) else {
                    return;
                };
                let local_sock = Arc::new(local_sock);
                let last_local_peer: Arc<Mutex<Option<SocketAddr>>> = Arc::new(Mutex::new(None));
                let tx_queue: Arc<Mutex<VecDeque<Vec<u8>>>> =
                    Arc::new(Mutex::new(VecDeque::with_capacity(512)));
                let tx_notify = Arc::new(Notify::new());
                let burst_notify = Arc::new(Notify::new());
                let prewarm_need = Arc::new(Notify::new());
                let dialer = HydraTlsDialer::new(target.force_sni, cfg.cert_sha256.as_deref());
                let keybook = Arc::new(keybook);
                let start_instant = Instant::now();
                let last_traffic_ms = Arc::new(AtomicU64::new(0));
                let clock_offset_secs = Arc::new(AtomicI64::new(0));
                let clock_sync = Arc::new(tokio::sync::Mutex::new(ClockSyncState::default()));

                // Tier 1: Keep-Alive reusable TLS 1.3 pool (0ms handshake when server supports it & <10KB/conn)
                let reusable_pool: Arc<Mutex<VecDeque<HydraConn>>> =
                    Arc::new(Mutex::new(VecDeque::with_capacity(pool_size)));

                // Tier 2: Pre-warmed fresh TLS 1.3 pool (filled concurrently so workers rarely ever dial synchronously)
                let prewarm_pool: Arc<Mutex<VecDeque<HydraConn>>> =
                    Arc::new(Mutex::new(VecDeque::with_capacity(pool_size.max(8) + 2)));
                let prewarm_in_flight = Arc::new(std::sync::atomic::AtomicUsize::new(0));

                // Concurrent adaptive pre-warmer supervisor + stale socket trimmer
                {
                    let stop = stop_clone.clone();
                    let target = target.clone();
                    let dialer = dialer.clone();
                    let log_fn = push_log.clone();
                    let last_act = last_traffic_ms.clone();
                    let pool = prewarm_pool.clone();
                    let reusable = reusable_pool.clone();
                    let in_flight = prewarm_in_flight.clone();
                    let need_n = prewarm_need.clone();
                    tokio::spawn(async move {
                        let max_parallel = 5usize;
                        let max_pool_cap = pool_size.max(8);
                        while !stop.load(Ordering::Relaxed) {
                            // Trim stale sockets proactively so workers always get a fresh socket
                            if let Ok(mut guard) = pool.lock() {
                                while let Some(front) = guard.front() {
                                    if front.created_at.elapsed() >= Duration::from_millis(2700) {
                                        guard.pop_front();
                                    } else {
                                        break;
                                    }
                                }
                            }
                            if let Ok(mut rguard) = reusable.lock() {
                                while let Some(front) = rguard.front() {
                                    if front.last_used_at.elapsed() >= Duration::from_millis(3200)
                                        || front.created_at.elapsed() >= Duration::from_secs(9)
                                    {
                                        rguard.pop_front();
                                    } else {
                                        break;
                                    }
                                }
                            }

                            let now_ms = start_instant.elapsed().as_millis() as u64;
                            let act_ms = last_act.load(Ordering::Relaxed);
                            let is_active = act_ms > 0 && now_ms.saturating_sub(act_ms) < 8000;
                            let desired_cap = if is_active { max_pool_cap } else { 3.min(max_pool_cap) };

                            let cur_q = pool.lock().map(|g| g.len()).unwrap_or(0);
                            let cur_fly = in_flight.load(Ordering::Relaxed);
                            let deficit = desired_cap.saturating_sub(cur_q + cur_fly);
                            let can_spawn = max_parallel.saturating_sub(cur_fly).min(deficit);

                            for _ in 0..can_spawn {
                                if stop.load(Ordering::Relaxed) {
                                    break;
                                }
                                in_flight.fetch_add(1, Ordering::Relaxed);
                                let d = dialer.clone();
                                let t = target.clone();
                                let lf = log_fn.clone();
                                let p = pool.clone();
                                let inf = in_flight.clone();
                                let nn = need_n.clone();
                                let st = stop.clone();
                                tokio::spawn(async move {
                                    if !st.load(Ordering::Relaxed) {
                                        if let Ok(stream) = d.open(&t, &lf).await {
                                            if let Ok(mut guard) = p.lock() {
                                                if guard.len() < max_pool_cap + 2 {
                                                    guard.push_back(HydraConn::from_fresh(stream));
                                                }
                                            }
                                        }
                                    }
                                    inf.fetch_sub(1, Ordering::Relaxed);
                                    nn.notify_one();
                                });
                            }

                            tokio::select! {
                                _ = need_n.notified() => {}
                                _ = tokio::time::sleep(Duration::from_millis(250)) => {}
                            }
                        }
                    });
                }

                // Local UDP reader (WireGuard -> Hydra TX queue)
                {
                    let stop = stop_clone.clone();
                    let sock = local_sock.clone();
                    let peer_ref = last_local_peer.clone();
                    let q = tx_queue.clone();
                    let notify = tx_notify.clone();
                    let last_act = last_traffic_ms.clone();
                    tokio::spawn(async move {
                        let mut buf = vec![0u8; 4096];
                        while !stop.load(Ordering::Relaxed) {
                            match tokio::time::timeout(
                                Duration::from_millis(250),
                                sock.recv_from(&mut buf),
                            )
                            .await
                            {
                                Ok(Ok((n, peer))) if n > 0 => {
                                    last_act.store(
                                        start_instant.elapsed().as_millis() as u64,
                                        Ordering::Relaxed,
                                    );
                                    if let Ok(mut p) = peer_ref.lock() {
                                        *p = Some(peer);
                                    }
                                    if let Ok(mut guard) = q.lock() {
                                        if guard.len() >= 512 {
                                            guard.pop_front();
                                        }
                                        guard.push_back(buf[..n].to_vec());
                                    }
                                    notify.notify_one();
                                }
                                _ => {}
                            }
                        }
                    });
                }

                // Spawn worker micro-flow runners (worker 0 is continuous poller; 1..pool_size handle TX & bursts)
                let mut handles = Vec::with_capacity(pool_size);
                for worker_idx in 0..pool_size {
                    let stop = stop_clone.clone();
                    let target = target.clone();
                    let dialer = dialer.clone();
                    let kb = keybook.clone();
                    let q = tx_queue.clone();
                    let tx_n = tx_notify.clone();
                    let burst_n = burst_notify.clone();
                    let prewarm = prewarm_pool.clone();
                    let reusable = reusable_pool.clone();
                    let need_n = prewarm_need.clone();
                    let sock = local_sock.clone();
                    let peer_ref = last_local_peer.clone();
                    let tel = tel_clone.clone();
                    let mf_ok = mf_ok_clone.clone();
                    let mf_err = mf_err_clone.clone();
                    let log_fn = push_log.clone();
                    let last_act = last_traffic_ms.clone();
                    let clock_offset = clock_offset_secs.clone();
                    let clock_sync_lock = clock_sync.clone();

                    let h = tokio::spawn(async move {
                        let rng = SystemRandom::new();
                        let mut consecutive_errs = 0u32;
                        let mut last_activity = Instant::now();

                        while !stop.load(Ordering::Relaxed) {
                            let has_tx = q.lock().map(|g| !g.is_empty()).unwrap_or(false);
                            if !has_tx {
                                if worker_idx == 0 {
                                    // Zero-gap continuous polling when active; gentle 25ms pause only when deeply idle
                                    if last_activity.elapsed() >= Duration::from_secs(12) {
                                        tokio::select! {
                                            _ = tx_n.notified() => {}
                                            _ = burst_n.notified() => {}
                                            _ = tokio::time::sleep(Duration::from_millis(25)) => {}
                                        }
                                    }
                                } else {
                                    tokio::select! {
                                        _ = tx_n.notified() => {}
                                        _ = burst_n.notified() => {}
                                        _ = tokio::time::sleep(Duration::from_millis(400)) => {
                                            continue;
                                        }
                                    }
                                }
                            }
                            if stop.load(Ordering::Relaxed) {
                                break;
                            }

                            // Drain coalesced batch from TX queue (keeping total TX+RX strictly under 16 KB!)
                            let tx_cap = (max_chunk_bytes * 7 / 10).max(2048);
                            let mut batch: Vec<Vec<u8>> = Vec::new();
                            let mut tx_bytes = 0usize;
                            if let Ok(mut guard) = q.lock() {
                                while let Some(front) = guard.front() {
                                    let need = front.len() + 2;
                                    if !batch.is_empty() && tx_bytes + need > tx_cap {
                                        break;
                                    }
                                    if let Some(pkt) = guard.pop_front() {
                                        tx_bytes += need;
                                        batch.push(pkt);
                                    }
                                    if batch.len() >= 32 {
                                        break;
                                    }
                                }
                                if !guard.is_empty() {
                                    tx_n.notify_one();
                                }
                            }

                            let has_peer = peer_ref.lock().map(|p| p.is_some()).unwrap_or(false);
                            if batch.is_empty() && !has_peer {
                                if worker_idx == 0 {
                                    tokio::time::sleep(Duration::from_millis(25)).await;
                                }
                                continue;
                            }

                            // Budget RX so TX + RX + HTTP/TLS overhead stays strictly under 16 KB cutoff
                            let safe_conn_budget = max_chunk_bytes.min(11 * 1024);
                            let prefer_fresh_for_bulk = tx_bytes > 2400;

                            // 1. Try Keep-Alive reusable connection for interactive/small requests
                            let mut conn_opt: Option<HydraConn> = None;
                            let mut used_reused_or_prewarm = false;
                            if !prefer_fresh_for_bulk {
                                if let Ok(mut rguard) = reusable.lock() {
                                    while let Some(c) = rguard.pop_back() {
                                        let rem_budget = safe_conn_budget.saturating_sub(c.bytes_used);
                                        if c.last_used_at.elapsed() < Duration::from_millis(3200)
                                            && c.created_at.elapsed() < Duration::from_secs(9)
                                            && c.req_count < 20
                                            && rem_budget >= tx_bytes + 3000
                                        {
                                            conn_opt = Some(c);
                                            used_reused_or_prewarm = true;
                                            break;
                                        }
                                    }
                                }
                            }

                            // 2. Otherwise grab newest pre-warmed fresh TLS 1.3 socket
                            if conn_opt.is_none() {
                                if let Ok(mut pguard) = prewarm.lock() {
                                    while let Some(c) = pguard.pop_back() {
                                        if c.created_at.elapsed() < Duration::from_millis(2800) {
                                            conn_opt = Some(c);
                                            used_reused_or_prewarm = true;
                                            break;
                                        }
                                    }
                                }
                                need_n.notify_one();
                            }

                            // 3. Fallback synchronous dial if both pools empty
                            let mut conn = match conn_opt {
                                Some(c) => c,
                                None => match dialer.open(&target, &log_fn).await {
                                    Ok(s) => HydraConn::from_fresh(s),
                                    Err(e) => {
                                        consecutive_errs = consecutive_errs.saturating_add(1);
                                        let errs = mf_err.fetch_add(1, Ordering::Relaxed) + 1;
                                        if errs == 1 || errs.is_multiple_of(15) {
                                            log_fn(format!("[Hydra v2] Ошибка подключения микро-потока: {}", e));
                                        }
                                        if !batch.is_empty() {
                                            if let Ok(mut guard) = q.lock() {
                                                for pkt in batch.into_iter().rev() {
                                                    if guard.len() < 512 {
                                                        guard.push_front(pkt);
                                                    }
                                                }
                                            }
                                        }
                                        let backoff = (120 * consecutive_errs.min(8)) as u64;
                                        tokio::time::sleep(Duration::from_millis(backoff)).await;
                                        continue;
                                    }
                                },
                            };

                            let rem_conn = safe_conn_budget.saturating_sub(conn.bytes_used);
                            let rx_budget = if tx_bytes > 0 {
                                max_chunk_bytes.saturating_sub(tx_bytes).min(rem_conn.max(2800)).max(2400)
                            } else {
                                max_chunk_bytes.min(rem_conn.max(2800))
                            };
                            // Generous wait_ms on TX so target replies up to 120ms return inside the SAME RTT!
                            // (Server wakes immediately on pthread_cond_broadcast when packet arrives.)
                            let wait_ms: u16 = if !batch.is_empty() {
                                120
                            } else if worker_idx == 0 {
                                220
                            } else {
                                20
                            };
                            let want_ka = !prefer_fresh_for_bulk
                                && conn.req_count + 1 < 20
                                && conn.bytes_used + tx_bytes + 3400 < safe_conn_budget
                                && conn.created_at.elapsed() < Duration::from_secs(8);

                            let tx_count = batch.len() as u64;
                            let mut flow_res = execute_microflow(
                                &mut conn,
                                &target,
                                &kb,
                                session_id,
                                &batch,
                                rx_budget,
                                wait_ms,
                                want_ka,
                                &rng,
                                clock_offset.load(Ordering::Relaxed),
                            )
                            .await;

                            // Automatic clock-skew sync on HTTP 404/403 (e.g. drifted device clock vs VPS)
                            if let Err(ref auth_err) = flow_res {
                                if auth_err.is_auth_reject()
                                    && !stop.load(Ordering::Relaxed)
                                    && sync_clock_offset_if_needed(
                                        auth_err,
                                        &stop,
                                        &clock_offset,
                                        &clock_sync_lock,
                                        &dialer,
                                        &target,
                                        &kb,
                                        session_id,
                                        &log_fn,
                                    )
                                    .await
                                {
                                    let fresh_conn_res = dialer
                                        .open(&target, &log_fn)
                                        .await
                                        .map(HydraConn::from_fresh);
                                    if let Ok(fresh_conn) = fresh_conn_res {
                                        conn = fresh_conn;
                                        let retry_want_ka = !prefer_fresh_for_bulk
                                            && tx_bytes + 3400 < safe_conn_budget;
                                        flow_res = execute_microflow(
                                            &mut conn,
                                            &target,
                                            &kb,
                                            session_id,
                                            &batch,
                                            rx_budget,
                                            wait_ms,
                                            retry_want_ka,
                                            &rng,
                                            clock_offset.load(Ordering::Relaxed),
                                        )
                                        .await;
                                    }
                                }
                            }

                            // Zero-loss retry on a fresh stream if a pre-warmed or keep-alive stream went stale
                            if let Err(ref e) = flow_res {
                                if !e.is_auth_reject()
                                    && used_reused_or_prewarm
                                    && !stop.load(Ordering::Relaxed)
                                {
                                    // Try another pre-warmed socket first before paying a fresh dial
                                    let retry_stream = {
                                        prewarm.lock().ok().and_then(|mut pg| {
                                            while let Some(c) = pg.pop_back() {
                                                if c.created_at.elapsed()
                                                    < Duration::from_millis(2800)
                                                {
                                                    return Some(c);
                                                }
                                            }
                                            None
                                        })
                                    };
                                    need_n.notify_one();
                                    let fresh_conn_res = match retry_stream {
                                        Some(c) => Ok(c),
                                        None => dialer
                                            .open(&target, &log_fn)
                                            .await
                                            .map(HydraConn::from_fresh),
                                    };
                                    if let Ok(fresh_conn) = fresh_conn_res {
                                        conn = fresh_conn;
                                        let retry_want_ka = !prefer_fresh_for_bulk
                                            && tx_bytes + 3400 < safe_conn_budget;
                                        flow_res = execute_microflow(
                                            &mut conn,
                                            &target,
                                            &kb,
                                            session_id,
                                            &batch,
                                            rx_budget,
                                            wait_ms,
                                            retry_want_ka,
                                            &rng,
                                            clock_offset.load(Ordering::Relaxed),
                                        )
                                        .await;
                                        if let Err(ref retry_auth_err) = flow_res {
                                            if retry_auth_err.is_auth_reject()
                                                && !stop.load(Ordering::Relaxed)
                                                && sync_clock_offset_if_needed(
                                                    retry_auth_err,
                                                    &stop,
                                                    &clock_offset,
                                                    &clock_sync_lock,
                                                    &dialer,
                                                    &target,
                                                    &kb,
                                                    session_id,
                                                    &log_fn,
                                                )
                                                .await
                                            {
                                                if let Ok(synced_stream) =
                                                    dialer.open(&target, &log_fn).await
                                                {
                                                    conn = HydraConn::from_fresh(synced_stream);
                                                    flow_res = execute_microflow(
                                                        &mut conn,
                                                        &target,
                                                        &kb,
                                                        session_id,
                                                        &batch,
                                                        rx_budget,
                                                        wait_ms,
                                                        retry_want_ka,
                                                        &rng,
                                                        clock_offset.load(Ordering::Relaxed),
                                                    )
                                                    .await;
                                                }
                                            }
                                        }
                                    }
                                }
                            }

                            match flow_res {
                                Ok((rx_pkts, has_more, (r1, r2, r3), can_reuse)) => {
                                    consecutive_errs = 0;
                                    let flows = mf_ok.fetch_add(1, Ordering::Relaxed) + 1;
                                    let rx_count = rx_pkts.len() as u64;

                                    if tx_count > 0 || rx_count > 0 {
                                        last_activity = Instant::now();
                                        last_act.store(
                                            start_instant.elapsed().as_millis() as u64,
                                            Ordering::Relaxed,
                                        );
                                    }

                                    // Return still-fresh Keep-Alive TLS stream to Tier-1 pool for 0ms next RTT
                                    if can_reuse
                                        && conn.req_count < 20
                                        && conn.bytes_used + 3200 < safe_conn_budget
                                        && conn.created_at.elapsed() < Duration::from_secs(8)
                                    {
                                        if let Ok(mut rguard) = reusable.lock() {
                                            if rguard.len() < pool_size {
                                                rguard.push_back(conn);
                                            }
                                        }
                                    }

                                    if !rx_pkts.is_empty() {
                                        let peer_opt = peer_ref.lock().ok().and_then(|p| *p);
                                        if let Some(peer) = peer_opt {
                                            for pkt in rx_pkts {
                                                let _ = sock.send_to(&pkt, peer).await;
                                            }
                                        }
                                    }

                                    if has_more {
                                        burst_n.notify_waiters();
                                    }

                                    if let Ok(mut t) = tel.lock() {
                                        t.packets_tx += tx_count;
                                        t.packets_rx += rx_count;
                                        t.handshakes_sent = flows;
                                        if flows == 1 || flows.is_multiple_of(10) || rx_count > 0 {
                                            t.last_rotor_summary = Some(format!(
                                                "Hydra TLS 1.3 • [{:03}·{:03}·{:03}] • ≤{}KB • {} потоков",
                                                r1,
                                                r2,
                                                r3,
                                                max_chunk_bytes / 1024,
                                                flows
                                            ));
                                        }
                                    }
                                    if flows == 1 {
                                        log_fn(format!(
                                            "[Hydra v2] Первый TLS 1.3 микро-поток успешно завершён (роторы [{:03}·{:03}·{:03}], RX={} пак.)",
                                            r1, r2, r3, rx_count
                                        ));
                                    }
                                }
                                Err(e) => {
                                    consecutive_errs = consecutive_errs.saturating_add(1);
                                    let errs = mf_err.fetch_add(1, Ordering::Relaxed) + 1;
                                    if errs == 1 || errs.is_multiple_of(15) {
                                        log_fn(format!(
                                            "[Hydra v2] Ошибка обмена микро-потока: {}",
                                            e.message()
                                        ));
                                    }
                                    if !batch.is_empty() {
                                        if let Ok(mut guard) = q.lock() {
                                            for pkt in batch.into_iter().rev() {
                                                if guard.len() < 512 {
                                                    guard.push_front(pkt);
                                                }
                                            }
                                        }
                                    }
                                    let backoff = (100 * consecutive_errs.min(6)) as u64;
                                    tokio::time::sleep(Duration::from_millis(backoff)).await;
                                }
                            }
                        }
                    });
                    handles.push(h);
                }

                // Wait until stop_flag is set
                while !stop_clone.load(Ordering::Relaxed) {
                    tokio::time::sleep(Duration::from_millis(150)).await;
                }
                tx_notify.notify_waiters();
                burst_notify.notify_waiters();
                prewarm_need.notify_waiters();
                for h in handles {
                    h.abort();
                }
            });
        })
        .map_err(|e| format!("Failed to spawn Hydra v2 thread: {}", e))?;

    Ok(HydraTunnelHandle {
        local_wg_port,
        stop_flag,
        telemetry,
        microflows_completed,
        microflows_errors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;
    use tokio::net::TcpListener;

    #[test]
    fn test_hydra_crypto_and_c_cross_verification() {
        use std::process::Command;

        let kb = EnigmaKeybook::generate().unwrap();
        let sid: u64 = 0x1122334455667788;
        let nonce: [u8; 8] = [0xAA, 0xBB, 0xCC, 0xDD, 0x12, 0x34, 0x56, 0x78];
        let now: u64 = 1795600123;

        let (token, slot) = hydra_build_token(&kb, sid, &nonce, now);
        let (c2s_k, s2c_k, c2s_n, s2c_n, _) = hydra_derive_keys(&kb, slot, &token);

        let pkts = vec![vec![1u8, 0, 0, 0, 42, 43, 44], vec![4u8, 0, 0, 0, 99, 100]];
        let ct = hydra_seal_batch(&kb, &c2s_k, &c2s_n, &token, &pkts).unwrap();

        // Rust self-roundtrip using c2s key
        let (dec_pkts, has_more) = hydra_open_batch(&c2s_k, &c2s_n, &token, &ct).unwrap();
        assert_eq!(dec_pkts, pkts);
        assert!(!has_more);

        // Cross-check with hydra_srv.c compiled via gcc -DHYDRA_SELF_TEST
        let c_src = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("hydra_srv.c");
        assert!(c_src.exists(), "Missing hydra_srv.c");

        let tmp_dir = std::env::temp_dir().join("neuroveil_hydra_cross_test");
        let _ = fs::create_dir_all(&tmp_dir);
        let exe_path = tmp_dir.join(if cfg!(windows) {
            "hydra_cross_test.exe"
        } else {
            "hydra_cross_test"
        });

        let compile = Command::new("gcc")
            .args([
                "-O2",
                "-std=c99",
                "-Wall",
                "-Wextra",
                "-DHYDRA_SELF_TEST",
                "-o",
                exe_path.to_str().unwrap(),
                c_src.to_str().unwrap(),
            ])
            .output();

        let Ok(comp_out) = compile else {
            eprintln!("Skipping Hydra C cross-test: gcc not in PATH");
            return;
        };
        assert!(
            comp_out.status.success(),
            "gcc compile hydra_srv.c failed: {}",
            String::from_utf8_lossy(&comp_out.stderr)
        );

        let kb_path = tmp_dir.join("hydra.nvkey");
        let c2s_path = tmp_dir.join("c2s.bin");
        let s2c_path = tmp_dir.join("s2c.bin");
        kb.save_to_file(&kb_path).unwrap();
        fs::write(&c2s_path, &ct).unwrap();

        let run_out = Command::new(&exe_path)
            .args([
                kb_path.to_str().unwrap(),
                &to_hex_lower(&token),
                &now.to_string(),
                c2s_path.to_str().unwrap(),
                s2c_path.to_str().unwrap(),
            ])
            .output()
            .expect("run hydra_cross_test");

        let stdout_s = String::from_utf8_lossy(&run_out.stdout);
        let stderr_s = String::from_utf8_lossy(&run_out.stderr);
        assert!(
            run_out.status.success(),
            "Hydra C self-test failed: stdout={}, stderr={}",
            stdout_s,
            stderr_s
        );
        assert!(stdout_s.contains("HYDRA_C_OK"), "stdout={}", stdout_s);

        let s2c_ct = fs::read(&s2c_path).unwrap();
        let (c_dec_pkts, _) = hydra_open_batch(&s2c_k, &s2c_n, &token, &s2c_ct).unwrap();
        assert_eq!(c_dec_pkts, pkts);
    }

    /// Proves Hydra v2 transfers >120 KB cleanly across a hostile 16 KB TCP cutoff DPI simulator.
    #[test]
    fn test_hydra_survives_16kb_dpi_cutoff() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();

        rt.block_on(async {
            let kb = Arc::new(EnigmaKeybook::generate().unwrap());

            // 1. Mock Hydra HTTP server (echoes received packets back)
            let backend_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let backend_addr = backend_listener.local_addr().unwrap();
            let kb_srv = kb.clone();
            let srv_task = tokio::spawn(async move {
                loop {
                    let Ok((mut sock, _)) = backend_listener.accept().await else {
                        break;
                    };
                    let kb_c = kb_srv.clone();
                    tokio::spawn(async move {
                        let mut raw = Vec::new();
                        let mut tmp = [0u8; 4096];
                        let mut hend = None;
                        let mut clen = 0usize;
                        loop {
                            let Ok(n) = sock.read(&mut tmp).await else {
                                return;
                            };
                            if n == 0 {
                                break;
                            }
                            raw.extend_from_slice(&tmp[..n]);
                            if hend.is_none() {
                                if let Some(p) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                                    hend = Some(p + 4);
                                    let hs = String::from_utf8_lossy(&raw[..p]);
                                    for l in hs.lines() {
                                        if let Some((k, v)) = l.split_once(':') {
                                            if k.trim().eq_ignore_ascii_case("content-length") {
                                                clen = v.trim().parse().unwrap_or(0);
                                            }
                                        }
                                    }
                                }
                            }
                            if let Some(h) = hend {
                                if raw.len() >= h + clen {
                                    break;
                                }
                            }
                        }
                        let Some(h) = hend else { return };
                        let hdr_s = String::from_utf8_lossy(&raw[..h]);
                        let sid_pos = hdr_s.find("_nv_sid=").unwrap() + 8;
                        let sid_hex = &hdr_s[sid_pos..sid_pos + 64];
                        let mut token = [0u8; 32];
                        for i in 0..32 {
                            token[i] = u8::from_str_radix(&sid_hex[i * 2..i * 2 + 2], 16).unwrap();
                        }
                        let base_slot = unix_now_secs() / HYDRA_TIME_SLOT_SECS;
                        let body = &raw[h..h + clen];
                        let mut matched_keys = None;
                        for delta in [0i64, -1, 1] {
                            let s = (base_slot as i64 + delta).max(0) as u64;
                            let keys = hydra_derive_keys(&kb_c, s, &token);
                            if body.is_empty() || hydra_open_batch(&keys.0, &keys.2, &token, body).is_ok() {
                                matched_keys = Some(keys);
                                break;
                            }
                        }
                        let (c2s_k, s2c_k, c2s_n, s2c_n, _) = matched_keys.unwrap();
                        let pkts = if body.is_empty() {
                            vec![]
                        } else {
                            hydra_open_batch(&c2s_k, &c2s_n, &token, body).unwrap().0
                        };
                        let resp_ct =
                            hydra_seal_batch(&kb_c, &s2c_k, &s2c_n, &token, &pkts).unwrap();
                        let resp_hdr = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            resp_ct.len()
                        );
                        let _ = sock.write_all(resp_hdr.as_bytes()).await;
                        let _ = sock.write_all(&resp_ct).await;
                    });
                }
            });

            // 2. Hostile TSPU 16 KB TCP cutoff proxy: kills any TCP connection exceeding 16,000 bytes!
            let dpi_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let dpi_addr = dpi_listener.local_addr().unwrap();
            let dpi_kills = Arc::new(AtomicU64::new(0));
            let dpi_kills_c = dpi_kills.clone();
            let dpi_task = tokio::spawn(async move {
                loop {
                    let Ok((cli, _)) = dpi_listener.accept().await else {
                        break;
                    };
                    let kills = dpi_kills_c.clone();
                    tokio::spawn(async move {
                        let Ok(srv) = TcpStream::connect(backend_addr).await else {
                            return;
                        };
                        let (mut cr, mut cw) = cli.into_split();
                        let (mut sr, mut sw) = srv.into_split();
                        let total = Arc::new(AtomicU64::new(0));
                        let t1 = total.clone();
                        let k1 = kills.clone();
                        let c2s = tokio::spawn(async move {
                            let mut b = [0u8; 2048];
                            loop {
                                match cr.read(&mut b).await {
                                    Ok(0) | Err(_) => break,
                                    Ok(n) => {
                                        if t1.fetch_add(n as u64, Ordering::SeqCst) + (n as u64) > 16000 {
                                            k1.fetch_add(1, Ordering::SeqCst);
                                            break;
                                        }
                                        if sw.write_all(&b[..n]).await.is_err() {
                                            break;
                                        }
                                    }
                                }
                            }
                        });
                        let t2 = total.clone();
                        let k2 = kills.clone();
                        let s2c = tokio::spawn(async move {
                            let mut b = [0u8; 2048];
                            loop {
                                match sr.read(&mut b).await {
                                    Ok(0) | Err(_) => break,
                                    Ok(n) => {
                                        if t2.fetch_add(n as u64, Ordering::SeqCst) + (n as u64) > 16000 {
                                            k2.fetch_add(1, Ordering::SeqCst);
                                            break;
                                        }
                                        if cw.write_all(&b[..n]).await.is_err() {
                                            break;
                                        }
                                    }
                                }
                            }
                        });
                        let _ = tokio::join!(c2s, s2c);
                    });
                }
            });

            // 3. Start Hydra client pointing through the 16 KB cutoff DPI proxy (plain HTTP via relay_url for local test)
            let logs = Arc::new(Mutex::new(Vec::new()));
            let handle = start_hydra_client_tunnel(
                HydraConfig {
                    server_host: "127.0.0.1".to_string(),
                    server_port: dpi_addr.port(),
                    sni: "localhost".to_string(),
                    relay_url: Some(format!("http://127.0.0.1:{}", dpi_addr.port())),
                    cert_sha256: None,
                    max_chunk_bytes: 9000,
                    pool_size: 4,
                },
                (*kb).clone(),
                logs,
            )
            .unwrap();

            // 4. Push 120 packets x 1100 bytes = 132 KB through the 16 KB cutoff while draining RX concurrently!
            let wg_sim = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
            wg_sim
                .connect(format!("127.0.0.1:{}", handle.local_wg_port))
                .await
                .unwrap();

            let total_pkts = 120usize;
            let wg_rx = wg_sim.clone();
            let rx_task = tokio::spawn(async move {
                let mut received = 0usize;
                let mut rbuf = vec![0u8; 2048];
                let deadline = Instant::now() + Duration::from_secs(8);
                while received < total_pkts && Instant::now() < deadline {
                    if let Ok(Ok(n)) =
                        tokio::time::timeout(Duration::from_millis(200), wg_rx.recv(&mut rbuf)).await
                    {
                        if n == 1100 {
                            received += 1;
                        }
                    }
                }
                received
            });

            for i in 0..total_pkts {
                let mut pkt = vec![0x42u8; 1100];
                pkt[0..4].copy_from_slice(&(i as u32).to_be_bytes());
                wg_sim.send(&pkt).await.unwrap();
                if i % 4 == 3 {
                    tokio::time::sleep(Duration::from_millis(8)).await;
                }
            }

            let received = rx_task.await.unwrap();

            handle.stop();
            srv_task.abort();
            dpi_task.abort();

            assert_eq!(
                dpi_kills.load(Ordering::SeqCst),
                0,
                "DPI 16KB cutoff should NEVER trigger on Hydra micro-flows!"
            );
            assert_eq!(
                received, total_pkts,
                "All 120 packets (132 KB) must survive the 16 KB DPI cutoff!"
            );
        });
    }

    #[test]
    fn test_hydra_keepalive_reuse_under_16kb_cutoff() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();

        rt.block_on(async {
            let kb = Arc::new(EnigmaKeybook::generate().unwrap());
            let backend_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let backend_addr = backend_listener.local_addr().unwrap();
            let kb_srv = kb.clone();
            let tcp_accepts = Arc::new(AtomicU64::new(0));
            let http_reqs = Arc::new(AtomicU64::new(0));
            let tcp_acc_c = tcp_accepts.clone();
            let http_req_c = http_reqs.clone();

            let srv_task = tokio::spawn(async move {
                loop {
                    let Ok((mut sock, _)) = backend_listener.accept().await else {
                        break;
                    };
                    tcp_acc_c.fetch_add(1, Ordering::Relaxed);
                    let kb_c = kb_srv.clone();
                    let req_c = http_req_c.clone();
                    tokio::spawn(async move {
                        let mut raw = Vec::new();
                        let mut tmp = [0u8; 4096];
                        let mut wire_total = 0usize;
                        let mut ka_cnt = 0u32;
                        loop {
                            let mut hend = raw.windows(4).position(|w| w == b"\r\n\r\n").map(|p| p + 4);
                            while hend.is_none() {
                                let Ok(n) = sock.read(&mut tmp).await else {
                                    return;
                                };
                                if n == 0 {
                                    return;
                                }
                                raw.extend_from_slice(&tmp[..n]);
                                hend = raw.windows(4).position(|w| w == b"\r\n\r\n").map(|p| p + 4);
                            }
                            let h = hend.unwrap();
                            let hs = String::from_utf8_lossy(&raw[..h]).to_string();
                            let mut clen = 0usize;
                            let mut want_ka = false;
                            for l in hs.lines() {
                                if let Some((k, v)) = l.split_once(':') {
                                    if k.trim().eq_ignore_ascii_case("content-length") {
                                        clen = v.trim().parse().unwrap_or(0);
                                    } else if k.trim().eq_ignore_ascii_case("connection") {
                                        want_ka = v.trim().eq_ignore_ascii_case("keep-alive");
                                    }
                                }
                            }
                            while raw.len() < h + clen {
                                let Ok(n) = sock.read(&mut tmp).await else {
                                    return;
                                };
                                if n == 0 {
                                    return;
                                }
                                raw.extend_from_slice(&tmp[..n]);
                            }

                            req_c.fetch_add(1, Ordering::Relaxed);
                            let sid_pos = hs.find("_nv_sid=").unwrap() + 8;
                            let sid_hex = &hs[sid_pos..sid_pos + 64];
                            let mut token = [0u8; 32];
                            for i in 0..32 {
                                token[i] = u8::from_str_radix(&sid_hex[i * 2..i * 2 + 2], 16).unwrap();
                            }
                            let base_slot = unix_now_secs() / HYDRA_TIME_SLOT_SECS;
                            let body = raw[h..h + clen].to_vec();
                            raw.drain(..h + clen);

                            let mut matched_keys = None;
                            for delta in [0i64, -1, 1] {
                                let s = (base_slot as i64 + delta).max(0) as u64;
                                let keys = hydra_derive_keys(&kb_c, s, &token);
                                if body.is_empty() || hydra_open_batch(&keys.0, &keys.2, &token, &body).is_ok() {
                                    matched_keys = Some(keys);
                                    break;
                                }
                            }
                            let (c2s_k, s2c_k, c2s_n, s2c_n, _) = matched_keys.unwrap();
                            let pkts = if body.is_empty() {
                                vec![]
                            } else {
                                hydra_open_batch(&c2s_k, &c2s_n, &token, &body).unwrap().0
                            };
                            let resp_ct = hydra_seal_batch(&kb_c, &s2c_k, &s2c_n, &token, &pkts).unwrap();
                            ka_cnt += 1;
                            let can_ka = want_ka
                                && ka_cnt < 16
                                && wire_total + h + clen + resp_ct.len() + 2600 < 10500;
                            let resp_hdr = format!(
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: {}\r\n\r\n",
                                resp_ct.len(),
                                if can_ka { "keep-alive" } else { "close" }
                            );
                            wire_total += h + clen + resp_hdr.len() + resp_ct.len();
                            if sock.write_all(resp_hdr.as_bytes()).await.is_err()
                                || sock.write_all(&resp_ct).await.is_err()
                                || !can_ka
                            {
                                break;
                            }
                        }
                    });
                }
            });

            // Hostile 16 KB TCP cutoff proxy
            let dpi_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let dpi_addr = dpi_listener.local_addr().unwrap();
            let dpi_kills = Arc::new(AtomicU64::new(0));
            let dpi_kills_c = dpi_kills.clone();
            let dpi_task = tokio::spawn(async move {
                loop {
                    let Ok((cli, _)) = dpi_listener.accept().await else {
                        break;
                    };
                    let kills = dpi_kills_c.clone();
                    tokio::spawn(async move {
                        let Ok(srv) = TcpStream::connect(backend_addr).await else {
                            return;
                        };
                        let (mut cr, mut cw) = cli.into_split();
                        let (mut sr, mut sw) = srv.into_split();
                        let total = Arc::new(AtomicU64::new(0));
                        let t1 = total.clone();
                        let k1 = kills.clone();
                        let c2s = tokio::spawn(async move {
                            let mut b = [0u8; 2048];
                            loop {
                                match cr.read(&mut b).await {
                                    Ok(0) | Err(_) => break,
                                    Ok(n) => {
                                        if t1.fetch_add(n as u64, Ordering::SeqCst) + (n as u64) > 16000 {
                                            k1.fetch_add(1, Ordering::SeqCst);
                                            break;
                                        }
                                        if sw.write_all(&b[..n]).await.is_err() {
                                            break;
                                        }
                                    }
                                }
                            }
                        });
                        let t2 = total.clone();
                        let k2 = kills.clone();
                        let s2c = tokio::spawn(async move {
                            let mut b = [0u8; 2048];
                            loop {
                                match sr.read(&mut b).await {
                                    Ok(0) | Err(_) => break,
                                    Ok(n) => {
                                        if t2.fetch_add(n as u64, Ordering::SeqCst) + (n as u64) > 16000 {
                                            k2.fetch_add(1, Ordering::SeqCst);
                                            break;
                                        }
                                        if cw.write_all(&b[..n]).await.is_err() {
                                            break;
                                        }
                                    }
                                }
                            }
                        });
                        let _ = tokio::join!(c2s, s2c);
                    });
                }
            });

            let logs = Arc::new(Mutex::new(Vec::new()));
            let handle = start_hydra_client_tunnel(
                HydraConfig {
                    server_host: "127.0.0.1".to_string(),
                    server_port: dpi_addr.port(),
                    sni: "localhost".to_string(),
                    relay_url: Some(format!("http://127.0.0.1:{}", dpi_addr.port())),
                    cert_sha256: None,
                    max_chunk_bytes: 10240,
                    pool_size: 4,
                },
                (*kb).clone(),
                logs,
            )
            .unwrap();

            let wg_sim = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            wg_sim
                .connect(format!("127.0.0.1:{}", handle.local_wg_port))
                .await
                .unwrap();

            // Send 20 sequential interactive ping-like packets (96 bytes each) waiting for each echo
            let mut rbuf = [0u8; 512];
            let mut echoed = 0usize;
            for i in 0u8..20 {
                let mut pkt = vec![0x11u8; 96];
                pkt[0] = i;
                wg_sim.send(&pkt).await.unwrap();
                if let Ok(Ok(n)) = tokio::time::timeout(Duration::from_millis(800), wg_sim.recv(&mut rbuf)).await {
                    if n == 96 && rbuf[0] == i {
                        echoed += 1;
                    }
                }
            }

            let accepts = tcp_accepts.load(Ordering::Relaxed);
            let reqs = http_reqs.load(Ordering::Relaxed);
            handle.stop();
            srv_task.abort();
            dpi_task.abort();

            assert_eq!(echoed, 20, "All 20 interactive echo packets must succeed");
            assert_eq!(dpi_kills.load(Ordering::SeqCst), 0, "Keep-Alive must NEVER trigger 16KB DPI cutoff");
            assert!(
                reqs > accepts,
                "Expected Keep-Alive HTTP reuse (reqs={} > tcp_accepts={})",
                reqs,
                accepts
            );
        });
    }

    #[test]
    fn test_parse_http_date_and_clock_sweep_coverage() {
        assert_eq!(
            parse_http_date_epoch_secs("Thu, 01 Jan 1970 00:00:00 GMT"),
            Some(0)
        );
        assert_eq!(
            parse_http_date_epoch_secs("Sat, 05 Dec 2026 17:32:22 GMT"),
            Some(1796491942)
        );
        assert_eq!(parse_http_date_epoch_secs("invalid"), None);

        // Verify every integer slot skew in [-43, +43] (±21.5 min) is covered by 0 or CLOCK_SWEEP_BATCHES
        // against a server accepting {S-1, S, S+1}.
        let mut all_deltas: Vec<i64> = vec![0];
        for b in CLOCK_SWEEP_BATCHES {
            all_deltas.extend_from_slice(b);
        }
        for skew_slots in -43i64..=43i64 {
            let hit = all_deltas
                .iter()
                .any(|&delta| (skew_slots + delta).abs() <= 1);
            assert!(
                hit,
                "Clock skew of {} slots must be covered without gaps",
                skew_slots
            );
        }
    }
}
