use crate::obscure::h2_send_all;
use crate::veil_core::{
    build_server_tls_config, decode_quic_udp_datagram, decode_udp_frame_payload,
    decode_veil_secret, encode_quic_udp_datagram, encode_udp_frame_payload,
    generate_self_signed_tls_material, is_blocked_private_ip, read_frame_async, write_framed_async,
    FrameDecoder, ReplayCache, SmartPadder, TargetAddr, AUTH_HEADER_NAME, AUTH_HEADER_NAME_ALT,
    CMD_TCP_CONNECT, CMD_UDP_RELAY, DECOY_HTML_PAGE, FRAME_CLOSE, FRAME_DATA, FRAME_KEEPALIVE,
    FRAME_UDP, MODE_OBSCURE_H2, MODE_OBSCURE_SPLIT, MODE_VEIL_QUIC, MODE_VEIL_STEALTH_H2,
    STATUS_BLOCKED, STATUS_ERR, STATUS_OK, VEIL_PROTO_VERSION,
};
use bytes::{Bytes, BytesMut};
use h2::server;
use http::{Method, Response, StatusCode};
use quinn::crypto::rustls::QuicServerConfig;
use quinn::{Endpoint, ServerConfig as QuinnServerConfig, TransportConfig};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use std::collections::{BTreeMap, HashMap};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::mpsc;
use tokio_rustls::TlsAcceptor;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VeilServerMode {
    Dual,
    VeilOnly,
    ObscureOnly,
}

impl VeilServerMode {
    pub fn from_str_opt(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "veil" | "veil_only" => VeilServerMode::VeilOnly,
            "obscure" | "obscure_only" => VeilServerMode::ObscureOnly,
            _ => VeilServerMode::Dual,
        }
    }
}

#[derive(Clone, Debug)]
pub struct VeilServerConfig {
    pub listen_addr: SocketAddr,
    pub secret: String,
    pub sni: String,
    pub cert_pem_path: Option<String>,
    pub key_pem_path: Option<String>,
    pub mode: VeilServerMode,
    pub enable_udp_quic: bool,
    pub block_ru: bool,
    pub padding: bool,
    pub allow_private_targets: bool,
}

pub struct RunningVeilServer {
    pub tcp_addr: SocketAddr,
    pub udp_addr: Option<SocketAddr>,
    pub cert_sha256: String,
    stop_flag: Arc<AtomicBool>,
}

impl RunningVeilServer {
    pub fn stop(&self) {
        self.stop_flag.store(true, Ordering::SeqCst);
    }
}

struct SplitSession {
    created_at: Instant,
    up_tx: mpsc::Sender<(u64, Bytes)>,
    down_rx: Option<mpsc::Receiver<Bytes>>,
}

struct DomainFilterCache {
    inner: Mutex<(Instant, Vec<String>, Vec<String>)>,
}

impl DomainFilterCache {
    const ALLOW_PATH: &'static str = "/opt/neuroveil/allow-domains.list";
    const BLOCK_PATH: &'static str = "/opt/neuroveil/custom-block-domains.list";
    const REFRESH_INTERVAL: Duration = Duration::from_secs(5);

    fn new() -> Self {
        let (allow, block) = Self::load_files();
        Self {
            inner: Mutex::new((Instant::now(), allow, block)),
        }
    }

    fn load_list(path: &str) -> Vec<String> {
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Vec::new();
        };
        raw.lines()
            .map(|l| l.trim().trim_start_matches('.').trim_end_matches('.').to_ascii_lowercase())
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect()
    }

    fn load_files() -> (Vec<String>, Vec<String>) {
        (Self::load_list(Self::ALLOW_PATH), Self::load_list(Self::BLOCK_PATH))
    }

    fn is_blocked(&self, host: &str) -> bool {
        let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
        if h.is_empty() {
            return false;
        }
        let now = Instant::now();
        if let Ok(mut guard) = self.inner.lock() {
            if now.duration_since(guard.0) >= Self::REFRESH_INTERVAL {
                let (allow, block) = Self::load_files();
                guard.0 = now;
                guard.1 = allow;
                guard.2 = block;
            }
            if guard
                .1
                .iter()
                .any(|d| h == *d || h.ends_with(&format!(".{}", d)))
            {
                return false;
            }
            if guard
                .2
                .iter()
                .any(|d| h == *d || h.ends_with(&format!(".{}", d)))
            {
                return true;
            }
        }
        TargetAddr::is_ru_host_str(&h)
    }
}

struct ServerShared {
    secret: [u8; 32],
    mode: VeilServerMode,
    block_ru: bool,
    padding: bool,
    allow_private_targets: bool,
    replay: ReplayCache,
    dns_cache: DnsCache,
    domain_filter: DomainFilterCache,
    split_sessions: Arc<Mutex<HashMap<String, Arc<Mutex<SplitSession>>>>>,
    closed_split_sids: Arc<Mutex<HashMap<String, Instant>>>,
}

impl ServerShared {
    fn is_target_blocked(&self, target: &TargetAddr) -> bool {
        if !self.block_ru {
            return false;
        }
        match target {
            TargetAddr::Domain(host, _) => self.domain_filter.is_blocked(host),
            _ => false,
        }
    }
}

const MAX_SPLIT_SESSIONS: usize = 256;
const MAX_SPLIT_PENDING_CHUNKS: usize = 64;
const MAX_SPLIT_PENDING_BYTES: usize = 2 * 1024 * 1024;
const DNS_CACHE_TTL: Duration = Duration::from_secs(120);
const DNS_CACHE_MAX_ENTRIES: usize = 1024;

struct DnsCache {
    entries: Mutex<HashMap<(String, u16), (SocketAddr, Instant)>>,
}

impl DnsCache {
    fn new() -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
        }
    }

    async fn resolve(&self, target: &TargetAddr, allow_private: bool) -> Result<SocketAddr, String> {
        let sa = match target {
            TargetAddr::Ipv4(ip, port) => SocketAddr::new(IpAddr::V4(*ip), *port),
            TargetAddr::Ipv6(ip, port) => SocketAddr::new(IpAddr::V6(*ip), *port),
            TargetAddr::Domain(host, port) => {
                let key = (host.trim().to_ascii_lowercase(), *port);
                let now = Instant::now();
                if let Ok(guard) = self.entries.lock() {
                    if let Some((cached, ts)) = guard.get(&key) {
                        if now.duration_since(*ts) < DNS_CACHE_TTL {
                            let sa = *cached;
                            if !allow_private && is_blocked_private_ip(sa.ip()) {
                                return Err("blocked private target IP".to_string());
                            }
                            return Ok(sa);
                        }
                    }
                }
                let resolved = target.resolve_socket_addr().await?;
                if let Ok(mut guard) = self.entries.lock() {
                    if guard.len() >= DNS_CACHE_MAX_ENTRIES {
                        guard.retain(|_, (_, ts)| now.duration_since(*ts) < DNS_CACHE_TTL);
                        if guard.len() >= DNS_CACHE_MAX_ENTRIES {
                            guard.clear();
                        }
                    }
                    guard.insert(key, (resolved, now));
                }
                resolved
            }
        };
        if !allow_private && is_blocked_private_ip(sa.ip()) {
            return Err("blocked private target IP".to_string());
        }
        Ok(sa)
    }
}

fn is_valid_split_sid(sid: &str) -> bool {
    (8..=64).contains(&sid.len())
        && sid
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

async fn connect_target_tcp(
    shared: &ServerShared,
    target: &TargetAddr,
) -> Result<TcpStream, u8> {
    if shared.is_target_blocked(target) {
        return Err(STATUS_BLOCKED);
    }
    let sa = match shared.dns_cache.resolve(target, shared.allow_private_targets).await {
        Ok(a) => a,
        Err(e) if e.contains("blocked private") => return Err(STATUS_BLOCKED),
        Err(_) => return Err(STATUS_ERR),
    };
    let remote = match tokio::time::timeout(Duration::from_secs(10), TcpStream::connect(sa)).await {
        Ok(Ok(s)) => s,
        _ => return Err(STATUS_ERR),
    };
    let _ = remote.set_nodelay(true);
    Ok(remote)
}

async fn bind_udp_pair() -> Option<(Option<Arc<UdpSocket>>, Option<Arc<UdpSocket>>)> {
    let v4 = UdpSocket::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0))
        .await
        .ok()
        .map(Arc::new);
    let v6 = UdpSocket::bind(SocketAddr::new(
        IpAddr::V6(std::net::Ipv6Addr::UNSPECIFIED),
        0,
    ))
    .await
    .ok()
    .map(Arc::new);
    if v4.is_none() && v6.is_none() {
        None
    } else {
        Some((v4, v6))
    }
}

impl ServerShared {
    fn allowed_h2_modes(&self) -> Vec<u8> {
        match self.mode {
            VeilServerMode::Dual => {
                vec![MODE_VEIL_STEALTH_H2, MODE_OBSCURE_H2, MODE_OBSCURE_SPLIT]
            }
            VeilServerMode::VeilOnly => vec![MODE_VEIL_STEALTH_H2],
            VeilServerMode::ObscureOnly => vec![MODE_OBSCURE_H2, MODE_OBSCURE_SPLIT],
        }
    }

    fn get_or_create_split_session(self: &Arc<Self>, sid: &str) -> Option<Arc<Mutex<SplitSession>>> {
        if !is_valid_split_sid(sid) {
            return None;
        }
        if let Ok(mut closed) = self.closed_split_sids.lock() {
            let now = Instant::now();
            if closed.len() > 256 {
                closed.retain(|_, ts| now.duration_since(*ts) < Duration::from_secs(30));
            }
            if let Some(ts) = closed.get(sid) {
                if now.duration_since(*ts) < Duration::from_secs(30) {
                    return None; // prevent late POST from spawning zombie session
                }
            }
        }
        let mut map = self.split_sessions.lock().ok()?;
        let now = Instant::now();
        if map.len() >= MAX_SPLIT_SESSIONS {
            map.retain(|_, s| {
                s.lock()
                    .map(|g| now.duration_since(g.created_at) < Duration::from_secs(300))
                    .unwrap_or(false)
            });
        }
        if let Some(existing) = map.get(sid) {
            return Some(existing.clone());
        }
        if map.len() >= MAX_SPLIT_SESSIONS {
            return None;
        }

        let (up_tx, mut up_rx) = mpsc::channel::<(u64, Bytes)>(128);
        let (down_tx, down_rx) = mpsc::channel::<Bytes>(128);
        let shared_worker = self.clone();
        let padding_enabled = self.padding;
        let sid_owned = sid.to_string();
        let sessions_map = self.split_sessions.clone();
        let closed_map = self.closed_split_sids.clone();

        // Spawn session worker that reorders (seq, chunk) in-order, decodes Seq=0 target header,
        // dials TCP, and bridges up_rx <-> down_tx, removing itself on exit.
        tokio::spawn(async move {
            struct CleanupGuard {
                sessions: Arc<Mutex<HashMap<String, Arc<Mutex<SplitSession>>>>>,
                closed: Arc<Mutex<HashMap<String, Instant>>>,
                sid: String,
            }
            impl Drop for CleanupGuard {
                fn drop(&mut self) {
                    if let Ok(mut map) = self.sessions.lock() {
                        map.remove(&self.sid);
                    }
                    if let Ok(mut c) = self.closed.lock() {
                        c.insert(self.sid.clone(), Instant::now());
                    }
                }
            }
            let _cleanup = CleanupGuard {
                sessions: sessions_map,
                closed: closed_map,
                sid: sid_owned,
            };

            let mut dec = FrameDecoder::new();
            let mut next_expected_seq: u64 = 0;
            let mut pending: BTreeMap<u64, Bytes> = BTreeMap::new();
            let mut pending_bytes: usize = 0;

            let push_ordered = |seq: u64,
                                chunk: Bytes,
                                next_seq: &mut u64,
                                pending: &mut BTreeMap<u64, Bytes>,
                                pending_bytes: &mut usize,
                                dec: &mut FrameDecoder|
             -> Result<(), ()> {
                if seq < *next_seq {
                    return Ok(()); // duplicate/retried older chunk
                }
                if seq == *next_seq {
                    dec.push(&chunk);
                    *next_seq = next_seq.saturating_add(1);
                    while let Some(next_chunk) = pending.remove(next_seq) {
                        *pending_bytes = pending_bytes.saturating_sub(next_chunk.len());
                        dec.push(&next_chunk);
                        *next_seq = next_seq.saturating_add(1);
                    }
                } else {
                    if pending.len() >= MAX_SPLIT_PENDING_CHUNKS
                        || pending_bytes.saturating_add(chunk.len()) > MAX_SPLIT_PENDING_BYTES
                    {
                        return Err(());
                    }
                    if let Some(old) = pending.insert(seq, chunk.clone()) {
                        *pending_bytes = pending_bytes.saturating_sub(old.len());
                    }
                    *pending_bytes = pending_bytes.saturating_add(chunk.len());
                }
                Ok(())
            };

            // 1. Wait for opening frame containing [VERSION][CMD_TCP_CONNECT][TargetAddr] (15s total deadline)
            let open_deadline = Instant::now() + Duration::from_secs(15);
            let target = 'wait_open: loop {
                let remaining = open_deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return;
                }
                let Ok(Some((seq, chunk))) =
                    tokio::time::timeout(remaining, up_rx.recv()).await
                else {
                    return;
                };
                if push_ordered(
                    seq,
                    chunk,
                    &mut next_expected_seq,
                    &mut pending,
                    &mut pending_bytes,
                    &mut dec,
                )
                .is_err()
                {
                    return;
                }
                loop {
                    match dec.next_frame() {
                        Ok(Some((flags, payload))) => {
                            if flags == FRAME_DATA
                                && payload.len() >= 2
                                && payload[0] == VEIL_PROTO_VERSION
                                && payload[1] == CMD_TCP_CONNECT
                            {
                                if let Ok((target, _)) = TargetAddr::decode(&payload[2..]) {
                                    break 'wait_open target;
                                }
                            }
                        }
                        Ok(None) => break,
                        Err(_) => return,
                    }
                }
            };

            let mut down_padder = SmartPadder::new(padding_enabled);
            let remote = match connect_target_tcp(&shared_worker, &target).await {
                Ok(s) => s,
                Err(code) => {
                    let mut out = BytesMut::new();
                    down_padder.encode_data(FRAME_DATA, &[code], &mut out);
                    let _ = down_tx.send(out.freeze()).await;
                    return;
                }
            };

            // Send STATUS_OK
            {
                let mut out = BytesMut::new();
                down_padder.encode_data(FRAME_DATA, &[STATUS_OK], &mut out);
                if down_tx.send(out.freeze()).await.is_err() {
                    return;
                }
            }

            let (mut rem_r, mut rem_w) = remote.into_split();

            // Drain any leftover frames already in `dec`
            let mut already_closed = false;
            loop {
                match dec.next_frame() {
                    Ok(Some((FRAME_DATA, payload))) => {
                        if !payload.is_empty() && rem_w.write_all(&payload).await.is_err() {
                            already_closed = true;
                            break;
                        }
                    }
                    Ok(Some((FRAME_CLOSE, _))) => {
                        already_closed = true;
                        break;
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => break,
                    Err(_) => return,
                }
            }

            let up_pump = tokio::spawn(async move {
                if already_closed {
                    let _ = rem_w.shutdown().await;
                    return;
                }
                while let Some((seq, chunk)) = up_rx.recv().await {
                    if push_ordered(
                        seq,
                        chunk,
                        &mut next_expected_seq,
                        &mut pending,
                        &mut pending_bytes,
                        &mut dec,
                    )
                    .is_err()
                    {
                        return;
                    }
                    loop {
                        match dec.next_frame() {
                            Ok(Some((FRAME_DATA, payload))) => {
                                if !payload.is_empty() && rem_w.write_all(&payload).await.is_err() {
                                    return;
                                }
                            }
                            Ok(Some((FRAME_CLOSE, _))) => {
                                let _ = rem_w.shutdown().await;
                                return;
                            }
                            Ok(Some(_)) => {}
                            Ok(None) => break,
                            Err(_) => return,
                        }
                    }
                }
                let _ = rem_w.shutdown().await;
            });

            // Remote TCP -> down_tx (to Split-HTTP GET response body)
            let mut buf = vec![0u8; 32768];
            let mut out = BytesMut::with_capacity(32768 + 512);
            loop {
                match rem_r.read(&mut buf).await {
                    Ok(0) => {
                        out.clear();
                        down_padder.encode_data(FRAME_CLOSE, &[], &mut out);
                        let _ = down_tx.send(out.split().freeze()).await;
                        break;
                    }
                    Ok(n) => {
                        out.clear();
                        down_padder.encode_data(FRAME_DATA, &buf[..n], &mut out);
                        if down_tx.send(out.split().freeze()).await.is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            up_pump.abort();
        });

        let sess = Arc::new(Mutex::new(SplitSession {
            created_at: Instant::now(),
            up_tx,
            down_rx: Some(down_rx),
        }));
        map.insert(sid.to_string(), sess.clone());
        Some(sess)
    }

    fn remove_split_session(&self, sid: &str) {
        if let Ok(mut map) = self.split_sessions.lock() {
            map.remove(sid);
        }
        if let Ok(mut c) = self.closed_split_sids.lock() {
            c.insert(sid.to_string(), Instant::now());
        }
    }
}

fn load_or_generate_tls(
    cfg: &VeilServerConfig,
) -> Result<(Vec<CertificateDer<'static>>, PrivateKeyDer<'static>, String), String> {
    let cert_path = cfg.cert_pem_path.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let key_path = cfg.key_pem_path.as_deref().map(str::trim).filter(|s| !s.is_empty());
    match (cert_path, key_path) {
        (Some(cert_path), Some(key_path)) => {
            let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_file_iter(cert_path)
                .map_err(|e| format!("Failed reading cert PEM '{}': {}", cert_path, e))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| format!("Invalid cert PEM '{}': {}", cert_path, e))?;
            if certs.is_empty() {
                return Err(format!("No certificates found in '{}'", cert_path));
            }
            let key = PrivateKeyDer::from_pem_file(key_path)
                .map_err(|e| format!("Failed reading key PEM '{}': {}", key_path, e))?;
            let fp = crate::veil_core::cert_sha256_hex(&certs[0]);
            return Ok((certs, key, fp));
        }
        (Some(_), None) | (None, Some(_)) => {
            return Err("Both --cert and --key must be specified together".to_string());
        }
        (None, None) => {}
    }
    generate_self_signed_tls_material(&cfg.sni)
}

/// Starts the unified Veil (QUIC/H3 + Stealth H2) & Obscure (H2 + Split-HTTP) server.
pub async fn start_veil_server(cfg: VeilServerConfig) -> Result<RunningVeilServer, String> {
    let secret = decode_veil_secret(&cfg.secret)?;
    let (certs, key, cert_sha256) = load_or_generate_tls(&cfg)?;
    let stop_flag = Arc::new(AtomicBool::new(false));

    let shared = Arc::new(ServerShared {
        secret,
        mode: cfg.mode,
        block_ru: cfg.block_ru,
        padding: cfg.padding,
        allow_private_targets: cfg.allow_private_targets,
        replay: ReplayCache::new(),
        dns_cache: DnsCache::new(),
        domain_filter: DomainFilterCache::new(),
        split_sessions: Arc::new(Mutex::new(HashMap::new())),
        closed_split_sids: Arc::new(Mutex::new(HashMap::new())),
    });

    // 1. Bind TCP listener (TLS 1.3 + HTTP/2 + HTTP/1.1 Web Facade)
    let tcp_listener = TcpListener::bind(cfg.listen_addr)
        .await
        .map_err(|e| format!("TCP bind {} failed: {}", cfg.listen_addr, e))?;
    let tcp_addr = tcp_listener
        .local_addr()
        .map_err(|e| format!("TCP local_addr failed: {}", e))?;

    let h2_tls_cfg = build_server_tls_config(
        certs.clone(),
        key.clone_key(),
        &[b"h2", b"http/1.1"],
    )?;
    let tls_acceptor = TlsAcceptor::from(Arc::new(h2_tls_cfg));

    // Spawn TCP accept loop
    let tcp_shared = shared.clone();
    let tcp_stop = stop_flag.clone();
    tokio::spawn(async move {
        loop {
            if tcp_stop.load(Ordering::Relaxed) {
                break;
            }
            let accepted =
                tokio::time::timeout(Duration::from_millis(250), tcp_listener.accept()).await;
            let (stream, _peer) = match accepted {
                Ok(Ok(pair)) => pair,
                Ok(Err(_)) => continue,
                Err(_) => continue,
            };
            let _ = stream.set_nodelay(true);
            let acc = tls_acceptor.clone();
            let sh = tcp_shared.clone();
            tokio::spawn(async move {
                let tls_stream = match tokio::time::timeout(Duration::from_secs(10), acc.accept(stream)).await {
                    Ok(Ok(s)) => s,
                    _ => return,
                };
                let alpn = tls_stream
                    .get_ref()
                    .1
                    .alpn_protocol()
                    .map(|p| p.to_vec())
                    .unwrap_or_default();

                if alpn.as_slice() == b"h2" {
                    handle_h2_connection(tls_stream, sh).await;
                } else {
                    serve_http1_decoy(tls_stream).await;
                }
            });
        }
    });

    // 2. Bind UDP QUIC listener (if enabled and mode != ObscureOnly)
    let udp_addr = if cfg.enable_udp_quic && cfg.mode != VeilServerMode::ObscureOnly {
        // Bind to exact same port as TCP so Veil runs on a single unified port (e.g. 443 UDP+TCP)
        let udp_bind = SocketAddr::new(tcp_addr.ip(), tcp_addr.port());
        let quic_tls_cfg = build_server_tls_config(certs, key, &[b"h3"])?;
        let quic_crypto = QuicServerConfig::try_from(quic_tls_cfg)
            .map_err(|e| format!("QUIC server TLS error: {}", e))?;

        let mut transport = TransportConfig::default();
        transport.congestion_controller_factory(Arc::new(quinn::congestion::BbrConfig::default()));
        transport.datagram_receive_buffer_size(Some(2 * 1024 * 1024));
        transport.datagram_send_buffer_size(2 * 1024 * 1024);
        transport.max_concurrent_bidi_streams(256u32.into());
        transport.max_concurrent_uni_streams(64u32.into());
        if let Ok(idle) = Duration::from_secs(60).try_into() {
            transport.max_idle_timeout(Some(idle));
        }

        let mut server_cfg = QuinnServerConfig::with_crypto(Arc::new(quic_crypto));
        server_cfg.transport_config(Arc::new(transport));

        let endpoint = Endpoint::server(server_cfg, udp_bind)
            .map_err(|e| format!("QUIC UDP bind {} failed: {}", udp_bind, e))?;
        let bound_udp = endpoint
            .local_addr()
            .map_err(|e| format!("QUIC local_addr error: {}", e))?;

        let q_shared = shared.clone();
        let q_stop = stop_flag.clone();
        tokio::spawn(async move {
            loop {
                if q_stop.load(Ordering::Relaxed) {
                    endpoint.close(0u32.into(), b"shutdown");
                    break;
                }
                let incoming_opt =
                    tokio::time::timeout(Duration::from_millis(250), endpoint.accept()).await;
                let incoming = match incoming_opt {
                    Ok(Some(inc)) => inc,
                    Ok(None) => break,
                    Err(_) => continue,
                };
                let sh = q_shared.clone();
                tokio::spawn(async move {
                    if let Ok(conn) = incoming.await {
                        handle_quic_connection(conn, sh).await;
                    }
                });
            }
        });

        Some(bound_udp)
    } else {
        None
    };

    Ok(RunningVeilServer {
        tcp_addr,
        udp_addr,
        cert_sha256,
        stop_flag,
    })
}

async fn serve_http1_decoy(mut tls: tokio_rustls::server::TlsStream<TcpStream>) {
    let mut req_buf = [0u8; 2048];
    let _ = tokio::time::timeout(Duration::from_secs(5), tls.read(&mut req_buf)).await;
    let body = DECOY_HTML_PAGE.as_bytes();
    let resp = format!(
        "HTTP/1.1 200 OK\r\nServer: nginx/1.26.2\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: public, max-age=300\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = tls.write_all(resp.as_bytes()).await;
    let _ = tls.write_all(body).await;
    let _ = tls.shutdown().await;
}

async fn send_h2_decoy(mut respond: server::SendResponse<Bytes>) {
    let body = Bytes::from_static(DECOY_HTML_PAGE.as_bytes());
    let resp = Response::builder()
        .status(StatusCode::OK)
        .header("server", "nginx/1.26.2")
        .header("content-type", "text/html; charset=utf-8")
        .header("cache-control", "public, max-age=300")
        .body(())
        .unwrap();
    if let Ok(mut send) = respond.send_response(resp, false) {
        let _ = h2_send_all(&mut send, body, true).await;
    }
}

async fn handle_h2_connection(
    tls: tokio_rustls::server::TlsStream<TcpStream>,
    shared: Arc<ServerShared>,
) {
    let mut builder = server::Builder::new();
    builder
        .initial_window_size(1024 * 1024)
        .initial_connection_window_size(4 * 1024 * 1024)
        .max_frame_size(16384);

    let mut conn = match tokio::time::timeout(Duration::from_secs(10), builder.handshake(tls)).await
    {
        Ok(Ok(c)) => c,
        _ => return,
    };

    while let Some(stream_res) = conn.accept().await {
        let (req, respond) = match stream_res {
            Ok(pair) => pair,
            Err(_) => break,
        };
        let sh = shared.clone();
        tokio::spawn(async move {
            handle_h2_request(req, respond, sh).await;
        });
    }
}

async fn handle_h2_request(
    req: http::Request<h2::RecvStream>,
    mut respond: server::SendResponse<Bytes>,
    shared: Arc<ServerShared>,
) {
    let allowed = shared.allowed_h2_modes();
    let token_val = req
        .headers()
        .get(AUTH_HEADER_NAME)
        .or_else(|| req.headers().get(AUTH_HEADER_NAME_ALT))
        .and_then(|v| v.to_str().ok());

    let matched_mode = match token_val {
        Some(val) => match shared.replay.verify_header_value(&shared.secret, &allowed, val) {
            Ok(m) => m,
            Err(_) => {
                // Invalid or replayed auth -> silently serve genuine HTTPS web decoy!
                send_h2_decoy(respond).await;
                return;
            }
        },
        None => {
            send_h2_decoy(respond).await;
            return;
        }
    };

    let method = req.method().clone();
    let path = req.uri().path().to_string();

    if matched_mode == MODE_OBSCURE_SPLIT {
        handle_split_http_request(method, &path, req.into_body(), respond, shared).await;
        return;
    }

    // Standard full-duplex H2 tunnel stream (Veil Stealth Fallback or Obscure H2)
    let mut recv_body = req.into_body();
    let mut dec = FrameDecoder::new();

    // 1. Read opening frame carrying [VERSION][CMD][TargetAddr?] (10s total deadline)
    let open_deadline = Instant::now() + Duration::from_secs(10);
    let open_payload = 'open: loop {
        let remaining = open_deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            send_h2_decoy(respond).await;
            return;
        }
        match tokio::time::timeout(remaining, recv_body.data()).await {
            Ok(Some(Ok(data))) => {
                let _ = recv_body.flow_control().release_capacity(data.len());
                dec.push(&data);
                loop {
                    match dec.next_frame() {
                        Ok(Some((FRAME_DATA, payload))) => break 'open payload,
                        Ok(Some(_)) => {}
                        Ok(None) => break,
                        Err(_) => {
                            send_h2_decoy(respond).await;
                            return;
                        }
                    }
                }
            }
            _ => {
                send_h2_decoy(respond).await;
                return;
            }
        }
    };

    if open_payload.len() < 2 || open_payload[0] != VEIL_PROTO_VERSION {
        send_h2_decoy(respond).await;
        return;
    }

    let cmd = open_payload[1];
    let resp = Response::builder()
        .status(StatusCode::OK)
        .header("content-type", "application/octet-stream")
        .header("cache-control", "no-store")
        .body(())
        .unwrap();
    let mut send_stream = match respond.send_response(resp, false) {
        Ok(s) => s,
        Err(_) => return,
    };

    let mut padder = SmartPadder::new(shared.padding);

    match cmd {
        CMD_TCP_CONNECT => {
            let Ok((target, _)) = TargetAddr::decode(&open_payload[2..]) else {
                let mut out = BytesMut::new();
                padder.encode_data(FRAME_DATA, &[STATUS_ERR], &mut out);
                let _ = h2_send_all(&mut send_stream, out.freeze(), true).await;
                return;
            };
            let remote = match connect_target_tcp(&shared, &target).await {
                Ok(s) => s,
                Err(code) => {
                    let mut out = BytesMut::new();
                    padder.encode_data(FRAME_DATA, &[code], &mut out);
                    let _ = h2_send_all(&mut send_stream, out.freeze(), true).await;
                    return;
                }
            };

            // Send STATUS_OK
            {
                let mut out = BytesMut::new();
                padder.encode_data(FRAME_DATA, &[STATUS_OK], &mut out);
                if h2_send_all(&mut send_stream, out.freeze(), false)
                    .await
                    .is_err()
                {
                    return;
                }
            }

            let (mut rem_r, mut rem_w) = remote.into_split();

            // Drain any leftover client frames already decoded
            loop {
                match dec.next_frame() {
                    Ok(Some((FRAME_DATA, payload))) => {
                        if !payload.is_empty() && rem_w.write_all(&payload).await.is_err() {
                            return;
                        }
                    }
                    Ok(Some((FRAME_CLOSE, _))) => {
                        let _ = rem_w.shutdown().await;
                        return;
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => break,
                    Err(_) => return,
                }
            }

            let up_task = tokio::spawn(async move {
                while let Some(chunk_res) = recv_body.data().await {
                    let data = match chunk_res {
                        Ok(d) => d,
                        Err(_) => break,
                    };
                    let _ = recv_body.flow_control().release_capacity(data.len());
                    dec.push(&data);
                    loop {
                        match dec.next_frame() {
                            Ok(Some((FRAME_DATA, payload))) => {
                                if !payload.is_empty() && rem_w.write_all(&payload).await.is_err() {
                                    return;
                                }
                            }
                            Ok(Some((FRAME_CLOSE, _))) => {
                                let _ = rem_w.shutdown().await;
                                return;
                            }
                            Ok(Some(_)) => {}
                            Ok(None) => break,
                            Err(_) => return,
                        }
                    }
                }
                let _ = rem_w.shutdown().await;
            });

            let mut buf = vec![0u8; 32768];
            let mut out = BytesMut::with_capacity(32768 + 512);
            loop {
                match rem_r.read(&mut buf).await {
                    Ok(0) => {
                        out.clear();
                        padder.encode_data(FRAME_CLOSE, &[], &mut out);
                        let _ = h2_send_all(&mut send_stream, out.split().freeze(), true).await;
                        break;
                    }
                    Ok(n) => {
                        out.clear();
                        padder.encode_data(FRAME_DATA, &buf[..n], &mut out);
                        if h2_send_all(&mut send_stream, out.split().freeze(), false)
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            up_task.abort();
        }
        CMD_UDP_RELAY => {
            let Some((sock_v4, sock_v6)) = bind_udp_pair().await else {
                let mut out = BytesMut::new();
                padder.encode_data(FRAME_DATA, &[STATUS_ERR], &mut out);
                let _ = h2_send_all(&mut send_stream, out.freeze(), true).await;
                return;
            };

            {
                let mut out = BytesMut::new();
                padder.encode_data(FRAME_DATA, &[STATUS_OK], &mut out);
                if h2_send_all(&mut send_stream, out.freeze(), false)
                    .await
                    .is_err()
                {
                    return;
                }
            }

            let (tx_ret, mut rx_ret) = mpsc::channel::<(SocketAddr, Bytes)>(256);
            let mut ret_tasks = Vec::new();
            for s_opt in [sock_v4.clone(), sock_v6.clone()] {
                if let Some(s) = s_opt {
                    let tx_c = tx_ret.clone();
                    ret_tasks.push(tokio::spawn(async move {
                        let mut buf = vec![0u8; 65535];
                        while let Ok(Ok((n, src_sa))) =
                            tokio::time::timeout(Duration::from_secs(90), s.recv_from(&mut buf)).await
                        {
                            if tx_c.send((src_sa, Bytes::copy_from_slice(&buf[..n]))).await.is_err() {
                                break;
                            }
                        }
                    }));
                }
            }
            drop(tx_ret);

            let shared_up = shared.clone();
            let up_task = tokio::spawn(async move {
                while let Some(chunk_res) = recv_body.data().await {
                    let data = match chunk_res {
                        Ok(d) => d,
                        Err(_) => break,
                    };
                    let _ = recv_body.flow_control().release_capacity(data.len());
                    dec.push(&data);
                    loop {
                        match dec.next_frame() {
                            Ok(Some((FRAME_UDP, payload))) => {
                                if let Ok((target, udp_data)) = decode_udp_frame_payload(&payload) {
                                    if shared_up.is_target_blocked(&target) {
                                        continue;
                                    }
                                    if let Ok(dst_sa) = shared_up
                                        .dns_cache
                                        .resolve(&target, shared_up.allow_private_targets)
                                        .await
                                    {
                                        let sock_ref = if dst_sa.is_ipv4() {
                                            sock_v4.as_ref()
                                        } else {
                                            sock_v6.as_ref()
                                        };
                                        if let Some(sock) = sock_ref {
                                            let _ = sock.send_to(&udp_data, dst_sa).await;
                                        }
                                    }
                                }
                            }
                            Ok(Some((FRAME_CLOSE, _))) => return,
                            Ok(Some(_)) => {}
                            Ok(None) => break,
                            Err(_) => return,
                        }
                    }
                }
            });

            let mut out = BytesMut::with_capacity(4096);
            while let Ok(Some((src_sa, payload))) =
                tokio::time::timeout(Duration::from_secs(90), rx_ret.recv()).await
            {
                let src_target = match src_sa {
                    SocketAddr::V4(v4) => TargetAddr::Ipv4(*v4.ip(), v4.port()),
                    SocketAddr::V6(v6) => TargetAddr::Ipv6(*v6.ip(), v6.port()),
                };
                let encoded = encode_udp_frame_payload(&src_target, &payload);
                if encoded.len() > crate::veil_core::MAX_FRAME_PAYLOAD {
                    continue;
                }
                out.clear();
                padder.encode_data(FRAME_UDP, &encoded, &mut out);
                if h2_send_all(&mut send_stream, out.split().freeze(), false)
                    .await
                    .is_err()
                {
                    break;
                }
            }
            up_task.abort();
            for t in ret_tasks {
                t.abort();
            }
        }
        _ => {
            let mut out = BytesMut::new();
            padder.encode_data(FRAME_DATA, &[STATUS_ERR], &mut out);
            let _ = h2_send_all(&mut send_stream, out.freeze(), true).await;
        }
    }
}

async fn handle_split_http_request(
    method: Method,
    path: &str,
    mut recv_body: h2::RecvStream,
    mut respond: server::SendResponse<Bytes>,
    shared: Arc<ServerShared>,
) {
    // Parse /cdn/v1/feed/<sid> (GET) or /api/v2/events/<sid>/<seq> (POST)
    if method == Method::GET {
        let Some(sid) = path.rsplit('/').next().filter(|s| !s.is_empty()) else {
            send_h2_decoy(respond).await;
            return;
        };
        let Some(sess) = shared.get_or_create_split_session(sid) else {
            send_h2_decoy(respond).await;
            return;
        };
        let down_rx_opt = sess.lock().ok().and_then(|mut g| g.down_rx.take());
        let Some(mut down_rx) = down_rx_opt else {
            send_h2_decoy(respond).await;
            return;
        };

        let resp = Response::builder()
            .status(StatusCode::OK)
            .header("content-type", "application/octet-stream")
            .header("cache-control", "no-store")
            .body(())
            .unwrap();
        let mut send_stream = match respond.send_response(resp, false) {
            Ok(s) => s,
            Err(_) => {
                shared.remove_split_session(sid);
                return;
            }
        };

        while let Some(chunk) = down_rx.recv().await {
            if h2_send_all(&mut send_stream, chunk, false).await.is_err() {
                break;
            }
        }
        let _ = h2_send_all(&mut send_stream, Bytes::new(), true).await;
        shared.remove_split_session(sid);
    } else if method == Method::POST {
        let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        if parts.len() < 2 {
            send_h2_decoy(respond).await;
            return;
        }
        let seq_str = parts[parts.len() - 1];
        let sid = parts[parts.len() - 2];
        let Ok(seq) = seq_str.parse::<u64>() else {
            send_h2_decoy(respond).await;
            return;
        };

        let mut body = BytesMut::new();
        let body_deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let remaining = body_deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return;
            }
            match tokio::time::timeout(remaining, recv_body.data()).await {
                Ok(Some(Ok(data))) => {
                    let _ = recv_body.flow_control().release_capacity(data.len());
                    body.extend_from_slice(&data);
                    if body.len() > 256 * 1024 {
                        return;
                    }
                }
                Ok(None) => break,
                _ => return,
            }
        }

        let Some(sess) = shared.get_or_create_split_session(sid) else {
            return;
        };
        let up_tx_opt = sess.lock().ok().map(|g| g.up_tx.clone());
        if let Some(up_tx) = up_tx_opt {
            let _ = up_tx.send((seq, body.freeze())).await;
        }

        let resp = Response::builder()
            .status(StatusCode::OK)
            .header("content-type", "application/json")
            .body(())
            .unwrap();
        if let Ok(mut send) = respond.send_response(resp, false) {
            let _ = h2_send_all(&mut send, Bytes::from_static(b"{\"ok\":true}"), true).await;
        }
    } else {
        send_h2_decoy(respond).await;
    }
}

async fn handle_quic_connection(conn: quinn::Connection, shared: Arc<ServerShared>) {
    // 1. First bidirectional stream MUST authenticate the QUIC session
    let (mut auth_send, mut auth_recv) =
        match tokio::time::timeout(Duration::from_secs(6), conn.accept_bi()).await {
            Ok(Ok(pair)) => pair,
            _ => {
                conn.close(0u32.into(), b"idle");
                return;
            }
        };

    let mut token = [0u8; crate::veil_core::AUTH_TOKEN_LEN];
    if tokio::time::timeout(Duration::from_secs(5), auth_recv.read_exact(&mut token))
        .await
        .ok()
        .and_then(|r| r.ok())
        .is_none()
    {
        conn.close(0x0100u32.into(), b"h3");
        return;
    }

    if shared
        .replay
        .verify_token(&shared.secret, &[MODE_VEIL_QUIC], &token)
        .is_err()
    {
        let _ = auth_send.write_all(&[STATUS_ERR]).await;
        let _ = auth_send.finish();
        conn.close(0x0100u32.into(), b"h3");
        return;
    }

    if auth_send.write_all(&[STATUS_OK]).await.is_err() {
        return;
    }
    let _ = auth_send.finish();

    // 2. Spawn QUIC RFC 9221 DATAGRAM UDP relay handler for this connection
    let dgram_conn = conn.clone();
    let dgram_shared = shared.clone();
    let dgram_task = tokio::spawn(async move {
        let sockets: Arc<Mutex<HashMap<u32, (Option<Arc<UdpSocket>>, Option<Arc<UdpSocket>>)>>> =
            Arc::new(Mutex::new(HashMap::new()));
        loop {
            let pkt = match dgram_conn.read_datagram().await {
                Ok(p) => p,
                Err(_) => break,
            };
            let Ok((flow_id, target, payload)) = decode_quic_udp_datagram(&pkt) else {
                continue;
            };
            if dgram_shared.is_target_blocked(&target) {
                continue;
            }
            let Ok(dst_sa) = dgram_shared
                .dns_cache
                .resolve(&target, dgram_shared.allow_private_targets)
                .await
            else {
                continue;
            };
            let existing = sockets.lock().ok().and_then(|g| g.get(&flow_id).cloned());
            let pair = if let Some(p) = existing {
                p
            } else {
                if sockets.lock().map(|g| g.len() >= 256).unwrap_or(true) {
                    continue;
                }
                let Some(bound_pair) = bind_udp_pair().await else {
                    continue;
                };
                if let Ok(mut g) = sockets.lock() {
                    g.insert(flow_id, bound_pair.clone());
                }

                // Spawn return path readers (IPv4 + IPv6) for this UDP flow
                for s_opt in [bound_pair.0.clone(), bound_pair.1.clone()] {
                    if let Some(ret_sock) = s_opt {
                        let ret_conn = dgram_conn.clone();
                        let ret_sockets = sockets.clone();
                        tokio::spawn(async move {
                            let mut buf = vec![0u8; 65535];
                            while let Ok(Ok((n, src_sa))) = tokio::time::timeout(
                                Duration::from_secs(60),
                                ret_sock.recv_from(&mut buf),
                            )
                            .await
                            {
                                let src_target = match src_sa {
                                    SocketAddr::V4(v4) => TargetAddr::Ipv4(*v4.ip(), v4.port()),
                                    SocketAddr::V6(v6) => TargetAddr::Ipv6(*v6.ip(), v6.port()),
                                };
                                let dgram = encode_quic_udp_datagram(flow_id, &src_target, &buf[..n]);
                                match ret_conn.send_datagram(dgram) {
                                    Ok(()) => {}
                                    Err(quinn::SendDatagramError::TooLarge) => continue,
                                    Err(_) => break,
                                }
                            }
                            if let Ok(mut g) = ret_sockets.lock() {
                                g.remove(&flow_id);
                            }
                        });
                    }
                }

                bound_pair
            };

            let sock_ref = if dst_sa.is_ipv4() {
                pair.0.as_ref()
            } else {
                pair.1.as_ref()
            };
            if let Some(sock) = sock_ref {
                let _ = sock.send_to(&payload, dst_sa).await;
            }
        }
    });

    // 3. Accept multiplexed bidirectional TCP streams
    while let Ok((q_send, q_recv)) = conn.accept_bi().await {
        let sh = shared.clone();
        tokio::spawn(async move {
            handle_quic_tcp_stream(q_send, q_recv, sh).await;
        });
    }
    dgram_task.abort();
}

async fn handle_quic_tcp_stream(
    mut q_send: quinn::SendStream,
    mut q_recv: quinn::RecvStream,
    shared: Arc<ServerShared>,
) {
    let mut padder = SmartPadder::new(shared.padding);
    let open = match tokio::time::timeout(Duration::from_secs(10), read_frame_async(&mut q_recv))
        .await
    {
        Ok(Ok(Some((FRAME_DATA, payload)))) => payload,
        _ => return,
    };

    if open.len() < 2 || open[0] != VEIL_PROTO_VERSION || open[1] != CMD_TCP_CONNECT {
        let _ = write_framed_async(&mut q_send, &mut padder, FRAME_DATA, &[STATUS_ERR]).await;
        let _ = q_send.finish();
        return;
    }

    let Ok((target, _)) = TargetAddr::decode(&open[2..]) else {
        let _ = write_framed_async(&mut q_send, &mut padder, FRAME_DATA, &[STATUS_ERR]).await;
        let _ = q_send.finish();
        return;
    };

    let remote = match connect_target_tcp(&shared, &target).await {
        Ok(s) => s,
        Err(code) => {
            let _ = write_framed_async(&mut q_send, &mut padder, FRAME_DATA, &[code]).await;
            let _ = q_send.finish();
            return;
        }
    };

    if write_framed_async(&mut q_send, &mut padder, FRAME_DATA, &[STATUS_OK])
        .await
        .is_err()
    {
        return;
    }

    let (mut rem_r, mut rem_w) = remote.into_split();

    let up_task = tokio::spawn(async move {
        loop {
            match read_frame_async(&mut q_recv).await {
                Ok(Some((FRAME_DATA, payload))) => {
                    if !payload.is_empty() && rem_w.write_all(&payload).await.is_err() {
                        break;
                    }
                }
                Ok(Some((FRAME_CLOSE, _))) | Ok(None) => break,
                Ok(Some((FRAME_KEEPALIVE, _))) | Ok(Some(_)) => {}
                Err(_) => break,
            }
        }
        let _ = rem_w.shutdown().await;
    });

    let mut buf = vec![0u8; 32768];
    loop {
        match rem_r.read(&mut buf).await {
            Ok(0) => {
                let _ = write_framed_async(&mut q_send, &mut padder, FRAME_CLOSE, &[]).await;
                let _ = q_send.finish();
                break;
            }
            Ok(n) => {
                if write_framed_async(&mut q_send, &mut padder, FRAME_DATA, &buf[..n])
                    .await
                    .is_err()
                {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    up_task.abort();
}

// ---------------------------------------------------------------------------
// End-to-End Verification Tests (Veil QUIC + Fallback + Obscure H2 + Split-HTTP + Facade)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::obscure::{start_obscure_client_tunnel, ObscureConfig, ObscureMode};
    use crate::veil::{start_veil_client_tunnel, VeilConfig};
    use crate::veil_core::{
        build_auth_header_value, build_client_tls_config, generate_veil_secret, parse_server_name,
    };
    use std::collections::VecDeque;

    async fn spawn_tcp_echo_server() -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 16384];
                    loop {
                        match s.read(&mut buf).await {
                            Ok(0) | Err(_) => break,
                            Ok(n) => {
                                if s.write_all(&buf[..n]).await.is_err() {
                                    break;
                                }
                            }
                        }
                    }
                });
            }
        });
        addr
    }

    async fn spawn_udp_echo_server() -> SocketAddr {
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let addr = sock.local_addr().unwrap();
        tokio::spawn(async move {
            let mut buf = vec![0u8; 4096];
            while let Ok((n, peer)) = sock.recv_from(&mut buf).await {
                let _ = sock.send_to(&buf[..n], peer).await;
            }
        });
        addr
    }

    async fn socks5_tcp_roundtrip(socks_port: u16, target: SocketAddr, payload: &[u8]) -> Vec<u8> {
        let mut s = TcpStream::connect(("127.0.0.1", socks_port))
            .await
            .unwrap();
        s.write_all(&[0x05, 0x01, 0x00]).await.unwrap();
        let mut resp = [0u8; 2];
        s.read_exact(&mut resp).await.unwrap();
        assert_eq!(resp, [0x05, 0x00]);

        let mut req = vec![0x05, 0x01, 0x00, 0x01];
        if let SocketAddr::V4(v4) = target {
            req.extend_from_slice(&v4.ip().octets());
            req.extend_from_slice(&v4.port().to_be_bytes());
        }
        s.write_all(&req).await.unwrap();
        let mut reply = [0u8; 10];
        s.read_exact(&mut reply).await.unwrap();
        assert_eq!(reply[1], 0x00, "SOCKS5 CONNECT failed: {:?}", reply);

        let payload_copy = payload.to_vec();
        let (mut r, mut w) = s.into_split();
        let writer = tokio::spawn(async move {
            w.write_all(&payload_copy).await.unwrap();
            w.shutdown().await.unwrap();
        });
        let mut received = vec![0u8; payload.len()];
        r.read_exact(&mut received).await.unwrap();
        writer.await.unwrap();
        received
    }

    async fn socks5_udp_roundtrip(socks_port: u16, target: SocketAddr, payload: &[u8]) -> Vec<u8> {
        let mut ctrl = TcpStream::connect(("127.0.0.1", socks_port))
            .await
            .unwrap();
        ctrl.write_all(&[0x05, 0x01, 0x00]).await.unwrap();
        let mut resp = [0u8; 2];
        ctrl.read_exact(&mut resp).await.unwrap();
        assert_eq!(resp, [0x05, 0x00]);

        ctrl.write_all(&[0x05, 0x03, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
            .await
            .unwrap();
        let mut reply = [0u8; 10];
        ctrl.read_exact(&mut reply).await.unwrap();
        assert_eq!(reply[1], 0x00);
        let relay_port = u16::from_be_bytes([reply[8], reply[9]]);

        let cli_udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let mut pkt = vec![0x00, 0x00, 0x00, 0x01];
        if let SocketAddr::V4(v4) = target {
            pkt.extend_from_slice(&v4.ip().octets());
            pkt.extend_from_slice(&v4.port().to_be_bytes());
        }
        pkt.extend_from_slice(payload);
        cli_udp.send_to(&pkt, ("127.0.0.1", relay_port)).await.unwrap();

        let mut buf = vec![0u8; 4096];
        let (n, _) = tokio::time::timeout(Duration::from_secs(5), cli_udp.recv_from(&mut buf))
            .await
            .expect("UDP echo timeout")
            .unwrap();
        drop(ctrl);
        buf[10..n].to_vec()
    }

    #[tokio::test]
    async fn test_veil_quic_tcp_and_udp_end_to_end() {
        let secret = generate_veil_secret().unwrap();
        let srv = start_veil_server(VeilServerConfig {
            listen_addr: "127.0.0.1:0".parse().unwrap(),
            secret: secret.clone(),
            sni: "edge.neuroveil.local".to_string(),
            cert_pem_path: None,
            key_pem_path: None,
            mode: VeilServerMode::Dual,
            enable_udp_quic: true,
            block_ru: true,
            padding: true,
            allow_private_targets: true,
        })
        .await
        .unwrap();

        let tcp_echo = spawn_tcp_echo_server().await;
        let udp_echo = spawn_udp_echo_server().await;
        let logs = Arc::new(Mutex::new(VecDeque::new()));

        let client = start_veil_client_tunnel(
            VeilConfig {
                server_host: "127.0.0.1".to_string(),
                server_port: srv.tcp_addr.port(),
                sni: "edge.neuroveil.local".to_string(),
                secret,
                cert_sha256: Some(srv.cert_sha256.clone()),
                padding: true,
                auto_fallback: true,
                quic_timeout_ms: 2000,
                fallback_recovery_secs: 30,
            },
            logs,
        )
        .unwrap();

        // 256 KB TCP roundtrip over QUIC/H3 with Smart Padding
        let test_data: Vec<u8> = (0..262_144).map(|i| (i % 251) as u8).collect();
        let got_tcp = socks5_tcp_roundtrip(client.local_socks_port, tcp_echo, &test_data).await;
        assert_eq!(got_tcp, test_data);

        // UDP roundtrip over QUIC RFC 9221 DATAGRAM
        let udp_msg = b"VEIL-QUIC-DATAGRAM-PING-12345";
        let got_udp = socks5_udp_roundtrip(client.local_socks_port, udp_echo, udp_msg).await;
        assert_eq!(got_udp.as_slice(), udp_msg);

        let snap = client.snapshot();
        assert_eq!(snap.active_transport, "Veil QUIC/H3 (BBR)");
        assert_eq!(snap.fallback_count, 0);

        client.stop();
        srv.stop();
    }

    #[tokio::test]
    async fn test_veil_auto_stealth_fallback_when_udp_blocked() {
        let secret = generate_veil_secret().unwrap();
        // Server with UDP disabled simulates ISP/TSPU blocking UDP completely
        let srv = start_veil_server(VeilServerConfig {
            listen_addr: "127.0.0.1:0".parse().unwrap(),
            secret: secret.clone(),
            sni: "edge.neuroveil.local".to_string(),
            cert_pem_path: None,
            key_pem_path: None,
            mode: VeilServerMode::Dual,
            enable_udp_quic: false,
            block_ru: false,
            padding: true,
            allow_private_targets: true,
        })
        .await
        .unwrap();

        let tcp_echo = spawn_tcp_echo_server().await;
        let udp_echo = spawn_udp_echo_server().await;
        let logs = Arc::new(Mutex::new(VecDeque::new()));

        let client = start_veil_client_tunnel(
            VeilConfig {
                server_host: "127.0.0.1".to_string(),
                server_port: srv.tcp_addr.port(),
                sni: "edge.neuroveil.local".to_string(),
                secret,
                cert_sha256: Some(srv.cert_sha256.clone()),
                padding: true,
                auto_fallback: true,
                quic_timeout_ms: 500,
                fallback_recovery_secs: 60,
            },
            logs,
        )
        .unwrap();

        let test_data: Vec<u8> = (0..65_536).map(|i| ((i * 7) % 253) as u8).collect();
        let got_tcp = socks5_tcp_roundtrip(client.local_socks_port, tcp_echo, &test_data).await;
        assert_eq!(got_tcp, test_data);

        let udp_msg = b"VEIL-FALLBACK-UDP-OVER-H2";
        let got_udp = socks5_udp_roundtrip(client.local_socks_port, udp_echo, udp_msg).await;
        assert_eq!(got_udp.as_slice(), udp_msg);

        let snap = client.snapshot();
        assert_eq!(snap.active_transport, "Veil Stealth Fallback (TLS/H2)");
        assert!(snap.fallback_count >= 1);

        client.stop();
        srv.stop();
    }

    #[tokio::test]
    async fn test_obscure_h2_and_split_http_end_to_end() {
        let secret = generate_veil_secret().unwrap();
        let srv = start_veil_server(VeilServerConfig {
            listen_addr: "127.0.0.1:0".parse().unwrap(),
            secret: secret.clone(),
            sni: "cdn.neuroveil.local".to_string(),
            cert_pem_path: None,
            key_pem_path: None,
            mode: VeilServerMode::Dual,
            enable_udp_quic: false,
            block_ru: false,
            padding: true,
            allow_private_targets: true,
        })
        .await
        .unwrap();

        let tcp_echo = spawn_tcp_echo_server().await;
        let udp_echo = spawn_udp_echo_server().await;

        // 1. Obscure H2 Multiplex mode
        let h2_client = start_obscure_client_tunnel(
            ObscureConfig {
                server_host: "127.0.0.1".to_string(),
                server_port: srv.tcp_addr.port(),
                sni: "cdn.neuroveil.local".to_string(),
                secret: secret.clone(),
                cert_sha256: Some(srv.cert_sha256.clone()),
                mode: ObscureMode::H2Multiplex,
                relay_url: None,
                padding: true,
                pool_size: 3,
                split_chunk_kb: 10,
            },
            Arc::new(Mutex::new(VecDeque::new())),
        )
        .unwrap();

        let payload_h2: Vec<u8> = (0..131_072).map(|i| ((i * 13) % 241) as u8).collect();
        let got_h2 = socks5_tcp_roundtrip(h2_client.local_socks_port, tcp_echo, &payload_h2).await;
        assert_eq!(got_h2, payload_h2);

        let got_udp =
            socks5_udp_roundtrip(h2_client.local_socks_port, udp_echo, b"OBSCURE-H2-UDP").await;
        assert_eq!(got_udp.as_slice(), b"OBSCURE-H2-UDP");
        h2_client.stop();

        // 2. Obscure Split-HTTP mode (chunked < 10KB POST + GET stream)
        let split_client = start_obscure_client_tunnel(
            ObscureConfig {
                server_host: "127.0.0.1".to_string(),
                server_port: srv.tcp_addr.port(),
                sni: "cdn.neuroveil.local".to_string(),
                secret,
                cert_sha256: Some(srv.cert_sha256.clone()),
                mode: ObscureMode::SplitHttp,
                relay_url: None,
                padding: true,
                pool_size: 4,
                split_chunk_kb: 10,
            },
            Arc::new(Mutex::new(VecDeque::new())),
        )
        .unwrap();

        let payload_split: Vec<u8> = (0..98_304).map(|i| ((i * 17) % 239) as u8).collect();
        let got_split =
            socks5_tcp_roundtrip(split_client.local_socks_port, tcp_echo, &payload_split).await;
        assert_eq!(got_split, payload_split);
        split_client.stop();

        srv.stop();
    }

    #[tokio::test]
    async fn test_active_probing_facade_and_replay_rejection() {
        let secret = generate_veil_secret().unwrap();
        let srv = start_veil_server(VeilServerConfig {
            listen_addr: "127.0.0.1:0".parse().unwrap(),
            secret: secret.clone(),
            sni: "edge.neuroveil.local".to_string(),
            cert_pem_path: None,
            key_pem_path: None,
            mode: VeilServerMode::Dual,
            enable_udp_quic: false,
            block_ru: false,
            padding: true,
            allow_private_targets: true,
        })
        .await
        .unwrap();

        let tls_cfg = build_client_tls_config(&[b"h2"], Some(&srv.cert_sha256)).unwrap();
        let connector = tokio_rustls::TlsConnector::from(Arc::new(tls_cfg));
        let tcp = TcpStream::connect(srv.tcp_addr).await.unwrap();
        let tls = connector
            .connect(
                parse_server_name("edge.neuroveil.local", "127.0.0.1").unwrap(),
                tcp,
            )
            .await
            .unwrap();
        let (mut send_req, conn) = h2::client::handshake(tls).await.unwrap();
        tokio::spawn(async move {
            let _ = conn.await;
        });

        // 1. Unauthenticated probe -> must receive normal 200 OK HTML facade
        send_req = send_req.ready().await.unwrap();
        let req = http::Request::builder()
            .method(Method::GET)
            .uri("https://edge.neuroveil.local/")
            .body(())
            .unwrap();
        let (resp_fut, _) = send_req.send_request(req, true).unwrap();
        let resp = resp_fut.await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let mut body = resp.into_body();
        let mut html = Vec::new();
        while let Some(Ok(chunk)) = body.data().await {
            html.extend_from_slice(&chunk);
        }
        let html_str = String::from_utf8_lossy(&html);
        assert!(html_str.contains("Edge Content Delivery Node"));

        // 2. Replay attack test: send the exact same valid auth token twice
        let sec_raw = decode_veil_secret(&secret).unwrap();
        let token = build_auth_header_value(&sec_raw, MODE_OBSCURE_H2).unwrap();

        // First use (valid auth, closes immediately without open frame -> decoy)
        send_req = send_req.ready().await.unwrap();
        let r1 = http::Request::builder()
            .method(Method::POST)
            .uri("https://edge.neuroveil.local/api/v2/sync/stream")
            .header(AUTH_HEADER_NAME, token.as_str())
            .body(())
            .unwrap();
        let (f1, _) = send_req.send_request(r1, true).unwrap();
        let _ = f1.await;

        // Second use of SAME token -> must be rejected as replay into HTML decoy!
        send_req = send_req.ready().await.unwrap();
        let r2 = http::Request::builder()
            .method(Method::POST)
            .uri("https://edge.neuroveil.local/api/v2/sync/stream")
            .header(AUTH_HEADER_NAME, token.as_str())
            .body(())
            .unwrap();
        let (f2, _) = send_req.send_request(r2, true).unwrap();
        let resp2 = f2.await.unwrap();
        assert_eq!(resp2.status(), StatusCode::OK);
        let ct = resp2
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(ct.contains("text/html"), "Replayed token was not routed to HTML facade!");

        srv.stop();
    }
}
