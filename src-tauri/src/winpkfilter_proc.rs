//! Fast cached Windows process-to-socket mapper using `iphlpapi.dll`
//! (`GetExtendedTcpTable` / `GetExtendedUdpTable`) and `kernel32.dll`
//! (`QueryFullProcessImageNameW` + `CreateToolhelp32Snapshot` for `includeChildren`).

use std::collections::{HashMap, HashSet};
use std::net::Ipv4Addr;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::singbox::collect_exe_in_dir;

#[cfg(target_os = "windows")]
mod win32 {
    use std::ffi::c_void;

    pub const AF_INET: u32 = 2;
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
    pub struct MibUdpRowOwnerPid {
        pub local_addr: u32,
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

pub struct ProcessSocketMapper {
    rule: MatchRule,
    include_children: bool,
    self_pid: u32,
    tcp_by_ip_port: HashMap<(u32, u16), u32>,
    tcp_by_port: HashMap<u16, u32>,
    udp_by_ip_port: HashMap<(u32, u16), u32>,
    udp_by_port: HashMap<u16, u32>,
    pid_match_cache: HashMap<u32, bool>,
    pid_core_cache: HashMap<u32, bool>,
    pid_parent: HashMap<u32, u32>,
    pid_exe_lower: HashMap<u32, String>,
    last_tcp_refresh: Instant,
    last_udp_refresh: Instant,
    last_pid_refresh: Instant,
    last_core_pid_refresh: Instant,
    last_snap_refresh: Instant,
}

impl ProcessSocketMapper {
    pub fn new(raw_entries: &[String], include_children: bool) -> Self {
        // Use checked_sub so autostart within <10s of Windows boot never panics with Instant underflow
        let past = Instant::now()
            .checked_sub(Duration::from_secs(10))
            .unwrap_or_else(Instant::now);
        Self {
            rule: MatchRule::from_entries(raw_entries),
            include_children,
            self_pid: std::process::id(),
            tcp_by_ip_port: HashMap::new(),
            tcp_by_port: HashMap::new(),
            udp_by_ip_port: HashMap::new(),
            udp_by_port: HashMap::new(),
            pid_match_cache: HashMap::new(),
            pid_core_cache: HashMap::new(),
            pid_parent: HashMap::new(),
            pid_exe_lower: HashMap::new(),
            last_tcp_refresh: past,
            last_udp_refresh: past,
            last_pid_refresh: past,
            last_core_pid_refresh: past,
            last_snap_refresh: past,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.rule.is_empty()
    }

    pub fn matches_tcp(&mut self, local_ip: Ipv4Addr, local_port: u16) -> bool {
        if self.rule.is_empty() {
            return false;
        }
        let ip_be = u32::from_ne_bytes(local_ip.octets());
        if self.last_tcp_refresh.elapsed() >= Duration::from_millis(250) {
            self.refresh_tcp_table();
        }
        let mut pid = self
            .tcp_by_ip_port
            .get(&(ip_be, local_port))
            .copied()
            .or_else(|| self.tcp_by_port.get(&local_port).copied());
        if pid.is_none() && self.last_tcp_refresh.elapsed() >= Duration::from_millis(15) {
            self.refresh_tcp_table();
            pid = self
                .tcp_by_ip_port
                .get(&(ip_be, local_port))
                .copied()
                .or_else(|| self.tcp_by_port.get(&local_port).copied());
        }
        match pid {
            Some(p) => self.pid_matches(p),
            None => false,
        }
    }

    pub fn matches_udp(&mut self, local_ip: Ipv4Addr, local_port: u16) -> bool {
        if self.rule.is_empty() {
            return false;
        }
        let ip_be = u32::from_ne_bytes(local_ip.octets());
        if self.last_udp_refresh.elapsed() >= Duration::from_millis(250) {
            self.refresh_udp_table();
        }
        let mut pid = self
            .udp_by_ip_port
            .get(&(ip_be, local_port))
            .copied()
            .or_else(|| self.udp_by_ip_port.get(&(0, local_port)).copied())
            .or_else(|| self.udp_by_port.get(&local_port).copied());
        if pid.is_none() && self.last_udp_refresh.elapsed() >= Duration::from_millis(15) {
            self.refresh_udp_table();
            pid = self
                .udp_by_ip_port
                .get(&(ip_be, local_port))
                .copied()
                .or_else(|| self.udp_by_ip_port.get(&(0, local_port)).copied())
                .or_else(|| self.udp_by_port.get(&local_port).copied());
        }
        match pid {
            Some(p) => self.pid_matches(p),
            None => false,
        }
    }

    pub fn is_vpn_core_tcp(&mut self, local_ip: Ipv4Addr, local_port: u16) -> bool {
        let ip_be = u32::from_ne_bytes(local_ip.octets());
        if self.last_tcp_refresh.elapsed() >= Duration::from_millis(250) {
            self.refresh_tcp_table();
        }
        let mut pid = self
            .tcp_by_ip_port
            .get(&(ip_be, local_port))
            .copied()
            .or_else(|| self.tcp_by_port.get(&local_port).copied());
        if pid.is_none() && self.last_tcp_refresh.elapsed() >= Duration::from_millis(15) {
            self.refresh_tcp_table();
            pid = self
                .tcp_by_ip_port
                .get(&(ip_be, local_port))
                .copied()
                .or_else(|| self.tcp_by_port.get(&local_port).copied());
        }
        match pid {
            Some(p) => self.pid_is_vpn_core(p),
            None => false,
        }
    }

    pub fn is_vpn_core_udp(&mut self, local_ip: Ipv4Addr, local_port: u16) -> bool {
        let ip_be = u32::from_ne_bytes(local_ip.octets());
        if self.last_udp_refresh.elapsed() >= Duration::from_millis(250) {
            self.refresh_udp_table();
        }
        let mut pid = self
            .udp_by_ip_port
            .get(&(ip_be, local_port))
            .copied()
            .or_else(|| self.udp_by_ip_port.get(&(0, local_port)).copied())
            .or_else(|| self.udp_by_port.get(&local_port).copied());
        if pid.is_none() && self.last_udp_refresh.elapsed() >= Duration::from_millis(15) {
            self.refresh_udp_table();
            pid = self
                .udp_by_ip_port
                .get(&(ip_be, local_port))
                .copied()
                .or_else(|| self.udp_by_ip_port.get(&(0, local_port)).copied())
                .or_else(|| self.udp_by_port.get(&local_port).copied());
        }
        match pid {
            Some(p) => self.pid_is_vpn_core(p),
            None => false,
        }
    }

    fn ensure_process_snapshot_for_pid(&mut self, pid: u32) {
        if self.pid_exe_lower.is_empty()
            || self.last_snap_refresh.elapsed() >= Duration::from_secs(5)
            || (!self.pid_exe_lower.contains_key(&pid)
                && self.last_snap_refresh.elapsed() >= Duration::from_millis(200))
        {
            self.refresh_process_snapshot();
        }
    }

    fn pid_is_vpn_core(&mut self, pid: u32) -> bool {
        if pid == 0 || pid == 4 {
            return false;
        }
        if pid == self.self_pid {
            return true;
        }
        if self.last_core_pid_refresh.elapsed() >= Duration::from_secs(5) {
            self.pid_core_cache.clear();
            self.last_core_pid_refresh = Instant::now();
        }
        if let Some(&cached) = self.pid_core_cache.get(&pid) {
            return cached;
        }
        self.ensure_process_snapshot_for_pid(pid);
        let is_core = if let Some(name) = self.pid_exe_lower.get(&pid) {
            is_never_match_exe(name)
        } else {
            Self::pid_query_exe_name(pid)
                .map(|name| is_never_match_exe(&name))
                .unwrap_or(false)
        };
        if self.pid_core_cache.len() > 2048 {
            self.pid_core_cache.clear();
        }
        self.pid_core_cache.insert(pid, is_core);
        is_core
    }

    #[cfg(not(target_os = "windows"))]
    fn pid_query_exe_name(_pid: u32) -> Option<String> {
        None
    }

    #[cfg(target_os = "windows")]
    fn pid_query_exe_name(pid: u32) -> Option<String> {
        let h = unsafe { win32::OpenProcess(win32::PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = unsafe {
            win32::QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len)
        };
        unsafe {
            win32::CloseHandle(h);
        }
        if ok == 0 || len == 0 {
            return None;
        }
        let full_path = String::from_utf16_lossy(&buf[..len as usize]);
        Path::new(&full_path)
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
    }

    fn pid_matches(&mut self, pid: u32) -> bool {
        if pid == 0 || pid == 4 || pid == self.self_pid {
            return false;
        }
        if self.last_pid_refresh.elapsed() >= Duration::from_secs(5) {
            self.pid_match_cache.clear();
            self.refresh_process_snapshot();
            self.last_pid_refresh = Instant::now();
        }
        if let Some(&cached) = self.pid_match_cache.get(&pid) {
            return cached;
        }
        self.ensure_process_snapshot_for_pid(pid);

        let mut matched = Self::pid_direct_match(
            &self.rule,
            pid,
            self.pid_exe_lower.get(&pid).map(|s| s.as_str()),
        );
        if !matched && self.include_children {
            let mut cur = pid;
            for _ in 0..8 {
                if let Some(&ppid) = self.pid_parent.get(&cur) {
                    if ppid == 0 || ppid == 4 || ppid == cur || ppid == self.self_pid {
                        break;
                    }
                    if Self::pid_direct_match(
                        &self.rule,
                        ppid,
                        self.pid_exe_lower.get(&ppid).map(|s| s.as_str()),
                    ) {
                        matched = true;
                        break;
                    }
                    cur = ppid;
                } else {
                    break;
                }
            }
        }
        if self.pid_match_cache.len() > 2048 {
            self.pid_match_cache.clear();
        }
        self.pid_match_cache.insert(pid, matched);
        matched
    }

    #[cfg(not(target_os = "windows"))]
    fn pid_direct_match(rule: &MatchRule, _pid: u32, snap_exe_lower: Option<&str>) -> bool {
        snap_exe_lower
            .map(|name| rule.matches_image(name, ""))
            .unwrap_or(false)
    }

    #[cfg(target_os = "windows")]
    fn pid_direct_match(rule: &MatchRule, pid: u32, snap_exe_lower: Option<&str>) -> bool {
        // Prefer exe name from CreateToolhelp32Snapshot first: avoids OpenProcess on
        // anti-cheat protected processes (e.g. BEService.exe, DayZ_x64.exe, destiny2.exe).
        if let Some(name) = snap_exe_lower {
            if is_never_match_exe(name) {
                return false;
            }
            if rule.names_lower.contains(name) {
                return true;
            }
            if rule.paths_lower.is_empty() && rule.dirs_lower.is_empty() {
                return false;
            }
        }
        let h = unsafe { win32::OpenProcess(win32::PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if h.is_null() {
            return false;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = unsafe { win32::QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) };
        unsafe {
            win32::CloseHandle(h);
        }
        if ok == 0 || len == 0 {
            return false;
        }
        let full_path = String::from_utf16_lossy(&buf[..len as usize]);
        let full_lower = full_path.to_ascii_lowercase().replace('/', "\\");
        let name_lower = Path::new(&full_path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        rule.matches_image(&name_lower, &full_lower)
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
    fn refresh_tcp_table(&mut self) {
        self.last_tcp_refresh = Instant::now();
    }

    #[cfg(target_os = "windows")]
    fn refresh_tcp_table(&mut self) {
        const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
        self.last_tcp_refresh = Instant::now();
        let mut size: u32 = 0;
        let _ = unsafe {
            win32::GetExtendedTcpTable(
                std::ptr::null_mut(),
                &mut size,
                0,
                win32::AF_INET,
                win32::TCP_TABLE_OWNER_PID_ALL as i32,
                0,
            )
        };
        if size == 0 {
            return;
        }
        let mut buf = Vec::new();
        let mut ok = false;
        for _ in 0..3 {
            buf.resize((size as usize).saturating_add(4096), 0);
            size = buf.len() as u32;
            let res = unsafe {
                win32::GetExtendedTcpTable(
                    buf.as_mut_ptr(),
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
        if !ok {
            return;
        }

        self.tcp_by_ip_port.clear();
        self.tcp_by_port.clear();
        if buf.len() < 4 {
            return;
        }
        let count = u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
        let row_size = std::mem::size_of::<win32::MibTcpRowOwnerPid>();
        let rows_ptr = buf.as_ptr().wrapping_add(4) as *const win32::MibTcpRowOwnerPid;
        let max_rows = (buf.len().saturating_sub(4)) / row_size;
        for i in 0..count.min(max_rows) {
            let row = unsafe { std::ptr::read_unaligned(rows_ptr.add(i)) };
            // Port is stored in network byte order in the low 16 bits
            let port = u16::from_be((row.local_port & 0xFFFF) as u16);
            self.tcp_by_ip_port
                .insert((row.local_addr, port), row.owning_pid);
            self.tcp_by_port.insert(port, row.owning_pid);
        }
    }

    #[cfg(not(target_os = "windows"))]
    fn refresh_udp_table(&mut self) {
        self.last_udp_refresh = Instant::now();
    }

    #[cfg(target_os = "windows")]
    fn refresh_udp_table(&mut self) {
        use std::ffi::c_void;
        const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
        self.last_udp_refresh = Instant::now();
        let mut size: u32 = 0;
        let _ = unsafe {
            win32::GetExtendedUdpTable(
                std::ptr::null_mut(),
                &mut size,
                0,
                win32::AF_INET,
                win32::UDP_TABLE_OWNER_PID,
                0,
            )
        };
        if size == 0 {
            return;
        }
        let mut buf = Vec::new();
        let mut ok = false;
        for _ in 0..3 {
            buf.resize((size as usize).saturating_add(4096), 0);
            size = buf.len() as u32;
            let res = unsafe {
                win32::GetExtendedUdpTable(
                    buf.as_mut_ptr() as *mut c_void,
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
        if !ok {
            return;
        }

        self.udp_by_ip_port.clear();
        self.udp_by_port.clear();
        if buf.len() < 4 {
            return;
        }
        let count = u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
        let row_size = std::mem::size_of::<win32::MibUdpRowOwnerPid>();
        let rows_ptr = buf.as_ptr().wrapping_add(4) as *const win32::MibUdpRowOwnerPid;
        let max_rows = (buf.len().saturating_sub(4)) / row_size;
        for i in 0..count.min(max_rows) {
            let row = unsafe { std::ptr::read_unaligned(rows_ptr.add(i)) };
            let port = u16::from_be((row.local_port & 0xFFFF) as u16);
            self.udp_by_ip_port
                .insert((row.local_addr, port), row.owning_pid);
            self.udp_by_port.insert(port, row.owning_pid);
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
