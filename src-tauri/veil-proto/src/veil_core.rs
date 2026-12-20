use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use bytes::{BufMut, Bytes, BytesMut};
use ring::digest::{digest, SHA256};
use ring::hmac;
use ring::rand::{SecureRandom, SystemRandom};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, Error as TlsError, ServerConfig, SignatureScheme};
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::pin::Pin;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::mpsc;

pub const VEIL_PROTO_VERSION: u8 = 0x01;

pub const MODE_VEIL_QUIC: u8 = 0x01;
pub const MODE_VEIL_STEALTH_H2: u8 = 0x02;
pub const MODE_OBSCURE_H2: u8 = 0x03;
pub const MODE_OBSCURE_SPLIT: u8 = 0x04;

pub const CMD_TCP_CONNECT: u8 = 0x01;
pub const CMD_UDP_RELAY: u8 = 0x02;

pub const STATUS_OK: u8 = 0x00;
pub const STATUS_ERR: u8 = 0x01;
pub const STATUS_BLOCKED: u8 = 0x02;

pub const FRAME_DATA: u8 = 0x01;
pub const FRAME_PADDING: u8 = 0x02;
pub const FRAME_UDP: u8 = 0x03;
pub const FRAME_KEEPALIVE: u8 = 0x04;
pub const FRAME_CLOSE: u8 = 0x05;

pub const QUIC_DGRAM_MAGIC: u8 = 0x56; // 'V'
pub const MAX_FRAME_PAYLOAD: usize = 32768;
pub const MAX_FRAME_PADDING: usize = 512;
pub const AUTH_SLOT_SECS: u64 = 30;
pub const AUTH_MAX_DRIFT_SLOTS: u64 = 3; // +/- 90 seconds
pub const AUTH_TOKEN_LEN: usize = 48; // 8B slot + 16B nonce + 24B truncated HMAC

pub const AUTH_HEADER_NAME: &str = "x-nv-session";
pub const AUTH_HEADER_NAME_ALT: &str = "x-request-token";

pub const DECOY_H2_PATHS: &[&str] = &[
    "/api/v2/sync/stream",
    "/api/v2/telemetry/push",
    "/cdn/v1/assets/chunk",
    "/v1/events/ingest",
    "/static/metrics/feed",
];

pub const DECOY_HTML_PAGE: &str = r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Edge Cloud Gateway</title>
<style>
body{margin:0;font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif;background:#0f172a;color:#e2e8f0;display:flex;align-items:center;justify-content:center;min-height:100vh}
.card{background:#1e293b;border:1px solid #334155;border-radius:12px;padding:32px 40px;max-width:460px;text-align:center;box-shadow:0 20px 50px rgba(0,0,0,.35)}
h1{font-size:20px;margin:0 0 8px;color:#f8fafc}
p{font-size:14px;line-height:1.6;color:#94a3b8;margin:0}
.badge{display:inline-block;margin-top:18px;padding:4px 12px;border-radius:999px;background:#0f766e33;color:#2dd4bf;font-size:12px;font-weight:600}
</style>
</head>
<body>
<div class="card">
<h1>Edge Content Delivery Node</h1>
<p>Static asset distribution and telemetry edge endpoint. All systems are operating normally.</p>
<div class="badge">Status: Operational</div>
</div>
</body>
</html>"#;

/// Shared runtime telemetry for Veil & Obscure tunnels.
#[derive(Clone, Debug, Default)]
pub struct VeilTelemetry {
    pub protocol: String,
    pub active_transport: String,
    pub fallback_count: u64,
    pub streams_opened: u64,
    pub active_streams: u64,
    pub udp_packets_tx: u64,
    pub udp_packets_rx: u64,
    pub bytes_tx: u64,
    pub bytes_rx: u64,
    pub rtt_ms: Option<u64>,
    pub last_status: Option<String>,
}

/// Shared atomic counters + human-readable status snapshot.
#[derive(Clone)]
pub struct VeilMetrics {
    pub protocol: String,
    pub active_transport: Arc<Mutex<String>>,
    pub fallback_count: Arc<AtomicU64>,
    pub streams_opened: Arc<AtomicU64>,
    pub active_streams: Arc<AtomicU64>,
    pub udp_packets_tx: Arc<AtomicU64>,
    pub udp_packets_rx: Arc<AtomicU64>,
    pub bytes_tx: Arc<AtomicU64>,
    pub bytes_rx: Arc<AtomicU64>,
    pub rtt_ms: Arc<AtomicU64>,
    pub last_status: Arc<Mutex<Option<String>>>,
}

impl VeilMetrics {
    pub fn new(protocol: &str, initial_transport: &str) -> Self {
        Self {
            protocol: protocol.to_string(),
            active_transport: Arc::new(Mutex::new(initial_transport.to_string())),
            fallback_count: Arc::new(AtomicU64::new(0)),
            streams_opened: Arc::new(AtomicU64::new(0)),
            active_streams: Arc::new(AtomicU64::new(0)),
            udp_packets_tx: Arc::new(AtomicU64::new(0)),
            udp_packets_rx: Arc::new(AtomicU64::new(0)),
            bytes_tx: Arc::new(AtomicU64::new(0)),
            bytes_rx: Arc::new(AtomicU64::new(0)),
            rtt_ms: Arc::new(AtomicU64::new(0)),
            last_status: Arc::new(Mutex::new(None)),
        }
    }

    pub fn set_transport(&self, transport: &str) {
        if let Ok(mut guard) = self.active_transport.lock() {
            *guard = transport.to_string();
        }
    }

    pub fn set_status(&self, msg: impl Into<String>) {
        if let Ok(mut guard) = self.last_status.lock() {
            *guard = Some(msg.into());
        }
    }

    pub fn snapshot(&self) -> VeilTelemetry {
        let rtt = self.rtt_ms.load(Ordering::Relaxed);
        VeilTelemetry {
            protocol: self.protocol.clone(),
            active_transport: self
                .active_transport
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default(),
            fallback_count: self.fallback_count.load(Ordering::Relaxed),
            streams_opened: self.streams_opened.load(Ordering::Relaxed),
            active_streams: self.active_streams.load(Ordering::Relaxed),
            udp_packets_tx: self.udp_packets_tx.load(Ordering::Relaxed),
            udp_packets_rx: self.udp_packets_rx.load(Ordering::Relaxed),
            bytes_tx: self.bytes_tx.load(Ordering::Relaxed),
            bytes_rx: self.bytes_rx.load(Ordering::Relaxed),
            rtt_ms: if rtt > 0 { Some(rtt) } else { None },
            last_status: self.last_status.lock().ok().and_then(|g| g.clone()),
        }
    }
}

pub fn push_log(logs: &Arc<Mutex<VecDeque<String>>>, line: String) {
    if let Ok(mut guard) = logs.lock() {
        if guard.len() >= 400 {
            guard.pop_front();
        }
        guard.push_back(line);
    }
}

// ---------------------------------------------------------------------------
// Secret & Time-Bound HMAC-SHA256 Anti-Replay Authentication
// ---------------------------------------------------------------------------

pub fn generate_veil_secret() -> Result<String, String> {
    let rng = SystemRandom::new();
    let mut raw = [0u8; 32];
    rng.fill(&mut raw)
        .map_err(|_| "CSPRNG failure generating Veil secret".to_string())?;
    Ok(URL_SAFE_NO_PAD.encode(raw))
}

pub fn decode_veil_secret(secret_str: &str) -> Result<[u8; 32], String> {
    let trimmed = secret_str.trim();
    if trimmed.is_empty() {
        return Err("Veil/Obscure secret is empty".to_string());
    }
    if let Ok(bytes) = URL_SAFE_NO_PAD.decode(trimmed) {
        if bytes.len() == 32 {
            let mut out = [0u8; 32];
            out.copy_from_slice(&bytes);
            return Ok(out);
        }
    }
    // Deterministic SHA-256 KDF fallback if user entered a passphrase or hex string
    let digest_val = digest(&SHA256, trimmed.as_bytes());
    let mut out = [0u8; 32];
    out.copy_from_slice(digest_val.as_ref());
    Ok(out)
}

fn current_time_slot() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        / AUTH_SLOT_SECS
}

fn compute_auth_mac(secret: &[u8; 32], mode: u8, slot: u64, nonce: &[u8; 16]) -> [u8; 24] {
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret);
    let mut ctx = hmac::Context::with_key(&key);
    ctx.update(b"NV_VEIL_V1");
    ctx.update(&[mode]);
    ctx.update(&slot.to_be_bytes());
    ctx.update(nonce);
    let tag = ctx.sign();
    let mut out = [0u8; 24];
    out.copy_from_slice(&tag.as_ref()[..24]);
    out
}

pub fn build_auth_token(secret: &[u8; 32], mode: u8) -> Result<[u8; AUTH_TOKEN_LEN], String> {
    let rng = SystemRandom::new();
    let mut nonce = [0u8; 16];
    rng.fill(&mut nonce)
        .map_err(|_| "CSPRNG failure generating auth nonce".to_string())?;
    let slot = current_time_slot();
    let mac = compute_auth_mac(secret, mode, slot, &nonce);

    let mut token = [0u8; AUTH_TOKEN_LEN];
    token[0..8].copy_from_slice(&slot.to_be_bytes());
    token[8..24].copy_from_slice(&nonce);
    token[24..48].copy_from_slice(&mac);
    Ok(token)
}

pub fn build_auth_header_value(secret: &[u8; 32], mode: u8) -> Result<String, String> {
    let token = build_auth_token(secret, mode)?;
    Ok(URL_SAFE_NO_PAD.encode(token))
}

pub struct ReplayCache {
    seen: Mutex<HashMap<[u8; 16], Instant>>,
}

impl ReplayCache {
    pub fn new() -> Self {
        Self {
            seen: Mutex::new(HashMap::new()),
        }
    }

    /// Verifies a raw 48-byte token for the expected mode (or any allowed mode).
    /// Returns Ok(matched_mode) or Err on bad MAC, expired slot, or replay.
    pub fn verify_token(
        &self,
        secret: &[u8; 32],
        allowed_modes: &[u8],
        token: &[u8],
    ) -> Result<u8, &'static str> {
        if token.len() != AUTH_TOKEN_LEN {
            return Err("invalid token length");
        }
        let slot = u64::from_be_bytes(token[0..8].try_into().unwrap());
        let now_slot = current_time_slot();
        if slot.abs_diff(now_slot) > AUTH_MAX_DRIFT_SLOTS {
            return Err("expired timestamp slot");
        }
        let mut nonce = [0u8; 16];
        nonce.copy_from_slice(&token[8..24]);
        let recv_mac = &token[24..48];

        let mut matched_mode = None;
        for &m in allowed_modes {
            let expected = compute_auth_mac(secret, m, slot, &nonce);
            let diff = expected
                .iter()
                .zip(recv_mac.iter())
                .fold(0u8, |acc, (a, b)| acc | (a ^ b));
            if diff == 0 && matched_mode.is_none() {
                matched_mode = Some(m);
            }
        }
        let mode = matched_mode.ok_or("bad hmac")?;

        let now = Instant::now();
        let retention = Duration::from_secs((2 * AUTH_MAX_DRIFT_SLOTS + 2) * AUTH_SLOT_SECS);
        let mut guard = self.seen.lock().map_err(|_| "lock poisoned")?;
        if guard.len() > 2048 {
            guard.retain(|_, ts| now.duration_since(*ts) < retention);
        }
        if guard.contains_key(&nonce) {
            return Err("replayed nonce");
        }
        if guard.len() >= 50_000 {
            guard.retain(|_, ts| now.duration_since(*ts) < retention);
            if guard.len() >= 50_000 {
                return Err("replay cache saturated");
            }
        }
        guard.insert(nonce, now);
        Ok(mode)
    }

    pub fn verify_header_value(
        &self,
        secret: &[u8; 32],
        allowed_modes: &[u8],
        header_val: &str,
    ) -> Result<u8, &'static str> {
        let decoded = URL_SAFE_NO_PAD
            .decode(header_val.trim())
            .map_err(|_| "invalid base64")?;
        self.verify_token(secret, allowed_modes, &decoded)
    }
}

impl Default for ReplayCache {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Target Address Codec (SOCKS5-compatible ATYP encoding)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TargetAddr {
    Ipv4(Ipv4Addr, u16),
    Ipv6(Ipv6Addr, u16),
    Domain(String, u16),
}

impl TargetAddr {
    pub fn port(&self) -> u16 {
        match self {
            TargetAddr::Ipv4(_, p) | TargetAddr::Ipv6(_, p) | TargetAddr::Domain(_, p) => *p,
        }
    }

    pub fn to_host_port(&self) -> String {
        match self {
            TargetAddr::Ipv4(ip, p) => format!("{}:{}", ip, p),
            TargetAddr::Ipv6(ip, p) => format!("[{}]:{}", ip, p),
            TargetAddr::Domain(d, p) => format!("{}:{}", d, p),
        }
    }

    pub fn is_ru_domain(&self) -> bool {
        match self {
            TargetAddr::Domain(host, _) => Self::is_ru_host_str(host),
            _ => false,
        }
    }

    pub fn is_ru_host_str(host: &str) -> bool {
        let h = host.trim().trim_end_matches('.').to_lowercase();
        if h.is_empty() {
            return false;
        }
        const RU_TLDS: &[&str] = &["ru", "su", "xn--p1ai", "рф"];
        if RU_TLDS
            .iter()
            .any(|tld| h == *tld || h.ends_with(&format!(".{}", tld)))
        {
            return true;
        }
        const EXTRA_RU_DOMAINS: &[&str] = &[
            "vk.com",
            "vk.me",
            "vk.cc",
            "vkuservideo.net",
            "vkusercdn.net",
            "vk-cdn.net",
            "userapi.com",
            "mycdn.me",
            "yandex.net",
            "yandex.com",
            "yandex.by",
            "yandex.kz",
            "yastatic.net",
            "yandexcloud.net",
            "wbstatic.net",
            "wildberries.by",
            "ozon.com",
            "ozonusercontent.com",
            "avito.st",
            "2gis.com",
            "sberbank.com",
            "tinkoff.com",
            "gosuslugi.com",
            "rt.com",
        ];
        EXTRA_RU_DOMAINS
            .iter()
            .any(|dom| h == *dom || h.ends_with(&format!(".{}", dom)))
    }

    pub fn encode(&self, out: &mut Vec<u8>) {
        match self {
            TargetAddr::Ipv4(ip, port) => {
                out.push(0x01);
                out.extend_from_slice(&ip.octets());
                out.extend_from_slice(&port.to_be_bytes());
            }
            TargetAddr::Domain(domain, port) => {
                let mut len = domain.len().min(255);
                while len > 0 && !domain.is_char_boundary(len) {
                    len -= 1;
                }
                let bytes = &domain.as_bytes()[..len];
                out.push(0x03);
                out.push(len as u8);
                out.extend_from_slice(bytes);
                out.extend_from_slice(&port.to_be_bytes());
            }
            TargetAddr::Ipv6(ip, port) => {
                out.push(0x04);
                out.extend_from_slice(&ip.octets());
                out.extend_from_slice(&port.to_be_bytes());
            }
        }
    }

    pub fn decode(buf: &[u8]) -> Result<(Self, usize), String> {
        if buf.is_empty() {
            return Err("empty target address".to_string());
        }
        match buf[0] {
            0x01 => {
                if buf.len() < 7 {
                    return Err("truncated IPv4 address".to_string());
                }
                let ip = Ipv4Addr::new(buf[1], buf[2], buf[3], buf[4]);
                let port = u16::from_be_bytes([buf[5], buf[6]]);
                Ok((TargetAddr::Ipv4(ip, port), 7))
            }
            0x03 => {
                if buf.len() < 2 {
                    return Err("truncated domain length".to_string());
                }
                let len = buf[1] as usize;
                if buf.len() < 2 + len + 2 {
                    return Err("truncated domain address".to_string());
                }
                let domain = String::from_utf8(buf[2..2 + len].to_vec())
                    .map_err(|_| "invalid UTF-8 domain".to_string())?;
                let port = u16::from_be_bytes([buf[2 + len], buf[2 + len + 1]]);
                Ok((TargetAddr::Domain(domain, port), 2 + len + 2))
            }
            0x04 => {
                if buf.len() < 19 {
                    return Err("truncated IPv6 address".to_string());
                }
                let mut octets = [0u8; 16];
                octets.copy_from_slice(&buf[1..17]);
                let ip = Ipv6Addr::from(octets);
                let port = u16::from_be_bytes([buf[17], buf[18]]);
                Ok((TargetAddr::Ipv6(ip, port), 19))
            }
            other => Err(format!("unsupported address type: 0x{:02x}", other)),
        }
    }

    pub async fn read_from<R: AsyncRead + Unpin>(r: &mut R) -> Result<Self, String> {
        let mut atyp = [0u8; 1];
        r.read_exact(&mut atyp)
            .await
            .map_err(|e| format!("failed reading atyp: {}", e))?;
        match atyp[0] {
            0x01 => {
                let mut b = [0u8; 6];
                r.read_exact(&mut b)
                    .await
                    .map_err(|e| format!("failed reading IPv4: {}", e))?;
                Ok(TargetAddr::Ipv4(
                    Ipv4Addr::new(b[0], b[1], b[2], b[3]),
                    u16::from_be_bytes([b[4], b[5]]),
                ))
            }
            0x03 => {
                let mut l = [0u8; 1];
                r.read_exact(&mut l)
                    .await
                    .map_err(|e| format!("failed reading domain len: {}", e))?;
                let len = l[0] as usize;
                let mut b = vec![0u8; len + 2];
                r.read_exact(&mut b)
                    .await
                    .map_err(|e| format!("failed reading domain: {}", e))?;
                let domain = String::from_utf8(b[..len].to_vec())
                    .map_err(|_| "invalid UTF-8 domain".to_string())?;
                let port = u16::from_be_bytes([b[len], b[len + 1]]);
                Ok(TargetAddr::Domain(domain, port))
            }
            0x04 => {
                let mut b = [0u8; 18];
                r.read_exact(&mut b)
                    .await
                    .map_err(|e| format!("failed reading IPv6: {}", e))?;
                let mut octets = [0u8; 16];
                octets.copy_from_slice(&b[..16]);
                Ok(TargetAddr::Ipv6(
                    Ipv6Addr::from(octets),
                    u16::from_be_bytes([b[16], b[17]]),
                ))
            }
            other => Err(format!("unsupported atyp: 0x{:02x}", other)),
        }
    }

    pub async fn resolve_socket_addr(&self) -> Result<SocketAddr, String> {
        match self {
            TargetAddr::Ipv4(ip, port) => Ok(SocketAddr::new(IpAddr::V4(*ip), *port)),
            TargetAddr::Ipv6(ip, port) => Ok(SocketAddr::new(IpAddr::V6(*ip), *port)),
            TargetAddr::Domain(host, port) => {
                let mut addrs = tokio::net::lookup_host((host.as_str(), *port))
                    .await
                    .map_err(|e| format!("DNS resolve failed for {}:{}: {}", host, port, e))?;
                addrs
                    .next()
                    .ok_or_else(|| format!("DNS returned no addresses for {}:{}", host, port))
            }
        }
    }
}

/// Returns true for loopback, private RFC1918, link-local (incl. cloud metadata 169.254.169.254),
/// unspecified, multicast, unique-local IPv6, and IPv4-mapped versions of those ranges.
pub fn is_blocked_private_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.is_documentation()
                || (v4.octets()[0] == 100 && (v4.octets()[1] & 0xC0) == 64) // CGNAT 100.64.0.0/10
        }
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_blocked_private_ip(IpAddr::V4(mapped));
            }
            let seg0 = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (seg0 & 0xfe00) == 0xfc00 // unique local fc00::/7
                || (seg0 & 0xffc0) == 0xfe80 // link-local fe80::/10
        }
    }
}

// ---------------------------------------------------------------------------
// Anti-TLS-in-TLS Smart Padding Framer (AnyTLS-style)
// ---------------------------------------------------------------------------

/// Fast xorshift64 PRNG for non-cryptographic padding length & chaff bytes
/// (outer QUIC/TLS 1.3 already provides full authenticated encryption).
pub struct FastPrng {
    state: u64,
}

impl FastPrng {
    pub fn new() -> Self {
        let rng = SystemRandom::new();
        let mut seed = [0u8; 8];
        let _ = rng.fill(&mut seed);
        let s = u64::from_le_bytes(seed);
        Self {
            state: if s == 0 { 0x9E37_79B9_7F4A_7C15 } else { s },
        }
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    pub fn fill_bytes(&mut self, buf: &mut [u8]) {
        let mut i = 0;
        while i + 8 <= buf.len() {
            buf[i..i + 8].copy_from_slice(&self.next_u64().to_le_bytes());
            i += 8;
        }
        if i < buf.len() {
            let tail = self.next_u64().to_le_bytes();
            let rem = buf.len() - i;
            buf[i..].copy_from_slice(&tail[..rem]);
        }
    }
}

impl Default for FastPrng {
    fn default() -> Self {
        Self::new()
    }
}

/// Shapes the first 6 frames of each stream to break TLS-in-TLS length fingerprinting,
/// then switches to zero-padding high-throughput mode.
pub struct SmartPadder {
    enabled: bool,
    frames_sent: u32,
    prng: FastPrng,
}

impl SmartPadder {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            frames_sent: 0,
            prng: FastPrng::new(),
        }
    }

    /// Encodes `payload` into one or more framed chunks (`[flags][plen:u16][padlen:u16][payload][pad]`).
    pub fn encode_data(&mut self, flags: u8, payload: &[u8], out: &mut BytesMut) {
        if payload.is_empty() && flags != FRAME_KEEPALIVE && flags != FRAME_CLOSE {
            return;
        }
        if flags != FRAME_DATA || !self.enabled || self.frames_sent >= 6 {
            let mut offset = 0usize;
            if payload.is_empty() {
                self.push_single_frame(flags, &[], 0, out);
                return;
            }
            while offset < payload.len() {
                let take = (payload.len() - offset).min(MAX_FRAME_PAYLOAD);
                self.push_single_frame(flags, &payload[offset..offset + take], 0, out);
                offset += take;
            }
            return;
        }

        // First 6 DATA frames: split initial handshake records & add randomized padding
        let mut offset = 0usize;
        while offset < payload.len() {
            let rem = payload.len() - offset;
            let take = if self.frames_sent < 3 && rem > 180 {
                let min_split = 72usize;
                let max_split = 210usize.min(rem - 32);
                if max_split > min_split {
                    min_split + (self.prng.next_u64() as usize % (max_split - min_split + 1))
                } else {
                    rem.min(MAX_FRAME_PAYLOAD)
                }
            } else {
                rem.min(MAX_FRAME_PAYLOAD)
            };

            let pad_len = if self.frames_sent < 6 {
                24 + (self.prng.next_u64() as usize % 168) // 24..191 bytes
            } else {
                0
            };

            self.push_single_frame(flags, &payload[offset..offset + take], pad_len, out);
            offset += take;
            self.frames_sent = self.frames_sent.saturating_add(1);
        }
    }

    pub fn push_single_frame(
        &mut self,
        flags: u8,
        payload: &[u8],
        pad_len: usize,
        out: &mut BytesMut,
    ) {
        let plen = payload.len().min(u16::MAX as usize);
        let pad = pad_len.min(MAX_FRAME_PADDING);
        out.reserve(5 + plen + pad);
        out.put_u8(flags);
        out.put_u16(plen as u16);
        out.put_u16(pad as u16);
        out.put_slice(&payload[..plen]);
        if pad > 0 {
            let start = out.len();
            out.resize(start + pad, 0);
            self.prng.fill_bytes(&mut out[start..start + pad]);
        }
    }
}

/// Incremental frame decoder for byte-stream transports (QUIC stream, HTTP/2 stream, Split-HTTP).
pub const MAX_FRAME_DECODER_BUF: usize = 512 * 1024;

pub struct FrameDecoder {
    buf: BytesMut,
}

impl FrameDecoder {
    pub fn new() -> Self {
        Self {
            buf: BytesMut::with_capacity(16384),
        }
    }

    pub fn push(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
    }

    pub fn buffered_len(&self) -> usize {
        self.buf.len()
    }

    /// Pops the next complete frame `(flags, payload)` if available.
    pub fn next_frame(&mut self) -> Result<Option<(u8, Bytes)>, String> {
        if self.buf.len() > MAX_FRAME_DECODER_BUF {
            self.buf.clear();
            return Err("frame decoder buffer overflow".to_string());
        }
        if self.buf.len() < 5 {
            return Ok(None);
        }
        let flags = self.buf[0];
        let plen = u16::from_be_bytes([self.buf[1], self.buf[2]]) as usize;
        let pad = u16::from_be_bytes([self.buf[3], self.buf[4]]) as usize;
        if plen > MAX_FRAME_PAYLOAD {
            self.buf.clear();
            return Err(format!("excessive frame payload: {}", plen));
        }
        if pad > MAX_FRAME_PADDING * 2 {
            self.buf.clear();
            return Err(format!("excessive frame padding: {}", pad));
        }
        let total = 5 + plen + pad;
        if self.buf.len() < total {
            return Ok(None);
        }
        let mut frame = self.buf.split_to(total);
        let _ = frame.split_to(5);
        let payload = frame.split_to(plen).freeze();
        Ok(Some((flags, payload)))
    }
}

impl Default for FrameDecoder {
    fn default() -> Self {
        Self::new()
    }
}

pub async fn write_framed_async<W: AsyncWrite + Unpin>(
    w: &mut W,
    padder: &mut SmartPadder,
    flags: u8,
    payload: &[u8],
) -> std::io::Result<()> {
    let mut out = BytesMut::with_capacity(payload.len() + 256);
    padder.encode_data(flags, payload, &mut out);
    w.write_all(&out).await?;
    Ok(())
}

pub async fn read_frame_async<R: AsyncRead + Unpin>(
    r: &mut R,
) -> std::io::Result<Option<(u8, Vec<u8>)>> {
    let mut hdr = [0u8; 5];
    match r.read_exact(&mut hdr).await {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let flags = hdr[0];
    let plen = u16::from_be_bytes([hdr[1], hdr[2]]) as usize;
    let pad = u16::from_be_bytes([hdr[3], hdr[4]]) as usize;
    if plen > MAX_FRAME_PAYLOAD {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "invalid payload length",
        ));
    }
    if pad > MAX_FRAME_PADDING * 2 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "invalid padding length",
        ));
    }
    let mut payload = vec![0u8; plen];
    if plen > 0 {
        r.read_exact(&mut payload).await?;
    }
    if pad > 0 {
        let mut discard = [0u8; MAX_FRAME_PADDING * 2];
        r.read_exact(&mut discard[..pad]).await?;
    }
    Ok(Some((flags, payload)))
}

// ---------------------------------------------------------------------------
// QUIC Datagram Codec (for Veil UDP over QUIC RFC 9221)
// ---------------------------------------------------------------------------

pub fn encode_quic_udp_datagram(flow_id: u32, target: &TargetAddr, payload: &[u8]) -> Bytes {
    let mut out = Vec::with_capacity(1 + 4 + 32 + payload.len());
    out.push(QUIC_DGRAM_MAGIC);
    out.extend_from_slice(&flow_id.to_be_bytes());
    target.encode(&mut out);
    out.extend_from_slice(payload);
    Bytes::from(out)
}

pub fn decode_quic_udp_datagram(buf: &[u8]) -> Result<(u32, TargetAddr, Bytes), String> {
    if buf.len() < 6 || buf[0] != QUIC_DGRAM_MAGIC {
        return Err("invalid QUIC UDP datagram magic".to_string());
    }
    let flow_id = u32::from_be_bytes([buf[1], buf[2], buf[3], buf[4]]);
    let (target, consumed) = TargetAddr::decode(&buf[5..])?;
    let payload = Bytes::copy_from_slice(&buf[5 + consumed..]);
    Ok((flow_id, target, payload))
}

pub fn encode_udp_frame_payload(target: &TargetAddr, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(32 + payload.len());
    target.encode(&mut out);
    out.extend_from_slice(payload);
    out
}

pub fn decode_udp_frame_payload(buf: &[u8]) -> Result<(TargetAddr, Bytes), String> {
    let (target, consumed) = TargetAddr::decode(buf)?;
    Ok((target, Bytes::copy_from_slice(&buf[consumed..])))
}

// ---------------------------------------------------------------------------
// TLS Certificate Verifier (with Optional SHA-256 Pinning) & Self-Signed Gen
// ---------------------------------------------------------------------------

pub fn cert_sha256_hex(cert: &CertificateDer<'_>) -> String {
    let d = digest(&SHA256, cert.as_ref());
    d.as_ref().iter().map(|b| format!("{:02x}", b)).collect()
}

#[derive(Debug)]
struct VeilCertVerifier {
    pinned_sha256: Option<String>,
    algs: rustls::crypto::WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for VeilCertVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, TlsError> {
        if let Some(ref expected) = self.pinned_sha256 {
            let actual = cert_sha256_hex(end_entity);
            if !actual.eq_ignore_ascii_case(expected.trim()) {
                return Err(TlsError::General(format!(
                    "Veil cert SHA-256 mismatch: expected {}, got {}",
                    expected, actual
                )));
            }
        }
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

pub fn build_client_tls_config(
    alpn: &[&[u8]],
    cert_sha256: Option<&str>,
) -> Result<ClientConfig, String> {
    build_client_tls_config_with_sni(alpn, cert_sha256, true)
}

pub fn build_client_tls_config_with_sni(
    alpn: &[&[u8]],
    cert_sha256: Option<&str>,
    enable_sni: bool,
) -> Result<ClientConfig, String> {
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let algs = provider.signature_verification_algorithms;
    let pinned = cert_sha256
        .map(|s| s.trim().replace(':', "").to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    let mut cfg = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("TLS protocol version error: {}", e))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(VeilCertVerifier {
            pinned_sha256: pinned,
            algs,
        }))
        .with_no_client_auth();

    cfg.enable_sni = enable_sni;
    cfg.alpn_protocols = alpn.iter().map(|a| a.to_vec()).collect();
    cfg.enable_early_data = false;
    Ok(cfg)
}

pub fn generate_self_signed_tls_material(
    sni: &str,
) -> Result<(Vec<CertificateDer<'static>>, PrivateKeyDer<'static>, String), String> {
    let host = if sni.trim().is_empty() {
        "edge.neuroveil.local"
    } else {
        sni.trim()
    };
    let mut params = rcgen::CertificateParams::new(vec![host.to_string()])
        .map_err(|e| format!("rcgen params error: {}", e))?;
    params.distinguished_name = rcgen::DistinguishedName::new();
    params
        .distinguished_name
        .push(rcgen::DnType::CommonName, host);

    let key_pair = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)
        .map_err(|e| format!("rcgen keypair error: {}", e))?;
    let cert = params
        .self_signed(&key_pair)
        .map_err(|e| format!("rcgen self_signed error: {}", e))?;

    let cert_der = CertificateDer::from(cert.der().to_vec());
    let fp = cert_sha256_hex(&cert_der);
    let key_der = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_pair.serialize_der()));
    Ok((vec![cert_der], key_der, fp))
}

pub fn build_server_tls_config(
    certs: Vec<CertificateDer<'static>>,
    key: PrivateKeyDer<'static>,
    alpn: &[&[u8]],
) -> Result<ServerConfig, String> {
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut cfg = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("TLS server protocol versions error: {}", e))?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|e| format!("TLS server cert error: {}", e))?;

    cfg.alpn_protocols = alpn.iter().map(|a| a.to_vec()).collect();
    cfg.max_early_data_size = 0;
    Ok(cfg)
}

pub fn parse_server_name(sni: &str, fallback_host: &str) -> Result<ServerName<'static>, String> {
    let candidate = if !sni.trim().is_empty() {
        sni.trim()
    } else {
        fallback_host.trim()
    };
    ServerName::try_from(candidate.to_string())
        .or_else(|_| ServerName::try_from("www.cloudflare.com".to_string()))
        .map_err(|e| format!("invalid SNI '{}': {}", candidate, e))
}

pub fn parse_no_sni_server_name(connect_host: &str) -> Result<ServerName<'static>, String> {
    let clean = connect_host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']');
    if let Ok(ip) = clean.parse::<IpAddr>() {
        return Ok(ServerName::IpAddress(ip.into()));
    }
    ServerName::try_from(clean.to_string())
        .or_else(|_| ServerName::try_from("localhost".to_string()))
        .map_err(|e| format!("invalid host '{}': {}", clean, e))
}

// ---------------------------------------------------------------------------
// Transport Trait & Local SOCKS5 Gateway (TCP CONNECT + UDP ASSOCIATE)
// ---------------------------------------------------------------------------

pub struct UdpTunnelRelay {
    pub tx: mpsc::Sender<(TargetAddr, Bytes)>,
    pub rx: mpsc::Receiver<(TargetAddr, Bytes)>,
}

pub trait VeilTransport: Send + Sync + 'static {
    fn open_tcp(
        &self,
        target: TargetAddr,
    ) -> Pin<Box<dyn Future<Output = Result<tokio::io::DuplexStream, String>> + Send + '_>>;

    fn open_udp(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<UdpTunnelRelay, String>> + Send + '_>>;
}

/// Starts a local SOCKS5 gateway on `127.0.0.1:0` backed by any `VeilTransport` (Veil or Obscure).
/// Returns the bound local port immediately.
pub fn spawn_local_socks5_gateway(
    transport: Arc<dyn VeilTransport>,
    stop_flag: Arc<AtomicBool>,
    metrics: VeilMetrics,
    logs: Arc<Mutex<VecDeque<String>>>,
) -> Result<u16, String> {
    let std_listener = std::net::TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("Failed to bind local SOCKS5 gateway: {}", e))?;
    std_listener
        .set_nonblocking(true)
        .map_err(|e| format!("Failed setting nonblocking on SOCKS5 listener: {}", e))?;
    let local_port = std_listener
        .local_addr()
        .map_err(|e| format!("Failed reading SOCKS5 local_addr: {}", e))?
        .port();

    let label = metrics.protocol.clone();
    push_log(
        &logs,
        format!(
            "[{}] Local SOCKS5 gateway bound on 127.0.0.1:{}",
            label, local_port
        ),
    );

    tokio::spawn(async move {
        let listener = match TcpListener::from_std(std_listener) {
            Ok(l) => l,
            Err(e) => {
                push_log(&logs, format!("[{}] SOCKS5 listener error: {}", label, e));
                return;
            }
        };

        loop {
            if stop_flag.load(Ordering::Relaxed) {
                break;
            }
            let accept_res =
                tokio::time::timeout(Duration::from_millis(250), listener.accept()).await;
            let (stream, _peer) = match accept_res {
                Ok(Ok(pair)) => pair,
                Ok(Err(_)) => continue,
                Err(_) => continue, // timeout check stop_flag
            };
            let _ = stream.set_nodelay(true);
            let t = transport.clone();
            let stop = stop_flag.clone();
            let m = metrics.clone();
            let l = logs.clone();
            tokio::spawn(async move {
                if let Err(e) = handle_socks5_client(stream, t, stop, m).await {
                    let msg = e.to_string();
                    if !msg.contains("early eof") && !msg.contains("connection reset") {
                        push_log(&l, format!("[SOCKS5] client ended: {}", msg));
                    }
                }
            });
        }
    });

    Ok(local_port)
}

struct ActiveStreamGuard {
    counter: Arc<AtomicU64>,
}

impl ActiveStreamGuard {
    fn new(counter: Arc<AtomicU64>) -> Self {
        counter.fetch_add(1, Ordering::Relaxed);
        Self { counter }
    }
}

impl Drop for ActiveStreamGuard {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::Relaxed);
    }
}

async fn handle_socks5_client(
    mut stream: TcpStream,
    transport: Arc<dyn VeilTransport>,
    stop_flag: Arc<AtomicBool>,
    metrics: VeilMetrics,
) -> Result<(), String> {
    // 1. SOCKS5 Greeting & Request with handshake timeout
    let (cmd, target) = tokio::time::timeout(Duration::from_secs(5), async {
        let mut hdr = [0u8; 2];
        stream
            .read_exact(&mut hdr)
            .await
            .map_err(|e| format!("socks5 greeting: {}", e))?;
        if hdr[0] != 0x05 {
            return Err(format!("unsupported SOCKS version: {}", hdr[0]));
        }
        let mut methods = vec![0u8; hdr[1] as usize];
        if !methods.is_empty() {
            stream
                .read_exact(&mut methods)
                .await
                .map_err(|e| format!("socks5 methods: {}", e))?;
        }
        // Reply: NO AUTH REQUIRED (0x00)
        stream
            .write_all(&[0x05, 0x00])
            .await
            .map_err(|e| format!("socks5 auth reply: {}", e))?;

        // 2. Request: [VER=0x05][CMD][RSV=0x00][ATYP][DST.ADDR][DST.PORT]
        let mut req = [0u8; 3];
        stream
            .read_exact(&mut req)
            .await
            .map_err(|e| format!("socks5 req hdr: {}", e))?;
        if req[0] != 0x05 {
            return Err("invalid SOCKS5 request version".to_string());
        }
        let cmd = req[1];
        let target = TargetAddr::read_from(&mut stream).await?;
        Ok::<_, String>((cmd, target))
    })
    .await
    .map_err(|_| "socks5 handshake timeout".to_string())??;

    match cmd {
        0x01 => {
            // CONNECT
            metrics.streams_opened.fetch_add(1, Ordering::Relaxed);
            let _active_guard = ActiveStreamGuard::new(metrics.active_streams.clone());

            let tunnel_res = transport.open_tcp(target.clone()).await;
            let mut tunnel_stream = match tunnel_res {
                Ok(s) => s,
                Err(e) => {
                    let _ = stream
                        .write_all(&[0x05, 0x05, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
                        .await;
                    return Err(format!("open_tcp({}) failed: {}", target.to_host_port(), e));
                }
            };

            // Reply: SUCCEEDED
            stream
                .write_all(&[0x05, 0x00, 0x00, 0x01, 127, 0, 0, 1, 0, 0])
                .await
                .map_err(|e| format!("socks5 connect reply: {}", e))?;

            let stop_poll = async {
                while !stop_flag.load(Ordering::Relaxed) {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
            };
            let copy_res = tokio::select! {
                res = tokio::io::copy_bidirectional(&mut stream, &mut tunnel_stream) => Some(res),
                _ = stop_poll => None,
            };
            if let Some(Ok((up, down))) = copy_res {
                metrics.bytes_tx.fetch_add(up, Ordering::Relaxed);
                metrics.bytes_rx.fetch_add(down, Ordering::Relaxed);
            }
            Ok(())
        }
        0x03 => {
            // UDP ASSOCIATE
            let udp_sock = UdpSocket::bind("127.0.0.1:0")
                .await
                .map_err(|e| format!("socks5 udp bind: {}", e))?;
            let udp_port = udp_sock
                .local_addr()
                .map_err(|e| format!("socks5 udp local_addr: {}", e))?
                .port();

            let mut relay = match transport.open_udp().await {
                Ok(r) => r,
                Err(e) => {
                    let _ = stream
                        .write_all(&[0x05, 0x01, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
                        .await;
                    return Err(format!("open_udp failed: {}", e));
                }
            };

            let mut reply = vec![0x05, 0x00, 0x00, 0x01, 127, 0, 0, 1];
            reply.extend_from_slice(&udp_port.to_be_bytes());
            stream
                .write_all(&reply)
                .await
                .map_err(|e| format!("socks5 udp reply: {}", e))?;

            let udp_sock = Arc::new(udp_sock);
            let client_addr: Arc<Mutex<Option<SocketAddr>>> = Arc::new(Mutex::new(None));

            // Task: local UDP -> tunnel
            let sock_rx = udp_sock.clone();
            let caddr_rx = client_addr.clone();
            let tx_chan = relay.tx;
            let stop_u = stop_flag.clone();
            let m_u = metrics.clone();
            let local_to_remote = tokio::spawn(async move {
                let mut buf = vec![0u8; 65535];
                loop {
                    if stop_u.load(Ordering::Relaxed) {
                        break;
                    }
                    let recv =
                        tokio::time::timeout(Duration::from_millis(500), sock_rx.recv_from(&mut buf))
                            .await;
                    let (n, src) = match recv {
                        Ok(Ok(pair)) => pair,
                        Ok(Err(_)) => break,
                        Err(_) => continue,
                    };
                    // SOCKS5 UDP header: [RSV=0,0][FRAG][ATYP][DST.ADDR][DST.PORT][DATA]
                    if n < 4 || buf[2] != 0x00 {
                        continue; // ignore fragmented SOCKS5 UDP
                    }
                    if let Ok(mut g) = caddr_rx.lock() {
                        *g = Some(src);
                    }
                    if let Ok((dst, consumed)) = TargetAddr::decode(&buf[3..n]) {
                        let data = Bytes::copy_from_slice(&buf[3 + consumed..n]);
                        m_u.udp_packets_tx.fetch_add(1, Ordering::Relaxed);
                        m_u.bytes_tx.fetch_add(data.len() as u64, Ordering::Relaxed);
                        if tx_chan.send((dst, data)).await.is_err() {
                            break;
                        }
                    }
                }
            });

            // Task: tunnel -> local UDP
            let sock_tx = udp_sock.clone();
            let caddr_tx = client_addr.clone();
            let m_d = metrics.clone();
            let remote_to_local = tokio::spawn(async move {
                while let Some((src_target, payload)) = relay.rx.recv().await {
                    let dst_client = caddr_tx.lock().ok().and_then(|g| *g);
                    let Some(cli) = dst_client else {
                        continue;
                    };
                    let mut pkt = Vec::with_capacity(3 + 32 + payload.len());
                    pkt.extend_from_slice(&[0x00, 0x00, 0x00]); // RSV + FRAG=0
                    src_target.encode(&mut pkt);
                    pkt.extend_from_slice(&payload);
                    m_d.udp_packets_rx.fetch_add(1, Ordering::Relaxed);
                    m_d.bytes_rx.fetch_add(payload.len() as u64, Ordering::Relaxed);
                    let _ = sock_tx.send_to(&pkt, cli).await;
                }
            });

            // Wait until TCP control channel closes (per RFC 1928)
            let mut ctrl_buf = [0u8; 64];
            loop {
                if stop_flag.load(Ordering::Relaxed) {
                    break;
                }
                match tokio::time::timeout(Duration::from_millis(500), stream.read(&mut ctrl_buf))
                    .await
                {
                    Ok(Ok(0)) | Ok(Err(_)) => break,
                    Ok(Ok(_)) => continue,
                    Err(_) => continue,
                }
            }
            local_to_remote.abort();
            remote_to_local.abort();
            Ok(())
        }
        other => {
            let _ = stream
                .write_all(&[0x05, 0x07, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
                .await;
            Err(format!("unsupported SOCKS5 cmd: 0x{:02x}", other))
        }
    }
}
