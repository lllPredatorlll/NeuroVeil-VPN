use crate::veil_core::{
    build_auth_header_value, build_client_tls_config_with_sni, decode_udp_frame_payload,
    decode_veil_secret, encode_udp_frame_payload, parse_no_sni_server_name, parse_server_name,
    push_log, spawn_local_socks5_gateway, FragmentingTcpStream, FrameDecoder, SmartPadder,
    TargetAddr, UdpTunnelRelay, VeilMetrics, VeilTelemetry, VeilTransport, AUTH_HEADER_NAME,
    CMD_TCP_CONNECT, CMD_UDP_RELAY, DECOY_H2_PATHS, FRAME_CLOSE, FRAME_DATA, FRAME_KEEPALIVE,
    FRAME_UDP, MODE_OBSCURE_H2, MODE_OBSCURE_SPLIT, STATUS_OK, VEIL_PROTO_VERSION,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use bytes::{Bytes, BytesMut};
use h2::client::{self, SendRequest};
use http::{Method, Request, Uri};
use ring::rand::{SecureRandom, SystemRandom};
use std::collections::VecDeque;
use std::future::{poll_fn, Future};
use std::pin::Pin;
use std::sync::{
    atomic::{AtomicBool, AtomicU32, AtomicU8, AtomicUsize, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, Mutex as AsyncMutex};
use tokio_rustls::TlsConnector;

const TLS_MODE_AUTO: u8 = 0;
const TLS_MODE_NO_SNI: u8 = 1;
const TLS_MODE_WITH_SNI: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObscureMode {
    H2Multiplex,
    SplitHttp,
}

impl ObscureMode {
    pub fn from_str_opt(s: Option<&str>) -> Self {
        match s.unwrap_or("h2").trim().to_ascii_lowercase().as_str() {
            "split" | "splithttp" | "split_http" | "xhttp" => ObscureMode::SplitHttp,
            _ => ObscureMode::H2Multiplex,
        }
    }

    pub fn display_label(&self) -> &'static str {
        match self {
            ObscureMode::H2Multiplex => "Obscure TLS/H2",
            ObscureMode::SplitHttp => "Obscure Split-HTTP",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ObscureConfig {
    pub server_host: String,
    pub server_port: u16,
    pub sni: String,
    pub secret: String,
    pub cert_sha256: Option<String>,
    pub mode: ObscureMode,
    pub relay_url: Option<String>,
    pub padding: bool,
    pub tls_fragment: bool,
    pub pool_size: usize,
    pub split_chunk_kb: usize,
}

#[derive(Clone)]
pub struct ObscureTunnelHandle {
    pub local_socks_port: u16,
    stop_flag: Arc<AtomicBool>,
    warm_task: Arc<Mutex<Option<tokio::task::JoinHandle<()>>>>,
    pub metrics: VeilMetrics,
}

impl ObscureTunnelHandle {
    pub fn stop(&self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Ok(mut g) = self.warm_task.lock() {
            if let Some(h) = g.take() {
                h.abort();
            }
        }
    }

    pub fn snapshot(&self) -> VeilTelemetry {
        self.metrics.snapshot()
    }
}

#[derive(Clone)]
struct DialTarget {
    connect_host: String,
    connect_port: u16,
    sni: String,
    authority: String,
    path_prefix: String,
    force_sni: bool,
}

fn format_authority_host(host: &str) -> String {
    let clean = host.trim().trim_start_matches('[').trim_end_matches(']');
    if clean.contains(':') {
        format!("[{}]", clean)
    } else {
        clean.to_string()
    }
}

fn resolve_dial_target(
    server_host: &str,
    server_port: u16,
    sni: &str,
    relay_url: Option<&str>,
) -> DialTarget {
    if let Some(raw_relay) = relay_url {
        let trimmed = raw_relay.trim();
        if !trimmed.is_empty() {
            if let Ok(parsed) = url::Url::parse(trimmed) {
                if let Some(host) = parsed.host_str() {
                    let clean_host = host.trim().trim_start_matches('[').trim_end_matches(']');
                    let port = parsed.port().unwrap_or(443);
                    let prefix = parsed.path().trim_end_matches('/').to_string();
                    let auth_host = format_authority_host(clean_host);
                    let authority = if port == 443 {
                        auth_host
                    } else {
                        format!("{}:{}", auth_host, port)
                    };
                    return DialTarget {
                        connect_host: clean_host.to_string(),
                        connect_port: port,
                        sni: clean_host.to_string(),
                        authority,
                        path_prefix: prefix,
                        force_sni: true,
                    };
                }
            }
        }
    }
    let clean_server = server_host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']');
    let effective_sni = if !sni.trim().is_empty() {
        sni.trim().to_string()
    } else {
        clean_server.to_string()
    };
    let auth_host = format_authority_host(&effective_sni);
    let authority = if server_port == 443 {
        auth_host
    } else {
        format!("{}:{}", auth_host, server_port)
    };
    DialTarget {
        connect_host: clean_server.to_string(),
        connect_port: server_port,
        sni: effective_sni,
        authority,
        path_prefix: String::new(),
        force_sni: false,
    }
}

/// Sends all bytes on an `h2::SendStream` while properly respecting HTTP/2 flow control windows.
pub(crate) async fn h2_send_all(
    send: &mut h2::SendStream<Bytes>,
    mut data: Bytes,
    end_of_stream: bool,
) -> Result<(), String> {
    if data.is_empty() {
        if end_of_stream {
            send.send_data(Bytes::new(), true)
                .map_err(|e| format!("h2 send_data eof: {}", e))?;
        }
        return Ok(());
    }
    while !data.is_empty() {
        send.reserve_capacity(data.len().min(65535));
        let cap = tokio::time::timeout(
            Duration::from_secs(20),
            poll_fn(|cx| send.poll_capacity(cx)),
        )
        .await
        .map_err(|_| "h2 send write timeout (stalled peer window)".to_string())?
        .ok_or_else(|| "h2 send stream closed while waiting for capacity".to_string())?
        .map_err(|e| format!("h2 poll_capacity error: {}", e))?;
        if cap == 0 {
            continue;
        }
        let chunk_len = data.len().min(cap);
        let chunk = data.split_to(chunk_len);
        let eos = end_of_stream && data.is_empty();
        send.send_data(chunk, eos)
            .map_err(|e| format!("h2 send_data error: {}", e))?;
    }
    Ok(())
}

/// Pooled HTTP/2-over-TLS-1.3 client shared by both `Obscure` and `Veil` Stealth Fallback.
pub(crate) struct H2StealthClient {
    dial: DialTarget,
    secret: [u8; 32],
    auth_mode: u8,
    padding: bool,
    tls_fragment: bool,
    split_mode: bool,
    split_chunk_bytes: usize,
    tls_sni: TlsConnector,
    tls_no_sni: TlsConnector,
    tls_mode: AtomicU8,
    consec_tls_fails: AtomicU32,
    slots: Vec<AsyncMutex<Option<SendRequest<Bytes>>>>,
    rr_idx: AtomicUsize,
    path_idx: AtomicUsize,
    metrics: VeilMetrics,
    logs: Arc<Mutex<VecDeque<String>>>,
}

impl H2StealthClient {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        server_host: &str,
        server_port: u16,
        sni: &str,
        secret: [u8; 32],
        cert_sha256: Option<&str>,
        auth_mode: u8,
        padding: bool,
        tls_fragment: bool,
        split_mode: bool,
        split_chunk_kb: usize,
        relay_url: Option<&str>,
        pool_size: usize,
        metrics: VeilMetrics,
        logs: Arc<Mutex<VecDeque<String>>>,
    ) -> Result<Self, String> {
        let mut dial = resolve_dial_target(server_host, server_port, sni, relay_url);
        // When routing through a CDN/relay URL (e.g. Cloudflare Universal SSL), verify via WebPKI roots
        // rather than a local VPS self-signed certificate pin.
        let effective_pin = if dial.force_sni {
            None
        } else {
            cert_sha256.map(str::trim).filter(|s| !s.is_empty())
        };
        if effective_pin.is_none() {
            // WebPKI validation requires SNI to match the target domain certificate.
            dial.force_sni = true;
        }
        let tls_sni_cfg = build_client_tls_config_with_sni(&[b"h2"], effective_pin, true)?;
        let tls_no_sni_cfg = build_client_tls_config_with_sni(&[b"h2"], effective_pin, false)?;
        let initial_mode = if dial.force_sni {
            TLS_MODE_WITH_SNI
        } else {
            TLS_MODE_AUTO
        };
        let n = pool_size.clamp(1, 8);
        let mut slots = Vec::with_capacity(n);
        for _ in 0..n {
            slots.push(AsyncMutex::new(None));
        }
        Ok(Self {
            dial,
            secret,
            auth_mode,
            padding,
            tls_fragment,
            split_mode,
            split_chunk_bytes: split_chunk_kb.clamp(4, 64) * 1024,
            tls_sni: TlsConnector::from(Arc::new(tls_sni_cfg)),
            tls_no_sni: TlsConnector::from(Arc::new(tls_no_sni_cfg)),
            tls_mode: AtomicU8::new(initial_mode),
            consec_tls_fails: AtomicU32::new(0),
            slots,
            rr_idx: AtomicUsize::new(0),
            path_idx: AtomicUsize::new(0),
            metrics,
            logs,
        })
    }

    async fn dial_h2_single(&self, use_sni: bool) -> Result<SendRequest<Bytes>, String> {
        let t0 = Instant::now();
        let tcp = tokio::time::timeout(
            Duration::from_secs(5),
            TcpStream::connect((self.dial.connect_host.as_str(), self.dial.connect_port)),
        )
        .await
        .map_err(|_| {
            format!(
                "TCP connect timeout to {}:{}",
                self.dial.connect_host, self.dial.connect_port
            )
        })?
        .map_err(|e| {
            format!(
                "TCP connect to {}:{} failed: {}",
                self.dial.connect_host, self.dial.connect_port, e
            )
        })?;
        let _ = tcp.set_nodelay(true);

        let (connector, server_name) = if use_sni {
            (
                &self.tls_sni,
                parse_server_name(&self.dial.sni, &self.dial.connect_host)?,
            )
        } else {
            (
                &self.tls_no_sni,
                parse_no_sni_server_name(&self.dial.connect_host)?,
            )
        };

        let frag_tcp = FragmentingTcpStream::new(tcp, self.tls_fragment);
        let tls = tokio::time::timeout(
            Duration::from_secs(5),
            connector.connect(server_name, frag_tcp),
        )
        .await
        .map_err(|_| {
            if use_sni {
                format!("TLS handshake timeout (SNI={})", self.dial.sni)
            } else {
                "TLS handshake timeout (no-SNI)".to_string()
            }
        })?
        .map_err(|e| {
            if use_sni {
                format!("TLS handshake failed (SNI={}): {}", self.dial.sni, e)
            } else {
                format!("TLS handshake failed (no-SNI): {}", e)
            }
        })?;

        let mut builder = client::Builder::new();
        builder
            .initial_window_size(1024 * 1024)
            .initial_connection_window_size(4 * 1024 * 1024)
            .max_frame_size(16384);

        let (send_req, mut conn) = tokio::time::timeout(Duration::from_secs(5), builder.handshake(tls))
            .await
            .map_err(|_| "HTTP/2 handshake timeout".to_string())?
            .map_err(|e| format!("HTTP/2 handshake failed: {}", e))?;

        let rtt = t0.elapsed().as_millis().max(1) as u64;
        self.metrics.rtt_ms.store(rtt, Ordering::Relaxed);

        let ping_pong = conn.ping_pong();
        let logs_c = self.logs.clone();
        tokio::spawn(async move {
            let ping_fut = async move {
                let Some(mut pp) = ping_pong else {
                    std::future::pending::<()>().await;
                    return;
                };
                loop {
                    tokio::time::sleep(Duration::from_secs(15)).await;
                    match tokio::time::timeout(
                        Duration::from_secs(6),
                        pp.ping(h2::Ping::opaque()),
                    )
                    .await
                    {
                        Ok(Ok(_)) => {}
                        _ => break,
                    }
                }
            };
            // Drop the H2 driver immediately if PING times out so half-open TCP sockets are never reused.
            tokio::select! {
                res = conn => {
                    if let Err(e) = res {
                        let s = e.to_string();
                        if !s.contains("not a result of an error") {
                            push_log(&logs_c, format!("[H2] connection closed: {}", s));
                        }
                    }
                }
                _ = ping_fut => {
                    push_log(&logs_c, "[H2] keepalive PING timeout -> closing stale connection".to_string());
                }
            }
        });

        Ok(send_req)
    }

    async fn dial_h2_connection(&self) -> Result<SendRequest<Bytes>, String> {
        if self.dial.force_sni {
            return self.dial_h2_single(true).await;
        }

        let cur = self.tls_mode.load(Ordering::Relaxed);
        if cur == TLS_MODE_AUTO {
            // Happy-Eyeballs race: try SNI-less IP-literal TLS 1.3 and domain-SNI TLS 1.3 concurrently.
            // Anti-SNI-spoofing DPI/TSPU drops foreign VPS ClientHello carrying famous SNIs (e.g. cloudflare/microsoft),
            // while SNI-less TLS 1.3 passes cleanly (and vice versa on SNI-whitelisting networks).
            let fut_no_sni = self.dial_h2_single(false);
            let fut_with_sni = self.dial_h2_single(true);
            tokio::pin!(fut_no_sni);
            tokio::pin!(fut_with_sni);

            let res: Result<(SendRequest<Bytes>, u8), String> = tokio::select! {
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
                Ok((req, chosen)) => {
                    let locked = self
                        .tls_mode
                        .compare_exchange(TLS_MODE_AUTO, chosen, Ordering::SeqCst, Ordering::SeqCst)
                        .is_ok();
                    self.consec_tls_fails.store(0, Ordering::Relaxed);
                    if locked {
                        if chosen == TLS_MODE_NO_SNI {
                            push_log(
                                &self.logs,
                                "[Obscure/H2] Автовыбор TLS 1.3: без SNI (IP-literal, обход SNI-блокировки DPI)".to_string(),
                            );
                        } else {
                            push_log(
                                &self.logs,
                                format!("[Obscure/H2] Автовыбор TLS 1.3: SNI={}", self.dial.sni),
                            );
                        }
                    }
                    Ok(req)
                }
                Err(e) => Err(e),
            };
        }

        let use_sni = cur == TLS_MODE_WITH_SNI;
        match self.dial_h2_single(use_sni).await {
            Ok(req) => {
                self.consec_tls_fails.store(0, Ordering::Relaxed);
                Ok(req)
            }
            Err(e) => {
                let fails = self.consec_tls_fails.fetch_add(1, Ordering::Relaxed) + 1;
                if fails >= 2 {
                    self.tls_mode.store(TLS_MODE_AUTO, Ordering::SeqCst);
                    self.consec_tls_fails.store(0, Ordering::Relaxed);
                }
                Err(e)
            }
        }
    }

    async fn get_ready_handle(&self) -> Result<(usize, SendRequest<Bytes>), String> {
        let slot_idx = self.rr_idx.fetch_add(1, Ordering::Relaxed) % self.slots.len();
        let mut guard = self.slots[slot_idx].lock().await;
        if let Some(existing) = guard.as_ref() {
            let cloned = existing.clone();
            if let Ok(Ok(ready)) = tokio::time::timeout(Duration::from_secs(3), cloned.ready()).await {
                return Ok((slot_idx, ready));
            }
            *guard = None;
        }
        let fresh = self.dial_h2_connection().await?;
        *guard = Some(fresh.clone());
        let ready = match tokio::time::timeout(Duration::from_secs(8), fresh.ready()).await {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => {
                *guard = None;
                return Err(format!("H2 handle ready error: {}", e));
            }
            Err(_) => {
                *guard = None;
                return Err("H2 handle ready timeout (8s)".to_string());
            }
        };
        Ok((slot_idx, ready))
    }

    async fn invalidate_slot(&self, slot_idx: usize) {
        if let Some(slot) = self.slots.get(slot_idx) {
            let mut guard = slot.lock().await;
            *guard = None;
        }
    }

    fn next_decoy_path(&self, suffix: &str) -> String {
        let idx = self.path_idx.fetch_add(1, Ordering::Relaxed) % DECOY_H2_PATHS.len();
        format!("{}{}{}", self.dial.path_prefix, DECOY_H2_PATHS[idx], suffix)
    }

    fn build_request(&self, method: Method, path: &str, mode: u8) -> Result<Request<()>, String> {
        let auth = build_auth_header_value(&self.secret, mode)?;
        let uri = Uri::builder()
            .scheme("https")
            .authority(self.dial.authority.as_str())
            .path_and_query(path)
            .build()
            .map_err(|e| format!("invalid URI '{}': {}", path, e))?;

        Request::builder()
            .method(method)
            .uri(uri)
            .header("user-agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
            .header("accept", "application/octet-stream, */*;q=0.8")
            .header("content-type", "application/octet-stream")
            .header("cache-control", "no-store")
            .header(AUTH_HEADER_NAME, auth)
            .body(())
            .map_err(|e| format!("failed building H2 request: {}", e))
    }

    /// Probes TCP + TLS 1.3 + HTTP/2 connectivity and measures handshake RTT.
    pub(crate) async fn probe_connectivity(&self) -> Result<u64, String> {
        let t0 = Instant::now();
        let _ = self.get_ready_handle().await?;
        let rtt = t0.elapsed().as_millis().max(1) as u64;
        self.metrics.rtt_ms.store(rtt, Ordering::Relaxed);
        Ok(rtt)
    }

    /// Opens a full-duplex H2 stream (standard Obscure H2 / Veil Stealth Fallback).
    /// Returns the FrameDecoder alongside the stream so any bytes coalesced after STATUS_OK are preserved.
    async fn open_h2_duplex_stream(
        &self,
        cmd: u8,
        target: Option<&TargetAddr>,
        auth_mode: u8,
    ) -> Result<(h2::SendStream<Bytes>, h2::RecvStream, FrameDecoder), String> {
        let mut last_err = String::new();
        'attempt: for attempt in 0..2 {
            let (slot_idx, mut handle) = self.get_ready_handle().await?;
            let path = self.next_decoy_path("");
            let req = self.build_request(Method::POST, &path, auth_mode)?;

            let (resp_fut, mut send_stream) = match handle.send_request(req, false) {
                Ok(pair) => pair,
                Err(e) => {
                    self.invalidate_slot(slot_idx).await;
                    last_err = format!("H2 send_request failed: {}", e);
                    if attempt == 0 {
                        continue;
                    }
                    return Err(last_err);
                }
            };

            // Send initial open header inside our SmartPadder frame so even the target header is padded
            let mut init_payload = Vec::with_capacity(64);
            init_payload.push(VEIL_PROTO_VERSION);
            init_payload.push(cmd);
            if let Some(t) = target {
                t.encode(&mut init_payload);
            }
            let mut padder = SmartPadder::new(self.padding);
            let mut framed = BytesMut::with_capacity(init_payload.len() + 256);
            padder.encode_data(FRAME_DATA, &init_payload, &mut framed);
            if let Err(e) = h2_send_all(&mut send_stream, framed.freeze(), false).await {
                self.invalidate_slot(slot_idx).await;
                last_err = e;
                if attempt == 0 {
                    continue;
                }
                return Err(last_err);
            }

            // Must exceed server connect_target_tcp timeout (7s) so slow remote targets return STATUS_ERR
            // without invalidating a healthy shared H2 connection slot.
            let resp = match tokio::time::timeout(Duration::from_secs(12), resp_fut).await {
                Ok(Ok(r)) => r,
                Ok(Err(e)) => {
                    self.invalidate_slot(slot_idx).await;
                    last_err = format!("H2 tunnel response error: {}", e);
                    if attempt == 0 {
                        continue;
                    }
                    return Err(last_err);
                }
                Err(_) => {
                    self.invalidate_slot(slot_idx).await;
                    last_err = "H2 tunnel response timeout (12s)".to_string();
                    if attempt == 0 {
                        continue;
                    }
                    return Err(last_err);
                }
            };

            if !resp.status().is_success() {
                if resp.status().is_server_error() {
                    self.invalidate_slot(slot_idx).await;
                }
                return Err(format!("H2 server returned HTTP {}", resp.status()));
            }

            let mut recv_body = resp.into_body();
            // Wait for 1-frame status ACK ([STATUS_OK])
            let mut dec = FrameDecoder::new();
            loop {
                let chunk = match tokio::time::timeout(Duration::from_secs(12), recv_body.data()).await {
                    Ok(c) => c,
                    Err(_) => {
                        return Err("H2 tunnel target connect status timeout (12s)".to_string());
                    }
                };
                match chunk {
                    Some(Ok(data)) => {
                        let _ = recv_body.flow_control().release_capacity(data.len());
                        dec.push(&data);
                        while let Some((flags, payload)) = dec.next_frame()? {
                            if flags == FRAME_DATA && !payload.is_empty() {
                                if payload[0] == STATUS_OK {
                                    return Ok((send_stream, recv_body, dec));
                                }
                                return Err(format!("Remote rejected target (status={})", payload[0]));
                            }
                        }
                    }
                    Some(Err(e)) => {
                        self.invalidate_slot(slot_idx).await;
                        last_err = format!("H2 status recv error: {}", e);
                        if attempt == 0 {
                            continue 'attempt;
                        }
                        return Err(last_err);
                    }
                    None => {
                        self.invalidate_slot(slot_idx).await;
                        last_err = "H2 tunnel closed before status ACK".to_string();
                        if attempt == 0 {
                            continue 'attempt;
                        }
                        return Err(last_err);
                    }
                }
            }
        }
        Err(last_err)
    }

    /// Opens a TCP tunnel over either H2 Multiplex or Split-HTTP (decoupled GET + chunked POST).
    pub(crate) async fn open_tcp_stream(
        self: &Arc<Self>,
        target: TargetAddr,
    ) -> Result<tokio::io::DuplexStream, String> {
        if self.split_mode {
            return self.open_split_http_tcp(target).await;
        }
        let (mut send_stream, mut recv_body, mut dec) = self
            .open_h2_duplex_stream(CMD_TCP_CONNECT, Some(&target), self.auth_mode)
            .await?;
        let (client_side, server_side) = tokio::io::duplex(512 * 1024);
        let (mut local_r, mut local_w) = tokio::io::split(server_side);
        let padding_enabled = self.padding;
        let up_err = Arc::new(tokio::sync::Notify::new());
        let up_err_up = up_err.clone();

        // Upload pump: local -> H2 framed stream
        let up_task = tokio::spawn(async move {
            let mut padder = SmartPadder::new(padding_enabled);
            let mut buf = vec![0u8; 32768];
            let mut out = BytesMut::with_capacity(32768 + 512);
            loop {
                match local_r.read(&mut buf).await {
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
                            up_err_up.notify_one();
                            break;
                        }
                    }
                    Err(_) => {
                        up_err_up.notify_one();
                        break;
                    }
                }
            }
        });

        // Download pump: H2 framed stream -> local
        tokio::spawn(async move {
            // Drain any frames already buffered in `dec` after STATUS_OK
            loop {
                match dec.next_frame() {
                    Ok(Some((FRAME_DATA, payload))) => {
                        if !payload.is_empty() && local_w.write_all(&payload).await.is_err() {
                            up_task.abort();
                            return;
                        }
                    }
                    Ok(Some((FRAME_CLOSE, _))) => {
                        let _ = local_w.shutdown().await;
                        up_task.abort();
                        return;
                    }
                    Ok(Some((FRAME_KEEPALIVE, _))) | Ok(Some((_, _))) => {}
                    Ok(None) => break,
                    Err(_) => {
                        up_task.abort();
                        return;
                    }
                }
            }
            loop {
                let chunk_opt = tokio::select! {
                    biased;
                    _ = up_err.notified() => break,
                    c = recv_body.data() => c,
                };
                let Some(chunk_res) = chunk_opt else {
                    break;
                };
                let data = match chunk_res {
                    Ok(d) => d,
                    Err(_) => break,
                };
                let _ = recv_body.flow_control().release_capacity(data.len());
                dec.push(&data);
                loop {
                    match dec.next_frame() {
                        Ok(Some((FRAME_DATA, payload))) => {
                            if !payload.is_empty() && local_w.write_all(&payload).await.is_err() {
                                up_task.abort();
                                return;
                            }
                        }
                        Ok(Some((FRAME_CLOSE, _))) => {
                            let _ = local_w.shutdown().await;
                            up_task.abort();
                            return;
                        }
                        Ok(Some((FRAME_KEEPALIVE, _))) | Ok(Some((_, _))) => {}
                        Ok(None) => break,
                        Err(_) => {
                            up_task.abort();
                            return;
                        }
                    }
                }
            }
            let _ = local_w.shutdown().await;
            up_task.abort();
        });

        Ok(client_side)
    }

    /// Split-HTTP Mode (Obscure anti-16KB DPI & CDN-friendly mode):
    /// - Download: persistent `GET <prefix>/cdn/v1/feed/<sid>`
    /// - Upload: short independent `POST <prefix>/api/v2/events/<sid>/<seq>` chunks (< split_chunk_bytes)
    async fn open_split_http_tcp(
        self: &Arc<Self>,
        target: TargetAddr,
    ) -> Result<tokio::io::DuplexStream, String> {
        let rng = SystemRandom::new();
        let mut sid_raw = [0u8; 12];
        rng.fill(&mut sid_raw)
            .map_err(|_| "CSPRNG failure generating Split-HTTP session ID".to_string())?;
        let sid = URL_SAFE_NO_PAD.encode(sid_raw);

        // 1. Open Download GET stream
        let (get_slot, mut get_handle) = self.get_ready_handle().await?;
        let get_path = format!("{}/cdn/v1/feed/{}", self.dial.path_prefix, sid);
        let get_req = self.build_request(Method::GET, &get_path, MODE_OBSCURE_SPLIT)?;
        let (get_resp_fut, _empty_send) = match get_handle.send_request(get_req, true) {
            Ok(pair) => pair,
            Err(e) => {
                self.invalidate_slot(get_slot).await;
                return Err(format!("Split-HTTP GET failed: {}", e));
            }
        };

        // 2. Send Seq=0 POST carrying target header (initiates remote dial on server)
        let mut init_payload = Vec::with_capacity(64);
        init_payload.push(VEIL_PROTO_VERSION);
        init_payload.push(CMD_TCP_CONNECT);
        target.encode(&mut init_payload);

        let mut init_padder = SmartPadder::new(self.padding);
        let mut init_framed = BytesMut::with_capacity(init_payload.len() + 256);
        init_padder.encode_data(FRAME_DATA, &init_payload, &mut init_framed);

        self.send_split_post(&sid, 0, init_framed.freeze()).await?;

        // 3. Await GET response & status ACK
        let resp = tokio::time::timeout(Duration::from_secs(10), get_resp_fut)
            .await
            .map_err(|_| "Split-HTTP GET response timeout".to_string())?
            .map_err(|e| format!("Split-HTTP GET response error: {}", e))?;
        if !resp.status().is_success() {
            self.invalidate_slot(get_slot).await;
            return Err(format!("Split-HTTP GET returned HTTP {}", resp.status()));
        }

        let mut recv_body = resp.into_body();
        let mut dec = FrameDecoder::new();
        'ack_loop: loop {
            let chunk = tokio::time::timeout(Duration::from_secs(10), recv_body.data())
                .await
                .map_err(|_| "Split-HTTP status ACK timeout".to_string())?;
            match chunk {
                Some(Ok(data)) => {
                    let _ = recv_body.flow_control().release_capacity(data.len());
                    dec.push(&data);
                    while let Some((flags, payload)) = dec.next_frame()? {
                        if flags == FRAME_DATA && !payload.is_empty() {
                            if payload[0] == STATUS_OK {
                                break 'ack_loop;
                            }
                            return Err(format!(
                                "Split-HTTP server rejected target (status={})",
                                payload[0]
                            ));
                        }
                    }
                }
                Some(Err(e)) => return Err(format!("Split-HTTP status recv error: {}", e)),
                None => return Err("Split-HTTP GET closed before status ACK".to_string()),
            }
        }

        let (client_side, server_side) = tokio::io::duplex(512 * 1024);
        let (mut local_r, mut local_w) = tokio::io::split(server_side);
        let up_err = Arc::new(tokio::sync::Notify::new());
        let up_err_up = up_err.clone();

        // Upload pump: pipelines up to 4 concurrent POST requests preserving `seq` order
        // (server reorders via BTreeMap), lifting high-RTT upload throughput 3-4x.
        let this = self.clone();
        let sid_up = sid.clone();
        let padding_enabled = self.padding;
        let max_post = self.split_chunk_bytes.max(4096);
        let up_task = tokio::spawn(async move {
            let mut seq: u64 = 1;
            let mut padder = SmartPadder::new(padding_enabled);
            // Leave headroom for 5B frame hdr + multi-frame initial SmartPadder padding so wire POST stays under budget
            let read_cap = max_post.saturating_sub(1024).max(2048);
            let mut buf = vec![0u8; read_cap];
            let mut out = BytesMut::with_capacity(max_post + 256);
            let sem = Arc::new(tokio::sync::Semaphore::new(4));
            let failed = Arc::new(AtomicBool::new(false));
            let mut in_flight = tokio::task::JoinSet::new();
            let mut clean_eof = false;
            loop {
                if failed.load(Ordering::Relaxed) {
                    break;
                }
                while let Some(res) = in_flight.try_join_next() {
                    if !matches!(res, Ok(Ok(()))) {
                        failed.store(true, Ordering::Relaxed);
                        break;
                    }
                }
                if failed.load(Ordering::Relaxed) {
                    break;
                }
                match local_r.read(&mut buf).await {
                    Ok(0) => {
                        while let Some(res) = in_flight.join_next().await {
                            if !matches!(res, Ok(Ok(()))) {
                                failed.store(true, Ordering::Relaxed);
                                break;
                            }
                        }
                        if !failed.load(Ordering::Relaxed) {
                            out.clear();
                            padder.encode_data(FRAME_CLOSE, &[], &mut out);
                            let _ = this.send_split_post(&sid_up, seq, out.split().freeze()).await;
                            clean_eof = true;
                        }
                        break;
                    }
                    Ok(n) => {
                        out.clear();
                        padder.encode_data(FRAME_DATA, &buf[..n], &mut out);
                        let payload = out.split().freeze();
                        let s = seq;
                        seq = seq.saturating_add(1);
                        let Ok(permit) = sem.clone().acquire_owned().await else {
                            break;
                        };
                        let t = this.clone();
                        let sid_c = sid_up.clone();
                        let fail_c = failed.clone();
                        let err_notify = up_err_up.clone();
                        in_flight.spawn(async move {
                            let _p = permit;
                            let r = t.send_split_post(&sid_c, s, payload).await;
                            if r.is_err() {
                                fail_c.store(true, Ordering::Relaxed);
                                err_notify.notify_one();
                            }
                            r
                        });
                    }
                    Err(_) => {
                        failed.store(true, Ordering::Relaxed);
                        break;
                    }
                }
            }
            if !clean_eof {
                up_err_up.notify_one();
            }
            in_flight.abort_all();
        });

        // Download pump: GET body -> local
        tokio::spawn(async move {
            // Drain any leftover frames already buffered after status ACK
            loop {
                match dec.next_frame() {
                    Ok(Some((FRAME_DATA, payload))) => {
                        if !payload.is_empty() && local_w.write_all(&payload).await.is_err() {
                            up_task.abort();
                            return;
                        }
                    }
                    Ok(Some((FRAME_CLOSE, _))) => {
                        let _ = local_w.shutdown().await;
                        up_task.abort();
                        return;
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => break,
                    Err(_) => {
                        up_task.abort();
                        return;
                    }
                }
            }
            loop {
                let chunk_opt = tokio::select! {
                    biased;
                    _ = up_err.notified() => break,
                    c = recv_body.data() => c,
                };
                let Some(chunk_res) = chunk_opt else {
                    break;
                };
                let data = match chunk_res {
                    Ok(d) => d,
                    Err(_) => break,
                };
                let _ = recv_body.flow_control().release_capacity(data.len());
                dec.push(&data);
                loop {
                    match dec.next_frame() {
                        Ok(Some((FRAME_DATA, payload))) => {
                            if !payload.is_empty() && local_w.write_all(&payload).await.is_err() {
                                up_task.abort();
                                return;
                            }
                        }
                        Ok(Some((FRAME_CLOSE, _))) => {
                            let _ = local_w.shutdown().await;
                            up_task.abort();
                            return;
                        }
                        Ok(Some(_)) => {}
                        Ok(None) => break,
                        Err(_) => {
                            up_task.abort();
                            return;
                        }
                    }
                }
            }
            let _ = local_w.shutdown().await;
            up_task.abort();
        });

        Ok(client_side)
    }

    async fn send_split_post(&self, sid: &str, seq: u64, body: Bytes) -> Result<(), String> {
        let mut last_err = String::new();
        for attempt in 0..2 {
            let (slot_idx, mut handle) = self.get_ready_handle().await?;
            let path = format!("{}/api/v2/events/{}/{}", self.dial.path_prefix, sid, seq);
            let req = self.build_request(Method::POST, &path, MODE_OBSCURE_SPLIT)?;
            let (resp_fut, mut send) = match handle.send_request(req, false) {
                Ok(pair) => pair,
                Err(e) => {
                    self.invalidate_slot(slot_idx).await;
                    last_err = format!("Split-HTTP POST send_request failed: {}", e);
                    if attempt == 0 {
                        continue;
                    }
                    return Err(last_err);
                }
            };
            if let Err(e) = h2_send_all(&mut send, body.clone(), true).await {
                self.invalidate_slot(slot_idx).await;
                last_err = e;
                if attempt == 0 {
                    continue;
                }
                return Err(last_err);
            }
            let resp = match tokio::time::timeout(Duration::from_secs(10), resp_fut).await {
                Ok(Ok(r)) => r,
                Ok(Err(e)) => {
                    self.invalidate_slot(slot_idx).await;
                    last_err = format!("Split-HTTP POST response error: {}", e);
                    if attempt == 0 {
                        continue;
                    }
                    return Err(last_err);
                }
                Err(_) => {
                    self.invalidate_slot(slot_idx).await;
                    return Err("Split-HTTP POST timeout".to_string());
                }
            };
            if !resp.status().is_success() {
                // Only evict pooled H2 slot on 5xx server/transport errors (not 404/410 expired split sessions)
                if resp.status().is_server_error() {
                    self.invalidate_slot(slot_idx).await;
                }
                return Err(format!("Split-HTTP POST HTTP {}", resp.status()));
            }
            // Drain tiny response body (e.g. `{"ok":true}`) so h2 doesn't emit RST_STREAM(CANCEL)
            let mut resp_body = resp.into_body();
            let _ = tokio::time::timeout(Duration::from_secs(2), async {
                while let Some(Ok(chunk)) = resp_body.data().await {
                    let _ = resp_body.flow_control().release_capacity(chunk.len());
                }
            })
            .await;
            return Ok(());
        }
        Err(last_err)
    }

    /// Opens a Full-Cone UDP relay over Split-HTTP (GET + POST) for Cloudflare CDN compatibility.
    async fn open_split_http_udp_relay(self: &Arc<Self>) -> Result<UdpTunnelRelay, String> {
        let rng = SystemRandom::new();
        let mut sid_raw = [0u8; 12];
        rng.fill(&mut sid_raw)
            .map_err(|_| "CSPRNG failure generating Split-HTTP UDP session ID".to_string())?;
        let sid = URL_SAFE_NO_PAD.encode(sid_raw);

        let (get_slot, mut get_handle) = self.get_ready_handle().await?;
        let get_path = format!("{}/cdn/v1/feed/{}", self.dial.path_prefix, sid);
        let get_req = self.build_request(Method::GET, &get_path, MODE_OBSCURE_SPLIT)?;
        let (get_resp_fut, _empty_send) = match get_handle.send_request(get_req, true) {
            Ok(pair) => pair,
            Err(e) => {
                self.invalidate_slot(get_slot).await;
                return Err(format!("Split-HTTP UDP GET failed: {}", e));
            }
        };

        let init_payload = [VEIL_PROTO_VERSION, CMD_UDP_RELAY];
        let mut init_padder = SmartPadder::new(self.padding);
        let mut init_framed = BytesMut::with_capacity(256);
        init_padder.encode_data(FRAME_DATA, &init_payload, &mut init_framed);
        self.send_split_post(&sid, 0, init_framed.freeze()).await?;

        let resp = tokio::time::timeout(Duration::from_secs(10), get_resp_fut)
            .await
            .map_err(|_| "Split-HTTP UDP GET response timeout".to_string())?
            .map_err(|e| format!("Split-HTTP UDP GET response error: {}", e))?;
        if !resp.status().is_success() {
            self.invalidate_slot(get_slot).await;
            return Err(format!("Split-HTTP UDP GET returned HTTP {}", resp.status()));
        }

        let mut recv_body = resp.into_body();
        let mut dec = FrameDecoder::new();
        'ack_loop: loop {
            let chunk = tokio::time::timeout(Duration::from_secs(10), recv_body.data())
                .await
                .map_err(|_| "Split-HTTP UDP status ACK timeout".to_string())?;
            match chunk {
                Some(Ok(data)) => {
                    let _ = recv_body.flow_control().release_capacity(data.len());
                    dec.push(&data);
                    while let Some((flags, payload)) = dec.next_frame()? {
                        if flags == FRAME_DATA && !payload.is_empty() {
                            if payload[0] == STATUS_OK {
                                break 'ack_loop;
                            }
                            return Err(format!(
                                "Split-HTTP UDP server rejected relay (status={})",
                                payload[0]
                            ));
                        }
                    }
                }
                Some(Err(e)) => return Err(format!("Split-HTTP UDP status recv error: {}", e)),
                None => return Err("Split-HTTP UDP GET closed before status ACK".to_string()),
            }
        }

        let (tx_in, mut rx_in) = mpsc::channel::<(TargetAddr, Bytes)>(256);
        let (tx_out, rx_out) = mpsc::channel::<(TargetAddr, Bytes)>(256);
        let this = self.clone();
        let sid_up = sid.clone();
        let padding_enabled = self.padding;

        let up_task = tokio::spawn(async move {
            let mut seq: u64 = 1;
            let mut padder = SmartPadder::new(padding_enabled);
            let mut out = BytesMut::with_capacity(4096);
            while let Some((target, payload)) = rx_in.recv().await {
                let encoded = encode_udp_frame_payload(&target, &payload);
                if encoded.len() > crate::veil_core::MAX_FRAME_PAYLOAD {
                    continue;
                }
                out.clear();
                padder.encode_data(FRAME_UDP, &encoded, &mut out);
                let s = seq;
                seq = seq.saturating_add(1);
                if this.send_split_post(&sid_up, s, out.split().freeze()).await.is_err() {
                    break;
                }
            }
            out.clear();
            padder.encode_data(FRAME_CLOSE, &[], &mut out);
            let _ = this.send_split_post(&sid_up, seq, out.split().freeze()).await;
        });

        tokio::spawn(async move {
            loop {
                match dec.next_frame() {
                    Ok(Some((FRAME_UDP, payload))) => {
                        if let Ok((src, udp_data)) = decode_udp_frame_payload(&payload) {
                            if tx_out.send((src, udp_data)).await.is_err() {
                                up_task.abort();
                                return;
                            }
                        }
                    }
                    Ok(Some((FRAME_CLOSE, _))) => {
                        up_task.abort();
                        return;
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => break,
                    Err(_) => {
                        up_task.abort();
                        return;
                    }
                }
            }
            loop {
                let chunk_opt = tokio::select! {
                    biased;
                    _ = tx_out.closed() => break,
                    c = recv_body.data() => c,
                };
                let Some(chunk_res) = chunk_opt else {
                    break;
                };
                let data = match chunk_res {
                    Ok(d) => d,
                    Err(_) => break,
                };
                let _ = recv_body.flow_control().release_capacity(data.len());
                dec.push(&data);
                loop {
                    match dec.next_frame() {
                        Ok(Some((FRAME_UDP, payload))) => {
                            if let Ok((src, udp_data)) = decode_udp_frame_payload(&payload) {
                                if tx_out.send((src, udp_data)).await.is_err() {
                                    up_task.abort();
                                    return;
                                }
                            }
                        }
                        Ok(Some((FRAME_CLOSE, _))) => {
                            up_task.abort();
                            return;
                        }
                        Ok(Some(_)) => {}
                        Ok(None) => break,
                        Err(_) => {
                            up_task.abort();
                            return;
                        }
                    }
                }
            }
            up_task.abort();
        });

        Ok(UdpTunnelRelay {
            tx: tx_in,
            rx: rx_out,
        })
    }

    /// Opens a Full-Cone UDP relay over Split-HTTP (when split_mode is enabled) or an H2 duplex stream.
    pub(crate) async fn open_udp_relay(self: &Arc<Self>) -> Result<UdpTunnelRelay, String> {
        if self.split_mode {
            return self.open_split_http_udp_relay().await;
        }
        let (mut send_stream, mut recv_body, mut dec) =
            self.open_h2_duplex_stream(CMD_UDP_RELAY, None, self.auth_mode).await?;
        let (tx_in, mut rx_in) = mpsc::channel::<(TargetAddr, Bytes)>(256);
        let (tx_out, rx_out) = mpsc::channel::<(TargetAddr, Bytes)>(256);
        let padding_enabled = self.padding;

        let up_task = tokio::spawn(async move {
            let mut padder = SmartPadder::new(padding_enabled);
            let mut out = BytesMut::with_capacity(4096);
            while let Some((target, payload)) = rx_in.recv().await {
                let encoded = encode_udp_frame_payload(&target, &payload);
                if encoded.len() > crate::veil_core::MAX_FRAME_PAYLOAD {
                    continue; // avoid splitting a single UDP datagram across two FRAME_UDP chunks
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
            out.clear();
            padder.encode_data(FRAME_CLOSE, &[], &mut out);
            let _ = h2_send_all(&mut send_stream, out.split().freeze(), true).await;
        });

        tokio::spawn(async move {
            // Drain any UDP frames already buffered after STATUS_OK
            loop {
                match dec.next_frame() {
                    Ok(Some((FRAME_UDP, payload))) => {
                        if let Ok((src, udp_data)) = decode_udp_frame_payload(&payload) {
                            if tx_out.send((src, udp_data)).await.is_err() {
                                up_task.abort();
                                return;
                            }
                        }
                    }
                    Ok(Some((FRAME_CLOSE, _))) => {
                        up_task.abort();
                        return;
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => break,
                    Err(_) => {
                        up_task.abort();
                        return;
                    }
                }
            }
            loop {
                let chunk_opt = tokio::select! {
                    biased;
                    _ = tx_out.closed() => break,
                    c = recv_body.data() => c,
                };
                let Some(chunk_res) = chunk_opt else {
                    break;
                };
                let data = match chunk_res {
                    Ok(d) => d,
                    Err(_) => break,
                };
                let _ = recv_body.flow_control().release_capacity(data.len());
                dec.push(&data);
                loop {
                    match dec.next_frame() {
                        Ok(Some((FRAME_UDP, payload))) => {
                            if let Ok((src, udp_data)) = decode_udp_frame_payload(&payload) {
                                if tx_out.send((src, udp_data)).await.is_err() {
                                    up_task.abort();
                                    return;
                                }
                            }
                        }
                        Ok(Some((FRAME_CLOSE, _))) => {
                            up_task.abort();
                            return;
                        }
                        Ok(Some(_)) => {}
                        Ok(None) => break,
                        Err(_) => {
                            up_task.abort();
                            return;
                        }
                    }
                }
            }
            up_task.abort();
        });

        Ok(UdpTunnelRelay {
            tx: tx_in,
            rx: rx_out,
        })
    }
}

struct ObscureTransport {
    client: Arc<H2StealthClient>,
}

impl VeilTransport for ObscureTransport {
    fn open_tcp(
        &self,
        target: TargetAddr,
    ) -> Pin<Box<dyn Future<Output = Result<tokio::io::DuplexStream, String>> + Send + '_>> {
        let c = self.client.clone();
        Box::pin(async move { c.open_tcp_stream(target).await })
    }

    fn open_udp(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<UdpTunnelRelay, String>> + Send + '_>> {
        let c = self.client.clone();
        Box::pin(async move { c.open_udp_relay().await })
    }
}

/// Starts an Obscure client tunnel (TLS 1.3 + HTTP/2 Multiplex or Split-HTTP) with local SOCKS5 gateway.
pub fn start_obscure_client_tunnel(
    cfg: ObscureConfig,
    logs: Arc<Mutex<VecDeque<String>>>,
) -> Result<ObscureTunnelHandle, String> {
    let secret = decode_veil_secret(&cfg.secret)?;
    let stop_flag = Arc::new(AtomicBool::new(false));
    let metrics = VeilMetrics::new("obscure", cfg.mode.display_label());
    let auth_mode = match cfg.mode {
        ObscureMode::H2Multiplex => MODE_OBSCURE_H2,
        ObscureMode::SplitHttp => MODE_OBSCURE_SPLIT,
    };

    let client = Arc::new(H2StealthClient::new(
        &cfg.server_host,
        cfg.server_port,
        &cfg.sni,
        secret,
        cfg.cert_sha256.as_deref(),
        auth_mode,
        cfg.padding,
        cfg.tls_fragment,
        cfg.mode == ObscureMode::SplitHttp,
        cfg.split_chunk_kb,
        cfg.relay_url.as_deref(),
        cfg.pool_size,
        metrics.clone(),
        logs.clone(),
    )?);

    // Warm up first connection in background so initial browser request has minimal latency
    let warm = client.clone();
    let warm_metrics = metrics.clone();
    let warm_logs = logs.clone();
    let mode_label = cfg.mode.display_label().to_string();
    let warm_handle = tokio::spawn(async move {
        match warm.probe_connectivity().await {
            Ok(rtt) => {
                warm_metrics.set_status(format!("{} ready ({} ms)", mode_label, rtt));
                push_log(
                    &warm_logs,
                    format!("[Obscure] {} connected (RTT {} ms)", mode_label, rtt),
                );
            }
            Err(e) => {
                warm_metrics.set_status(format!("Dial pending: {}", e));
                push_log(&warm_logs, format!("[Obscure] warm-up warning: {}", e));
            }
        }
    });

    let transport: Arc<dyn VeilTransport> = Arc::new(ObscureTransport { client });
    let local_socks_port =
        spawn_local_socks5_gateway(transport, stop_flag.clone(), metrics.clone(), logs)?;

    Ok(ObscureTunnelHandle {
        local_socks_port,
        stop_flag,
        warm_task: Arc::new(Mutex::new(Some(warm_handle))),
        metrics,
    })
}
