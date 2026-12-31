use crate::obscure::H2StealthClient;
use crate::veil_core::{
    bind_quic_udp_socket, build_auth_token, build_client_tls_config_with_sni,
    build_tuned_quic_transport_config, decode_quic_udp_datagram, decode_udp_frame_payload,
    decode_veil_secret, encode_quic_udp_datagram, encode_udp_frame_payload, push_log,
    read_frame_async, spawn_local_socks5_gateway, write_framed_async, QuicObfsSocketMode,
    SmartPadder, TargetAddr, UdpTunnelRelay, VeilMetrics, VeilTelemetry, VeilTransport,
    CMD_TCP_CONNECT, CMD_UDP_RELAY, FRAME_CLOSE, FRAME_DATA, FRAME_KEEPALIVE, FRAME_UDP,
    MODE_VEIL_QUIC, MODE_VEIL_STEALTH_H2, STATUS_OK, VEIL_PROTO_VERSION,
};
use bytes::Bytes;
use quinn::crypto::rustls::QuicClientConfig;
use quinn::{ClientConfig as QuinnClientConfig, Connection, Endpoint, EndpointConfig};
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::pin::Pin;
use std::sync::{
    atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, Mutex as AsyncMutex};

const QUIC_SNI_AUTO: u8 = 0;
const QUIC_SNI_DISABLED: u8 = 1;
const QUIC_SNI_ENABLED: u8 = 2;

#[derive(Clone, Debug)]
pub struct VeilConfig {
    pub server_host: String,
    pub server_port: u16,
    pub sni: String,
    pub secret: String,
    pub cert_sha256: Option<String>,
    pub padding: bool,
    pub quic_obfs: bool,
    pub tls_fragment: bool,
    pub auto_fallback: bool,
    pub quic_timeout_ms: u64,
    pub fallback_recovery_secs: u64,
}

impl Default for VeilConfig {
    fn default() -> Self {
        Self {
            server_host: String::new(),
            server_port: 443,
            sni: "www.cloudflare.com".to_string(),
            secret: String::new(),
            cert_sha256: None,
            padding: true,
            quic_obfs: false,
            tls_fragment: true,
            auto_fallback: true,
            quic_timeout_ms: 1800,
            fallback_recovery_secs: 45,
        }
    }
}

#[derive(Clone)]
pub struct VeilTunnelHandle {
    pub local_socks_port: u16,
    stop_flag: Arc<AtomicBool>,
    pub metrics: VeilMetrics,
}

impl VeilTunnelHandle {
    pub fn stop(&self) {
        self.stop_flag.store(true, Ordering::SeqCst);
    }

    pub fn snapshot(&self) -> VeilTelemetry {
        self.metrics.snapshot()
    }
}

type UdpFlowMap = Arc<Mutex<HashMap<u32, mpsc::Sender<(TargetAddr, Bytes)>>>>;

struct ActiveQuicSession {
    conn: Connection,
    endpoint: Endpoint,
    udp_flows: UdpFlowMap,
    dgram_task: tokio::task::JoinHandle<()>,
    uni_task: tokio::task::JoinHandle<()>,
}

impl Drop for ActiveQuicSession {
    fn drop(&mut self) {
        self.dgram_task.abort();
        self.uni_task.abort();
        self.conn.close(0u32.into(), b"shutdown");
        self.endpoint.close(0u32.into(), b"shutdown");
    }
}

struct VeilHybridTransport {
    server_host: String,
    server_port: u16,
    sni: String,
    secret: [u8; 32],
    cert_sha256: Option<String>,
    padding: bool,
    quic_obfs: bool,
    auto_fallback: bool,
    quic_timeout: Duration,
    recovery_interval: Duration,
    started_at: Instant,
    stop_flag: Arc<AtomicBool>,
    quic_session: AsyncMutex<Option<Arc<ActiveQuicSession>>>,
    quic_sni_mode: AtomicU8,
    in_fallback: AtomicBool,
    last_fallback_at_ms: AtomicU64,
    recovery_backoff_mult: AtomicU32,
    next_udp_flow_id: AtomicU32,
    h2_fallback: Arc<H2StealthClient>,
    metrics: VeilMetrics,
    logs: Arc<Mutex<VecDeque<String>>>,
}

impl VeilHybridTransport {
    fn elapsed_ms(&self) -> u64 {
        self.started_at.elapsed().as_millis() as u64
    }

    async fn resolve_server_socket(&self) -> Result<SocketAddr, String> {
        let clean_host = self
            .server_host
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']');
        let addrs: Vec<SocketAddr> = tokio::net::lookup_host((clean_host, self.server_port))
            .await
            .map_err(|e| {
                format!(
                    "DNS lookup failed for {}:{}: {}",
                    clean_host, self.server_port, e
                )
            })?
            .collect();
        addrs
            .iter()
            .copied()
            .find(|a| a.is_ipv4())
            .or_else(|| addrs.into_iter().next())
            .ok_or_else(|| {
                format!(
                    "No IP addresses found for {}:{}",
                    clean_host, self.server_port
                )
            })
    }

    fn build_quinn_client_config(&self, enable_sni: bool) -> Result<QuinnClientConfig, String> {
        let tls = build_client_tls_config_with_sni(
            &[b"h3"],
            self.cert_sha256.as_deref(),
            enable_sni,
        )?;
        let quic_crypto = QuicClientConfig::try_from(tls)
            .map_err(|e| format!("QUIC TLS config error: {}", e))?;

        let transport = build_tuned_quic_transport_config(self.quic_obfs, 30);
        let mut client_cfg = QuinnClientConfig::new(Arc::new(quic_crypto));
        client_cfg.transport_config(Arc::new(transport));
        Ok(client_cfg)
    }

    async fn dial_quic_single(&self, remote: SocketAddr, enable_sni: bool) -> Result<Arc<ActiveQuicSession>, String> {
        let t0 = Instant::now();
        let bind_addr = match remote {
            SocketAddr::V4(_) => SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0),
            SocketAddr::V6(_) => SocketAddr::new(IpAddr::V6(Ipv6Addr::UNSPECIFIED), 0),
        };

        let obfs_mode = if self.quic_obfs {
            QuicObfsSocketMode::ClientObfs
        } else {
            QuicObfsSocketMode::Plain
        };
        let (udp_sock, runtime) = bind_quic_udp_socket(bind_addr, self.secret, obfs_mode)?;
        let mut endpoint = Endpoint::new_with_abstract_socket(
            EndpointConfig::default(),
            None,
            udp_sock,
            runtime,
        )
        .map_err(|e| format!("QUIC client endpoint init error: {}", e))?;
        endpoint.set_default_client_config(self.build_quinn_client_config(enable_sni)?);

        // Close endpoint immediately if dial fails or is dropped by Happy-Eyeballs race.
        struct EndpointCloseGuard(Option<Endpoint>);
        impl Drop for EndpointCloseGuard {
            fn drop(&mut self) {
                if let Some(ep) = self.0.take() {
                    ep.close(0u32.into(), b"aborted");
                }
            }
        }
        let mut ep_guard = EndpointCloseGuard(Some(endpoint));
        let ep_ref = ep_guard.0.as_ref().unwrap();

        let sni_host = if !enable_sni {
            "localhost"
        } else if !self.sni.trim().is_empty() {
            self.sni.trim()
        } else if !self.server_host.trim().is_empty() {
            self.server_host.trim()
        } else {
            "localhost"
        };

        let connecting = ep_ref
            .connect(remote, sni_host)
            .map_err(|e| format!("QUIC connect init error: {}", e))?;

        let conn = tokio::time::timeout(self.quic_timeout, connecting)
            .await
            .map_err(|_| {
                format!(
                    "QUIC UDP handshake timeout ({} ms, {})",
                    self.quic_timeout.as_millis(),
                    if enable_sni { "SNI" } else { "no-SNI" }
                )
            })?
            .map_err(|e| format!("QUIC handshake failed: {}", e))?;

        // Authenticate QUIC session on stream #0 with time-bound HMAC anti-replay token
        let token = build_auth_token(&self.secret, MODE_VEIL_QUIC)?;
        let (mut auth_send, mut auth_recv) = tokio::time::timeout(
            self.quic_timeout,
            conn.open_bi(),
        )
        .await
        .map_err(|_| "QUIC auth stream open timeout".to_string())?
        .map_err(|e| format!("QUIC auth stream open failed: {}", e))?;

        auth_send
            .write_all(&token)
            .await
            .map_err(|e| format!("QUIC auth write failed: {}", e))?;
        let _ = auth_send.finish();

        let mut ack = [0u8; 1];
        tokio::time::timeout(self.quic_timeout, auth_recv.read_exact(&mut ack))
            .await
            .map_err(|_| "QUIC auth ACK timeout".to_string())?
            .map_err(|e| format!("QUIC auth ACK read failed: {}", e))?;

        if ack[0] != STATUS_OK {
            return Err(format!("QUIC server rejected auth (status={})", ack[0]));
        }

        let label = if self.quic_obfs {
            "Veil QUIC/H3 (BBR + Obfs)"
        } else {
            "Veil QUIC/H3 (BBR)"
        };
        let rtt = t0.elapsed().as_millis().max(1) as u64;
        self.metrics.rtt_ms.store(rtt, Ordering::Relaxed);
        self.metrics.set_transport(label);
        self.metrics
            .set_status(format!("QUIC/H3 connected ({} ms)", rtt));

        let udp_flows: UdpFlowMap = Arc::new(Mutex::new(HashMap::new()));

        // Spawn QUIC RFC 9221 DATAGRAM reader loop for all UDP flows on this connection
        let dgram_conn = conn.clone();
        let dgram_flows = udp_flows.clone();
        let dgram_task = tokio::spawn(async move {
            loop {
                let pkt = match dgram_conn.read_datagram().await {
                    Ok(p) => p,
                    Err(_) => break,
                };
                if let Ok((flow_id, src_target, payload)) = decode_quic_udp_datagram(&pkt) {
                    let tx_opt = dgram_flows
                        .lock()
                        .ok()
                        .and_then(|g| g.get(&flow_id).cloned());
                    if let Some(tx) = tx_opt {
                        let _ = tx.try_send((src_target, payload));
                    }
                }
            }
        });

        // Spawn server-initiated unidirectional QUIC stream reader for oversized (> MTU)
        // return UDP packets from the remote server, keeping single-port Full Cone NAT intact.
        let uni_conn = conn.clone();
        let uni_flows = udp_flows.clone();
        let uni_task = tokio::spawn(async move {
            loop {
                let mut recv_stream = match uni_conn.accept_uni().await {
                    Ok(s) => s,
                    Err(_) => break,
                };
                let flows_c = uni_flows.clone();
                tokio::spawn(async move {
                    let Ok(Ok(Some((FRAME_DATA, open)))) =
                        tokio::time::timeout(Duration::from_secs(10), read_frame_async(&mut recv_stream)).await
                    else {
                        return;
                    };
                    if open.len() < 2 || open[0] != VEIL_PROTO_VERSION || open[1] != CMD_UDP_RELAY {
                        return;
                    }
                    while let Ok(Some((flags, data))) = read_frame_async(&mut recv_stream).await {
                        if flags == FRAME_UDP && data.len() >= 6 {
                            let flow_id = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
                            if let Ok((src_target, udp_data)) = decode_udp_frame_payload(&data[4..]) {
                                let tx_opt = flows_c
                                    .lock()
                                    .ok()
                                    .and_then(|g| g.get(&flow_id).cloned());
                                if let Some(tx) = tx_opt {
                                    let _ = tx.try_send((src_target, udp_data));
                                }
                            }
                        } else if flags == FRAME_CLOSE {
                            break;
                        }
                    }
                });
            }
        });

        push_log(
            &self.logs,
            format!(
                "[Veil] QUIC/H3 (BBR, {}) session ready to {} (RTT {} ms, dgram_max={:?})",
                if enable_sni { "SNI" } else { "no-SNI" },
                remote,
                rtt,
                conn.max_datagram_size()
            ),
        );

        let endpoint = ep_guard.0.take().unwrap();
        Ok(Arc::new(ActiveQuicSession {
            conn,
            endpoint,
            udp_flows,
            dgram_task,
            uni_task,
        }))
    }

    async fn dial_quic(&self) -> Result<Arc<ActiveQuicSession>, String> {
        let remote = self.resolve_server_socket().await?;
        let cur = if self.cert_sha256.as_deref().map(str::trim).filter(|s| !s.is_empty()).is_none() {
            QUIC_SNI_ENABLED
        } else {
            self.quic_sni_mode.load(Ordering::Relaxed)
        };
        if cur == QUIC_SNI_AUTO {
            let fut_no_sni = self.dial_quic_single(remote, false);
            let fut_with_sni = self.dial_quic_single(remote, true);
            tokio::pin!(fut_no_sni);
            tokio::pin!(fut_with_sni);

            let res: Result<(Arc<ActiveQuicSession>, u8), String> = tokio::select! {
                r_no = &mut fut_no_sni => {
                    match r_no {
                        Ok(s) => Ok((s, QUIC_SNI_DISABLED)),
                        Err(e_no) => match fut_with_sni.await {
                            Ok(s) => Ok((s, QUIC_SNI_ENABLED)),
                            Err(e_sni) => Err(format!("{} | {}", e_no, e_sni)),
                        },
                    }
                }
                r_sni = &mut fut_with_sni => {
                    match r_sni {
                        Ok(s) => Ok((s, QUIC_SNI_ENABLED)),
                        Err(e_sni) => match fut_no_sni.await {
                            Ok(s) => Ok((s, QUIC_SNI_DISABLED)),
                            Err(e_no) => Err(format!("{} | {}", e_sni, e_no)),
                        },
                    }
                }
            };

            return match res {
                Ok((sess, chosen)) => {
                    let _ = self.quic_sni_mode.compare_exchange(
                        QUIC_SNI_AUTO,
                        chosen,
                        Ordering::SeqCst,
                        Ordering::SeqCst,
                    );
                    Ok(sess)
                }
                Err(e) => Err(e),
            };
        }

        let enable_sni = cur == QUIC_SNI_ENABLED;
        match self.dial_quic_single(remote, enable_sni).await {
            Ok(s) => Ok(s),
            Err(e) => {
                if self.cert_sha256.as_deref().map(str::trim).filter(|s| !s.is_empty()).is_some() {
                    self.quic_sni_mode.store(QUIC_SNI_AUTO, Ordering::SeqCst);
                }
                Err(e)
            }
        }
    }

    fn current_recovery_interval_ms(&self) -> u64 {
        let mult = self.recovery_backoff_mult.load(Ordering::Relaxed).clamp(1, 4) as u64;
        (self.recovery_interval.as_millis() as u64)
            .saturating_mul(mult)
            .min(180_000)
    }

    fn is_in_fallback_cooldown(&self) -> bool {
        if self.in_fallback.load(Ordering::Relaxed) && self.auto_fallback {
            let elapsed_ms = self
                .elapsed_ms()
                .saturating_sub(self.last_fallback_at_ms.load(Ordering::Relaxed));
            if elapsed_ms < self.current_recovery_interval_ms() {
                return true;
            }
        }
        false
    }

    /// Non-blocking check for an already connected, healthy QUIC session.
    fn try_get_active_quic_session(&self) -> Option<Arc<ActiveQuicSession>> {
        if self.stop_flag.load(Ordering::Relaxed) {
            return None;
        }
        let guard = self.quic_session.try_lock().ok()?;
        let existing = guard.as_ref()?;
        if existing.conn.close_reason().is_none() {
            Some(existing.clone())
        } else {
            None
        }
    }

    fn record_fallback_switch(&self, reason: &str) {
        let first_switch = !self.in_fallback.swap(true, Ordering::Relaxed);
        self.last_fallback_at_ms
            .store(self.elapsed_ms(), Ordering::Relaxed);
        if first_switch {
            self.metrics.fallback_count.fetch_add(1, Ordering::Relaxed);
            self.metrics.set_transport("Veil Stealth Fallback (TLS/H2)");
            self.metrics.set_status(format!(
                "UDP unavailable -> Stealth TLS/H2 fallback ({})",
                reason
            ));
            push_log(
                &self.logs,
                format!(
                    "[Veil] QUIC unavailable ({}) -> auto-switching to Stealth TLS/H2 fallback",
                    reason
                ),
            );
        }
    }

    /// Silent background QUIC probe called while in fallback mode so active H2 streams
    /// are never blocked waiting on UDP recovery.
    async fn try_background_quic_recovery(&self) {
        if self.stop_flag.load(Ordering::Relaxed) || !self.auto_fallback {
            return;
        }
        if !self.in_fallback.load(Ordering::Relaxed) {
            return;
        }
        // Never overwrite an already-healthy active QUIC session (prevents killing live streams)
        if self.try_get_active_quic_session().is_some() {
            self.in_fallback.store(false, Ordering::Relaxed);
            return;
        }
        if self.is_in_fallback_cooldown() {
            return;
        }
        // Try dialing QUIC without holding `quic_session` lock during the network handshake
        match self.dial_quic().await {
            Ok(session) => {
                if self.stop_flag.load(Ordering::Relaxed) {
                    return;
                }
                let mut guard = self.quic_session.lock().await;
                if self.stop_flag.load(Ordering::Relaxed)
                    || guard.as_ref().is_some_and(|s| s.conn.close_reason().is_none())
                {
                    return;
                }
                *guard = Some(session);
                self.recovery_backoff_mult.store(1, Ordering::Relaxed);
                if self.in_fallback.swap(false, Ordering::Relaxed) {
                    push_log(
                        &self.logs,
                        "[Veil] Фоновое восстановление UDP -> плавный возврат на QUIC/H3 (BBR)"
                            .to_string(),
                    );
                }
            }
            Err(_) => {
                self.last_fallback_at_ms
                    .store(self.elapsed_ms(), Ordering::Relaxed);
                let prev = self.recovery_backoff_mult.load(Ordering::Relaxed);
                let next = (prev.saturating_mul(2)).clamp(1, 4);
                self.recovery_backoff_mult.store(next, Ordering::Relaxed);
            }
        }
    }

    async fn get_quic_session(&self) -> Result<Arc<ActiveQuicSession>, String> {
        if self.stop_flag.load(Ordering::Relaxed) {
            return Err("Veil tunnel stopped".to_string());
        }
        // Fast-path check before acquiring lock
        if self.is_in_fallback_cooldown() {
            return Err("QUIC in fallback cooldown".to_string());
        }

        let mut guard = self.quic_session.lock().await;
        if self.stop_flag.load(Ordering::Relaxed) {
            *guard = None;
            return Err("Veil tunnel stopped".to_string());
        }
        // Re-check cooldown after acquiring lock to prevent serial dial storms
        if self.is_in_fallback_cooldown() {
            return Err("QUIC in fallback cooldown".to_string());
        }
        if let Some(existing) = guard.as_ref() {
            if existing.conn.close_reason().is_none() {
                return Ok(existing.clone());
            }
            *guard = None;
        }

        match self.dial_quic().await {
            Ok(session) => {
                if self.stop_flag.load(Ordering::Relaxed) {
                    return Err("Veil tunnel stopped".to_string());
                }
                self.recovery_backoff_mult.store(1, Ordering::Relaxed);
                if self.in_fallback.swap(false, Ordering::Relaxed) {
                    push_log(
                        &self.logs,
                        "[Veil] UDP recovered -> upgraded back to QUIC/H3 (BBR)".to_string(),
                    );
                }
                *guard = Some(session.clone());
                Ok(session)
            }
            Err(e) => {
                if self.auto_fallback {
                    self.record_fallback_switch(&e);
                }
                Err(e)
            }
        }
    }

    async fn invalidate_quic_session(&self, failed: &Arc<ActiveQuicSession>) {
        failed.conn.close(0u32.into(), b"stale_transport");
        let mut guard = self.quic_session.lock().await;
        if let Some(cur) = guard.as_ref() {
            if Arc::ptr_eq(cur, failed) || cur.conn.close_reason().is_some() {
                *guard = None;
            }
        }
    }

    async fn open_quic_tcp_stream(
        &self,
        session: &Arc<ActiveQuicSession>,
        target: &TargetAddr,
    ) -> Result<tokio::io::DuplexStream, QuicStreamOpenError> {
        let (mut q_send, mut q_recv) = tokio::time::timeout(
            Duration::from_millis(2500),
            session.conn.open_bi(),
        )
        .await
        .map_err(|_| QuicStreamOpenError::Transport("QUIC open_bi timeout".to_string()))?
        .map_err(|e| QuicStreamOpenError::Transport(format!("QUIC open_bi failed: {}", e)))?;

        // Send framed open header
        let mut init_payload = Vec::with_capacity(64);
        init_payload.push(VEIL_PROTO_VERSION);
        init_payload.push(CMD_TCP_CONNECT);
        target.encode(&mut init_payload);

        let mut padder = SmartPadder::new(self.padding);
        tokio::time::timeout(
            Duration::from_millis(2500),
            write_framed_async(&mut q_send, &mut padder, FRAME_DATA, &init_payload),
        )
        .await
        .map_err(|_| QuicStreamOpenError::Transport("QUIC write target timeout".to_string()))?
        .map_err(|e| QuicStreamOpenError::Transport(format!("QUIC write target failed: {}", e)))?;

        // Must exceed server connect_target_tcp timeout (7s) so slow targets return STATUS_ERR
        // instead of tearing down a healthy QUIC session with active game/browser streams.
        let ack_frame = tokio::time::timeout(Duration::from_secs(12), read_frame_async(&mut q_recv))
            .await
            .map_err(|_| {
                if session.conn.close_reason().is_none() {
                    QuicStreamOpenError::TargetRejected(
                        "Remote target connect timed out (QUIC session healthy)".to_string(),
                    )
                } else {
                    QuicStreamOpenError::Transport("QUIC stream status ACK timeout".to_string())
                }
            })?
            .map_err(|e| QuicStreamOpenError::Transport(format!("QUIC stream status read failed: {}", e)))?;

        match ack_frame {
            Some((FRAME_DATA, payload)) if !payload.is_empty() && payload[0] == STATUS_OK => {}
            Some((FRAME_DATA, payload)) => {
                // Server explicitly rejected the target (e.g. block-ru policy or target refused).
                // QUIC transport itself is healthy — do NOT trigger Stealth H2 fallback.
                return Err(QuicStreamOpenError::TargetRejected(format!(
                    "Veil server rejected target (status={:?})",
                    payload.first()
                )));
            }
            _ => {
                return Err(QuicStreamOpenError::Transport(
                    "Veil QUIC stream closed before status ACK".to_string(),
                ));
            }
        }

        let (client_side, server_side) = tokio::io::duplex(512 * 1024);
        let (mut local_r, mut local_w) = tokio::io::split(server_side);
        let up_err = Arc::new(tokio::sync::Notify::new());
        let up_err_up = up_err.clone();

        let up_task = tokio::spawn(async move {
            let mut buf = vec![0u8; 32768];
            loop {
                match local_r.read(&mut buf).await {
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

        tokio::spawn(async move {
            loop {
                let frame_res = tokio::select! {
                    biased;
                    _ = up_err.notified() => break,
                    r = read_frame_async(&mut q_recv) => r,
                };
                match frame_res {
                    Ok(Some((FRAME_DATA, payload))) => {
                        if !payload.is_empty() && local_w.write_all(&payload).await.is_err() {
                            break;
                        }
                    }
                    Ok(Some((FRAME_CLOSE, _))) | Ok(None) => break,
                    Ok(Some((FRAME_KEEPALIVE, _))) | Ok(Some((_, _))) => {}
                    Err(_) => break,
                }
            }
            let _ = local_w.shutdown().await;
            up_task.abort();
        });

        Ok(client_side)
    }

    async fn open_quic_udp_relay(
        &self,
        session: &Arc<ActiveQuicSession>,
    ) -> Result<UdpTunnelRelay, String> {
        if session.conn.max_datagram_size().is_none() {
            return Err("QUIC peer disabled RFC 9221 datagrams".to_string());
        }
        let flow_id = self.next_udp_flow_id.fetch_add(1, Ordering::Relaxed);
        let (tx_in, mut rx_in) = mpsc::channel::<(TargetAddr, Bytes)>(256);
        let (tx_out, rx_out) = mpsc::channel::<(TargetAddr, Bytes)>(256);

        if let Ok(mut g) = session.udp_flows.lock() {
            g.insert(flow_id, tx_out.clone());
        }

        let conn = session.conn.clone();
        let flows = session.udp_flows.clone();
        let logs = self.logs.clone();
        let padding_enabled = self.padding;
        tokio::spawn(async move {
            let mut stream_tx: Option<mpsc::Sender<(TargetAddr, Bytes)>> = None;
            let mut stream_tasks: Option<(tokio::task::JoinHandle<()>, tokio::task::JoinHandle<()>)> = None;
            while let Some((target, payload)) = rx_in.recv().await {
                let dgram = encode_quic_udp_datagram(flow_id, &target, &payload);
                if let Some(max_sz) = conn.max_datagram_size() {
                    if dgram.len() > max_sz {
                        // Oversized UDP packet (> path MTU): transparently relay over a QUIC bi-stream
                        // on the exact same QUIC BBR connection instead of dropping game/DNSSEC/VoIP packets!
                        if stream_tx.is_none() {
                            if let Ok((mut qs, mut qr)) =
                                tokio::time::timeout(Duration::from_secs(5), conn.open_bi()).await
                                    .unwrap_or_else(|_| Err(quinn::ConnectionError::TimedOut))
                            {
                                let mut padder = SmartPadder::new(padding_enabled);
                                // Include flow_id (4B BE) so server reuses the EXACT SAME UDP socket/port
                                // as QUIC DATAGRAM packets for this flow (preserves single-port Full Cone NAT
                                // for games/anti-cheats like DayZ & BattlEye when packets exceed QUIC MTU).
                                let fid_be = flow_id.to_be_bytes();
                                let init = [
                                    VEIL_PROTO_VERSION,
                                    CMD_UDP_RELAY,
                                    fid_be[0],
                                    fid_be[1],
                                    fid_be[2],
                                    fid_be[3],
                                ];
                                let ok_open = write_framed_async(&mut qs, &mut padder, FRAME_DATA, &init)
                                    .await
                                    .is_ok()
                                    && matches!(
                                        tokio::time::timeout(Duration::from_secs(5), read_frame_async(&mut qr)).await,
                                        Ok(Ok(Some((FRAME_DATA, p)))) if p.first() == Some(&STATUS_OK)
                                    );
                                if ok_open {
                                    let (ov_tx, mut ov_rx) = mpsc::channel::<(TargetAddr, Bytes)>(128);
                                    let ret_tx = tx_out.clone();
                                    let rx_task = tokio::spawn(async move {
                                        while let Ok(Some((flags, data))) = read_frame_async(&mut qr).await {
                                            if flags == FRAME_UDP {
                                                if let Ok((src, udp_data)) = decode_udp_frame_payload(&data) {
                                                    if ret_tx.send((src, udp_data)).await.is_err() {
                                                        break;
                                                    }
                                                }
                                            } else if flags == FRAME_CLOSE {
                                                break;
                                            }
                                        }
                                    });
                                    let tx_task = tokio::spawn(async move {
                                        while let Some((t, p)) = ov_rx.recv().await {
                                            let enc = encode_udp_frame_payload(&t, &p);
                                            if enc.len() > crate::veil_core::MAX_FRAME_PAYLOAD {
                                                continue;
                                            }
                                            if write_framed_async(&mut qs, &mut padder, FRAME_UDP, &enc)
                                                .await
                                                .is_err()
                                            {
                                                break;
                                            }
                                        }
                                        let _ = write_framed_async(&mut qs, &mut padder, FRAME_CLOSE, &[]).await;
                                        let _ = qs.finish();
                                    });
                                    stream_tx = Some(ov_tx);
                                    stream_tasks = Some((tx_task, rx_task));
                                    push_log(
                                        &logs,
                                        format!(
                                            "[Veil] UDP > MTU ({}B > {}B) -> авто-релей через QUIC stream",
                                            dgram.len(),
                                            max_sz
                                        ),
                                    );
                                }
                            }
                        }
                        if let Some(ref ov_tx) = stream_tx {
                            if matches!(
                                ov_tx.try_send((target, payload)),
                                Err(mpsc::error::TrySendError::Closed(_))
                            ) {
                                stream_tx = None;
                                if let Some((t, r)) = stream_tasks.take() {
                                    t.abort();
                                    r.abort();
                                }
                            }
                        }
                        continue;
                    }
                    if conn.send_datagram(dgram).is_err() {
                        break;
                    }
                } else {
                    break;
                }
            }
            if let Some((t, r)) = stream_tasks {
                t.abort();
                r.abort();
            }
            if let Ok(mut g) = flows.lock() {
                g.remove(&flow_id);
            }
        });

        Ok(UdpTunnelRelay {
            tx: tx_in,
            rx: rx_out,
        })
    }
}

enum QuicStreamOpenError {
    TargetRejected(String),
    Transport(String),
}

impl VeilTransport for VeilHybridTransport {
    fn open_tcp(
        &self,
        target: TargetAddr,
    ) -> Pin<Box<dyn Future<Output = Result<tokio::io::DuplexStream, String>> + Send + '_>> {
        Box::pin(async move {
            // Fast path 1: existing healthy QUIC session -> zero-delay QUIC stream
            if let Some(session) = self.try_get_active_quic_session() {
                match self.open_quic_tcp_stream(&session, &target).await {
                    Ok(stream) => return Ok(stream),
                    Err(QuicStreamOpenError::TargetRejected(e)) => return Err(e),
                    Err(QuicStreamOpenError::Transport(e)) if self.auto_fallback => {
                        // Immediately evict the stalled/half-open QUIC session and switch to Stealth H2
                        // so subsequent TLS handshakes (e.g. BattlEye) never stall for 10s on the dead socket.
                        self.invalidate_quic_session(&session).await;
                        self.record_fallback_switch(&e);
                        push_log(
                            &self.logs,
                            format!("[Veil] QUIC stream error ({}) -> reset session & Stealth H2 fallback", e),
                        );
                        return self.h2_fallback.open_tcp_stream(target).await;
                    }
                    Err(QuicStreamOpenError::Transport(e)) => {
                        self.invalidate_quic_session(&session).await;
                        return Err(e);
                    }
                }
            }

            // Fast path 2: currently in fallback cooldown -> zero-delay Stealth H2 stream
            if self.is_in_fallback_cooldown() {
                return self.h2_fallback.open_tcp_stream(target).await;
            }

            // Happy Eyeballs staggered race (RFC 8305): give QUIC session establishment a 300ms head start,
            // then race Stealth TLS/H2 in parallel. Only `get_quic_session()` is raced (not target dial)
            // so we never issue duplicate TCP connects to non-idempotent remote endpoints.
            if self.auto_fallback {
                let quic_sess_fut = self.get_quic_session();
                tokio::pin!(quic_sess_fut);

                let head_start = Duration::from_millis(300).min(self.quic_timeout / 2);
                match tokio::time::timeout(head_start, &mut quic_sess_fut).await {
                    Ok(Ok(sess)) => match self.open_quic_tcp_stream(&sess, &target).await {
                        Ok(stream) => return Ok(stream),
                        Err(QuicStreamOpenError::TargetRejected(e)) => return Err(e),
                        Err(QuicStreamOpenError::Transport(e)) => {
                            self.invalidate_quic_session(&sess).await;
                            self.record_fallback_switch(&e);
                            return self.h2_fallback.open_tcp_stream(target).await;
                        }
                    },
                    Ok(Err(_)) => {
                        return self.h2_fallback.open_tcp_stream(target).await;
                    }
                    Err(_) => {
                        // QUIC session hasn't connected within 300ms -> launch Stealth H2 in parallel!
                        let h2_fut = self.h2_fallback.open_tcp_stream(target.clone());
                        tokio::pin!(h2_fut);
                        return tokio::select! {
                            q_res = &mut quic_sess_fut => match q_res {
                                Ok(sess) => match self.open_quic_tcp_stream(&sess, &target).await {
                                    Ok(s) => Ok(s),
                                    Err(QuicStreamOpenError::TargetRejected(e)) => Err(e),
                                    Err(QuicStreamOpenError::Transport(e)) => {
                                        self.invalidate_quic_session(&sess).await;
                                        self.record_fallback_switch(&e);
                                        h2_fut.await
                                    }
                                },
                                Err(_) => h2_fut.await,
                            },
                            h_res = &mut h2_fut => match h_res {
                                Ok(s) => {
                                    if self.try_get_active_quic_session().is_none() {
                                        self.record_fallback_switch("Happy Eyeballs H2 won race");
                                    }
                                    Ok(s)
                                }
                                Err(h_err) => match quic_sess_fut.await {
                                    Ok(sess) => match self.open_quic_tcp_stream(&sess, &target).await {
                                        Ok(s) => Ok(s),
                                        Err(QuicStreamOpenError::TargetRejected(e)) => Err(e),
                                        Err(QuicStreamOpenError::Transport(_)) => Err(h_err),
                                    },
                                    Err(_) => Err(h_err),
                                },
                            },
                        };
                    }
                }
            }

            match self.get_quic_session().await {
                Ok(session) => match self.open_quic_tcp_stream(&session, &target).await {
                    Ok(stream) => Ok(stream),
                    Err(QuicStreamOpenError::TargetRejected(e))
                    | Err(QuicStreamOpenError::Transport(e)) => Err(e),
                },
                Err(e) => Err(e),
            }
        })
    }

    fn open_udp(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<UdpTunnelRelay, String>> + Send + '_>> {
        Box::pin(async move {
            match self.get_quic_session().await {
                Ok(session) => match self.open_quic_udp_relay(&session).await {
                    Ok(relay) => return Ok(relay),
                    Err(e) if self.auto_fallback => {
                        self.invalidate_quic_session(&session).await;
                        self.record_fallback_switch(&e);
                        push_log(
                            &self.logs,
                            format!("[Veil] QUIC UDP error ({}) -> reset session & Stealth H2 UDP fallback", e),
                        );
                    }
                    Err(e) => {
                        self.invalidate_quic_session(&session).await;
                        return Err(e);
                    }
                },
                Err(e) if !self.auto_fallback => return Err(e),
                Err(_) => {}
            }
            self.h2_fallback.open_udp_relay().await
        })
    }
}

/// Starts a Veil Hybrid Client Tunnel (QUIC/H3 BBR primary + auto Stealth TLS/H2 fallback)
/// with local SOCKS5 gateway.
pub fn start_veil_client_tunnel(
    cfg: VeilConfig,
    logs: Arc<Mutex<VecDeque<String>>>,
) -> Result<VeilTunnelHandle, String> {
    let secret = decode_veil_secret(&cfg.secret)?;
    let stop_flag = Arc::new(AtomicBool::new(false));
    let metrics = VeilMetrics::new("veil", "Veil QUIC/H3 (BBR)");

    let h2_fallback = Arc::new(H2StealthClient::new(
        &cfg.server_host,
        cfg.server_port,
        &cfg.sni,
        secret,
        cfg.cert_sha256.as_deref(),
        MODE_VEIL_STEALTH_H2,
        cfg.padding,
        cfg.tls_fragment,
        false,
        16,
        None,
        3,
        metrics.clone(),
        logs.clone(),
    )?);

    let initial_sni_mode = if cfg
        .cert_sha256
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_none()
    {
        QUIC_SNI_ENABLED
    } else {
        QUIC_SNI_AUTO
    };
    let transport = Arc::new(VeilHybridTransport {
        server_host: cfg.server_host.trim().to_string(),
        server_port: cfg.server_port,
        sni: cfg.sni.trim().to_string(),
        secret,
        cert_sha256: cfg.cert_sha256.clone(),
        padding: cfg.padding,
        quic_obfs: cfg.quic_obfs,
        auto_fallback: cfg.auto_fallback,
        quic_timeout: Duration::from_millis(cfg.quic_timeout_ms.clamp(400, 10_000)),
        recovery_interval: Duration::from_secs(cfg.fallback_recovery_secs.max(5)),
        started_at: Instant::now(),
        stop_flag: stop_flag.clone(),
        quic_session: AsyncMutex::new(None),
        quic_sni_mode: AtomicU8::new(initial_sni_mode),
        in_fallback: AtomicBool::new(false),
        last_fallback_at_ms: AtomicU64::new(0),
        recovery_backoff_mult: AtomicU32::new(1),
        next_udp_flow_id: AtomicU32::new(1),
        h2_fallback,
        metrics: metrics.clone(),
        logs: logs.clone(),
    });

    // Eagerly warm up QUIC (or trigger immediate Stealth H2 fallback) in background
    let warm_t = transport.clone();
    let warm_stop = stop_flag.clone();
    let warm_handle = tokio::spawn(async move {
        if warm_stop.load(Ordering::Relaxed) {
            return;
        }
        if warm_t.get_quic_session().await.is_err()
            && warm_t.auto_fallback
            && !warm_stop.load(Ordering::Relaxed)
        {
            match warm_t.h2_fallback.probe_connectivity().await {
                Ok(rtt) => {
                    warm_t
                        .metrics
                        .set_status(format!("Stealth TLS/H2 active ({} ms)", rtt));
                    push_log(
                        &warm_t.logs,
                        format!("[Veil] Stealth TLS/H2 fallback connected (RTT {} ms)", rtt),
                    );
                }
                Err(e) => {
                    warm_t.metrics.set_status(format!("Fallback dial error: {}", e));
                    push_log(
                        &warm_t.logs,
                        format!("[Veil] Stealth TLS/H2 fallback warning: {}", e),
                    );
                }
            }
        }
    });

    // Silent background QUIC recovery watcher: probes UDP while in H2 fallback
    // without blocking active user traffic, and cleans up on shutdown.
    let stop_watch = stop_flag.clone();
    let close_t = transport.clone();
    tokio::spawn(async move {
        let mut ticks: u32 = 0;
        while !stop_watch.load(Ordering::Relaxed) {
            tokio::time::sleep(Duration::from_millis(250)).await;
            ticks = ticks.wrapping_add(1);
            if ticks.is_multiple_of(8) {
                close_t.try_background_quic_recovery().await;
            }
        }
        warm_handle.abort();
        let mut g = close_t.quic_session.lock().await;
        *g = None;
    });

    let dyn_transport: Arc<dyn VeilTransport> = transport;
    let local_socks_port =
        spawn_local_socks5_gateway(dyn_transport, stop_flag.clone(), metrics.clone(), logs)?;

    Ok(VeilTunnelHandle {
        local_socks_port,
        stop_flag,
        metrics,
    })
}
