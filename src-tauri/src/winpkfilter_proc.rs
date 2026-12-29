//! Fast background-refreshed Windows process-to-socket mapper using `iphlpapi.dll`
//! (`GetExtendedTcpTable` / `GetExtendedUdpTable`) and `kernel32.dll`
//! (`QueryFullProcessImageNameW` + `CreateToolhelp32Snapshot` for `includeChildren`).
//!
//! Architecture:
//! - Single unified mapper evaluates both `proxy` and `direct` process rules plus VPN-core
//!   self-exclusion against ONE Windows TCP/UDP/Process snapshot.
//! - All Win32 table scans run on a dedicated background thread (`nv-wpf-proc-refresh`) that
//!   publishes immutable `Arc<SocketTableSnapshot>` snapshots via `RwLock`, keeping the hot
//!   packet-forwarding thread free of blocking OS API calls and gaming UDP micro-stutters.
//! - Uses strict `(local_ip, local_port)` lookups (plus `(0.0.0.0, port)` / `(::, port)`
//!   wildcard bind lookup for UDP) with NO port-only fallback, eliminating cross-interface
//!   and localhost PID collisions.

use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::singbox::collect_exe_in_dir;

#[cfg(target_os = "windows")]
mod win32 {
    use std::ffi::c_void;

    pub const AF_INET: u32 = 2;
    pub const AF_INET6: u32 = 23;
    pub const TCP_TABLE_OWNER_PID_ALL: u32 = 5;
    pub const UDP_TABLE_OWNER_PID: u32 = 1;
    pub const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    pub const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    pub const INVALID_HANDLE_VALUE: isize = -1;

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct MibTcpRowOwnerPid {
        pub state: u32,
        pub local_addr: u32,
        pub local_port: u32,
        pub remote_addr: u32,
        pub remote_port: u32,
        pub owning_pid: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct MibTcp6RowOwnerPid {
        pub local_addr: [u8; 16],
        pub local_scope_id: u32,
        pub local_port: u32,
        pub remote_addr: [u8; 16],
        pub remote_scope_id: u32,
        pub remote_port: u32,
        pub state: u32,
        pub owning_pid: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct MibUdpRowOwnerPid {
        pub local_addr: u32,
        pub local_port: u32,
        pub owning_pid: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct MibUdp6RowOwnerPid {
        pub local_addr: [u8; 16],
        pub local_scope_id: u32,
        pub local_port: u32,
        pub owning_pid: u32,
    }

    #[repr(C)]
    pub struct ProcessEntry32W {
        pub dw_size: u32,
        pub cnt_usage: u32,
        pub th32_process_id: u32,
        pub th32_default_heap_id: usize,
        pub th32_module_id: u32,
        pub cnt_threads: u32,
        pub th32_parent_process_id: u32,
        pub pc_pri_class_base: i32,
        pub dw_flags: u32,
        pub sz_exe_file: [u16; 260],
    }

    #[link(name = "iphlpapi")]
    extern "system" {
        pub fn GetExtendedTcpTable(
            p_tcp_table: *mut u8,
            pdw_size: *mut u32,
            b_order: i32,
            ul_af: u32,
            table_class: i32,
            reserved: u32,
        ) -> u32;

        pub fn GetExtendedUdpTable(
            p_udp_table: *mut c_void,
            pdw_size: *mut u32,
            b_order: i32,
            ul_af: u32,
            table_class: u32,
            reserved: u32,
        ) -> u32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn OpenProcess(
            dw_desired_access: u32,
            b_inherit_handle: i32,
            dw_process_id: u32,
        ) -> *mut c_void;

        pub fn QueryFullProcessImageNameW(
            h_process: *mut c_void,
            dw_flags: u32,
            lp_exe_name: *mut u16,
            lpdw_size: *mut u32,
        ) -> i32;

        pub fn CreateToolhelp32Snapshot(dw_flags: u32, th32_process_id: u32) -> *mut c_void;
        pub fn Process32FirstW(h_snapshot: *mut c_void, lppe: *mut ProcessEntry32W) -> i32;
        pub fn Process32NextW(h_snapshot: *mut c_void, lppe: *mut ProcessEntry32W) -> i32;
        pub fn CloseHandle(h_object: *mut c_void) -> i32;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProcVerdict {
    pub is_proxy: bool,
    pub is_direct: bool,
    pub is_vpn_core: bool,
}

#[derive(Clone, Debug)]
struct MatchRule {
    names_lower: HashSet<String>,
    paths_lower: HashSet<String>,
    dirs_lower: Vec<String>,
}

impl MatchRule {
    fn from_entries(raw_entries: &[String]) -> Self {
        let mut names_lower = HashSet::new();
        let mut paths_lower = HashSet::new();
        let mut dirs_lower: Vec<String> = Vec::new();

        let mut push_dir = |dir_raw: &str| {
            let mut d = dir_raw
                .trim()
                .trim_matches('"')
                .trim()
                .to_ascii_lowercase()
                .replace('/', "\\");
            while d.ends_with('\\') {
                d.pop();
            }
            if !d.is_empty() {
                d.push('\\');
                if !dirs_lower.iter().any(|x| x == &d) {
                    dirs_lower.push(d);
                }
            }
        };

        let mut push_entry = |entry: &str| {
            let cleaned = entry.trim().trim_matches('"').trim();
            if cleaned.is_empty() {
                return;
            }
            let lower = cleaned.to_ascii_lowercase().replace('/', "\\");
            if lower.contains('\\') {
                // Full path rule matches strictly by full path (avoid over-matching unrelated binaries with the same basename)
                if let Some(base) = Path::new(cleaned).file_name().and_then(|s| s.to_str()) {
                    let b = base.to_ascii_lowercase();
                    if !is_never_match_exe(&b) {
                        paths_lower.insert(lower);
                    }
                }
            } else {
                let with_ext = if lower.ends_with(".exe") {
                    lower
                } else {
                    format!("{}.exe", lower)
                };
                if !is_never_match_exe(&with_ext) {
                    names_lower.insert(with_ext);
                }
            }
        };

        for raw in raw_entries {
            let cleaned = raw.trim().trim_matches('"').trim();
            if cleaned.is_empty() {
                continue;
            }
            let p = Path::new(cleaned);
            let lower = cleaned.to_ascii_lowercase().replace('/', "\\");
            let looks_like_dir = p.is_dir() || (lower.contains('\\') && !lower.ends_with(".exe"));
            if looks_like_dir {
                // Prefix match catches binaries dynamically created inside the folder after VPN start
                // (e.g. BattlEye's BEService_x64.exe inside C:\Program Files (x86)\Common Files\BattlEye).
                push_dir(cleaned);
                if p.is_dir() {
                    let mut exes = Vec::new();
                    collect_exe_in_dir(p, 0, &mut exes);
                    for exe in exes {
                        push_entry(&exe);
                    }
                }
            } else {
                push_entry(cleaned);
            }
        }

        Self {
            names_lower,
            paths_lower,
            dirs_lower,
        }
    }

    fn is_empty(&self) -> bool {
        self.names_lower.is_empty() && self.paths_lower.is_empty() && self.dirs_lower.is_empty()
    }

    fn needs_full_path(&self) -> bool {
        !self.paths_lower.is_empty() || !self.dirs_lower.is_empty()
    }

    fn matches_image(&self, exe_name_lower: &str, full_path_lower: &str) -> bool {
        if is_never_match_exe(exe_name_lower) {
            return false;
        }
        if self.names_lower.contains(exe_name_lower) {
            return true;
        }
        if !full_path_lower.is_empty() {
            if self.paths_lower.contains(full_path_lower) {
                return true;
            }
            if self.dirs_lower.iter().any(|d| full_path_lower.starts_with(d)) {
                return true;
            }
        }
        false
    }
}

pub fn is_never_match_exe(name_lower: &str) -> bool {
    matches!(
        name_lower,
        "sing-box.exe"
            | "neuroveil.exe"
            | "neuroveil-vpn-v2.exe"
            | "neuroveil-admin.exe"
            | "proxifyre.exe"
            | "system"
            | "idle"
    )
}

#[derive(Default)]
struct SocketTableSnapshot {
    tcp_v4: HashMap<(u32, u16), ProcVerdict>,
    udp_v4: HashMap<(u32, u16), ProcVerdict>,
    tcp_v6: HashMap<([u8; 16], u16), ProcVerdict>,
    udp_v6: HashMap<([u8; 16], u16), ProcVerdict>,
    tcp_gen: u64,
    udp_gen: u64,
    tcp6_gen: u64,
    udp6_gen: u64,
}

#[derive(Default)]
struct RefreshSignals {
    want_tcp: bool,
    want_udp: bool,
    want_tcp6: bool,
    want_udp6: bool,
}

struct SharedState {
    snapshot: RwLock<Arc<SocketTableSnapshot>>,
    req_lock: Mutex<RefreshSignals>,
    req_cv: Condvar,
    done_lock: Mutex<(u64, u64, u64, u64)>,
    done_cv: Condvar,
    stop: AtomicBool,
}

struct BackgroundScanner {
    proxy_rule: Arc<MatchRule>,
    direct_rule: Arc<MatchRule>,
    include_children: bool,
    track_ipv6: bool,
    self_pid: u32,
    pid_verdicts: HashMap<u32, ProcVerdict>,
    pid_parent: HashMap<u32, u32>,
    pid_exe_lower: HashMap<u32, String>,
    pid_full_path_cache: HashMap<u32, Option<String>>,
    last_snap_refresh: Instant,
    last_pid_clear: Instant,
    last_tcp_refresh: Instant,
    last_udp_refresh: Instant,
    last_tcp6_refresh: Instant,
    last_udp6_refresh: Instant,
    tcp_buf: Vec<u8>,
    udp_buf: Vec<u8>,
    tcp6_buf: Vec<u8>,
    udp6_buf: Vec<u8>,
    tcp_v4: HashMap<(u32, u16), ProcVerdict>,
    udp_v4: HashMap<(u32, u16), ProcVerdict>,
    tcp_v6: HashMap<([u8; 16], u16), ProcVerdict>,
    udp_v6: HashMap<([u8; 16], u16), ProcVerdict>,
    tcp_gen: u64,
    udp_gen: u64,
    tcp6_gen: u64,
    udp6_gen: u64,
}

impl BackgroundScanner {
    fn new(
        proxy_rule: MatchRule,
        direct_rule: MatchRule,
        include_children: bool,
        track_ipv6: bool,
    ) -> Self {
        let past = Instant::now()
            .checked_sub(Duration::from_secs(10))
            .unwrap_or_else(Instant::now);
        Self {
            proxy_rule: Arc::new(proxy_rule),
            direct_rule: Arc::new(direct_rule),
            include_children,
            track_ipv6,
            self_pid: std::process::id(),
            pid_verdicts: HashMap::with_capacity(256),
            pid_parent: HashMap::with_capacity(256),
            pid_exe_lower: HashMap::with_capacity(256),
            pid_full_path_cache: HashMap::with_capacity(128),
            last_snap_refresh: past,
            last_pid_clear: past,
            last_tcp_refresh: past,
            last_udp_refresh: past,
            last_tcp6_refresh: past,
            last_udp6_refresh: past,
            tcp_buf: Vec::with_capacity(64 * 1024),
            udp_buf: Vec::with_capacity(32 * 1024),
            tcp6_buf: Vec::new(),
            udp6_buf: Vec::new(),
            tcp_v4: HashMap::with_capacity(512),
            udp_v4: HashMap::with_capacity(256),
            tcp_v6: HashMap::new(),
            udp_v6: HashMap::new(),
            tcp_gen: 0,
            udp_gen: 0,
            tcp6_gen: 0,
            udp6_gen: 0,
        }
    }

    fn build_snapshot(&self) -> Arc<SocketTableSnapshot> {
        Arc::new(SocketTableSnapshot {
            tcp_v4: self.tcp_v4.clone(),
            udp_v4: self.udp_v4.clone(),
            tcp_v6: self.tcp_v6.clone(),
            udp_v6: self.udp_v6.clone(),
            tcp_gen: self.tcp_gen,
            udp_gen: self.udp_gen,
            tcp6_gen: self.tcp6_gen,
            udp6_gen: self.udp6_gen,
        })
    }

    fn refresh_all(&mut self) {
        self.refresh_process_snapshot();
        self.refresh_tcp_v4();
        self.refresh_udp_v4();
        if self.track_ipv6 {
            self.refresh_tcp_v6();
            self.refresh_udp_v6();
        }
    }

    fn ensure_process_snapshot_for_pid(&mut self, pid: u32) {
        if self.pid_exe_lower.is_empty()
            || self.last_snap_refresh.elapsed() >= Duration::from_secs(3)
            || (!self.pid_exe_lower.contains_key(&pid)
                && self.last_snap_refresh.elapsed() >= Duration::from_millis(150))
        {
            self.refresh_process_snapshot();
        }
    }

    fn verdict_for_pid(&mut self, pid: u32) -> ProcVerdict {
        if pid == 0 || pid == 4 {
            return ProcVerdict::default();
        }
        if pid == self.self_pid {
            return ProcVerdict {
                is_proxy: false,
                is_direct: false,
                is_vpn_core: true,
            };
        }
        if self.last_pid_clear.elapsed() >= Duration::from_secs(5) {
            self.pid_verdicts.clear();
            self.pid_full_path_cache.clear();
            self.last_pid_clear = Instant::now();
            self.refresh_process_snapshot();
        }
        if let Some(&cached) = self.pid_verdicts.get(&pid) {
            return cached;
        }
        self.ensure_process_snapshot_for_pid(pid);

        let is_vpn_core = self.pid_is_vpn_core_uncached(pid);
        let (is_proxy, is_direct) = if is_vpn_core {
            (false, false)
        } else {
            let p = if self.proxy_rule.is_empty() {
                false
            } else {
                let rule = Arc::clone(&self.proxy_rule);
                self.pid_matches_rule(pid, &rule)
            };
            let d = if self.direct_rule.is_empty() {
                false
            } else {
                let rule = Arc::clone(&self.direct_rule);
                self.pid_matches_rule(pid, &rule)
            };
            (p, d)
        };

        let verdict = ProcVerdict {
            is_proxy,
            is_direct,
            is_vpn_core,
        };
        if self.pid_verdicts.len() > 2048 {
            self.pid_verdicts.clear();
        }
        self.pid_verdicts.insert(pid, verdict);
        verdict
    }

    fn pid_is_vpn_core_uncached(&mut self, pid: u32) -> bool {
        if let Some(name) = self.pid_exe_lower.get(&pid) {
            return is_never_match_exe(name);
        }
        self.query_full_path_cached(pid)
            .and_then(|full| {
                Path::new(&full)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(|s| is_never_match_exe(s))
            })
            .unwrap_or(false)
    }

    fn pid_matches_rule(&mut self, pid: u32, rule: &MatchRule) -> bool {
        if self.pid_direct_match(rule, pid) {
            return true;
        }
        if self.include_children {
            let mut cur = pid;
            for _ in 0..8 {
                if let Some(&ppid) = self.pid_parent.get(&cur) {
                    if ppid == 0 || ppid == 4 || ppid == cur || ppid == self.self_pid {
                        break;
                    }
                    if self.pid_direct_match(rule, ppid) {
                        return true;
                    }
                    cur = ppid;
                } else {
                    break;
                }
            }
        }
        false
    }

    fn pid_direct_match(&mut self, rule: &MatchRule, pid: u32) -> bool {
        // Prefer exe name from CreateToolhelp32Snapshot first: avoids OpenProcess on
        // anti-cheat protected processes (e.g. BEService.exe, DayZ_x64.exe, destiny2.exe).
        if let Some(name) = self.pid_exe_lower.get(&pid) {
            if is_never_match_exe(name) {
                return false;
            }
            if rule.names_lower.contains(name) {
                return true;
            }
            if !rule.needs_full_path() {
                return false;
            }
        }
        let Some(full_lower) = self.query_full_path_cached(pid) else {
            return false;
        };
        let name_lower = Path::new(&full_lower)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        rule.matches_image(name_lower, &full_lower)
    }

    #[cfg(not(target_os = "windows"))]
    fn query_full_path_cached(&mut self, _pid: u32) -> Option<String> {
        None
    }

    #[cfg(target_os = "windows")]
    fn query_full_path_cached(&mut self, pid: u32) -> Option<String> {
        if let Some(cached) = self.pid_full_path_cache.get(&pid) {
            return cached.clone();
        }
        let h = unsafe { win32::OpenProcess(win32::PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        let res = if h.is_null() {
            None
        } else {
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = unsafe {
                win32::QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len)
            };
            unsafe {
                win32::CloseHandle(h);
            }
            if ok == 0 || len == 0 {
                None
            } else {
                Some(
                    String::from_utf16_lossy(&buf[..len as usize])
                        .to_ascii_lowercase()
                        .replace('/', "\\"),
                )
            }
        };
        if self.pid_full_path_cache.len() > 1024 {
            self.pid_full_path_cache.clear();
        }
        self.pid_full_path_cache.insert(pid, res.clone());
        res
    }

    #[cfg(not(target_os = "windows"))]
    fn refresh_process_snapshot(&mut self) {
        self.last_snap_refresh = Instant::now();
    }

    #[cfg(target_os = "windows")]
    fn refresh_process_snapshot(&mut self) {
        self.last_snap_refresh = Instant::now();
        self.pid_parent.clear();
        self.pid_exe_lower.clear();
        let snap = unsafe { win32::CreateToolhelp32Snapshot(win32::TH32CS_SNAPPROCESS, 0) };
        if snap.is_null() || snap as isize == win32::INVALID_HANDLE_VALUE {
            return;
        }
        let mut entry: win32::ProcessEntry32W = unsafe { std::mem::zeroed() };
        entry.dw_size = std::mem::size_of::<win32::ProcessEntry32W>() as u32;
        if unsafe { win32::Process32FirstW(snap, &mut entry) } != 0 {
            loop {
                self.pid_parent
                    .insert(entry.th32_process_id, entry.th32_parent_process_id);
                let nul = entry
                    .sz_exe_file
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.sz_exe_file.len());
                if nul > 0 {
                    let name_lower = String::from_utf16_lossy(&entry.sz_exe_file[..nul])
                        .to_ascii_lowercase();
                    self.pid_exe_lower.insert(entry.th32_process_id, name_lower);
                }
                if unsafe { win32::Process32NextW(snap, &mut entry) } == 0 {
                    break;
                }
            }
        }
        unsafe {
            win32::CloseHandle(snap);
        }
    }

    #[cfg(not(target_os = "windows"))]
    fn refresh_tcp_v4(&mut self) {
        self.last_tcp_refresh = Instant::now();
        self.tcp_gen = self.tcp_gen.wrapping_add(1);
    }

    #[cfg(target_os = "windows")]
    fn refresh_tcp_v4(&mut self) {
        const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
        self.last_tcp_refresh = Instant::now();
        let mut size: u32 = self.tcp_buf.len() as u32;
        let mut ok = false;
        for attempt in 0..4 {
            if size == 0 || attempt > 0 {
                let target = (size as usize).max(16 * 1024).saturating_add(4096);
                if self.tcp_buf.len() < target {
                    self.tcp_buf.resize(target, 0);
                }
                size = self.tcp_buf.len() as u32;
            }
            let res = unsafe {
                win32::GetExtendedTcpTable(
                    self.tcp_buf.as_mut_ptr(),
                    &mut size,
                    0,
                    win32::AF_INET,
                    win32::TCP_TABLE_OWNER_PID_ALL as i32,
                    0,
                )
            };
            if res == 0 {
                ok = true;
                break;
            }
            if res != ERROR_INSUFFICIENT_BUFFER {
                return;
            }
        }
        if !ok || self.tcp_buf.len() < 4 {
            return;
        }

        let count = u32::from_ne_bytes([
            self.tcp_buf[0],
            self.tcp_buf[1],
            self.tcp_buf[2],
            self.tcp_buf[3],
        ]) as usize;
        let row_size = std::mem::size_of::<win32::MibTcpRowOwnerPid>();
        let max_rows = (self.tcp_buf.len().saturating_sub(4)) / row_size;
        let n = count.min(max_rows);
        let mut raw_rows = Vec::with_capacity(n);
        let rows_ptr = self.tcp_buf.as_ptr().wrapping_add(4) as *const win32::MibTcpRowOwnerPid;
        for i in 0..n {
            let row = unsafe { std::ptr::read_unaligned(rows_ptr.add(i)) };
            let port = u16::from_be((row.local_port & 0xFFFF) as u16);
            raw_rows.push((row.local_addr, port, row.owning_pid));
        }

        self.tcp_v4.clear();
        for (addr, port, pid) in raw_rows {
            let v = self.verdict_for_pid(pid);
            self.tcp_v4.insert((addr, port), v);
        }
        self.tcp_gen = self.tcp_gen.wrapping_add(1);
    }

    #[cfg(not(target_os = "windows"))]
    fn refresh_udp_v4(&mut self) {
        self.last_udp_refresh = Instant::now();
        self.udp_gen = self.udp_gen.wrapping_add(1);
    }

    #[cfg(target_os = "windows")]
    fn refresh_udp_v4(&mut self) {
        use std::ffi::c_void;
        const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
        self.last_udp_refresh = Instant::now();
        let mut size: u32 = self.udp_buf.len() as u32;
        let mut ok = false;
        for attempt in 0..4 {
            if size == 0 || attempt > 0 {
                let target = (size as usize).max(8 * 1024).saturating_add(4096);
                if self.udp_buf.len() < target {
                    self.udp_buf.resize(target, 0);
                }
                size = self.udp_buf.len() as u32;
            }
            let res = unsafe {
                win32::GetExtendedUdpTable(
                    self.udp_buf.as_mut_ptr() as *mut c_void,
                    &mut size,
                    0,
                    win32::AF_INET,
                    win32::UDP_TABLE_OWNER_PID,
                    0,
                )
            };
            if res == 0 {
                ok = true;
                break;
            }
            if res != ERROR_INSUFFICIENT_BUFFER {
                return;
            }
        }
        if !ok || self.udp_buf.len() < 4 {
            return;
        }

        let count = u32::from_ne_bytes([
            self.udp_buf[0],
            self.udp_buf[1],
            self.udp_buf[2],
            self.udp_buf[3],
        ]) as usize;
        let row_size = std::mem::size_of::<win32::MibUdpRowOwnerPid>();
        let max_rows = (self.udp_buf.len().saturating_sub(4)) / row_size;
        let n = count.min(max_rows);
        let mut raw_rows = Vec::with_capacity(n);
        let rows_ptr = self.udp_buf.as_ptr().wrapping_add(4) as *const win32::MibUdpRowOwnerPid;
        for i in 0..n {
            let row = unsafe { std::ptr::read_unaligned(rows_ptr.add(i)) };
            let port = u16::from_be((row.local_port & 0xFFFF) as u16);
            raw_rows.push((row.local_addr, port, row.owning_pid));
        }

        self.udp_v4.clear();
        for (addr, port, pid) in raw_rows {
            let v = self.verdict_for_pid(pid);
            self.udp_v4.insert((addr, port), v);
        }
        self.udp_gen = self.udp_gen.wrapping_add(1);
    }

    #[cfg(not(target_os = "windows"))]
    fn refresh_tcp_v6(&mut self) {
        self.last_tcp6_refresh = Instant::now();
        self.tcp6_gen = self.tcp6_gen.wrapping_add(1);
    }

    #[cfg(target_os = "windows")]
    fn refresh_tcp_v6(&mut self) {
        const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
        self.last_tcp6_refresh = Instant::now();
        let mut size: u32 = self.tcp6_buf.len() as u32;
        let mut ok = false;
        for attempt in 0..4 {
            if size == 0 || attempt > 0 {
                let target = (size as usize).max(16 * 1024).saturating_add(4096);
                if self.tcp6_buf.len() < target {
                    self.tcp6_buf.resize(target, 0);
                }
                size = self.tcp6_buf.len() as u32;
            }
            let res = unsafe {
                win32::GetExtendedTcpTable(
                    self.tcp6_buf.as_mut_ptr(),
                    &mut size,
                    0,
                    win32::AF_INET6,
                    win32::TCP_TABLE_OWNER_PID_ALL as i32,
                    0,
                )
            };
            if res == 0 {
                ok = true;
                break;
            }
            if res != ERROR_INSUFFICIENT_BUFFER {
                return;
            }
        }
        if !ok || self.tcp6_buf.len() < 4 {
            return;
        }

        let count = u32::from_ne_bytes([
            self.tcp6_buf[0],
            self.tcp6_buf[1],
            self.tcp6_buf[2],
            self.tcp6_buf[3],
        ]) as usize;
        let row_size = std::mem::size_of::<win32::MibTcp6RowOwnerPid>();
        let max_rows = (self.tcp6_buf.len().saturating_sub(4)) / row_size;
        let n = count.min(max_rows);
        let mut raw_rows = Vec::with_capacity(n);
        let rows_ptr = self.tcp6_buf.as_ptr().wrapping_add(4) as *const win32::MibTcp6RowOwnerPid;
        for i in 0..n {
            let row = unsafe { std::ptr::read_unaligned(rows_ptr.add(i)) };
            let port = u16::from_be((row.local_port & 0xFFFF) as u16);
            raw_rows.push((row.local_addr, port, row.owning_pid));
        }

        self.tcp_v6.clear();
        for (addr, port, pid) in raw_rows {
            let v = self.verdict_for_pid(pid);
            self.tcp_v6.insert((addr, port), v);
        }
        self.tcp6_gen = self.tcp6_gen.wrapping_add(1);
    }

    #[cfg(not(target_os = "windows"))]
    fn refresh_udp_v6(&mut self) {
        self.last_udp6_refresh = Instant::now();
        self.udp6_gen = self.udp6_gen.wrapping_add(1);
    }

    #[cfg(target_os = "windows")]
    fn refresh_udp_v6(&mut self) {
        use std::ffi::c_void;
        const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
        self.last_udp6_refresh = Instant::now();
        let mut size: u32 = self.udp6_buf.len() as u32;
        let mut ok = false;
        for attempt in 0..4 {
            if size == 0 || attempt > 0 {
                let target = (size as usize).max(8 * 1024).saturating_add(4096);
                if self.udp6_buf.len() < target {
                    self.udp6_buf.resize(target, 0);
                }
                size = self.udp6_buf.len() as u32;
            }
            let res = unsafe {
                win32::GetExtendedUdpTable(
                    self.udp6_buf.as_mut_ptr() as *mut c_void,
                    &mut size,
                    0,
                    win32::AF_INET6,
                    win32::UDP_TABLE_OWNER_PID,
                    0,
                )
            };
            if res == 0 {
                ok = true;
                break;
            }
            if res != ERROR_INSUFFICIENT_BUFFER {
                return;
            }
        }
        if !ok || self.udp6_buf.len() < 4 {
            return;
        }

        let count = u32::from_ne_bytes([
            self.udp6_buf[0],
            self.udp6_buf[1],
            self.udp6_buf[2],
            self.udp6_buf[3],
        ]) as usize;
        let row_size = std::mem::size_of::<win32::MibUdp6RowOwnerPid>();
        let max_rows = (self.udp6_buf.len().saturating_sub(4)) / row_size;
        let n = count.min(max_rows);
        let mut raw_rows = Vec::with_capacity(n);
        let rows_ptr = self.udp6_buf.as_ptr().wrapping_add(4) as *const win32::MibUdp6RowOwnerPid;
        for i in 0..n {
            let row = unsafe { std::ptr::read_unaligned(rows_ptr.add(i)) };
            let port = u16::from_be((row.local_port & 0xFFFF) as u16);
            raw_rows.push((row.local_addr, port, row.owning_pid));
        }

        self.udp_v6.clear();
        for (addr, port, pid) in raw_rows {
            let v = self.verdict_for_pid(pid);
            self.udp_v6.insert((addr, port), v);
        }
        self.udp6_gen = self.udp6_gen.wrapping_add(1);
    }
}

pub struct ProcessSocketMapper {
    shared: Arc<SharedState>,
    has_proxy_rules: bool,
    has_direct_rules: bool,
    refresher: Option<JoinHandle<()>>,
}

impl ProcessSocketMapper {
    pub fn new(
        proxy_entries: &[String],
        direct_entries: &[String],
        include_children: bool,
        track_ipv6: bool,
    ) -> Self {
        let proxy_rule = MatchRule::from_entries(proxy_entries);
        let direct_rule = MatchRule::from_entries(direct_entries);
        let has_proxy_rules = !proxy_rule.is_empty();
        let has_direct_rules = !direct_rule.is_empty();

        let mut scanner = BackgroundScanner::new(
            proxy_rule,
            direct_rule,
            include_children,
            track_ipv6,
        );
        // Perform one initial synchronous refresh before packets start flowing so the snapshot is hot.
        scanner.refresh_all();
        let initial_snap = scanner.build_snapshot();
        let initial_gens = (
            scanner.tcp_gen,
            scanner.udp_gen,
            scanner.tcp6_gen,
            scanner.udp6_gen,
        );

        let shared = Arc::new(SharedState {
            snapshot: RwLock::new(initial_snap),
            req_lock: Mutex::new(RefreshSignals::default()),
            req_cv: Condvar::new(),
            done_lock: Mutex::new(initial_gens),
            done_cv: Condvar::new(),
            stop: AtomicBool::new(false),
        });

        let bg_shared = shared.clone();
        let refresher = std::thread::Builder::new()
            .name("nv-wpf-proc-refresh".to_string())
            .spawn(move || {
                let periodic = Duration::from_millis(100);
                let tcp_min_gap = Duration::from_millis(15);
                let udp_min_gap = Duration::from_millis(20);
                let v6_min_gap = Duration::from_millis(25);

                let mut next_wait = periodic;
                while !bg_shared.stop.load(Ordering::Relaxed) {
                    let (want_tcp, want_udp, want_tcp6, want_udp6) = {
                        let mut guard = match bg_shared.req_lock.lock() {
                            Ok(g) => g,
                            Err(e) => e.into_inner(),
                        };
                        let has_pending = guard.want_tcp
                            || guard.want_udp
                            || (scanner.track_ipv6 && (guard.want_tcp6 || guard.want_udp6));
                        if !bg_shared.stop.load(Ordering::Relaxed)
                            && (!has_pending || next_wait < periodic)
                        {
                            let wait_dur = if has_pending { next_wait } else { periodic };
                            let (g, _) = match bg_shared.req_cv.wait_timeout(guard, wait_dur) {
                                Ok(r) => r,
                                Err(e) => e.into_inner(),
                            };
                            guard = g;
                        }
                        if bg_shared.stop.load(Ordering::Relaxed) {
                            break;
                        }
                        let tcp_ready = scanner.last_tcp_refresh.elapsed() >= tcp_min_gap;
                        let udp_ready = scanner.last_udp_refresh.elapsed() >= udp_min_gap;
                        let tcp6_ready = scanner.last_tcp6_refresh.elapsed() >= v6_min_gap;
                        let udp6_ready = scanner.last_udp6_refresh.elapsed() >= v6_min_gap;

                        let do_tcp = guard.want_tcp && tcp_ready;
                        let do_udp = guard.want_udp && udp_ready;
                        let do_tcp6 = scanner.track_ipv6 && guard.want_tcp6 && tcp6_ready;
                        let do_udp6 = scanner.track_ipv6 && guard.want_udp6 && udp6_ready;

                        // Clear only requests we are actually serving now; preserve throttled
                        // requests and schedule wakeup right when their min_gap expires.
                        if do_tcp {
                            guard.want_tcp = false;
                        }
                        if do_udp {
                            guard.want_udp = false;
                        }
                        if do_tcp6 {
                            guard.want_tcp6 = false;
                        }
                        if do_udp6 {
                            guard.want_udp6 = false;
                        }

                        let mut min_rem = periodic;
                        if guard.want_tcp {
                            min_rem = min_rem
                                .min(tcp_min_gap.saturating_sub(scanner.last_tcp_refresh.elapsed()));
                        }
                        if guard.want_udp {
                            min_rem = min_rem
                                .min(udp_min_gap.saturating_sub(scanner.last_udp_refresh.elapsed()));
                        }
                        if scanner.track_ipv6 && guard.want_tcp6 {
                            min_rem = min_rem
                                .min(v6_min_gap.saturating_sub(scanner.last_tcp6_refresh.elapsed()));
                        }
                        if scanner.track_ipv6 && guard.want_udp6 {
                            min_rem = min_rem
                                .min(v6_min_gap.saturating_sub(scanner.last_udp6_refresh.elapsed()));
                        }
                        next_wait = min_rem.max(Duration::from_millis(2));

                        (do_tcp, do_udp, do_tcp6, do_udp6)
                    };
                    if bg_shared.stop.load(Ordering::Relaxed) {
                        break;
                    }

                    let mut updated = false;
                    let periodic_tcp = scanner.last_tcp_refresh.elapsed() >= periodic;
                    let periodic_udp = scanner.last_udp_refresh.elapsed() >= periodic;
                    if periodic_tcp || want_tcp {
                        scanner.refresh_tcp_v4();
                        updated = true;
                    }
                    if periodic_udp || want_udp {
                        scanner.refresh_udp_v4();
                        updated = true;
                    }
                    if scanner.track_ipv6 {
                        if scanner.last_tcp6_refresh.elapsed() >= periodic || want_tcp6 {
                            scanner.refresh_tcp_v6();
                            updated = true;
                        }
                        if scanner.last_udp6_refresh.elapsed() >= periodic || want_udp6 {
                            scanner.refresh_udp_v6();
                            updated = true;
                        }
                    }

                    if updated {
                        let snap = scanner.build_snapshot();
                        if let Ok(mut w) = bg_shared.snapshot.write() {
                            *w = snap;
                        }
                        if let Ok(mut g) = bg_shared.done_lock.lock() {
                            *g = (
                                scanner.tcp_gen,
                                scanner.udp_gen,
                                scanner.tcp6_gen,
                                scanner.udp6_gen,
                            );
                        }
                        bg_shared.done_cv.notify_all();
                    }
                }
            })
            .ok();

        Self {
            shared,
            has_proxy_rules,
            has_direct_rules,
            refresher,
        }
    }

    #[allow(dead_code)]
    pub fn has_proxy_rules(&self) -> bool {
        self.has_proxy_rules
    }

    #[allow(dead_code)]
    pub fn has_direct_rules(&self) -> bool {
        self.has_direct_rules
    }

    fn nudge(&self, tcp: bool, udp: bool, tcp6: bool, udp6: bool) {
        let mut changed = false;
        if let Ok(mut g) = self.shared.req_lock.lock() {
            if tcp && !g.want_tcp {
                g.want_tcp = true;
                changed = true;
            }
            if udp && !g.want_udp {
                g.want_udp = true;
                changed = true;
            }
            if tcp6 && !g.want_tcp6 {
                g.want_tcp6 = true;
                changed = true;
            }
            if udp6 && !g.want_udp6 {
                g.want_udp6 = true;
                changed = true;
            }
        }
        if changed {
            self.shared.req_cv.notify_one();
        }
    }

    fn wait_for_gen_advance(&self, kind: u8, prev_gen: u64, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        let Ok(mut guard) = self.shared.done_lock.lock() else {
            return;
        };
        let get_gen = |g: &(u64, u64, u64, u64)| match kind {
            0 => g.0,
            1 => g.1,
            2 => g.2,
            _ => g.3,
        };
        while get_gen(&guard) == prev_gen && !self.shared.stop.load(Ordering::Relaxed) {
            let rem = deadline.saturating_duration_since(Instant::now());
            if rem.is_zero() {
                break;
            }
            let (g, wait_res) = match self.shared.done_cv.wait_timeout(guard, rem) {
                Ok(r) => r,
                Err(e) => e.into_inner(),
            };
            guard = g;
            if wait_res.timed_out() {
                break;
            }
        }
    }

    /// Classify an outbound IPv4 TCP socket (called on SYN).
    /// On cache miss for a brand-new ephemeral port, nudges the background scanner
    /// and waits up to 12ms so newly opened TCP connections never bypass VPN.
    pub fn classify_tcp4(&self, local_ip: Ipv4Addr, local_port: u16) -> ProcVerdict {
        let ip_be = u32::from_ne_bytes(local_ip.octets());
        let prev_gen = {
            let Ok(guard) = self.shared.snapshot.read() else {
                return ProcVerdict::default();
            };
            if let Some(&v) = guard.tcp_v4.get(&(ip_be, local_port)) {
                return v;
            }
            guard.tcp_gen
        };

        self.nudge(true, false, false, false);
        self.wait_for_gen_advance(0, prev_gen, Duration::from_millis(12));

        self.shared
            .snapshot
            .read()
            .ok()
            .and_then(|g| g.tcp_v4.get(&(ip_be, local_port)).copied())
            .unwrap_or_default()
    }

    /// Classify an outbound IPv4 UDP socket.
    /// - When `wait_on_miss == false` (all gaming/QUIC/WebRTC UDP packets): 100% non-blocking
    ///   on the packet-forwarding thread (only triggers an async background nudge on miss).
    /// - When `wait_on_miss == true` (UDP/53 DNS queries): waits up to 10ms on miss so a
    ///   newly opened DNS socket does not leak to the ISP.
    pub fn classify_udp4(
        &self,
        local_ip: Ipv4Addr,
        local_port: u16,
        wait_on_miss: bool,
    ) -> ProcVerdict {
        let ip_be = u32::from_ne_bytes(local_ip.octets());
        let prev_gen = {
            let Ok(guard) = self.shared.snapshot.read() else {
                return ProcVerdict::default();
            };
            if let Some(&v) = guard
                .udp_v4
                .get(&(ip_be, local_port))
                .or_else(|| guard.udp_v4.get(&(0, local_port)))
            {
                return v;
            }
            guard.udp_gen
        };

        self.nudge(false, true, false, false);
        if !wait_on_miss {
            return ProcVerdict::default();
        }
        self.wait_for_gen_advance(1, prev_gen, Duration::from_millis(10));

        self.shared
            .snapshot
            .read()
            .ok()
            .and_then(|g| {
                g.udp_v4
                    .get(&(ip_be, local_port))
                    .or_else(|| g.udp_v4.get(&(0, local_port)))
                    .copied()
            })
            .unwrap_or_default()
    }

    /// Classify an outbound IPv6 TCP socket (brief miss-wait only on SYN so non-SYN packets never stall).
    pub fn classify_tcp6(
        &self,
        local_ip: Ipv6Addr,
        local_port: u16,
        wait_on_miss: bool,
    ) -> ProcVerdict {
        let oct = local_ip.octets();
        let prev_gen = {
            let Ok(guard) = self.shared.snapshot.read() else {
                return ProcVerdict::default();
            };
            if let Some(&v) = guard.tcp_v6.get(&(oct, local_port)) {
                return v;
            }
            guard.tcp6_gen
        };

        self.nudge(false, false, true, false);
        if !wait_on_miss {
            return ProcVerdict::default();
        }
        self.wait_for_gen_advance(2, prev_gen, Duration::from_millis(8));

        self.shared
            .snapshot
            .read()
            .ok()
            .and_then(|g| g.tcp_v6.get(&(oct, local_port)).copied())
            .unwrap_or_default()
    }

    /// Classify an outbound IPv6 UDP socket (non-blocking for regular traffic; brief miss-wait on DNS port 53).
    pub fn classify_udp6(
        &self,
        local_ip: Ipv6Addr,
        local_port: u16,
        wait_on_miss: bool,
    ) -> ProcVerdict {
        let oct = local_ip.octets();
        let prev_gen = {
            let Ok(guard) = self.shared.snapshot.read() else {
                return ProcVerdict::default();
            };
            if let Some(&v) = guard
                .udp_v6
                .get(&(oct, local_port))
                .or_else(|| guard.udp_v6.get(&([0u8; 16], local_port)))
            {
                return v;
            }
            guard.udp6_gen
        };

        self.nudge(false, false, false, true);
        if !wait_on_miss {
            return ProcVerdict::default();
        }
        self.wait_for_gen_advance(3, prev_gen, Duration::from_millis(8));

        self.shared
            .snapshot
            .read()
            .ok()
            .and_then(|g| {
                g.udp_v6
                    .get(&(oct, local_port))
                    .or_else(|| g.udp_v6.get(&([0u8; 16], local_port)))
                    .copied()
            })
            .unwrap_or_default()
    }
}

impl Drop for ProcessSocketMapper {
    fn drop(&mut self) {
        {
            let _guard = self.shared.req_lock.lock();
            self.shared.stop.store(true, Ordering::SeqCst);
        }
        self.shared.req_cv.notify_all();
        self.shared.done_cv.notify_all();
        if let Some(h) = self.refresher.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_match_rule_normalizes_and_blocks_self() {
        let rule = MatchRule::from_entries(&[
            "chrome".to_string(),
            "Discord.EXE".to_string(),
            "sing-box.exe".to_string(),
            "NeuroVeil.exe".to_string(),
            r"C:\Apps\MyApp\client.exe".to_string(),
        ]);
        assert!(rule.matches_image("chrome.exe", r"c:\program files\google\chrome\chrome.exe"));
        assert!(rule.matches_image("discord.exe", r"c:\users\u\discord.exe"));
        assert!(rule.matches_image("client.exe", r"c:\apps\myapp\client.exe"));
        assert!(!rule.matches_image("sing-box.exe", r"c:\vpn\sing-box.exe"));
        assert!(!rule.matches_image("neuroveil.exe", r"c:\vpn\neuroveil.exe"));
        assert!(!rule.matches_image("steam.exe", r"c:\games\steam.exe"));

        // Dynamic folder-prefix rule catches newly spawned binaries inside the folder
        let dir_rule = MatchRule::from_entries(&[
            r"C:\Program Files (x86)\Common Files\BattlEye".to_string(),
        ]);
        assert!(dir_rule.matches_image(
            "beservice_x64.exe",
            r"c:\program files (x86)\common files\battleye\beservice_x64.exe"
        ));
        assert!(!dir_rule.matches_image(
            "foo.exe",
            r"c:\program files (x86)\common files\battleye_other\foo.exe"
        ));
        assert!(!dir_rule.matches_image(
            "sing-box.exe",
            r"c:\program files (x86)\common files\battleye\sing-box.exe"
        ));
    }
}
