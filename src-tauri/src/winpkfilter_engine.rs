//! Native Rust transparent per-app TCP/UDP proxy engine on top of WinpkFilter (`\\.\NDISRD`).
//!
//! Architecture (zero external binaries like `ProxiFyre.exe`):
//! - Captures outbound packets ONLY (`MSTCP_FLAG_SENT_TUNNEL`), so 100% of inbound download
//!   traffic for non-tunneled apps stays strictly in the Windows kernel at full wire speed.
//! - Non-matching apps, LAN traffic (`bypass_lan`), broadcast/multicast, DHCP, ARP, ICMP,
//!   and IPv6 pass straight through untouched (`send_to_adapter`).
//! - Matching IPv4 TCP connections are hairpinned via `send_to_mstcp` to an ephemeral local
//!   `TcpListener` and forwarded over SOCKS5 `CONNECT` to `127.0.0.1:<socks_port>` (`sing-box`).
//! - Matching IPv4 UDP flows are forwarded over SOCKS5 `UDP ASSOCIATE` to `sing-box`, with
//!   reply datagrams synthesized into valid Ethernet+IPv4+UDP frames and injected via `send_to_mstcp`.

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::winpkfilter_drv::MAX_ETHER_FRAME;

const ETH_HEADER_LEN: usize = 14;
const ETH_TYPE_IPV4: u16 = 0x0800;
const IP_PROTO_TCP: u8 = 6;
const IP_PROTO_UDP: u8 = 17;
const NAT_PORT_START: u16 = 49152;
const NAT_PORT_END: u16 = 65000;

/// RFC 1071 Internet checksum over a byte slice.
pub fn internet_checksum(data: &[u8]) -> u16 {
    let mut sum: u32 = 0;
    let mut chunks = data.chunks_exact(2);
    for c in &mut chunks {
        sum += u16::from_be_bytes([c[0], c[1]]) as u32;
    }
    if let Some(&rem) = chunks.remainder().first() {
        sum += (rem as u32) << 8;
    }
    while (sum >> 16) != 0 {
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    !(sum as u16)
}

pub fn ipv4_header_checksum(header: &[u8]) -> u16 {
    internet_checksum(header)
}

pub fn transport_checksum_v4(src_ip: [u8; 4], dst_ip: [u8; 4], proto: u8, segment: &[u8]) -> u16 {
    let mut sum: u32 = 0;
    sum += u16::from_be_bytes([src_ip[0], src_ip[1]]) as u32;
    sum += u16::from_be_bytes([src_ip[2], src_ip[3]]) as u32;
    sum += u16::from_be_bytes([dst_ip[0], dst_ip[1]]) as u32;
    sum += u16::from_be_bytes([dst_ip[2], dst_ip[3]]) as u32;
    sum += proto as u32;
    sum += segment.len() as u32;

    let mut chunks = segment.chunks_exact(2);
    for c in &mut chunks {
        sum += u16::from_be_bytes([c[0], c[1]]) as u32;
    }
    if let Some(&rem) = chunks.remainder().first() {
        sum += (rem as u32) << 8;
    }
    while (sum >> 16) != 0 {
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    let res = !(sum as u16);
    if proto == IP_PROTO_UDP && res == 0 {
        0xFFFF
    } else {
        res
    }
}

pub fn is_lan_or_special_v4(ip: Ipv4Addr, bypass_lan: bool) -> bool {
    if ip.is_loopback() || ip.is_broadcast() || ip.is_multicast() || ip.is_unspecified() {
        return true;
    }
    if bypass_lan {
        let o = ip.octets();
        // RFC1918 + link-local + CGNAT
        if o[0] == 10
            || (o[0] == 172 && (16..=31).contains(&o[1]))
            || (o[0] == 192 && o[1] == 168)
            || (o[0] == 169 && o[1] == 254)
            || (o[0] == 100 && (64..=127).contains(&o[1]))
        {
            return true;
        }
    }
    false
}

#[derive(Clone, Debug)]
struct TcpNatEntry {
    app_ip: Ipv4Addr,
    app_port: u16,
    orig_dst_ip: Ipv4Addr,
    orig_dst_port: u16,
    last_seen: Instant,
}

struct NatTable {
    next_port: u16,
    by_app: HashMap<(Ipv4Addr, u16, Ipv4Addr, u16), u16>,
    by_nat: HashMap<u16, TcpNatEntry>,
    last_gc: Instant,
}

impl NatTable {
    fn new() -> Self {
        Self {
            next_port: NAT_PORT_START,
            by_app: HashMap::new(),
            by_nat: HashMap::new(),
            last_gc: Instant::now(),
        }
    }

    fn gc_if_needed(&mut self) {
        if self.last_gc.elapsed() < Duration::from_secs(30) {
            return;
        }
        self.last_gc = Instant::now();
        let cutoff = Duration::from_secs(180);
        let expired: Vec<u16> = self
            .by_nat
            .iter()
            .filter(|(_, e)| e.last_seen.elapsed() > cutoff)
            .map(|(&p, _)| p)
            .collect();
        for p in expired {
            if let Some(e) = self.by_nat.remove(&p) {
                self.by_app
                    .remove(&(e.app_ip, e.app_port, e.orig_dst_ip, e.orig_dst_port));
            }
        }
    }

    fn get_or_insert(
        &mut self,
        app_ip: Ipv4Addr,
        app_port: u16,
        orig_dst_ip: Ipv4Addr,
        orig_dst_port: u16,
    ) -> Option<u16> {
        self.gc_if_needed();
        let key = (app_ip, app_port, orig_dst_ip, orig_dst_port);
        if let Some(&nat_port) = self.by_app.get(&key) {
            if let Some(e) = self.by_nat.get_mut(&nat_port) {
                e.last_seen = Instant::now();
            }
            return Some(nat_port);
        }
        let span = (NAT_PORT_END - NAT_PORT_START) as usize;
        for _ in 0..span {
            let candidate = self.next_port;
            self.next_port = if self.next_port >= NAT_PORT_END {
                NAT_PORT_START
            } else {
                self.next_port + 1
            };
            if !self.by_nat.contains_key(&candidate) {
                self.by_app.insert(key, candidate);
                self.by_nat.insert(
                    candidate,
                    TcpNatEntry {
                        app_ip,
                        app_port,
                        orig_dst_ip,
                        orig_dst_port,
                        last_seen: Instant::now(),
                    },
                );
                return Some(candidate);
            }
        }
        None
    }

    fn lookup_by_app(
        &mut self,
        app_ip: Ipv4Addr,
        app_port: u16,
        orig_dst_ip: Ipv4Addr,
        orig_dst_port: u16,
    ) -> Option<u16> {
        let key = (app_ip, app_port, orig_dst_ip, orig_dst_port);
        let nat_port = *self.by_app.get(&key)?;
        if let Some(e) = self.by_nat.get_mut(&nat_port) {
            e.last_seen = Instant::now();
        }
        Some(nat_port)
    }

    fn lookup_by_nat(&mut self, nat_port: u16) -> Option<TcpNatEntry> {
        let e = self.by_nat.get_mut(&nat_port)?;
        e.last_seen = Instant::now();
        Some(e.clone())
    }
}

/// Swap Ethernet MACs, rewrite IPv4 src/dst & TCP/UDP src/dst, and recompute FULL IPv4 + TCP checksums.
pub fn rewrite_tcp_hairpin(
    frame: &mut [u8],
    new_src_ip: Ipv4Addr,
    new_src_port: u16,
    new_dst_ip: Ipv4Addr,
    new_dst_port: u16,
) -> bool {
    if frame.len() < ETH_HEADER_LEN + 20 {
        return false;
    }
    let ihl = ((frame[ETH_HEADER_LEN] & 0x0F) as usize) * 4;
    if ihl < 20 || frame.len() < ETH_HEADER_LEN + ihl + 20 {
        return false;
    }
    let total_len = u16::from_be_bytes([frame[ETH_HEADER_LEN + 2], frame[ETH_HEADER_LEN + 3]]) as usize;
    if total_len < ihl + 20 || ETH_HEADER_LEN + total_len > frame.len() {
        return false;
    }

    // Swap src/dst MAC addresses so MSTCP treats the frame as inbound
    for i in 0..6 {
        frame.swap(i, 6 + i);
    }

    let ip_start = ETH_HEADER_LEN;
    let src_bytes = new_src_ip.octets();
    let dst_bytes = new_dst_ip.octets();
    frame[ip_start + 12..ip_start + 16].copy_from_slice(&src_bytes);
    frame[ip_start + 16..ip_start + 20].copy_from_slice(&dst_bytes);
    frame[ip_start + 10] = 0;
    frame[ip_start + 11] = 0;
    let ip_cksum = ipv4_header_checksum(&frame[ip_start..ip_start + ihl]);
    frame[ip_start + 10..ip_start + 12].copy_from_slice(&ip_cksum.to_be_bytes());

    let tcp_start = ip_start + ihl;
    let tcp_end = ip_start + total_len;
    frame[tcp_start..tcp_start + 2].copy_from_slice(&new_src_port.to_be_bytes());
    frame[tcp_start + 2..tcp_start + 4].copy_from_slice(&new_dst_port.to_be_bytes());
    frame[tcp_start + 16] = 0;
    frame[tcp_start + 17] = 0;
    let tcp_cksum =
        transport_checksum_v4(src_bytes, dst_bytes, IP_PROTO_TCP, &frame[tcp_start..tcp_end]);
    frame[tcp_start + 16..tcp_start + 18].copy_from_slice(&tcp_cksum.to_be_bytes());

    true
}

/// Build a complete Ethernet + IPv4 + UDP reply frame (used to inject UDP replies via `send_to_mstcp`).
pub fn build_udp_reply_frame(
    src_mac: [u8; 6],
    dst_mac: [u8; 6],
    src_ip: Ipv4Addr,
    src_port: u16,
    dst_ip: Ipv4Addr,
    dst_port: u16,
    payload: &[u8],
    out: &mut [u8; MAX_ETHER_FRAME],
) -> Option<usize> {
    let udp_len = 8usize.checked_add(payload.len())?;
    let ip_len = 20usize.checked_add(udp_len)?;
    let frame_len = ETH_HEADER_LEN.checked_add(ip_len)?;
    if frame_len > MAX_ETHER_FRAME || ip_len > u16::MAX as usize || udp_len > u16::MAX as usize {
        return None;
    }

    // Ethernet header
    out[0..6].copy_from_slice(&dst_mac);
    out[6..12].copy_from_slice(&src_mac);
    out[12..14].copy_from_slice(&ETH_TYPE_IPV4.to_be_bytes());

    // IPv4 header
    let ip = ETH_HEADER_LEN;
    out[ip] = 0x45; // IPv4, IHL=5 (20 bytes)
    out[ip + 1] = 0x00;
    out[ip + 2..ip + 4].copy_from_slice(&(ip_len as u16).to_be_bytes());
    out[ip + 4..ip + 6].copy_from_slice(&0u16.to_be_bytes());
    out[ip + 6..ip + 8].copy_from_slice(&0u16.to_be_bytes());
    out[ip + 8] = 64; // TTL
    out[ip + 9] = IP_PROTO_UDP;
    out[ip + 10..ip + 12].copy_from_slice(&[0, 0]);
    let src_bytes = src_ip.octets();
    let dst_bytes = dst_ip.octets();
    out[ip + 12..ip + 16].copy_from_slice(&src_bytes);
    out[ip + 16..ip + 20].copy_from_slice(&dst_bytes);
    let ip_cksum = ipv4_header_checksum(&out[ip..ip + 20]);
    out[ip + 10..ip + 12].copy_from_slice(&ip_cksum.to_be_bytes());

    // UDP header + payload
    let udp = ip + 20;
    out[udp..udp + 2].copy_from_slice(&src_port.to_be_bytes());
    out[udp + 2..udp + 4].copy_from_slice(&dst_port.to_be_bytes());
    out[udp + 4..udp + 6].copy_from_slice(&(udp_len as u16).to_be_bytes());
    out[udp + 6..udp + 8].copy_from_slice(&[0, 0]);
    out[udp + 8..frame_len].copy_from_slice(payload);
    let udp_cksum =
        transport_checksum_v4(src_bytes, dst_bytes, IP_PROTO_UDP, &out[udp..frame_len]);
    out[udp + 6..udp + 8].copy_from_slice(&udp_cksum.to_be_bytes());

    Some(frame_len)
}

#[derive(Debug)]
pub struct NativeEngineHandle {
    stop_flag: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    pub app_rule_count: usize,
    pub adapter_count: usize,
    pub relay_port: u16,
    pub driver_version: u32,
}

impl NativeEngineHandle {
    pub fn is_running(&self) -> bool {
        self.worker
            .as_ref()
            .map(|h| !h.is_finished())
            .unwrap_or(false)
    }

    pub fn stop(mut self) {
        self.stop_inner();
    }

    fn stop_inner(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

impl Drop for NativeEngineHandle {
    fn drop(&mut self) {
        self.stop_inner();
    }
}

#[cfg(not(target_os = "windows"))]
pub fn start_native_engine(
    _proxy_processes: &[String],
    _socks_port: u16,
    _bypass_lan: bool,
    _tcp_only: bool,
) -> Result<NativeEngineHandle, String> {
    Err("Встроенный движок WinpkFilter поддерживается только на Windows.".to_string())
}

#[cfg(target_os = "windows")]
pub fn start_native_engine(
    proxy_processes: &[String],
    socks_port: u16,
    bypass_lan: bool,
    tcp_only: bool,
) -> Result<NativeEngineHandle, String> {
    use std::net::SocketAddr;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream, UdpSocket};
    use tokio::sync::mpsc;

    use crate::winpkfilter_drv::{
        IntermediateBuffer, NdisDriver, MSTCP_FLAG_SENT_TUNNEL, PACKET_FLAG_ON_SEND,
    };
    use crate::winpkfilter_proc::ProcessSocketMapper;

    // 1. Open \\.\NDISRD and verify driver version + adapters
    let mut driver = NdisDriver::open()?;
    let driver_version = driver.get_version().unwrap_or(0);
    let all_adapters = driver.get_adapters()?;

    let active_adapters: Vec<_> = all_adapters
        .into_iter()
        .filter(|a| {
            if a.mtu == 0 || a.mac == [0u8; 6] {
                return false;
            }
            let lower = a.name.to_ascii_lowercase();
            !lower.contains("neuroveil")
                && !lower.contains("wintun")
                && !lower.contains("loopback")
                && !lower.contains("npcap")
        })
        .collect();

    if active_adapters.is_empty() {
        return Err(
            "WinpkFilter открыт, но не найдено подходящих Ethernet/Wi-Fi адаптеров.".to_string(),
        );
    }

    let adapter_count = active_adapters.len();
    let app_rule_count = proxy_processes
        .iter()
        .filter(|s| !s.trim().is_empty())
        .count();

    // 2. Build dedicated Tokio runtime for TCP + UDP SOCKS5 relaying
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|e| format!("Не удалось запустить async runtime WinpkFilter: {}", e))?;

    let listener = rt.block_on(async {
        TcpListener::bind("0.0.0.0:0")
            .await
            .map_err(|e| format!("Не удалось открыть локальный TCP relay порт: {}", e))
    })?;
    let relay_port = listener
        .local_addr()
        .map_err(|e| format!("Не удалось получить порт TCP relay: {}", e))?
        .port();

    let nat_table = Arc::new(Mutex::new(NatTable::new()));
    let stop_flag = Arc::new(AtomicBool::new(false));
    let tx_handle = driver.clone_tx_handle();

    // 3. Attach packet events & enable outbound-only interception (`MSTCP_FLAG_SENT_TUNNEL`)
    //    Non-tunneled inbound traffic stays 100% in the Windows kernel!
    let mut event_handles = Vec::with_capacity(active_adapters.len());
    for ad in &active_adapters {
        match driver.attach_event(ad.handle) {
            Ok(ev) => {
                if let Err(e) = driver.set_adapter_mode(ad.handle, MSTCP_FLAG_SENT_TUNNEL) {
                    driver.reset_all_modes();
                    return Err(e);
                }
                event_handles.push((ad.handle, ev));
            }
            Err(e) => {
                driver.reset_all_modes();
                return Err(e);
            }
        }
    }

    // Channel for outbound UDP packets (bounded so packet thread never stalls)
    struct UdpOutMsg {
        adapter_handle: usize,
        app_mac: [u8; 6],
        gw_mac: [u8; 6],
        app_ip: Ipv4Addr,
        app_port: u16,
        dst_ip: Ipv4Addr,
        dst_port: u16,
        payload: Vec<u8>,
    }
    let (udp_tx, mut udp_rx) = mpsc::channel::<UdpOutMsg>(512);

    // Clone handles for worker thread
    let proxy_procs_owned = proxy_processes.to_vec();
    let stop_for_thread = stop_flag.clone();
    let nat_for_tcp = nat_table.clone();
    let stop_for_tcp = stop_flag.clone();
    let stop_for_udp = stop_flag.clone();
    let event_ptrs_usize: Vec<(usize, usize)> = event_handles
        .into_iter()
        .map(|(h, ev)| (h, ev as usize))
        .collect();

    let worker = std::thread::Builder::new()
        .name("nv-winpkfilter".to_string())
        .spawn(move || {
            // Spawn TCP accept loop inside Tokio runtime
            let tcp_task = rt.spawn(async move {
                loop {
                    tokio::select! {
                        biased;
                        accept_res = listener.accept() => {
                            let Ok((mut client, peer_addr)) = accept_res else {
                                continue;
                            };
                            let nat_port = peer_addr.port();
                            let entry = nat_for_tcp
                                .lock()
                                .ok()
                                .and_then(|mut t| t.lookup_by_nat(nat_port));
                            let Some(entry) = entry else {
                                continue;
                            };
                            let _ = client.set_nodelay(true);
                            tokio::spawn(async move {
                                let socks_addr: SocketAddr =
                                    SocketAddr::from(([127, 0, 0, 1], socks_port));
                                let Ok(Ok(mut upstream)) = tokio::time::timeout(
                                    Duration::from_secs(5),
                                    TcpStream::connect(socks_addr),
                                )
                                .await
                                else {
                                    return;
                                };
                                let _ = upstream.set_nodelay(true);

                                // SOCKS5 NO-AUTH greeting
                                if upstream.write_all(&[0x05, 0x01, 0x00]).await.is_err() {
                                    return;
                                }
                                let mut greet_resp = [0u8; 2];
                                if upstream.read_exact(&mut greet_resp).await.is_err()
                                    || greet_resp[0] != 0x05
                                    || greet_resp[1] != 0x00
                                {
                                    return;
                                }

                                // SOCKS5 CONNECT IPv4
                                let mut req = [0u8; 10];
                                req[0] = 0x05;
                                req[1] = 0x01; // CONNECT
                                req[2] = 0x00;
                                req[3] = 0x01; // IPv4
                                req[4..8].copy_from_slice(&entry.orig_dst_ip.octets());
                                req[8..10].copy_from_slice(&entry.orig_dst_port.to_be_bytes());
                                if upstream.write_all(&req).await.is_err() {
                                    return;
                                }
                                let mut hdr = [0u8; 4];
                                if upstream.read_exact(&mut hdr).await.is_err()
                                    || hdr[0] != 0x05
                                    || hdr[1] != 0x00
                                {
                                    return;
                                }
                                // Consume BND.ADDR + BND.PORT
                                let skip_len = match hdr[3] {
                                    0x01 => 4 + 2,
                                    0x04 => 16 + 2,
                                    0x03 => {
                                        let mut l = [0u8; 1];
                                        if upstream.read_exact(&mut l).await.is_err() {
                                            return;
                                        }
                                        l[0] as usize + 2
                                    }
                                    _ => return,
                                };
                                let mut skip = vec![0u8; skip_len];
                                if upstream.read_exact(&mut skip).await.is_err() {
                                    return;
                                }

                                let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
                            });
                        }
                        _ = tokio::time::sleep(Duration::from_millis(120)) => {
                            if stop_for_tcp.load(Ordering::Relaxed) {
                                break;
                            }
                        }
                    }
                }
            });

            // Spawn UDP SOCKS5 ASSOCIATE relay dispatcher
            let udp_task = rt.spawn(async move {
                struct UdpSession {
                    tx: mpsc::Sender<(Ipv4Addr, u16, Vec<u8>)>,
                    last_seen: Instant,
                }
                let mut sessions: HashMap<(Ipv4Addr, u16), UdpSession> = HashMap::new();
                let mut last_gc = Instant::now();

                loop {
                    tokio::select! {
                        maybe_msg = udp_rx.recv() => {
                            let Some(msg) = maybe_msg else { break; };
                            if last_gc.elapsed() > Duration::from_secs(30) {
                                last_gc = Instant::now();
                                sessions.retain(|_, s| s.last_seen.elapsed() < Duration::from_secs(120));
                            }
                            let key = (msg.app_ip, msg.app_port);
                            let pending = if let Some(sess) = sessions.get_mut(&key) {
                                sess.last_seen = Instant::now();
                                match sess.tx.try_send((msg.dst_ip, msg.dst_port, msg.payload)) {
                                    Ok(()) => continue,
                                    Err(err) => {
                                        // Closed/full/dead session — recreate below using returned payload
                                        sessions.remove(&key);
                                        err.into_inner()
                                    }
                                }
                            } else {
                                (msg.dst_ip, msg.dst_port, msg.payload)
                            };

                            let (s_tx, mut s_rx) = mpsc::channel::<(Ipv4Addr, u16, Vec<u8>)>(128);
                            let _ = s_tx.try_send(pending);
                            let ad_handle = msg.adapter_handle;
                            let app_mac = msg.app_mac;
                            let gw_mac = msg.gw_mac;
                            let app_ip = msg.app_ip;
                            let app_port = msg.app_port;
                            let stop_inner = stop_for_udp.clone();
                            let tx_h = tx_handle.clone();

                            tokio::spawn(async move {
                                let socks_addr = SocketAddr::from(([127, 0, 0, 1], socks_port));
                                let Ok(Ok(mut ctrl)) = tokio::time::timeout(
                                    Duration::from_secs(4),
                                    TcpStream::connect(socks_addr),
                                )
                                .await
                                else {
                                    return;
                                };
                                let _ = ctrl.set_nodelay(true);
                                if ctrl.write_all(&[0x05, 0x01, 0x00]).await.is_err() {
                                    return;
                                }
                                let mut g = [0u8; 2];
                                if ctrl.read_exact(&mut g).await.is_err() || g[0] != 0x05 || g[1] != 0x00 {
                                    return;
                                }
                                // SOCKS5 UDP ASSOCIATE 0.0.0.0:0
                                let req = [0x05, 0x03, 0x00, 0x01, 0, 0, 0, 0, 0, 0];
                                if ctrl.write_all(&req).await.is_err() {
                                    return;
                                }
                                let mut hdr = [0u8; 4];
                                if ctrl.read_exact(&mut hdr).await.is_err() || hdr[0] != 0x05 || hdr[1] != 0x00 {
                                    return;
                                }
                                let relay_target: SocketAddr = match hdr[3] {
                                    0x01 => {
                                        let mut b = [0u8; 6];
                                        if ctrl.read_exact(&mut b).await.is_err() {
                                            return;
                                        }
                                        let ip = Ipv4Addr::new(b[0], b[1], b[2], b[3]);
                                        let ip = if ip.is_unspecified() {
                                            Ipv4Addr::LOCALHOST
                                        } else {
                                            ip
                                        };
                                        let port = u16::from_be_bytes([b[4], b[5]]);
                                        SocketAddr::from((ip, port))
                                    }
                                    _ => return,
                                };
                                let Ok(udp_sock) = UdpSocket::bind("127.0.0.1:0").await else {
                                    return;
                                };
                                let _ = udp_sock.connect(relay_target).await;

                                let mut recv_buf = vec![0u8; 2048];
                                let mut frame_buf = [0u8; MAX_ETHER_FRAME];
                                let mut idle = tokio::time::interval(Duration::from_secs(120));
                                idle.tick().await;

                                loop {
                                    tokio::select! {
                                        out = s_rx.recv() => {
                                            let Some((dst_ip, dst_port, payload)) = out else { break; };
                                            let mut pkt = Vec::with_capacity(10 + payload.len());
                                            pkt.extend_from_slice(&[0x00, 0x00, 0x00, 0x01]);
                                            pkt.extend_from_slice(&dst_ip.octets());
                                            pkt.extend_from_slice(&dst_port.to_be_bytes());
                                            pkt.extend_from_slice(&payload);
                                            let _ = udp_sock.send(&pkt).await;
                                        }
                                        inc = udp_sock.recv(&mut recv_buf) => {
                                            let Ok(n) = inc else { break; };
                                            if n < 10 || recv_buf[2] != 0x00 || recv_buf[3] != 0x01 {
                                                continue;
                                            }
                                            let src_ip = Ipv4Addr::new(recv_buf[4], recv_buf[5], recv_buf[6], recv_buf[7]);
                                            let src_port = u16::from_be_bytes([recv_buf[8], recv_buf[9]]);
                                            let payload = &recv_buf[10..n];
                                            if let Some(frame_len) = build_udp_reply_frame(
                                                gw_mac,
                                                app_mac,
                                                src_ip,
                                                src_port,
                                                app_ip,
                                                app_port,
                                                payload,
                                                &mut frame_buf,
                                            ) {
                                                let mut ibuf = IntermediateBuffer::default();
                                                ibuf.length = frame_len as u32;
                                                ibuf.ibuffer[..frame_len].copy_from_slice(&frame_buf[..frame_len]);
                                                let _ = tx_h.send_to_mstcp(ad_handle, &mut ibuf);
                                            }
                                        }
                                        _ = idle.tick() => {
                                            if stop_inner.load(Ordering::Relaxed) {
                                                break;
                                            }
                                            break;
                                        }
                                    }
                                }
                                drop(ctrl);
                            });

                            sessions.insert(
                                key,
                                UdpSession {
                                    tx: s_tx,
                                    last_seen: Instant::now(),
                                },
                            );
                        }
                        _ = tokio::time::sleep(Duration::from_millis(120)) => {
                            if stop_for_udp.load(Ordering::Relaxed) {
                                break;
                            }
                        }
                    }
                }
            });

            // Packet capture & rewrite loop (runs on dedicated OS thread for minimal latency)
            let mut proc_mapper = ProcessSocketMapper::new(&proxy_procs_owned, true);
            let mut buf = IntermediateBuffer::default();
            let raw_events: Vec<*mut std::ffi::c_void> = event_ptrs_usize
                .iter()
                .map(|&(_, ev)| ev as *mut std::ffi::c_void)
                .collect();

            while !stop_for_thread.load(Ordering::Relaxed) {
                let _signaled = NdisDriver::wait_events(&raw_events, 100);
                if stop_for_thread.load(Ordering::Relaxed) {
                    break;
                }
                for &(ad_handle, ev_usize) in &event_ptrs_usize {
                    NdisDriver::reset_event(ev_usize as *mut std::ffi::c_void);
                    while driver.read_packet(ad_handle, &mut buf) {
                        let pkt_len = buf.length as usize;
                        if buf.device_flags != PACKET_FLAG_ON_SEND
                            || pkt_len < ETH_HEADER_LEN + 20
                            || pkt_len > MAX_ETHER_FRAME
                        {
                            driver.send_to_adapter(ad_handle, &mut buf);
                            continue;
                        }

                        let eth_type = u16::from_be_bytes([buf.ibuffer[12], buf.ibuffer[13]]);
                        if eth_type != ETH_TYPE_IPV4 {
                            driver.send_to_adapter(ad_handle, &mut buf);
                            continue;
                        }

                        let ip_start = ETH_HEADER_LEN;
                        let version = buf.ibuffer[ip_start] >> 4;
                        let ihl = ((buf.ibuffer[ip_start] & 0x0F) as usize) * 4;
                        if version != 4 || ihl < 20 || pkt_len < ip_start + ihl + 8 {
                            driver.send_to_adapter(ad_handle, &mut buf);
                            continue;
                        }

                        let proto = buf.ibuffer[ip_start + 9];
                        let src_ip = Ipv4Addr::new(
                            buf.ibuffer[ip_start + 12],
                            buf.ibuffer[ip_start + 13],
                            buf.ibuffer[ip_start + 14],
                            buf.ibuffer[ip_start + 15],
                        );
                        let dst_ip = Ipv4Addr::new(
                            buf.ibuffer[ip_start + 16],
                            buf.ibuffer[ip_start + 17],
                            buf.ibuffer[ip_start + 18],
                            buf.ibuffer[ip_start + 19],
                        );

                        if is_lan_or_special_v4(dst_ip, bypass_lan) {
                            driver.send_to_adapter(ad_handle, &mut buf);
                            continue;
                        }

                        let l4 = ip_start + ihl;

                        if proto == IP_PROTO_TCP && pkt_len >= l4 + 20 {
                            let src_port = u16::from_be_bytes([buf.ibuffer[l4], buf.ibuffer[l4 + 1]]);
                            let dst_port = u16::from_be_bytes([buf.ibuffer[l4 + 2], buf.ibuffer[l4 + 3]]);
                            let tcp_flags = buf.ibuffer[l4 + 13];
                            let is_syn = (tcp_flags & 0x02) != 0 && (tcp_flags & 0x10) == 0;

                            // Direction 1: Reply from our local TCP relay back to app
                            if src_port == relay_port {
                                let nat_entry = nat_table
                                    .lock()
                                    .ok()
                                    .and_then(|mut t| t.lookup_by_nat(dst_port));
                                if let Some(entry) = nat_entry {
                                    if rewrite_tcp_hairpin(
                                        &mut buf.ibuffer[..pkt_len],
                                        entry.orig_dst_ip,
                                        entry.orig_dst_port,
                                        entry.app_ip,
                                        entry.app_port,
                                    ) {
                                        driver.send_to_mstcp(ad_handle, &mut buf);
                                        continue;
                                    }
                                }
                                driver.send_to_adapter(ad_handle, &mut buf);
                                continue;
                            }

                            // Direction 2: Existing redirected app flow
                            let existing_nat = nat_table
                                .lock()
                                .ok()
                                .and_then(|mut t| t.lookup_by_app(src_ip, src_port, dst_ip, dst_port));
                            if let Some(nat_port) = existing_nat {
                                if rewrite_tcp_hairpin(
                                    &mut buf.ibuffer[..pkt_len],
                                    dst_ip,
                                    nat_port,
                                    src_ip,
                                    relay_port,
                                ) {
                                    driver.send_to_mstcp(ad_handle, &mut buf);
                                    continue;
                                }
                                driver.send_to_adapter(ad_handle, &mut buf);
                                continue;
                            }

                            // Direction 3: New SYN from a matched app process
                            if is_syn && !proc_mapper.is_empty() && proc_mapper.matches_tcp(src_ip, src_port) {
                                let new_nat = nat_table
                                    .lock()
                                    .ok()
                                    .and_then(|mut t| t.get_or_insert(src_ip, src_port, dst_ip, dst_port));
                                if let Some(nat_port) = new_nat {
                                    if rewrite_tcp_hairpin(
                                        &mut buf.ibuffer[..pkt_len],
                                        dst_ip,
                                        nat_port,
                                        src_ip,
                                        relay_port,
                                    ) {
                                        driver.send_to_mstcp(ad_handle, &mut buf);
                                        continue;
                                    }
                                }
                            }

                            // Non-matched TCP: straight to physical NIC
                            driver.send_to_adapter(ad_handle, &mut buf);
                            continue;
                        }

                        if proto == IP_PROTO_UDP && !tcp_only {
                            let src_port = u16::from_be_bytes([buf.ibuffer[l4], buf.ibuffer[l4 + 1]]);
                            let dst_port = u16::from_be_bytes([buf.ibuffer[l4 + 2], buf.ibuffer[l4 + 3]]);
                            let udp_len = u16::from_be_bytes([buf.ibuffer[l4 + 4], buf.ibuffer[l4 + 5]]) as usize;
                            // Never intercept DHCP (67/68)
                            if matches!(src_port, 67 | 68) || matches!(dst_port, 67 | 68) {
                                driver.send_to_adapter(ad_handle, &mut buf);
                                continue;
                            }
                            if udp_len >= 8
                                && l4 + udp_len <= pkt_len
                                && !proc_mapper.is_empty()
                                && proc_mapper.matches_udp(src_ip, src_port)
                            {
                                let mut gw_mac = [0u8; 6];
                                let mut app_mac = [0u8; 6];
                                gw_mac.copy_from_slice(&buf.ibuffer[0..6]);
                                app_mac.copy_from_slice(&buf.ibuffer[6..12]);
                                let payload = buf.ibuffer[l4 + 8..l4 + udp_len].to_vec();
                                let _ = udp_tx.try_send(UdpOutMsg {
                                    adapter_handle: ad_handle,
                                    app_mac,
                                    gw_mac,
                                    app_ip: src_ip,
                                    app_port: src_port,
                                    dst_ip,
                                    dst_port,
                                    payload,
                                });
                                continue;
                            }
                        }

                        // Everything else (non-matched UDP, ICMP, etc.) untouched
                        driver.send_to_adapter(ad_handle, &mut buf);
                    }
                }
            }

            // CRITICAL shutdown ordering: restore pass-through modes BEFORE tearing down driver handle,
            // and abort async relay tasks before dropping Tokio runtime so no dangling tx_handle remains.
            driver.reset_all_modes();
            tcp_task.abort();
            udp_task.abort();
            rt.shutdown_timeout(Duration::from_millis(500));
            drop(driver);
        })
        .map_err(|e| format!("Не удалось создать поток WinpkFilter: {}", e))?;

    Ok(NativeEngineHandle {
        stop_flag,
        worker: Some(worker),
        app_rule_count,
        adapter_count,
        relay_port,
        driver_version,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_lan_or_special_v4() {
        assert!(is_lan_or_special_v4(Ipv4Addr::new(127, 0, 0, 1), false));
        assert!(is_lan_or_special_v4(Ipv4Addr::new(224, 0, 0, 1), false));
        assert!(is_lan_or_special_v4(Ipv4Addr::new(192, 168, 1, 1), true));
        assert!(!is_lan_or_special_v4(Ipv4Addr::new(192, 168, 1, 1), false));
        assert!(is_lan_or_special_v4(Ipv4Addr::new(10, 0, 0, 5), true));
        assert!(is_lan_or_special_v4(Ipv4Addr::new(172, 16, 0, 1), true));
        assert!(!is_lan_or_special_v4(Ipv4Addr::new(1, 1, 1, 1), true));
    }

    #[test]
    fn test_build_udp_reply_frame_valid_checksums() {
        let mut frame = [0u8; MAX_ETHER_FRAME];
        let payload = b"hello-winpk";
        let len = build_udp_reply_frame(
            [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF],
            [0x11, 0x22, 0x33, 0x44, 0x55, 0x66],
            Ipv4Addr::new(1, 1, 1, 1),
            53,
            Ipv4Addr::new(192, 168, 1, 10),
            51234,
            payload,
            &mut frame,
        )
        .expect("frame should fit");
        assert_eq!(len, 14 + 20 + 8 + payload.len());
        // IPv4 header checksum verifies to 0
        assert_eq!(ipv4_header_checksum(&frame[14..34]), 0);
        // UDP checksum verifies to 0
        assert_eq!(
            transport_checksum_v4([1, 1, 1, 1], [192, 168, 1, 10], IP_PROTO_UDP, &frame[34..len]),
            0
        );
    }

    #[test]
    fn test_rewrite_tcp_hairpin_swaps_macs_and_checksums() {
        let mut frame = vec![0u8; 14 + 20 + 20];
        frame[0..6].copy_from_slice(&[0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA]);
        frame[6..12].copy_from_slice(&[0xBB, 0xBB, 0xBB, 0xBB, 0xBB, 0xBB]);
        frame[12..14].copy_from_slice(&ETH_TYPE_IPV4.to_be_bytes());
        frame[14] = 0x45;
        frame[16..18].copy_from_slice(&(40u16).to_be_bytes());
        frame[23] = IP_PROTO_TCP;
        frame[26..30].copy_from_slice(&[192, 168, 1, 10]);
        frame[30..34].copy_from_slice(&[8, 8, 8, 8]);
        frame[34..36].copy_from_slice(&50000u16.to_be_bytes());
        frame[36..38].copy_from_slice(&443u16.to_be_bytes());
        frame[47] = 0x02; // SYN

        assert!(rewrite_tcp_hairpin(
            &mut frame,
            Ipv4Addr::new(8, 8, 8, 8),
            49200,
            Ipv4Addr::new(192, 168, 1, 10),
            60000,
        ));
        assert_eq!(&frame[0..6], &[0xBB; 6]);
        assert_eq!(&frame[6..12], &[0xAA; 6]);
        assert_eq!(ipv4_header_checksum(&frame[14..34]), 0);
        assert_eq!(
            transport_checksum_v4([8, 8, 8, 8], [192, 168, 1, 10], IP_PROTO_TCP, &frame[34..54]),
            0
        );
    }
}
