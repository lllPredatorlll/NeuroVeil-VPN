use crate::obscure::h2_send_all;
use crate::veil_core::{
    bind_quic_udp_socket_with_store, build_reloadable_server_tls_config,
    build_reloadable_server_tls_config_pair, build_server_tls_config,
    build_tuned_quic_transport_config, build_webpki_client_tls_config, decode_quic_udp_datagram,
    decode_udp_frame_payload, decode_veil_secret, encode_quic_udp_datagram,
    encode_udp_frame_payload, generate_self_signed_tls_material, is_blocked_private_ip,
    parse_server_name, read_frame_async, write_framed_async, ClientSecretStore, FrameDecoder,
    QuicObfsSocketMode, ReplayCache, SmartPadder, TargetAddr, AUTH_HEADER_NAME,
    AUTH_HEADER_NAME_ALT, CMD_TCP_CONNECT, CMD_UDP_RELAY, DECOY_HTML_PAGE, FRAME_CLOSE,
    FRAME_DATA, FRAME_KEEPALIVE, FRAME_UDP, MODE_OBSCURE_H2, MODE_OBSCURE_SPLIT, MODE_VEIL_QUIC,
    MODE_VEIL_STEALTH_H2, STATUS_BLOCKED, STATUS_ERR, STATUS_OK, VEIL_PROTO_VERSION,
};
use bytes::{Bytes, BytesMut};
use h2::server;
use http::{Method, Response, StatusCode};
use quinn::crypto::rustls::QuicServerConfig;
use quinn::{Endpoint, EndpointConfig, ServerConfig as QuinnServerConfig};
use std::collections::{BTreeMap, HashMap};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{mpsc, Notify, OwnedSemaphorePermit, Semaphore};
use tokio_rustls::{TlsAcceptor, TlsConnector};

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
    pub clients_files: Vec<String>,
    pub sni: String,
    pub cert_pem_path: Option<String>,
    pub key_pem_path: Option<String>,
    pub facade_upstream: Option<String>,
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
    secrets: Arc<ClientSecretStore>,
}

impl RunningVeilServer {
    pub fn stop(&self) {
        self.stop_flag.store(true, Ordering::SeqCst);
    }

    pub fn reload_client_secrets(&self) {
        self.secrets.force_reload();
    }
}

#[derive(Clone)]
struct ActivityClock {
    origin: Instant,
    last_ms: Arc<AtomicU64>,
}

impl ActivityClock {
    fn new() -> Self {
        Self {
            origin: Instant::now(),
            last_ms: Arc::new(AtomicU64::new(0)),
        }
    }

    #[inline]
    fn touch(&self) {
        self.last_ms
            .store(self.origin.elapsed().as_millis() as u64, Ordering::Relaxed);
    }

    #[inline]
    fn elapsed(&self) -> Duration {
        let now = self.origin.elapsed().as_millis() as u64;
        let last = self.last_ms.load(Ordering::Relaxed);
        Duration::from_millis(now.saturating_sub(last))
    }
}

struct PerIpConnLimiter {
    max_per_ip: usize,
    counts: Mutex<HashMap<IpAddr, usize>>,
}

struct PerIpConnGuard {
    limiter: Arc<PerIpConnLimiter>,
    ip: IpAddr,
}

impl Drop for PerIpConnGuard {
    fn drop(&mut self) {
        if let Ok(mut g) = self.limiter.counts.lock() {
            if let Some(c) = g.get_mut(&self.ip) {
                if *c <= 1 {
                    g.remove(&self.ip);
                } else {
                    *c -= 1;
                }
            }
        }
    }
}

impl PerIpConnLimiter {
    fn new(max_per_ip: usize) -> Arc<Self> {
        Arc::new(Self {
            max_per_ip,
            counts: Mutex::new(HashMap::new()),
        })
    }

    fn try_acquire(self: &Arc<Self>, ip: IpAddr) -> Option<PerIpConnGuard> {
        let mut g = self.counts.lock().ok()?;
        let cur = g.get(&ip).copied().unwrap_or(0);
        if cur >= self.max_per_ip {
            return None;
        }
        g.insert(ip, cur + 1);
        Some(PerIpConnGuard {
            limiter: Arc::clone(self),
            ip,
        })
    }
}

struct SplitSession {
    created_at: Instant,
    last_activity: Instant,
    owner_secret: [u8; 32],
    up_tx: mpsc::Sender<(u64, Bytes)>,
    down_rx: Option<mpsc::Receiver<Bytes>>,
}

struct SharedQuicUdpFlow {
    v4: Option<Arc<UdpSocket>>,
    v6: tokio::sync::Mutex<Option<Arc<UdpSocket>>>,
    last_active: ActivityClock,
    overflow_ret_tx: Arc<Mutex<Option<mpsc::Sender<(SocketAddr, Bytes)>>>>,
    _global_permit: OwnedSemaphorePermit,
}
type UdpFlowSocketMap = Arc<Mutex<HashMap<u32, Arc<SharedQuicUdpFlow>>>>;
type QuicUniOverflowTx =
    Arc<tokio::sync::Mutex<Option<mpsc::Sender<(u32, TargetAddr, Bytes)>>>>;
type QuicFlowTaskList = Arc<Mutex<Vec<tokio::task::JoinHandle<()>>>>;

const QUIC_UDP_FLOW_IDLE_SECS: u64 = 120;
const UDP_RELAY_RECV_BUF_SIZE: usize = 8192;
const MAX_QUIC_UDP_FLOWS_PER_CONN: usize = 64;
const MAX_GLOBAL_UDP_FLOWS: usize = 1024;
const REVOCATION_CHECK_SECS: u64 = 15;

struct DomainFilterInner {
    state: std::sync::RwLock<(Instant, Arc<Vec<String>>, Arc<Vec<String>>)>,
    refresh_in_flight: AtomicBool,
}

struct DomainFilterCache {
    inner: Arc<DomainFilterInner>,
}

impl DomainFilterCache {
    const ALLOW_PATH: &'static str = "/opt/neuroveil/allow-domains.list";
    const BLOCK_PATH: &'static str = "/opt/neuroveil/custom-block-domains.list";
    const REFRESH_INTERVAL: Duration = Duration::from_secs(5);

    fn new() -> Self {
        let (allow, block) = Self::load_files();
        Self {
            inner: Arc::new(DomainFilterInner {
                state: std::sync::RwLock::new((Instant::now(), Arc::new(allow), Arc::new(block))),
                refresh_in_flight: AtomicBool::new(false),
            }),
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
        let snapshot = self
            .inner
            .state
            .read()
            .ok()
            .map(|g| (g.0.elapsed() >= Self::REFRESH_INTERVAL, Arc::clone(&g.1), Arc::clone(&g.2)));
        if let Some((stale, allow, block)) = snapshot {
            if stale
                && self
                    .inner
                    .refresh_in_flight
                    .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
                    .is_ok()
            {
                let inner = Arc::clone(&self.inner);
                let do_refresh = move || {
                    struct ResetFlag<'a>(&'a AtomicBool);
                    impl Drop for ResetFlag<'_> {
                        fn drop(&mut self) {
                            self.0.store(false, Ordering::Release);
                        }
                    }
                    let _guard = ResetFlag(&inner.refresh_in_flight);
                    let (new_allow, new_block) = Self::load_files();
                    if let Ok(mut guard) = inner.state.write() {
                        guard.0 = Instant::now();
                        guard.1 = Arc::new(new_allow);
                        guard.2 = Arc::new(new_block);
                    }
                };
                if let Ok(handle) = tokio::runtime::Handle::try_current() {
                    handle.spawn_blocking(do_refresh);
                } else {
                    do_refresh();
                }
            }
            if allow
                .iter()
                .any(|d| h == *d || h.ends_with(&format!(".{}", d)))
            {
                return false;
            }
            if block
                .iter()
                .any(|d| h == *d || h.ends_with(&format!(".{}", d)))
            {
                return true;
            }
        }
        TargetAddr::is_ru_host_str(&h)
    }
}

const FACADE_MAX_BODY_BYTES: usize = 1024 * 1024; // 1 MiB cap against unauthenticated RAM DoS
const FACADE_MAX_CONCURRENT: usize = 24;
const FACADE_CACHE_TTL: Duration = Duration::from_secs(15);
const FACADE_CACHE_MAX_ENTRIES: usize = 64;
const MAX_CONCURRENT_TCP_CONNS: usize = 1024;
const MAX_CONCURRENT_QUIC_CONNS: usize = 512;
const MAX_TCP_CONNS_PER_IP: usize = 64;
const MAX_QUIC_CONNS_PER_IP: usize = 16;
const MAX_UNAUTH_H2_REQUESTS: usize = 4;
const UNAUTH_H2_MAX_LIFETIME: Duration = Duration::from_secs(15);
const HTTP1_WRITE_TIMEOUT: Duration = Duration::from_secs(15);
const RELAY_IDLE_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Clone)]
struct FacadeUpstream {
    is_https: bool,
    host: String,
    port: u16,
    authority: String,
    base_path: String,
    tls: Option<TlsConnector>,
    inflight: Arc<Semaphore>,
    cache: Arc<Mutex<HashMap<(String, String), (FacadeResponse, Instant)>>>,
}

#[derive(Clone)]
struct FacadeResponse {
    status: StatusCode,
    headers: Vec<(String, String)>,
    body: Bytes,
}

impl FacadeUpstream {
    fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        let parsed = url::Url::parse(trimmed)
            .map_err(|e| format!("Invalid --facade URL '{}': {}", trimmed, e))?;
        let is_https = match parsed.scheme() {
            "https" => true,
            "http" => false,
            other => {
                return Err(format!(
                    "Unsupported --facade scheme '{}' (expected http or https)",
                    other
                ))
            }
        };
        let host = parsed
            .host_str()
            .map(|h| h.trim().trim_start_matches('[').trim_end_matches(']').to_string())
            .filter(|h| !h.is_empty())
            .ok_or_else(|| format!("Missing host in --facade URL '{}'", trimmed))?;
        let port = parsed.port().unwrap_or(if is_https { 443 } else { 80 });
        let default_port = if is_https { 443 } else { 80 };
        let host_fmt = if host.contains(':') {
            format!("[{}]", host)
        } else {
            host.clone()
        };
        let authority = if port == default_port {
            host_fmt
        } else {
            format!("{}:{}", host_fmt, port)
        };
        let base_path = parsed.path().trim_end_matches('/').to_string();
        let tls = if is_https {
            let cfg = build_webpki_client_tls_config(&[b"http/1.1"])?;
            Some(TlsConnector::from(Arc::new(cfg)))
        } else {
            None
        };
        Ok(Self {
            is_https,
            host,
            port,
            authority,
            base_path,
            tls,
            inflight: Arc::new(Semaphore::new(FACADE_MAX_CONCURRENT)),
            cache: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    async fn fetch(
        &self,
        method: &Method,
        path_and_query: &str,
        user_agent: Option<&str>,
        accept: Option<&str>,
        accept_lang: Option<&str>,
    ) -> Result<FacadeResponse, ()> {
        let safe_method = if *method == Method::HEAD { "HEAD" } else { "GET" };
        let req_path = if path_and_query.starts_with('/') {
            path_and_query
        } else {
            "/"
        };
        let raw_clean: String = req_path
            .chars()
            .filter(|c| !c.is_control() && *c != ' ')
            .take(1024)
            .collect();
        // Prevent path traversal (..) and protocol-relative (//host) bypass outside base_path
        let (path_only, query_suffix) = match raw_clean.split_once('?') {
            Some((p, q)) => (p, Some(q)),
            None => (raw_clean.as_str(), None),
        };
        let mut norm_segs: Vec<&str> = Vec::new();
        for seg in path_only.split('/') {
            if seg.is_empty() || seg == "." {
                continue;
            }
            if seg == ".." {
                norm_segs.pop();
            } else {
                norm_segs.push(seg);
            }
        }
        let mut clean_path = format!("/{}", norm_segs.join("/"));
        if let Some(q) = query_suffix {
            clean_path.push('?');
            clean_path.push_str(q);
        }
        let full_path = if self.base_path.is_empty() {
            clean_path
        } else if clean_path == "/" {
            format!("{}/", self.base_path)
        } else {
            format!("{}{}", self.base_path, clean_path)
        };

        // Check short-TTL response cache first (absorbs probe floods without upstream sockets)
        let cache_key = (safe_method.to_string(), full_path.clone());
        if let Ok(guard) = self.cache.lock() {
            if let Some((cached, ts)) = guard.get(&cache_key) {
                if ts.elapsed() < FACADE_CACHE_TTL {
                    return Ok(cached.clone());
                }
            }
        }

        // Bound concurrent upstream fetches to prevent FD / memory amplification DoS
        let _permit = self.inflight.try_acquire().map_err(|_| ())?;

        let ua = user_agent
            .map(|s| s.chars().filter(|c| !c.is_control()).take(256).collect::<String>())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36".to_string()
            });
        let acc = accept
            .map(|s| s.chars().filter(|c| !c.is_control()).take(256).collect::<String>())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8".to_string());
        let lang_hdr = accept_lang
            .map(|s| s.chars().filter(|c| !c.is_control()).take(128).collect::<String>())
            .filter(|s| !s.is_empty())
            .map(|v| format!("Accept-Language: {}\r\n", v))
            .unwrap_or_default();

        let raw_req = format!(
            "{} {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: {}\r\nAccept: {}\r\n{}Accept-Encoding: identity\r\nConnection: close\r\n\r\n",
            safe_method, full_path, self.authority, ua, acc, lang_hdr
        );

        let tcp = tokio::time::timeout(
            Duration::from_secs(5),
            TcpStream::connect((self.host.as_str(), self.port)),
        )
        .await
        .map_err(|_| ())?
        .map_err(|_| ())?;
        let _ = tcp.set_nodelay(true);

        let raw_resp = if self.is_https {
            let connector = self.tls.as_ref().ok_or(())?;
            let server_name = parse_server_name(&self.host, &self.host).map_err(|_| ())?;
            let mut tls = tokio::time::timeout(
                Duration::from_secs(5),
                connector.connect(server_name, tcp),
            )
            .await
            .map_err(|_| ())?
            .map_err(|_| ())?;
            tokio::time::timeout(Duration::from_secs(5), tls.write_all(raw_req.as_bytes()))
                .await
                .map_err(|_| ())?
                .map_err(|_| ())?;
            let _ = tls.flush().await;
            read_http1_response_bytes(&mut tls, FACADE_MAX_BODY_BYTES).await?
        } else {
            let mut stream = tcp;
            tokio::time::timeout(Duration::from_secs(5), stream.write_all(raw_req.as_bytes()))
                .await
                .map_err(|_| ())?
                .map_err(|_| ())?;
            let _ = stream.flush().await;
            read_http1_response_bytes(&mut stream, FACADE_MAX_BODY_BYTES).await?
        };

        let parsed = parse_http1_facade_response(&raw_resp, safe_method == "HEAD")?;
        if let Ok(mut guard) = self.cache.lock() {
            if guard.len() >= FACADE_CACHE_MAX_ENTRIES {
                guard.retain(|_, (_, ts)| ts.elapsed() < FACADE_CACHE_TTL);
                if guard.len() >= FACADE_CACHE_MAX_ENTRIES {
                    guard.clear();
                }
            }
            guard.insert(cache_key, (parsed.clone(), Instant::now()));
        }
        Ok(parsed)
    }
}

async fn read_http1_response_bytes<R: tokio::io::AsyncRead + Unpin>(
    r: &mut R,
    max_bytes: usize,
) -> Result<Vec<u8>, ()> {
    let mut out = Vec::with_capacity(16384);
    let mut buf = [0u8; 16384];
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            break;
        }
        match tokio::time::timeout(rem, r.read(&mut buf)).await {
            Ok(Ok(0)) => break,
            Ok(Ok(n)) => {
                let take = n.min(max_bytes.saturating_sub(out.len()));
                out.extend_from_slice(&buf[..take]);
                if out.len() >= max_bytes {
                    break;
                }
            }
            _ => break,
        }
    }
    if out.is_empty() {
        Err(())
    } else {
        Ok(out)
    }
}

fn decode_http1_chunked(raw: &[u8], max_bytes: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len().min(max_bytes));
    let mut pos = 0usize;
    while pos < raw.len() {
        let Some(rel_end) = raw[pos..].windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let size_line = std::str::from_utf8(&raw[pos..pos + rel_end]).unwrap_or("");
        let size_hex = size_line.split(';').next().unwrap_or("").trim();
        let Ok(sz) = usize::from_str_radix(size_hex, 16) else {
            break;
        };
        pos = pos.saturating_add(rel_end + 2);
        if sz == 0 || pos >= raw.len() {
            break;
        }
        let avail = raw.len().saturating_sub(pos);
        if sz > avail {
            let take = avail.min(max_bytes.saturating_sub(out.len()));
            out.extend_from_slice(&raw[pos..pos + take]);
            break;
        }
        let take = sz.min(max_bytes.saturating_sub(out.len()));
        out.extend_from_slice(&raw[pos..pos + take]);
        pos = pos.saturating_add(sz);
        if pos.saturating_add(2) <= raw.len() && &raw[pos..pos + 2] == b"\r\n" {
            pos = pos.saturating_add(2);
        }
        if out.len() >= max_bytes {
            break;
        }
    }
    out
}

fn parse_http1_facade_response(raw: &[u8], is_head: bool) -> Result<FacadeResponse, ()> {
    let hdr_end = raw.windows(4).position(|w| w == b"\r\n\r\n").ok_or(())?;
    let head_str = std::str::from_utf8(&raw[..hdr_end]).map_err(|_| ())?;
    let mut lines = head_str.split("\r\n");
    let status_line = lines.next().ok_or(())?;
    let code_u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or(())?;
    let status = StatusCode::from_u16(code_u16).map_err(|_| ())?;

    let mut is_chunked = false;
    let mut content_len: Option<usize> = None;
    let mut headers = Vec::new();
    const ALLOWED_HDRS: &[&str] = &[
        "content-type",
        "cache-control",
        "content-encoding",
        "etag",
        "last-modified",
        "location",
        "vary",
        "expires",
        "referrer-policy",
        "x-content-type-options",
    ];
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            let val = v.trim();
            if kl == "transfer-encoding" && val.to_ascii_lowercase().contains("chunked") {
                is_chunked = true;
            } else if kl == "content-length" {
                content_len = val.parse::<usize>().ok();
            } else if ALLOWED_HDRS.contains(&kl.as_str()) {
                let clean_val: String = val
                    .chars()
                    .filter(|c| *c != '\r' && *c != '\n' && !c.is_control())
                    .take(1024)
                    .collect();
                if !clean_val.is_empty() {
                    headers.push((kl, clean_val));
                }
            }
        }
    }

    let body_slice = &raw[hdr_end + 4..];
    let body = if is_head {
        Bytes::new()
    } else if is_chunked {
        Bytes::from(decode_http1_chunked(body_slice, FACADE_MAX_BODY_BYTES))
    } else if let Some(cl) = content_len {
        Bytes::copy_from_slice(&body_slice[..body_slice.len().min(cl).min(FACADE_MAX_BODY_BYTES)])
    } else {
        Bytes::copy_from_slice(&body_slice[..body_slice.len().min(FACADE_MAX_BODY_BYTES)])
    };

    Ok(FacadeResponse {
        status,
        headers,
        body,
    })
}

struct ServerShared {
    secrets: Arc<ClientSecretStore>,
    mode: VeilServerMode,
    block_ru: bool,
    padding: bool,
    allow_private_targets: bool,
    facade: Option<FacadeUpstream>,
    replay: ReplayCache,
    dns_cache: DnsCache,
    domain_filter: DomainFilterCache,
    udp_flow_sem: Arc<Semaphore>,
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
const MAX_SPLIT_PENDING_BYTES: usize = 192 * 1024; // 256 KiB POST + 192 KiB pending = 448 KiB < 512 KiB FrameDecoder cap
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

    /// Non-blocking fast path for IP literals and fresh cached domains.
    /// Returns `None` only on a domain cache miss so UDP receive loops can offload
    /// slow DNS lookups concurrently without head-of-line blocking.
    fn try_resolve_fast(
        &self,
        target: &TargetAddr,
        allow_private: bool,
    ) -> Option<Result<SocketAddr, String>> {
        let sa = match target {
            TargetAddr::Ipv4(ip, port) => SocketAddr::new(IpAddr::V4(*ip), *port),
            TargetAddr::Ipv6(ip, port) => SocketAddr::new(IpAddr::V6(*ip), *port),
            TargetAddr::Domain(host, port) => {
                let key = (host.trim().to_ascii_lowercase(), *port);
                let now = Instant::now();
                let guard = self.entries.lock().ok()?;
                let (cached, ts) = guard.get(&key)?;
                if now.duration_since(*ts) >= DNS_CACHE_TTL {
                    return None;
                }
                *cached
            }
        };
        if !allow_private && is_blocked_private_ip(sa.ip()) {
            return Some(Err("blocked private target IP".to_string()));
        }
        Some(Ok(sa))
    }

    async fn resolve(&self, target: &TargetAddr, allow_private: bool) -> Result<SocketAddr, String> {
        if let Some(fast) = self.try_resolve_fast(target, allow_private) {
            return fast;
        }
        let resolved = target.resolve_socket_addr().await?;
        if !allow_private && is_blocked_private_ip(resolved.ip()) {
            return Err("blocked private target IP".to_string());
        }
        if let TargetAddr::Domain(host, port) = target {
            let key = (host.trim().to_ascii_lowercase(), *port);
            let now = Instant::now();
            if let Ok(mut guard) = self.entries.lock() {
                if guard.len() >= DNS_CACHE_MAX_ENTRIES {
                    guard.retain(|_, (_, ts)| now.duration_since(*ts) < DNS_CACHE_TTL);
                    if guard.len() >= DNS_CACHE_MAX_ENTRIES {
                        guard.clear();
                    }
                }
                guard.insert(key, (resolved, now));
            }
        }
        Ok(resolved)
    }
}

const MAX_INFLIGHT_UDP_DNS_RESOLVES: usize = 16;

/// Sends a UDP payload using eager IPv4 socket and lazily-bound IPv6 socket.
/// When the first IPv6 packet arrives, binds `[::]:0` and spawns its return-path reader into `ret_tasks`.
struct LazyUdpFlow {
    v4: Option<Arc<UdpSocket>>,
    v6: tokio::sync::Mutex<Option<Arc<UdpSocket>>>,
    tx_ret: mpsc::Sender<(SocketAddr, Bytes)>,
    ret_tasks: Mutex<Vec<tokio::task::JoinHandle<()>>>,
    activity: ActivityClock,
    idle_secs: u64,
}

impl LazyUdpFlow {
    async fn bind(
        tx_ret: mpsc::Sender<(SocketAddr, Bytes)>,
        activity: ActivityClock,
        idle_secs: u64,
    ) -> Option<Arc<Self>> {
        let v4 = UdpSocket::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0))
            .await
            .ok()
            .map(Arc::new);
        let initial_v6 = if v4.is_none() {
            UdpSocket::bind(SocketAddr::new(
                IpAddr::V6(std::net::Ipv6Addr::UNSPECIFIED),
                0,
            ))
            .await
            .ok()
            .map(Arc::new)
        } else {
            None
        };
        if v4.is_none() && initial_v6.is_none() {
            return None;
        }
        let flow = Arc::new(Self {
            v4: v4.clone(),
            v6: tokio::sync::Mutex::new(initial_v6.clone()),
            tx_ret,
            ret_tasks: Mutex::new(Vec::new()),
            activity,
            idle_secs,
        });
        if let Some(s) = v4 {
            flow.spawn_reader(s);
        }
        if let Some(s) = initial_v6 {
            flow.spawn_reader(s);
        }
        Some(flow)
    }

    fn spawn_reader(&self, sock: Arc<UdpSocket>) {
        let tx_c = self.tx_ret.clone();
        let activity = self.activity.clone();
        let idle_dur = Duration::from_secs(self.idle_secs);
        let h = tokio::spawn(async move {
            let mut buf = vec![0u8; UDP_RELAY_RECV_BUF_SIZE];
            loop {
                match tokio::time::timeout(Duration::from_secs(15), sock.recv_from(&mut buf)).await {
                    Ok(Ok((n, src_sa))) => {
                        activity.touch();
                        if tx_c
                            .send((src_sa, Bytes::copy_from_slice(&buf[..n])))
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                    Ok(Err(_)) => break,
                    Err(_) => {
                        if activity.elapsed() >= idle_dur {
                            break;
                        }
                    }
                }
            }
        });
        if let Ok(mut g) = self.ret_tasks.lock() {
            g.push(h);
        }
    }

    async fn send_to_addr(&self, data: &[u8], dst: SocketAddr) {
        self.activity.touch();
        if dst.is_ipv4() {
            if let Some(ref s) = self.v4 {
                let _ = s.send_to(data, dst).await;
            }
            return;
        }
        let sock_v6 = {
            let mut guard = self.v6.lock().await;
            if let Some(existing) = guard.as_ref() {
                Some(existing.clone())
            } else {
                let bound = UdpSocket::bind(SocketAddr::new(
                    IpAddr::V6(std::net::Ipv6Addr::UNSPECIFIED),
                    0,
                ))
                .await
                .ok()
                .map(Arc::new);
                if let Some(ref s) = bound {
                    self.spawn_reader(s.clone());
                    *guard = Some(s.clone());
                }
                bound
            }
        };
        if let Some(s) = sock_v6 {
            let _ = s.send_to(data, dst).await;
        }
    }

    fn abort_readers(&self) {
        if let Ok(mut g) = self.ret_tasks.lock() {
            for h in g.drain(..) {
                h.abort();
            }
        }
    }
}

/// Sends a UDP payload to `target` using `LazyUdpFlow` (eager IPv4, lazy IPv6).
/// IP literals and cached domains send inline with zero spawn overhead; cache-miss
/// domains are resolved asynchronously behind `dns_sem` to prevent UDP head-of-line blocking.
async fn dispatch_lazy_udp_packet(
    shared: &Arc<ServerShared>,
    target: TargetAddr,
    udp_data: Bytes,
    flow: &Arc<LazyUdpFlow>,
    dns_sem: &Arc<Semaphore>,
) {
    if shared.is_target_blocked(&target) {
        return;
    }
    match shared
        .dns_cache
        .try_resolve_fast(&target, shared.allow_private_targets)
    {
        Some(Ok(dst_sa)) => {
            flow.send_to_addr(&udp_data, dst_sa).await;
        }
        Some(Err(_)) => {}
        None => {
            let Ok(permit) = dns_sem.clone().try_acquire_owned() else {
                return;
            };
            let sh = Arc::clone(shared);
            let fl = Arc::clone(flow);
            tokio::spawn(async move {
                let _permit = permit;
                if let Ok(dst_sa) = sh
                    .dns_cache
                    .resolve(&target, sh.allow_private_targets)
                    .await
                {
                    fl.send_to_addr(&udp_data, dst_sa).await;
                }
            });
        }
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
    // Strictly shorter than client status ACK timeout (12s) so slow targets return STATUS_ERR cleanly
    let remote = match tokio::time::timeout(Duration::from_secs(7), TcpStream::connect(sa)).await {
        Ok(Ok(s)) => s,
        _ => return Err(STATUS_ERR),
    };
    let _ = remote.set_nodelay(true);
    Ok(remote)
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

    fn get_or_create_split_session(
        self: &Arc<Self>,
        sid: &str,
        owner_secret: [u8; 32],
    ) -> Option<Arc<Mutex<SplitSession>>> {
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
                    .map(|g| {
                        let unclaimed_stale =
                            g.down_rx.is_some() && now.duration_since(g.created_at) >= Duration::from_secs(20);
                        !unclaimed_stale && now.duration_since(g.last_activity) < Duration::from_secs(300)
                    })
                    .unwrap_or(false)
            });
        }
        if let Some(existing) = map.get(sid) {
            let mut g = existing.lock().ok()?;
            if g.owner_secret != owner_secret {
                return None; // prevent cross-client Split-HTTP session hijacking
            }
            g.last_activity = now;
            drop(g);
            return Some(existing.clone());
        }
        if map.len() >= MAX_SPLIT_SESSIONS {
            return None;
        }

        let (up_tx, mut up_rx) = mpsc::channel::<(u64, Bytes)>(128);
        let (down_tx, down_rx) = mpsc::channel::<Bytes>(128);
        let sess = Arc::new(Mutex::new(SplitSession {
            created_at: now,
            last_activity: now,
            owner_secret,
            up_tx,
            down_rx: Some(down_rx),
        }));
        map.insert(sid.to_string(), sess.clone());

        let shared_worker = self.clone();
        let padding_enabled = self.padding;
        let sid_owned = sid.to_string();
        let sessions_map = self.split_sessions.clone();
        let closed_map = self.closed_split_sids.clone();
        let sess_for_worker = sess.clone();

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

            enum SplitOpenCmd {
                Tcp(TargetAddr),
                Udp,
            }

            // 1. Wait for opening frame containing [VERSION][CMD_TCP_CONNECT|CMD_UDP_RELAY][TargetAddr?] (15s total deadline)
            let open_deadline = Instant::now() + Duration::from_secs(15);
            let open_cmd = 'wait_open: loop {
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
                            {
                                if payload[1] == CMD_TCP_CONNECT {
                                    if let Ok((target, _)) = TargetAddr::decode(&payload[2..]) {
                                        break 'wait_open SplitOpenCmd::Tcp(target);
                                    }
                                } else if payload[1] == CMD_UDP_RELAY {
                                    break 'wait_open SplitOpenCmd::Udp;
                                }
                            }
                        }
                        Ok(None) => break,
                        Err(_) => return,
                    }
                }
            };

            // Wait briefly for GET stream to claim down_rx before dialing target (prevents orphan POST DoS)
            let claim_deadline = Instant::now() + Duration::from_secs(20);
            loop {
                let claimed = sess_for_worker
                    .lock()
                    .map(|g| g.down_rx.is_none())
                    .unwrap_or(true);
                if claimed {
                    break;
                }
                if Instant::now() >= claim_deadline {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }

            let mut down_padder = SmartPadder::new(padding_enabled);
            let target = match open_cmd {
                SplitOpenCmd::Tcp(t) => t,
                SplitOpenCmd::Udp => {
                    let Ok(_udp_permit) = shared_worker.udp_flow_sem.clone().try_acquire_owned()
                    else {
                        let mut out = BytesMut::new();
                        down_padder.encode_data(FRAME_DATA, &[STATUS_ERR], &mut out);
                        let _ = down_tx.send(out.freeze()).await;
                        return;
                    };
                    let activity = ActivityClock::new();
                    let (tx_ret, mut rx_ret) = mpsc::channel::<(SocketAddr, Bytes)>(256);
                    let Some(udp_flow) =
                        LazyUdpFlow::bind(tx_ret, activity.clone(), 90).await
                    else {
                        let mut out = BytesMut::new();
                        down_padder.encode_data(FRAME_DATA, &[STATUS_ERR], &mut out);
                        let _ = down_tx.send(out.freeze()).await;
                        return;
                    };
                    {
                        let mut out = BytesMut::new();
                        down_padder.encode_data(FRAME_DATA, &[STATUS_OK], &mut out);
                        if down_tx.send(out.freeze()).await.is_err() {
                            udp_flow.abort_readers();
                            return;
                        }
                    }

                    let udp_closed = Arc::new(Notify::new());
                    let udp_closed_up = udp_closed.clone();
                    let sess_up = sess_for_worker.clone();
                    let shared_up = shared_worker.clone();
                    let flow_up = udp_flow.clone();
                    let act_up = activity.clone();
                    let up_pump = tokio::spawn(async move {
                        struct NotifyOnDrop(Arc<Notify>);
                        impl Drop for NotifyOnDrop {
                            fn drop(&mut self) {
                                self.0.notify_one();
                            }
                        }
                        let _notify_guard = NotifyOnDrop(udp_closed_up);
                        let dns_sem = Arc::new(Semaphore::new(MAX_INFLIGHT_UDP_DNS_RESOLVES));

                        loop {
                            match dec.next_frame() {
                                Ok(Some((FRAME_UDP, payload))) => {
                                    act_up.touch();
                                    if let Ok((target, udp_data)) = decode_udp_frame_payload(&payload) {
                                        dispatch_lazy_udp_packet(
                                            &shared_up,
                                            target,
                                            udp_data,
                                            &flow_up,
                                            &dns_sem,
                                        )
                                        .await;
                                    }
                                }
                                Ok(Some((FRAME_CLOSE, _))) => return,
                                Ok(Some(_)) => {}
                                Ok(None) => break,
                                Err(_) => return,
                            }
                        }

                        loop {
                            match tokio::time::timeout(Duration::from_secs(15), up_rx.recv()).await {
                                Ok(Some((seq, chunk))) => {
                                    act_up.touch();
                                    if let Ok(mut g) = sess_up.lock() {
                                        g.last_activity = Instant::now();
                                    }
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
                                            Ok(Some((FRAME_UDP, payload))) => {
                                                act_up.touch();
                                                if let Ok((target, udp_data)) =
                                                    decode_udp_frame_payload(&payload)
                                                {
                                                    dispatch_lazy_udp_packet(
                                                        &shared_up,
                                                        target,
                                                        udp_data,
                                                        &flow_up,
                                                        &dns_sem,
                                                    )
                                                    .await;
                                                }
                                            }
                                            Ok(Some((FRAME_CLOSE, _))) => return,
                                            Ok(Some(_)) => {}
                                            Ok(None) => break,
                                            Err(_) => return,
                                        }
                                    }
                                }
                                Ok(None) => return,
                                Err(_) => {
                                    if act_up.elapsed() >= Duration::from_secs(90) {
                                        return;
                                    }
                                }
                            }
                        }
                    });

                    let mut out = BytesMut::with_capacity(4096);
                    let mut revoke_tick =
                        tokio::time::interval(Duration::from_secs(REVOCATION_CHECK_SECS));
                    revoke_tick.tick().await;
                    loop {
                        let recv_opt = tokio::select! {
                            _ = udp_closed.notified() => break,
                            _ = revoke_tick.tick() => {
                                if !shared_worker.secrets.is_valid_secret(&owner_secret)
                                    || activity.elapsed() >= Duration::from_secs(90)
                                {
                                    break;
                                }
                                continue;
                            }
                            res = rx_ret.recv() => res,
                        };
                        let Some((src_sa, payload)) = recv_opt else {
                            break;
                        };
                        activity.touch();
                        if let Ok(mut g) = sess_for_worker.lock() {
                            g.last_activity = Instant::now();
                        }
                        let src_target = match src_sa {
                            SocketAddr::V4(v4) => TargetAddr::Ipv4(*v4.ip(), v4.port()),
                            SocketAddr::V6(v6) => TargetAddr::Ipv6(*v6.ip(), v6.port()),
                        };
                        let encoded = encode_udp_frame_payload(&src_target, &payload);
                        if encoded.len() > crate::veil_core::MAX_FRAME_PAYLOAD {
                            continue;
                        }
                        out.clear();
                        down_padder.encode_data(FRAME_UDP, &encoded, &mut out);
                        if down_tx.send(out.split().freeze()).await.is_err() {
                            break;
                        }
                    }
                    up_pump.abort();
                    udp_flow.abort_readers();
                    return;
                }
            };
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

            let activity = ActivityClock::new();
            let client_closed = Arc::new(Notify::new());
            let cc_up = client_closed.clone();
            let act_up = activity.clone();
            let sess_up = sess_for_worker.clone();
            let up_pump = tokio::spawn(async move {
                if already_closed {
                    let _ = rem_w.shutdown().await;
                    cc_up.notify_one();
                    return;
                }
                loop {
                    match tokio::time::timeout(Duration::from_secs(30), up_rx.recv()).await {
                        Ok(Some((seq, chunk))) => {
                            act_up.touch();
                            if let Ok(mut g) = sess_up.lock() {
                                g.last_activity = Instant::now();
                            }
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
                                break;
                            }
                            let mut done = false;
                            loop {
                                match dec.next_frame() {
                                    Ok(Some((FRAME_DATA, payload))) => {
                                        act_up.touch();
                                        if !payload.is_empty()
                                            && rem_w.write_all(&payload).await.is_err()
                                        {
                                            done = true;
                                            break;
                                        }
                                    }
                                    Ok(Some((FRAME_CLOSE, _))) => {
                                        done = true;
                                        break;
                                    }
                                    Ok(Some(_)) => {}
                                    Ok(None) => break,
                                    Err(_) => {
                                        done = true;
                                        break;
                                    }
                                }
                            }
                            if done {
                                break;
                            }
                        }
                        Ok(None) => break,
                        Err(_) => {
                            if act_up.elapsed() >= RELAY_IDLE_TIMEOUT {
                                break;
                            }
                        }
                    }
                }
                let _ = rem_w.shutdown().await;
                cc_up.notify_one();
            });

            // Remote TCP -> down_tx (to Split-HTTP GET response body)
            let mut buf = vec![0u8; 32768];
            let mut out = BytesMut::with_capacity(32768 + 512);
            let mut half_closed = false;
            let mut revoke_tick =
                tokio::time::interval(Duration::from_secs(REVOCATION_CHECK_SECS));
            revoke_tick.tick().await;
            loop {
                let read_timeout = if half_closed {
                    Duration::from_secs(15)
                } else {
                    Duration::from_secs(30)
                };
                tokio::select! {
                    _ = client_closed.notified(), if !half_closed => {
                        half_closed = true;
                    }
                    _ = revoke_tick.tick() => {
                        if !shared_worker.secrets.is_valid_secret(&owner_secret) {
                            break;
                        }
                    }
                    res = tokio::time::timeout(read_timeout, rem_r.read(&mut buf)) => match res {
                        Ok(Ok(0)) => {
                            out.clear();
                            down_padder.encode_data(FRAME_CLOSE, &[], &mut out);
                            let _ = down_tx.send(out.split().freeze()).await;
                            break;
                        }
                        Ok(Ok(n)) => {
                            activity.touch();
                            if let Ok(mut g) = sess_for_worker.lock() {
                                g.last_activity = Instant::now();
                            }
                            out.clear();
                            down_padder.encode_data(FRAME_DATA, &buf[..n], &mut out);
                            if down_tx.send(out.split().freeze()).await.is_err() {
                                break;
                            }
                        }
                        Ok(Err(_)) => break,
                        Err(_) => {
                            if half_closed || activity.elapsed() >= RELAY_IDLE_TIMEOUT {
                                break;
                            }
                        }
                    }
                }
            }
            up_pump.abort();
        });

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

fn build_server_tls_pair(
    cfg: &VeilServerConfig,
) -> Result<(rustls::ServerConfig, Option<rustls::ServerConfig>, String), String> {
    let cert_path = cfg.cert_pem_path.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let key_path = cfg.key_pem_path.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let need_quic = cfg.enable_udp_quic && cfg.mode != VeilServerMode::ObscureOnly;
    match (cert_path, key_path) {
        (Some(cert_path), Some(key_path)) => {
            if need_quic {
                let (h2_cfg, quic_cfg, fp) = build_reloadable_server_tls_config_pair(
                    cert_path,
                    key_path,
                    &[b"h2", b"http/1.1"],
                    &[b"h3"],
                )?;
                Ok((h2_cfg, Some(quic_cfg), fp))
            } else {
                let (h2_cfg, fp) = build_reloadable_server_tls_config(
                    cert_path,
                    key_path,
                    &[b"h2", b"http/1.1"],
                )?;
                Ok((h2_cfg, None, fp))
            }
        }
        (Some(_), None) | (None, Some(_)) => {
            Err("Both --cert and --key must be specified together".to_string())
        }
        (None, None) => {
            let (certs, key, fp) = generate_self_signed_tls_material(&cfg.sni)?;
            let h2_cfg =
                build_server_tls_config(certs.clone(), key.clone_key(), &[b"h2", b"http/1.1"])?;
            let quic_cfg = if need_quic {
                Some(build_server_tls_config(certs, key, &[b"h3"])?)
            } else {
                None
            };
            Ok((h2_cfg, quic_cfg, fp))
        }
    }
}

/// Starts the unified Veil (QUIC/H3 + Stealth H2) & Obscure (H2 + Split-HTTP) server.
pub async fn start_veil_server(cfg: VeilServerConfig) -> Result<RunningVeilServer, String> {
    let secret = decode_veil_secret(&cfg.secret)?;
    let secrets = Arc::new(ClientSecretStore::new(secret, cfg.clients_files.clone()));
    let (h2_tls_cfg, quic_tls_cfg_opt, cert_sha256) = build_server_tls_pair(&cfg)?;
    let facade = match cfg.facade_upstream.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(url_str) => Some(FacadeUpstream::parse(url_str)?),
        None => None,
    };
    let stop_flag = Arc::new(AtomicBool::new(false));

    let shared = Arc::new(ServerShared {
        secrets: secrets.clone(),
        mode: cfg.mode,
        block_ru: cfg.block_ru,
        padding: cfg.padding,
        allow_private_targets: cfg.allow_private_targets,
        facade,
        replay: ReplayCache::new(),
        dns_cache: DnsCache::new(),
        domain_filter: DomainFilterCache::new(),
        udp_flow_sem: Arc::new(Semaphore::new(MAX_GLOBAL_UDP_FLOWS)),
        split_sessions: Arc::new(Mutex::new(HashMap::new())),
        closed_split_sids: Arc::new(Mutex::new(HashMap::new())),
    });

    // 1 & 2. Bind TCP listener (+ matching UDP QUIC endpoint on the exact same port when enabled).
    // When listen_addr.port() == 0 (ephemeral test/auto port), retry up to 8 times if the OS-picked
    // TCP port happens to be occupied or excluded on UDP (e.g. Windows Hyper-V/parallel tests).
    let (tcp_listener, tcp_addr, quic_endpoint_opt) = if let Some(quic_tls_cfg) = quic_tls_cfg_opt {
        let quic_crypto = Arc::new(
            QuicServerConfig::try_from(quic_tls_cfg)
                .map_err(|e| format!("QUIC server TLS error: {}", e))?,
        );
        let transport = Arc::new(build_tuned_quic_transport_config(false, 60));
        let max_attempts = if cfg.listen_addr.port() == 0 { 32 } else { 1 };
        let mut last_err = String::new();
        let mut bound_pair = None;
        let mut held_tcp = Vec::new();
        for _ in 0..max_attempts {
            let tcp_l = TcpListener::bind(cfg.listen_addr)
                .await
                .map_err(|e| format!("TCP bind {} failed: {}", cfg.listen_addr, e))?;
            let t_addr = tcp_l
                .local_addr()
                .map_err(|e| format!("TCP local_addr failed: {}", e))?;
            let udp_bind = SocketAddr::new(t_addr.ip(), t_addr.port());
            match bind_quic_udp_socket_with_store(
                udp_bind,
                secrets.clone(),
                QuicObfsSocketMode::ServerAuto,
            ) {
                Ok((udp_sock, runtime)) => {
                    let mut server_cfg = QuinnServerConfig::with_crypto(quic_crypto.clone());
                    server_cfg.transport_config(transport.clone());
                    let ep = Endpoint::new_with_abstract_socket(
                        EndpointConfig::default(),
                        Some(server_cfg),
                        udp_sock,
                        runtime,
                    )
                    .map_err(|e| format!("QUIC UDP endpoint {} failed: {}", udp_bind, e))?;
                    bound_pair = Some((tcp_l, t_addr, Some(ep)));
                    break;
                }
                Err(e) => {
                    last_err = e;
                    // Keep the rejected TCP listener bound until the loop finishes so the OS
                    // hands out a distinct ephemeral port on the next attempt.
                    held_tcp.push(tcp_l);
                }
            }
        }
        drop(held_tcp);
        bound_pair.ok_or_else(|| last_err)?
    } else {
        let tcp_l = TcpListener::bind(cfg.listen_addr)
            .await
            .map_err(|e| format!("TCP bind {} failed: {}", cfg.listen_addr, e))?;
        let t_addr = tcp_l
            .local_addr()
            .map_err(|e| format!("TCP local_addr failed: {}", e))?;
        (tcp_l, t_addr, None)
    };

    let tls_acceptor = TlsAcceptor::from(Arc::new(h2_tls_cfg));

    // Spawn TCP accept loop with global + per-IP concurrency caps
    let tcp_shared = shared.clone();
    let tcp_stop = stop_flag.clone();
    let tcp_sem = Arc::new(Semaphore::new(MAX_CONCURRENT_TCP_CONNS));
    let tcp_per_ip = PerIpConnLimiter::new(MAX_TCP_CONNS_PER_IP);
    tokio::spawn(async move {
        loop {
            if tcp_stop.load(Ordering::Relaxed) {
                break;
            }
            let accepted =
                tokio::time::timeout(Duration::from_millis(250), tcp_listener.accept()).await;
            let (stream, peer) = match accepted {
                Ok(Ok(pair)) => pair,
                Ok(Err(_)) => continue,
                Err(_) => continue,
            };
            let Ok(permit) = tcp_sem.clone().try_acquire_owned() else {
                drop(stream);
                continue;
            };
            let Some(ip_guard) = tcp_per_ip.try_acquire(peer.ip()) else {
                drop(stream);
                continue;
            };
            let _ = stream.set_nodelay(true);
            let acc = tls_acceptor.clone();
            let sh = tcp_shared.clone();
            tokio::spawn(async move {
                let _permit = permit;
                let _ip_guard = ip_guard;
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
                    handle_http1_connection(tls_stream, sh).await;
                }
            });
        }
    });

    // Spawn QUIC accept loop with global + per-IP concurrency caps
    let udp_addr = if let Some(endpoint) = quic_endpoint_opt {
        let bound_udp = endpoint
            .local_addr()
            .map_err(|e| format!("QUIC local_addr error: {}", e))?;

        let q_shared = shared.clone();
        let q_stop = stop_flag.clone();
        let quic_sem = Arc::new(Semaphore::new(MAX_CONCURRENT_QUIC_CONNS));
        let quic_per_ip = PerIpConnLimiter::new(MAX_QUIC_CONNS_PER_IP);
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
                let peer_ip = incoming.remote_address().ip();
                let Ok(permit) = quic_sem.clone().try_acquire_owned() else {
                    incoming.refuse();
                    continue;
                };
                let Some(ip_guard) = quic_per_ip.try_acquire(peer_ip) else {
                    incoming.refuse();
                    continue;
                };
                let sh = q_shared.clone();
                tokio::spawn(async move {
                    let _permit = permit;
                    let _ip_guard = ip_guard;
                    if let Ok(Ok(conn)) =
                        tokio::time::timeout(Duration::from_secs(10), incoming).await
                    {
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
        secrets,
    })
}

struct Http1ReqHead {
    method: Method,
    path_and_query: String,
    headers: HashMap<String, String>,
}

async fn read_http1_request_head(
    tls: &mut tokio_rustls::server::TlsStream<TcpStream>,
    buf: &mut BytesMut,
    timeout_dur: Duration,
) -> Option<Http1ReqHead> {
    let deadline = Instant::now() + timeout_dur;
    let hdr_end = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if buf.len() > 16 * 1024 {
            return None;
        }
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            return None;
        }
        let mut tmp = [0u8; 4096];
        match tokio::time::timeout(rem, tls.read(&mut tmp)).await {
            Ok(Ok(0)) | Ok(Err(_)) | Err(_) => return None,
            Ok(Ok(n)) => buf.extend_from_slice(&tmp[..n]),
        }
    };

    let head_bytes = buf.split_to(hdr_end + 4);
    let head_str = std::str::from_utf8(&head_bytes[..hdr_end]).ok()?;
    let mut lines = head_str.split("\r\n");
    let req_line = lines.next()?;
    let mut parts = req_line.split_whitespace();
    let method_str = parts.next()?;
    let path_str = parts.next()?;
    let method = Method::from_bytes(method_str.as_bytes()).ok()?;

    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    Some(Http1ReqHead {
        method,
        path_and_query: path_str.to_string(),
        headers,
    })
}

async fn read_http1_body(
    tls: &mut tokio_rustls::server::TlsStream<TcpStream>,
    buf: &mut BytesMut,
    headers: &HashMap<String, String>,
    max_bytes: usize,
) -> Result<Bytes, StatusCode> {
    let is_chunked = headers
        .get("transfer-encoding")
        .map(|v| v.to_ascii_lowercase().contains("chunked"))
        .unwrap_or(false);
    let deadline = Instant::now() + Duration::from_secs(15);

    if is_chunked {
        let mut out = BytesMut::new();
        loop {
            let line_end = loop {
                if let Some(p) = buf.windows(2).position(|w| w == b"\r\n") {
                    break p;
                }
                if buf.len() > 4096 {
                    return Err(StatusCode::BAD_REQUEST);
                }
                let rem = deadline.saturating_duration_since(Instant::now());
                if rem.is_zero() {
                    return Err(StatusCode::REQUEST_TIMEOUT);
                }
                let mut tmp = [0u8; 4096];
                match tokio::time::timeout(rem, tls.read(&mut tmp)).await {
                    Ok(Ok(0)) | Ok(Err(_)) => return Err(StatusCode::BAD_REQUEST),
                    Err(_) => return Err(StatusCode::REQUEST_TIMEOUT),
                    Ok(Ok(n)) => buf.extend_from_slice(&tmp[..n]),
                }
            };
            let line = buf.split_to(line_end + 2);
            let sz_str = std::str::from_utf8(&line[..line_end])
                .map_err(|_| StatusCode::BAD_REQUEST)?
                .split(';')
                .next()
                .unwrap_or("")
                .trim();
            let sz = usize::from_str_radix(sz_str, 16).map_err(|_| StatusCode::BAD_REQUEST)?;
            if sz == 0 {
                // Consume trailing \r\n
                while buf.len() < 2 {
                    let rem = deadline.saturating_duration_since(Instant::now());
                    if rem.is_zero() {
                        break;
                    }
                    let mut tmp = [0u8; 64];
                    match tokio::time::timeout(rem, tls.read(&mut tmp)).await {
                        Ok(Ok(n)) if n > 0 => buf.extend_from_slice(&tmp[..n]),
                        _ => break,
                    }
                }
                if buf.len() >= 2 && &buf[..2] == b"\r\n" {
                    let _ = buf.split_to(2);
                }
                return Ok(out.freeze());
            }
            if out.len().saturating_add(sz) > max_bytes {
                return Err(StatusCode::PAYLOAD_TOO_LARGE);
            }
            while buf.len() < sz + 2 {
                let rem = deadline.saturating_duration_since(Instant::now());
                if rem.is_zero() {
                    return Err(StatusCode::REQUEST_TIMEOUT);
                }
                let mut tmp = [0u8; 8192];
                match tokio::time::timeout(rem, tls.read(&mut tmp)).await {
                    Ok(Ok(0)) | Ok(Err(_)) => return Err(StatusCode::BAD_REQUEST),
                    Err(_) => return Err(StatusCode::REQUEST_TIMEOUT),
                    Ok(Ok(n)) => buf.extend_from_slice(&tmp[..n]),
                }
            }
            out.extend_from_slice(&buf.split_to(sz));
            let _ = buf.split_to(2);
        }
    }

    let content_len = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    if content_len > max_bytes {
        return Err(StatusCode::PAYLOAD_TOO_LARGE);
    }
    while buf.len() < content_len {
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            return Err(StatusCode::REQUEST_TIMEOUT);
        }
        let mut tmp = [0u8; 8192];
        match tokio::time::timeout(rem, tls.read(&mut tmp)).await {
            Ok(Ok(0)) | Ok(Err(_)) => return Err(StatusCode::BAD_REQUEST),
            Err(_) => return Err(StatusCode::REQUEST_TIMEOUT),
            Ok(Ok(n)) => buf.extend_from_slice(&tmp[..n]),
        }
    }
    Ok(buf.split_to(content_len).freeze())
}

async fn write_http1_decoy_response(
    tls: &mut tokio_rustls::server::TlsStream<TcpStream>,
    req: Option<&Http1ReqHead>,
    facade: Option<&FacadeUpstream>,
) {
    if let (Some(f), Some(r)) = (facade, req) {
        if let Ok(fr) = f
            .fetch(
                &r.method,
                &r.path_and_query,
                r.headers.get("user-agent").map(String::as_str),
                r.headers.get("accept").map(String::as_str),
                r.headers.get("accept-language").map(String::as_str),
            )
            .await
        {
            let reason = fr.status.canonical_reason().unwrap_or("OK");
            let mut resp = format!("HTTP/1.1 {} {}\r\n", fr.status.as_u16(), reason);
            for (k, v) in &fr.headers {
                resp.push_str(&format!("{}: {}\r\n", k, v));
            }
            resp.push_str(&format!(
                "content-length: {}\r\nconnection: close\r\n\r\n",
                fr.body.len()
            ));
            let _ = tokio::time::timeout(HTTP1_WRITE_TIMEOUT, async {
                let _ = tls.write_all(resp.as_bytes()).await;
                if !fr.body.is_empty() {
                    let _ = tls.write_all(&fr.body).await;
                }
                let _ = tls.shutdown().await;
            })
            .await;
            return;
        }
    }

    let body = DECOY_HTML_PAGE.as_bytes();
    let resp = format!(
        "HTTP/1.1 200 OK\r\nServer: nginx/1.26.2\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: public, max-age=300\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = tokio::time::timeout(HTTP1_WRITE_TIMEOUT, async {
        let _ = tls.write_all(resp.as_bytes()).await;
        let _ = tls.write_all(body).await;
        let _ = tls.shutdown().await;
    })
    .await;
}

/// Handles HTTP/1.1 TLS connections:
/// - Supports Cloudflare CDN -> Origin `Obscure Split-HTTP` requests (GET chunked stream & POST chunks)
/// - Routes all unauthenticated/probe traffic to the live HTTPS reverse-proxy facade (or HTML decoy).
async fn handle_http1_connection(
    mut tls: tokio_rustls::server::TlsStream<TcpStream>,
    shared: Arc<ServerShared>,
) {
    let mut buf = BytesMut::with_capacity(8192);
    let allowed = shared.allowed_h2_modes();

    for req_num in 0..500u32 {
        let timeout = if req_num == 0 {
            Duration::from_secs(8)
        } else {
            Duration::from_secs(30)
        };
        let Some(head) = read_http1_request_head(&mut tls, &mut buf, timeout).await else {
            let _ = tokio::time::timeout(Duration::from_secs(5), tls.shutdown()).await;
            return;
        };

        let token_val = head
            .headers
            .get(AUTH_HEADER_NAME)
            .or_else(|| head.headers.get(AUTH_HEADER_NAME_ALT))
            .map(String::as_str);

        let active_secrets = shared.secrets.all_secrets();
        let matched = match token_val {
            Some(val) => shared
                .replay
                .verify_header_value_multi_with_secret(&active_secrets, &allowed, val)
                .ok(),
            None => None,
        };

        let Some((MODE_OBSCURE_SPLIT, matched_secret)) = matched else {
            write_http1_decoy_response(&mut tls, Some(&head), shared.facade.as_ref()).await;
            return;
        };

        let path = head.path_and_query.split('?').next().unwrap_or("/");

        if head.method == Method::GET {
            let Some(sid) = path.rsplit('/').next().filter(|s| !s.is_empty()) else {
                write_http1_decoy_response(&mut tls, Some(&head), shared.facade.as_ref()).await;
                return;
            };
            let Some(sess) = shared.get_or_create_split_session(sid, matched_secret) else {
                write_http1_decoy_response(&mut tls, Some(&head), shared.facade.as_ref()).await;
                return;
            };
            let down_rx_opt = sess.lock().ok().and_then(|mut g| g.down_rx.take());
            let Some(mut down_rx) = down_rx_opt else {
                write_http1_decoy_response(&mut tls, Some(&head), shared.facade.as_ref()).await;
                return;
            };

            let resp_hdr = "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nCache-Control: no-cache, no-store, no-transform\r\nX-Accel-Buffering: no\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n";
            let hdr_ok = tokio::time::timeout(HTTP1_WRITE_TIMEOUT, async {
                tls.write_all(resp_hdr.as_bytes()).await?;
                tls.flush().await
            })
            .await
            .map(|r| r.is_ok())
            .unwrap_or(false);
            if !hdr_ok {
                shared.remove_split_session(sid);
                return;
            }
            while let Some(chunk) = down_rx.recv().await {
                if chunk.is_empty() {
                    continue;
                }
                let prefix = format!("{:x}\r\n", chunk.len());
                let write_ok = tokio::time::timeout(HTTP1_WRITE_TIMEOUT, async {
                    tls.write_all(prefix.as_bytes()).await?;
                    tls.write_all(&chunk).await?;
                    tls.write_all(b"\r\n").await?;
                    tls.flush().await
                })
                .await
                .map(|r| r.is_ok())
                .unwrap_or(false);
                if !write_ok {
                    break;
                }
            }
            let _ = tokio::time::timeout(Duration::from_secs(5), async {
                let _ = tls.write_all(b"0\r\n\r\n").await;
                let _ = tls.shutdown().await;
            })
            .await;
            shared.remove_split_session(sid);
            return;
        } else if head.method == Method::POST {
            let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
            if parts.len() < 2 {
                write_http1_decoy_response(&mut tls, Some(&head), shared.facade.as_ref()).await;
                return;
            }
            let seq_str = parts[parts.len() - 1];
            let sid = parts[parts.len() - 2];
            let Ok(seq) = seq_str.parse::<u64>() else {
                write_http1_decoy_response(&mut tls, Some(&head), shared.facade.as_ref()).await;
                return;
            };

            let body = match read_http1_body(&mut tls, &mut buf, &head.headers, 256 * 1024).await {
                Ok(b) => b,
                Err(status) => {
                    let resp = format!(
                        "HTTP/1.1 {} {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        status.as_u16(),
                        status.canonical_reason().unwrap_or("Error")
                    );
                    let _ = tokio::time::timeout(HTTP1_WRITE_TIMEOUT, async {
                        let _ = tls.write_all(resp.as_bytes()).await;
                        let _ = tls.shutdown().await;
                    })
                    .await;
                    return;
                }
            };

            let Some(sess) = shared.get_or_create_split_session(sid, matched_secret) else {
                let ok = tokio::time::timeout(HTTP1_WRITE_TIMEOUT, async {
                    tls.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: keep-alive\r\n\r\n",
                    )
                    .await?;
                    tls.flush().await
                })
                .await
                .map(|r| r.is_ok())
                .unwrap_or(false);
                if !ok {
                    return;
                }
                continue;
            };
            let up_tx_opt = sess.lock().ok().map(|g| g.up_tx.clone());
            let mut delivered = false;
            if let Some(up_tx) = up_tx_opt {
                if let Ok(Ok(())) =
                    tokio::time::timeout(Duration::from_secs(5), up_tx.send((seq, body))).await
                {
                    delivered = true;
                }
            }
            if !delivered {
                let ok = tokio::time::timeout(HTTP1_WRITE_TIMEOUT, async {
                    tls.write_all(
                        b"HTTP/1.1 410 Gone\r\nContent-Length: 0\r\nConnection: keep-alive\r\n\r\n",
                    )
                    .await?;
                    tls.flush().await
                })
                .await
                .map(|r| r.is_ok())
                .unwrap_or(false);
                if !ok {
                    return;
                }
                continue;
            }

            let close_conn = head
                .headers
                .get("connection")
                .map(|v| v.eq_ignore_ascii_case("close"))
                .unwrap_or(false);
            let conn_hdr = if close_conn { "close" } else { "keep-alive" };
            let ok_resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nCache-Control: no-store\r\nContent-Length: 11\r\nConnection: {}\r\n\r\n{{\"ok\":true}}",
                conn_hdr
            );
            let ok = tokio::time::timeout(HTTP1_WRITE_TIMEOUT, async {
                tls.write_all(ok_resp.as_bytes()).await?;
                tls.flush().await
            })
            .await
            .map(|r| r.is_ok())
            .unwrap_or(false);
            if !ok {
                return;
            }
            if close_conn {
                let _ = tokio::time::timeout(Duration::from_secs(5), tls.shutdown()).await;
                return;
            }
        } else {
            write_http1_decoy_response(&mut tls, Some(&head), shared.facade.as_ref()).await;
            return;
        }
    }
    let _ = tokio::time::timeout(Duration::from_secs(5), tls.shutdown()).await;
}

async fn send_h2_decoy(
    method: &Method,
    path_and_query: &str,
    user_agent: Option<&str>,
    accept: Option<&str>,
    accept_lang: Option<&str>,
    mut respond: server::SendResponse<Bytes>,
    facade: Option<&FacadeUpstream>,
) {
    if let Some(f) = facade {
        if let Ok(fr) = f
            .fetch(method, path_and_query, user_agent, accept, accept_lang)
            .await
        {
            let mut builder = Response::builder().status(fr.status);
            for (k, v) in &fr.headers {
                builder = builder.header(k.as_str(), v.as_str());
            }
            if let Ok(resp) = builder.body(()) {
                let empty_body = fr.body.is_empty();
                if let Ok(mut send) = respond.send_response(resp, empty_body) {
                    if !empty_body {
                        let _ = h2_send_all(&mut send, fr.body, true).await;
                    }
                }
                return;
            }
        }
    }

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
        .max_frame_size(16384)
        .max_concurrent_streams(256);

    let mut conn = match tokio::time::timeout(Duration::from_secs(10), builder.handshake(tls)).await
    {
        Ok(Ok(c)) => c,
        _ => return,
    };

    struct ActiveStreamGuard(Arc<AtomicUsize>);
    impl Drop for ActiveStreamGuard {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::Relaxed);
        }
    }

    let active_streams = Arc::new(AtomicUsize::new(0));
    let has_authed = Arc::new(AtomicBool::new(false));
    let unauth_requests = Arc::new(AtomicUsize::new(0));
    let conn_started = Instant::now();
    let mut seen_any_stream = false;

    loop {
        let authed = has_authed.load(Ordering::Relaxed);
        if !authed && unauth_requests.load(Ordering::Relaxed) >= MAX_UNAUTH_H2_REQUESTS {
            break;
        }
        // Guard against unauthenticated H2 Slowloris & decoy probe floods:
        // - 10s deadline before the first request arrives
        // - 15s total unauthenticated connection lifetime (and max 4 decoy requests)
        // - 60s idle deadline whenever zero streams are active on authenticated connections
        let next_stream = if !seen_any_stream {
            match tokio::time::timeout(Duration::from_secs(10), conn.accept()).await {
                Ok(opt) => opt,
                Err(_) => break,
            }
        } else if !authed {
            let rem = UNAUTH_H2_MAX_LIFETIME.saturating_sub(conn_started.elapsed());
            if rem.is_zero() {
                break;
            }
            match tokio::time::timeout(rem, conn.accept()).await {
                Ok(opt) => opt,
                Err(_) => break,
            }
        } else if active_streams.load(Ordering::Relaxed) == 0 {
            match tokio::time::timeout(Duration::from_secs(60), conn.accept()).await {
                Ok(opt) => opt,
                Err(_) => break,
            }
        } else {
            conn.accept().await
        };

        let Some(stream_res) = next_stream else {
            break;
        };
        let (req, respond) = match stream_res {
            Ok(pair) => pair,
            Err(_) => break,
        };
        seen_any_stream = true;
        active_streams.fetch_add(1, Ordering::Relaxed);
        let guard = ActiveStreamGuard(active_streams.clone());
        let sh = shared.clone();
        let ha = has_authed.clone();
        let ur = unauth_requests.clone();
        tokio::spawn(async move {
            let _guard = guard;
            handle_h2_request(req, respond, sh, ha, ur).await;
        });
    }
}

async fn handle_h2_request(
    req: http::Request<h2::RecvStream>,
    mut respond: server::SendResponse<Bytes>,
    shared: Arc<ServerShared>,
    has_authed: Arc<AtomicBool>,
    unauth_requests: Arc<AtomicUsize>,
) {
    let method = req.method().clone();
    let path_and_query = req
        .uri()
        .path_and_query()
        .map(|pq| pq.as_str().to_string())
        .unwrap_or_else(|| "/".to_string());
    let ua_hdr = req
        .headers()
        .get("user-agent")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let accept_hdr = req
        .headers()
        .get("accept")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let lang_hdr = req
        .headers()
        .get("accept-language")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    let allowed = shared.allowed_h2_modes();
    let token_val = req
        .headers()
        .get(AUTH_HEADER_NAME)
        .or_else(|| req.headers().get(AUTH_HEADER_NAME_ALT))
        .and_then(|v| v.to_str().ok());

    let active_secrets = shared.secrets.all_secrets();
    let (matched_mode, matched_secret) = match token_val {
        Some(val) => match shared
            .replay
            .verify_header_value_multi_with_secret(&active_secrets, &allowed, val)
        {
            Ok(pair) => pair,
            Err(_) => {
                unauth_requests.fetch_add(1, Ordering::Relaxed);
                // Invalid or replayed auth -> silently serve live HTTPS facade or web decoy!
                send_h2_decoy(
                    &method,
                    &path_and_query,
                    ua_hdr.as_deref(),
                    accept_hdr.as_deref(),
                    lang_hdr.as_deref(),
                    respond,
                    shared.facade.as_ref(),
                )
                .await;
                return;
            }
        },
        None => {
            unauth_requests.fetch_add(1, Ordering::Relaxed);
            send_h2_decoy(
                &method,
                &path_and_query,
                ua_hdr.as_deref(),
                accept_hdr.as_deref(),
                lang_hdr.as_deref(),
                respond,
                shared.facade.as_ref(),
            )
            .await;
            return;
        }
    };
    has_authed.store(true, Ordering::Relaxed);

    let path = req.uri().path().to_string();

    if matched_mode == MODE_OBSCURE_SPLIT {
        handle_split_http_request(method, &path, req.into_body(), respond, shared, matched_secret)
            .await;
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
            send_h2_decoy(
                &method,
                &path_and_query,
                ua_hdr.as_deref(),
                accept_hdr.as_deref(),
                lang_hdr.as_deref(),
                respond,
                shared.facade.as_ref(),
            )
            .await;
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
                            send_h2_decoy(
                                &method,
                                &path_and_query,
                                ua_hdr.as_deref(),
                                accept_hdr.as_deref(),
                                lang_hdr.as_deref(),
                                respond,
                                shared.facade.as_ref(),
                            )
                            .await;
                            return;
                        }
                    }
                }
            }
            _ => {
                send_h2_decoy(
                    &method,
                    &path_and_query,
                    ua_hdr.as_deref(),
                    accept_hdr.as_deref(),
                    lang_hdr.as_deref(),
                    respond,
                    shared.facade.as_ref(),
                )
                .await;
                return;
            }
        }
    };

    if open_payload.len() < 2 || open_payload[0] != VEIL_PROTO_VERSION {
        send_h2_decoy(
            &method,
            &path_and_query,
            ua_hdr.as_deref(),
            accept_hdr.as_deref(),
            lang_hdr.as_deref(),
            respond,
            shared.facade.as_ref(),
        )
        .await;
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

            let activity = ActivityClock::new();
            let client_closed = Arc::new(Notify::new());
            let cc_up = client_closed.clone();
            let act_up = activity.clone();
            let up_task = tokio::spawn(async move {
                while let Some(chunk_res) = recv_body.data().await {
                    let data = match chunk_res {
                        Ok(d) => d,
                        Err(_) => break,
                    };
                    act_up.touch();
                    let _ = recv_body.flow_control().release_capacity(data.len());
                    dec.push(&data);
                    loop {
                        match dec.next_frame() {
                            Ok(Some((FRAME_DATA, payload))) => {
                                act_up.touch();
                                if !payload.is_empty() && rem_w.write_all(&payload).await.is_err() {
                                    cc_up.notify_one();
                                    return;
                                }
                            }
                            Ok(Some((FRAME_CLOSE, _))) => {
                                let _ = rem_w.shutdown().await;
                                cc_up.notify_one();
                                return;
                            }
                            Ok(Some(_)) => {}
                            Ok(None) => break,
                            Err(_) => {
                                cc_up.notify_one();
                                return;
                            }
                        }
                    }
                }
                let _ = rem_w.shutdown().await;
                cc_up.notify_one();
            });

            let mut buf = vec![0u8; 32768];
            let mut out = BytesMut::with_capacity(32768 + 512);
            let mut half_closed = false;
            let mut revoke_tick =
                tokio::time::interval(Duration::from_secs(REVOCATION_CHECK_SECS));
            revoke_tick.tick().await;
            loop {
                let read_timeout = if half_closed {
                    Duration::from_secs(15)
                } else {
                    Duration::from_secs(30)
                };
                tokio::select! {
                    _ = client_closed.notified(), if !half_closed => {
                        // Preserve TCP half-close: keep draining remote response for up to 15s idle
                        half_closed = true;
                    }
                    _ = revoke_tick.tick() => {
                        if !shared.secrets.is_valid_secret(&matched_secret) {
                            break;
                        }
                    }
                    res = tokio::time::timeout(read_timeout, rem_r.read(&mut buf)) => match res {
                        Ok(Ok(0)) => {
                            out.clear();
                            padder.encode_data(FRAME_CLOSE, &[], &mut out);
                            let _ = h2_send_all(&mut send_stream, out.split().freeze(), true).await;
                            break;
                        }
                        Ok(Ok(n)) => {
                            activity.touch();
                            out.clear();
                            padder.encode_data(FRAME_DATA, &buf[..n], &mut out);
                            if h2_send_all(&mut send_stream, out.split().freeze(), false)
                                .await
                                .is_err()
                            {
                                break;
                            }
                        }
                        Ok(Err(_)) => break,
                        Err(_) => {
                            if half_closed || activity.elapsed() >= RELAY_IDLE_TIMEOUT {
                                break;
                            }
                        }
                    }
                }
            }
            up_task.abort();
        }
        CMD_UDP_RELAY => {
            let Ok(_udp_permit) = shared.udp_flow_sem.clone().try_acquire_owned() else {
                let mut out = BytesMut::new();
                padder.encode_data(FRAME_DATA, &[STATUS_ERR], &mut out);
                let _ = h2_send_all(&mut send_stream, out.freeze(), true).await;
                return;
            };
            let activity = ActivityClock::new();
            let (tx_ret, mut rx_ret) = mpsc::channel::<(SocketAddr, Bytes)>(256);
            let Some(udp_flow) = LazyUdpFlow::bind(tx_ret, activity.clone(), 90).await else {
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
                    udp_flow.abort_readers();
                    return;
                }
            }

            let udp_closed = Arc::new(Notify::new());
            let udp_closed_up = udp_closed.clone();
            let shared_up = shared.clone();
            let flow_up = udp_flow.clone();
            let act_up = activity.clone();
            let up_task = tokio::spawn(async move {
                struct NotifyOnDrop(Arc<Notify>);
                impl Drop for NotifyOnDrop {
                    fn drop(&mut self) {
                        self.0.notify_one();
                    }
                }
                let _notify_guard = NotifyOnDrop(udp_closed_up);
                let dns_sem = Arc::new(Semaphore::new(MAX_INFLIGHT_UDP_DNS_RESOLVES));
                // Drain any UDP frames already buffered alongside the opening frame
                loop {
                    match dec.next_frame() {
                        Ok(Some((FRAME_UDP, payload))) => {
                            act_up.touch();
                            if let Ok((target, udp_data)) = decode_udp_frame_payload(&payload) {
                                dispatch_lazy_udp_packet(
                                    &shared_up,
                                    target,
                                    udp_data,
                                    &flow_up,
                                    &dns_sem,
                                )
                                .await;
                            }
                        }
                        Ok(Some((FRAME_CLOSE, _))) => return,
                        Ok(Some(_)) => {}
                        Ok(None) => break,
                        Err(_) => return,
                    }
                }
                while let Some(chunk_res) = recv_body.data().await {
                    let data = match chunk_res {
                        Ok(d) => d,
                        Err(_) => break,
                    };
                    act_up.touch();
                    let _ = recv_body.flow_control().release_capacity(data.len());
                    dec.push(&data);
                    loop {
                        match dec.next_frame() {
                            Ok(Some((FRAME_UDP, payload))) => {
                                act_up.touch();
                                if let Ok((target, udp_data)) = decode_udp_frame_payload(&payload) {
                                    dispatch_lazy_udp_packet(
                                        &shared_up,
                                        target,
                                        udp_data,
                                        &flow_up,
                                        &dns_sem,
                                    )
                                    .await;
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
            let mut revoke_tick =
                tokio::time::interval(Duration::from_secs(REVOCATION_CHECK_SECS));
            revoke_tick.tick().await;
            loop {
                let recv_opt = tokio::select! {
                    _ = udp_closed.notified() => break,
                    _ = revoke_tick.tick() => {
                        if !shared.secrets.is_valid_secret(&matched_secret)
                            || activity.elapsed() >= Duration::from_secs(90)
                        {
                            break;
                        }
                        continue;
                    }
                    res = rx_ret.recv() => res,
                };
                let Some((src_sa, payload)) = recv_opt else {
                    break;
                };
                activity.touch();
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
            udp_flow.abort_readers();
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
    owner_secret: [u8; 32],
) {
    // Parse /cdn/v1/feed/<sid> (GET) or /api/v2/events/<sid>/<seq> (POST)
    if method == Method::GET {
        let Some(sid) = path.rsplit('/').next().filter(|s| !s.is_empty()) else {
            send_h2_decoy(&method, path, None, None, None, respond, shared.facade.as_ref()).await;
            return;
        };
        let Some(sess) = shared.get_or_create_split_session(sid, owner_secret) else {
            send_h2_decoy(&method, path, None, None, None, respond, shared.facade.as_ref()).await;
            return;
        };
        let down_rx_opt = sess.lock().ok().and_then(|mut g| g.down_rx.take());
        let Some(mut down_rx) = down_rx_opt else {
            send_h2_decoy(&method, path, None, None, None, respond, shared.facade.as_ref()).await;
            return;
        };

        let resp = Response::builder()
            .status(StatusCode::OK)
            .header("content-type", "application/octet-stream")
            .header("cache-control", "no-cache, no-store, no-transform")
            .header("x-accel-buffering", "no")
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
            send_h2_decoy(&method, path, None, None, None, respond, shared.facade.as_ref()).await;
            return;
        }
        let seq_str = parts[parts.len() - 1];
        let sid = parts[parts.len() - 2];
        let Ok(seq) = seq_str.parse::<u64>() else {
            send_h2_decoy(&method, path, None, None, None, respond, shared.facade.as_ref()).await;
            return;
        };

        let send_err_status = |mut r: server::SendResponse<Bytes>, status: StatusCode| {
            if let Ok(resp) = Response::builder().status(status).body(()) {
                let _ = r.send_response(resp, true);
            }
        };

        let mut body = BytesMut::new();
        let body_deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let remaining = body_deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                send_err_status(respond, StatusCode::REQUEST_TIMEOUT);
                return;
            }
            match tokio::time::timeout(remaining, recv_body.data()).await {
                Ok(Some(Ok(data))) => {
                    let _ = recv_body.flow_control().release_capacity(data.len());
                    body.extend_from_slice(&data);
                    if body.len() > 256 * 1024 {
                        send_err_status(respond, StatusCode::PAYLOAD_TOO_LARGE);
                        return;
                    }
                }
                Ok(None) => break,
                _ => {
                    send_err_status(respond, StatusCode::BAD_REQUEST);
                    return;
                }
            }
        }

        let Some(sess) = shared.get_or_create_split_session(sid, owner_secret) else {
            send_err_status(respond, StatusCode::NOT_FOUND);
            return;
        };
        let up_tx_opt = sess.lock().ok().map(|g| g.up_tx.clone());
        let mut delivered = false;
        if let Some(up_tx) = up_tx_opt {
            if let Ok(Ok(())) =
                tokio::time::timeout(Duration::from_secs(5), up_tx.send((seq, body.freeze()))).await
            {
                delivered = true;
            }
        }
        if !delivered {
            send_err_status(respond, StatusCode::GONE);
            return;
        }

        let resp = Response::builder()
            .status(StatusCode::OK)
            .header("content-type", "application/json")
            .header("cache-control", "no-store")
            .body(())
            .unwrap();
        if let Ok(mut send) = respond.send_response(resp, false) {
            let _ = h2_send_all(&mut send, Bytes::from_static(b"{\"ok\":true}"), true).await;
        }
    } else {
        send_h2_decoy(&method, path, None, None, None, respond, shared.facade.as_ref()).await;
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

    let active_secrets = shared.secrets.all_secrets();
    let Ok((_, matched_secret)) = shared
        .replay
        .verify_token_multi_with_secret(&active_secrets, &[MODE_VEIL_QUIC], &token)
    else {
        // Do NOT emit raw STATUS_ERR (0x01) to unauthenticated ALPN h3 probers (active-probing oracle);
        // close cleanly with HTTP/3 NO_ERROR (0x0100).
        conn.close(0x0100u32.into(), b"h3");
        return;
    };

    if auth_send.write_all(&[STATUS_OK]).await.is_err() {
        return;
    }
    let _ = auth_send.finish();

    // 2. Shared UDP flow table + lazy server->client uni overflow stream for oversized (> MTU)
    //    return packets, so QUIC DATAGRAM and CMD_UDP_RELAY streams always reuse the EXACT SAME
    //    UDP source port per flow_id (single-port Full Cone NAT for games & anti-cheats).
    struct FlowTaskGuard(QuicFlowTaskList);
    impl Drop for FlowTaskGuard {
        fn drop(&mut self) {
            if let Ok(mut list) = self.0.lock() {
                for h in list.drain(..) {
                    h.abort();
                }
            }
        }
    }
    let sockets: UdpFlowSocketMap = Arc::new(Mutex::new(HashMap::new()));
    let uni_overflow: QuicUniOverflowTx = Arc::new(tokio::sync::Mutex::new(None));
    let flow_tasks: QuicFlowTaskList = Arc::new(Mutex::new(Vec::new()));
    let _flow_tasks_guard = FlowTaskGuard(flow_tasks.clone());

    let dgram_conn = conn.clone();
    let dgram_shared = shared.clone();
    let dgram_sockets = sockets.clone();
    let dgram_uni_overflow = uni_overflow.clone();
    let dgram_flow_tasks = flow_tasks.clone();
    let dgram_task = tokio::spawn(async move {
        let dns_sem = Arc::new(Semaphore::new(MAX_INFLIGHT_UDP_DNS_RESOLVES));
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
            match dgram_shared
                .dns_cache
                .try_resolve_fast(&target, dgram_shared.allow_private_targets)
            {
                Some(Ok(dst_sa)) => {
                    let Some(flow) = get_or_spawn_quic_udp_flow(
                        flow_id,
                        &dgram_conn,
                        &dgram_sockets,
                        &dgram_uni_overflow,
                        &dgram_flow_tasks,
                        &dgram_shared,
                    )
                    .await
                    else {
                        continue;
                    };
                    send_quic_udp_flow_packet(
                        &flow,
                        flow_id,
                        &payload,
                        dst_sa,
                        &dgram_conn,
                        &dgram_sockets,
                        &dgram_uni_overflow,
                        &dgram_flow_tasks,
                        dgram_shared.padding,
                    )
                    .await;
                }
                Some(Err(_)) => continue,
                None => {
                    // Cache-miss domain: resolve concurrently so a slow DNS lookup never stalls
                    // other UDP datagrams/games on this QUIC connection.
                    let Ok(permit) = dns_sem.clone().try_acquire_owned() else {
                        continue;
                    };
                    let sh = dgram_shared.clone();
                    let conn_c = dgram_conn.clone();
                    let socks_c = dgram_sockets.clone();
                    let uni_c = dgram_uni_overflow.clone();
                    let tasks_c = dgram_flow_tasks.clone();
                    tokio::spawn(async move {
                        let _permit = permit;
                        let Ok(dst_sa) = sh
                            .dns_cache
                            .resolve(&target, sh.allow_private_targets)
                            .await
                        else {
                            return;
                        };
                        if conn_c.close_reason().is_some() {
                            return;
                        }
                        let Some(flow) = get_or_spawn_quic_udp_flow(
                            flow_id,
                            &conn_c,
                            &socks_c,
                            &uni_c,
                            &tasks_c,
                            &sh,
                        )
                        .await
                        else {
                            return;
                        };
                        send_quic_udp_flow_packet(
                            &flow,
                            flow_id,
                            &payload,
                            dst_sa,
                            &conn_c,
                            &socks_c,
                            &uni_c,
                            &tasks_c,
                            sh.padding,
                        )
                        .await;
                    });
                }
            }
        }
    });

    // 3. Accept multiplexed bidirectional TCP & overflow UDP streams, while enforcing live PSK revocation
    let mut revoke_tick = tokio::time::interval(Duration::from_secs(10));
    revoke_tick.tick().await;
    loop {
        tokio::select! {
            _ = revoke_tick.tick() => {
                if !shared.secrets.is_valid_secret(&matched_secret) {
                    conn.close(0x0100u32.into(), b"revoked");
                    break;
                }
            }
            bi = conn.accept_bi() => {
                let Ok((q_send, q_recv)) = bi else { break; };
                if !shared.secrets.is_valid_secret(&matched_secret) {
                    conn.close(0x0100u32.into(), b"revoked");
                    break;
                }
                let sh = shared.clone();
                let c = conn.clone();
                let s = sockets.clone();
                let u = uni_overflow.clone();
                let ft = flow_tasks.clone();
                tokio::spawn(async move {
                    handle_quic_tcp_stream(q_send, q_recv, c, s, u, ft, sh).await;
                });
            }
        }
    }
    dgram_task.abort();
}

async fn send_via_quic_uni_overflow(
    conn: &quinn::Connection,
    uni_overflow: &QuicUniOverflowTx,
    padding_enabled: bool,
    flow_tasks: &QuicFlowTaskList,
    flow_id: u32,
    src_target: TargetAddr,
    payload: Bytes,
) {
    let tx = {
        let mut guard = uni_overflow.lock().await;
        let need_new = guard.as_ref().map(|t| t.is_closed()).unwrap_or(true);
        if need_new {
            let Ok(mut send_stream) =
                tokio::time::timeout(Duration::from_secs(5), conn.open_uni())
                    .await
                    .unwrap_or_else(|_| Err(quinn::ConnectionError::TimedOut))
            else {
                return;
            };
            let mut padder = SmartPadder::new(padding_enabled);
            if write_framed_async(
                &mut send_stream,
                &mut padder,
                FRAME_DATA,
                &[VEIL_PROTO_VERSION, CMD_UDP_RELAY],
            )
            .await
            .is_err()
            {
                return;
            }
            let (tx_new, mut rx_new) = mpsc::channel::<(u32, TargetAddr, Bytes)>(256);
            let writer_handle = tokio::spawn(async move {
                while let Some((fid, target, data)) = rx_new.recv().await {
                    let encoded = encode_udp_frame_payload(&target, &data);
                    if 4 + encoded.len() > crate::veil_core::MAX_FRAME_PAYLOAD {
                        continue;
                    }
                    let mut body = Vec::with_capacity(4 + encoded.len());
                    body.extend_from_slice(&fid.to_be_bytes());
                    body.extend_from_slice(&encoded);
                    if write_framed_async(&mut send_stream, &mut padder, FRAME_UDP, &body)
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
                let _ = write_framed_async(&mut send_stream, &mut padder, FRAME_CLOSE, &[]).await;
                let _ = send_stream.finish();
            });
            if let Ok(mut list) = flow_tasks.lock() {
                list.retain(|h| !h.is_finished());
                list.push(writer_handle);
            }
            *guard = Some(tx_new.clone());
            tx_new
        } else {
            guard.as_ref().unwrap().clone()
        }
    };
    let _ = tx.try_send((flow_id, src_target, payload));
}

#[allow(clippy::too_many_arguments)]
fn spawn_quic_udp_reader(
    ret_sock: Arc<UdpSocket>,
    flow_id: u32,
    ret_conn: quinn::Connection,
    ret_sockets: UdpFlowSocketMap,
    ret_flow: Arc<SharedQuicUdpFlow>,
    ret_uni: QuicUniOverflowTx,
    ret_tasks: QuicFlowTaskList,
    padding_enabled: bool,
) {
    let tasks_for_push = ret_tasks.clone();
    let h = tokio::spawn(async move {
        let mut buf = vec![0u8; UDP_RELAY_RECV_BUF_SIZE];
        let idle_dur = Duration::from_secs(QUIC_UDP_FLOW_IDLE_SECS);
        loop {
            match tokio::time::timeout(Duration::from_secs(15), ret_sock.recv_from(&mut buf)).await
            {
                Ok(Ok((n, src_sa))) => {
                    ret_flow.last_active.touch();
                    let src_target = match src_sa {
                        SocketAddr::V4(v4) => TargetAddr::Ipv4(*v4.ip(), v4.port()),
                        SocketAddr::V6(v6) => TargetAddr::Ipv6(*v6.ip(), v6.port()),
                    };
                    let dgram = encode_quic_udp_datagram(flow_id, &src_target, &buf[..n]);
                    match ret_conn.send_datagram(dgram) {
                        Ok(()) => {}
                        Err(quinn::SendDatagramError::TooLarge) => {
                            let payload = Bytes::copy_from_slice(&buf[..n]);
                            let sent_via_bi = ret_flow
                                .overflow_ret_tx
                                .lock()
                                .ok()
                                .and_then(|g| g.clone())
                                .map(|tx| tx.try_send((src_sa, payload.clone())).is_ok())
                                .unwrap_or(false);
                            if !sent_via_bi {
                                send_via_quic_uni_overflow(
                                    &ret_conn,
                                    &ret_uni,
                                    padding_enabled,
                                    &ret_tasks,
                                    flow_id,
                                    src_target,
                                    payload,
                                )
                                .await;
                            }
                        }
                        Err(_) => break,
                    }
                }
                Ok(Err(_)) => break,
                Err(_) => {
                    if ret_conn.close_reason().is_some()
                        || ret_flow.last_active.elapsed() >= idle_dur
                    {
                        break;
                    }
                }
            }
        }
        let should_remove =
            ret_conn.close_reason().is_some() || ret_flow.last_active.elapsed() >= idle_dur;
        if should_remove {
            if let Ok(mut g) = ret_sockets.lock() {
                if g.get(&flow_id)
                    .map(|cur| Arc::ptr_eq(cur, &ret_flow))
                    .unwrap_or(false)
                {
                    g.remove(&flow_id);
                }
            }
        }
    });
    if let Ok(mut list) = tasks_for_push.lock() {
        list.retain(|t| !t.is_finished());
        list.push(h);
    };
}

#[allow(clippy::too_many_arguments)]
async fn send_quic_udp_flow_packet(
    flow: &Arc<SharedQuicUdpFlow>,
    flow_id: u32,
    payload: &[u8],
    dst_sa: SocketAddr,
    conn: &quinn::Connection,
    sockets: &UdpFlowSocketMap,
    uni_overflow: &QuicUniOverflowTx,
    flow_tasks: &QuicFlowTaskList,
    padding_enabled: bool,
) {
    flow.last_active.touch();
    if dst_sa.is_ipv4() {
        if let Some(ref sock) = flow.v4 {
            let _ = sock.send_to(payload, dst_sa).await;
        }
        return;
    }
    let sock_v6 = {
        let mut guard = flow.v6.lock().await;
        if let Some(existing) = guard.as_ref() {
            Some(existing.clone())
        } else {
            let bound = UdpSocket::bind(SocketAddr::new(
                IpAddr::V6(std::net::Ipv6Addr::UNSPECIFIED),
                0,
            ))
            .await
            .ok()
            .map(Arc::new);
            if let Some(ref s) = bound {
                spawn_quic_udp_reader(
                    s.clone(),
                    flow_id,
                    conn.clone(),
                    sockets.clone(),
                    flow.clone(),
                    uni_overflow.clone(),
                    flow_tasks.clone(),
                    padding_enabled,
                );
                *guard = Some(s.clone());
            }
            bound
        }
    };
    if let Some(sock) = sock_v6 {
        let _ = sock.send_to(payload, dst_sa).await;
    }
}

async fn get_or_spawn_quic_udp_flow(
    flow_id: u32,
    conn: &quinn::Connection,
    sockets: &UdpFlowSocketMap,
    uni_overflow: &QuicUniOverflowTx,
    flow_tasks: &QuicFlowTaskList,
    shared: &Arc<ServerShared>,
) -> Option<Arc<SharedQuicUdpFlow>> {
    if let Some(existing) = sockets.lock().ok().and_then(|g| g.get(&flow_id).cloned()) {
        existing.last_active.touch();
        return Some(existing);
    }
    if sockets
        .lock()
        .map(|g| g.len() >= MAX_QUIC_UDP_FLOWS_PER_CONN)
        .unwrap_or(true)
    {
        return None;
    }
    let global_permit = shared.udp_flow_sem.clone().try_acquire_owned().ok()?;
    let v4 = UdpSocket::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0))
        .await
        .ok()
        .map(Arc::new);
    let initial_v6 = if v4.is_none() {
        UdpSocket::bind(SocketAddr::new(
            IpAddr::V6(std::net::Ipv6Addr::UNSPECIFIED),
            0,
        ))
        .await
        .ok()
        .map(Arc::new)
    } else {
        None
    };
    if v4.is_none() && initial_v6.is_none() {
        return None;
    }
    let flow = Arc::new(SharedQuicUdpFlow {
        v4: v4.clone(),
        v6: tokio::sync::Mutex::new(initial_v6.clone()),
        last_active: ActivityClock::new(),
        overflow_ret_tx: Arc::new(Mutex::new(None)),
        _global_permit: global_permit,
    });
    let inserted = if let Ok(mut g) = sockets.lock() {
        if let Some(raced) = g.get(&flow_id).cloned() {
            raced.last_active.touch();
            return Some(raced);
        }
        if g.len() >= MAX_QUIC_UDP_FLOWS_PER_CONN {
            return None;
        }
        g.insert(flow_id, flow.clone());
        true
    } else {
        false
    };
    if !inserted {
        return None;
    }

    // Spawn return-path reader for initial IPv4 socket (IPv6 bound lazily on first IPv6 send).
    // Small packets return via 0-latency QUIC DATAGRAM; oversized (> MTU) return packets
    // transparently spill to the attached CMD_UDP_RELAY bi-stream or per-conn uni overflow stream.
    for ret_sock in [v4, initial_v6].into_iter().flatten() {
        spawn_quic_udp_reader(
            ret_sock,
            flow_id,
            conn.clone(),
            sockets.clone(),
            flow.clone(),
            uni_overflow.clone(),
            flow_tasks.clone(),
            shared.padding,
        );
    }

    Some(flow)
}

async fn handle_quic_tcp_stream(
    mut q_send: quinn::SendStream,
    mut q_recv: quinn::RecvStream,
    conn: quinn::Connection,
    sockets: UdpFlowSocketMap,
    uni_overflow: QuicUniOverflowTx,
    flow_tasks: QuicFlowTaskList,
    shared: Arc<ServerShared>,
) {
    let mut padder = SmartPadder::new(shared.padding);
    let open = match tokio::time::timeout(Duration::from_secs(10), read_frame_async(&mut q_recv))
        .await
    {
        Ok(Ok(Some((FRAME_DATA, payload)))) => payload,
        _ => return,
    };

    if open.len() < 2 || open[0] != VEIL_PROTO_VERSION {
        let _ = write_framed_async(&mut q_send, &mut padder, FRAME_DATA, &[STATUS_ERR]).await;
        let _ = q_send.finish();
        return;
    }

    if open[1] == CMD_UDP_RELAY {
        let bound_flow_id = if open.len() >= 6 {
            Some(u32::from_be_bytes([open[2], open[3], open[4], open[5]]))
        } else {
            None
        };

        let (tx_ret, mut rx_ret) = mpsc::channel::<(SocketAddr, Bytes)>(256);

        enum QuicUdpBackend {
            Shared {
                flow_id: u32,
                flow: Arc<SharedQuicUdpFlow>,
                conn: quinn::Connection,
                sockets: UdpFlowSocketMap,
                uni_overflow: QuicUniOverflowTx,
                flow_tasks: QuicFlowTaskList,
            },
            Standalone {
                flow: Arc<LazyUdpFlow>,
                _permit: OwnedSemaphorePermit,
            },
        }

        let (backend, activity, clear_flow_opt) = if let Some(fid) = bound_flow_id {
            let Some(flow) = get_or_spawn_quic_udp_flow(
                fid,
                &conn,
                &sockets,
                &uni_overflow,
                &flow_tasks,
                &shared,
            )
            .await
            else {
                let _ = write_framed_async(&mut q_send, &mut padder, FRAME_DATA, &[STATUS_ERR]).await;
                let _ = q_send.finish();
                return;
            };
            if let Ok(mut g) = flow.overflow_ret_tx.lock() {
                *g = Some(tx_ret);
            }
            let act = flow.last_active.clone();
            let clear = Some(flow.clone());
            (
                QuicUdpBackend::Shared {
                    flow_id: fid,
                    flow,
                    conn: conn.clone(),
                    sockets: sockets.clone(),
                    uni_overflow: uni_overflow.clone(),
                    flow_tasks: flow_tasks.clone(),
                },
                act,
                clear,
            )
        } else {
            let Ok(permit) = shared.udp_flow_sem.clone().try_acquire_owned() else {
                let _ = write_framed_async(&mut q_send, &mut padder, FRAME_DATA, &[STATUS_ERR]).await;
                let _ = q_send.finish();
                return;
            };
            let act = ActivityClock::new();
            let Some(lazy_flow) =
                LazyUdpFlow::bind(tx_ret, act.clone(), QUIC_UDP_FLOW_IDLE_SECS).await
            else {
                let _ = write_framed_async(&mut q_send, &mut padder, FRAME_DATA, &[STATUS_ERR]).await;
                let _ = q_send.finish();
                return;
            };
            (
                QuicUdpBackend::Standalone {
                    flow: lazy_flow,
                    _permit: permit,
                },
                act,
                None,
            )
        };

        struct ClearOverflowTxGuard(Option<Arc<SharedQuicUdpFlow>>);
        impl Drop for ClearOverflowTxGuard {
            fn drop(&mut self) {
                if let Some(ref flow) = self.0 {
                    if let Ok(mut g) = flow.overflow_ret_tx.lock() {
                        *g = None;
                    }
                }
            }
        }
        let _clear_overflow_guard = ClearOverflowTxGuard(clear_flow_opt);

        if write_framed_async(&mut q_send, &mut padder, FRAME_DATA, &[STATUS_OK])
            .await
            .is_err()
        {
            if let QuicUdpBackend::Standalone { ref flow, .. } = backend {
                flow.abort_readers();
            }
            return;
        }

        let standalone_to_abort = match backend {
            QuicUdpBackend::Standalone { ref flow, .. } => Some(flow.clone()),
            QuicUdpBackend::Shared { .. } => None,
        };

        let udp_closed = Arc::new(Notify::new());
        let udp_closed_up = udp_closed.clone();
        let shared_up = shared.clone();
        let act_up = activity.clone();
        let up_task = tokio::spawn(async move {
            struct NotifyOnDrop(Arc<Notify>);
            impl Drop for NotifyOnDrop {
                fn drop(&mut self) {
                    self.0.notify_one();
                }
            }
            let _notify_guard = NotifyOnDrop(udp_closed_up);
            let dns_sem = Arc::new(Semaphore::new(MAX_INFLIGHT_UDP_DNS_RESOLVES));
            loop {
                match read_frame_async(&mut q_recv).await {
                    Ok(Some((FRAME_UDP, payload))) => {
                        act_up.touch();
                        if let Ok((target, udp_data)) = decode_udp_frame_payload(&payload) {
                            match &backend {
                                QuicUdpBackend::Standalone { flow, .. } => {
                                    dispatch_lazy_udp_packet(
                                        &shared_up,
                                        target,
                                        udp_data,
                                        flow,
                                        &dns_sem,
                                    )
                                    .await;
                                }
                                QuicUdpBackend::Shared {
                                    flow_id,
                                    flow,
                                    conn,
                                    sockets,
                                    uni_overflow,
                                    flow_tasks,
                                } => {
                                    if shared_up.is_target_blocked(&target) {
                                        continue;
                                    }
                                    match shared_up
                                        .dns_cache
                                        .try_resolve_fast(&target, shared_up.allow_private_targets)
                                    {
                                        Some(Ok(dst_sa)) => {
                                            send_quic_udp_flow_packet(
                                                flow,
                                                *flow_id,
                                                &udp_data,
                                                dst_sa,
                                                conn,
                                                sockets,
                                                uni_overflow,
                                                flow_tasks,
                                                shared_up.padding,
                                            )
                                            .await;
                                        }
                                        Some(Err(_)) => {}
                                        None => {
                                            let Ok(permit) = dns_sem.clone().try_acquire_owned()
                                            else {
                                                continue;
                                            };
                                            let sh = shared_up.clone();
                                            let fl = flow.clone();
                                            let fid = *flow_id;
                                            let c = conn.clone();
                                            let s = sockets.clone();
                                            let u = uni_overflow.clone();
                                            let ft = flow_tasks.clone();
                                            tokio::spawn(async move {
                                                let _permit = permit;
                                                if let Ok(dst_sa) = sh
                                                    .dns_cache
                                                    .resolve(&target, sh.allow_private_targets)
                                                    .await
                                                {
                                                    send_quic_udp_flow_packet(
                                                        &fl,
                                                        fid,
                                                        &udp_data,
                                                        dst_sa,
                                                        &c,
                                                        &s,
                                                        &u,
                                                        &ft,
                                                        sh.padding,
                                                    )
                                                    .await;
                                                }
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Ok(Some((FRAME_CLOSE, _))) | Ok(None) => break,
                    Ok(Some(_)) => {}
                    Err(_) => break,
                }
            }
        });

        let idle_dur = Duration::from_secs(QUIC_UDP_FLOW_IDLE_SECS);
        loop {
            let recv_opt = tokio::select! {
                _ = udp_closed.notified() => break,
                res = tokio::time::timeout(Duration::from_secs(15), rx_ret.recv()) => res,
            };
            match recv_opt {
                Ok(Some((src_sa, payload))) => {
                    activity.touch();
                    let src_target = match src_sa {
                        SocketAddr::V4(v4) => TargetAddr::Ipv4(*v4.ip(), v4.port()),
                        SocketAddr::V6(v6) => TargetAddr::Ipv6(*v6.ip(), v6.port()),
                    };
                    let encoded = encode_udp_frame_payload(&src_target, &payload);
                    if encoded.len() > crate::veil_core::MAX_FRAME_PAYLOAD {
                        continue;
                    }
                    if write_framed_async(&mut q_send, &mut padder, FRAME_UDP, &encoded)
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
                Ok(None) => break,
                Err(_) => {
                    if activity.elapsed() >= idle_dur {
                        break;
                    }
                }
            }
        }
        let _ = write_framed_async(&mut q_send, &mut padder, FRAME_CLOSE, &[]).await;
        let _ = q_send.finish();
        up_task.abort();
        if let Some(flow) = standalone_to_abort {
            flow.abort_readers();
        }
        return;
    }

    if open[1] != CMD_TCP_CONNECT {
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

    let activity = ActivityClock::new();
    let client_closed = Arc::new(Notify::new());
    let cc_up = client_closed.clone();
    let act_up = activity.clone();
    let up_task = tokio::spawn(async move {
        loop {
            match read_frame_async(&mut q_recv).await {
                Ok(Some((FRAME_DATA, payload))) => {
                    act_up.touch();
                    if !payload.is_empty() && rem_w.write_all(&payload).await.is_err() {
                        break;
                    }
                }
                Ok(Some((FRAME_CLOSE, _))) | Ok(None) => break,
                Ok(Some((FRAME_KEEPALIVE, _))) | Ok(Some(_)) => {
                    act_up.touch();
                }
                Err(_) => break,
            }
        }
        let _ = rem_w.shutdown().await;
        cc_up.notify_one();
    });

    let mut buf = vec![0u8; 32768];
    let mut half_closed = false;
    loop {
        let read_timeout = if half_closed {
            Duration::from_secs(15)
        } else {
            Duration::from_secs(30)
        };
        tokio::select! {
            _ = client_closed.notified(), if !half_closed => {
                // Preserve TCP half-close: keep draining remote response for up to 15s idle
                half_closed = true;
            }
            res = tokio::time::timeout(read_timeout, rem_r.read(&mut buf)) => match res {
                Ok(Ok(0)) => {
                    let _ = write_framed_async(&mut q_send, &mut padder, FRAME_CLOSE, &[]).await;
                    let _ = q_send.finish();
                    break;
                }
                Ok(Ok(n)) => {
                    activity.touch();
                    if write_framed_async(&mut q_send, &mut padder, FRAME_DATA, &buf[..n])
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
                Ok(Err(_)) => break,
                Err(_) => {
                    if half_closed || activity.elapsed() >= RELAY_IDLE_TIMEOUT {
                        break;
                    }
                }
            }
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
            clients_files: vec![],
            sni: "edge.neuroveil.local".to_string(),
            cert_pem_path: None,
            key_pem_path: None,
            facade_upstream: None,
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
                quic_obfs: false,
                tls_fragment: true,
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
            clients_files: vec![],
            sni: "edge.neuroveil.local".to_string(),
            cert_pem_path: None,
            key_pem_path: None,
            facade_upstream: None,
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
                quic_obfs: false,
                tls_fragment: true,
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
            clients_files: vec![],
            sni: "cdn.neuroveil.local".to_string(),
            cert_pem_path: None,
            key_pem_path: None,
            facade_upstream: None,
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
                tls_fragment: true,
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
                tls_fragment: true,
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

        let got_split_udp =
            socks5_udp_roundtrip(split_client.local_socks_port, udp_echo, b"OBSCURE-SPLIT-CDN-UDP")
                .await;
        assert_eq!(got_split_udp.as_slice(), b"OBSCURE-SPLIT-CDN-UDP");
        split_client.stop();

        srv.stop();
    }

    #[tokio::test]
    async fn test_live_reverse_proxy_facade_and_http1_split_http() {
        // Spawn a mock upstream website facade (HTTP/1.1)
        let facade_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let facade_addr = facade_listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = facade_listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = [0u8; 2048];
                    let _ = s.read(&mut buf).await;
                    let body = b"<html><body><h1>NeuroVeil Live Facade OK</h1></body></html>";
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: public, max-age=60\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = s.write_all(resp.as_bytes()).await;
                    let _ = s.write_all(body).await;
                    let _ = s.shutdown().await;
                });
            }
        });

        let secret = generate_veil_secret().unwrap();
        let srv = start_veil_server(VeilServerConfig {
            listen_addr: "127.0.0.1:0".parse().unwrap(),
            secret: secret.clone(),
            clients_files: vec![],
            sni: "edge1.neuroveil.net".to_string(),
            cert_pem_path: None,
            key_pem_path: None,
            facade_upstream: Some(format!("http://{}", facade_addr)),
            mode: VeilServerMode::Dual,
            enable_udp_quic: false,
            block_ru: false,
            padding: true,
            allow_private_targets: true,
        })
        .await
        .unwrap();

        // 1. Unauthenticated HTTP/1.1 probe -> receives live facade response
        let tls_h1_cfg = build_client_tls_config(&[b"http/1.1"], Some(&srv.cert_sha256)).unwrap();
        let h1_connector = tokio_rustls::TlsConnector::from(Arc::new(tls_h1_cfg));
        let tcp = TcpStream::connect(srv.tcp_addr).await.unwrap();
        let mut tls = h1_connector
            .connect(
                parse_server_name("edge1.neuroveil.net", "127.0.0.1").unwrap(),
                tcp,
            )
            .await
            .unwrap();
        tls.write_all(b"GET / HTTP/1.1\r\nHost: edge1.neuroveil.net\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        let mut raw = Vec::new();
        tls.read_to_end(&mut raw).await.unwrap();
        let text = String::from_utf8_lossy(&raw);
        assert!(
            text.contains("NeuroVeil Live Facade OK"),
            "Expected live facade HTML over HTTP/1.1, got: {}",
            text
        );

        // 2. Unauthenticated HTTP/2 probe -> also receives live facade response
        let tls_h2_cfg = build_client_tls_config(&[b"h2"], Some(&srv.cert_sha256)).unwrap();
        let h2_connector = tokio_rustls::TlsConnector::from(Arc::new(tls_h2_cfg));
        let tcp2 = TcpStream::connect(srv.tcp_addr).await.unwrap();
        let tls2 = h2_connector
            .connect(
                parse_server_name("edge1.neuroveil.net", "127.0.0.1").unwrap(),
                tcp2,
            )
            .await
            .unwrap();
        let (mut send_req, conn) = h2::client::handshake(tls2).await.unwrap();
        tokio::spawn(async move {
            let _ = conn.await;
        });
        send_req = send_req.ready().await.unwrap();
        let req = http::Request::builder()
            .method(Method::GET)
            .uri("https://edge1.neuroveil.net/")
            .body(())
            .unwrap();
        let (resp_fut, _) = send_req.send_request(req, true).unwrap();
        let resp = resp_fut.await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let mut body = resp.into_body();
        let mut h2_html = Vec::new();
        while let Some(Ok(chunk)) = body.data().await {
            h2_html.extend_from_slice(&chunk);
        }
        assert!(String::from_utf8_lossy(&h2_html).contains("NeuroVeil Live Facade OK"));

        // 3. Authenticated HTTP/1.1 Split-HTTP (simulates Cloudflare Edge -> Origin over HTTP/1.1)
        let tcp_echo = spawn_tcp_echo_server().await;
        let sec_raw = decode_veil_secret(&secret).unwrap();
        let sid = "cf_h1_test_sid_01";

        let get_tok = build_auth_header_value(&sec_raw, MODE_OBSCURE_SPLIT).unwrap();
        let get_tcp = TcpStream::connect(srv.tcp_addr).await.unwrap();
        let mut get_tls = h1_connector
            .connect(
                parse_server_name("edge1.neuroveil.net", "127.0.0.1").unwrap(),
                get_tcp,
            )
            .await
            .unwrap();
        let get_req = format!(
            "GET /cdn/v1/feed/{} HTTP/1.1\r\nHost: edge1.neuroveil.net\r\n{}: {}\r\n\r\n",
            sid, AUTH_HEADER_NAME, get_tok
        );
        get_tls.write_all(get_req.as_bytes()).await.unwrap();
        get_tls.flush().await.unwrap();

        let post_tok = build_auth_header_value(&sec_raw, MODE_OBSCURE_SPLIT).unwrap();
        let mut init_payload = vec![VEIL_PROTO_VERSION, CMD_TCP_CONNECT];
        TargetAddr::Ipv4(Ipv4Addr::LOCALHOST, tcp_echo.port()).encode(&mut init_payload);
        let mut padder = SmartPadder::new(false);
        let mut init_framed = BytesMut::new();
        padder.encode_data(FRAME_DATA, &init_payload, &mut init_framed);
        padder.encode_data(FRAME_DATA, b"PING_VIA_CF_H1", &mut init_framed);
        padder.encode_data(FRAME_CLOSE, &[], &mut init_framed);
        let post_body = init_framed.freeze();

        let post_tcp = TcpStream::connect(srv.tcp_addr).await.unwrap();
        let mut post_tls = h1_connector
            .connect(
                parse_server_name("edge1.neuroveil.net", "127.0.0.1").unwrap(),
                post_tcp,
            )
            .await
            .unwrap();
        let post_req = format!(
            "POST /api/v2/events/{}/0 HTTP/1.1\r\nHost: edge1.neuroveil.net\r\n{}: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            sid,
            AUTH_HEADER_NAME,
            post_tok,
            post_body.len()
        );
        post_tls.write_all(post_req.as_bytes()).await.unwrap();
        post_tls.write_all(&post_body).await.unwrap();
        post_tls.flush().await.unwrap();
        let mut post_resp = Vec::new();
        post_tls.read_to_end(&mut post_resp).await.unwrap();
        assert!(String::from_utf8_lossy(&post_resp).contains("200 OK"));

        let mut get_resp = Vec::new();
        tokio::time::timeout(Duration::from_secs(5), get_tls.read_to_end(&mut get_resp))
            .await
            .unwrap()
            .unwrap();
        let hdr_end = get_resp.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let chunked = &get_resp[hdr_end + 4..];
        let decoded_body = decode_http1_chunked(chunked, 65536);
        let mut dec = FrameDecoder::new();
        dec.push(&decoded_body);
        let mut echoed = Vec::new();
        let mut saw_ok = false;
        while let Some((flags, payload)) = dec.next_frame().unwrap() {
            if flags == FRAME_DATA {
                if !saw_ok {
                    assert_eq!(payload[0], STATUS_OK);
                    saw_ok = true;
                } else {
                    echoed.extend_from_slice(&payload);
                }
            }
        }
        assert!(saw_ok);
        assert_eq!(echoed.as_slice(), b"PING_VIA_CF_H1");

        srv.stop();
    }

    #[tokio::test]
    async fn test_veil_quic_salamander_obfs_and_oversized_udp_fallback() {
        let secret = generate_veil_secret().unwrap();
        let srv = start_veil_server(VeilServerConfig {
            listen_addr: "127.0.0.1:0".parse().unwrap(),
            secret: secret.clone(),
            clients_files: vec![],
            sni: "edge1.neuroveil.net".to_string(),
            cert_pem_path: None,
            key_pem_path: None,
            facade_upstream: None,
            mode: VeilServerMode::Dual,
            enable_udp_quic: true,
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
                sni: "edge1.neuroveil.net".to_string(),
                secret,
                cert_sha256: Some(srv.cert_sha256.clone()),
                padding: true,
                quic_obfs: true,
                tls_fragment: true,
                auto_fallback: true,
                quic_timeout_ms: 2500,
                fallback_recovery_secs: 30,
            },
            logs,
        )
        .unwrap();

        // 1. TCP over Salamander-obfuscated QUIC/H3 (ServerAuto detects obfuscated peer automatically)
        let test_data: Vec<u8> = (0..131_072).map(|i| ((i * 11) % 247) as u8).collect();
        let got_tcp = socks5_tcp_roundtrip(client.local_socks_port, tcp_echo, &test_data).await;
        assert_eq!(got_tcp, test_data);

        // 2. Normal small UDP packet over obfuscated QUIC RFC 9221 DATAGRAM
        let small_udp = b"VEIL-OBFS-UDP-DATAGRAM";
        let got_small = socks5_udp_roundtrip(client.local_socks_port, udp_echo, small_udp).await;
        assert_eq!(got_small.as_slice(), small_udp);

        // 3. Oversized UDP packet (2400 B > MTU) -> automatically relayed over QUIC stream instead of dropped!
        let big_udp: Vec<u8> = (0..2400).map(|i| ((i * 5) % 251) as u8).collect();
        let got_big = socks5_udp_roundtrip(client.local_socks_port, udp_echo, &big_udp).await;
        assert_eq!(got_big, big_udp);

        let snap = client.snapshot();
        assert_eq!(snap.active_transport, "Veil QUIC/H3 (BBR + Obfs)");
        assert_eq!(snap.fallback_count, 0);

        client.stop();
        srv.stop();
    }

    #[tokio::test]
    async fn test_active_probing_facade_and_replay_rejection() {
        let secret = generate_veil_secret().unwrap();
        let srv = start_veil_server(VeilServerConfig {
            listen_addr: "127.0.0.1:0".parse().unwrap(),
            secret: secret.clone(),
            clients_files: vec![],
            sni: "edge.neuroveil.local".to_string(),
            cert_pem_path: None,
            key_pem_path: None,
            facade_upstream: None,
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

    #[tokio::test]
    async fn test_per_client_psk_hot_reload_and_revocation() {
        let master_secret = generate_veil_secret().unwrap();
        let client_psk = generate_veil_secret().unwrap();
        assert_ne!(master_secret, client_psk);

        let tmp_path = std::env::temp_dir().join(format!(
            "nv_veil_psk_test_{}_{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let initial_json = format!(
            r#"{{"port":443,"secret":"{}","clients":[{{"id":"c1","name":"Alice","psk":"{}"}}]}}"#,
            master_secret, client_psk
        );
        std::fs::write(&tmp_path, initial_json).unwrap();

        let srv = start_veil_server(VeilServerConfig {
            listen_addr: "127.0.0.1:0".parse().unwrap(),
            secret: master_secret.clone(),
            clients_files: vec![tmp_path.to_string_lossy().to_string()],
            sni: "edge1.neuroveil.net".to_string(),
            cert_pem_path: None,
            key_pem_path: None,
            facade_upstream: None,
            mode: VeilServerMode::Dual,
            enable_udp_quic: true,
            block_ru: false,
            padding: true,
            allow_private_targets: true,
        })
        .await
        .unwrap();

        let tcp_echo = spawn_tcp_echo_server().await;

        // 1. Per-client PSK authenticates over Salamander-obfuscated QUIC/H3
        let client = start_veil_client_tunnel(
            VeilConfig {
                server_host: "127.0.0.1".to_string(),
                server_port: srv.tcp_addr.port(),
                sni: "edge1.neuroveil.net".to_string(),
                secret: client_psk.clone(),
                cert_sha256: Some(srv.cert_sha256.clone()),
                padding: true,
                quic_obfs: true,
                tls_fragment: false,
                auto_fallback: false,
                quic_timeout_ms: 2500,
                fallback_recovery_secs: 30,
            },
            Arc::new(Mutex::new(VecDeque::new())),
        )
        .unwrap();
        let got = socks5_tcp_roundtrip(client.local_socks_port, tcp_echo, b"HELLO-PER-CLIENT-PSK").await;
        assert_eq!(got.as_slice(), b"HELLO-PER-CLIENT-PSK");
        client.stop();

        // 2. Revoke client_psk from veil.json and trigger hot reload
        let revoked_json = format!(
            r#"{{"port":443,"secret":"{}","clients":[]}}"#,
            master_secret
        );
        std::fs::write(&tmp_path, revoked_json).unwrap();
        srv.reload_client_secrets();

        // 3. Revoked PSK must now be rejected on H2 (routed to HTML decoy!)
        let tls_cfg = build_client_tls_config(&[b"h2"], Some(&srv.cert_sha256)).unwrap();
        let connector = tokio_rustls::TlsConnector::from(Arc::new(tls_cfg));
        let tcp = TcpStream::connect(srv.tcp_addr).await.unwrap();
        let tls = connector
            .connect(
                parse_server_name("edge1.neuroveil.net", "127.0.0.1").unwrap(),
                tcp,
            )
            .await
            .unwrap();
        let (mut send_req, conn) = h2::client::handshake(tls).await.unwrap();
        tokio::spawn(async move {
            let _ = conn.await;
        });

        let revoked_raw = decode_veil_secret(&client_psk).unwrap();
        let revoked_tok = build_auth_header_value(&revoked_raw, MODE_OBSCURE_H2).unwrap();
        send_req = send_req.ready().await.unwrap();
        let req = http::Request::builder()
            .method(Method::POST)
            .uri("https://edge1.neuroveil.net/api/v2/sync/stream")
            .header(AUTH_HEADER_NAME, revoked_tok.as_str())
            .body(())
            .unwrap();
        let (resp_fut, _) = send_req.send_request(req, true).unwrap();
        let resp = resp_fut.await.unwrap();
        let ct = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(ct.contains("text/html"), "Revoked client PSK was not rejected into decoy!");

        // 4. Master secret still works after client revocation
        let master_client = start_veil_client_tunnel(
            VeilConfig {
                server_host: "127.0.0.1".to_string(),
                server_port: srv.tcp_addr.port(),
                sni: "edge1.neuroveil.net".to_string(),
                secret: master_secret,
                cert_sha256: Some(srv.cert_sha256.clone()),
                padding: true,
                quic_obfs: true,
                tls_fragment: false,
                auto_fallback: false,
                quic_timeout_ms: 2500,
                fallback_recovery_secs: 30,
            },
            Arc::new(Mutex::new(VecDeque::new())),
        )
        .unwrap();
        let got_master = socks5_tcp_roundtrip(master_client.local_socks_port, tcp_echo, b"MASTER-OK").await;
        assert_eq!(got_master.as_slice(), b"MASTER-OK");
        master_client.stop();

        srv.stop();
        let _ = std::fs::remove_file(&tmp_path);
    }

    #[tokio::test]
    async fn test_veil_quic_udp_single_port_and_oversized_return_stream() {
        let secret = "7777777777777777777777777777777777777777777777777777777777777777".to_string();
        let srv = start_veil_server(VeilServerConfig {
            listen_addr: "127.0.0.1:0".parse().unwrap(),
            secret: secret.clone(),
            clients_files: Vec::new(),
            sni: "edge1.neuroveil.net".to_string(),
            cert_pem_path: None,
            key_pem_path: None,
            facade_upstream: None,
            mode: VeilServerMode::Dual,
            enable_udp_quic: true,
            block_ru: false,
            padding: true,
            allow_private_targets: true,
        })
        .await
        .unwrap();

        // Mock game server: records every observed client SocketAddr; replies with 1420B on "SEND_LARGE"
        // and echoes all other packets back to the exact peer address.
        let observed_peers: Arc<Mutex<Vec<SocketAddr>>> = Arc::new(Mutex::new(Vec::new()));
        let observed_clone = observed_peers.clone();
        let game_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let game_addr = game_sock.local_addr().unwrap();
        let large_server_reply: Vec<u8> = (0..1420).map(|i| ((i * 13 + 7) % 251) as u8).collect();
        let large_reply_clone = large_server_reply.clone();
        tokio::spawn(async move {
            let mut buf = vec![0u8; 4096];
            while let Ok((n, peer)) = game_sock.recv_from(&mut buf).await {
                if let Ok(mut g) = observed_clone.lock() {
                    g.push(peer);
                }
                if &buf[..n] == b"SEND_LARGE" {
                    let _ = game_sock.send_to(&large_reply_clone, peer).await;
                } else {
                    let _ = game_sock.send_to(&buf[..n], peer).await;
                }
            }
        });

        let client = start_veil_client_tunnel(
            VeilConfig {
                server_host: "127.0.0.1".to_string(),
                server_port: srv.tcp_addr.port(),
                sni: "edge1.neuroveil.net".to_string(),
                secret,
                cert_sha256: Some(srv.cert_sha256.clone()),
                padding: true,
                quic_obfs: false,
                tls_fragment: false,
                auto_fallback: false,
                quic_timeout_ms: 2500,
                fallback_recovery_secs: 30,
            },
            Arc::new(Mutex::new(VecDeque::new())),
        )
        .unwrap();

        // 1. Single SOCKS5 UDP association: send 64B (QUIC DATAGRAM) then 1420B (> MTU bi-stream)
        let mut ctrl = TcpStream::connect(("127.0.0.1", client.local_socks_port))
            .await
            .unwrap();
        ctrl.write_all(&[0x05, 0x01, 0x00]).await.unwrap();
        let mut g = [0u8; 2];
        ctrl.read_exact(&mut g).await.unwrap();
        ctrl.write_all(&[0x05, 0x03, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
            .await
            .unwrap();
        let mut reply = [0u8; 10];
        ctrl.read_exact(&mut reply).await.unwrap();
        assert_eq!(reply[1], 0x00);
        let relay_port = u16::from_be_bytes([reply[8], reply[9]]);

        let cli_udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let send_udp = |payload: &[u8]| {
            let mut pkt = vec![0x00, 0x00, 0x00, 0x01];
            if let SocketAddr::V4(v4) = game_addr {
                pkt.extend_from_slice(&v4.ip().octets());
                pkt.extend_from_slice(&v4.port().to_be_bytes());
            }
            pkt.extend_from_slice(payload);
            pkt
        };

        let small_payload = vec![0x42u8; 64];
        cli_udp
            .send_to(&send_udp(&small_payload), ("127.0.0.1", relay_port))
            .await
            .unwrap();
        let mut rx = vec![0u8; 4096];
        let (n1, _) = tokio::time::timeout(Duration::from_secs(5), cli_udp.recv_from(&mut rx))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(&rx[10..n1], small_payload.as_slice());

        let big_payload: Vec<u8> = (0..1420).map(|i| ((i * 7 + 3) % 251) as u8).collect();
        cli_udp
            .send_to(&send_udp(&big_payload), ("127.0.0.1", relay_port))
            .await
            .unwrap();
        let (n2, _) = tokio::time::timeout(Duration::from_secs(5), cli_udp.recv_from(&mut rx))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(&rx[10..n2], big_payload.as_slice());

        // CRITICAL: both 64B (DATAGRAM) and 1420B (QUIC bi-stream) MUST hit the game server from the EXACT SAME UDP port!
        let peers_snapshot = observed_peers.lock().unwrap().clone();
        assert_eq!(peers_snapshot.len(), 2);
        assert_eq!(
            peers_snapshot[0], peers_snapshot[1],
            "Oversized UDP packet switched source port ({} != {}) — breaks DayZ/BattlEye!",
            peers_snapshot[0], peers_snapshot[1]
        );
        drop(ctrl);

        // 2. Fresh SOCKS5 UDP association where client ONLY sends small 10B packet,
        //    and server returns 1420B (> MTU) via server-initiated unidirectional QUIC overflow stream!
        let got_large = socks5_udp_roundtrip(client.local_socks_port, game_addr, b"SEND_LARGE").await;
        assert_eq!(got_large, large_server_reply);

        client.stop();
        srv.stop();
    }
}
