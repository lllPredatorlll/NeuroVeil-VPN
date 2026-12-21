use crate::obscure::H2StealthClient;
use crate::veil_core::{
    build_auth_token, build_client_tls_config_with_sni, decode_quic_udp_datagram,
    decode_veil_secret, encode_quic_udp_datagram, push_log, read_frame_async,
    spawn_local_socks5_gateway, write_framed_async, SmartPadder, TargetAddr, UdpTunnelRelay,
    VeilMetrics, VeilTelemetry, VeilTransport, CMD_TCP_CONNECT, FRAME_CLOSE, FRAME_DATA,
    FRAME_KEEPALIVE, MODE_VEIL_QUIC, MODE_VEIL_STEALTH_H2, STATUS_OK, VEIL_PROTO_VERSION,
};
use bytes::Bytes;
use quinn::crypto::rustls::QuicClientConfig;
use quinn::{ClientConfig as QuinnClientConfig, Connection, Endpoint, TransportConfig};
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

    pub fn is_stopped(&self) -> bool {
        self.stop_flag.load(Ordering::SeqCst)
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
}

impl Drop for ActiveQuicSession {
    fn drop(&mut self) {
        self.dgram_task.abort();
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
    auto_fallback: bool,
    quic_timeout: Duration,
    recovery_interval: Duration,
    started_at: Instant,
    stop_flag: Arc<AtomicBool>,
    quic_session: AsyncMutex<Option<Arc<ActiveQuicSession>>>,
    quic_sni_mode: AtomicU8,
    in_fallback: AtomicBool,
    last_fallback_at_ms: AtomicU64,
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

        let mut transport = TransportConfig::default();
        transport.congestion_controller_factory(Arc::new(quinn::congestion::BbrConfig::default()));
        transport.datagram_receive_buffer_size(Some(2 * 1024 * 1024));
        transport.datagram_send_buffer_size(2 * 1024 * 1024);
        transport.stream_receive_window((4 * 1024 * 1024u32).into());
        transport.receive_window((16 * 1024 * 1024u32).into());
        transport.send_window(8 * 1024 * 1024);
        transport.keep_alive_interval(Some(Duration::from_secs(12)));
        transport.max_concurrent_bidi_streams(256u32.into());
        transport.max_concurrent_uni_streams(64u32.into());
        if let Ok(idle) = Duration::from_secs(45).try_into() {
            transport.max_idle_timeout(Some(idle));
        }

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

        let mut endpoint = Endpoint::client(bind_addr)
            .map_err(|e| format!("QUIC client bind error: {}", e))?;
        endpoint.set_default_client_config(self.build_quinn_client_config(enable_sni)?);

        let sni_host = if !enable_sni {
            "localhost"
        } else if !self.sni.trim().is_empty() {
            self.sni.trim()
        } else {
            "localhost"
        };

        let connecting = endpoint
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

        let rtt = t0.elapsed().as_millis().max(1) as u64;
        self.metrics.rtt_ms.store(rtt, Ordering::Relaxed);
        self.metrics.set_transport("Veil QUIC/H3 (BBR)");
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

        Ok(Arc::new(ActiveQuicSession {
            conn,
            endpoint,
            udp_flows,
            dgram_task,
        }))
    }

    async fn dial_quic(&self) -> Result<Arc<ActiveQuicSession>, String> {
        let remote = self.resolve_server_socket().await?;
        let cur = self.quic_sni_mode.load(Ordering::Relaxed);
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
                self.quic_sni_mode.store(QUIC_SNI_AUTO, Ordering::SeqCst);
                Err(e)
            }
        }
    }

    fn is_in_fallback_cooldown(&self) -> bool {
        if self.in_fallback.load(Ordering::Relaxed) && self.auto_fallback {
            let elapsed_ms = self
                .elapsed_ms()
                .saturating_sub(self.last_fallback_at_ms.load(Ordering::Relaxed));
            if elapsed_ms < self.recovery_interval.as_millis() as u64 {
                return true;
            }
        }
        false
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
                    let first_switch = !self.in_fallback.swap(true, Ordering::Relaxed);
                    self.last_fallback_at_ms
                        .store(self.elapsed_ms(), Ordering::Relaxed);
                    if first_switch {
                        self.metrics.fallback_count.fetch_add(1, Ordering::Relaxed);
                        self.metrics.set_transport("Veil Stealth Fallback (TLS/H2)");
                        self.metrics.set_status(format!(
                            "UDP unavailable -> Stealth TLS/H2 fallback ({})",
                            e
                        ));
                        push_log(
                            &self.logs,
                            format!(
                                "[Veil] QUIC unavailable ({}) -> auto-switching to Stealth TLS/H2 fallback",
                                e
                            ),
                        );
                    }
                }
                Err(e)
            }
        }
    }

    async fn open_quic_tcp_stream(
        &self,
        session: &Arc<ActiveQuicSession>,
        target: &TargetAddr,
    ) -> Result<tokio::io::DuplexStream, QuicStreamOpenError> {
        let (mut q_send, mut q_recv) = tokio::time::timeout(
            Duration::from_secs(5),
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
        write_framed_async(&mut q_send, &mut padder, FRAME_DATA, &init_payload)
            .await
            .map_err(|e| QuicStreamOpenError::Transport(format!("QUIC write target failed: {}", e)))?;

        let ack_frame = tokio::time::timeout(Duration::from_secs(10), read_frame_async(&mut q_recv))
            .await
            .map_err(|_| QuicStreamOpenError::Transport("QUIC stream status ACK timeout".to_string()))?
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
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });

        tokio::spawn(async move {
            loop {
                match read_frame_async(&mut q_recv).await {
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
            g.insert(flow_id, tx_out);
        }

        let conn = session.conn.clone();
        let flows = session.udp_flows.clone();
        let logs = self.logs.clone();
        tokio::spawn(async move {
            let mut warned_too_large = false;
            while let Some((target, payload)) = rx_in.recv().await {
                let dgram = encode_quic_udp_datagram(flow_id, &target, &payload);
                if let Some(max_sz) = conn.max_datagram_size() {
                    if dgram.len() > max_sz {
                        if !warned_too_large {
                            warned_too_large = true;
                            push_log(
                                &logs,
                                format!(
                                    "[Veil] UDP datagram dropped: {}B > QUIC max_datagram_size {}B",
                                    dgram.len(),
                                    max_sz
                                ),
                            );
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
            match self.get_quic_session().await {
                Ok(session) => match self.open_quic_tcp_stream(&session, &target).await {
                    Ok(stream) => return Ok(stream),
                    Err(QuicStreamOpenError::TargetRejected(e)) => return Err(e),
                    Err(QuicStreamOpenError::Transport(e)) if self.auto_fallback => {
                        push_log(
                            &self.logs,
                            format!("[Veil] QUIC stream error ({}) -> using Stealth H2 fallback", e),
                        );
                    }
                    Err(QuicStreamOpenError::Transport(e)) => return Err(e),
                },
                Err(e) if !self.auto_fallback => return Err(e),
                Err(_) => {}
            }
            self.h2_fallback.open_tcp_stream(target).await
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
                        push_log(
                            &self.logs,
                            format!("[Veil] QUIC UDP error ({}) -> using Stealth H2 UDP fallback", e),
                        );
                    }
                    Err(e) => return Err(e),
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
        false,
        16,
        None,
        3,
        metrics.clone(),
        logs.clone(),
    )?);

    let transport = Arc::new(VeilHybridTransport {
        server_host: cfg.server_host.trim().to_string(),
        server_port: cfg.server_port,
        sni: cfg.sni.trim().to_string(),
        secret,
        cert_sha256: cfg.cert_sha256.clone(),
        padding: cfg.padding,
        auto_fallback: cfg.auto_fallback,
        quic_timeout: Duration::from_millis(cfg.quic_timeout_ms.clamp(400, 10_000)),
        recovery_interval: Duration::from_secs(cfg.fallback_recovery_secs.max(5)),
        started_at: Instant::now(),
        stop_flag: stop_flag.clone(),
        quic_session: AsyncMutex::new(None),
        quic_sni_mode: AtomicU8::new(QUIC_SNI_AUTO),
        in_fallback: AtomicBool::new(false),
        last_fallback_at_ms: AtomicU64::new(0),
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

    // Shutdown watcher: closes active QUIC endpoint & aborts warm-up when stop_flag is set
    let stop_watch = stop_flag.clone();
    let close_t = transport.clone();
    tokio::spawn(async move {
        while !stop_watch.load(Ordering::Relaxed) {
            tokio::time::sleep(Duration::from_millis(250)).await;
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
