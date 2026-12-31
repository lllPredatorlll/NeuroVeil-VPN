use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use bytes::{BufMut, Bytes, BytesMut};
use ring::digest::{digest, SHA256};
use ring::hmac;
use ring::rand::{SecureRandom, SystemRandom};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use rustls::{ClientConfig, DigitallySignedStruct, Error as TlsError, RootCertStore, ServerConfig, SignatureScheme};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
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

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    std::hint::black_box(diff) == 0
}

// ---------------------------------------------------------------------------
// Per-Client PSK Store (Hot-Reloadable from veil.json / obscure.json)
// ---------------------------------------------------------------------------

fn unescape_json_str(raw: &str) -> String {
    if !raw.contains('\\') {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some('/') => out.push('/'),
            Some('b') => out.push('\u{0008}'),
            Some('f') => out.push('\u{000C}'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                if let Ok(code) = u32::from_str_radix(&hex, 16) {
                    if let Some(ch) = char::from_u32(code) {
                        out.push(ch);
                    }
                }
            }
            Some(other) => out.push(other),
            None => break,
        }
    }
    out
}

/// Extracts per-client `"psk"` / `"token"` secrets from a JSON file (e.g. `veil.json` or
/// `obscure.json`) without requiring `serde_json`, or from a plain one-secret-per-line file.
/// When the root is a JSON object containing a top-level `"clients": [...]`, only entries inside
/// that top-level `"clients"` array are scanned so unrelated metadata fields are ignored.
pub fn extract_client_psks_from_text(raw: &str) -> Vec<[u8; 32]> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<[u8; 32]> = Vec::new();
    let mut push_val = |val: &str| {
        let v = val.trim();
        if v.len() < 16 {
            return;
        }
        if let Ok(sec) = decode_veil_secret(v) {
            if !out.iter().any(|existing| existing == &sec) {
                out.push(sec);
            }
        }
    };

    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        // If root is an object with a top-level `"clients": [...]` array, locate it structurally
        // (ignoring any `"clients"` substring inside string values or nested objects).
        let scan_slice = if trimmed.starts_with('{') {
            let tbytes = trimmed.as_bytes();
            let tlen = tbytes.len();
            let mut idx = 0usize;
            let mut obj_depth = 0usize;
            let mut arr_depth = 0usize;
            let mut found_slice = "";

            while idx < tlen {
                match tbytes[idx] {
                    b'{' => {
                        obj_depth += 1;
                        idx += 1;
                    }
                    b'}' => {
                        obj_depth = obj_depth.saturating_sub(1);
                        idx += 1;
                    }
                    b'[' => {
                        arr_depth += 1;
                        idx += 1;
                    }
                    b']' => {
                        arr_depth = arr_depth.saturating_sub(1);
                        idx += 1;
                    }
                    b'"' => {
                        let str_start = idx + 1;
                        idx += 1;
                        let mut esc = false;
                        while idx < tlen {
                            let b = tbytes[idx];
                            if esc {
                                esc = false;
                            } else if b == b'\\' {
                                esc = true;
                            } else if b == b'"' {
                                break;
                            }
                            idx += 1;
                        }
                        if idx >= tlen {
                            break;
                        }
                        let raw_token = &trimmed[str_start..idx];
                        idx += 1; // skip closing quote

                        if obj_depth == 1 && arr_depth == 0 && unescape_json_str(raw_token) == "clients" {
                            let mut j = idx;
                            while j < tlen && tbytes[j].is_ascii_whitespace() {
                                j += 1;
                            }
                            if j < tlen && tbytes[j] == b':' {
                                j += 1;
                                while j < tlen && tbytes[j].is_ascii_whitespace() {
                                    j += 1;
                                }
                                if j < tlen && tbytes[j] == b'[' {
                                    let arr_open = j;
                                    let mut depth = 0usize;
                                    let mut in_str = false;
                                    let mut a_esc = false;
                                    let mut arr_end = tlen;
                                    for (k, &b) in tbytes.iter().enumerate().skip(arr_open) {
                                        if in_str {
                                            if a_esc {
                                                a_esc = false;
                                            } else if b == b'\\' {
                                                a_esc = true;
                                            } else if b == b'"' {
                                                in_str = false;
                                            }
                                            continue;
                                        }
                                        if b == b'"' {
                                            in_str = true;
                                        } else if b == b'[' {
                                            depth += 1;
                                        } else if b == b']' {
                                            depth = depth.saturating_sub(1);
                                            if depth == 0 {
                                                arr_end = k + 1;
                                                break;
                                            }
                                        }
                                    }
                                    found_slice = &trimmed[arr_open..arr_end];
                                    break;
                                }
                            }
                        }
                    }
                    _ => idx += 1,
                }
            }
            found_slice
        } else {
            trimmed
        };

        let bytes = scan_slice.as_bytes();
        let len = bytes.len();
        let mut i = 0usize;
        while i < len {
            if bytes[i] != b'"' {
                i += 1;
                continue;
            }
            let start = i + 1;
            i += 1;
            let mut escaped = false;
            while i < len {
                let b = bytes[i];
                if escaped {
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
                } else if b == b'"' {
                    break;
                }
                i += 1;
            }
            if i >= len {
                break;
            }
            let key = unescape_json_str(&scan_slice[start..i]);
            i += 1;

            if key != "psk" && key != "token" {
                continue;
            }
            let mut j = i;
            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j >= len || bytes[j] != b':' {
                continue;
            }
            j += 1;
            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j >= len || bytes[j] != b'"' {
                continue;
            }
            j += 1;
            let val_start = j;
            let mut val_esc = false;
            while j < len {
                let b = bytes[j];
                if val_esc {
                    val_esc = false;
                } else if b == b'\\' {
                    val_esc = true;
                } else if b == b'"' {
                    break;
                }
                j += 1;
            }
            if j < len {
                let val_str = unescape_json_str(&scan_slice[val_start..j]);
                push_val(&val_str);
                i = j + 1;
            }
        }
    } else {
        for line in trimmed.lines() {
            let l = line.trim();
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            push_val(l);
        }
    }
    out
}

#[derive(Debug)]
struct SecretStoreCache {
    extras: Vec<[u8; 32]>,
    all_snapshot: Arc<Vec<[u8; 32]>>,
    mtimes: Vec<Option<(SystemTime, u64)>>,
    last_checked: Instant,
}

/// Holds the server master secret plus optional hot-reloadable per-client PSKs loaded from
/// `veil.json` / `obscure.json` files. Removing a client's `"psk"` entry revokes that client
/// cryptographically within `REFRESH_INTERVAL` without restarting the server.
#[derive(Debug)]
pub struct ClientSecretStore {
    primary: [u8; 32],
    clients_files: Vec<String>,
    cache: std::sync::RwLock<SecretStoreCache>,
    refresh_in_flight: AtomicBool,
}

impl ClientSecretStore {
    const REFRESH_INTERVAL: Duration = Duration::from_secs(2);

    fn build_snapshot(primary: [u8; 32], extras: &[[u8; 32]]) -> Arc<Vec<[u8; 32]>> {
        let mut all = Vec::with_capacity(1 + extras.len());
        all.push(primary);
        all.extend_from_slice(extras);
        Arc::new(all)
    }

    pub fn new(primary: [u8; 32], clients_files: Vec<String>) -> Self {
        let cleaned: Vec<String> = clients_files
            .into_iter()
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect();
        let mtimes = Self::stat_files(&cleaned);
        let extras = Self::load_files(&cleaned, &primary);
        let all_snapshot = Self::build_snapshot(primary, &extras);
        Self {
            primary,
            clients_files: cleaned,
            cache: std::sync::RwLock::new(SecretStoreCache {
                extras,
                all_snapshot,
                mtimes,
                last_checked: Instant::now(),
            }),
            refresh_in_flight: AtomicBool::new(false),
        }
    }

    pub fn primary(&self) -> [u8; 32] {
        self.primary
    }

    fn stat_files(paths: &[String]) -> Vec<Option<(SystemTime, u64)>> {
        paths
            .iter()
            .map(|p| {
                let meta = std::fs::metadata(p).ok()?;
                let modified = meta.modified().ok()?;
                Some((modified, meta.len()))
            })
            .collect()
    }

    fn load_files(paths: &[String], primary: &[u8; 32]) -> Vec<[u8; 32]> {
        let mut extras: Vec<[u8; 32]> = Vec::new();
        for p in paths {
            let Ok(raw) = std::fs::read_to_string(p) else {
                continue;
            };
            for sec in extract_client_psks_from_text(&raw) {
                if &sec != primary && !extras.iter().any(|e| e == &sec) {
                    extras.push(sec);
                }
            }
        }
        extras
    }

    /// Forces an immediate reload of all configured `--clients-file` paths.
    pub fn force_reload(&self) {
        if self.clients_files.is_empty() {
            return;
        }
        let mtimes = Self::stat_files(&self.clients_files);
        let extras = Self::load_files(&self.clients_files, &self.primary);
        let snap = Self::build_snapshot(self.primary, &extras);
        if let Ok(mut guard) = self.cache.write() {
            guard.mtimes = mtimes;
            guard.extras = extras;
            guard.all_snapshot = snap;
            guard.last_checked = Instant::now();
        }
    }

    fn refresh_if_needed(&self) {
        if self.clients_files.is_empty() {
            return;
        }
        let prev_mtimes = match self.cache.read() {
            Ok(guard) => {
                if guard.last_checked.elapsed() < Self::REFRESH_INTERVAL {
                    return;
                }
                guard.mtimes.clone()
            }
            Err(_) => return,
        };
        // Perform all filesystem metadata/read I/O strictly OUTSIDE `self.cache.write()`
        // so hot-path `SalamanderUdpSocket::poll_recv` readers never block on disk I/O.
        let cur_mtimes = Self::stat_files(&self.clients_files);
        let reloaded = if cur_mtimes != prev_mtimes {
            let extras = Self::load_files(&self.clients_files, &self.primary);
            let snap = Self::build_snapshot(self.primary, &extras);
            Some((extras, snap))
        } else {
            None
        };
        if let Ok(mut guard) = self.cache.write() {
            guard.last_checked = Instant::now();
            if let Some((extras, snap)) = reloaded {
                guard.extras = extras;
                guard.all_snapshot = snap;
                guard.mtimes = cur_mtimes;
            }
        }
    }

    /// Non-blocking snapshot for hot-path packet I/O (`SalamanderUdpSocket::poll_recv`):
    /// returns a cheap cloned `Arc` (zero per-packet `Vec` allocation) and offloads stale
    /// filesystem reloads to `tokio::task::spawn_blocking`.
    pub fn all_secrets_arc_nonblocking(self: &Arc<Self>) -> Arc<Vec<[u8; 32]>> {
        if !self.clients_files.is_empty() {
            let needs_check = self
                .cache
                .read()
                .map(|g| g.last_checked.elapsed() >= Self::REFRESH_INTERVAL)
                .unwrap_or(false);
            if needs_check
                && self
                    .refresh_in_flight
                    .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
                    .is_ok()
            {
                let store = Arc::clone(self);
                let run_refresh = move || {
                    struct ResetFlag<'a>(&'a AtomicBool);
                    impl Drop for ResetFlag<'_> {
                        fn drop(&mut self) {
                            self.0.store(false, Ordering::Release);
                        }
                    }
                    let _guard = ResetFlag(&store.refresh_in_flight);
                    store.refresh_if_needed();
                };
                if let Ok(handle) = tokio::runtime::Handle::try_current() {
                    handle.spawn_blocking(run_refresh);
                } else {
                    run_refresh();
                }
            }
        }
        self.cache
            .read()
            .map(|g| Arc::clone(&g.all_snapshot))
            .unwrap_or_else(|_| Arc::new(vec![self.primary]))
    }

    /// Returns `[primary, client_psk_1, client_psk_2, ...]`.
    pub fn all_secrets(&self) -> Vec<[u8; 32]> {
        if self.clients_files.is_empty() {
            return vec![self.primary];
        }
        self.refresh_if_needed();
        if let Ok(guard) = self.cache.read() {
            return (*guard.all_snapshot).clone();
        }
        vec![self.primary]
    }

    /// Checks whether `candidate` is currently valid (either master secret or an active client PSK).
    pub fn is_valid_secret(&self, candidate: &[u8; 32]) -> bool {
        if constant_time_eq(&self.primary, candidate) {
            return true;
        }
        if self.clients_files.is_empty() {
            return false;
        }
        self.refresh_if_needed();
        if let Ok(guard) = self.cache.read() {
            return guard.extras.iter().any(|s| constant_time_eq(s, candidate));
        }
        false
    }

    /// Non-blocking validity check for hot-path packet I/O (`SalamanderUdpSocket::try_send`):
    /// avoids synchronous filesystem `stat`/`read` on the QUIC event loop by reusing the cached
    /// `Arc` snapshot and offloading stale reloads to `spawn_blocking`.
    pub fn is_valid_secret_nonblocking(self: &Arc<Self>, candidate: &[u8; 32]) -> bool {
        if constant_time_eq(&self.primary, candidate) {
            return true;
        }
        if self.clients_files.is_empty() {
            return false;
        }
        let all = self.all_secrets_arc_nonblocking();
        all.iter().skip(1).any(|s| constant_time_eq(s, candidate))
    }
}

pub struct ReplayCache {
    // Time-bucketed by 30s auth slot for O(1) expiration without O(N) Mutex scans.
    // Per-secret counters prevent a single compromised client PSK from saturating the global cache.
    buckets: Mutex<BTreeMap<u64, (HashSet<[u8; 16]>, HashMap<[u8; 8], usize>)>>,
    total_entries: AtomicU64,
}

impl ReplayCache {
    const MAX_TOTAL_ENTRIES: u64 = 250_000;
    const MAX_ENTRIES_PER_SECRET_SLOT: usize = 4_000;

    pub fn new() -> Self {
        Self {
            buckets: Mutex::new(BTreeMap::new()),
            total_entries: AtomicU64::new(0),
        }
    }

    /// Verifies a raw 48-byte token against a single secret for any allowed mode.
    /// Returns Ok(matched_mode) or Err on bad MAC, expired slot, or replay.
    pub fn verify_token(
        &self,
        secret: &[u8; 32],
        allowed_modes: &[u8],
        token: &[u8],
    ) -> Result<u8, &'static str> {
        self.verify_token_multi(&[*secret], allowed_modes, token)
    }

    /// Verifies a raw 48-byte token against a slice of active secrets (master + per-client PSKs).
    /// Returns Ok(matched_mode) or Err on bad MAC, expired slot, or replay.
    pub fn verify_token_multi(
        &self,
        secrets: &[[u8; 32]],
        allowed_modes: &[u8],
        token: &[u8],
    ) -> Result<u8, &'static str> {
        self.verify_token_multi_with_secret(secrets, allowed_modes, token)
            .map(|(mode, _)| mode)
    }

    /// Same as `verify_token_multi`, additionally returning the exact `[u8; 32]` secret that matched
    /// so long-lived QUIC connections can enforce live PSK revocation.
    pub fn verify_token_multi_with_secret(
        &self,
        secrets: &[[u8; 32]],
        allowed_modes: &[u8],
        token: &[u8],
    ) -> Result<(u8, [u8; 32]), &'static str> {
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

        let mut matched: Option<(u8, [u8; 32])> = None;
        for secret in secrets {
            for &m in allowed_modes {
                let expected = compute_auth_mac(secret, m, slot, &nonce);
                if constant_time_eq(&expected, recv_mac) && matched.is_none() {
                    matched = Some((m, *secret));
                }
            }
        }
        let (mode, matched_secret) = matched.ok_or("bad hmac")?;
        let mut sec_fp = [0u8; 8];
        sec_fp.copy_from_slice(&matched_secret[0..8]);

        let min_valid_slot = now_slot.saturating_sub(AUTH_MAX_DRIFT_SLOTS + 1);
        let mut guard = self.buckets.lock().map_err(|_| "lock poisoned")?;
        // Drop expired 30s slot buckets in O(expired_slots)
        let expired_keys: Vec<u64> = guard
            .range(..min_valid_slot)
            .map(|(k, _)| *k)
            .collect();
        for k in expired_keys {
            if let Some((set, _)) = guard.remove(&k) {
                self.total_entries
                    .fetch_sub(set.len() as u64, Ordering::Relaxed);
            }
        }

        if let Some((bucket, per_sec)) = guard.get(&slot) {
            if bucket.contains(&nonce) {
                return Err("replayed nonce");
            }
            if per_sec.get(&sec_fp).copied().unwrap_or(0) >= Self::MAX_ENTRIES_PER_SECRET_SLOT {
                return Err("per-secret replay quota exceeded");
            }
        }
        if self.total_entries.load(Ordering::Relaxed) >= Self::MAX_TOTAL_ENTRIES {
            return Err("replay cache saturated");
        }
        let (bucket, per_sec) = guard.entry(slot).or_default();
        let inserted = bucket.insert(nonce);
        if !inserted {
            return Err("replayed nonce");
        }
        *per_sec.entry(sec_fp).or_insert(0) += 1;
        self.total_entries.fetch_add(1, Ordering::Relaxed);
        Ok((mode, matched_secret))
    }

    pub fn verify_header_value(
        &self,
        secret: &[u8; 32],
        allowed_modes: &[u8],
        header_val: &str,
    ) -> Result<u8, &'static str> {
        self.verify_header_value_multi(&[*secret], allowed_modes, header_val)
    }

    pub fn verify_header_value_multi(
        &self,
        secrets: &[[u8; 32]],
        allowed_modes: &[u8],
        header_val: &str,
    ) -> Result<u8, &'static str> {
        self.verify_header_value_multi_with_secret(secrets, allowed_modes, header_val)
            .map(|(mode, _)| mode)
    }

    pub fn verify_header_value_multi_with_secret(
        &self,
        secrets: &[[u8; 32]],
        allowed_modes: &[u8],
        header_val: &str,
    ) -> Result<(u8, [u8; 32]), &'static str> {
        let decoded = URL_SAFE_NO_PAD
            .decode(header_val.trim())
            .map_err(|_| "invalid base64")?;
        self.verify_token_multi_with_secret(secrets, allowed_modes, &decoded)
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
    pub fn to_host_port(&self) -> String {
        match self {
            TargetAddr::Ipv4(ip, p) => format!("{}:{}", ip, p),
            TargetAddr::Ipv6(ip, p) => format!("[{}]:{}", ip, p),
            TargetAddr::Domain(d, p) => format!("{}:{}", d, p),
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
                if len == 0 {
                    return Err("empty domain name".to_string());
                }
                if buf.len() < 2 + len + 2 {
                    return Err("truncated domain address".to_string());
                }
                let domain = String::from_utf8(buf[2..2 + len].to_vec())
                    .map_err(|_| "invalid UTF-8 domain".to_string())?;
                if domain.trim().is_empty() {
                    return Err("empty domain name".to_string());
                }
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
                if len == 0 {
                    return Err("empty domain name".to_string());
                }
                let mut b = vec![0u8; len + 2];
                r.read_exact(&mut b)
                    .await
                    .map_err(|e| format!("failed reading domain: {}", e))?;
                let domain = String::from_utf8(b[..len].to_vec())
                    .map_err(|_| "invalid UTF-8 domain".to_string())?;
                if domain.trim().is_empty() {
                    return Err("empty domain name".to_string());
                }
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
                let addrs: Vec<SocketAddr> = tokio::time::timeout(
                    Duration::from_secs(3),
                    tokio::net::lookup_host((host.as_str(), *port)),
                )
                .await
                .map_err(|_| format!("DNS resolve timeout for {}:{}", host, port))?
                .map_err(|e| format!("DNS resolve failed for {}:{}: {}", host, port, e))?
                .collect();
                addrs
                    .iter()
                    .copied()
                    .find(|a| a.is_ipv4())
                    .or_else(|| addrs.into_iter().next())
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
            let o = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.is_documentation()
                || o[0] == 0 // 0.0.0.0/8 ("this network")
                || (o[0] == 100 && (o[1] & 0xC0) == 64) // CGNAT 100.64.0.0/10
                || (o[0] == 192 && o[1] == 0 && o[2] == 0) // IETF Protocol Assignments 192.0.0.0/24
                || (o[0] == 198 && (o[1] == 18 || o[1] == 19)) // Benchmarking 198.18.0.0/15
                || o[0] >= 240 // Reserved 240.0.0.0/4
        }
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_blocked_private_ip(IpAddr::V4(mapped));
            }
            let s = v6.segments();
            // Deprecated IPv4-compatible IPv6 ::/96 (excluding :: and ::1 caught below)
            if s[0] == 0 && s[1] == 0 && s[2] == 0 && s[3] == 0 && s[4] == 0 && s[5] == 0 {
                let embedded = Ipv4Addr::new(
                    (s[6] >> 8) as u8,
                    (s[6] & 0xff) as u8,
                    (s[7] >> 8) as u8,
                    (s[7] & 0xff) as u8,
                );
                if is_blocked_private_ip(IpAddr::V4(embedded)) {
                    return true;
                }
            }
            // SIIT IPv4-translated ::ffff:0:0:0/96
            if s[0] == 0 && s[1] == 0 && s[2] == 0 && s[3] == 0 && s[4] == 0xffff && s[5] == 0 {
                let embedded = Ipv4Addr::new(
                    (s[6] >> 8) as u8,
                    (s[6] & 0xff) as u8,
                    (s[7] >> 8) as u8,
                    (s[7] & 0xff) as u8,
                );
                if is_blocked_private_ip(IpAddr::V4(embedded)) {
                    return true;
                }
            }
            // NAT64 well-known prefix 64:ff9b::/96 -> inspect embedded IPv4
            if s[0] == 0x0064 && s[1] == 0xff9b && s[2] == 0 && s[3] == 0 && s[4] == 0 && s[5] == 0 {
                let embedded = Ipv4Addr::new(
                    (s[6] >> 8) as u8,
                    (s[6] & 0xff) as u8,
                    (s[7] >> 8) as u8,
                    (s[7] & 0xff) as u8,
                );
                if is_blocked_private_ip(IpAddr::V4(embedded)) {
                    return true;
                }
            }
            // RFC 8215 local-use NAT64 64:ff9b:1::/48
            if s[0] == 0x0064 && s[1] == 0xff9b && s[2] == 0x0001 {
                return true;
            }
            // 6to4 2002::/16 -> inspect embedded IPv4 in segments 1..2
            if s[0] == 0x2002 {
                let embedded = Ipv4Addr::new(
                    (s[1] >> 8) as u8,
                    (s[1] & 0xff) as u8,
                    (s[2] >> 8) as u8,
                    (s[2] & 0xff) as u8,
                );
                if is_blocked_private_ip(IpAddr::V4(embedded)) {
                    return true;
                }
            }
            // Teredo 2001:0000::/32
            if s[0] == 0x2001 && s[1] == 0x0000 {
                return true;
            }
            // Discard-Only 100::/64 (RFC 6666)
            if s[0] == 0x0100 && s[1] == 0 && s[2] == 0 && s[3] == 0 {
                return true;
            }
            // Benchmarking 2001:2::/48 (RFC 5180)
            if s[0] == 0x2001 && s[1] == 0x0002 && s[2] == 0 {
                return true;
            }
            // Documentation 2001:db8::/32
            if s[0] == 0x2001 && s[1] == 0x0db8 {
                return true;
            }
            let seg0 = s[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (seg0 & 0xfe00) == 0xfc00 // unique local fc00::/7
                || (seg0 & 0xffc0) == 0xfe80 // link-local fe80::/10
                || (seg0 & 0xffc0) == 0xfec0 // deprecated site-local fec0::/10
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
    pinned_sha256: String,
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
        let actual = cert_sha256_hex(end_entity);
        if !actual.eq_ignore_ascii_case(self.pinned_sha256.trim()) {
            return Err(TlsError::General(format!(
                "Veil cert SHA-256 mismatch: expected {}, got {}",
                self.pinned_sha256, actual
            )));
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
    let pinned_opt = cert_sha256
        .map(|s| s.trim().replace(':', "").to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let has_pin = pinned_opt.is_some();

    let mut cfg = if let Some(pinned) = pinned_opt {
        if pinned.len() != 64 || !pinned.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(
                "Invalid TLS certificate SHA-256 pin format (expected 64 hex chars)".to_string(),
            );
        }
        ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(|e| format!("TLS protocol version error: {}", e))?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(VeilCertVerifier {
                pinned_sha256: pinned,
                algs,
            }))
            .with_no_client_auth()
    } else {
        // WebPKI root validation (Let's Encrypt, Cloudflare Universal SSL, public CAs).
        // Fail-closed: verifies certificate chain, expiry, and hostname against Mozilla WebPKI roots.
        let mut root_store = RootCertStore::empty();
        root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(|e| format!("TLS protocol version error: {}", e))?
            .with_root_certificates(root_store)
            .with_no_client_auth()
    };

    // WebPKI verification requires SNI to match server hostname/vhost (e.g. Cloudflare / Let's Encrypt).
    cfg.enable_sni = if !has_pin {
        true
    } else {
        enable_sni
    };
    cfg.alpn_protocols = alpn.iter().map(|a| a.to_vec()).collect();
    cfg.enable_early_data = false;
    Ok(cfg)
}

pub fn build_webpki_client_tls_config(alpn: &[&[u8]]) -> Result<ClientConfig, String> {
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut root_store = RootCertStore::empty();
    root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let mut cfg = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("TLS protocol version error: {}", e))?
        .with_root_certificates(root_store)
        .with_no_client_auth();
    cfg.enable_sni = true;
    cfg.alpn_protocols = alpn.iter().map(|a| a.to_vec()).collect();
    cfg.enable_early_data = false;
    Ok(cfg)
}

#[derive(Debug)]
struct ReloadableCertInner {
    cert_path: String,
    key_path: String,
    state: std::sync::RwLock<(Arc<CertifiedKey>, Option<(SystemTime, SystemTime)>, Instant)>,
    refresh_in_flight: AtomicBool,
}

impl ReloadableCertInner {
    fn refresh_if_stale(&self) {
        let should_check = self
            .state
            .read()
            .map(|g| g.2.elapsed() >= Duration::from_secs(60))
            .unwrap_or(false);
        if !should_check {
            return;
        }
        let new_mtime = ReloadableCertResolver::current_mtime(&self.cert_path, &self.key_path);
        let prev_mtime = self.state.read().ok().and_then(|g| g.1);
        let loaded = if new_mtime.is_some() && new_mtime != prev_mtime {
            ReloadableCertResolver::load_certified_key(&self.cert_path, &self.key_path)
                .ok()
                .map(|(ck, _)| ck)
        } else {
            None
        };
        if let Ok(mut guard) = self.state.write() {
            guard.2 = Instant::now();
            if let Some(new_ck) = loaded {
                guard.0 = new_ck;
                guard.1 = new_mtime;
            }
        }
    }
}

#[derive(Debug)]
struct ReloadableCertResolver {
    inner: Arc<ReloadableCertInner>,
}

impl ReloadableCertResolver {
    fn load_certified_key(cert_path: &str, key_path: &str) -> Result<(Arc<CertifiedKey>, String), String> {
        let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_file_iter(cert_path)
            .map_err(|e| format!("Failed reading cert PEM '{}': {}", cert_path, e))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Invalid cert PEM '{}': {}", cert_path, e))?;
        if certs.is_empty() {
            return Err(format!("No certificates found in '{}'", cert_path));
        }
        let fp = cert_sha256_hex(&certs[0]);
        let key = PrivateKeyDer::from_pem_file(key_path)
            .map_err(|e| format!("Failed reading key PEM '{}': {}", key_path, e))?;
        #[allow(deprecated)]
        let provider = rustls::crypto::ring::default_provider();
        let signing_key = provider
            .key_provider
            .load_private_key(key)
            .map_err(|e| format!("Failed parsing TLS private key '{}': {}", key_path, e))?;
        let ck = CertifiedKey::new(certs, signing_key);
        ck.keys_match()
            .map_err(|e| format!("TLS cert/key mismatch for '{}': {:?}", cert_path, e))?;
        Ok((Arc::new(ck), fp))
    }

    fn current_mtime(cert_path: &str, key_path: &str) -> Option<(SystemTime, SystemTime)> {
        let c_m = std::fs::metadata(cert_path).ok()?.modified().ok()?;
        let k_m = std::fs::metadata(key_path).ok()?.modified().ok()?;
        Some((c_m, k_m))
    }

    fn new(cert_path: &str, key_path: &str) -> Result<(Self, String), String> {
        let (ck, fp) = Self::load_certified_key(cert_path, key_path)?;
        let mtime = Self::current_mtime(cert_path, key_path);
        Ok((
            Self {
                inner: Arc::new(ReloadableCertInner {
                    cert_path: cert_path.to_string(),
                    key_path: key_path.to_string(),
                    state: std::sync::RwLock::new((ck, mtime, Instant::now())),
                    refresh_in_flight: AtomicBool::new(false),
                }),
            },
            fp,
        ))
    }
}

impl ResolvesServerCert for ReloadableCertResolver {
    fn resolve(&self, _client_hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        let (ck, stale) = {
            let guard = self.inner.state.read().ok()?;
            (guard.0.clone(), guard.2.elapsed() >= Duration::from_secs(60))
        };
        if stale
            && self
                .inner
                .refresh_in_flight
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
        {
            let inner = Arc::clone(&self.inner);
            let run_refresh = move || {
                struct ResetFlag<'a>(&'a AtomicBool);
                impl Drop for ResetFlag<'_> {
                    fn drop(&mut self) {
                        self.0.store(false, Ordering::Release);
                    }
                }
                let _guard = ResetFlag(&inner.refresh_in_flight);
                inner.refresh_if_stale();
            };
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                handle.spawn_blocking(run_refresh);
            } else {
                run_refresh();
            }
        }
        Some(ck)
    }
}

pub fn build_reloadable_server_tls_config(
    cert_path: &str,
    key_path: &str,
    alpn: &[&[u8]],
) -> Result<(ServerConfig, String), String> {
    let (resolver, fp) = ReloadableCertResolver::new(cert_path, key_path)?;
    let resolver = Arc::new(resolver);
    let cfg = build_server_tls_with_resolver(resolver, alpn)?;
    Ok((cfg, fp))
}

/// Builds two `ServerConfig`s (e.g. TCP H2/HTTP1.1 + UDP QUIC/H3) backed by a SINGLE shared
/// `ReloadableCertResolver` so hot-reloads never race or read PEM files twice.
pub fn build_reloadable_server_tls_config_pair(
    cert_path: &str,
    key_path: &str,
    alpn_a: &[&[u8]],
    alpn_b: &[&[u8]],
) -> Result<(ServerConfig, ServerConfig, String), String> {
    let (resolver, fp) = ReloadableCertResolver::new(cert_path, key_path)?;
    let resolver = Arc::new(resolver);
    let cfg_a = build_server_tls_with_resolver(Arc::clone(&resolver), alpn_a)?;
    let cfg_b = build_server_tls_with_resolver(resolver, alpn_b)?;
    Ok((cfg_a, cfg_b, fp))
}

fn build_server_tls_with_resolver(
    resolver: Arc<ReloadableCertResolver>,
    alpn: &[&[u8]],
) -> Result<ServerConfig, String> {
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut cfg = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| format!("TLS server protocol versions error: {}", e))?
        .with_no_client_auth()
        .with_cert_resolver(resolver);
    cfg.alpn_protocols = alpn.iter().map(|a| a.to_vec()).collect();
    cfg.max_early_data_size = 0;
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
    let now = SystemTime::now();
    params.not_before = (now - Duration::from_secs(86_400)).into();
    params.not_after = (now + Duration::from_secs(365 * 86_400)).into();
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
        .with_protocol_versions(&[&rustls::version::TLS13])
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
    let clean = candidate.trim_start_matches('[').trim_end_matches(']');
    if clean.is_empty() {
        return Err("empty SNI/host".to_string());
    }
    if let Ok(ip) = clean.parse::<IpAddr>() {
        return Ok(ServerName::IpAddress(ip.into()));
    }
    ServerName::try_from(clean.to_string())
        .map_err(|e| format!("invalid SNI '{}': {}", clean, e))
}

pub fn parse_no_sni_server_name(connect_host: &str) -> Result<ServerName<'static>, String> {
    let clean = connect_host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']');
    if clean.is_empty() {
        return Err("empty connect host".to_string());
    }
    if let Ok(ip) = clean.parse::<IpAddr>() {
        return Ok(ServerName::IpAddress(ip.into()));
    }
    ServerName::try_from(clean.to_string())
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

// ---------------------------------------------------------------------------
// QUIC Initial / UDP Salamander-Style Obfuscation + Auto-MTU & GSO/GRO Helpers
// ---------------------------------------------------------------------------

const QUIC_OBFS_SALT_LEN: usize = 8;
const QUIC_OBFS_TAG_LEN: usize = 4;
const QUIC_OBFS_HDR_LEN: usize = QUIC_OBFS_SALT_LEN + QUIC_OBFS_TAG_LEN; // 12 bytes

fn derive_quic_obfs_tag(secret: &[u8; 32], salt: &[u8; 8], body_len: u16) -> [u8; 4] {
    let mut ctx = ring::digest::Context::new(&SHA256);
    ctx.update(b"NV_QOBFS_TAG_V1");
    ctx.update(secret);
    ctx.update(salt);
    ctx.update(&body_len.to_be_bytes());
    let d = ctx.finish();
    let mut out = [0u8; 4];
    out.copy_from_slice(&d.as_ref()[..4]);
    out
}

fn xor_quic_obfs_keystream(secret: &[u8; 32], salt: &[u8; 8], buf: &mut [u8]) {
    let mut offset = 0usize;
    let mut blk_idx = 0u32;
    while offset < buf.len() {
        let mut ctx = ring::digest::Context::new(&SHA256);
        ctx.update(b"NV_QOBFS_KS_V1");
        ctx.update(secret);
        ctx.update(salt);
        ctx.update(&blk_idx.to_be_bytes());
        let d = ctx.finish();
        let ks = d.as_ref();
        let take = (buf.len() - offset).min(32);
        for i in 0..take {
            buf[offset + i] ^= ks[i];
        }
        offset += take;
        blk_idx = blk_idx.wrapping_add(1);
    }
}

/// Obfuscates a QUIC UDP datagram using a per-packet random salt, a 4-byte keyed tag,
/// randomized padding on Initial/small packets (<= 1250 B), and a SHA-256 XOR keystream.
/// Indistinguishable from uniform random bytes to DPI without the shared secret.
pub fn obfuscate_udp_datagram(
    secret: &[u8; 32],
    payload: &[u8],
    salt: [u8; 8],
    pad_seed: u64,
) -> Vec<u8> {
    let pad_len: usize = if payload.len() <= 1250 {
        (pad_seed as usize) % 48 // randomizes 1200B QUIC Initial size to 1213..1260B
    } else {
        0 // preserve DPLPMTUD MTU probes & full-size data packets
    };
    let body_len = 1 + payload.len() + pad_len;
    let mut out = Vec::with_capacity(QUIC_OBFS_HDR_LEN + body_len);
    out.extend_from_slice(&salt);
    let tag = derive_quic_obfs_tag(secret, &salt, body_len as u16);
    out.extend_from_slice(&tag);
    out.push(pad_len as u8);
    out.extend_from_slice(payload);
    if pad_len > 0 {
        let start = out.len();
        out.resize(start + pad_len, 0);
        let mut x = pad_seed ^ 0x9E37_79B9_7F4A_7C15;
        let mut i = 0;
        while i < pad_len {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let bytes = x.to_le_bytes();
            let take = (pad_len - i).min(8);
            out[start + i..start + i + take].copy_from_slice(&bytes[..take]);
            i += take;
        }
    }
    xor_quic_obfs_keystream(secret, &salt, &mut out[QUIC_OBFS_HDR_LEN..]);
    out
}

/// Attempts to de-obfuscate a UDP datagram. Returns `None` if the keyed 4-byte tag does not match
/// (meaning the packet is standard un-obfuscated QUIC or unrelated traffic).
pub fn try_deobfuscate_udp_datagram(secret: &[u8; 32], pkt: &[u8]) -> Option<Vec<u8>> {
    if pkt.len() < QUIC_OBFS_HDR_LEN + 1 || pkt.len() > 65535 {
        return None;
    }
    let mut salt = [0u8; 8];
    salt.copy_from_slice(&pkt[0..8]);
    let recv_tag = &pkt[8..12];
    let body = &pkt[12..];
    let expected = derive_quic_obfs_tag(secret, &salt, body.len() as u16);
    if !constant_time_eq(&expected, recv_tag) {
        return None;
    }
    let mut plain = body.to_vec();
    xor_quic_obfs_keystream(secret, &salt, &mut plain);
    let pad_len = plain[0] as usize;
    if 1 + pad_len > plain.len() {
        return None;
    }
    let payload_end = plain.len() - pad_len;
    plain.copy_within(1..payload_end, 0);
    plain.truncate(payload_end - 1);
    Some(plain)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuicObfsSocketMode {
    /// Raw OS UDP socket with full native GSO/GRO (zero wrapper overhead).
    Plain,
    /// Client always obfuscates outgoing QUIC datagrams and de-obfuscates incoming ones.
    ClientObfs,
    /// Server auto-detects per-peer obfuscated vs plain QUIC on the exact same UDP port.
    ServerAuto,
}

#[derive(Debug)]
struct SalamanderUdpSocket {
    inner: Arc<dyn quinn::AsyncUdpSocket>,
    secrets: Arc<ClientSecretStore>,
    mode: QuicObfsSocketMode,
    salt_seq: AtomicU64,
    salt_seed: u64,
    obfs_peers: std::sync::RwLock<(HashMap<SocketAddr, (Instant, [u8; 32])>, Instant)>,
    spillover: Mutex<VecDeque<(Vec<u8>, quinn::udp::RecvMeta)>>,
}

impl SalamanderUdpSocket {
    const MAX_OBFS_PEERS: usize = 8192;
    const MAX_OBFS_PEERS_PER_IP: usize = 64;

    fn new(
        inner: Arc<dyn quinn::AsyncUdpSocket>,
        secrets: Arc<ClientSecretStore>,
        mode: QuicObfsSocketMode,
    ) -> Self {
        let mut seed_bytes = [0u8; 8];
        let _ = SystemRandom::new().fill(&mut seed_bytes);
        let salt_seed = u64::from_le_bytes(seed_bytes) ^ 0xA076_1D64_78BD_642F;
        Self {
            inner,
            secrets,
            mode,
            salt_seq: AtomicU64::new(1),
            salt_seed,
            obfs_peers: std::sync::RwLock::new((HashMap::new(), Instant::now())),
            spillover: Mutex::new(VecDeque::new()),
        }
    }

    fn next_salt_and_seed(&self) -> ([u8; 8], u64) {
        let seq = self.salt_seq.fetch_add(1, Ordering::Relaxed);
        let mut x = seq.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ self.salt_seed;
        x ^= x >> 30;
        x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x ^= x >> 27;
        x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^= x >> 31;
        let pad_seed = x.rotate_left(17) ^ seq;
        (x.to_le_bytes(), pad_seed)
    }

    fn peer_obfs_secret(&self, addr: &SocketAddr) -> Option<[u8; 32]> {
        match self.mode {
            QuicObfsSocketMode::Plain => None,
            QuicObfsSocketMode::ClientObfs => Some(self.secrets.primary()),
            QuicObfsSocketMode::ServerAuto => {
                let (ts, sec) = self
                    .obfs_peers
                    .read()
                    .ok()
                    .and_then(|g| g.0.get(addr).copied())?;
                if ts.elapsed() < Duration::from_secs(180)
                    && self.secrets.is_valid_secret_nonblocking(&sec)
                {
                    Some(sec)
                } else {
                    None
                }
            }
        }
    }

    fn try_deobfuscate_any(&self, addr: &SocketAddr, pkt: &[u8]) -> Option<(Vec<u8>, [u8; 32])> {
        match self.mode {
            QuicObfsSocketMode::Plain => None,
            QuicObfsSocketMode::ClientObfs => {
                let sec = self.secrets.primary();
                try_deobfuscate_udp_datagram(&sec, pkt).map(|p| (p, sec))
            }
            QuicObfsSocketMode::ServerAuto => {
                // O(1) fast path: try peer's already-known secret first before scanning all active PSKs
                if let Some(known_sec) = self
                    .obfs_peers
                    .read()
                    .ok()
                    .and_then(|g| g.0.get(addr).map(|(_, s)| *s))
                {
                    if let Some(plain) = try_deobfuscate_udp_datagram(&known_sec, pkt) {
                        return Some((plain, known_sec));
                    }
                }
                let secrets_arc = self.secrets.all_secrets_arc_nonblocking();
                for sec in secrets_arc.iter() {
                    if let Some(plain) = try_deobfuscate_udp_datagram(sec, pkt) {
                        return Some((plain, *sec));
                    }
                }
                None
            }
        }
    }

    /// Marks a peer as using Salamander obfuscation with the matched secret.
    /// Deliberately does NOT evict an active obfuscated peer on a single non-matching packet
    /// (prevents single-packet spoofed plaintext QUIC downgrade; relies on 180s idle expiry).
    fn mark_peer_obfs(&self, addr: SocketAddr, secret: [u8; 32]) {
        if self.mode != QuicObfsSocketMode::ServerAuto {
            return;
        }
        // Fast path: if already tracked recently (< 30s) with the same secret, skip write lock
        if let Ok(g) = self.obfs_peers.read() {
            if let Some((ts, prev_sec)) = g.0.get(&addr) {
                if ts.elapsed() < Duration::from_secs(30) && *prev_sec == secret {
                    return;
                }
            }
        }
        if let Ok(mut g) = self.obfs_peers.write() {
            let now = Instant::now();
            if g.0.len() >= 1024 && now.duration_since(g.1) >= Duration::from_secs(15) {
                g.0.retain(|_, (ts, _)| now.duration_since(*ts) < Duration::from_secs(180));
                g.1 = now;
            }
            if !g.0.contains_key(&addr) {
                // Per-IP cap with LRU eviction prevents both single-IP flood and NAT port-rotation lockout
                let ip = addr.ip();
                let same_ip_count = g.0.keys().filter(|k| k.ip() == ip).count();
                if same_ip_count >= Self::MAX_OBFS_PEERS_PER_IP {
                    g.0.retain(|_, (ts, _)| now.duration_since(*ts) < Duration::from_secs(180));
                    g.1 = now;
                    if g.0.keys().filter(|k| k.ip() == ip).count() >= Self::MAX_OBFS_PEERS_PER_IP {
                        if let Some(oldest_same_ip) = g
                            .0
                            .iter()
                            .filter(|(k, _)| k.ip() == ip)
                            .min_by_key(|(_, (ts, _))| *ts)
                            .map(|(k, _)| *k)
                        {
                            g.0.remove(&oldest_same_ip);
                        }
                    }
                }
                if g.0.len() >= Self::MAX_OBFS_PEERS {
                    g.0.retain(|_, (ts, _)| now.duration_since(*ts) < Duration::from_secs(180));
                    g.1 = now;
                    if g.0.len() >= Self::MAX_OBFS_PEERS {
                        if let Some(oldest_key) = g
                            .0
                            .iter()
                            .min_by_key(|(_, (ts, _))| *ts)
                            .map(|(k, _)| *k)
                        {
                            g.0.remove(&oldest_key);
                        }
                    }
                }
            }
            g.0.insert(addr, (now, secret));
        }
    }
}

impl quinn::AsyncUdpSocket for SalamanderUdpSocket {
    fn create_io_poller(self: Arc<Self>) -> Pin<Box<dyn quinn::UdpPoller>> {
        self.inner.clone().create_io_poller()
    }

    fn try_send(&self, transmit: &quinn::udp::Transmit) -> std::io::Result<()> {
        let Some(peer_secret) = self.peer_obfs_secret(&transmit.destination) else {
            return self.inner.try_send(transmit);
        };
        let seg_size = transmit.segment_size.unwrap_or(transmit.contents.len()).max(1);
        let mut sent_any = false;
        for chunk in transmit.contents.chunks(seg_size) {
            let (salt, pad_seed) = self.next_salt_and_seed();
            let obfs = obfuscate_udp_datagram(&peer_secret, chunk, salt, pad_seed);
            let single = quinn::udp::Transmit {
                destination: transmit.destination,
                ecn: transmit.ecn,
                contents: &obfs,
                segment_size: None,
                src_ip: transmit.src_ip,
            };
            match self.inner.try_send(&single) {
                Ok(()) => sent_any = true,
                Err(e) if sent_any && e.kind() == std::io::ErrorKind::WouldBlock => {
                    // Partial GSO batch already sent; treat remaining tail as UDP drop for QUIC loss recovery
                    return Ok(());
                }
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn poll_recv(
        &self,
        cx: &mut std::task::Context,
        bufs: &mut [std::io::IoSliceMut<'_>],
        meta: &mut [quinn::udp::RecvMeta],
    ) -> std::task::Poll<std::io::Result<usize>> {
        // Drain any spillover datagrams from previous GRO-coalesced obfuscated batch first
        if let Ok(mut sp) = self.spillover.lock() {
            if !sp.is_empty() {
                let mut count = 0usize;
                let max_slots = bufs.len().min(meta.len());
                while count < max_slots {
                    let Some((pkt, m)) = sp.pop_front() else {
                        break;
                    };
                    let copy_len = pkt.len().min(bufs[count].len());
                    bufs[count][..copy_len].copy_from_slice(&pkt[..copy_len]);
                    let mut out_meta = m;
                    out_meta.len = copy_len;
                    out_meta.stride = copy_len;
                    meta[count] = out_meta;
                    count += 1;
                }
                if count > 0 {
                    return std::task::Poll::Ready(Ok(count));
                }
            }
        }

        let n = match self.inner.poll_recv(cx, bufs, meta) {
            std::task::Poll::Ready(Ok(n)) => n,
            other => return other,
        };

        let mut extra_packets: Vec<(Vec<u8>, quinn::udp::RecvMeta)> = Vec::new();
        for i in 0..n {
            let m = meta[i];
            let total_len = m.len.min(bufs[i].len());
            if total_len == 0 {
                continue;
            }
            let stride = m.stride.max(1);
            if total_len <= stride {
                // Single datagram in buffer
                if let Some((plain, matched_sec)) =
                    self.try_deobfuscate_any(&m.addr, &bufs[i][..total_len])
                {
                    self.mark_peer_obfs(m.addr, matched_sec);
                    let copy_len = plain.len().min(bufs[i].len());
                    bufs[i][..copy_len].copy_from_slice(&plain[..copy_len]);
                    meta[i].len = copy_len;
                    meta[i].stride = copy_len;
                } else if self.mode == QuicObfsSocketMode::ClientObfs {
                    // Drop unauthenticated/non-obfuscated packets on ClientObfs sockets
                    meta[i].len = 0;
                    meta[i].stride = 0;
                }
            } else {
                // GRO coalesced multiple datagrams into bufs[i][..total_len]
                let first_end = stride.min(total_len);
                if let Some((first_plain, matched_sec)) =
                    self.try_deobfuscate_any(&m.addr, &bufs[i][..first_end])
                {
                    self.mark_peer_obfs(m.addr, matched_sec);
                    let mut offset = first_end;
                    while offset < total_len {
                        let end = (offset + stride).min(total_len);
                        let seg = &bufs[i][offset..end];
                        let decoded_opt = try_deobfuscate_udp_datagram(&matched_sec, seg)
                            .or_else(|| self.try_deobfuscate_any(&m.addr, seg).map(|(p, _)| p));
                        if let Some(decoded) = decoded_opt {
                            let mut seg_meta = m;
                            seg_meta.len = decoded.len();
                            seg_meta.stride = decoded.len();
                            extra_packets.push((decoded, seg_meta));
                        } else if self.mode != QuicObfsSocketMode::ClientObfs {
                            let mut seg_meta = m;
                            seg_meta.len = seg.len();
                            seg_meta.stride = seg.len();
                            extra_packets.push((seg.to_vec(), seg_meta));
                        }
                        offset = end;
                    }
                    let copy_len = first_plain.len().min(bufs[i].len());
                    bufs[i][..copy_len].copy_from_slice(&first_plain[..copy_len]);
                    meta[i].len = copy_len;
                    meta[i].stride = copy_len;
                } else if self.mode == QuicObfsSocketMode::ClientObfs {
                    meta[i].len = 0;
                    meta[i].stride = 0;
                }
            }
        }

        if !extra_packets.is_empty() {
            if let Ok(mut sp) = self.spillover.lock() {
                for item in extra_packets {
                    if sp.len() < 128 {
                        sp.push_back(item);
                    }
                }
            }
        }

        std::task::Poll::Ready(Ok(n))
    }

    fn local_addr(&self) -> std::io::Result<SocketAddr> {
        self.inner.local_addr()
    }

    fn max_transmit_segments(&self) -> usize {
        match self.mode {
            QuicObfsSocketMode::ClientObfs | QuicObfsSocketMode::ServerAuto => 1,
            QuicObfsSocketMode::Plain => self.inner.max_transmit_segments(),
        }
    }

    fn max_receive_segments(&self) -> usize {
        self.inner.max_receive_segments()
    }

    fn may_fragment(&self) -> bool {
        self.inner.may_fragment()
    }
}

/// Builds a high-throughput QUIC TransportConfig with BBR congestion control,
/// RFC 8899 Auto-MTU Discovery (DPLPMTUD), GSO/GRO offload, and large datagram/stream windows.
pub fn build_tuned_quic_transport_config(
    obfs_enabled: bool,
    idle_timeout_secs: u64,
) -> quinn::TransportConfig {
    let mut transport = quinn::TransportConfig::default();
    transport.congestion_controller_factory(Arc::new(quinn::congestion::BbrConfig::default()));
    transport.initial_mtu(1200);

    let mut mtud = quinn::MtuDiscoveryConfig::default();
    // Safe upper bound that fits inside PPPoE (1492), CGNAT, and mobile links without black-holing
    // large TLS handshakes (e.g. BattlEye / game anti-cheat updates).
    mtud.upper_bound(if obfs_enabled { 1350 } else { 1380 });
    mtud.interval(Duration::from_secs(600));
    mtud.black_hole_cooldown(Duration::from_secs(10));
    transport.mtu_discovery_config(Some(mtud));

    // Native GSO segmentation offload accelerates bulk throughput on Linux;
    // disabled on Windows (avoids NIC/WinTUN UDP_SEND_MSG_SIZE stalls) and client-obfs.
    transport.enable_segmentation_offload(cfg!(target_os = "linux") && !obfs_enabled);

    transport.datagram_receive_buffer_size(Some(4 * 1024 * 1024));
    transport.datagram_send_buffer_size(4 * 1024 * 1024);
    transport.stream_receive_window((4 * 1024 * 1024u32).into());
    transport.receive_window((16 * 1024 * 1024u32).into());
    transport.send_window(8 * 1024 * 1024);
    transport.keep_alive_interval(Some(Duration::from_secs(8)));
    transport.max_concurrent_bidi_streams(256u32.into());
    transport.max_concurrent_uni_streams(64u32.into());
    if let Ok(idle) = Duration::from_secs(idle_timeout_secs).try_into() {
        transport.max_idle_timeout(Some(idle));
    }
    transport
}

pub type BoundQuicSocket = (Arc<dyn quinn::AsyncUdpSocket>, Arc<dyn quinn::Runtime>);

/// Binds a QUIC UDP socket with native GSO/GRO/DF support and optional Salamander obfuscation
/// backed by a hot-reloadable `ClientSecretStore`.
pub fn bind_quic_udp_socket_with_store(
    bind_addr: SocketAddr,
    secrets: Arc<ClientSecretStore>,
    mode: QuicObfsSocketMode,
) -> Result<BoundQuicSocket, String> {
    let runtime = quinn::default_runtime()
        .ok_or_else(|| "No compatible async runtime found for QUIC".to_string())?;
    let std_sock = std::net::UdpSocket::bind(bind_addr)
        .map_err(|e| format!("QUIC UDP bind {} failed: {}", bind_addr, e))?;
    let inner = runtime
        .wrap_udp_socket(std_sock)
        .map_err(|e| format!("QUIC UDP wrap failed: {}", e))?;
    let sock: Arc<dyn quinn::AsyncUdpSocket> = match mode {
        QuicObfsSocketMode::Plain => inner,
        QuicObfsSocketMode::ClientObfs | QuicObfsSocketMode::ServerAuto => {
            Arc::new(SalamanderUdpSocket::new(inner, secrets, mode))
        }
    };
    Ok((sock, runtime))
}

/// Binds a QUIC UDP socket with native GSO/GRO/DF support and optional Salamander obfuscation.
pub fn bind_quic_udp_socket(
    bind_addr: SocketAddr,
    secret: [u8; 32],
    mode: QuicObfsSocketMode,
) -> Result<BoundQuicSocket, String> {
    bind_quic_udp_socket_with_store(
        bind_addr,
        Arc::new(ClientSecretStore::new(secret, Vec::new())),
        mode,
    )
}

// ---------------------------------------------------------------------------
// TCP ClientHello Fragmentation Wrapper (DPI SNI-Bypass for TLS 1.3 H2/Split)
// ---------------------------------------------------------------------------

/// Transparent `TcpStream` wrapper that splits the very first TLS ClientHello write
/// into small TCP segments (5B record header + 32B chunks with 1ms pacing), then passes
/// all subsequent reads/writes directly through with zero overhead.
pub struct FragmentingTcpStream {
    inner: TcpStream,
    enabled: bool,
    chunks_sent: u8,
    delay: Option<Pin<Box<tokio::time::Sleep>>>,
}

impl FragmentingTcpStream {
    pub fn new(inner: TcpStream, enabled: bool) -> Self {
        let _ = inner.set_nodelay(true);
        Self {
            inner,
            enabled,
            chunks_sent: 0,
            delay: None,
        }
    }
}

impl AsyncRead for FragmentingTcpStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl AsyncWrite for FragmentingTcpStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        if !self.enabled || self.chunks_sent >= 5 {
            return Pin::new(&mut self.inner).poll_write(cx, buf);
        }

        if let Some(sleep) = self.delay.as_mut() {
            match sleep.as_mut().poll(cx) {
                std::task::Poll::Pending => return std::task::Poll::Pending,
                std::task::Poll::Ready(()) => self.delay = None,
            }
        }

        // Only fragment TLS Handshake records (0x16) on initial ClientHello
        if self.chunks_sent == 0 && (buf.len() < 40 || buf[0] != 0x16) {
            self.enabled = false;
            return Pin::new(&mut self.inner).poll_write(cx, buf);
        }

        let max_slice = if self.chunks_sent == 0 {
            5usize
        } else {
            36usize
        };
        let slice_len = buf.len().min(max_slice);
        match Pin::new(&mut self.inner).poll_write(cx, &buf[..slice_len]) {
            std::task::Poll::Ready(Ok(n)) => {
                self.chunks_sent = self.chunks_sent.saturating_add(1);
                if self.chunks_sent < 5 && n > 0 {
                    self.delay = Some(Box::pin(tokio::time::sleep(Duration::from_millis(1))));
                }
                std::task::Poll::Ready(Ok(n))
            }
            other => other,
        }
    }

    fn poll_flush(
        mut self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(
        mut self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}
