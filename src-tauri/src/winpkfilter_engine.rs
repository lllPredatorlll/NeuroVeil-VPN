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

use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::winpkfilter_drv::MAX_ETHER_FRAME;

const ETH_HEADER_LEN: usize = 14;
const ETH_TYPE_IPV4: u16 = 0x0800;
const ETH_TYPE_IPV6: u16 = 0x86DD;
const IP_PROTO_TCP: u8 = 6;
const IP_PROTO_UDP: u8 = 17;
const NAT_PORT_START: u16 = 49152;
const NAT_PORT_END: u16 = 65000;
const MAX_IPV4_FRAG_ENTRIES: usize = 64;
const MAX_IPV4_REASSEMBLED_BYTES: usize = 16 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
enum FragDecision {
    Pending,
    Proxy,
    Direct,
}

struct Ipv4FragEntry {
    created_at: Instant,
    decision: FragDecision,
    ad_handle: usize,
    gw_mac: [u8; 6],
    app_mac: [u8; 6],
    total_len: Option<usize>,
    chunks: Vec<(usize, Vec<u8>)>,
    total_buffered: usize,
}

/// Bounded outbound IPv4 fragment reassembler (64 entries, 16 KiB max per datagram, 5s TTL)
/// preventing fragmented UDP from proxied apps from leaking directly to the adapter or
/// corrupting L4 header parsing on non-first fragments.
struct Ipv4FragReassembler {
    entries: HashMap<(Ipv4Addr, Ipv4Addr, u8, u16), Ipv4FragEntry>,
    last_gc: Instant,
}

impl Ipv4FragReassembler {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            last_gc: Instant::now(),
        }
    }

    fn gc(&mut self, now: Instant) {
        if now.saturating_duration_since(self.last_gc) < Duration::from_secs(2)
            && self.entries.len() < MAX_IPV4_FRAG_ENTRIES
        {
            return;
        }
        self.last_gc = now;
        self.entries
            .retain(|_, e| now.saturating_duration_since(e.created_at) < Duration::from_secs(5));
        while self.entries.len() >= MAX_IPV4_FRAG_ENTRIES {
            if let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, e)| e.created_at)
                .map(|(k, _)| *k)
            {
                self.entries.remove(&oldest);
            } else {
                break;
            }
        }
    }

    fn try_assemble(entry: &Ipv4FragEntry) -> Option<Vec<u8>> {
        let total = entry.total_len?;
        if total < 8 || total > MAX_IPV4_REASSEMBLED_BYTES {
            return None;
        }
        let mut ranges: Vec<(usize, usize)> = entry
            .chunks
            .iter()
            .map(|(off, data)| (*off, off.saturating_add(data.len())))
            .collect();
        ranges.sort_unstable_by_key(|&(start, _)| start);
        let mut covered = 0usize;
        for (start, end) in ranges {
            if start > covered {
                return None;
            }
            if end > covered {
                covered = end;
            }
        }
        if covered < total {
            return None;
        }
        let mut out = vec![0u8; total];
        for (off, data) in &entry.chunks {
            if *off < total {
                let copy_len = data.len().min(total - *off);
                out[*off..*off + copy_len].copy_from_slice(&data[..copy_len]);
            }
        }
        Some(out)
    }
}

/// RFC 1071 Internet checksum over a byte slice.
pub fn internet_checksum(data: &[u8]) -> u16 {
    let mut sum: u32 = 0;
    let (chunks, remainder) = data.as_chunks::<2>();
    for &[a, b] in chunks {
        sum += u16::from_be_bytes([a, b]) as u32;
    }
    if let Some(&rem) = remainder.first() {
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

    let (chunks, remainder) = segment.as_chunks::<2>();
    for &[a, b] in chunks {
        sum += u16::from_be_bytes([a, b]) as u32;
    }
    if let Some(&rem) = remainder.first() {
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

pub fn is_lan_or_special_v6(ip: Ipv6Addr, bypass_lan: bool) -> bool {
    if ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() {
        return true;
    }
    let segs = ip.segments();
    // Link-local fe80::/10
    if (segs[0] & 0xFFC0) == 0xFE80 {
        return true;
    }
    // Unique local fc00::/7 when bypass_lan is enabled
    if bypass_lan && (segs[0] & 0xFE00) == 0xFC00 {
        return true;
    }
    false
}

/// Walks standard IPv6 extension headers (Hop-by-Hop, Routing, Fragment, Destination Options)
/// to locate the transport protocol (TCP/UDP) and its offset inside `frame`.
fn parse_ipv6_transport(frame: &[u8]) -> Option<(Ipv6Addr, Ipv6Addr, u8, usize)> {
    if frame.len() < ETH_HEADER_LEN + 40 {
        return None;
    }
    let ip = ETH_HEADER_LEN;
    if (frame[ip] >> 4) != 6 {
        return None;
    }
    let mut next_hdr = frame[ip + 6];
    let mut src_oct = [0u8; 16];
    let mut dst_oct = [0u8; 16];
    src_oct.copy_from_slice(&frame[ip + 8..ip + 24]);
    dst_oct.copy_from_slice(&frame[ip + 24..ip + 40]);
    let mut offset = ip + 40;
    for _ in 0..4 {
        match next_hdr {
            0 | 43 | 60 => {
                // Hop-by-Hop, Routing, Destination Options: length = (hdr_ext_len + 1) * 8
                if offset + 2 > frame.len() {
                    return None;
                }
                next_hdr = frame[offset];
                let ext_len = ((frame[offset + 1] as usize) + 1) * 8;
                offset = offset.checked_add(ext_len)?;
                if offset > frame.len() {
                    return None;
                }
            }
            44 => {
                // Fragment header: fixed 8 bytes; non-first fragments (frag_offset != 0) carry no L4 header
                if offset + 8 > frame.len() {
                    return None;
                }
                let frag_off = u16::from_be_bytes([frame[offset + 2], frame[offset + 3]]) & 0xFFF8;
                if frag_off != 0 {
                    return None;
                }
                next_hdr = frame[offset];
                offset += 8;
            }
            _ => break,
        }
    }
    Some((Ipv6Addr::from(src_oct), Ipv6Addr::from(dst_oct), next_hdr, offset))
}

#[derive(Clone, Debug)]
struct TcpNatEntry {
    conn_id: u64,
    app_ip: Ipv4Addr,
    app_port: u16,
    orig_dst_ip: Ipv4Addr,
    orig_dst_port: u16,
    last_seen: Instant,
    closing_at: Option<Instant>,
}

struct NatTable {
    next_port: u16,
    next_conn_id: u64,
    by_app: HashMap<(Ipv4Addr, u16, Ipv4Addr, u16), u16>,
    by_nat: HashMap<u16, TcpNatEntry>,
    last_gc: Instant,
}

impl NatTable {
    fn new() -> Self {
        Self {
            next_port: NAT_PORT_START,
            next_conn_id: 1,
            by_app: HashMap::new(),
            by_nat: HashMap::new(),
            last_gc: Instant::now(),
        }
    }

    fn gc_if_needed(&mut self) {
        if self.last_gc.elapsed() < Duration::from_secs(5) {
            return;
        }
        self.last_gc = Instant::now();
        let cutoff = Duration::from_secs(180);
        let close_grace = Duration::from_secs(8);
        let expired: Vec<u16> = self
            .by_nat
            .iter()
            .filter(|(_, e)| {
                e.last_seen.elapsed() > cutoff
                    || e.closing_at
                        .map(|t| t.elapsed() >= close_grace)
                        .unwrap_or(false)
            })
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
            let is_closing = self
                .by_nat
                .get(&nat_port)
                .and_then(|e| e.closing_at)
                .is_some();
            if is_closing {
                self.remove_by_nat(nat_port);
            } else {
                if let Some(e) = self.by_nat.get_mut(&nat_port) {
                    e.last_seen = Instant::now();
                }
                return Some(nat_port);
            }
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
                let conn_id = self.next_conn_id;
                self.next_conn_id = self.next_conn_id.wrapping_add(1).max(1);
                self.by_app.insert(key, candidate);
                self.by_nat.insert(
                    candidate,
                    TcpNatEntry {
                        conn_id,
                        app_ip,
                        app_port,
                        orig_dst_ip,
                        orig_dst_port,
                        last_seen: Instant::now(),
                        closing_at: None,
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

    fn remove_by_nat(&mut self, nat_port: u16) {
        if let Some(e) = self.by_nat.remove(&nat_port) {
            self.by_app
                .remove(&(e.app_ip, e.app_port, e.orig_dst_ip, e.orig_dst_port));
        }
    }

    fn mark_closing_if_conn(&mut self, nat_port: u16, conn_id: u64) {
        if let Some(e) = self.by_nat.get_mut(&nat_port) {
            if e.conn_id == conn_id && e.closing_at.is_none() {
                e.closing_at = Some(Instant::now());
            }
        }
    }
}

/// Resolves IPv4 A records for `domain` via TCP DNS (1.1.1.1:53) tunneled through local SOCKS5,
/// preventing ISP DNS leaks and ISP sinkhole poisoning for `proxy_domains`.
#[cfg(target_os = "windows")]
async fn resolve_ipv4_via_socks5(socks_port: u16, domain: &str) -> Vec<Ipv4Addr> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut query = Vec::with_capacity(64);
    query.extend_from_slice(&[0x12, 0x34, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]);
    for label in domain.trim_end_matches('.').split('.') {
        if label.is_empty() || label.len() > 63 {
            return Vec::new();
        }
        query.push(label.len() as u8);
        query.extend_from_slice(label.as_bytes());
    }
    query.push(0);
    query.extend_from_slice(&[0x00, 0x01, 0x00, 0x01]); // QTYPE=A, QCLASS=IN

    let socks_addr = std::net::SocketAddr::from(([127, 0, 0, 1], socks_port));
    let Ok(Ok(mut stream)) = tokio::time::timeout(
        Duration::from_secs(3),
        tokio::net::TcpStream::connect(socks_addr),
    )
    .await
    else {
        return Vec::new();
    };
    let _ = stream.set_nodelay(true);
    let res = tokio::time::timeout(Duration::from_secs(4), async {
        stream.write_all(&[0x05, 0x01, 0x00]).await.ok()?;
        let mut g = [0u8; 2];
        stream.read_exact(&mut g).await.ok()?;
        if g != [0x05, 0x00] {
            return None;
        }
        // CONNECT 1.1.1.1:53
        stream
            .write_all(&[0x05, 0x01, 0x00, 0x01, 1, 1, 1, 1, 0x00, 53])
            .await
            .ok()?;
        let mut hdr = [0u8; 4];
        stream.read_exact(&mut hdr).await.ok()?;
        if hdr[0] != 0x05 || hdr[1] != 0x00 {
            return None;
        }
        match hdr[3] {
            0x01 => {
                let mut skip = [0u8; 6];
                stream.read_exact(&mut skip).await.ok()?;
            }
            0x03 => {
                let mut l = [0u8; 1];
                stream.read_exact(&mut l).await.ok()?;
                let mut skip = vec![0u8; l[0] as usize + 2];
                stream.read_exact(&mut skip).await.ok()?;
            }
            0x04 => {
                let mut skip = [0u8; 18];
                stream.read_exact(&mut skip).await.ok()?;
            }
            _ => return None,
        }
        let len_be = (query.len() as u16).to_be_bytes();
        stream.write_all(&len_be).await.ok()?;
        stream.write_all(&query).await.ok()?;
        let mut rlen = [0u8; 2];
        stream.read_exact(&mut rlen).await.ok()?;
        let resp_len = u16::from_be_bytes(rlen) as usize;
        if !(12..=4096).contains(&resp_len) {
            return None;
        }
        let mut resp = vec![0u8; resp_len];
        stream.read_exact(&mut resp).await.ok()?;
        parse_dns_a_records(&resp).map(|(_, ips)| ips)
    })
    .await;
    res.ok().flatten().unwrap_or_default()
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
#[allow(clippy::too_many_arguments)]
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

pub fn normalize_domain_suffix(raw: &str) -> Option<String> {
    let mut s = raw.trim().to_ascii_lowercase();
    if s.is_empty() {
        return None;
    }
    if let Some(rest) = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://")) {
        s = rest.to_string();
    }
    if let Some((host, _)) = s.split_once('/') {
        s = host.to_string();
    }
    if let Some((host, _)) = s.split_once(':') {
        s = host.to_string();
    }
    if let Some(rest) = s.strip_prefix("*.") {
        s = rest.to_string();
    }
    let trimmed = s.trim_matches('.').trim();
    if trimmed.is_empty()
        || trimmed.contains(' ')
        || trimmed.parse::<Ipv4Addr>().is_ok()
    {
        return None;
    }
    Some(trimmed.to_string())
}

pub fn parse_ipv4_cidr(raw: &str) -> Option<(u32, u32)> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    if let Some((ip_str, prefix_str)) = t.split_once('/') {
        let ip = ip_str.trim().parse::<Ipv4Addr>().ok()?;
        let prefix = prefix_str.trim().parse::<u32>().ok()?;
        if prefix > 32 {
            return None;
        }
        let mask = if prefix == 0 {
            0u32
        } else {
            !0u32 << (32 - prefix)
        };
        Some((u32::from(ip) & mask, mask))
    } else {
        let ip = t.parse::<Ipv4Addr>().ok()?;
        Some((u32::from(ip), !0u32))
    }
}

pub fn domain_matches_list(domain_lower: &str, suffixes: &[String]) -> bool {
    let d = domain_lower.trim_end_matches('.');
    if d.is_empty() {
        return false;
    }
    for s in suffixes {
        if d == s {
            return true;
        }
        if d.len() > s.len()
            && d.ends_with(s.as_str())
            && d.as_bytes()[d.len() - s.len() - 1] == b'.'
        {
            return true;
        }
    }
    false
}

fn read_dns_name(pkt: &[u8], start: usize) -> Option<(String, usize)> {
    let mut labels = Vec::new();
    let mut pos = start;
    let mut next_pos = None;
    let mut jumps = 0u8;

    while pos < pkt.len() {
        let len = pkt[pos];
        if len == 0 {
            pos += 1;
            break;
        }
        if (len & 0xC0) == 0xC0 {
            if pos + 1 >= pkt.len() || jumps >= 8 {
                return None;
            }
            let ptr = (((len & 0x3F) as usize) << 8) | (pkt[pos + 1] as usize);
            if ptr >= pkt.len() {
                return None;
            }
            if next_pos.is_none() {
                next_pos = Some(pos + 2);
            }
            pos = ptr;
            jumps += 1;
            continue;
        }
        if (len & 0xC0) != 0 {
            return None;
        }
        let l = len as usize;
        pos += 1;
        if pos + l > pkt.len() {
            return None;
        }
        if let Ok(lbl) = std::str::from_utf8(&pkt[pos..pos + l]) {
            labels.push(lbl.to_ascii_lowercase());
        } else {
            return None;
        }
        pos += l;
    }

    let name = labels.join(".");
    Some((name, next_pos.unwrap_or(pos)))
}

/// Extract lowercase queried domain from a UDP DNS packet (QR == 0 query).
pub fn parse_dns_qname(dns_payload: &[u8]) -> Option<String> {
    if dns_payload.len() < 17 {
        return None;
    }
    let flags = u16::from_be_bytes([dns_payload[2], dns_payload[3]]);
    if (flags & 0x8000) != 0 {
        return None; // Not a query
    }
    let qdcount = u16::from_be_bytes([dns_payload[4], dns_payload[5]]);
    if qdcount == 0 {
        return None;
    }
    let (name, _) = read_dns_name(dns_payload, 12)?;
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

/// Extract (question_name, IPv4 A records) from a UDP DNS response (QR == 1).
pub fn parse_dns_a_records(dns_payload: &[u8]) -> Option<(String, Vec<Ipv4Addr>)> {
    if dns_payload.len() < 17 {
        return None;
    }
    let flags = u16::from_be_bytes([dns_payload[2], dns_payload[3]]);
    if (flags & 0x8000) == 0 {
        return None; // Not a response
    }
    let qdcount = u16::from_be_bytes([dns_payload[4], dns_payload[5]]) as usize;
    let ancount = u16::from_be_bytes([dns_payload[6], dns_payload[7]]) as usize;
    if qdcount == 0 || ancount == 0 {
        return None;
    }

    let mut pos = 12usize;
    let mut first_qname = String::new();
    for qi in 0..qdcount {
        let (qname, after) = read_dns_name(dns_payload, pos)?;
        if qi == 0 {
            first_qname = qname;
        }
        pos = after + 4; // QTYPE + QCLASS
        if pos > dns_payload.len() {
            return None;
        }
    }

    let mut ips = Vec::new();
    for _ in 0..ancount {
        let (_, after) = read_dns_name(dns_payload, pos)?;
        if after + 10 > dns_payload.len() {
            break;
        }
        let rtype = u16::from_be_bytes([dns_payload[after], dns_payload[after + 1]]);
        let rclass = u16::from_be_bytes([dns_payload[after + 2], dns_payload[after + 3]]);
        let rdlen = u16::from_be_bytes([dns_payload[after + 8], dns_payload[after + 9]]) as usize;
        let rdata_start = after + 10;
        let rdata_end = rdata_start + rdlen;
        if rdata_end > dns_payload.len() {
            break;
        }
        if rtype == 1 && rclass == 1 && rdlen == 4 {
            let ip = Ipv4Addr::new(
                dns_payload[rdata_start],
                dns_payload[rdata_start + 1],
                dns_payload[rdata_start + 2],
                dns_payload[rdata_start + 3],
            );
            ips.push(ip);
        }
        pos = rdata_end;
    }

    Some((first_qname, ips))
}

struct ProxyTargetSet {
    domain_suffixes: Vec<String>,
    cidrs: Vec<(u32, u32)>,
    dynamic_ips: RwLock<HashSet<Ipv4Addr>>,
}

impl ProxyTargetSet {
    fn new(raw_domains: &[String], raw_ips: &[String]) -> Self {
        let mut domain_suffixes = Vec::new();
        let mut seen = HashSet::new();
        for d in raw_domains {
            if let Some(norm) = normalize_domain_suffix(d) {
                if seen.insert(norm.clone()) {
                    domain_suffixes.push(norm);
                }
            }
        }
        let mut cidrs = Vec::new();
        for ip_raw in raw_ips {
            if let Some(c) = parse_ipv4_cidr(ip_raw) {
                cidrs.push(c);
            }
        }
        Self {
            domain_suffixes,
            cidrs,
            dynamic_ips: RwLock::new(HashSet::new()),
        }
    }

    fn has_domains(&self) -> bool {
        !self.domain_suffixes.is_empty()
    }

    fn has_ip_or_domain_rules(&self) -> bool {
        !self.domain_suffixes.is_empty() || !self.cidrs.is_empty()
    }

    fn matches_ip(&self, ip: Ipv4Addr) -> bool {
        if !self.cidrs.is_empty() {
            let ip_u = u32::from(ip);
            for &(net, mask) in &self.cidrs {
                if (ip_u & mask) == net {
                    return true;
                }
            }
        }
        if !self.domain_suffixes.is_empty() {
            if let Ok(guard) = self.dynamic_ips.read() {
                if guard.contains(&ip) {
                    return true;
                }
            }
        }
        false
    }

    fn record_dns_ips(&self, ips: &[Ipv4Addr], bypass_lan: bool) {
        if ips.is_empty() {
            return;
        }
        if let Ok(mut guard) = self.dynamic_ips.write() {
            if guard.len() > 8192 {
                guard.clear();
            }
            for &ip in ips {
                if !is_lan_or_special_v4(ip, bypass_lan) {
                    guard.insert(ip);
                }
            }
        }
    }
}

#[derive(Debug)]
pub struct NativeEngineHandle {
    stop_flag: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    pub app_rule_count: usize,
    pub domain_rule_count: usize,
    pub ip_rule_count: usize,
    pub adapter_count: usize,
    pub relay_port: u16,
    pub driver_version: u32,
    pub proxy_all: bool,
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
#[allow(clippy::too_many_arguments)]
pub fn start_native_engine(
    _proxy_processes: &[String],
    _proxy_domains: &[String],
    _proxy_ips: &[String],
    _direct_processes: &[String],
    _direct_domains: &[String],
    _direct_ips: &[String],
    _socks_port: u16,
    _bypass_lan: bool,
    _block_ipv6: bool,
    _tcp_only: bool,
    _proxy_all: bool,
    _exclude_server_ips: &[Ipv4Addr],
) -> Result<NativeEngineHandle, String> {
    Err("Встроенный движок WinpkFilter поддерживается только на Windows.".to_string())
}

#[cfg(target_os = "windows")]
#[allow(clippy::too_many_arguments)]
pub fn start_native_engine(
    proxy_processes: &[String],
    proxy_domains: &[String],
    proxy_ips: &[String],
    direct_processes: &[String],
    direct_domains: &[String],
    direct_ips: &[String],
    socks_port: u16,
    bypass_lan: bool,
    block_ipv6: bool,
    tcp_only: bool,
    proxy_all: bool,
    exclude_server_ips: &[Ipv4Addr],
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
    let proxy_targets = Arc::new(ProxyTargetSet::new(proxy_domains, proxy_ips));
    let direct_targets = Arc::new(ProxyTargetSet::new(direct_domains, direct_ips));
    let domain_rule_count = proxy_targets.domain_suffixes.len();
    let ip_rule_count = proxy_targets.cidrs.len();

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
    let direct_procs_owned = direct_processes.to_vec();
    let exclude_server_ip_set: HashSet<Ipv4Addr> = exclude_server_ips.iter().copied().collect();
    let stop_for_thread = stop_flag.clone();
    let nat_for_tcp = nat_table.clone();
    let stop_for_tcp = stop_flag.clone();
    let stop_for_udp = stop_flag.clone();
    let stop_for_dns = stop_flag.clone();
    let targets_for_thread = proxy_targets.clone();
    let direct_targets_for_thread = direct_targets.clone();
    let targets_for_udp = proxy_targets.clone();
    let direct_targets_for_udp = direct_targets.clone();
    let targets_for_dns = proxy_targets.clone();
    let direct_targets_for_dns = direct_targets.clone();
    let event_ptrs_usize: Vec<(usize, usize)> = event_handles;

    let worker = std::thread::Builder::new()
        .name("nv-winpkfilter".to_string())
        .spawn(move || {
            // Seed & refresh IPv4 cache: proxy_domains resolve via VPN SOCKS5 TCP DNS (zero ISP DNS leak/poisoning),
            // direct_domains resolve locally.
            let dns_task = if targets_for_dns.has_domains() || direct_targets_for_dns.has_domains() {
                let tset = targets_for_dns.clone();
                let dset = direct_targets_for_dns.clone();
                let sflag = stop_for_dns.clone();
                Some(rt.spawn(async move {
                    loop {
                        // 1. Resolve proxy_domains strictly through VPN SOCKS5
                        for d in tset.domain_suffixes.clone() {
                            if sflag.load(Ordering::Relaxed) {
                                return;
                            }
                            if !d.contains('.') {
                                continue;
                            }
                            let candidates: Vec<String> = if d.starts_with("www.") {
                                vec![d.clone()]
                            } else {
                                vec![d.clone(), format!("www.{}", d)]
                            };
                            for candidate in candidates {
                                let v4s = resolve_ipv4_via_socks5(socks_port, &candidate).await;
                                if !v4s.is_empty() {
                                    tset.record_dns_ips(&v4s, bypass_lan);
                                }
                            }
                        }
                        // 2. Resolve direct_domains locally
                        for d in dset.domain_suffixes.clone() {
                            if sflag.load(Ordering::Relaxed) {
                                return;
                            }
                            if !d.contains('.') {
                                continue;
                            }
                            let candidates: Vec<String> = if d.starts_with("www.") {
                                vec![d.clone()]
                            } else {
                                vec![d.clone(), format!("www.{}", d)]
                            };
                            for candidate in candidates {
                                if let Ok(Ok(addrs)) = tokio::time::timeout(
                                    Duration::from_secs(3),
                                    tokio::net::lookup_host((candidate.as_str(), 443)),
                                )
                                .await
                                {
                                    let v4s: Vec<Ipv4Addr> = addrs
                                        .filter_map(|sa| match sa.ip() {
                                            std::net::IpAddr::V4(ip) => Some(ip),
                                            _ => None,
                                        })
                                        .collect();
                                    dset.record_dns_ips(&v4s, bypass_lan);
                                }
                            }
                        }
                        for _ in 0..120 {
                            if sflag.load(Ordering::Relaxed) {
                                return;
                            }
                            tokio::time::sleep(Duration::from_secs(1)).await;
                        }
                    }
                }))
            } else {
                None
            };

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
                            // Verify both endpoints match the hairpinned NAT tuple so external LAN hosts
                            // cannot hijack or probe the 0.0.0.0 relay socket.
                            let local_ip = client.local_addr().ok().map(|a| a.ip());
                            if peer_addr.ip() != std::net::IpAddr::V4(entry.orig_dst_ip)
                                || local_ip != Some(std::net::IpAddr::V4(entry.app_ip))
                            {
                                continue;
                            }
                            let _ = client.set_nodelay(true);
                            let nat_cleanup = nat_for_tcp.clone();
                            let entry_conn_id = entry.conn_id;
                            tokio::spawn(async move {
                                struct NatEvictGuard {
                                    nat: Arc<Mutex<NatTable>>,
                                    nat_port: u16,
                                    conn_id: u64,
                                }
                                impl Drop for NatEvictGuard {
                                    fn drop(&mut self) {
                                        if let Ok(mut t) = self.nat.lock() {
                                            t.mark_closing_if_conn(self.nat_port, self.conn_id);
                                        }
                                    }
                                }
                                let _evict = NatEvictGuard {
                                    nat: nat_cleanup,
                                    nat_port,
                                    conn_id: entry_conn_id,
                                };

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

                                // Bounded SOCKS5 CONNECT handshake (prevents stalled relay tasks)
                                let hs_ok = tokio::time::timeout(Duration::from_secs(10), async {
                                    if upstream.write_all(&[0x05, 0x01, 0x00]).await.is_err() {
                                        return false;
                                    }
                                    let mut greet_resp = [0u8; 2];
                                    if upstream.read_exact(&mut greet_resp).await.is_err()
                                        || greet_resp[0] != 0x05
                                        || greet_resp[1] != 0x00
                                    {
                                        return false;
                                    }
                                    let mut req = [0u8; 10];
                                    req[0] = 0x05;
                                    req[1] = 0x01; // CONNECT
                                    req[2] = 0x00;
                                    req[3] = 0x01; // IPv4
                                    req[4..8].copy_from_slice(&entry.orig_dst_ip.octets());
                                    req[8..10].copy_from_slice(&entry.orig_dst_port.to_be_bytes());
                                    if upstream.write_all(&req).await.is_err() {
                                        return false;
                                    }
                                    let mut hdr = [0u8; 4];
                                    if upstream.read_exact(&mut hdr).await.is_err()
                                        || hdr[0] != 0x05
                                        || hdr[1] != 0x00
                                    {
                                        return false;
                                    }
                                    let skip_len = match hdr[3] {
                                        0x01 => 4 + 2,
                                        0x04 => 16 + 2,
                                        0x03 => {
                                            let mut l = [0u8; 1];
                                            if upstream.read_exact(&mut l).await.is_err() {
                                                return false;
                                            }
                                            l[0] as usize + 2
                                        }
                                        _ => return false,
                                    };
                                    let mut skip = vec![0u8; skip_len];
                                    upstream.read_exact(&mut skip).await.is_ok()
                                })
                                .await
                                .unwrap_or(false);
                                if !hs_ok {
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
                    last_activity_ms: Arc<AtomicU64>,
                }
                let udp_epoch = Instant::now();
                let now_ms = || udp_epoch.elapsed().as_millis() as u64;
                let mut sessions: HashMap<(Ipv4Addr, u16), UdpSession> = HashMap::new();
                let mut last_gc = Instant::now();

                loop {
                    tokio::select! {
                        maybe_msg = udp_rx.recv() => {
                            let Some(msg) = maybe_msg else { break; };
                            let cur_ms = now_ms();
                            if last_gc.elapsed() > Duration::from_secs(30) {
                                last_gc = Instant::now();
                                sessions.retain(|_, s| {
                                    cur_ms.saturating_sub(s.last_activity_ms.load(Ordering::Relaxed)) < 120_000
                                });
                            }
                            let key = (msg.app_ip, msg.app_port);
                            let pending = if let Some(sess) = sessions.get_mut(&key) {
                                sess.last_activity_ms.store(cur_ms, Ordering::Relaxed);
                                match sess.tx.try_send((msg.dst_ip, msg.dst_port, msg.payload)) {
                                    Ok(()) => continue,
                                    Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {
                                        // Burst overflow: drop this single UDP datagram instead of
                                        // tearing down a live QUIC/HTTP3/game session.
                                        continue;
                                    }
                                    Err(tokio::sync::mpsc::error::TrySendError::Closed(payload)) => {
                                        sessions.remove(&key);
                                        payload
                                    }
                                }
                            } else {
                                (msg.dst_ip, msg.dst_port, msg.payload)
                            };

                            const MAX_UDP_SESSIONS: usize = 512;
                            if sessions.len() >= MAX_UDP_SESSIONS {
                                sessions.retain(|_, s| {
                                    cur_ms.saturating_sub(s.last_activity_ms.load(Ordering::Relaxed)) < 60_000
                                });
                                if sessions.len() >= MAX_UDP_SESSIONS {
                                    if let Some(oldest_key) = sessions
                                        .iter()
                                        .min_by_key(|(_, s)| s.last_activity_ms.load(Ordering::Relaxed))
                                        .map(|(k, _)| *k)
                                    {
                                        sessions.remove(&oldest_key);
                                    }
                                }
                            }

                            let (s_tx, mut s_rx) = mpsc::channel::<(Ipv4Addr, u16, Vec<u8>)>(512);
                            let _ = s_tx.try_send(pending);
                            let last_activity_shared = Arc::new(AtomicU64::new(cur_ms));
                            let last_activity_task = last_activity_shared.clone();
                            let ad_handle = msg.adapter_handle;
                            let app_mac = msg.app_mac;
                            let gw_mac = msg.gw_mac;
                            let app_ip = msg.app_ip;
                            let app_port = msg.app_port;
                            let stop_inner = stop_for_udp.clone();
                            let tx_h = tx_handle.clone();
                            let targets_inner = targets_for_udp.clone();
                            let direct_targets_inner = direct_targets_for_udp.clone();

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
                                let Some(relay_target) = tokio::time::timeout(Duration::from_secs(10), async {
                                    if ctrl.write_all(&[0x05, 0x01, 0x00]).await.is_err() {
                                        return None;
                                    }
                                    let mut g = [0u8; 2];
                                    if ctrl.read_exact(&mut g).await.is_err() || g[0] != 0x05 || g[1] != 0x00 {
                                        return None;
                                    }
                                    // SOCKS5 UDP ASSOCIATE 0.0.0.0:0
                                    let req = [0x05, 0x03, 0x00, 0x01, 0, 0, 0, 0, 0, 0];
                                    if ctrl.write_all(&req).await.is_err() {
                                        return None;
                                    }
                                    let mut hdr = [0u8; 4];
                                    if ctrl.read_exact(&mut hdr).await.is_err() || hdr[0] != 0x05 || hdr[1] != 0x00 {
                                        return None;
                                    }
                                    match hdr[3] {
                                        0x01 => {
                                            let mut b = [0u8; 6];
                                            if ctrl.read_exact(&mut b).await.is_err() {
                                                return None;
                                            }
                                            let ip = Ipv4Addr::new(b[0], b[1], b[2], b[3]);
                                            let ip = if ip.is_unspecified() {
                                                Ipv4Addr::LOCALHOST
                                            } else {
                                                ip
                                            };
                                            let port = u16::from_be_bytes([b[4], b[5]]);
                                            Some(SocketAddr::from((ip, port)))
                                        }
                                        _ => None,
                                    }
                                })
                                .await
                                .ok()
                                .flatten() else {
                                    return;
                                };
                                let Ok(udp_sock) = UdpSocket::bind("127.0.0.1:0").await else {
                                    return;
                                };
                                let _ = udp_sock.connect(relay_target).await;

                                let mut recv_buf = vec![0u8; 2048];
                                let mut send_buf = Vec::with_capacity(1500);
                                let mut ctrl_eof_buf = [0u8; 16];
                                let mut frame_buf = [0u8; MAX_ETHER_FRAME];
                                let mut last_activity = Instant::now();
                                let mut idle_check = tokio::time::interval(Duration::from_secs(2));
                                idle_check.tick().await;

                                loop {
                                    tokio::select! {
                                        ctrl_res = tokio::io::AsyncReadExt::read(&mut ctrl, &mut ctrl_eof_buf) => {
                                            if matches!(ctrl_res, Ok(0) | Err(_)) {
                                                break;
                                            }
                                        }
                                        out = s_rx.recv() => {
                                            let Some((dst_ip, dst_port, payload)) = out else { break; };
                                            last_activity = Instant::now();
                                            last_activity_task.store(udp_epoch.elapsed().as_millis() as u64, Ordering::Relaxed);
                                            send_buf.clear();
                                            send_buf.extend_from_slice(&[0x00, 0x00, 0x00, 0x01]);
                                            send_buf.extend_from_slice(&dst_ip.octets());
                                            send_buf.extend_from_slice(&dst_port.to_be_bytes());
                                            send_buf.extend_from_slice(&payload);
                                            let _ = udp_sock.send(&send_buf).await;
                                        }
                                        inc = udp_sock.recv(&mut recv_buf) => {
                                            let Ok(n) = inc else { break; };
                                            last_activity = Instant::now();
                                            last_activity_task.store(udp_epoch.elapsed().as_millis() as u64, Ordering::Relaxed);
                                            if n < 10 || recv_buf[2] != 0x00 || recv_buf[3] != 0x01 {
                                                continue;
                                            }
                                            let src_ip = Ipv4Addr::new(recv_buf[4], recv_buf[5], recv_buf[6], recv_buf[7]);
                                            let src_port = u16::from_be_bytes([recv_buf[8], recv_buf[9]]);
                                            let payload = &recv_buf[10..n];
                                            // Capture IPv4 A records for matching proxy_domains and direct_domains BEFORE handing reply to the app
                                            if src_port == 53 && (targets_inner.has_domains() || direct_targets_inner.has_domains()) {
                                                if let Some((qname, ips)) = parse_dns_a_records(payload) {
                                                    if targets_inner.has_domains()
                                                        && domain_matches_list(&qname, &targets_inner.domain_suffixes)
                                                    {
                                                        targets_inner.record_dns_ips(&ips, bypass_lan);
                                                    }
                                                    if direct_targets_inner.has_domains()
                                                        && domain_matches_list(&qname, &direct_targets_inner.domain_suffixes)
                                                    {
                                                        direct_targets_inner.record_dns_ips(&ips, bypass_lan);
                                                    }
                                                }
                                            }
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
                                                let mut ibuf = IntermediateBuffer {
                                                    length: frame_len as u32,
                                                    ..Default::default()
                                                };
                                                ibuf.ibuffer[..frame_len].copy_from_slice(&frame_buf[..frame_len]);
                                                let _ = tx_h.send_to_mstcp(ad_handle, &mut ibuf);
                                            }
                                        }
                                        _ = idle_check.tick() => {
                                            if stop_inner.load(Ordering::Relaxed)
                                                || last_activity.elapsed() >= Duration::from_secs(120)
                                            {
                                                break;
                                            }
                                        }
                                    }
                                }
                                drop(ctrl);
                            });

                            sessions.insert(
                                key,
                                UdpSession {
                                    tx: s_tx,
                                    last_activity_ms: last_activity_shared,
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
            let proc_mapper = ProcessSocketMapper::new(
                &proxy_procs_owned,
                &direct_procs_owned,
                true,
                block_ipv6,
            );
            let mut buf = IntermediateBuffer::default();
            let raw_events: Vec<usize> = event_ptrs_usize
                .iter()
                .map(|&(_, ev)| ev)
                .collect();
            // Per-port one-shot miss cooldown so brand-new UDP sockets wait once (<=6ms) to avoid
            // initial-packet VPN bypass and sing-box routing loops, while repeated misses never stall.
            let mut udp4_miss_cooldown: HashMap<(Ipv4Addr, u16), Instant> = HashMap::new();
            let mut udp6_miss_cooldown: HashMap<(Ipv6Addr, u16), Instant> = HashMap::new();
            let mut frag_reassembler = Ipv4FragReassembler::new();

            while !stop_for_thread.load(Ordering::Relaxed) {
                let _signaled = NdisDriver::wait_events(&raw_events, 25);
                if stop_for_thread.load(Ordering::Relaxed) {
                    break;
                }
                for &(ad_handle, ev_usize) in &event_ptrs_usize {
                    if stop_for_thread.load(Ordering::Relaxed) {
                        break;
                    }
                    NdisDriver::reset_event(ev_usize);
                    while !stop_for_thread.load(Ordering::Relaxed)
                        && driver.read_packet(ad_handle, &mut buf)
                    {
                        let pkt_len = buf.length as usize;
                        if buf.device_flags != PACKET_FLAG_ON_SEND
                            || !(ETH_HEADER_LEN + 20..=MAX_ETHER_FRAME).contains(&pkt_len)
                        {
                            driver.send_to_adapter(ad_handle, &mut buf);
                            continue;
                        }

                        let eth_type = u16::from_be_bytes([buf.ibuffer[12], buf.ibuffer[13]]);
                        if eth_type == ETH_TYPE_IPV6 {
                            // IPv6 leak protection in WinpkFilter mode:
                            // Drop outbound public IPv6 TCP/UDP from proxied apps when `block_ipv6` is enabled
                            // so Happy Eyeballs falls back immediately to IPv4 through WinpkFilter -> VPN.
                            if block_ipv6 {
                                if let Some((src_v6, dst_v6, l4_proto, l4_off)) =
                                    parse_ipv6_transport(&buf.ibuffer[..pkt_len])
                                {
                                    if !is_lan_or_special_v6(dst_v6, bypass_lan)
                                        && (l4_proto == IP_PROTO_TCP || l4_proto == IP_PROTO_UDP)
                                        && pkt_len >= l4_off + 4
                                    {
                                        let src_port = u16::from_be_bytes([
                                            buf.ibuffer[l4_off],
                                            buf.ibuffer[l4_off + 1],
                                        ]);
                                        let dst_port = u16::from_be_bytes([
                                            buf.ibuffer[l4_off + 2],
                                            buf.ibuffer[l4_off + 3],
                                        ]);
                                        let verdict_opt = if l4_proto == IP_PROTO_TCP {
                                            let is_v6_syn = pkt_len >= l4_off + 14
                                                && (buf.ibuffer[l4_off + 13] & 0x02) != 0
                                                && (buf.ibuffer[l4_off + 13] & 0x10) == 0;
                                            proc_mapper.classify_tcp6(src_v6, src_port, is_v6_syn)
                                        } else {
                                            let now = Instant::now();
                                            let recently_missed = udp6_miss_cooldown
                                                .get(&(src_v6, src_port))
                                                .map(|t| now.saturating_duration_since(*t) < Duration::from_millis(500))
                                                .unwrap_or(false);
                                            let res = proc_mapper.classify_udp6(
                                                src_v6,
                                                src_port,
                                                dst_port == 53 || !recently_missed,
                                            );
                                            if res.is_none() {
                                                if udp6_miss_cooldown.len() >= 256 {
                                                    udp6_miss_cooldown.retain(|_, t| {
                                                        now.saturating_duration_since(*t) < Duration::from_millis(500)
                                                    });
                                                }
                                                udp6_miss_cooldown.insert((src_v6, src_port), now);
                                            }
                                            res
                                        };
                                        if let Some(verdict) = verdict_opt {
                                            if !verdict.is_direct {
                                                let match_proc = verdict.is_proxy;
                                                let match_all_v6 =
                                                    proxy_all && !match_proc && !verdict.is_vpn_core;
                                                if match_proc || match_all_v6 {
                                                    // Drop IPv6 leak packet silently
                                                    continue;
                                                }
                                            }
                                        } else if proxy_all {
                                            // Unclassified IPv6 packet in proxy_all mode: drop rather than leaking
                                            // (sing-box.exe is already matched above via the one-shot miss wait).
                                            continue;
                                        }
                                    }
                                }
                            }
                            driver.send_to_adapter(ad_handle, &mut buf);
                            continue;
                        }
                        if eth_type != ETH_TYPE_IPV4 {
                            driver.send_to_adapter(ad_handle, &mut buf);
                            continue;
                        }

                        let ip_start = ETH_HEADER_LEN;
                        let version = buf.ibuffer[ip_start] >> 4;
                        let ihl = ((buf.ibuffer[ip_start] & 0x0F) as usize) * 4;
                        if version != 4 || ihl < 20 || pkt_len < ip_start + ihl {
                            driver.send_to_adapter(ad_handle, &mut buf);
                            continue;
                        }

                        let ip_total_len = u16::from_be_bytes([
                            buf.ibuffer[ip_start + 2],
                            buf.ibuffer[ip_start + 3],
                        ]) as usize;
                        let effective_ip_end = (ip_start + ip_total_len).min(pkt_len);
                        let frag_field = u16::from_be_bytes([
                            buf.ibuffer[ip_start + 6],
                            buf.ibuffer[ip_start + 7],
                        ]);
                        let more_fragments = (frag_field & 0x2000) != 0;
                        let frag_offset_bytes = ((frag_field & 0x1FFF) as usize) * 8;
                        let is_fragmented = more_fragments || frag_offset_bytes != 0;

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

                        let l4 = ip_start + ihl;
                        if !is_fragmented && pkt_len < l4 + 8 {
                            driver.send_to_adapter(ad_handle, &mut buf);
                            continue;
                        }

                        let is_udp_dns = proto == IP_PROTO_UDP
                            && frag_offset_bytes == 0
                            && effective_ip_end >= l4 + 8
                            && u16::from_be_bytes([buf.ibuffer[l4 + 2], buf.ibuffer[l4 + 3]]) == 53;

                        // Exempt LAN router DNS (UDP/53 to RFC1918) from `bypass_lan` so proxied apps
                        // and `proxy_domains` do not leak DNS straight to the local router/ISP.
                        if is_lan_or_special_v4(dst_ip, bypass_lan && !is_udp_dns)
                            || exclude_server_ip_set.contains(&dst_ip)
                        {
                            driver.send_to_adapter(ad_handle, &mut buf);
                            continue;
                        }

                        // Handle fragmented IPv4 packets safely without corrupting L4 header parsing
                        // or leaking fragmented UDP datagrams from proxied apps directly to the ISP.
                        if is_fragmented {
                            if proto != IP_PROTO_UDP || effective_ip_end <= l4 {
                                // Never parse non-first TCP/other fragments as L4 headers.
                                if proxy_all && frag_offset_bytes > 0 {
                                    continue;
                                }
                                driver.send_to_adapter(ad_handle, &mut buf);
                                continue;
                            }
                            let ip_id = u16::from_be_bytes([
                                buf.ibuffer[ip_start + 4],
                                buf.ibuffer[ip_start + 5],
                            ]);
                            let frag_payload = &buf.ibuffer[l4..effective_ip_end];
                            let now = Instant::now();
                            frag_reassembler.gc(now);
                            let frag_key = (src_ip, dst_ip, proto, ip_id);

                            let mut computed_decision = None;
                            if frag_offset_bytes == 0 && frag_payload.len() >= 8 {
                                let src_port = u16::from_be_bytes([frag_payload[0], frag_payload[1]]);
                                let dst_port = u16::from_be_bytes([frag_payload[2], frag_payload[3]]);
                                if (tcp_only && dst_port != 53)
                                    || matches!(src_port, 67 | 68)
                                    || matches!(dst_port, 67 | 68)
                                {
                                    computed_decision = Some(FragDecision::Direct);
                                } else {
                                    let recently_missed = udp4_miss_cooldown
                                        .get(&(src_ip, src_port))
                                        .map(|t| now.saturating_duration_since(*t) < Duration::from_millis(500))
                                        .unwrap_or(false);
                                    let verdict_opt = proc_mapper.classify_udp4(
                                        src_ip,
                                        src_port,
                                        dst_port == 53 || !recently_missed,
                                    );
                                    if verdict_opt.is_none() {
                                        udp4_miss_cooldown.insert((src_ip, src_port), now);
                                    }
                                    if let Some(verdict) = verdict_opt {
                                        let udp_body = &frag_payload[8..];
                                        let match_direct_proc = verdict.is_direct;
                                        let match_direct_dns = !match_direct_proc
                                            && dst_port == 53
                                            && direct_targets_for_thread.has_domains()
                                            && parse_dns_qname(udp_body)
                                                .map(|q| {
                                                    domain_matches_list(
                                                        &q,
                                                        &direct_targets_for_thread.domain_suffixes,
                                                    )
                                                })
                                                .unwrap_or(false);
                                        let match_direct_target = !match_direct_proc
                                            && !match_direct_dns
                                            && direct_targets_for_thread.has_ip_or_domain_rules()
                                            && direct_targets_for_thread.matches_ip(dst_ip);
                                        if match_direct_proc || match_direct_dns || match_direct_target {
                                            computed_decision = Some(FragDecision::Direct);
                                        } else {
                                            let match_by_proc = verdict.is_proxy;
                                            let match_by_dns = !match_by_proc
                                                && dst_port == 53
                                                && targets_for_thread.has_domains()
                                                && parse_dns_qname(udp_body)
                                                    .map(|q| {
                                                        domain_matches_list(
                                                            &q,
                                                            &targets_for_thread.domain_suffixes,
                                                        )
                                                    })
                                                    .unwrap_or(false)
                                                && !verdict.is_vpn_core;
                                            let match_by_target = !match_by_proc
                                                && !match_by_dns
                                                && targets_for_thread.has_ip_or_domain_rules()
                                                && targets_for_thread.matches_ip(dst_ip)
                                                && !verdict.is_vpn_core;
                                            let match_all = proxy_all
                                                && !match_by_proc
                                                && !match_by_dns
                                                && !match_by_target
                                                && !verdict.is_vpn_core;
                                            computed_decision = Some(
                                                if match_by_proc
                                                    || match_by_dns
                                                    || match_by_target
                                                    || match_all
                                                {
                                                    FragDecision::Proxy
                                                } else {
                                                    FragDecision::Direct
                                                },
                                            );
                                        }
                                    } else {
                                        // Unknown socket on fragment 0: never leak in proxy_all,
                                        // drop safely instead of forwarding unclassified fragments.
                                        if proxy_all {
                                            continue;
                                        }
                                        computed_decision = Some(FragDecision::Direct);
                                    }
                                }
                            }

                            let mut gw_mac = [0u8; 6];
                            let mut app_mac = [0u8; 6];
                            gw_mac.copy_from_slice(&buf.ibuffer[0..6]);
                            app_mac.copy_from_slice(&buf.ibuffer[6..12]);

                            let entry = frag_reassembler.entries.entry(frag_key).or_insert_with(|| {
                                Ipv4FragEntry {
                                    created_at: now,
                                    decision: FragDecision::Pending,
                                    ad_handle,
                                    gw_mac,
                                    app_mac,
                                    total_len: None,
                                    chunks: Vec::with_capacity(4),
                                    total_buffered: 0,
                                }
                            });
                            if let Some(dec) = computed_decision {
                                entry.decision = dec;
                            }
                            if entry.decision == FragDecision::Direct {
                                driver.send_to_adapter(ad_handle, &mut buf);
                                if !more_fragments {
                                    frag_reassembler.entries.remove(&frag_key);
                                }
                                continue;
                            }
                            // If a non-first fragment arrived for an unknown flow outside proxy_all
                            // with no buffered fragment 0, pass it through only if not proxied.
                            if entry.decision == FragDecision::Pending && !proxy_all && frag_offset_bytes > 0 {
                                frag_reassembler.entries.remove(&frag_key);
                                driver.send_to_adapter(ad_handle, &mut buf);
                                continue;
                            }

                            let frag_end = frag_offset_bytes.saturating_add(frag_payload.len());
                            if frag_end <= MAX_IPV4_REASSEMBLED_BYTES
                                && entry.total_buffered.saturating_add(frag_payload.len())
                                    <= MAX_IPV4_REASSEMBLED_BYTES
                            {
                                entry.chunks.push((frag_offset_bytes, frag_payload.to_vec()));
                                entry.total_buffered += frag_payload.len();
                                if !more_fragments {
                                    entry.total_len = Some(frag_end);
                                }
                                if entry.decision == FragDecision::Proxy {
                                    if let Some(full_udp) = Ipv4FragReassembler::try_assemble(entry) {
                                        let ad_h = entry.ad_handle;
                                        let a_mac = entry.app_mac;
                                        let g_mac = entry.gw_mac;
                                        frag_reassembler.entries.remove(&frag_key);
                                        if full_udp.len() >= 8 {
                                            let src_port = u16::from_be_bytes([full_udp[0], full_udp[1]]);
                                            let dst_port = u16::from_be_bytes([full_udp[2], full_udp[3]]);
                                            let udp_len = u16::from_be_bytes([full_udp[4], full_udp[5]]) as usize;
                                            if udp_len >= 8 && udp_len <= full_udp.len() {
                                                let _ = udp_tx.try_send(UdpOutMsg {
                                                    adapter_handle: ad_h,
                                                    app_mac: a_mac,
                                                    gw_mac: g_mac,
                                                    app_ip: src_ip,
                                                    app_port: src_port,
                                                    dst_ip,
                                                    dst_port,
                                                    payload: full_udp[8..udp_len].to_vec(),
                                                });
                                            }
                                        }
                                    }
                                }
                            } else {
                                frag_reassembler.entries.remove(&frag_key);
                            }
                            continue;
                        }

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
                                    if entry.app_ip == src_ip
                                        && entry.orig_dst_ip == dst_ip
                                        && rewrite_tcp_hairpin(
                                            &mut buf.ibuffer[..pkt_len],
                                            entry.orig_dst_ip,
                                            entry.orig_dst_port,
                                            entry.app_ip,
                                            entry.app_port,
                                        )
                                    {
                                        if (tcp_flags & 0x04) != 0 {
                                            if let Ok(mut t) = nat_table.lock() {
                                                t.remove_by_nat(dst_port);
                                            }
                                        }
                                        driver.send_to_mstcp(ad_handle, &mut buf);
                                        continue;
                                    }
                                }
                                // Never leak unmatched hairpin packets from our local TCP relay onto the physical NIC.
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
                                    if (tcp_flags & 0x04) != 0 {
                                        if let Ok(mut t) = nat_table.lock() {
                                            t.remove_by_nat(nat_port);
                                        }
                                    }
                                    driver.send_to_mstcp(ad_handle, &mut buf);
                                    continue;
                                }
                                driver.send_to_adapter(ad_handle, &mut buf);
                                continue;
                            }

                            // Direction 3: New SYN — single unified process lookup evaluates
                            // Direct exceptions, Proxy app rules, Proxy domain/IP rules, and Proxy-All.
                            if is_syn {
                                let verdict_opt = proc_mapper.classify_tcp4(src_ip, src_port);
                                let Some(verdict) = verdict_opt else {
                                    // Unclassified TCP SYN: drop in proxy_all mode rather than creating
                                    // a sing-box routing loop or leaking (TCP retransmits SYN in ~1s).
                                    if proxy_all {
                                        continue;
                                    }
                                    driver.send_to_adapter(ad_handle, &mut buf);
                                    continue;
                                };
                                let match_direct_target = !verdict.is_direct
                                    && direct_targets_for_thread.has_ip_or_domain_rules()
                                    && direct_targets_for_thread.matches_ip(dst_ip);
                                if verdict.is_direct || match_direct_target {
                                    driver.send_to_adapter(ad_handle, &mut buf);
                                    continue;
                                }

                                let match_by_proc = verdict.is_proxy;
                                let match_by_target = !match_by_proc
                                    && targets_for_thread.has_ip_or_domain_rules()
                                    && targets_for_thread.matches_ip(dst_ip)
                                    && !verdict.is_vpn_core;
                                let match_all = proxy_all
                                    && !match_by_proc
                                    && !match_by_target
                                    && !verdict.is_vpn_core;
                                if match_by_proc || match_by_target || match_all {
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
                            }

                            // Non-matched TCP: straight to physical NIC
                            driver.send_to_adapter(ad_handle, &mut buf);
                            continue;
                        }

                        if proto == IP_PROTO_UDP {
                            let src_port = u16::from_be_bytes([buf.ibuffer[l4], buf.ibuffer[l4 + 1]]);
                            let dst_port = u16::from_be_bytes([buf.ibuffer[l4 + 2], buf.ibuffer[l4 + 3]]);
                            // In tcp_only mode, still intercept DNS (port 53) to prevent host DNS leaks from proxied apps
                            if tcp_only && dst_port != 53 {
                                driver.send_to_adapter(ad_handle, &mut buf);
                                continue;
                            }
                            let udp_len = u16::from_be_bytes([buf.ibuffer[l4 + 4], buf.ibuffer[l4 + 5]]) as usize;
                            // Never intercept DHCP (67/68)
                            if matches!(src_port, 67 | 68) || matches!(dst_port, 67 | 68) {
                                driver.send_to_adapter(ad_handle, &mut buf);
                                continue;
                            }
                            if udp_len >= 8 && l4 + udp_len <= pkt_len {
                                let payload_slice = &buf.ibuffer[l4 + 8..l4 + udp_len];

                                // One-shot brief miss wait (<=6ms) for brand-new UDP sockets prevents both
                                // initial-packet VPN bypass (QUIC/WebRTC/DNS) and sing-box routing loops in proxy_all.
                                let now = Instant::now();
                                let recently_missed = udp4_miss_cooldown
                                    .get(&(src_ip, src_port))
                                    .map(|t| now.saturating_duration_since(*t) < Duration::from_millis(500))
                                    .unwrap_or(false);
                                let verdict_opt = proc_mapper.classify_udp4(
                                    src_ip,
                                    src_port,
                                    dst_port == 53 || !recently_missed,
                                );
                                let Some(verdict) = verdict_opt else {
                                    if udp4_miss_cooldown.len() >= 512 {
                                        udp4_miss_cooldown.retain(|_, t| {
                                            now.saturating_duration_since(*t) < Duration::from_millis(500)
                                        });
                                    }
                                    udp4_miss_cooldown.insert((src_ip, src_port), now);
                                    // Never feed unclassified UDP into sing-box SOCKS5 (prevents routing loop)
                                    // and never leak unclassified UDP directly to ISP in proxy_all mode.
                                    if proxy_all {
                                        continue;
                                    }
                                    driver.send_to_adapter(ad_handle, &mut buf);
                                    continue;
                                };

                                // Explicit Direct exceptions (process, direct DNS, or direct IP/domain) bypass VPN
                                let match_direct_proc = verdict.is_direct;
                                let match_direct_dns = !match_direct_proc
                                    && dst_port == 53
                                    && direct_targets_for_thread.has_domains()
                                    && parse_dns_qname(payload_slice)
                                        .map(|q| {
                                            domain_matches_list(
                                                &q,
                                                &direct_targets_for_thread.domain_suffixes,
                                            )
                                        })
                                        .unwrap_or(false);
                                let match_direct_target = !match_direct_proc
                                    && !match_direct_dns
                                    && direct_targets_for_thread.has_ip_or_domain_rules()
                                    && direct_targets_for_thread.matches_ip(dst_ip);
                                if match_direct_proc || match_direct_dns || match_direct_target {
                                    driver.send_to_adapter(ad_handle, &mut buf);
                                    continue;
                                }

                                let match_by_proc = verdict.is_proxy;
                                let match_by_dns = !match_by_proc
                                    && dst_port == 53
                                    && targets_for_thread.has_domains()
                                    && parse_dns_qname(payload_slice)
                                        .map(|q| {
                                            domain_matches_list(
                                                &q,
                                                &targets_for_thread.domain_suffixes,
                                            )
                                        })
                                        .unwrap_or(false)
                                    && !verdict.is_vpn_core;
                                let match_by_target = !match_by_proc
                                    && !match_by_dns
                                    && targets_for_thread.has_ip_or_domain_rules()
                                    && targets_for_thread.matches_ip(dst_ip)
                                    && !verdict.is_vpn_core;
                                let match_all = proxy_all
                                    && !match_by_proc
                                    && !match_by_dns
                                    && !match_by_target
                                    && !verdict.is_vpn_core;
                                if match_by_proc || match_by_dns || match_by_target || match_all {
                                    let mut gw_mac = [0u8; 6];
                                    let mut app_mac = [0u8; 6];
                                    gw_mac.copy_from_slice(&buf.ibuffer[0..6]);
                                    app_mac.copy_from_slice(&buf.ibuffer[6..12]);
                                    let payload = payload_slice.to_vec();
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
                        }

                        // Everything else (non-matched UDP, ICMP, etc.) untouched
                        driver.send_to_adapter(ad_handle, &mut buf);
                    }
                }
            }

            // CRITICAL shutdown ordering: restore pass-through modes BEFORE tearing down driver handle,
            // and abort async relay tasks before dropping Tokio runtime so no dangling tx_handle remains.
            driver.reset_all_modes();
            if let Some(dt) = dns_task {
                dt.abort();
            }
            tcp_task.abort();
            udp_task.abort();
            rt.shutdown_timeout(Duration::from_millis(150));
            drop(driver);
        })
        .map_err(|e| format!("Не удалось создать поток WinpkFilter: {}", e))?;

    Ok(NativeEngineHandle {
        stop_flag,
        worker: Some(worker),
        app_rule_count,
        domain_rule_count,
        ip_rule_count,
        adapter_count,
        relay_port,
        driver_version,
        proxy_all,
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
    fn test_domain_and_dns_parsing() {
        assert_eq!(normalize_domain_suffix("*.Bungie.net/"), Some("bungie.net".to_string()));
        assert_eq!(normalize_domain_suffix("https://deadorbit.net/path"), Some("deadorbit.net".to_string()));
        assert_eq!(normalize_domain_suffix("1.2.3.4"), None);
        let list = vec!["bungie.net".to_string()];
        assert!(domain_matches_list("bungie.net", &list));
        assert!(domain_matches_list("api.bungie.net", &list));
        assert!(!domain_matches_list("notbungie.net", &list));

        let query: Vec<u8> = vec![
            0x12, 0x34, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            3, b'a', b'p', b'i', 6, b'b', b'u', b'n', b'g', b'i', b'e', 3, b'n', b'e', b't', 0,
            0x00, 0x01, 0x00, 0x01,
        ];
        assert_eq!(parse_dns_qname(&query), Some("api.bungie.net".to_string()));
        assert_eq!(parse_dns_a_records(&query), None);

        let mut resp = query.clone();
        resp[2] = 0x81;
        resp[3] = 0x80;
        resp[7] = 0x01; // ANCOUNT = 1
        resp.extend_from_slice(&[
            0xC0, 0x0C, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x3C, 0x00, 0x04,
            104, 18, 22, 33,
        ]);
        let (qname, ips) = parse_dns_a_records(&resp).unwrap();
        assert_eq!(qname, "api.bungie.net");
        assert_eq!(ips, vec![Ipv4Addr::new(104, 18, 22, 33)]);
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
