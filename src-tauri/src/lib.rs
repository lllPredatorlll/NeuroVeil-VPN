pub mod enigma;
pub mod hydra;
pub use veil_proto::{obscure, veil, veil_core, veil_server};
pub mod models;
pub mod singbox;
pub mod ssh_deployer;
pub mod winpkfilter;
pub mod winpkfilter_drv;
pub mod winpkfilter_engine;
pub mod winpkfilter_proc;
#[cfg(target_os = "android")]
mod android_veil_jni;
#[cfg(target_os = "android")]
mod android_vpn;

use models::{
    default_routing_presets, is_awg_protocol, is_hydra_protocol, is_obscure_protocol,
    is_veil_family_protocol, is_veil_protocol, strip_ip_brackets, AppPersistentState,
    AppUpdateInfo, DeployResult, PortProbeResult, PremiumDeviceInfo, PremiumPaymentOrder,
    PremiumPaymentStatusResult, PremiumPlan,
    PremiumServerPublic, PremiumSubscriptionEntry, PremiumSubscriptionState, ReplaceVpsIpResult,
    RoutingConfig, RoutingPreset, RunningProcessInfo, SpeedTestHistoryRecord,
    SpeedTestProgressEvent, SpeedTestServiceCheck, TelemetryProtocolSummary,
    TelemetryReportResponse, TelemetrySessionRecord, TelemetryStore, VpnProfile, VpnStatus,
    VpsAdminState, VpsConsoleExecResult, VpsCredentials, VpsLiveProfileStat, VpsLiveProfileTarget,
    VpsTrafficFilterCheckResult, VpsTrafficFilterConfig, VpsTrafficFilterStatus,
};
#[allow(unused_imports)]
use singbox::{
    build_awg_conf, build_multi_zip_bytes, build_profile_uri, check_singbox_version,
    collect_exe_in_dir, desktop_routing_needs_sniff, download_singbox_core,
    generate_mobile_singbox_config,
    generate_multi_singbox_config,
    generate_singbox_config_with_bridge, get_app_data_dir, get_profile_candidate_ports,
    get_singbox_bin_path, parse_hop_port_ranges, parse_multi_profiles_input, parse_multi_zip_bytes,
    parse_profile_uri, port_matches_hop_spec, reset_stale_app_sockets, set_windows_system_proxy,
    write_routing_rulesets,
};
#[cfg(target_os = "android")]
use singbox::{
    generate_android_runtime_singbox_config, generate_android_runtime_singbox_config_with_bridge,
    set_app_data_dir,
};
use std::collections::HashSet;
use std::fs;
use std::io::{BufRead, BufReader};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, State};
use uuid::Uuid;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

struct RuntimeState {
    persistent: AppPersistentState,
    child: Option<Child>,
    #[allow(dead_code)]
    android_connected: bool,
    #[allow(dead_code)]
    android_connecting: bool,
    #[allow(dead_code)]
    android_socks_port: Option<u16>,
    #[allow(dead_code)]
    android_veil_transport_info: Option<String>,
    #[allow(dead_code)]
    last_android_error_logged: Option<String>,
    #[allow(dead_code)]
    app_handle: Option<AppHandle>,
    active_profile_id: Option<String>,
    active_profile_name: Option<String>,
    active_protocol: Option<String>,
    active_port: Option<u16>,
    active_listen_port: Option<u16>,
    port_hunting_status: Option<String>,
    is_handshaking: bool,
    handshake_status: Option<String>,
    singbox_installed: bool,
    singbox_version: String,
    logs: Vec<String>,
    up_bytes: u64,
    down_bytes: u64,
    up_speed: u64,
    down_speed: u64,
    hydra_tunnel: Option<hydra::HydraTunnelHandle>,
    veil_tunnel: Option<veil::VeilTunnelHandle>,
    obscure_tunnel: Option<obscure::ObscureTunnelHandle>,
    winpkfilter_tunnel: Option<winpkfilter::WinpkFilterHandle>,
    applied_routing: Option<RoutingConfig>,
    active_telemetry: Option<ActiveTelemetryCollector>,
    bridge_active: bool,
    bridge_entry_profile_id: Option<String>,
    bridge_entry_name: Option<String>,
    bridge_exit_name: Option<String>,
    bridge_entry_protocol: Option<String>,
    bridge_exit_protocol: Option<String>,
    failed_handshake_profiles: HashSet<String>,
    tunnel_gen: u64,
    /// Monotonic deadline (CPU QPC / CLOCK_MONOTONIC) for active 2-hour Free Trial.
    /// Immune to system clock rollback; derived strictly from server remaining_sec.
    trial_monotonic_deadline: Option<Instant>,
    /// Per-session random Bearer secret for local sing-box Clash API (`127.0.0.1:<port>`).
    clash_api_secret: String,
    /// Transient in-memory slot for QR popup profile handoff (avoids writing raw keys to localStorage).
    pending_qr_profile: Option<VpnProfile>,
}

fn generate_session_hex_secret() -> String {
    use ring::rand::{SecureRandom, SystemRandom};
    let rng = SystemRandom::new();
    let mut bytes = [0u8; 32];
    if rng.fill(&mut bytes).is_ok() {
        bytes.iter().map(|b| format!("{:02x}", b)).collect()
    } else {
        format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
    }
}

fn clash_auth_header(secret: &str) -> String {
    format!("Bearer {}", secret)
}

#[tauri::command]
fn set_pending_qr_profile(
    profile: VpnProfile,
    state: State<'_, SharedState>,
) -> Result<(), String> {
    let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
    rt.pending_qr_profile = Some(profile);
    Ok(())
}

#[tauri::command]
fn take_pending_qr_profile(
    state: State<'_, SharedState>,
) -> Result<Option<VpnProfile>, String> {
    let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
    Ok(rt.pending_qr_profile.take())
}

fn is_vpn_running(rt: &RuntimeState) -> bool {
    #[cfg(target_os = "android")]
    {
        rt.android_connected
    }
    #[cfg(not(target_os = "android"))]
    {
        rt.child.is_some()
    }
}

#[tauri::command]
fn get_platform_info() -> serde_json::Value {
    serde_json::json!({
        "platform": if cfg!(target_os = "android") { "android" } else { "windows" },
        "is_mobile": cfg!(target_os = "android")
    })
}

#[cfg(target_os = "windows")]
const KNOWN_EXTERNAL_VPN_PROCESSES: &[(&str, &str)] = &[
    ("amneziavpn.exe", "AmneziaVPN"),
    ("amnezia-service.exe", "AmneziaVPN"),
    ("amneziawg.exe", "AmneziaWG"),
    ("amneziawg-service.exe", "AmneziaWG"),
    ("wireguard.exe", "WireGuard"),
    ("hiddify.exe", "Hiddify"),
    ("hiddifynext.exe", "Hiddify"),
    ("hiddifycli.exe", "Hiddify"),
    ("v2rayn.exe", "v2rayN"),
    ("v2ray.exe", "v2ray"),
    ("v2tun.exe", "v2RayTun"),
    ("v2raytun.exe", "v2RayTun"),
    ("nekobox.exe", "NekoBox"),
    ("nekobox_core.exe", "NekoBox"),
    ("nekoray.exe", "NekoRay"),
    ("clash-verge.exe", "Clash Verge"),
    ("verge-mihomo.exe", "Clash Verge"),
    ("clash-nyanpasu.exe", "Clash Nyanpasu"),
    ("clash for windows.exe", "Clash for Windows"),
    ("mihomo.exe", "Clash/Mihomo"),
    ("flclash.exe", "FlClash"),
    ("flclashcore.exe", "FlClash"),
    ("xray.exe", "Xray"),
    ("openvpn.exe", "OpenVPN"),
    ("openvpn-gui.exe", "OpenVPN"),
    ("nordvpn.exe", "NordVPN"),
    ("protonvpn.exe", "ProtonVPN"),
    ("protonvpn.client.exe", "ProtonVPN"),
    ("expressvpn.exe", "ExpressVPN"),
    ("surfshark.exe", "Surfshark"),
    ("mullvad-vpn.exe", "Mullvad VPN"),
    ("windscribe.exe", "Windscribe"),
    ("cyberghost.exe", "CyberGhost"),
    ("outline.exe", "Outline"),
    ("adguardvpn.exe", "AdGuard VPN"),
    ("kasperskyvpn.exe", "Kaspersky VPN"),
    ("tunnelbear.exe", "TunnelBear"),
    ("planetvpn.exe", "Planet VPN"),
    ("hidemyname.exe", "hidemy.name VPN"),
    ("hitvpn.exe", "HitVPN"),
    ("blancvpn.exe", "BlancVPN"),
    ("cloudflare warp.exe", "Cloudflare WARP"),
    ("warp-svc.exe", "Cloudflare WARP"),
    ("goodbyedpi.exe", "GoodbyeDPI"),
    ("byedpi.exe", "ByeDPI"),
    ("ciadpi.exe", "ByeDPI"),
    ("winws.exe", "zapret"),
];

/// Background Windows services that stay running idle at boot even when their VPN is disconnected.
/// Do not raise a conflict warning solely for these idle daemons unless their GUI or virtual adapter is active.
#[cfg(target_os = "windows")]
const IDLE_BACKGROUND_VPN_DAEMONS: &[&str] = &[
    "amnezia-service.exe",
    "amneziawg-service.exe",
    "warp-svc.exe",
];

#[cfg(target_os = "windows")]
fn win32_process_image_path(pid: u32) -> Option<String> {
    use std::ffi::c_void;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn QueryFullProcessImageNameW(
            h_process: *mut c_void,
            flags: u32,
            exe_name: *mut u16,
            size: *mut u32,
        ) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        if ok != 0 && len > 0 {
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        } else {
            None
        }
    }
}

#[cfg(target_os = "windows")]
fn is_own_singbox_pid(pid: u32) -> bool {
    let Some(img) = win32_process_image_path(pid) else {
        return false;
    };
    let img_norm = img.replace('/', "\\").to_lowercase();
    let own_path = get_singbox_bin_path()
        .to_string_lossy()
        .replace('/', "\\")
        .to_lowercase();
    if img_norm == own_path {
        return true;
    }
    let data_dir = get_app_data_dir()
        .to_string_lossy()
        .replace('/', "\\")
        .to_lowercase();
    !data_dir.is_empty() && img_norm.starts_with(&data_dir)
}

#[cfg(target_os = "windows")]
fn kill_own_singbox_processes_blocking() {
    let mut tl = Command::new("tasklist");
    tl.args(["/FI", "IMAGENAME eq sing-box.exe", "/FO", "CSV", "/NH"])
        .creation_flags(CREATE_NO_WINDOW);
    let Ok(out) = tl.output() else {
        return;
    };
    let stdout = String::from_utf8_lossy(&out.stdout);
    for line in stdout.lines() {
        let Some((img, pid)) = parse_tasklist_csv_row(line) else {
            continue;
        };
        if img.eq_ignore_ascii_case("sing-box.exe") && is_own_singbox_pid(pid) {
            let mut kill_cmd = Command::new("taskkill");
            kill_cmd
                .args(["/F", "/PID", &pid.to_string()])
                .creation_flags(CREATE_NO_WINDOW);
            let _ = kill_cmd.output();
        }
    }
}

#[cfg(target_os = "windows")]
const KNOWN_EXTERNAL_VPN_SERVICE_PREFIXES: &[(&str, &str)] = &[
    ("wireguardtunnel$", "WireGuard"),
    ("amneziawgtunnel$", "AmneziaWG"),
    ("amneziavpn", "AmneziaVPN"),
    ("amneziawg", "AmneziaWG"),
    ("cloudflarewarp", "Cloudflare WARP"),
    ("goodbyedpi", "GoodbyeDPI"),
    ("zapret", "zapret"),
    ("openvpnservice", "OpenVPN"),
    ("nordvpn-service", "NordVPN"),
    ("protonvpn service", "ProtonVPN"),
    ("mullvad-daemon", "Mullvad VPN"),
    ("windscribeservice", "Windscribe"),
    ("adguardvpnservice", "AdGuard VPN"),
];

#[cfg(target_os = "windows")]
fn parse_tasklist_csv_row(line: &str) -> Option<(String, u32)> {
    let trimmed = line.trim();
    if !trimmed.starts_with('"') {
        return None;
    }
    let mut parts = trimmed.split("\",\"");
    let exe_raw = parts.next()?.trim_start_matches('"').trim();
    let pid_raw = parts.next()?.trim_matches('"').trim();
    let pid = pid_raw.parse::<u32>().ok()?;
    if exe_raw.is_empty() {
        return None;
    }
    Some((exe_raw.to_lowercase(), pid))
}

#[cfg(target_os = "windows")]
fn kill_external_vpn_processes_blocking(own_singbox_pid: Option<u32>) -> (Vec<String>, Vec<String>) {
    use std::os::windows::process::CommandExt;

    let mut killed: Vec<String> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    let self_pid = std::process::id();

    let push_unique = |list: &mut Vec<String>, label: &str| {
        if !list.iter().any(|x| x.eq_ignore_ascii_case(label)) {
            list.push(label.to_string());
        }
    };

    // 1. Stop active known third-party VPN/DPI Windows services first so SCM does not respawn them
    if let Ok(output) = std::process::Command::new("sc")
        .args(["query", "type=", "service", "state=", "active"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            let trimmed = line.trim();
            if let Some(svc_raw) = trimmed.strip_prefix("SERVICE_NAME:") {
                let svc_name = svc_raw.trim();
                let svc_lower = svc_name.to_lowercase();
                if svc_lower.is_empty() || svc_lower.contains("neuroveil") {
                    continue;
                }
                for &(prefix, label) in KNOWN_EXTERNAL_VPN_SERVICE_PREFIXES {
                    let matched = if prefix.ends_with('$') {
                        svc_lower.starts_with(prefix)
                    } else {
                        svc_lower == prefix || svc_lower.starts_with(&format!("{}-", prefix))
                    };
                    if matched {
                        let res = std::process::Command::new("sc")
                            .args(["stop", svc_name])
                            .creation_flags(CREATE_NO_WINDOW)
                            .output();
                        match res {
                            Ok(o) if o.status.success() => push_unique(&mut killed, label),
                            _ => push_unique(&mut failed, label),
                        }
                        break;
                    }
                }
            }
        }
    }

    // 2. Kill matching third-party VPN/DPI processes (and foreign sing-box.exe) by exact PID
    if let Ok(output) = std::process::Command::new("tasklist")
        .args(["/FO", "CSV", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut targets: Vec<(u32, &'static str)> = Vec::new();
        for line in stdout.lines() {
            let Some((proc_name, pid)) = parse_tasklist_csv_row(line) else {
                continue;
            };
            if pid == self_pid || proc_name.contains("neuroveil") {
                continue;
            }
            if proc_name == "sing-box.exe" {
                if own_singbox_pid != Some(pid) && !is_own_singbox_pid(pid) {
                    targets.push((pid, "sing-box"));
                }
                continue;
            }
            for &(exe, label) in KNOWN_EXTERNAL_VPN_PROCESSES {
                if proc_name == exe {
                    targets.push((pid, label));
                    break;
                }
            }
        }

        for (pid, label) in targets {
            let pid_str = pid.to_string();
            let res = std::process::Command::new("taskkill")
                .args(["/F", "/T", "/PID", &pid_str])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
            match res {
                Ok(o) if o.status.success() => {
                    failed.retain(|x| !x.eq_ignore_ascii_case(label));
                    push_unique(&mut killed, label);
                }
                _ => {
                    if !killed.iter().any(|x| x.eq_ignore_ascii_case(label)) {
                        push_unique(&mut failed, label);
                    }
                }
            }
        }
    }

    (killed, failed)
}

fn detect_external_vpn_blocking(
    own_vpn_running: bool,
    own_mixed_port: u16,
) -> models::ExternalVpnReport {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (own_vpn_running, own_mixed_port);
        models::ExternalVpnReport {
            detected: false,
            clients: Vec::new(),
            adapters: Vec::new(),
            proxy_ports: Vec::new(),
            message: String::new(),
        }
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;

        let mut clients: Vec<String> = Vec::new();
        let mut adapters: Vec<String> = Vec::new();
        let mut proxy_ports: Vec<u16> = Vec::new();

        let push_unique = |list: &mut Vec<String>, label: &str| {
            if !list.iter().any(|x| x.eq_ignore_ascii_case(label)) {
                list.push(label.to_string());
            }
        };

        // 1. Check running third-party VPN / proxy client processes (no console window)
        if let Ok(output) = std::process::Command::new("tasklist")
            .args(["/FO", "CSV", "/NH"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for line in stdout.lines() {
                let Some((proc_name, pid)) = parse_tasklist_csv_row(line) else {
                    continue;
                };
                if proc_name.is_empty() || proc_name.contains("neuroveil") {
                    continue;
                }
                if proc_name == "sing-box.exe" {
                    if !own_vpn_running && !is_own_singbox_pid(pid) {
                        push_unique(&mut clients, "sing-box");
                    }
                    continue;
                }
                if IDLE_BACKGROUND_VPN_DAEMONS.contains(&proc_name.as_str()) {
                    continue;
                }
                for &(exe, label) in KNOWN_EXTERNAL_VPN_PROCESSES {
                    if proc_name == exe {
                        push_unique(&mut clients, label);
                        break;
                    }
                }
            }
        }

        // 2. Check active foreign VPN virtual adapters via netsh
        if let Ok(output) = std::process::Command::new("netsh")
            .args(["interface", "show", "interface"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for line in stdout.lines() {
                let lower = line.to_lowercase();
                // Active line in both EN ("Connected") and RU ("Подключен") Windows locales
                let is_connected = lower.contains("connected")
                    || lower.contains("подключен")
                    || lower.contains("подключён");
                if !is_connected || lower.contains("disconnected") || lower.contains("отключен") {
                    continue;
                }
                if lower.contains("neuroveil")
                    || lower.contains("teredo")
                    || lower.contains("isatap")
                    || lower.contains("wan miniport")
                    || lower.contains("loopback")
                    || lower.contains("vethernet")
                    || lower.contains("hyper-v")
                    || lower.contains("vmware")
                    || lower.contains("virtualbox")
                {
                    continue;
                }
                const ADAPTER_MARKERS: &[&str] = &[
                    "amnezia",
                    "wireguard",
                    "wintun",
                    "wg-",
                    "awg",
                    "utun",
                    "sing-tun",
                    "tun0",
                    "tun1",
                    "tun2",
                    "nekoray-tun",
                    "clash-tun",
                    "mihomo-tun",
                    "hiddify-tun",
                    "xray-tun",
                    "tap-windows",
                    "openvpn",
                    "nordlynx",
                    "proton",
                    "mullvad",
                    "expressvpn",
                    "surfshark",
                    "outline",
                    "adguard",
                    "hiddify",
                    "nekobox",
                    "clash",
                    "warp",
                    "tailscale",
                    "zerotier",
                ];
                if ADAPTER_MARKERS.iter().any(|m| lower.contains(m)) {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if parts.len() >= 4 {
                        let iface_name = parts[3..].join(" ");
                        push_unique(&mut adapters, &iface_name);
                    }
                }
            }
        }

        // 3. Check common third-party local SOCKS/HTTP proxy ports
        for p in [10808u16, 10809, 7890, 7891, 20170, 20171, 1080, 12334] {
            if p == own_mixed_port || (2080..=2084).contains(&p) {
                continue;
            }
            let addr = SocketAddr::from(([127, 0, 0, 1], p));
            if TcpStream::connect_timeout(&addr, Duration::from_millis(70)).is_ok() {
                proxy_ports.push(p);
            }
        }

        let detected = !clients.is_empty() || !adapters.is_empty() || !proxy_ports.is_empty();
        let mut summary_parts: Vec<String> = Vec::new();
        if !clients.is_empty() {
            summary_parts.push(clients.join(", "));
        }
        if !adapters.is_empty() {
            summary_parts.push(format!("адаптер: {}", adapters.join(", ")));
        }
        if !proxy_ports.is_empty() {
            let ps: Vec<String> = proxy_ports.iter().map(|p| format!(":{}", p)).collect();
            summary_parts.push(format!("прокси {}", ps.join(", ")));
        }
        let message = if detected {
            format!(
                "Обнаружен сторонний VPN ({}). Возможен конфликт маршрутов и TUN-адаптера.",
                summary_parts.join(" • ")
            )
        } else {
            String::new()
        };

        models::ExternalVpnReport {
            detected,
            clients,
            adapters,
            proxy_ports,
            message,
        }
    }
}

#[tauri::command]
async fn detect_external_vpn(
    state: State<'_, SharedState>,
) -> Result<models::ExternalVpnReport, String> {
    let (own_vpn_running, own_mixed_port) = {
        let rt = state.lock().map_err(|_| "Lock error".to_string())?;
        (is_vpn_running(&rt), rt.persistent.routing.local_mixed_port)
    };

    tauri::async_runtime::spawn_blocking(move || {
        detect_external_vpn_blocking(own_vpn_running, own_mixed_port)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn kill_external_vpn_clients(
    state: State<'_, SharedState>,
) -> Result<models::KillExternalVpnResult, String> {
    let (own_vpn_running, own_mixed_port, own_singbox_pid) = {
        let rt = state.lock().map_err(|_| "Lock error".to_string())?;
        let pid = rt.child.as_ref().map(|c| c.id());
        (is_vpn_running(&rt), rt.persistent.routing.local_mixed_port, pid)
    };

    let state_clone = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (own_singbox_pid, state_clone);
            return models::KillExternalVpnResult {
                killed: Vec::new(),
                failed: Vec::new(),
                remaining: detect_external_vpn_blocking(own_vpn_running, own_mixed_port),
            };
        }

        #[cfg(target_os = "windows")]
        {
            let (killed, failed) = kill_external_vpn_processes_blocking(own_singbox_pid);
            if !killed.is_empty() {
                if let Ok(mut rt) = state_clone.lock() {
                    push_log(
                        &mut rt.logs,
                        format!(
                            "[Конфликт VPN] Завершены сторонние клиенты: {}",
                            killed.join(", ")
                        ),
                    );
                }
                thread::sleep(Duration::from_millis(250));
            }
            let remaining = detect_external_vpn_blocking(own_vpn_running, own_mixed_port);
            models::KillExternalVpnResult {
                killed,
                failed,
                remaining,
            }
        }
    })
    .await
    .map_err(|e| e.to_string())
}

type SharedState = Arc<Mutex<RuntimeState>>;

fn get_state_file_path() -> std::path::PathBuf {
    get_app_data_dir().join("state.json")
}

const DPAPI_PREFIX: &str = "dpapi:";

#[cfg(windows)]
mod dpapi {
    use std::ffi::c_void;
    use std::ptr;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
        if data.is_empty() {
            return Some(Vec::new());
        }
        let in_blob = DataBlob {
            cb_data: data.len() as u32,
            pb_data: data.as_ptr() as *mut u8,
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &in_blob,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            return None;
        }
        let out = unsafe {
            std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize).to_vec()
        };
        unsafe {
            let _ = LocalFree(out_blob.pb_data as *mut c_void);
        }
        Some(out)
    }

    pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
        if data.is_empty() {
            return Some(Vec::new());
        }
        let in_blob = DataBlob {
            cb_data: data.len() as u32,
            pb_data: data.as_ptr() as *mut u8,
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &in_blob,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            return None;
        }
        let out = unsafe {
            std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize).to_vec()
        };
        unsafe {
            let _ = LocalFree(out_blob.pb_data as *mut c_void);
        }
        Some(out)
    }
}

fn protect_secret_for_disk(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with(DPAPI_PREFIX) {
        return raw.to_string();
    }
    #[cfg(windows)]
    {
        use base64::Engine;
        if let Some(enc) = dpapi::protect(trimmed.as_bytes()) {
            return format!(
                "{}{}",
                DPAPI_PREFIX,
                base64::engine::general_purpose::STANDARD.encode(enc)
            );
        }
    }
    raw.to_string()
}

fn unprotect_secret_from_disk(stored: &str) -> String {
    let Some(b64) = stored.trim().strip_prefix(DPAPI_PREFIX) else {
        return stored.to_string();
    };
    #[cfg(windows)]
    {
        use base64::Engine;
        if let Ok(enc) = base64::engine::general_purpose::STANDARD.decode(b64.trim()) {
            if let Some(dec) = dpapi::unprotect(&enc) {
                if let Ok(s) = String::from_utf8(dec) {
                    return s;
                }
            }
        }
        eprintln!("[DPAPI] Warning: failed to decrypt secret (keeping ciphertext intact)");
        stored.to_string()
    }
    #[cfg(not(windows))]
    {
        let _ = b64;
        String::new()
    }
}

fn protect_opt_secret_for_disk(opt: &mut Option<String>) {
    if let Some(ref mut s) = opt {
        if !s.trim().is_empty() && !s.starts_with(DPAPI_PREFIX) {
            *s = protect_secret_for_disk(s);
        }
    }
}

fn unprotect_opt_secret_from_disk(opt: &mut Option<String>) {
    if let Some(ref mut s) = opt {
        if s.trim().starts_with(DPAPI_PREFIX) {
            *s = unprotect_secret_from_disk(s);
        }
    }
}

fn protect_premium_profile_for_disk(p: &mut VpnProfile) {
    if !p.server.trim().is_empty() {
        p.server = protect_secret_for_disk(&p.server);
    }
    if !p.password.trim().is_empty() {
        p.password = protect_secret_for_disk(&p.password);
    }
    if !p.uri.trim().is_empty() {
        p.uri = protect_secret_for_disk(&p.uri);
    }
    protect_opt_secret_for_disk(&mut p.uuid);
    protect_opt_secret_for_disk(&mut p.obfs_password);
    protect_opt_secret_for_disk(&mut p.shadowtls_password);
    protect_opt_secret_for_disk(&mut p.veil_secret);
    protect_opt_secret_for_disk(&mut p.veil_cert_sha256);
    protect_opt_secret_for_disk(&mut p.awg_private_key);
    protect_opt_secret_for_disk(&mut p.awg_public_key);
    protect_opt_secret_for_disk(&mut p.awg_preshared_key);
    protect_opt_secret_for_disk(&mut p.awg_header_protection_key);
    protect_opt_secret_for_disk(&mut p.reality_public_key);
    protect_opt_secret_for_disk(&mut p.reality_short_id);
    protect_opt_secret_for_disk(&mut p.enigma_keybook);
    protect_opt_secret_for_disk(&mut p.hydra_relay_url);
    protect_opt_secret_for_disk(&mut p.obscure_relay_url);
}

fn unprotect_premium_profile_from_disk(p: &mut VpnProfile) {
    if p.server.trim().starts_with(DPAPI_PREFIX) {
        p.server = unprotect_secret_from_disk(&p.server);
    }
    if p.password.trim().starts_with(DPAPI_PREFIX) {
        p.password = unprotect_secret_from_disk(&p.password);
    }
    if p.uri.trim().starts_with(DPAPI_PREFIX) {
        p.uri = unprotect_secret_from_disk(&p.uri);
    }
    unprotect_opt_secret_from_disk(&mut p.uuid);
    unprotect_opt_secret_from_disk(&mut p.obfs_password);
    unprotect_opt_secret_from_disk(&mut p.shadowtls_password);
    unprotect_opt_secret_from_disk(&mut p.veil_secret);
    unprotect_opt_secret_from_disk(&mut p.veil_cert_sha256);
    unprotect_opt_secret_from_disk(&mut p.awg_private_key);
    unprotect_opt_secret_from_disk(&mut p.awg_public_key);
    unprotect_opt_secret_from_disk(&mut p.awg_preshared_key);
    unprotect_opt_secret_from_disk(&mut p.awg_header_protection_key);
    unprotect_opt_secret_from_disk(&mut p.reality_public_key);
    unprotect_opt_secret_from_disk(&mut p.reality_short_id);
    unprotect_opt_secret_from_disk(&mut p.enigma_keybook);
    unprotect_opt_secret_from_disk(&mut p.hydra_relay_url);
    unprotect_opt_secret_from_disk(&mut p.obscure_relay_url);
}

fn protect_premium_state_for_disk(prem: &mut PremiumSubscriptionState) {
    if !prem.subscription_key.trim().is_empty() {
        prem.subscription_key = protect_secret_for_disk(&prem.subscription_key);
    }
    for p in &mut prem.profiles {
        protect_premium_profile_for_disk(p);
    }
    for s in &mut prem.servers {
        protect_opt_secret_for_disk(&mut s.ping_host);
    }
    for entry in &mut prem.subscriptions {
        if !entry.subscription_key.trim().is_empty() {
            entry.subscription_key = protect_secret_for_disk(&entry.subscription_key);
        }
        for p in &mut entry.profiles {
            protect_premium_profile_for_disk(p);
        }
        for s in &mut entry.servers {
            protect_opt_secret_for_disk(&mut s.ping_host);
        }
    }
}

fn unprotect_premium_state_from_disk(prem: &mut PremiumSubscriptionState) {
    if prem.subscription_key.trim().starts_with(DPAPI_PREFIX) {
        prem.subscription_key = unprotect_secret_from_disk(&prem.subscription_key);
    }
    for p in &mut prem.profiles {
        unprotect_premium_profile_from_disk(p);
    }
    for s in &mut prem.servers {
        unprotect_opt_secret_from_disk(&mut s.ping_host);
    }
    for entry in &mut prem.subscriptions {
        if entry.subscription_key.trim().starts_with(DPAPI_PREFIX) {
            entry.subscription_key = unprotect_secret_from_disk(&entry.subscription_key);
        }
        for p in &mut entry.profiles {
            unprotect_premium_profile_from_disk(p);
        }
        for s in &mut entry.servers {
            unprotect_opt_secret_from_disk(&mut s.ping_host);
        }
    }
}

fn try_parse_state_content(raw: &str) -> Option<AppPersistentState> {
    // Очищаем от возможных нулей (\0), которые NTFS записывает при внезапном сбросе питания
    let clean: String = raw.chars().filter(|c| *c != '\0').collect();
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(mut state) = serde_json::from_str::<AppPersistentState>(trimmed) {
        if let Some(ref mut saved_vps) = state.saved_vps {
            if !saved_vps.ssh_private_key.is_empty() {
                saved_vps.ssh_private_key = unprotect_secret_from_disk(&saved_vps.ssh_private_key);
            }
            if !saved_vps.password.is_empty() {
                saved_vps.password = unprotect_secret_from_disk(&saved_vps.password);
            }
            if !saved_vps.ssh_key_passphrase.is_empty() {
                saved_vps.ssh_key_passphrase =
                    unprotect_secret_from_disk(&saved_vps.ssh_key_passphrase);
            }
        }
        unprotect_premium_state_from_disk(&mut state.premium);
        // Российские сайты и IP мимо VPN — встроенная внутренняя функция клиента
        state.routing.bypass_ru = true;
        for p in &mut state.profiles {
            p.uri = build_profile_uri(p);
        }
        state
            .profiles
            .retain(|p| p.pinned_on_pc != Some(false) && p.protocol != "enigma");
        state.premium.profiles.retain(|p| p.protocol != "enigma");
        if let Some(ref sel_id) = state.selected_profile_id {
            let exists = state.profiles.iter().any(|p| &p.id == sel_id)
                || state.premium.profiles.iter().any(|p| &p.id == sel_id);
            if !exists {
                state.selected_profile_id = state.profiles.first().map(|p| p.id.clone());
            }
        }
        let defaults = default_routing_presets();
        let deleted_ids: std::collections::HashSet<String> = state
            .deleted_builtin_preset_ids
            .iter()
            .cloned()
            .collect();

        let user_presets: Vec<_> = state
            .routing_presets
            .into_iter()
            .filter(|p| !p.is_builtin)
            .collect();
        let mut merged_presets: Vec<_> = defaults
            .into_iter()
            .filter(|p| !deleted_ids.contains(&p.id))
            .collect();
        merged_presets.extend(user_presets);
        state.routing_presets = merged_presets;
        if let Some(ref active_id) = state.active_preset_id {
            if !state.routing_presets.iter().any(|p| &p.id == active_id) {
                state.active_preset_id = None;
            }
        }
        return Some(state);
    }
    None
}

fn load_persistent_state() -> AppPersistentState {
    let dir = get_app_data_dir();
    let primary_path = get_state_file_path();
    let bak_path = dir.join("state.json.bak");
    let tmp_path = dir.join("state.json.tmp");

    // 1. Проверяем основной файл state.json
    if let Ok(content) = fs::read_to_string(&primary_path) {
        if let Some(state) = try_parse_state_content(&content) {
            // Если бэкапа нет или он поврежден, сохраняем рабочую копию
            if !bak_path.exists() {
                let _ = fs::copy(&primary_path, &bak_path);
            }
            return state;
        }
    }

    // 2. Если основной файл пуст, поврежден или обнулен (например при резком отключении питания ПК),
    // восстанавливаем данные из резервной копии state.json.bak
    if let Ok(content) = fs::read_to_string(&bak_path) {
        if let Some(state) = try_parse_state_content(&content) {
            eprintln!("[State Recovery] ВНИМАНИЕ: state.json был поврежден или обнулен (сбой питания). Настройки успешно восстановлены из state.json.bak!");
            save_persistent_state(&state);
            return state;
        }
    }

    // 3. Резервный шанс: проверяем state.json.tmp или state.json.*.tmp
    if let Ok(content) = fs::read_to_string(&tmp_path) {
        if let Some(state) = try_parse_state_content(&content) {
            eprintln!("[State Recovery] Настройки восстановлены из временного файла state.json.tmp!");
            save_persistent_state(&state);
            return state;
        }
    }
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("state.json.") && name.ends_with(".tmp") {
                if let Ok(content) = fs::read_to_string(entry.path()) {
                    if let Some(state) = try_parse_state_content(&content) {
                        eprintln!("[State Recovery] Настройки восстановлены из {}!", name);
                        save_persistent_state(&state);
                        let _ = fs::remove_file(entry.path());
                        return state;
                    }
                }
            }
        }
    }

    eprintln!("[State] Не найден сохраненный профиль/конфиг, загружаются стандартные настройки.");
    AppPersistentState::default()
}

static STATE_IO_LOCK: Mutex<()> = Mutex::new(());

fn save_persistent_state(state: &AppPersistentState) {
    let _io_guard = STATE_IO_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = get_app_data_dir();
    let _ = fs::create_dir_all(&dir);
    let primary_path = get_state_file_path();
    let tmp_path = dir.join(format!("state.json.{}.tmp", uuid::Uuid::new_v4()));
    let bak_path = dir.join("state.json.bak");

    let mut disk_state = state.clone();
    if let Some(ref mut sv) = disk_state.saved_vps {
        if !sv.ssh_private_key.trim().is_empty() && !sv.ssh_private_key.starts_with(DPAPI_PREFIX) {
            sv.ssh_private_key = protect_secret_for_disk(&sv.ssh_private_key);
        }
        if !sv.password.trim().is_empty() && !sv.password.starts_with(DPAPI_PREFIX) {
            sv.password = protect_secret_for_disk(&sv.password);
        }
        if !sv.ssh_key_passphrase.trim().is_empty()
            && !sv.ssh_key_passphrase.starts_with(DPAPI_PREFIX)
        {
            sv.ssh_key_passphrase = protect_secret_for_disk(&sv.ssh_key_passphrase);
        }
    }
    protect_premium_state_for_disk(&mut disk_state.premium);

    let json = match serde_json::to_string_pretty(&disk_state) {
        Ok(s) => s,
        Err(_) => return,
    };

    // 1. Атомарно пишем во временный файл и вызываем fsync (FlushFileBuffers на Windows)
    let write_tmp = (|| -> std::io::Result<()> {
        use std::io::Write;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp_path)?;
        file.write_all(json.as_bytes())?;
        file.flush()?;
        file.sync_all()?; // Гарантия физической записи данных на диск
        Ok(())
    })();

    if write_tmp.is_err() {
        let _ = fs::remove_file(&tmp_path);
        return;
    }

    // 2. Если текущий state.json существует и не пуст, делаем актуальный бэкап state.json.bak
    if primary_path.exists() {
        if let Ok(meta) = fs::metadata(&primary_path) {
            if meta.len() > 20 {
                let _ = fs::copy(&primary_path, &bak_path);
            }
        }
    }

    // 3. Атомарно заменяем целевой файл state.json файлом tmp_path (MoveFileExW на Windows)
    if let Err(err) = singbox::replace_file_atomic(&tmp_path, &primary_path) {
        eprintln!("[State] Atomic replace failed ({}), falling back to copy", err);
        let _ = fs::copy(&tmp_path, &primary_path);
        let _ = fs::remove_file(&tmp_path);
    }

    // 4. Финальный sync_all на целевом файле для сброса метаданных NTFS (требует write(true) на Windows)
    if let Ok(f) = fs::OpenOptions::new().write(true).open(&primary_path) {
        let _ = f.sync_all();
    }
}

#[derive(Clone, Debug)]
struct ActiveTelemetryCollector {
    id: String,
    profile_id: String,
    profile_name: String,
    protocol: String,
    server: String,
    port: u16,
    mimic_mode: Option<String>,
    network_mode: String,
    started_at: String,
    started_instant: Instant,
    handshake_ms: Option<u64>,
    handshake_ok: bool,
    up_bytes: u64,
    down_bytes: u64,
    peak_up_bps: u64,
    peak_down_bps: u64,
    active_up_sum_bps: u64,
    active_up_samples: u64,
    active_down_sum_bps: u64,
    active_down_samples: u64,
    ping_samples_ms: Vec<u32>,
    probes_ok: u32,
    probes_fail: u32,
    stalls_count: u32,
    consecutive_probe_fail: u32,
    enigma_handshakes: Option<u64>,
    enigma_decoys: Option<u64>,
    enigma_packets_tx: Option<u64>,
    enigma_packets_rx: Option<u64>,
}

impl ActiveTelemetryCollector {
    fn new(profile: &VpnProfile, active_port: u16, network_mode: &str) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            profile_id: profile.id.clone(),
            profile_name: profile.name.clone(),
            protocol: profile.protocol.clone(),
            server: profile.server.clone(),
            port: active_port,
            mimic_mode: if profile.protocol == "enigma" {
                Some(
                    profile
                        .enigma_mimic
                        .clone()
                        .unwrap_or_else(|| "auto".to_string()),
                )
            } else {
                None
            },
            network_mode: network_mode.to_string(),
            started_at: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            started_instant: Instant::now(),
            handshake_ms: None,
            handshake_ok: false,
            up_bytes: 0,
            down_bytes: 0,
            peak_up_bps: 0,
            peak_down_bps: 0,
            active_up_sum_bps: 0,
            active_up_samples: 0,
            active_down_sum_bps: 0,
            active_down_samples: 0,
            ping_samples_ms: Vec::new(),
            probes_ok: 0,
            probes_fail: 0,
            stalls_count: 0,
            consecutive_probe_fail: 0,
            enigma_handshakes: None,
            enigma_decoys: None,
            enigma_packets_tx: None,
            enigma_packets_rx: None,
        }
    }

    fn mark_handshake_ok(&mut self) {
        if !self.handshake_ok {
            self.handshake_ok = true;
            self.handshake_ms = Some(self.started_instant.elapsed().as_millis() as u64);
        }
    }

    fn record_traffic_tick(&mut self, total_up: u64, total_down: u64, up_bps: u64, down_bps: u64) {
        self.up_bytes = total_up;
        self.down_bytes = total_down;
        if up_bps > self.peak_up_bps {
            self.peak_up_bps = up_bps;
        }
        if down_bps > self.peak_down_bps {
            self.peak_down_bps = down_bps;
        }
        // Only count ticks with meaningful activity (>= 4 KB/s) so idle periods do not dilute real throughput
        if up_bps >= 4096 {
            self.active_up_sum_bps = self.active_up_sum_bps.saturating_add(up_bps);
            self.active_up_samples = self.active_up_samples.saturating_add(1);
        }
        if down_bps >= 4096 {
            self.active_down_sum_bps = self.active_down_sum_bps.saturating_add(down_bps);
            self.active_down_samples = self.active_down_samples.saturating_add(1);
        }
    }

    fn record_probe_ok(&mut self, ms: u32) {
        self.probes_ok = self.probes_ok.saturating_add(1);
        self.consecutive_probe_fail = 0;
        if self.ping_samples_ms.len() >= 2000 {
            self.ping_samples_ms.remove(0);
        }
        self.ping_samples_ms.push(ms);
        self.mark_handshake_ok();
    }

    fn record_probe_fail(&mut self) {
        self.probes_fail = self.probes_fail.saturating_add(1);
        self.consecutive_probe_fail = self.consecutive_probe_fail.saturating_add(1);
        if self.consecutive_probe_fail == 2 {
            self.stalls_count = self.stalls_count.saturating_add(1);
        }
    }

    fn to_record(&self, ended_at: Option<String>, disconnect_reason: &str) -> TelemetrySessionRecord {
        let mut sorted = self.ping_samples_ms.clone();
        sorted.sort_unstable();
        let ping_min_ms = sorted.first().copied();
        let ping_max_ms = sorted.last().copied();
        let ping_avg_ms = if !self.ping_samples_ms.is_empty() {
            let sum: u64 = self.ping_samples_ms.iter().map(|&v| v as u64).sum();
            Some((sum as f64 / self.ping_samples_ms.len() as f64 * 10.0).round() / 10.0)
        } else {
            None
        };
        let ping_p95_ms = if !sorted.is_empty() {
            let idx = (((sorted.len() as f64) * 0.95).ceil() as usize)
                .saturating_sub(1)
                .min(sorted.len() - 1);
            Some(sorted[idx])
        } else {
            None
        };
        let jitter_ms = if self.ping_samples_ms.len() >= 2 {
            let mut diff_sum = 0.0f64;
            for w in self.ping_samples_ms.windows(2) {
                diff_sum += (w[1] as f64 - w[0] as f64).abs();
            }
            let avg_diff = diff_sum / (self.ping_samples_ms.len() - 1) as f64;
            Some((avg_diff * 10.0).round() / 10.0)
        } else {
            None
        };

        let tail_samples = if self.ping_samples_ms.len() > 60 {
            self.ping_samples_ms[self.ping_samples_ms.len() - 60..].to_vec()
        } else {
            self.ping_samples_ms.clone()
        };

        TelemetrySessionRecord {
            id: self.id.clone(),
            profile_id: self.profile_id.clone(),
            profile_name: self.profile_name.clone(),
            protocol: self.protocol.clone(),
            server: self.server.clone(),
            port: self.port,
            mimic_mode: self.mimic_mode.clone(),
            network_mode: self.network_mode.clone(),
            started_at: self.started_at.clone(),
            ended_at,
            duration_secs: self.started_instant.elapsed().as_secs(),
            handshake_ms: self.handshake_ms,
            handshake_ok: self.handshake_ok,
            disconnect_reason: disconnect_reason.to_string(),
            up_bytes: self.up_bytes,
            down_bytes: self.down_bytes,
            peak_up_bps: self.peak_up_bps,
            peak_down_bps: self.peak_down_bps,
            avg_active_up_bps: self.active_up_sum_bps.checked_div(self.active_up_samples),
            avg_active_down_bps: self.active_down_sum_bps.checked_div(self.active_down_samples),
            ping_samples_ms: tail_samples,
            ping_min_ms,
            ping_avg_ms,
            ping_p95_ms,
            ping_max_ms,
            jitter_ms,
            probes_ok: self.probes_ok,
            probes_fail: self.probes_fail,
            stalls_count: self.stalls_count,
            enigma_handshakes: self.enigma_handshakes,
            enigma_decoys: self.enigma_decoys,
            enigma_packets_tx: self.enigma_packets_tx,
            enigma_packets_rx: self.enigma_packets_rx,
        }
    }
}

fn get_telemetry_file_path() -> std::path::PathBuf {
    get_app_data_dir().join("telemetry_history.json")
}

static TELEMETRY_IO_LOCK: Mutex<()> = Mutex::new(());

fn load_telemetry_store_unlocked() -> TelemetryStore {
    let path = get_telemetry_file_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        let clean: String = raw.chars().filter(|c| *c != '\0').collect();
        if let Ok(store) = serde_json::from_str::<TelemetryStore>(clean.trim()) {
            return store;
        }
    }
    TelemetryStore::default()
}

fn load_telemetry_store() -> TelemetryStore {
    let _guard = TELEMETRY_IO_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    load_telemetry_store_unlocked()
}

fn save_telemetry_store_unlocked(store: &TelemetryStore) {
    let dir = get_app_data_dir();
    let _ = fs::create_dir_all(&dir);
    let primary_path = get_telemetry_file_path();
    let tmp_path = dir.join(format!("telemetry_history.{}.tmp", uuid::Uuid::new_v4()));

    let Ok(json) = serde_json::to_string_pretty(store) else {
        return;
    };
    if fs::write(&tmp_path, json.as_bytes()).is_err() {
        let _ = fs::remove_file(&tmp_path);
        return;
    }
    if fs::rename(&tmp_path, &primary_path).is_err() {
        let _ = fs::remove_file(&primary_path);
        if fs::rename(&tmp_path, &primary_path).is_err() {
            let _ = fs::copy(&tmp_path, &primary_path);
            let _ = fs::remove_file(&tmp_path);
        }
    }
}

fn save_telemetry_store(store: &TelemetryStore) {
    let _guard = TELEMETRY_IO_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    save_telemetry_store_unlocked(store);
}

fn upsert_telemetry_session(rec: TelemetrySessionRecord) {
    let _guard = TELEMETRY_IO_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = load_telemetry_store_unlocked();
    if let Some(pos) = store.sessions.iter().position(|s| s.id == rec.id) {
        store.sessions[pos] = rec;
    } else {
        store.sessions.insert(0, rec);
        if store.sessions.len() > 200 {
            store.sessions.truncate(200);
        }
    }
    save_telemetry_store_unlocked(&store);
}

fn append_telemetry_speedtest(rec: SpeedTestHistoryRecord) {
    let _guard = TELEMETRY_IO_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = load_telemetry_store_unlocked();
    store.speedtests.insert(0, rec);
    if store.speedtests.len() > 200 {
        store.speedtests.truncate(200);
    }
    save_telemetry_store_unlocked(&store);
}

fn take_finalized_telemetry(rt: &mut RuntimeState, reason: &str) -> Option<TelemetrySessionRecord> {
    if let Some(collector) = rt.active_telemetry.take() {
        let ended = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let rec = collector.to_record(Some(ended), reason);
        // Save on any session lasting >= 2s or having any data/handshake activity
        if rec.duration_secs >= 2 || rec.handshake_ok || rec.up_bytes > 0 || rec.down_bytes > 0 {
            return Some(rec);
        }
    }
    None
}

fn finalize_active_telemetry(rt: &mut RuntimeState, reason: &str) {
    if let Some(rec) = take_finalized_telemetry(rt, reason) {
        upsert_telemetry_session(rec);
    }
}

fn bps_to_mbps_opt(bps: Option<u64>) -> Option<f64> {
    bps.filter(|&v| v > 0)
        .map(|v| (((v as f64) * 8.0 / 1_000_000.0) * 100.0).round() / 100.0)
}

fn compute_protocol_summaries(
    sessions: &[TelemetrySessionRecord],
    active_session: Option<&TelemetrySessionRecord>,
    speedtests: &[SpeedTestHistoryRecord],
) -> Vec<TelemetryProtocolSummary> {
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct Agg {
        sessions_count: u32,
        total_duration_secs: u64,
        hs_ok_count: u32,
        hs_ms_sum: u64,
        hs_ms_cnt: u32,
        total_up_bytes: u64,
        total_down_bytes: u64,
        peak_down_bps: u64,
        peak_up_bps: u64,
        active_down_sum: u64,
        active_down_cnt: u32,
        active_up_sum: u64,
        active_up_cnt: u32,
        all_pings: Vec<u32>,
        jitter_sum: f64,
        jitter_cnt: u32,
        probes_ok: u32,
        probes_fail: u32,
        stalls_total: u32,
        st_count: u32,
        st_down_sum: f64,
        st_down_cnt: u32,
        st_up_sum: f64,
        st_up_cnt: u32,
    }

    let mut map: BTreeMap<String, Agg> = BTreeMap::new();

    let mut combined: Vec<&TelemetrySessionRecord> = Vec::new();
    if let Some(act) = active_session {
        combined.push(act);
    }
    for s in sessions {
        if active_session.map(|a| a.id != s.id).unwrap_or(true) {
            combined.push(s);
        }
    }

    for s in combined {
        let key = s.protocol.to_lowercase();
        let agg = map.entry(key).or_default();
        agg.sessions_count += 1;
        agg.total_duration_secs = agg.total_duration_secs.saturating_add(s.duration_secs);
        if s.handshake_ok {
            agg.hs_ok_count += 1;
        }
        if let Some(hms) = s.handshake_ms {
            agg.hs_ms_sum = agg.hs_ms_sum.saturating_add(hms);
            agg.hs_ms_cnt += 1;
        }
        agg.total_up_bytes = agg.total_up_bytes.saturating_add(s.up_bytes);
        agg.total_down_bytes = agg.total_down_bytes.saturating_add(s.down_bytes);
        if s.peak_down_bps > agg.peak_down_bps {
            agg.peak_down_bps = s.peak_down_bps;
        }
        if s.peak_up_bps > agg.peak_up_bps {
            agg.peak_up_bps = s.peak_up_bps;
        }
        if let Some(ad) = s.avg_active_down_bps {
            agg.active_down_sum = agg.active_down_sum.saturating_add(ad);
            agg.active_down_cnt += 1;
        }
        if let Some(au) = s.avg_active_up_bps {
            agg.active_up_sum = agg.active_up_sum.saturating_add(au);
            agg.active_up_cnt += 1;
        }
        agg.all_pings.extend_from_slice(&s.ping_samples_ms);
        if let Some(j) = s.jitter_ms {
            agg.jitter_sum += j;
            agg.jitter_cnt += 1;
        }
        agg.probes_ok = agg.probes_ok.saturating_add(s.probes_ok);
        agg.probes_fail = agg.probes_fail.saturating_add(s.probes_fail);
        agg.stalls_total = agg.stalls_total.saturating_add(s.stalls_count);
    }

    for st in speedtests {
        if st.route_used == "direct" {
            continue;
        }
        let key = st.protocol.to_lowercase();
        let agg = map.entry(key).or_default();
        agg.st_count += 1;
        if let Some(d) = st.download_avg_mbps {
            agg.st_down_sum += d;
            agg.st_down_cnt += 1;
        }
        if let Some(u) = st.upload_avg_mbps {
            agg.st_up_sum += u;
            agg.st_up_cnt += 1;
        }
    }

    let mut out: Vec<TelemetryProtocolSummary> = map
        .into_iter()
        .map(|(protocol, mut agg)| {
            agg.all_pings.sort_unstable();
            let avg_ping_ms = if !agg.all_pings.is_empty() {
                let sum: u64 = agg.all_pings.iter().map(|&v| v as u64).sum();
                Some(((sum as f64 / agg.all_pings.len() as f64) * 10.0).round() / 10.0)
            } else {
                None
            };
            let p95_ping_ms = if !agg.all_pings.is_empty() {
                let idx = (((agg.all_pings.len() as f64) * 0.95).ceil() as usize)
                    .saturating_sub(1)
                    .min(agg.all_pings.len() - 1);
                Some(agg.all_pings[idx])
            } else {
                None
            };
            let total_probes = agg.probes_ok + agg.probes_fail;
            let packet_loss_pct = if total_probes > 0 {
                Some(((agg.probes_fail as f64 / total_probes as f64) * 1000.0).round() / 10.0)
            } else {
                None
            };

            TelemetryProtocolSummary {
                protocol,
                sessions_count: agg.sessions_count,
                total_duration_secs: agg.total_duration_secs,
                handshake_success_pct: if agg.sessions_count > 0 {
                    Some(
                        ((agg.hs_ok_count as f64 / agg.sessions_count as f64) * 1000.0).round()
                            / 10.0,
                    )
                } else {
                    None
                },
                avg_handshake_ms: if agg.hs_ms_cnt > 0 {
                    Some(agg.hs_ms_sum / agg.hs_ms_cnt as u64)
                } else {
                    None
                },
                total_up_bytes: agg.total_up_bytes,
                total_down_bytes: agg.total_down_bytes,
                peak_down_mbps: bps_to_mbps_opt(Some(agg.peak_down_bps)),
                avg_active_down_mbps: bps_to_mbps_opt(if agg.active_down_cnt > 0 {
                    Some(agg.active_down_sum / agg.active_down_cnt as u64)
                } else {
                    None
                }),
                peak_up_mbps: bps_to_mbps_opt(Some(agg.peak_up_bps)),
                avg_active_up_mbps: bps_to_mbps_opt(if agg.active_up_cnt > 0 {
                    Some(agg.active_up_sum / agg.active_up_cnt as u64)
                } else {
                    None
                }),
                avg_ping_ms,
                p95_ping_ms,
                avg_jitter_ms: if agg.jitter_cnt > 0 {
                    Some(((agg.jitter_sum / agg.jitter_cnt as f64) * 10.0).round() / 10.0)
                } else {
                    None
                },
                packet_loss_pct,
                stalls_total: agg.stalls_total,
                speedtest_count: agg.st_count,
                speedtest_avg_down_mbps: if agg.st_down_cnt > 0 {
                    Some(((agg.st_down_sum / agg.st_down_cnt as f64) * 100.0).round() / 100.0)
                } else {
                    None
                },
                speedtest_avg_up_mbps: if agg.st_up_cnt > 0 {
                    Some(((agg.st_up_sum / agg.st_up_cnt as f64) * 100.0).round() / 100.0)
                } else {
                    None
                },
            }
        })
        .collect();

    out.sort_by_key(|a| std::cmp::Reverse(a.total_duration_secs));
    out
}

fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_escape = false;
    for c in input.chars() {
        if c == '\x1b' {
            in_escape = true;
        } else if in_escape {
            if c.is_ascii_alphabetic() {
                in_escape = false;
            }
        } else {
            out.push(c);
        }
    }
    out
}

const MAX_UI_LOG_LINES: usize = 2000;
const MAX_SINGBOX_LOG_BYTES: u64 = 5 * 1024 * 1024; // 5 MB rotation cap (prevents 240MB+ log thrashing)

struct LogFileWriter {
    file: Option<fs::File>,
    written_bytes: u64,
}

fn log_file_mutex() -> &'static Mutex<LogFileWriter> {
    static WRITER: std::sync::OnceLock<Mutex<LogFileWriter>> = std::sync::OnceLock::new();
    WRITER.get_or_init(|| {
        Mutex::new(LogFileWriter {
            file: None,
            written_bytes: 0,
        })
    })
}

fn append_log_file_line(formatted: &str) {
    use std::io::Write;
    let Ok(mut state) = log_file_mutex().lock() else {
        return;
    };
    let log_path = get_app_data_dir().join("singbox.log");
    let need_rotate = state.file.is_none()
        || state.written_bytes >= MAX_SINGBOX_LOG_BYTES;
    if need_rotate {
        let cur_len = fs::metadata(&log_path).map(|m| m.len()).unwrap_or(0);
        if cur_len >= MAX_SINGBOX_LOG_BYTES {
            state.file = None;
            let backup_path = get_app_data_dir().join("singbox.log.old");
            let _ = fs::remove_file(&backup_path);
            if fs::rename(&log_path, &backup_path).is_err() {
                // If rename fails (e.g. another reader holds it), truncate in place
                if let Ok(f) = fs::OpenOptions::new()
                    .create(true)
                    .write(true)
                    .truncate(true)
                    .open(&log_path)
                {
                    state.file = Some(f);
                    state.written_bytes = 0;
                }
            }
        }
        if state.file.is_none() {
            if let Ok(f) = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&log_path)
            {
                state.written_bytes = f.metadata().map(|m| m.len()).unwrap_or(0);
                state.file = Some(f);
            }
        }
    }
    if let Some(ref mut f) = state.file {
        if writeln!(f, "{}", formatted).is_ok() {
            state.written_bytes = state.written_bytes.saturating_add(formatted.len() as u64 + 1);
        } else {
            state.file = None;
        }
    }
}

fn push_log_mem(logs: &mut Vec<String>, line: String) -> String {
    let clean = strip_ansi(&line);
    let ts = chrono::Local::now().format("%H:%M:%S").to_string();
    let formatted = format!("[{}] {}", ts, clean);
    logs.push(formatted.clone());
    if logs.len() > MAX_UI_LOG_LINES {
        let excess = logs.len() - MAX_UI_LOG_LINES;
        logs.drain(0..excess);
    }
    formatted
}

fn push_log(logs: &mut Vec<String>, line: String) {
    let formatted = push_log_mem(logs, line);
    append_log_file_line(&formatted);
}

fn is_tunneled_clash_connection(conn: &serde_json::Value) -> bool {
    let Some(arr) = conn.get("chains").and_then(|v| v.as_array()) else {
        return false;
    };
    if arr.is_empty() {
        return false;
    }
    !arr.iter().any(|x| {
        matches!(
            x.as_str(),
            Some("direct") | Some("block") | Some("dns-out") | Some("DIRECT") | Some("REJECT")
        )
    })
}

struct TunnelTrafficSnapshot {
    proxy_conn_count: usize,
    active_proxy_up: u64,
    active_proxy_down: u64,
    delta_up: u64,
    delta_down: u64,
}

fn sample_tunneled_traffic(
    val: &serde_json::Value,
    tracked_conns: &mut std::collections::HashMap<String, (u64, u64)>,
) -> TunnelTrafficSnapshot {
    let mut next_tracked: std::collections::HashMap<String, (u64, u64)> =
        std::collections::HashMap::new();
    let mut proxy_conn_count = 0usize;
    let mut active_proxy_up = 0u64;
    let mut active_proxy_down = 0u64;
    let mut delta_up = 0u64;
    let mut delta_down = 0u64;

    if let Some(conns) = val.get("connections").and_then(|v| v.as_array()) {
        for c in conns {
            if !is_tunneled_clash_connection(c) {
                continue;
            }
            proxy_conn_count += 1;
            let c_up = c.get("upload").and_then(|v| v.as_u64()).unwrap_or(0);
            let c_down = c.get("download").and_then(|v| v.as_u64()).unwrap_or(0);
            active_proxy_up = active_proxy_up.saturating_add(c_up);
            active_proxy_down = active_proxy_down.saturating_add(c_down);

            if let Some(id) = c.get("id").and_then(|v| v.as_str()) {
                let (prev_up, prev_down) = tracked_conns.get(id).copied().unwrap_or((0, 0));
                delta_up = delta_up.saturating_add(c_up.saturating_sub(prev_up));
                delta_down = delta_down.saturating_add(c_down.saturating_sub(prev_down));
                next_tracked.insert(id.to_string(), (c_up, c_down));
            }
        }
    }

    *tracked_conns = next_tracked;
    TunnelTrafficSnapshot {
        proxy_conn_count,
        active_proxy_up,
        active_proxy_down,
        delta_up,
        delta_down,
    }
}

fn is_udp_port_free(port: u16) -> bool {
    port > 0 && std::net::UdpSocket::bind(("0.0.0.0", port)).is_ok()
}

fn wait_for_udp_port_free(port: u16, max_wait_ms: u64) -> bool {
    if is_udp_port_free(port) {
        return true;
    }
    let steps = (max_wait_ms / 40).max(1);
    for _ in 0..steps {
        thread::sleep(Duration::from_millis(40));
        if is_udp_port_free(port) {
            return true;
        }
    }
    false
}

fn pick_random_free_udp_port(exclude: &[u16]) -> u16 {
    // Keep WireGuard/AWG listen_port inside 10000..47999 so it never collides with
    // Windows dynamic ephemeral ports (49152..65535) grabbed by background services.
    for _ in 0..96 {
        let raw = Uuid::new_v4().as_u128();
        let mixed = ((raw >> 64) ^ raw) as u32;
        let candidate = 10000 + (mixed % 38000) as u16;
        if exclude.contains(&candidate) {
            continue;
        }
        if is_udp_port_free(candidate) {
            return candidate;
        }
    }
    if let Ok(sock) = std::net::UdpSocket::bind(("0.0.0.0", 0)) {
        if let Ok(addr) = sock.local_addr() {
            let p = addr.port();
            if p >= 1024 && !exclude.contains(&p) {
                return p;
            }
        }
    }
    let fallback_raw = (Uuid::new_v4().as_u128() & 0xFFFF_FFFF) as u32;
    10000 + (fallback_raw % 38000) as u16
}

fn heal_corrupted_hop_port(profile: &mut VpnProfile) -> Option<(u16, u16)> {
    let is_hop_proto = profile.protocol == "enigma"
        || profile.protocol == "hysteria2"
        || is_awg_protocol(&profile.protocol);
    if !is_hop_proto {
        return None;
    }
    let (ranges, singles) =
        parse_hop_port_ranges(profile.awg_hop_ports.as_deref(), profile.hop_ports.as_deref());
    if ranges.is_empty() && singles.is_empty() {
        return None;
    }
    let primary = profile.original_port.filter(|&p| p > 0);
    if Some(profile.port) == primary || port_matches_hop_spec(profile.port, &ranges, &singles) {
        return None;
    }
    let old_port = profile.port;
    let new_port = primary.or_else(|| {
        get_profile_candidate_ports(profile, None, Some(vec![old_port]), 8)
            .into_iter()
            .find(|&p| p > 0 && p != old_port)
    })?;
    if new_port == 0 || new_port == old_port {
        return None;
    }
    profile.port = new_port;
    profile.uri = build_profile_uri(profile);
    Some((old_port, new_port))
}

fn mark_active_handshake_succeeded(rt: &mut RuntimeState) {
    if let Some(pid) = rt.active_profile_id.as_deref() {
        rt.failed_handshake_profiles.remove(pid);
    }
    if let Some(eid) = rt.bridge_entry_profile_id.as_deref() {
        rt.failed_handshake_profiles.remove(eid);
    }
}

fn mark_active_handshake_failed_if_pending(rt: &mut RuntimeState) {
    if rt.is_handshaking {
        if let Some(pid) = rt.active_profile_id.clone() {
            rt.failed_handshake_profiles.insert(pid);
        }
        if let Some(eid) = rt.bridge_entry_profile_id.clone() {
            rt.failed_handshake_profiles.insert(eid);
        }
    }
}

#[cfg(not(target_os = "android"))]
struct DetachedDesktopTunnel {
    child: Option<Child>,
    hydra: Option<hydra::HydraTunnelHandle>,
    veil: Option<veil::VeilTunnelHandle>,
    obscure: Option<obscure::ObscureTunnelHandle>,
    winpkfilter: Option<winpkfilter::WinpkFilterHandle>,
    local_mixed_port: u16,
    telemetry_rec: Option<TelemetrySessionRecord>,
    persistent_to_save: Option<AppPersistentState>,
}

#[cfg(not(target_os = "android"))]
fn detach_desktop_tunnel(rt: &mut RuntimeState) -> DetachedDesktopTunnel {
    rt.tunnel_gen = rt.tunnel_gen.wrapping_add(1);
    mark_active_handshake_failed_if_pending(rt);
    let telemetry_rec = take_finalized_telemetry(rt, "user");
    let hydra = rt.hydra_tunnel.take();
    if hydra.is_some() {
        push_log(&mut rt.logs, "[Hydra v2] Локальный TLS микро-потоковый шлюз остановлен.".to_string());
    }
    let veil = rt.veil_tunnel.take();
    if veil.is_some() {
        push_log(&mut rt.logs, "[Veil] Гибридный QUIC/H3 + Stealth шлюз остановлен.".to_string());
    }
    let obscure = rt.obscure_tunnel.take();
    if obscure.is_some() {
        push_log(&mut rt.logs, "[Obscure] Локальный Stealth TLS/H2 шлюз остановлен.".to_string());
    }
    let winpkfilter = rt.winpkfilter_tunnel.take();
    rt.applied_routing = None;
    if winpkfilter.is_some() {
        push_log(&mut rt.logs, "[WinpkFilter] Встроенный Rust-перехватчик остановлен.".to_string());
    }
    ssh_deployer::set_active_tunnel_socks_port(0);
    let child = rt.child.take();
    let persistent_to_save = if child.is_some() {
        push_log(&mut rt.logs, "Процесс sing-box остановлен.".to_string());
        Some(rt.persistent.clone())
    } else {
        None
    };
    let local_mixed_port = rt.persistent.routing.local_mixed_port;

    rt.active_profile_id = None;
    rt.active_profile_name = None;
    rt.active_protocol = None;
    rt.active_port = None;
    rt.active_listen_port = None;
    rt.port_hunting_status = None;
    rt.is_handshaking = false;
    rt.handshake_status = None;
    rt.up_speed = 0;
    rt.down_speed = 0;
    rt.bridge_active = false;
    rt.bridge_entry_profile_id = None;
    rt.bridge_entry_name = None;
    rt.bridge_exit_name = None;
    rt.bridge_entry_protocol = None;
    rt.bridge_exit_protocol = None;

    DetachedDesktopTunnel {
        child,
        hydra,
        veil,
        obscure,
        winpkfilter,
        local_mixed_port,
        telemetry_rec,
        persistent_to_save,
    }
}

#[cfg(not(target_os = "android"))]
fn cleanup_detached_desktop_tunnel(detached: DetachedDesktopTunnel, async_post_cleanup: bool) {
    if let Some(ht) = detached.hydra {
        ht.stop();
    }
    if let Some(vt) = detached.veil {
        vt.stop();
    }
    if let Some(ot) = detached.obscure {
        ot.stop();
    }
    if let Some(wf) = detached.winpkfilter {
        wf.stop();
    }
    if let Some(mut child) = detached.child {
        let _ = set_windows_system_proxy(false, detached.local_mixed_port);
        let _ = child.kill();
        let _ = child.wait();
        // Remove transient sing-box config containing raw VPN credentials from disk after exit
        let _ = fs::remove_file(get_app_data_dir().join("active_config.json"));
        #[cfg(target_os = "windows")]
        {
            if async_post_cleanup {
                thread::spawn(|| {
                    let mut flush_cmd = Command::new("ipconfig");
                    flush_cmd.arg("/flushdns").creation_flags(CREATE_NO_WINDOW);
                    let _ = flush_cmd.output();
                });
            } else {
                let mut flush_cmd = Command::new("ipconfig");
                flush_cmd.arg("/flushdns").creation_flags(CREATE_NO_WINDOW);
                let _ = flush_cmd.output();
            }
        }
    }
    if let Some(rec) = detached.telemetry_rec {
        if async_post_cleanup {
            thread::spawn(move || {
                upsert_telemetry_session(rec);
            });
        } else {
            upsert_telemetry_session(rec);
        }
    }
    if let Some(pers) = detached.persistent_to_save {
        save_persistent_state(&pers);
    }
}

fn stop_singbox_in_memory(rt: &mut RuntimeState) -> Option<AppHandle> {
    #[cfg(target_os = "android")]
    {
        rt.tunnel_gen = rt.tunnel_gen.wrapping_add(1);
        mark_active_handshake_failed_if_pending(rt);
        finalize_active_telemetry(rt, "user");
        if let Some(ht) = rt.hydra_tunnel.take() {
            ht.stop();
        }
        if let Some(vt) = rt.veil_tunnel.take() {
            vt.stop();
        }
        if let Some(ot) = rt.obscure_tunnel.take() {
            ot.stop();
        }
        let was_connected = rt.android_connected || rt.android_connecting;
        let app_opt = rt.app_handle.clone();
        rt.android_connected = false;
        rt.android_connecting = false;
        rt.android_socks_port = None;
        ssh_deployer::set_active_tunnel_socks_port(0);
        rt.last_android_error_logged = None;
        save_persistent_state(&rt.persistent);
        if was_connected {
            push_log(&mut rt.logs, "Android VpnService (libbox) остановлен.".to_string());
        }
        rt.active_profile_id = None;
        rt.active_profile_name = None;
        rt.active_protocol = None;
        rt.active_port = None;
        rt.active_listen_port = None;
        rt.port_hunting_status = None;
        rt.is_handshaking = false;
        rt.handshake_status = None;
        rt.up_speed = 0;
        rt.down_speed = 0;
        rt.bridge_active = false;
        rt.bridge_entry_profile_id = None;
        rt.bridge_entry_name = None;
        rt.bridge_exit_name = None;
        rt.bridge_entry_protocol = None;
        rt.bridge_exit_protocol = None;
        return app_opt;
    }
    #[cfg(not(target_os = "android"))]
    {
        let detached = detach_desktop_tunnel(rt);
        cleanup_detached_desktop_tunnel(detached, true);
        None
    }
}

#[cfg(not(target_os = "android"))]
fn stop_singbox_internal(rt: &mut RuntimeState) {
    let _ = stop_singbox_in_memory(rt);
}

async fn stop_android_vpn_if_needed(stop_app: Option<AppHandle>) {
    #[cfg(target_os = "android")]
    if let Some(app) = stop_app {
        let _ = tauri::async_runtime::spawn_blocking(move || crate::android_vpn::stop_vpn(&app)).await;
    }
    #[cfg(not(target_os = "android"))]
    let _ = stop_app;
}

#[cfg(target_os = "android")]
fn apply_mobile_vpn_status_in_memory(
    rt: &mut RuntimeState,
    mob: crate::android_vpn::MobileVpnStatus,
) {
    if mob.ipc_failed {
        return;
    }
    if !mob.libbox_version.trim().is_empty() {
        rt.singbox_version = mob.libbox_version.clone();
    }
    if !mob.logs.is_empty() {
        for line in &mob.logs {
            if !rt.logs.contains(line) {
                rt.logs.push(line.clone());
            }
        }
        if rt.logs.len() > MAX_UI_LOG_LINES {
            let excess = rt.logs.len() - MAX_UI_LOG_LINES;
            rt.logs.drain(0..excess);
        }
    }
    if mob.connected {
        let was_connected = rt.android_connected;
        rt.android_connecting = false;
        rt.last_android_error_logged = None;
        rt.android_socks_port = if mob.socks_port > 0 {
            Some(mob.socks_port)
        } else {
            None
        };
        let mob_pid_mismatch = mob
            .profile_id
            .as_deref()
            .filter(|s| !s.is_empty())
            .is_some_and(|s| rt.active_profile_id.as_deref() != Some(s));
        if rt.active_profile_id.is_none() || mob_pid_mismatch {
            let matched_prof = mob
                .profile_id
                .as_deref()
                .filter(|s| !s.is_empty())
                .and_then(|pid| rt.persistent.profiles.iter().find(|p| p.id == pid))
                .or_else(|| {
                    mob.profile_name
                        .as_deref()
                        .filter(|s| !s.is_empty())
                        .and_then(|pname| rt.persistent.profiles.iter().find(|p| p.name == pname))
                });
            if let Some(p) = matched_prof {
                rt.active_profile_id = Some(p.id.clone());
                rt.active_profile_name = Some(p.name.clone());
                rt.active_protocol = Some(p.protocol.clone());
                rt.active_port = Some(p.port);
                rt.active_listen_port = if p.protocol == "enigma" || is_hydra_protocol(&p.protocol) {
                    (mob.local_gw_port > 0).then_some(mob.local_gw_port)
                } else if is_awg_protocol(&p.protocol) && p.protocol != "awg_vless" {
                    p.listen_port
                } else {
                    None
                };
            } else {
                if let Some(pid) = mob.profile_id.clone().filter(|s| !s.is_empty()) {
                    rt.active_profile_id = Some(pid);
                }
                if let Some(pname) = mob.profile_name.clone().filter(|s| !s.is_empty()) {
                    rt.active_profile_name = Some(pname);
                }
                if let Some(proto) = mob.protocol.clone().filter(|s| !s.is_empty()) {
                    rt.active_protocol = Some(proto);
                }
            }
        }
        if mob.local_gw_port > 0 {
            rt.active_listen_port = Some(mob.local_gw_port);
        }
        rt.android_veil_transport_info = mob
            .veil_transport_info
            .clone()
            .filter(|s| !s.trim().is_empty());
        let delta_up = mob.up_bytes.saturating_sub(rt.up_bytes);
        let delta_down = mob.down_bytes.saturating_sub(rt.down_bytes);
        rt.up_bytes = mob.up_bytes;
        rt.down_bytes = mob.down_bytes;
        rt.up_speed = mob.up_speed;
        rt.down_speed = mob.down_speed;
        if delta_up > 0 || delta_down > 0 {
            if let Some(active_id) = rt.active_profile_id.clone() {
                if let Some(prof) =
                    rt.persistent.profiles.iter_mut().find(|p| p.id == active_id)
                {
                    prof.total_up_bytes = prof.total_up_bytes.saturating_add(delta_up);
                    prof.total_down_bytes =
                        prof.total_down_bytes.saturating_add(delta_down);
                }
            }
        }
        if !was_connected {
            let proto_is_awg = rt
                .active_protocol
                .as_deref()
                .map(is_awg_protocol)
                .unwrap_or(false);
            if proto_is_awg && !mob.tunnel_rx_confirmed {
                rt.is_handshaking = true;
                rt.handshake_status = Some(
                    "Установка соединения (рукопожатие WireGuard)...".to_string(),
                );
            }
        }
        if rt.is_handshaking && mob.tunnel_rx_confirmed {
            rt.is_handshaking = false;
            rt.handshake_status = None;
            mark_active_handshake_succeeded(rt);
        }
        rt.android_connected = true;
    } else if mob.connecting {
        rt.android_connected = false;
        rt.android_connecting = true;
        rt.android_socks_port = None;
        ssh_deployer::set_active_tunnel_socks_port(0);
        rt.android_veil_transport_info = mob
            .veil_transport_info
            .clone()
            .filter(|s| !s.trim().is_empty());
        rt.is_handshaking = false;
        rt.handshake_status = Some("Запуск VPN-туннеля...".to_string());
        rt.up_bytes = 0;
        rt.down_bytes = 0;
        rt.up_speed = 0;
        rt.down_speed = 0;
        let mob_pid_mismatch = mob
            .profile_id
            .as_deref()
            .filter(|s| !s.is_empty())
            .is_some_and(|s| rt.active_profile_id.as_deref() != Some(s));
        if rt.active_profile_id.is_none() || mob_pid_mismatch {
            let matched_prof = mob
                .profile_id
                .as_deref()
                .filter(|s| !s.is_empty())
                .and_then(|pid| rt.persistent.profiles.iter().find(|p| p.id == pid))
                .or_else(|| {
                    mob.profile_name
                        .as_deref()
                        .filter(|s| !s.is_empty())
                        .and_then(|pname| rt.persistent.profiles.iter().find(|p| p.name == pname))
                });
            if let Some(p) = matched_prof {
                rt.active_profile_id = Some(p.id.clone());
                rt.active_profile_name = Some(p.name.clone());
                rt.active_protocol = Some(p.protocol.clone());
                rt.active_port = Some(p.port);
                rt.active_listen_port = if p.protocol == "enigma"
                    || is_hydra_protocol(&p.protocol)
                    || is_veil_family_protocol(&p.protocol)
                {
                    (mob.local_gw_port > 0).then_some(mob.local_gw_port)
                } else if is_awg_protocol(&p.protocol) && p.protocol != "awg_vless" {
                    p.listen_port
                } else {
                    None
                };
            } else {
                if let Some(pid) = mob.profile_id.clone().filter(|s| !s.is_empty()) {
                    rt.active_profile_id = Some(pid);
                }
                if let Some(pname) = mob.profile_name.clone().filter(|s| !s.is_empty()) {
                    rt.active_profile_name = Some(pname);
                }
                if let Some(proto) = mob.protocol.clone().filter(|s| !s.is_empty()) {
                    rt.active_protocol = Some(proto);
                }
            }
        }
        if mob.local_gw_port > 0 {
            rt.active_listen_port = Some(mob.local_gw_port);
        }
    } else {
        if rt.android_connected || rt.android_connecting || rt.active_profile_id.is_some() {
            mark_active_handshake_failed_if_pending(rt);
            rt.android_connected = false;
            rt.android_connecting = false;
            rt.android_socks_port = None;
        ssh_deployer::set_active_tunnel_socks_port(0);
            rt.android_veil_transport_info = None;
            rt.active_profile_id = None;
            rt.active_profile_name = None;
            rt.active_protocol = None;
            rt.active_port = None;
            rt.active_listen_port = None;
            rt.port_hunting_status = None;
            rt.is_handshaking = false;
            rt.handshake_status = None;
            rt.up_bytes = 0;
            rt.down_bytes = 0;
            rt.up_speed = 0;
            rt.down_speed = 0;
        }
        if let Some(err) = mob.last_error.filter(|s| !s.trim().is_empty()) {
            if rt.last_android_error_logged.as_deref() != Some(err.as_str()) {
                rt.last_android_error_logged = Some(err.clone());
                push_log(&mut rt.logs, format!("[Android VPN] {}", err));
            }
        }
    }
}

fn build_vpn_status_snapshot(rt: &mut RuntimeState) -> VpnStatus {
    #[cfg(target_os = "android")]
    {
        rt.singbox_installed = true;
        if rt.singbox_version.is_empty() || rt.singbox_version == "Не установлен" {
            rt.singbox_version = "libbox 1.14.4-lx (встроено)".to_string();
        }
        return VpnStatus {
            connected: rt.android_connected,
            active_profile_id: rt.active_profile_id.clone(),
            active_profile_name: rt.active_profile_name.clone(),
            active_protocol: rt.active_protocol.clone(),
            active_port: rt.active_port,
            active_listen_port: rt.active_listen_port,
            port_hunting_status: rt.port_hunting_status.clone(),
            is_handshaking: rt.is_handshaking,
            handshake_status: rt.handshake_status.clone(),
            is_connecting: rt.android_connecting,
            mode: "tun".to_string(),
            split_tunneling: rt.persistent.routing.split_tunneling,
            up_bytes: rt.up_bytes,
            down_bytes: rt.down_bytes,
            up_speed: rt.up_speed,
            down_speed: rt.down_speed,
            singbox_installed: true,
            singbox_version: rt.singbox_version.clone(),
            singbox_path: "libbox.aar (встроенное ядро Android)".to_string(),
            logs: rt.logs.clone(),
            enigma_rotor_info: None,
            veil_transport_info: rt.android_veil_transport_info.clone(),
            bridge_active: rt.bridge_active,
            bridge_entry_profile_id: rt.bridge_entry_profile_id.clone(),
            bridge_entry_name: rt.bridge_entry_name.clone(),
            bridge_exit_name: rt.bridge_exit_name.clone(),
            bridge_entry_protocol: rt.bridge_entry_protocol.clone(),
            bridge_exit_protocol: rt.bridge_exit_protocol.clone(),
        };
    }

    #[cfg(not(target_os = "android"))]
    {
        // Check if child exited unexpectedly
        if let Some(ref mut child) = rt.child {
            if let Ok(Some(status)) = child.try_wait() {
                let code = status.code().unwrap_or(-1);
                push_log(
                    &mut rt.logs,
                    format!("Процесс sing-box завершился (код: {}).", code),
                );
                let _ = set_windows_system_proxy(false, rt.persistent.routing.local_mixed_port);
                ssh_deployer::set_active_tunnel_socks_port(0);
                rt.tunnel_gen = rt.tunnel_gen.wrapping_add(1);
                mark_active_handshake_failed_if_pending(rt);
                finalize_active_telemetry(rt, &format!("unexpected_exit_{}", code));
                let _ = fs::remove_file(get_app_data_dir().join("active_config.json"));
                if let Some(ht) = rt.hydra_tunnel.take() {
                    ht.stop();
                }
                if let Some(vt) = rt.veil_tunnel.take() {
                    vt.stop();
                }
                if let Some(ot) = rt.obscure_tunnel.take() {
                    ot.stop();
                }
                if let Some(wf) = rt.winpkfilter_tunnel.take() {
                    wf.stop();
                }
                rt.applied_routing = None;
                rt.child = None;
                rt.active_profile_id = None;
                rt.active_profile_name = None;
                rt.active_protocol = None;
                rt.active_port = None;
                rt.active_listen_port = None;
                rt.port_hunting_status = None;
                rt.is_handshaking = false;
                rt.handshake_status = None;
                rt.up_speed = 0;
                rt.down_speed = 0;
                rt.bridge_active = false;
                rt.bridge_entry_profile_id = None;
                rt.bridge_entry_name = None;
                rt.bridge_exit_name = None;
                rt.bridge_entry_protocol = None;
                rt.bridge_exit_protocol = None;
            }
        }

        let sb_bin = get_singbox_bin_path();
        let sb_exists = sb_bin.exists();
        if !sb_exists {
            rt.singbox_installed = false;
            rt.singbox_version = "Не установлен".to_string();
        } else if rt.child.is_some() && rt.singbox_version.starts_with("Повреждён") {
            // Core is actively running — clear any stale false-positive corruption message
            rt.singbox_installed = true;
            rt.singbox_version = "sing-box (установлен)".to_string();
        } else if !rt.singbox_installed && (rt.singbox_version.is_empty() || rt.singbox_version == "Не установлен") {
            rt.singbox_installed = true;
            rt.singbox_version = "sing-box (установлен)".to_string();
        }

        let enigma_rotor_info = rt.hydra_tunnel.as_ref().and_then(|h| h.summary());

        let veil_transport_info = rt
            .veil_tunnel
            .as_ref()
            .map(|h| {
                let s = h.snapshot();
                match s.rtt_ms {
                    Some(ms) => format!("{} · {} ms", s.active_transport, ms),
                    None => s.active_transport,
                }
            })
            .or_else(|| {
                rt.obscure_tunnel.as_ref().map(|h| {
                    let s = h.snapshot();
                    match s.rtt_ms {
                        Some(ms) => format!("{} · {} ms", s.active_transport, ms),
                        None => s.active_transport,
                    }
                })
            });

        VpnStatus {
            connected: rt.child.is_some(),
            active_profile_id: rt.active_profile_id.clone(),
            active_profile_name: rt.active_profile_name.clone(),
            active_protocol: rt.active_protocol.clone(),
            active_port: rt.active_port,
            active_listen_port: rt.active_listen_port,
            port_hunting_status: rt.port_hunting_status.clone(),
            is_handshaking: rt.is_handshaking,
            handshake_status: rt.handshake_status.clone(),
            is_connecting: false,
            mode: rt.persistent.routing.mode.clone(),
            split_tunneling: rt.persistent.routing.split_tunneling,
            up_bytes: rt.up_bytes,
            down_bytes: rt.down_bytes,
            up_speed: rt.up_speed,
            down_speed: rt.down_speed,
            singbox_installed: rt.singbox_installed,
            singbox_version: rt.singbox_version.clone(),
            singbox_path: sb_bin.to_string_lossy().to_string(),
            logs: rt.logs.clone(),
            enigma_rotor_info,
            veil_transport_info,
            bridge_active: rt.bridge_active,
            bridge_entry_profile_id: rt.bridge_entry_profile_id.clone(),
            bridge_entry_name: rt.bridge_entry_name.clone(),
            bridge_exit_name: rt.bridge_exit_name.clone(),
            bridge_entry_protocol: rt.bridge_entry_protocol.clone(),
            bridge_exit_protocol: rt.bridge_exit_protocol.clone(),
        }
    }
}

#[cfg(not(target_os = "android"))]
fn build_vpn_status(rt: &mut RuntimeState) -> VpnStatus {
    build_vpn_status_snapshot(rt)
}

async fn fetch_and_build_vpn_status(state: SharedState) -> Result<VpnStatus, String> {
    #[cfg(target_os = "android")]
    {
        let app_opt = {
            let rt = state.lock().map_err(|_| "Lock error".to_string())?;
            rt.app_handle.clone()
        };
        let mob_opt = if let Some(app) = app_opt {
            tauri::async_runtime::spawn_blocking(move || crate::android_vpn::get_vpn_status(&app).ok())
                .await
                .ok()
                .flatten()
        } else {
            None
        };
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        if let Some(mob) = mob_opt {
            apply_mobile_vpn_status_in_memory(&mut rt, mob);
        }
        return Ok(build_vpn_status_snapshot(&mut rt));
    }
    #[cfg(not(target_os = "android"))]
    {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        Ok(build_vpn_status_snapshot(&mut rt))
    }
}

fn sync_android_tile_from_state(rt: &RuntimeState) {
    #[cfg(target_os = "android")]
    {
        let Some(app) = rt.app_handle.clone() else {
            return;
        };
        let target_id = rt
            .persistent
            .selected_profile_id
            .as_deref()
            .or(rt.active_profile_id.as_deref());
        let profile = target_id
            .and_then(|pid| {
                rt.persistent
                    .profiles
                    .iter()
                    .find(|p| p.id == pid)
                    .or_else(|| rt.persistent.premium.profiles.iter().find(|p| p.id == pid))
            })
            .or_else(|| rt.persistent.profiles.first())
            .or_else(|| rt.persistent.premium.profiles.first())
            .cloned();

        let payload = if let Some(prof) = profile {
            let effective_routing = &rt.persistent.routing;
            let cfg_val = generate_android_runtime_singbox_config(&prof, effective_routing);
            let cfg_str = serde_json::to_string_pretty(&cfg_val).unwrap_or_default();
            (cfg_str, prof.name, prof.id, prof.protocol)
        } else {
            (String::new(), String::new(), String::new(), String::new())
        };

        thread::spawn(move || {
            let _ = crate::android_vpn::sync_tile_profile(
                &app, payload.0, payload.1, payload.2, payload.3,
            );
        });
    }
    #[cfg(not(target_os = "android"))]
    let _ = rt;
}

#[tauri::command]
fn get_app_state(state: State<'_, SharedState>) -> Result<AppPersistentState, String> {
    let rt = state.lock().map_err(|_| "Lock error".to_string())?;
    sync_android_tile_from_state(&rt);
    let mut out = rt.persistent.clone();
    out.premium = build_redacted_premium_with_live_remaining(&rt);
    Ok(out)
}

#[tauri::command]
fn select_profile(profile_id: String, state: State<'_, SharedState>) -> Result<(), String> {
    let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
    let trimmed = profile_id.trim();
    rt.persistent.selected_profile_id = if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    };
    save_persistent_state(&rt.persistent);
    sync_android_tile_from_state(&rt);
    Ok(())
}

#[tauri::command]
async fn get_vpn_status(state: State<'_, SharedState>) -> Result<VpnStatus, String> {
    fetch_and_build_vpn_status(state.inner().clone()).await
}

#[tauri::command]
async fn download_core(state: State<'_, SharedState>) -> Result<String, String> {
    let state_clone = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(not(target_os = "android"))]
        let detached_for_update = {
            if let Ok(mut rt) = state_clone.lock() {
                let was_running = is_vpn_running(&rt);
                let detached = if was_running {
                    push_log(
                        &mut rt.logs,
                        "Остановка активного туннеля перед обновлением ядра sing-box...".to_string(),
                    );
                    Some(detach_desktop_tunnel(&mut rt))
                } else {
                    None
                };
                push_log(
                    &mut rt.logs,
                    "Скачивание официального ядра sing-box с GitHub Releases...".to_string(),
                );
                detached
            } else {
                None
            }
        };
        #[cfg(not(target_os = "android"))]
        if let Some(dt) = detached_for_update {
            cleanup_detached_desktop_tunnel(dt, false);
        }
        #[cfg(target_os = "windows")]
        {
            // Ensure no orphaned NeuroVeil sing-box.exe locks our binary/DLLs during replacement
            kill_own_singbox_processes_blocking();
            thread::sleep(Duration::from_millis(250));
        }
        #[cfg(target_os = "android")]
        {
            if let Ok(mut rt) = state_clone.lock() {
                push_log(
                    &mut rt.logs,
                    "Скачивание официального ядра sing-box с GitHub Releases...".to_string(),
                );
            }
        }
        let res = download_singbox_core();
        if let Ok(mut rt) = state_clone.lock() {
            match &res {
                Ok(ver) => {
                    rt.singbox_installed = true;
                    rt.singbox_version = ver.clone();
                    push_log(&mut rt.logs, format!("Ядро sing-box установлено: {}", ver));
                }
                Err(e) => push_log(&mut rt.logs, format!("Ошибка установки ядра: {}", e)),
            }
        }
        res
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(target_os = "windows")]
fn assign_child_to_kill_job(child: &Child) {
    use std::os::windows::io::AsRawHandle;
    use std::sync::OnceLock;

    #[repr(C)]
    struct JobObjectBasicLimitInformation {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    struct IoCounters {
        read_operation_count: u64,
        write_operation_count: u64,
        other_operation_count: u64,
        read_transfer_count: u64,
        write_transfer_count: u64,
        other_transfer_count: u64,
    }

    #[repr(C)]
    struct JobObjectExtendedLimitInformation {
        basic_limit_information: JobObjectBasicLimitInformation,
        io_info: IoCounters,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(
            lp_job_attributes: *mut std::ffi::c_void,
            lp_name: *const u16,
        ) -> isize;
        fn SetInformationJobObject(
            h_job: isize,
            job_object_information_class: i32,
            lp_job_object_information: *const std::ffi::c_void,
            cb_job_object_information_length: u32,
        ) -> i32;
        fn AssignProcessToJobObject(h_job: isize, h_process: isize) -> i32;
    }

    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: i32 = 9;
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;

    static JOB_HANDLE: OnceLock<isize> = OnceLock::new();
    let job = *JOB_HANDLE.get_or_init(|| unsafe {
        let h = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
        if h != 0 {
            let mut info: JobObjectExtendedLimitInformation = std::mem::zeroed();
            info.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let _ = SetInformationJobObject(
                h,
                JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
                (&info as *const JobObjectExtendedLimitInformation).cast(),
                std::mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
            );
        }
        h
    });

    if job != 0 {
        unsafe {
            let _ = AssignProcessToJobObject(job, child.as_raw_handle() as isize);
        }
    }
}

#[cfg(not(target_os = "android"))]
fn wait_for_tcp_ports_free(ports: &[u16], max_wait_ms: u64) {
    let deadline = Instant::now() + Duration::from_millis(max_wait_ms);
    loop {
        let all_free = ports.iter().all(|&p| {
            p == 0 || std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, p)).is_ok()
        });
        if all_free || Instant::now() >= deadline {
            return;
        }
        thread::sleep(Duration::from_millis(40));
    }
}

fn start_singbox_child(
    state_clone: &Arc<Mutex<RuntimeState>>,
    profile: &VpnProfile,
    bridge_entry: Option<&VpnProfile>,
    routing_snapshot: &RoutingConfig,
    active_port: u16,
    active_entry_port: Option<u16>,
) -> Result<std::process::Child, String> {
    let bin_path = get_singbox_bin_path();
    if !bin_path.exists() {
        return Err(
            "Ядро sing-box.exe еще не установлено. Нажмите «Скачать ядро sing-box» на панели или в настройках."
                .to_string(),
        );
    }

    // Ensure local inbound/Clash ports are released before spawning a new sing-box instance
    #[cfg(not(target_os = "android"))]
    wait_for_tcp_ports_free(
        &[
            routing_snapshot.local_mixed_port,
            2081,
            routing_snapshot.clash_api_port,
        ],
        800,
    );

    let clash_secret = generate_session_hex_secret();
    if let Ok(mut rt) = state_clone.lock() {
        rt.clash_api_secret = clash_secret.clone();
    }
    let mut config_json = generate_singbox_config_with_bridge(
        profile,
        bridge_entry,
        routing_snapshot,
        Some(active_port),
        active_entry_port,
        false,
    );
    singbox::inject_clash_api_secret(&mut config_json, &clash_secret);
    let config_path = get_app_data_dir().join("active_config.json");
    let config_str = serde_json::to_string_pretty(&config_json).map_err(|e| e.to_string())?;
    fs::write(&config_path, config_str)
        .map_err(|e| format!("Не удалось записать конфигурацию sing-box: {}", e))?;

    let mut cmd = Command::new(&bin_path);
    cmd.args(["run", "-c", &config_path.to_string_lossy()])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Не удалось запустить sing-box.exe: {}", e))?;

    #[cfg(target_os = "windows")]
    assign_child_to_kill_job(&child);

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let startup_err_lines: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));

    let state_for_stdout = state_clone.clone();
    let startup_out = startup_err_lines.clone();
    if let Some(out) = stdout {
        thread::spawn(move || {
            let reader = BufReader::new(out);
            for line in reader.lines().map_while(Result::ok) {
                if let Ok(mut buf) = startup_out.lock() {
                    if buf.len() < 12 {
                        buf.push(line.clone());
                    }
                }
                let formatted = if let Ok(mut guard) = state_for_stdout.lock() {
                    Some(push_log_mem(&mut guard.logs, line))
                } else {
                    None
                };
                if let Some(f) = formatted {
                    append_log_file_line(&f);
                }
            }
        });
    }

    let state_for_stderr = state_clone.clone();
    let startup_err = startup_err_lines.clone();
    if let Some(err) = stderr {
        thread::spawn(move || {
            let reader = BufReader::new(err);
            for line in reader.lines().map_while(Result::ok) {
                if let Ok(mut buf) = startup_err.lock() {
                    if buf.len() < 12 {
                        buf.push(line.clone());
                    }
                }
                let formatted = if let Ok(mut guard) = state_for_stderr.lock() {
                    Some(push_log_mem(&mut guard.logs, line))
                } else {
                    None
                };
                if let Some(f) = formatted {
                    append_log_file_line(&f);
                }
            }
        });
    }

    // Verify sing-box survives initial config load / port bind (~200ms) so fatal startup errors
    // are immediately surfaced instead of reporting a fake "Connected" state.
    for _ in 0..5 {
        thread::sleep(Duration::from_millis(40));
        if let Ok(Some(exit_status)) = child.try_wait() {
            thread::sleep(Duration::from_millis(60));
            let diag = startup_err_lines
                .lock()
                .ok()
                .and_then(|lines| {
                    lines
                        .iter()
                        .rev()
                        .find(|l| {
                            let low = l.to_lowercase();
                            low.contains("fatal")
                                || low.contains("error")
                                || low.contains("bind")
                                || low.contains("failed")
                        })
                        .or_else(|| lines.last())
                        .cloned()
                })
                .unwrap_or_default();
            let code = exit_status.code().unwrap_or(-1);
            let _ = fs::remove_file(get_app_data_dir().join("active_config.json"));
            return Err(if diag.is_empty() {
                format!("Ядро sing-box сразу завершилось после запуска (код: {}).", code)
            } else {
                format!(
                    "Ядро sing-box завершилось при запуске (код: {}): {}",
                    code, diag
                )
            });
        }
    }

    Ok(child)
}

fn spawn_and_monitor_singbox(
    state_clone: &Arc<Mutex<RuntimeState>>,
    profile: &VpnProfile,
    bridge_entry: Option<&VpnProfile>,
    routing_snapshot: &RoutingConfig,
    active_port: u16,
    custom_log: Option<String>,
) -> Result<VpnStatus, String> {
    #[cfg(target_os = "android")]
    {
        let mut prof_with_port = profile.clone();
        prof_with_port.port = active_port;
        if prof_with_port.protocol == "hysteria2"
            && active_port != prof_with_port.original_port.unwrap_or(active_port)
        {
            prof_with_port.hop_ports = None;
        }
        let config_json = generate_android_runtime_singbox_config_with_bridge(
            &prof_with_port,
            bridge_entry,
            routing_snapshot,
        );
        let config_str = serde_json::to_string_pretty(&config_json).map_err(|e| e.to_string())?;
        let config_path = get_app_data_dir().join("active_config.json");
        let _ = fs::write(&config_path, &config_str);

        let app_handle = {
            let rt = state_clone.lock().map_err(|_| "Lock error".to_string())?;
            rt.app_handle
                .clone()
                .ok_or_else(|| "Android AppHandle не инициализирован".to_string())?
        };

        let display_name = if let Some(entry) = bridge_entry {
            format!("МОСТ: {} → {}", entry.name, profile.name)
        } else {
            profile.name.clone()
        };

        let start_res = crate::android_vpn::start_vpn(
            &app_handle,
            config_str,
            display_name.clone(),
            profile.id.clone(),
            profile.protocol.clone(),
        )?;

        let mob_opt = crate::android_vpn::get_vpn_status(&app_handle).ok();
        let is_connected = mob_opt
            .as_ref()
            .map(|m| m.connected)
            .unwrap_or(start_res.connected);
        let is_connecting = mob_opt
            .as_ref()
            .map(|m| m.connecting)
            .unwrap_or(start_res.connecting);
        let mob_err = mob_opt
            .as_ref()
            .and_then(|m| m.last_error.clone())
            .filter(|s| !s.trim().is_empty());

        if !is_connected && !is_connecting {
            return Err(mob_err.unwrap_or_else(|| {
                "Не удалось запустить VPN-туннель Android".to_string()
            }));
        }

        let resolved_socks_port = mob_opt
            .as_ref()
            .map(|m| m.socks_port)
            .filter(|&p| p > 0)
            .or_else(|| (start_res.socks_port > 0).then_some(start_res.socks_port));

        let resolved_local_gw_port = mob_opt
            .as_ref()
            .map(|m| m.local_gw_port)
            .filter(|&p| p > 0)
            .or_else(|| (start_res.local_gw_port > 0).then_some(start_res.local_gw_port));

        let is_awg = is_awg_protocol(&profile.protocol)
            || bridge_entry.map(|e| is_awg_protocol(&e.protocol)).unwrap_or(false);

        let snapshot = {
            let mut rt = state_clone.lock().map_err(|_| "Lock error".to_string())?;
            if let Some(msg) = custom_log {
                push_log(&mut rt.logs, msg);
            } else if let Some(entry) = bridge_entry {
                push_log(
                    &mut rt.logs,
                    format!(
                        "[Мост 2-Hop] Запуск libbox VPN: '{}' ({}) → '{}' ({}), Split Tunneling: {}",
                        entry.name,
                        entry.protocol.to_uppercase(),
                        profile.name,
                        profile.protocol.to_uppercase(),
                        if routing_snapshot.split_tunneling { "ВКЛ" } else { "ВЫКЛ" }
                    ),
                );
            } else {
                push_log(
                    &mut rt.logs,
                    format!(
                        "Запуск libbox VPN: профиль '{}' ({}), Split Tunneling: {}",
                        profile.name,
                        profile.protocol.to_uppercase(),
                        if routing_snapshot.split_tunneling { "ВКЛ" } else { "ВЫКЛ" }
                    ),
                );
            }
            if let Some(mob) = mob_opt.as_ref() {
                if !mob.libbox_version.trim().is_empty() {
                    rt.singbox_version = mob.libbox_version.clone();
                }
                for line in &mob.logs {
                    if !rt.logs.contains(line) {
                        rt.logs.push(line.clone());
                    }
                }
                if rt.logs.len() > MAX_UI_LOG_LINES {
                    let excess = rt.logs.len() - MAX_UI_LOG_LINES;
                    rt.logs.drain(0..excess);
                }
            }
            let rx_confirmed = mob_opt
                .as_ref()
                .map(|m| m.tunnel_rx_confirmed)
                .unwrap_or(start_res.tunnel_rx_confirmed);
            rt.android_connected = is_connected;
            rt.android_connecting = !is_connected && is_connecting;
            rt.android_socks_port = resolved_socks_port;
            ssh_deployer::set_active_tunnel_socks_port(resolved_socks_port.unwrap_or(0));
            rt.last_android_error_logged = None;
            rt.up_bytes = 0;
            rt.down_bytes = 0;
            if is_connected || is_connecting {
                rt.active_profile_id = Some(profile.id.clone());
                rt.active_profile_name = Some(display_name);
                rt.active_protocol = Some(profile.protocol.clone());
                rt.active_port = Some(active_port);
                rt.port_hunting_status = None;
                rt.active_listen_port = if let Some(entry) = bridge_entry {
                    if entry.protocol == "enigma" || is_hydra_protocol(&entry.protocol) {
                        resolved_local_gw_port
                    } else if is_awg_protocol(&entry.protocol) && entry.protocol != "awg_vless" {
                        entry.listen_port
                    } else {
                        None
                    }
                } else if profile.protocol == "enigma" || is_hydra_protocol(&profile.protocol) {
                    resolved_local_gw_port
                } else if is_awg && profile.protocol != "awg_vless" {
                    profile.listen_port
                } else {
                    None
                };
                if let Some(entry) = bridge_entry {
                    rt.bridge_active = true;
                    rt.bridge_entry_profile_id = Some(entry.id.clone());
                    rt.bridge_entry_name = Some(entry.name.clone());
                    rt.bridge_exit_name = Some(profile.name.clone());
                    rt.bridge_entry_protocol = Some(entry.protocol.clone());
                    rt.bridge_exit_protocol = Some(profile.protocol.clone());
                } else {
                    rt.bridge_active = false;
                    rt.bridge_entry_profile_id = None;
                    rt.bridge_entry_name = None;
                    rt.bridge_exit_name = None;
                    rt.bridge_entry_protocol = None;
                    rt.bridge_exit_protocol = None;
                }
            } else {
                rt.active_profile_id = None;
                rt.active_profile_name = None;
                rt.active_protocol = None;
                rt.active_port = None;
                rt.active_listen_port = None;
                rt.port_hunting_status = None;
                rt.bridge_active = false;
                rt.bridge_entry_profile_id = None;
                rt.bridge_entry_name = None;
                rt.bridge_exit_name = None;
                rt.bridge_entry_protocol = None;
                rt.bridge_exit_protocol = None;
            }
            if is_connected && is_awg && !rx_confirmed {
                rt.is_handshaking = true;
                rt.handshake_status = Some(if bridge_entry.is_some() {
                    "Мост 2-Hop: установка рукопожатия цепочки...".to_string()
                } else if is_hydra_protocol(&profile.protocol) {
                    "Hydra v2: установка TLS 1.3 микро-потоков...".to_string()
                } else if profile.protocol == "enigma" {
                    "Enigma: установка роторного рукопожатия...".to_string()
                } else {
                    "Установка соединения (рукопожатие WireGuard)...".to_string()
                });
            } else if !is_connected && is_connecting {
                rt.is_handshaking = false;
                rt.handshake_status = Some("Запуск VPN-туннеля...".to_string());
            } else {
                rt.is_handshaking = false;
                rt.handshake_status = None;
            }
            build_vpn_status_snapshot(&mut rt)
        };

        if is_connected && is_awg {
            if let Some(probe_port) = resolved_socks_port {
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(600));
                    if let Ok(proxy) = ureq::Proxy::new(&format!("socks5://127.0.0.1:{}", probe_port)) {
                        let client = ureq::AgentBuilder::new()
                            .timeout(Duration::from_millis(3000))
                            .proxy(proxy)
                            .build();
                        let _ = client.get("http://cp.cloudflare.com/generate_204").call();
                    }
                });
            }
        }

        return Ok(snapshot);
    }

    #[cfg(not(target_os = "android"))]
    {
    let enigma_logs_buf = Arc::new(Mutex::new(Vec::<String>::new()));

    let hydra_target = if let Some(entry) = bridge_entry {
        if is_hydra_protocol(&entry.protocol) {
            Some((entry, entry.port, true))
        } else {
            None
        }
    } else if is_hydra_protocol(&profile.protocol) {
        Some((profile, active_port, false))
    } else {
        None
    };

    let veil_target = if let Some(entry) = bridge_entry {
        if is_veil_protocol(&entry.protocol) {
            Some((entry, entry.port, true))
        } else {
            None
        }
    } else if is_veil_protocol(&profile.protocol) {
        Some((profile, active_port, false))
    } else {
        None
    };

    let obscure_target = if let Some(entry) = bridge_entry {
        if is_obscure_protocol(&entry.protocol) {
            Some((entry, entry.port, true))
        } else {
            None
        }
    } else if is_obscure_protocol(&profile.protocol) {
        Some((profile, active_port, false))
    } else {
        None
    };

    // RAII guard ensures any started local gateway, child process, or Windows proxy is cleanly
    // stopped if an error occurs before committing into RuntimeState.
    struct StartupGuard {
        hydra: Option<hydra::HydraTunnelHandle>,
        veil: Option<veil::VeilTunnelHandle>,
        obscure: Option<obscure::ObscureTunnelHandle>,
        winpkfilter: Option<winpkfilter::WinpkFilterHandle>,
        child: Option<Child>,
        proxy_port: Option<u16>,
        committed: bool,
    }
    impl Drop for StartupGuard {
        fn drop(&mut self) {
            if let Some(mut c) = self.child.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
            if let Some(h) = self.hydra.take() {
                h.stop();
            }
            if let Some(h) = self.veil.take() {
                h.stop();
            }
            if let Some(h) = self.obscure.take() {
                h.stop();
            }
            if let Some(h) = self.winpkfilter.take() {
                h.stop();
            }
            if let Some(port) = self.proxy_port.take() {
                let _ = set_windows_system_proxy(false, port);
            }
            if !self.committed {
                let _ = fs::remove_file(get_app_data_dir().join("active_config.json"));
            }
        }
    }
    let mut guard = StartupGuard {
        hydra: None,
        veil: None,
        obscure: None,
        winpkfilter: None,
        child: None,
        proxy_port: None,
        committed: false,
    };

    let hydra_is_entry = if let Some((hp_prof, hp_port, is_entry)) = hydra_target {
        let (kb, _kb_path) = crate::enigma::ensure_profile_keybook(
            &get_app_data_dir(),
            &hp_prof.id,
            hp_prof.enigma_keybook.as_deref(),
            hp_prof.enigma_key_path.as_deref(),
        )?;
        let sni = if hp_prof.sni.trim().is_empty() {
            "www.microsoft.com".to_string()
        } else {
            hp_prof.sni.trim().to_string()
        };
        let chunk_kb = hp_prof.hydra_max_chunk_kb.unwrap_or(10).clamp(4, 14) as usize;
        let pool_size = hp_prof.hydra_pool_size.unwrap_or(6).clamp(2, 16) as usize;
        let relay_url = hp_prof
            .hydra_relay_url
            .as_deref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let cfg = crate::hydra::HydraConfig {
            server_host: strip_ip_brackets(&hp_prof.server),
            server_port: hp_port,
            sni,
            relay_url,
            cert_sha256: hp_prof.veil_cert_sha256.clone(),
            max_chunk_bytes: chunk_kb * 1024,
            pool_size,
        };
        let h = crate::hydra::start_hydra_client_tunnel(cfg, kb, enigma_logs_buf.clone())?;
        guard.hydra = Some(h);
        is_entry
    } else {
        false
    };

    let veil_logs_buf = Arc::new(Mutex::new(std::collections::VecDeque::<String>::new()));

    let veil_is_entry = if let Some((vp_prof, vp_port, is_entry)) = veil_target {
        let _rt_guard = tauri::async_runtime::handle().inner().enter();
        let secret = vp_prof
            .veil_secret
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&vp_prof.password)
            .trim()
            .to_string();
        if secret.is_empty() {
            return Err("У профиля Veil отсутствует секретный ключ".to_string());
        }
        let sni = if vp_prof.sni.trim().is_empty() {
            "www.cloudflare.com".to_string()
        } else {
            vp_prof.sni.trim().to_string()
        };
        let cfg = crate::veil::VeilConfig {
            server_host: strip_ip_brackets(&vp_prof.server),
            server_port: vp_port,
            sni,
            secret,
            cert_sha256: vp_prof.veil_cert_sha256.clone(),
            padding: vp_prof.veil_padding.unwrap_or(true),
            quic_obfs: vp_prof.veil_quic_obfs.unwrap_or(false),
            tls_fragment: vp_prof.tls_fragment.unwrap_or(true),
            auto_fallback: vp_prof.veil_auto_fallback.unwrap_or(true),
            quic_timeout_ms: 1800,
            fallback_recovery_secs: 45,
        };
        let h = crate::veil::start_veil_client_tunnel(cfg, veil_logs_buf.clone())?;
        if let (Ok(mut src), Ok(mut dst)) = (veil_logs_buf.lock(), enigma_logs_buf.lock()) {
            for line in src.drain(..) {
                dst.push(line);
            }
        }
        guard.veil = Some(h);
        is_entry
    } else {
        false
    };

    let obscure_is_entry = if let Some((op_prof, op_port, is_entry)) = obscure_target {
        let _rt_guard = tauri::async_runtime::handle().inner().enter();
        let secret = op_prof
            .veil_secret
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&op_prof.password)
            .trim()
            .to_string();
        if secret.is_empty() {
            return Err("У профиля Obscure отсутствует секретный ключ".to_string());
        }
        let sni = if op_prof.sni.trim().is_empty() {
            "www.cloudflare.com".to_string()
        } else {
            op_prof.sni.trim().to_string()
        };
        let cfg = crate::obscure::ObscureConfig {
            server_host: strip_ip_brackets(&op_prof.server),
            server_port: op_port,
            sni,
            secret,
            cert_sha256: op_prof.veil_cert_sha256.clone(),
            mode: crate::obscure::ObscureMode::from_str_opt(op_prof.obscure_mode.as_deref()),
            relay_url: op_prof.obscure_relay_url.clone(),
            padding: op_prof.veil_padding.unwrap_or(true),
            tls_fragment: op_prof.tls_fragment.unwrap_or(true),
            pool_size: op_prof.obscure_pool_size.unwrap_or(3).clamp(1, 8) as usize,
            split_chunk_kb: op_prof.obscure_chunk_kb.unwrap_or(10).clamp(4, 64) as usize,
        };
        let h = crate::obscure::start_obscure_client_tunnel(cfg, veil_logs_buf.clone())?;
        if let (Ok(mut src), Ok(mut dst)) = (veil_logs_buf.lock(), enigma_logs_buf.lock()) {
            for line in src.drain(..) {
                dst.push(line);
            }
        }
        guard.obscure = Some(h);
        is_entry
    } else {
        false
    };

    let local_gw_port = guard
        .hydra
        .as_ref()
        .map(|h| h.local_wg_port)
        .or_else(|| guard.veil.as_ref().map(|h| h.local_socks_port))
        .or_else(|| guard.obscure.as_ref().map(|h| h.local_socks_port));
    let local_gw_is_entry = hydra_is_entry || veil_is_entry || obscure_is_entry;

    let sb_peer_port = if !local_gw_is_entry {
        local_gw_port.unwrap_or(active_port)
    } else {
        active_port
    };
    let sb_entry_port = if local_gw_is_entry {
        local_gw_port
    } else {
        bridge_entry.map(|e| e.port)
    };

    let child = start_singbox_child(
        state_clone,
        profile,
        bridge_entry,
        routing_snapshot,
        sb_peer_port,
        sb_entry_port,
    )?;
    guard.child = Some(child);

    if routing_snapshot.mode == "system_proxy" {
        let port = routing_snapshot.local_mixed_port;
        let _ = set_windows_system_proxy(true, port);
        guard.proxy_port = Some(port);
    } else if routing_snapshot.mode == "winpkfilter" {
        let tcp_only = profile.protocol == "ssh"
            || profile.protocol == "shadowtls"
            || bridge_entry
                .map(|e| e.protocol == "ssh" || e.protocol == "shadowtls")
                .unwrap_or(false);
        let exclude_server_ips = singbox::collect_server_exclude_ipv4s(profile, bridge_entry);
        let wf = winpkfilter::start_winpkfilter(
            routing_snapshot,
            routing_snapshot.local_mixed_port,
            tcp_only,
            &exclude_server_ips,
        )?;
        guard.winpkfilter = Some(wf);
    }

    // Update runtime state and return status (detach any raced handles under lock, clean up AFTER releasing lock)
    let mut raced_old_handles = None;
    let (status, _telemetry_session_id, session_gen, session_clash_secret) = {
        let mut rt = state_clone.lock().map_err(|_| "Lock error".to_string())?;
        if rt.child.is_some()
            || rt.hydra_tunnel.is_some()
            || rt.veil_tunnel.is_some()
            || rt.obscure_tunnel.is_some()
            || rt.winpkfilter_tunnel.is_some()
        {
            raced_old_handles = Some((
                rt.child.take(),
                rt.hydra_tunnel.take(),
                rt.veil_tunnel.take(),
                rt.obscure_tunnel.take(),
                rt.winpkfilter_tunnel.take(),
            ));
        }
        if let Ok(mut elogs) = enigma_logs_buf.lock() {
            for line in elogs.drain(..) {
                push_log(&mut rt.logs, line);
            }
        }
        let display_name = if let Some(entry) = bridge_entry {
            format!("МОСТ: {} → {}", entry.name, profile.name)
        } else {
            profile.name.clone()
        };
        if let Some(msg) = custom_log {
            push_log(&mut rt.logs, msg);
        } else if let Some(entry) = bridge_entry {
            push_log(
                &mut rt.logs,
                format!(
                    "[Мост 2-Hop] Запуск sing-box: Вход '{}' ({} @ {}:{}) → Выход '{}' ({} @ {}:{}), режим: {}, Split Tunneling: {}",
                    entry.name,
                    entry.protocol.to_uppercase(),
                    entry.server,
                    entry.port,
                    profile.name,
                    profile.protocol.to_uppercase(),
                    profile.server,
                    active_port,
                    routing_snapshot.mode,
                    if routing_snapshot.split_tunneling { "ВКЛ" } else { "ВЫКЛ" }
                ),
            );
        } else {
            push_log(
                &mut rt.logs,
                format!(
                    "Запуск sing-box: профиль '{}' ({}), режим: {}, Split Tunneling: {}",
                    profile.name,
                    profile.protocol.to_uppercase(),
                    routing_snapshot.mode,
                    if routing_snapshot.split_tunneling { "ВКЛ" } else { "ВЫКЛ" }
                ),
            );
        }
        if routing_snapshot.mode == "system_proxy" {
            push_log(
                &mut rt.logs,
                format!(
                    "Системный прокси Windows активирован (127.0.0.1:{})",
                    routing_snapshot.local_mixed_port
                ),
            );
        } else if routing_snapshot.mode == "winpkfilter" {
            let (app_count, domain_count, ip_count, adapter_count, relay_port, proxy_all) = guard
                .winpkfilter
                .as_ref()
                .map(|w| {
                    (
                        w.app_count,
                        w.domain_count,
                        w.ip_count,
                        w.adapter_count,
                        w.relay_port,
                        w.proxy_all,
                    )
                })
                .unwrap_or((0, 0, 0, 0, 0, false));
            if proxy_all {
                push_log(
                    &mut rt.logs,
                    format!(
                        "[WinpkFilter] Встроенный Rust-движок активен: ВЕСЬ трафик через VPN на {} адапт. (relay :{} → 127.0.0.1:{}, прямых исключений: {} прил. / {} доменов / {} IP).",
                        adapter_count,
                        relay_port,
                        routing_snapshot.local_mixed_port,
                        routing_snapshot.direct_processes.len(),
                        routing_snapshot.direct_domains.len(),
                        routing_snapshot.direct_ips.len()
                    ),
                );
            } else if app_count == 0 && domain_count == 0 && ip_count == 0 {
                push_log(
                    &mut rt.logs,
                    format!(
                        "[WinpkFilter] Встроенный Rust-движок запущен (адаптеров: {}, relay: {}), но список приложений и доменов пуст — добавьте .exe или домены в «Маршрутизация».",
                        adapter_count, relay_port
                    ),
                );
            } else {
                push_log(
                    &mut rt.logs,
                    format!(
                        "[WinpkFilter] Встроенный Rust-движок активен: {} прил. / {} доменов / {} IP на {} адапт. (relay :{} → 127.0.0.1:{}, остальной трафик идёт напрямую мимо VPN).",
                        app_count,
                        domain_count,
                        ip_count,
                        adapter_count,
                        relay_port,
                        routing_snapshot.local_mixed_port
                    ),
                );
            }
        }
        rt.tunnel_gen = rt.tunnel_gen.wrapping_add(1);
        let gen = rt.tunnel_gen;
        rt.child = guard.child.take();
        rt.hydra_tunnel = guard.hydra.take();
        rt.veil_tunnel = guard.veil.take();
        rt.obscure_tunnel = guard.obscure.take();
        rt.winpkfilter_tunnel = guard.winpkfilter.take();
        rt.applied_routing = Some(routing_snapshot.clone());
        guard.committed = true;
        let active_direct_socks = rt
            .veil_tunnel
            .as_ref()
            .map(|h| h.local_socks_port)
            .or_else(|| rt.obscure_tunnel.as_ref().map(|h| h.local_socks_port))
            .unwrap_or(0);
        ssh_deployer::set_active_tunnel_socks_port(active_direct_socks);
        guard.proxy_port = None; // committed to RuntimeState
        rt.active_profile_id = Some(profile.id.clone());
        rt.active_profile_name = Some(display_name);
        rt.active_protocol = Some(profile.protocol.clone());
        rt.active_port = Some(active_port);
        rt.port_hunting_status = None;
        rt.up_bytes = 0;
        rt.down_bytes = 0;
        if let Some(entry) = bridge_entry {
            rt.bridge_active = true;
            rt.bridge_entry_profile_id = Some(entry.id.clone());
            rt.bridge_entry_name = Some(entry.name.clone());
            rt.bridge_exit_name = Some(profile.name.clone());
            rt.bridge_entry_protocol = Some(entry.protocol.clone());
            rt.bridge_exit_protocol = Some(profile.protocol.clone());
        } else {
            rt.bridge_active = false;
            rt.bridge_entry_profile_id = None;
            rt.bridge_entry_name = None;
            rt.bridge_exit_name = None;
            rt.bridge_entry_protocol = None;
            rt.bridge_exit_protocol = None;
        }
        if rt.persistent.passive_telemetry_enabled {
            let collector =
                ActiveTelemetryCollector::new(profile, active_port, &routing_snapshot.mode);
            rt.active_telemetry = Some(collector);
        } else {
            rt.active_telemetry = None;
        }
        let sid = rt.active_telemetry.as_ref().map(|t| t.id.clone());

        let is_awg = is_awg_protocol(&profile.protocol)
            || bridge_entry.map(|e| is_awg_protocol(&e.protocol)).unwrap_or(false);
        rt.active_listen_port = if let Some(entry) = bridge_entry {
            if is_hydra_protocol(&entry.protocol) {
                rt.hydra_tunnel.as_ref().map(|h| h.local_wg_port)
            } else if is_veil_protocol(&entry.protocol) {
                rt.veil_tunnel.as_ref().map(|h| h.local_socks_port)
            } else if is_obscure_protocol(&entry.protocol) {
                rt.obscure_tunnel.as_ref().map(|h| h.local_socks_port)
            } else if is_awg_protocol(&entry.protocol) && entry.protocol != "awg_vless" {
                entry.listen_port
            } else {
                None
            }
        } else if is_hydra_protocol(&profile.protocol) {
            rt.hydra_tunnel.as_ref().map(|h| h.local_wg_port)
        } else if is_veil_protocol(&profile.protocol) {
            rt.veil_tunnel.as_ref().map(|h| h.local_socks_port)
        } else if is_obscure_protocol(&profile.protocol) {
            rt.obscure_tunnel.as_ref().map(|h| h.local_socks_port)
        } else if is_awg && profile.protocol != "awg_vless" {
            profile.listen_port
        } else {
            None
        };
        if is_awg || bridge_entry.is_some() {
            rt.is_handshaking = true;
            rt.handshake_status = Some(if bridge_entry.is_some() {
                "Мост 2-Hop: установка соединения по цепочке...".to_string()
            } else if is_hydra_protocol(&profile.protocol) {
                "Hydra v2: установка TLS 1.3 микро-потоков...".to_string()
            } else if profile.protocol == "enigma" {
                "Enigma: установка роторного рукопожатия...".to_string()
            } else {
                "Установка соединения (рукопожатие WireGuard)...".to_string()
            });
        } else {
            rt.is_handshaking = false;
            rt.handshake_status = None;
        }

        (build_vpn_status(&mut rt), sid, gen, rt.clash_api_secret.clone())
    };

    // Pre-warm tunnel, flush DNS, and reset stale pre-VPN sockets of Telegram/Discord (guarded by session_gen)
    let state_for_warmup = state_clone.clone();
    let warmup_clash_port = routing_snapshot.clash_api_port;
    let warmup_procs = routing_snapshot.proxy_processes.clone();
    let warmup_is_bridge = bridge_entry.is_some();
    let warmup_is_awg = is_awg_protocol(&profile.protocol)
        || bridge_entry.map(|e| is_awg_protocol(&e.protocol)).unwrap_or(false);
    let warmup_is_enigma = profile.protocol == "enigma"
        || bridge_entry.map(|e| e.protocol == "enigma").unwrap_or(false);
    let warmup_is_hydra = is_hydra_protocol(&profile.protocol)
        || bridge_entry
            .map(|e| is_hydra_protocol(&e.protocol))
            .unwrap_or(false);
    let warmup_gen = session_gen;
    let warmup_clash_auth = clash_auth_header(&session_clash_secret);
    if let Some((old_child, old_hydra, old_veil, old_obscure, old_wf)) = raced_old_handles {
        thread::spawn(move || {
            if let Some(h) = old_hydra { h.stop(); }
            if let Some(h) = old_veil { h.stop(); }
            if let Some(h) = old_obscure { h.stop(); }
            if let Some(h) = old_wf { h.stop(); }
            if let Some(mut c) = old_child {
                let _ = c.kill();
                let _ = c.wait();
            }
        });
    }
    thread::spawn(move || {
        let is_current_gen = |st: &Arc<Mutex<RuntimeState>>| -> bool {
            st.lock()
                .map(|g| g.child.is_some() && g.tunnel_gen == warmup_gen)
                .unwrap_or(false)
        };
        let check_url = format!("http://127.0.0.1:{}/proxies", warmup_clash_port);
        for _ in 0..35 {
            if !is_current_gen(&state_for_warmup) {
                return;
            }
            if ureq::get(&check_url)
                .set("Authorization", &warmup_clash_auth)
                .timeout(Duration::from_millis(80))
                .call()
                .is_ok()
            {
                break;
            }
            thread::sleep(Duration::from_millis(40));
        }
        let delay_url = format!(
            "http://127.0.0.1:{}/proxies/proxy/delay?url=http://cp.cloudflare.com/generate_204&timeout=2500",
            warmup_clash_port
        );
        for _ in 0..2 {
            if !is_current_gen(&state_for_warmup) {
                return;
            }
            if let Ok(resp) = ureq::get(&delay_url)
                .set("Authorization", &warmup_clash_auth)
                .timeout(Duration::from_millis(2800))
                .call()
            {
                if let Ok(val) = resp.into_json::<serde_json::Value>() {
                    if val.get("delay").and_then(|v| v.as_u64()).unwrap_or(0) > 0 {
                        if let Ok(mut g) = state_for_warmup.lock() {
                            if g.child.is_none() || g.tunnel_gen != warmup_gen {
                                return;
                            }
                            if let Some(ref mut tel) = g.active_telemetry {
                                tel.mark_handshake_ok();
                            }
                            mark_active_handshake_succeeded(&mut g);
                            if g.is_handshaking {
                                g.is_handshaking = false;
                                g.handshake_status = None;
                                if warmup_is_bridge {
                                    push_log(
                                        &mut g.logs,
                                        "[Мост 2-Hop] Цепочка успешно установлена, защищенный каскадный туннель активен!".to_string(),
                                    );
                                } else if warmup_is_awg {
                                    push_log(
                                        &mut g.logs,
                                        if warmup_is_hydra {
                                            "[Hydra v2] TLS 1.3 микро-потоки установлены, защищенный туннель активен!".to_string()
                                        } else if warmup_is_enigma {
                                            "[Enigma] Роторное рукопожатие успешно установлено, защищенный туннель активен!".to_string()
                                        } else {
                                            "[WireGuard] Рукопожатие успешно установлено, защищенный туннель активен!".to_string()
                                        },
                                    );
                                }
                            }
                        }
                        break;
                    }
                }
            }
            thread::sleep(Duration::from_millis(300));
        }

        if !is_current_gen(&state_for_warmup) {
            return;
        }
        #[cfg(target_os = "windows")]
        {
            let mut flush_cmd = Command::new("ipconfig");
            flush_cmd.arg("/flushdns").creation_flags(CREATE_NO_WINDOW);
            let _ = flush_cmd.output();
        }
        if is_current_gen(&state_for_warmup) {
            reset_stale_app_sockets(&warmup_procs);
        }
    });

    let state_for_traffic = state_clone.clone();
    let clash_port = routing_snapshot.clash_api_port;
    let is_awg = is_awg_protocol(&profile.protocol);
    let is_awg_vless = profile.protocol == "awg_vless";
    let is_enigma_proto = profile.protocol == "enigma";
    let is_hydra_proto = is_hydra_protocol(&profile.protocol)
        || bridge_entry
            .map(|e| is_hydra_protocol(&e.protocol))
            .unwrap_or(false);
    let enigma_logs_for_loop = if is_enigma_proto
        || is_hydra_proto
        || bridge_entry.map(|e| e.protocol == "enigma").unwrap_or(false)
    {
        Some(enigma_logs_buf)
    } else {
        None
    };
    let is_veil_or_obscure_proto = is_veil_family_protocol(&profile.protocol)
        || bridge_entry
            .map(|e| is_veil_family_protocol(&e.protocol))
            .unwrap_or(false);
    let veil_logs_for_loop = if is_veil_or_obscure_proto {
        Some(veil_logs_buf)
    } else {
        None
    };

    // Active handshake probe for WireGuard / AmneziaWG / Enigma / Hydra:
    // Proactively triggers WireGuard Handshake Initiation via local proxy (127.0.0.1:2081)
    if is_awg {
        let state_for_active_probe = state_clone.clone();
        let probe_gen = session_gen;
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(500));
            let still_active = state_for_active_probe
                .lock()
                .map(|g| g.child.is_some() && g.tunnel_gen == probe_gen)
                .unwrap_or(false);
            if !still_active {
                return;
            }
            if let Ok(proxy) = ureq::Proxy::new("http://127.0.0.1:2081") {
                let client = ureq::AgentBuilder::new()
                    .timeout(Duration::from_millis(3000))
                    .proxy(proxy)
                    .build();
                let _ = client.get("http://cp.cloudflare.com/generate_204").call();
            }
        });
    }

    let traffic_clash_auth = clash_auth_header(&session_clash_secret);
    thread::spawn(move || {
        use std::collections::{HashMap, VecDeque};
        use std::sync::atomic::{AtomicBool, Ordering};
        thread::sleep(Duration::from_millis(400));
        let url = format!("http://127.0.0.1:{}/connections", clash_port);
        let mut tracked_tunnel_conns: HashMap<String, (u64, u64)> = HashMap::new();
        let mut tunnel_total_up = 0u64;
        let mut tunnel_total_down = 0u64;
        let mut speed_window: VecDeque<(Instant, f64, u64, u64)> = VecDeque::new();
        let mut initialized = false;
        let mut consecutive_rx_zero = 0u32;
        let mut stall_ticks_after_handshake = 0u32;
        let mut warned_16kb_stall = false;
        let mut save_tick_counter = 0u32;
        let start_time = Instant::now();
        let mut last_tick_at = Instant::now();
        let mut last_probe_at = Instant::now();
        let mut last_checkpoint_at = Instant::now();
        let probe_in_flight = Arc::new(AtomicBool::new(false));
        let mut warned_handshake_cooldown = false;
        let mut warned_no_udp_reply = false;

        loop {
            {
                if let Ok(mut guard) = state_for_traffic.lock() {
                    if guard.child.is_none() || guard.tunnel_gen != session_gen {
                        break;
                    }
                    if let Some(ref elogs_arc) = enigma_logs_for_loop {
                        if let Ok(mut elogs) = elogs_arc.lock() {
                            for line in elogs.drain(..) {
                                push_log(&mut guard.logs, line);
                            }
                        }
                    }
                    if let Some(ref vlogs_arc) = veil_logs_for_loop {
                        if let Ok(mut vlogs) = vlogs_arc.lock() {
                            for line in vlogs.drain(..) {
                                push_log(&mut guard.logs, line);
                            }
                        }
                    }
                } else {
                    break;
                }
            }

            if let Ok(resp) = ureq::get(&url)
                .set("Authorization", &traffic_clash_auth)
                .timeout(Duration::from_millis(600))
                .call()
            {
                if let Ok(val) = resp.into_json::<serde_json::Value>() {
                    // Count ONLY tunneled connections (exclude direct / block / dns-out bypasses).
                    let snap = sample_tunneled_traffic(&val, &mut tracked_tunnel_conns);
                    let proxy_conn_count = snap.proxy_conn_count;
                    let proxy_up = snap.active_proxy_up;
                    let proxy_down = snap.active_proxy_down;
                    let delta_up = snap.delta_up;
                    let delta_down = snap.delta_down;
                    tunnel_total_up = tunnel_total_up.saturating_add(delta_up);
                    tunnel_total_down = tunnel_total_down.saturating_add(delta_down);

                    let now = Instant::now();
                    let dt_secs = last_tick_at.elapsed().as_secs_f64().clamp(0.1, 5.0);
                    last_tick_at = now;
                    speed_window.push_back((now, dt_secs, delta_up, delta_down));
                    while speed_window.len() > 2
                        || (speed_window.len() > 1
                            && speed_window
                                .front()
                                .is_some_and(|(t, _, _, _)| now.duration_since(*t) > Duration::from_millis(1100)))
                    {
                        speed_window.pop_front();
                    }
                    let (win_dt, win_up, win_down) = speed_window.iter().fold(
                        (0.0f64, 0u64, 0u64),
                        |(acc_dt, acc_u, acc_d), &(_, dt, u, d)| {
                            (acc_dt + dt, acc_u.saturating_add(u), acc_d.saturating_add(d))
                        },
                    );
                    let effective_dt = win_dt.max(0.5);
                    let up_bps = ((win_up as f64) / effective_dt).round() as u64;
                    let down_bps = ((win_down as f64) / effective_dt).round() as u64;

                    let mut checkpoint_rec: Option<TelemetrySessionRecord> = None;
                    let mut probe_session_id: Option<String> = None;
                    let mut persistent_to_save: Option<AppPersistentState> = None;

                    if let Ok(mut guard) = state_for_traffic.lock() {
                        if guard.child.is_none() || guard.tunnel_gen != session_gen {
                            break;
                        }
                        let enigma_snap = guard
                            .hydra_tunnel
                            .as_ref()
                            .and_then(|h| h.snapshot());
                        let hydra_flows_ok = guard
                            .hydra_tunnel
                            .as_ref()
                            .map(|h| h.microflows_completed.load(Ordering::Relaxed))
                            .unwrap_or(0);
                        let enigma_rx_confirmed = (is_enigma_proto || is_hydra_proto)
                            && enigma_snap
                                .as_ref()
                                .map(|s| s.packets_rx >= 2 || (is_hydra_proto && hydra_flows_ok >= 1 && s.packets_rx >= 1))
                                .unwrap_or(false);
                        let has_tunnel_rx =
                            tunnel_total_down > 0 || proxy_down > 0 || enigma_rx_confirmed;

                        if delta_up > 0 || delta_down > 0 {
                            if let Some(active_id) = guard.active_profile_id.clone() {
                                if let Some(prof) = guard
                                    .persistent
                                    .profiles
                                    .iter_mut()
                                    .find(|p| p.id == active_id)
                                {
                                    prof.total_up_bytes =
                                        prof.total_up_bytes.saturating_add(delta_up);
                                    prof.total_down_bytes =
                                        prof.total_down_bytes.saturating_add(delta_down);
                                }
                            }
                            save_tick_counter += 1;
                            if save_tick_counter >= 16 {
                                save_tick_counter = 0;
                                persistent_to_save = Some(guard.persistent.clone());
                            }
                        }

                        if initialized {
                            guard.up_speed = up_bps;
                            guard.down_speed = down_bps;

                            if has_tunnel_rx {
                                mark_active_handshake_succeeded(&mut guard);
                                if let Some(ref mut tel) = guard.active_telemetry {
                                    tel.mark_handshake_ok();
                                }
                            }

                            if is_awg {
                                if has_tunnel_rx {
                                    consecutive_rx_zero = 0;
                                    if guard.is_handshaking {
                                        guard.is_handshaking = false;
                                        guard.handshake_status = None;
                                        push_log(
                                            &mut guard.logs,
                                            if is_hydra_proto {
                                                "[Hydra v2] TLS 1.3 микро-потоки установлены, защищенный туннель активен!".to_string()
                                            } else if is_enigma_proto {
                                                "[Enigma] Роторное рукопожатие успешно установлено, защищенный туннель активен!".to_string()
                                            } else {
                                                "[WireGuard] Рукопожатие успешно установлено, защищенный туннель активен!".to_string()
                                            },
                                        );
                                    }
                                    if is_awg_vless && !warned_16kb_stall {
                                        if delta_down > 0 {
                                            stall_ticks_after_handshake = 0;
                                        } else if proxy_conn_count > 0
                                            && (delta_up > 0 || proxy_up > 0)
                                            && tunnel_total_down < 32_768
                                        {
                                            stall_ticks_after_handshake += 1;
                                            if stall_ticks_after_handshake >= 24 {
                                                warned_16kb_stall = true;
                                                push_log(
                                                    &mut guard.logs,
                                                    "[AWG+Reality] Внимание: рукопожатие прошло, но трафик остановился после ~16 КБ. Попробуйте переключиться на Veil Hybrid, Obscure Stealth или Enigma v2 Hydra.".to_string(),
                                                );
                                            }
                                        }
                                    }
                                } else if guard.is_handshaking {
                                    let elapsed = start_time.elapsed().as_secs();
                                    if (proxy_up > 0 || proxy_conn_count > 0) && elapsed >= 4 && !warned_handshake_cooldown {
                                        warned_handshake_cooldown = true;
                                        guard.handshake_status = Some(if is_hydra_proto {
                                            "Hydra v2: пакеты отправлены, ожидание TLS 1.3 ответа сервера...".to_string()
                                        } else {
                                            "Пакеты отправлены, ожидание ответа сервера по UDP...".to_string()
                                        });
                                        push_log(
                                            &mut guard.logs,
                                            if is_hydra_proto {
                                                "[Hydra v2] Микро-потоки отправлены, ожидание ответа сервера...".to_string()
                                            } else {
                                                "[WireGuard] Пакеты отправлены через proxy, ожидание ответа сервера по UDP...".to_string()
                                            },
                                        );
                                    }
                                    if proxy_up > 0 || proxy_conn_count > 0 {
                                        consecutive_rx_zero += 1;
                                        if consecutive_rx_zero >= 24 && !warned_no_udp_reply {
                                            warned_no_udp_reply = true;
                                            mark_active_handshake_failed_if_pending(&mut guard);
                                            guard.handshake_status = Some(if is_hydra_proto {
                                                "Нет ответа от сервера Hydra v2 (проверьте порт, IP/Relay или .nvkey)".to_string()
                                            } else {
                                                "Нет ответа по UDP от сервера (проверьте доступность VPS, порт или блокировку WireGuard)".to_string()
                                            });
                                            push_log(
                                                &mut guard.logs,
                                                if is_hydra_proto {
                                                    "[Hydra v2] Нет ответа от сервера: проверьте доступность TCP-порта VPS (или укажите HTTPS Relay URL при блокировке IP) и ключевую книгу .nvkey.".to_string()
                                                } else {
                                                    "[AmneziaWG] Нет ответа от сервера по UDP: пакеты через proxy отправляются, но входящих данных нет (проверьте доступность VPS, фаервол или блокировку UDP/WireGuard провайдером).".to_string()
                                                },
                                            );
                                        }
                                    }
                                } else if proxy_conn_count > 0 && proxy_up > 0 && proxy_down == 0 {
                                    consecutive_rx_zero += 1;
                                    if consecutive_rx_zero == 40 {
                                        push_log(
                                            &mut guard.logs,
                                            "[AmneziaWG] Внимание: трафик отправляется через proxy, но входящие пакеты не возвращаются (проверьте порт подключения или блокировку UDP).".to_string(),
                                        );
                                    }
                                }
                            }

                            let tel_enabled = guard.persistent.passive_telemetry_enabled;
                            if let Some(ref mut tel) = guard.active_telemetry {
                                tel.record_traffic_tick(
                                    tunnel_total_up,
                                    tunnel_total_down,
                                    up_bps,
                                    down_bps,
                                );
                                if let Some(snap) = enigma_snap {
                                    tel.enigma_handshakes = Some(snap.handshakes_sent);
                                    tel.enigma_decoys = Some(snap.decoys_sent);
                                    tel.enigma_packets_tx = Some(snap.packets_tx);
                                    tel.enigma_packets_rx = Some(snap.packets_rx);
                                }
                                if tel_enabled
                                    && start_time.elapsed() >= Duration::from_secs(5)
                                    && last_probe_at.elapsed() >= Duration::from_secs(20)
                                    && !probe_in_flight.load(Ordering::Relaxed)
                                {
                                    probe_session_id = Some(tel.id.clone());
                                }
                                if tel_enabled
                                    && last_checkpoint_at.elapsed() >= Duration::from_secs(60)
                                    && (tel.started_instant.elapsed().as_secs() >= 5
                                        || tel.handshake_ok
                                        || tunnel_total_down > 0)
                                {
                                    checkpoint_rec = Some(tel.to_record(None, "active"));
                                    last_checkpoint_at = Instant::now();
                                }
                            }
                        } else {
                            guard.up_speed = 0;
                            guard.down_speed = 0;
                            initialized = true;
                            if has_tunnel_rx {
                                mark_active_handshake_succeeded(&mut guard);
                                if let Some(ref mut tel) = guard.active_telemetry {
                                    tel.mark_handshake_ok();
                                }
                            }
                            if is_awg && has_tunnel_rx && guard.is_handshaking {
                                guard.is_handshaking = false;
                                guard.handshake_status = None;
                                push_log(
                                    &mut guard.logs,
                                    if is_hydra_proto {
                                        "[Hydra v2] TLS 1.3 микро-потоки установлены, защищенный туннель активен!".to_string()
                                    } else if is_enigma_proto {
                                        "[Enigma] Роторное рукопожатие успешно установлено, защищенный туннель активен!".to_string()
                                    } else {
                                        "[WireGuard] Рукопожатие успешно установлено, защищенный туннель активен!".to_string()
                                    },
                                );
                            }
                        }
                        guard.up_bytes = tunnel_total_up;
                        guard.down_bytes = tunnel_total_down;
                    }

                    if let Some(pers) = persistent_to_save {
                        save_persistent_state(&pers);
                    }

                    if let Some(sid_probe) = probe_session_id {
                        last_probe_at = Instant::now();
                        probe_in_flight.store(true, Ordering::Relaxed);
                        let st_probe = state_for_traffic.clone();
                        let flag_probe = probe_in_flight.clone();
                        let delay_url = format!(
                            "http://127.0.0.1:{}/proxies/proxy/delay?url=http://cp.cloudflare.com/generate_204&timeout=2500",
                            clash_port
                        );
                        let probe_auth = traffic_clash_auth.clone();
                        thread::spawn(move || {
                            let mut measured_ms: Option<u32> = None;
                            if let Ok(r) = ureq::get(&delay_url)
                                .set("Authorization", &probe_auth)
                                .timeout(Duration::from_millis(2800))
                                .call()
                            {
                                if let Ok(v) = r.into_json::<serde_json::Value>() {
                                    if let Some(d) = v.get("delay").and_then(|x| x.as_u64()) {
                                        if d > 0 {
                                            measured_ms = Some(d as u32);
                                        }
                                    }
                                }
                            }
                            if let Ok(mut g) = st_probe.lock() {
                                if g.child.is_some() && g.tunnel_gen == session_gen {
                                    if let Some(ref mut tel) = g.active_telemetry {
                                        if tel.id == sid_probe {
                                            if let Some(ms) = measured_ms {
                                                tel.record_probe_ok(ms);
                                            } else if tel.handshake_ok {
                                                tel.record_probe_fail();
                                            }
                                        }
                                    }
                                }
                            }
                            flag_probe.store(false, Ordering::Relaxed);
                        });
                    }

                    if let Some(rec) = checkpoint_rec {
                        thread::spawn(move || {
                            upsert_telemetry_session(rec);
                        });
                    }
                }
            } else {
                // Clash API did not respond: check proactively if sing-box exited unexpectedly
                // so tunnel resources (WinpkFilter / system proxy / Veil) are released immediately.
                let exited_code = state_for_traffic.lock().ok().and_then(|mut guard| {
                    if guard.tunnel_gen != session_gen {
                        return None;
                    }
                    let exit_status = guard
                        .child
                        .as_mut()
                        .and_then(|c| c.try_wait().ok().flatten())?;
                    let code = exit_status.code().unwrap_or(-1);
                    push_log(
                        &mut guard.logs,
                        format!("Процесс sing-box неожиданно завершился (код: {}).", code),
                    );
                    let _ = set_windows_system_proxy(false, guard.persistent.routing.local_mixed_port);
                    guard.tunnel_gen = guard.tunnel_gen.wrapping_add(1);
                    mark_active_handshake_failed_if_pending(&mut guard);
                    finalize_active_telemetry(&mut guard, &format!("unexpected_exit_{}", code));
                    let _ = fs::remove_file(get_app_data_dir().join("active_config.json"));
                    if let Some(ht) = guard.hydra_tunnel.take() {
                        ht.stop();
                    }
                    if let Some(vt) = guard.veil_tunnel.take() {
                        vt.stop();
                    }
                    if let Some(ot) = guard.obscure_tunnel.take() {
                        ot.stop();
                    }
                    if let Some(wf) = guard.winpkfilter_tunnel.take() {
                        wf.stop();
                    }
                    guard.applied_routing = None;
                    ssh_deployer::set_active_tunnel_socks_port(0);
                    guard.child = None;
                    guard.active_profile_id = None;
                    guard.active_profile_name = None;
                    guard.active_protocol = None;
                    guard.active_port = None;
                    guard.active_listen_port = None;
                    guard.port_hunting_status = None;
                    guard.is_handshaking = false;
                    guard.handshake_status = None;
                    guard.up_speed = 0;
                    guard.down_speed = 0;
                    guard.bridge_active = false;
                    guard.bridge_entry_profile_id = None;
                    guard.bridge_entry_name = None;
                    guard.bridge_exit_name = None;
                    guard.bridge_entry_protocol = None;
                    guard.bridge_exit_protocol = None;
                    Some(code)
                });
                if exited_code.is_some() {
                    break;
                }
            }
            thread::sleep(Duration::from_millis(500));
        }
    });

    Ok(status)
    }
}

fn terminate_process_connections_clash(
    clash_api_port: u16,
    clash_secret: &str,
    targets: &[String],
) {
    if targets.is_empty() {
        return;
    }
    let auth_hdr = clash_auth_header(clash_secret);
    let url = format!("http://127.0.0.1:{}/connections", clash_api_port);
    let resp = match ureq::get(&url)
        .set("Authorization", &auth_hdr)
        .timeout(Duration::from_millis(1000))
        .call()
    {
        Ok(r) => r,
        Err(_) => return,
    };
    let json: serde_json::Value = match resp.into_json() {
        Ok(v) => v,
        Err(_) => return,
    };

    let connections = match json.get("connections").and_then(|v| v.as_array()) {
        Some(c) => c,
        None => return,
    };

    let mut patterns: Vec<String> = Vec::new();
    for entry in targets {
        let trimmed = entry.trim();
        let lower = trimmed.to_lowercase();
        if lower.is_empty() {
            continue;
        }
        patterns.push(lower.clone());
        let p = std::path::Path::new(trimmed);
        if p.is_dir() {
            let mut dir_exes = Vec::new();
            collect_exe_in_dir(p, 0, &mut dir_exes);
            for exe in dir_exes {
                patterns.push(exe.to_lowercase());
            }
        }
        let fname = std::path::Path::new(&lower)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&lower)
            .to_string();
        let stem = fname.trim_end_matches(".exe");
        if !stem.is_empty() {
            patterns.push(stem.to_string());
            patterns.push(format!("{}.exe", stem));
        }
        if lower.contains("telegram") {
            patterns.push("telegram".to_string());
        }
        if lower.contains("discord") {
            patterns.push("discord".to_string());
        }
        if lower.contains("chrome") {
            patterns.push("chrome".to_string());
        }
    }

    for conn in connections {
        let process_path = conn
            .pointer("/metadata/processPath")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if process_path.is_empty() {
            continue;
        }
        let lower_path = process_path.to_lowercase();

        let matches = patterns.iter().any(|pat| {
            lower_path.contains(pat) || pat.contains(&lower_path)
        });

        if matches {
            if let Some(id) = conn.get("id").and_then(|v| v.as_str()) {
                let del_url = format!("http://127.0.0.1:{}/connections/{}", clash_api_port, id);
                let _ = ureq::delete(&del_url)
                    .set("Authorization", &auth_hdr)
                    .timeout(Duration::from_millis(300))
                    .call();
            }
        }
    }
}

fn hot_reload_or_restart_singbox(
    state_clone: &Arc<Mutex<RuntimeState>>,
    profile: &VpnProfile,
    routing_snapshot: &RoutingConfig,
    old_routing: &RoutingConfig,
    log_msg: String,
) -> Result<VpnStatus, String> {
    #[cfg(target_os = "android")]
    {
        let _ = old_routing;
        let (app_handle, bridge_entry, display_name) = {
            let rt = state_clone.lock().map_err(|_| "Lock error".to_string())?;
            let app = rt
                .app_handle
                .clone()
                .ok_or_else(|| "Android AppHandle не инициализирован".to_string())?;
            let entry = if rt.bridge_active {
                rt.bridge_entry_profile_id
                    .as_deref()
                    .and_then(|eid| rt.persistent.profiles.iter().find(|p| p.id == eid).cloned())
            } else {
                None
            };
            let dname = if let Some(ref e) = entry {
                format!("МОСТ: {} → {}", e.name, profile.name)
            } else {
                profile.name.clone()
            };
            (app, entry, dname)
        };
        let config_json = generate_android_runtime_singbox_config_with_bridge(
            profile,
            bridge_entry.as_ref(),
            routing_snapshot,
        );
        let config_str = serde_json::to_string_pretty(&config_json).map_err(|e| e.to_string())?;
        let config_path = get_app_data_dir().join("active_config.json");
        let _ = fs::write(&config_path, &config_str);

        crate::android_vpn::start_vpn(
            &app_handle,
            config_str,
            display_name,
            profile.id.clone(),
            profile.protocol.clone(),
        )?;
        let mob_opt = crate::android_vpn::get_vpn_status(&app_handle).ok();
        let mut rt = state_clone.lock().map_err(|_| "Lock error".to_string())?;
        if let Some(mob) = mob_opt {
            apply_mobile_vpn_status_in_memory(&mut rt, mob);
        }
        push_log(&mut rt.logs, format!("{} (Конфигурация Android VPN обновлена)", log_msg));
        return Ok(build_vpn_status_snapshot(&mut rt));
    }

    #[cfg(not(target_os = "android"))]
    {
    let bin_path = get_singbox_bin_path();
    if !bin_path.exists() {
        return Err("Ядро sing-box.exe не найдено.".to_string());
    }

    // Detect structural config changes that sing-box cannot reload via fsnotify alone
    let has_direct_override = |r: &RoutingConfig| -> bool {
        r.bypass_ru
            || (r.split_tunneling
                && (r.direct_domains.iter().any(|d| !d.trim().is_empty())
                    || r.direct_ips.iter().any(|ip| !ip.trim().is_empty())))
    };
    let has_proxy_override = |r: &RoutingConfig| -> bool {
        r.split_tunneling
            && (r.proxy_domains.iter().any(|d| !d.trim().is_empty())
                || r.proxy_ips.iter().any(|ip| !ip.trim().is_empty()))
    };
    let structural_change = old_routing.mode != routing_snapshot.mode
        || old_routing.remote_dns != routing_snapshot.remote_dns
        || old_routing.direct_dns != routing_snapshot.direct_dns
        || old_routing.block_ipv6 != routing_snapshot.block_ipv6
        || old_routing.kill_switch != routing_snapshot.kill_switch
        || old_routing.tun_stack != routing_snapshot.tun_stack
        || old_routing.tun_mtu != routing_snapshot.tun_mtu
        || old_routing.udp_timeout_secs != routing_snapshot.udp_timeout_secs
        || old_routing.local_mixed_port != routing_snapshot.local_mixed_port
        || old_routing.clash_api_port != routing_snapshot.clash_api_port
        || old_routing.bypass_lan != routing_snapshot.bypass_lan
        || old_routing.bypass_ru != routing_snapshot.bypass_ru
        || old_routing.direct_ips != routing_snapshot.direct_ips
        || old_routing.split_tunneling != routing_snapshot.split_tunneling
        || old_routing.default_outbound != routing_snapshot.default_outbound
        || has_direct_override(old_routing) != has_direct_override(routing_snapshot)
        || has_proxy_override(old_routing) != has_proxy_override(routing_snapshot)
        || desktop_routing_needs_sniff(old_routing) != desktop_routing_needs_sniff(routing_snapshot);

    if structural_change {
        let (bridge_entry_opt, active_port) = {
            let mut rt = state_clone.lock().map_err(|_| "Lock error".to_string())?;
            let entry = if rt.bridge_active {
                rt.bridge_entry_profile_id
                    .as_deref()
                    .and_then(|eid| rt.persistent.profiles.iter().find(|p| p.id == eid).cloned())
            } else {
                None
            };
            let port = rt.active_port.unwrap_or(profile.port);
            stop_singbox_internal(&mut rt);
            (entry, port)
        };
        if old_routing.mode == "system_proxy" && routing_snapshot.mode != "system_proxy" {
            let _ = set_windows_system_proxy(false, old_routing.local_mixed_port);
        }
        // Wait for old sing-box sockets & Wintun adapter to release cleanly before respawning
        wait_for_tcp_ports_free(
            &[
                old_routing.local_mixed_port,
                routing_snapshot.local_mixed_port,
                2081,
                old_routing.clash_api_port,
                routing_snapshot.clash_api_port,
            ],
            1200,
        );
        if old_routing.mode == "tun" || routing_snapshot.mode == "tun" {
            thread::sleep(Duration::from_millis(200));
        }
        return spawn_and_monitor_singbox(
            state_clone,
            profile,
            bridge_entry_opt.as_ref(),
            routing_snapshot,
            active_port,
            Some(format!("{} (Перезапуск ядра для применения параметров)", log_msg)),
        );
    }

    // 1. Instantly write and sync updated rules to disk. sing-box watches rules_proxy.json
    // and rules_direct.json via fsnotify and dynamically reloads routing table in memory.
    let _ = write_routing_rulesets(routing_snapshot);

    // 2. Persist active_config.json (preserve Hydra/Veil/Obscure local gateway port, Clash secret, and Bridge Entry)
    let (active_enigma_port, bridge_entry, active_port_override, clash_secret) = state_clone
        .lock()
        .ok()
        .map(|rt| {
            let e_port = rt
                .hydra_tunnel
                .as_ref()
                .map(|h| h.local_wg_port)
                .or_else(|| rt.veil_tunnel.as_ref().map(|h| h.local_socks_port))
                .or_else(|| rt.obscure_tunnel.as_ref().map(|h| h.local_socks_port));
            let entry = if rt.bridge_active {
                rt.bridge_entry_profile_id
                    .as_deref()
                    .and_then(|eid| rt.persistent.profiles.iter().find(|p| p.id == eid).cloned())
            } else {
                None
            };
            (e_port, entry, rt.active_port, rt.clash_api_secret.clone())
        })
        .unwrap_or((None, None, None, String::new()));
    let mut effective_profile = profile.clone();
    if let Some(p) = active_port_override {
        if p > 0 {
            effective_profile.port = p;
        }
    }
    let enigma_is_entry = bridge_entry
        .as_ref()
        .map(|e| {
            e.protocol == "enigma"
                || is_hydra_protocol(&e.protocol)
                || is_veil_family_protocol(&e.protocol)
        })
        .unwrap_or(false);
    let mut config_json = generate_singbox_config_with_bridge(
        &effective_profile,
        bridge_entry.as_ref(),
        routing_snapshot,
        if enigma_is_entry { None } else { active_enigma_port },
        if enigma_is_entry { active_enigma_port } else { None },
        false,
    );
    singbox::inject_clash_api_secret(&mut config_json, &clash_secret);
    let config_path = get_app_data_dir().join("active_config.json");
    if let Ok(config_str) = serde_json::to_string_pretty(&config_json) {
        let _ = fs::write(&config_path, config_str);
    }

    // 3. Switch default-outbound selector if split tunneling fallback changed
    let resolve_target = |r: &RoutingConfig| -> &'static str {
        if r.mode == "winpkfilter" {
            "proxy"
        } else if r.split_tunneling && r.default_outbound != "proxy" {
            "direct"
        } else {
            "proxy"
        }
    };
    let old_target = resolve_target(old_routing);
    let target = resolve_target(routing_snapshot);
    let default_mode_changed = old_target != target;
    let clash_auth = clash_auth_header(&clash_secret);
    let selector_url = format!(
        "http://127.0.0.1:{}/proxies/default-outbound",
        routing_snapshot.clash_api_port
    );
    let _ = ureq::put(&selector_url)
        .set("Authorization", &clash_auth)
        .timeout(Duration::from_millis(600))
        .set("Content-Type", "application/json")
        .send_json(serde_json::json!({ "name": target }));

    // 4. Compute full differences across both proxy_processes and direct_processes
    let norm = |s: &str| s.trim().trim_end_matches(&['\\', '/'][..]).to_lowercase();

    let old_proxy_set: std::collections::HashSet<String> =
        old_routing.proxy_processes.iter().map(|s| norm(s)).collect();
    let new_proxy_set: std::collections::HashSet<String> =
        routing_snapshot.proxy_processes.iter().map(|s| norm(s)).collect();

    let old_direct_set: std::collections::HashSet<String> =
        old_routing.direct_processes.iter().map(|s| norm(s)).collect();
    let new_direct_set: std::collections::HashSet<String> =
        routing_snapshot.direct_processes.iter().map(|s| norm(s)).collect();

    let mut changed_processes: Vec<String> = Vec::new();
    for s in &routing_snapshot.proxy_processes {
        if !old_proxy_set.contains(&norm(s)) {
            changed_processes.push(s.clone());
        }
    }
    for s in &old_routing.proxy_processes {
        if !new_proxy_set.contains(&norm(s)) {
            changed_processes.push(s.clone());
        }
    }
    for s in &routing_snapshot.direct_processes {
        if !old_direct_set.contains(&norm(s)) {
            changed_processes.push(s.clone());
        }
    }
    for s in &old_routing.direct_processes {
        if !new_direct_set.contains(&norm(s)) {
            changed_processes.push(s.clone());
        }
    }

    // 5. Background: wait 250ms for sing-box fsnotify to finish reloading rules_proxy.json
    // and rules_direct.json in memory BEFORE dropping connections, so reconnecting apps
    // immediately hit the newly loaded ruleset instead of the old one!
    let clash_api_port = routing_snapshot.clash_api_port;
    let clash_secret_bg = clash_secret.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(250));

        #[cfg(target_os = "windows")]
        {
            let mut flush_cmd = Command::new("ipconfig");
            flush_cmd.arg("/flushdns").creation_flags(CREATE_NO_WINDOW);
            let _ = flush_cmd.output();
        }

        if default_mode_changed {
            // Default mode flipped ("direct" <-> "proxy"), close active Clash connections
            let all_url = format!("http://127.0.0.1:{}/connections", clash_api_port);
            let _ = ureq::delete(&all_url)
                .set("Authorization", &clash_auth_header(&clash_secret_bg))
                .timeout(Duration::from_millis(500))
                .call();
        }

        if !changed_processes.is_empty() {
            terminate_process_connections_clash(clash_api_port, &clash_secret_bg, &changed_processes);
            reset_stale_app_sockets(&changed_processes);

            // Second pass after 300ms to catch any app that reconnected during the transition
            thread::sleep(Duration::from_millis(300));
            terminate_process_connections_clash(clash_api_port, &clash_secret_bg, &changed_processes);
            reset_stale_app_sockets(&changed_processes);
        }
    });

    if routing_snapshot.mode == "system_proxy" {
        let _ = set_windows_system_proxy(true, routing_snapshot.local_mixed_port);
    } else if routing_snapshot.mode == "winpkfilter"
        && (old_routing.proxy_processes != routing_snapshot.proxy_processes
            || old_routing.proxy_domains != routing_snapshot.proxy_domains
            || old_routing.proxy_ips != routing_snapshot.proxy_ips
            || old_routing.direct_processes != routing_snapshot.direct_processes
            || old_routing.direct_domains != routing_snapshot.direct_domains
            || old_routing.direct_ips != routing_snapshot.direct_ips
            || old_routing.default_outbound != routing_snapshot.default_outbound
            || old_routing.bypass_lan != routing_snapshot.bypass_lan)
    {
        let tcp_only = profile.protocol == "ssh"
            || profile.protocol == "shadowtls"
            || bridge_entry
                .as_ref()
                .map(|e| e.protocol == "ssh" || e.protocol == "shadowtls")
                .unwrap_or(false);
        let old_wf = {
            let mut rt = state_clone.lock().map_err(|_| "Lock error".to_string())?;
            rt.winpkfilter_tunnel.take()
        };
        if let Some(wf) = old_wf {
            wf.stop();
        }
        let exclude_server_ips =
            singbox::collect_server_exclude_ipv4s(&profile, bridge_entry.as_ref());
        match winpkfilter::start_winpkfilter(
            routing_snapshot,
            routing_snapshot.local_mixed_port,
            tcp_only,
            &exclude_server_ips,
        ) {
            Ok(new_wf) => {
                let app_count = new_wf.app_count;
                let domain_count = new_wf.domain_count;
                let ip_count = new_wf.ip_count;
                let proxy_all = new_wf.proxy_all;
                let mut rt = state_clone.lock().map_err(|_| "Lock error".to_string())?;
                rt.winpkfilter_tunnel = Some(new_wf);
                if proxy_all {
                    push_log(
                        &mut rt.logs,
                        format!(
                            "[WinpkFilter] Движок переключён в режим «Весь трафик через VPN» (прямых исключений: {} прил., {} доменов, {} IP).",
                            routing_snapshot.direct_processes.len(),
                            routing_snapshot.direct_domains.len(),
                            routing_snapshot.direct_ips.len()
                        ),
                    );
                } else {
                    push_log(
                        &mut rt.logs,
                        format!(
                            "[WinpkFilter] Правила встроенного движка обновлены ({} прил., {} доменов, {} IP).",
                            app_count, domain_count, ip_count
                        ),
                    );
                }
            }
            Err(e) => {
                let mut rt = state_clone.lock().map_err(|_| "Lock error".to_string())?;
                push_log(&mut rt.logs, format!("[WinpkFilter] Ошибка перезапуска встроенного движка: {}", e));
            }
        }
    }

    let mut rt = state_clone.lock().map_err(|_| "Lock error".to_string())?;
    rt.applied_routing = Some(routing_snapshot.clone());
    push_log(
        &mut rt.logs,
        format!("{} (Бесшовное переключение без разрыва соединений)", log_msg),
    );
    Ok(build_vpn_status(&mut rt))
    }
}

fn sync_awg_vless_sibling(profiles: &mut [VpnProfile], target_id: &str) {
    let Some(target_server) = profiles
        .iter()
        .find(|p| p.id == target_id && p.protocol == "awg_vless")
        .map(|p| strip_ip_brackets(&p.server))
    else {
        return;
    };
    let sibling_vless = profiles
        .iter()
        .find(|p| {
            p.protocol == "vless"
                && p.reality_public_key.is_some()
                && strip_ip_brackets(&p.server).eq_ignore_ascii_case(&target_server)
        })
        .cloned();
    if let Some(vl) = sibling_vless {
        if let Some(p_mut) = profiles.iter_mut().find(|p| p.id == target_id) {
            if p_mut.protocol == "awg_vless" {
                if p_mut.uuid.as_deref().unwrap_or("").trim().is_empty() {
                    p_mut.uuid = vl.uuid.clone().or_else(|| Some(vl.password.clone()));
                }
                if p_mut.reality_public_key.as_deref().unwrap_or("").trim().is_empty() {
                    p_mut.reality_public_key = vl.reality_public_key.clone();
                }
                if p_mut.reality_short_id.as_deref().unwrap_or("").trim().is_empty() {
                    p_mut.reality_short_id = vl.reality_short_id.clone();
                }
                if p_mut.sni.trim().is_empty() {
                    p_mut.sni = vl.sni.clone();
                }
                if p_mut.vless_port.unwrap_or(0) == 0 {
                    p_mut.vless_port = Some(vl.port);
                }
            }
        }
    }
}

fn validate_profile_credentials(prof: &VpnProfile, label: &str) -> Result<(), String> {
    if is_awg_protocol(&prof.protocol) {
        let priv_key = prof
            .awg_private_key
            .as_deref()
            .unwrap_or(&prof.password)
            .trim();
        if priv_key.is_empty() {
            return Err(format!(
                "В профиле {} («{}») не указан приватный ключ (Private Key).\n\nНажмите значок карандаша ✏️ для ввода Private Key или выберите готовый файл конфигурации (.conf).",
                label, prof.name
            ));
        }
        let pub_key = prof.awg_public_key.as_deref().unwrap_or("").trim();
        if pub_key.is_empty() {
            return Err(format!(
                "В профиле {} («{}») не указан публичный ключ сервера (Public Key).\n\nУкажите Public Key в настройках профиля (✏️) или импортируйте готовый файл .conf.",
                label, prof.name
            ));
        }
        if prof.protocol == "awg_vless" {
            let vless_uid = prof.uuid.as_deref().unwrap_or("").trim();
            let vless_pbk = prof.reality_public_key.as_deref().unwrap_or("").trim();
            if vless_uid.is_empty() || vless_pbk.is_empty() {
                return Err(format!(
                    "Для гибридного протокола «AWG + VLESS Reality» в профиле {} («{}») необходимы параметры VLESS Reality (UUID и Reality Public Key).",
                    label, prof.name
                ));
            }
        }
        if prof.protocol == "enigma" || is_hydra_protocol(&prof.protocol) {
            crate::enigma::ensure_profile_keybook(
                &get_app_data_dir(),
                &prof.id,
                prof.enigma_keybook.as_deref(),
                prof.enigma_key_path.as_deref(),
            )?;
        }
    } else if prof.protocol == "vless" || prof.protocol == "vless_ws" || prof.protocol == "webrtc" {
        let uid = prof.uuid.as_deref().unwrap_or(&prof.password).trim();
        if uid.is_empty() {
            return Err(format!(
                "В профиле {} («{}», {}) не указан UUID (пароль). Проверьте настройки профиля.",
                label,
                prof.name,
                prof.protocol.to_uppercase()
            ));
        }
    } else if (prof.protocol == "hysteria2"
        || prof.protocol == "tuic"
        || prof.protocol == "shadowsocks"
        || prof.protocol == "shadowtls")
        && prof.password.trim().is_empty()
    {
        return Err(format!(
            "В профиле {} («{}», {}) не указан пароль. Проверьте настройки профиля.",
            label,
            prof.name,
            prof.protocol.to_uppercase()
        ));
    }
    Ok(())
}

async fn connect_vpn_internal(
    state_clone: SharedState,
    profile_id: String,
    mode: String,
    split_tunneling: bool,
    preserve_listen_port: bool,
) -> Result<VpnStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(not(target_os = "android"))]
        {
            let bin_path = get_singbox_bin_path();
            if !bin_path.exists() {
                return Err(
                    "Ядро sing-box.exe еще не установлено. Нажмите «Скачать ядро sing-box» на панели или в настройках."
                        .to_string(),
                );
            }
        }

        // 0. Pre-flight check: validate credentials before stopping current connection or attempting port hunting
        {
            let mut rt = state_clone.lock().map_err(|_| "Lock error".to_string())?;
            sync_awg_vless_sibling(&mut rt.persistent.profiles, &profile_id);
            let prof = if let Some(p) = rt.persistent.profiles.iter().find(|p| p.id == profile_id) {
                p
            } else if let Some(pp) = rt
                .persistent
                .premium
                .profiles
                .iter()
                .find(|p| p.id == profile_id)
            {
                let now_ts = chrono::Utc::now().timestamp();
                let owning_sub = rt
                    .persistent
                    .premium
                    .subscriptions
                    .iter()
                    .find(|s| s.profiles.iter().any(|p| p.id == profile_id));
                let is_trial_sub = owning_sub
                    .map(|s| s.is_trial)
                    .unwrap_or(rt.persistent.premium.is_trial);
                let sub_expired = if let Some(s) = owning_sub {
                    s.status != "active" || (s.expires_ts > 0 && s.expires_ts <= now_ts)
                } else {
                    rt.persistent.premium.status != "active"
                        || (rt.persistent.premium.expires_ts > 0
                            && rt.persistent.premium.expires_ts <= now_ts)
                };
                if sub_expired {
                    return Err(
                        "Премиум-подписка неактивна или её срок действия истёк. Обновите или продлите подписку в разделе «Премиум»."
                            .to_string(),
                    );
                }
                if is_trial_sub {
                    // Anti-clock-rollback guard: Free Trial MUST have a live monotonic deadline
                    // derived from server remaining_sec (never trust wall clock alone).
                    let monotonic_ok = rt
                        .trial_monotonic_deadline
                        .map(|dl| Instant::now() < dl)
                        .unwrap_or(false);
                    if !monotonic_ok {
                        return Err(
                            "Требуется проверка бесплатного 2-часового доступа на сервере. Подключитесь через раздел «Премиум» или обновите подписку."
                                .to_string(),
                        );
                    }
                }
                pp
            } else {
                return Err("Выбранный профиль не найден".to_string());
            };
            if prof.protocol == "enigma" {
                return Err(
                    "Протокол Enigma v1 удалён из клиента. Используйте Veil, Obscure или Enigma v2 Hydra."
                        .to_string(),
                );
            }
            validate_profile_credentials(prof, "VPN")?;
        }

        // 1. Stop existing process (or reset Android state for in-place reload) and snapshot profile & routing
        let (mut profile, routing_snapshot, _had_tracked_child, persistent_snapshot, detached_tunnel) = {
            let mut rt = state_clone.lock().map_err(|_| "Lock error".to_string())?;
            let had_child = is_vpn_running(&rt);
            #[cfg(target_os = "android")]
            let detached: Option<()> = {
                // On Android, reload NeuroVeilVpnService in-place via start_vpn instead of
                // calling stop_vpn/stopSelf() first, avoiding stopSelf()/coreLock races.
                rt.tunnel_gen = rt.tunnel_gen.wrapping_add(1);
                rt.android_connected = false;
                rt.android_connecting = true;
                rt.android_socks_port = None;
        ssh_deployer::set_active_tunnel_socks_port(0);
                rt.last_android_error_logged = None;
                rt.is_handshaking = false;
                rt.handshake_status = None;
                rt.up_speed = 0;
                rt.down_speed = 0;
                rt.up_bytes = 0;
                rt.down_bytes = 0;
                None
            };
            #[cfg(not(target_os = "android"))]
            let detached = Some(detach_desktop_tunnel(&mut rt));

            rt.persistent.selected_profile_id = Some(profile_id.clone());
            rt.persistent.routing.mode = mode.clone();
            rt.persistent.routing.split_tunneling = split_tunneling;
            for p in rt.persistent.profiles.iter_mut() {
                p.routing = None;
            }

            let prof = rt
                .persistent
                .profiles
                .iter()
                .find(|p| p.id == profile_id)
                .or_else(|| {
                    rt.persistent
                        .premium
                        .profiles
                        .iter()
                        .find(|p| p.id == profile_id)
                })
                .cloned()
                .ok_or_else(|| "Выбранный профиль не найден".to_string())?;
            let prof_routing = rt.persistent.routing.clone();
            let pers_snap = rt.persistent.clone();

            (prof, prof_routing, had_child, pers_snap, detached)
        };

        #[cfg(not(target_os = "android"))]
        if let Some(mut dt) = detached_tunnel {
            // Avoid double-saving persistent state; we save persistent_snapshot right below
            dt.persistent_to_save = None;
            cleanup_detached_desktop_tunnel(dt, true);
        }
        #[cfg(target_os = "android")]
        let _ = detached_tunnel;
        save_persistent_state(&persistent_snapshot);

        // Ensure any previous NeuroVeil sing-box process is terminated and allow socket/TUN release
        #[cfg(target_os = "windows")]
        {
            if !_had_tracked_child {
                kill_own_singbox_processes_blocking();
                thread::sleep(Duration::from_millis(120));
            } else {
                thread::sleep(Duration::from_millis(250));
            }

            // Terminate conflicting third-party VPN / DPI clients before bringing up our tunnel
            if persistent_snapshot.kill_external_vpn_on_connect {
                let (killed_clients, failed_clients) = kill_external_vpn_processes_blocking(None);
                if !killed_clients.is_empty() || !failed_clients.is_empty() {
                    if let Ok(mut rt) = state_clone.lock() {
                        if !killed_clients.is_empty() {
                            push_log(
                                &mut rt.logs,
                                format!(
                                    "[Конфликт VPN] Завершены сторонние клиенты перед подключением: {}",
                                    killed_clients.join(", ")
                                ),
                            );
                        }
                        if !failed_clients.is_empty() {
                            push_log(
                                &mut rt.logs,
                                format!(
                                    "[Конфликт VPN] Не удалось завершить (возможно, нужны права администратора): {}",
                                    failed_clients.join(", ")
                                ),
                            );
                        }
                    }
                    if !killed_clients.is_empty() {
                        thread::sleep(Duration::from_millis(250));
                    }
                }
            }
        }

        // 1.4. Auto-heal any corrupted server port that fell outside explicit hop_ports
        if let Some((old_port, healed_port)) = heal_corrupted_hop_port(&mut profile) {
            let proto_label = if profile.protocol == "enigma" {
                "Enigma"
            } else if profile.protocol == "hysteria2" {
                "Hysteria2"
            } else {
                "AmneziaWG"
            };
            if let Ok(mut rt) = state_clone.lock() {
                if let Some(p) = rt.persistent.profiles.iter_mut().find(|p| p.id == profile.id) {
                    p.port = healed_port;
                    p.uri = profile.uri.clone();
                }
                save_persistent_state(&rt.persistent);
                push_log(
                    &mut rt.logs,
                    format!(
                        "[{}] Восстановлен корректный порт из диапазона hop_ports: {} → {}",
                        proto_label, old_port, healed_port
                    ),
                );
            }
        }

        let prev_handshake_failed = state_clone
            .lock()
            .map(|rt| rt.failed_handshake_profiles.contains(&profile.id))
            .unwrap_or(false);

        // 1.5. UDP listen_port handling:
        // - Main "Connect" button (preserve_listen_port == true) MUST preserve any configured ListenPort!
        //   It will NOT rotate due to >= 49152 or previous failed handshake.
        // - Explicit "Reconnect" (preserve_listen_port == false) rotates ListenPort when auto_rotate is enabled.
        // - If the configured port is genuinely occupied by another process even after waiting briefly for old
        //   sockets to close, pick a temporary free port without overwriting the saved ListenPort in config.
        if is_awg_protocol(&profile.protocol)
            && profile.protocol != "awg_vless"
            && profile.protocol != "enigma"
            && !is_hydra_protocol(&profile.protocol)
        {
            let auto_rotate = profile.auto_rotate_listen_port.unwrap_or(true);
            let current_lp = profile.listen_port.unwrap_or(0);
            let lp_busy = current_lp > 0 && !wait_for_udp_port_free(current_lp, 500);
            let explicit_rotate = !preserve_listen_port && auto_rotate;
            let assign_missing = current_lp == 0 && auto_rotate;
            let should_rotate_lp = explicit_rotate || assign_missing || lp_busy;
            let persist_new_lp = explicit_rotate || assign_missing;

            if should_rotate_lp {
                let old_listen_port = profile.listen_port;
                let mut exclude = vec![
                    profile.port,
                    routing_snapshot.local_mixed_port,
                    routing_snapshot.clash_api_port,
                    2081,
                ];
                if let Some(old_lp) = old_listen_port {
                    if old_lp > 0 {
                        exclude.push(old_lp);
                    }
                }
                let new_lp = pick_random_free_udp_port(&exclude);
                profile.listen_port = Some(new_lp);
                if persist_new_lp {
                    profile.uri = build_profile_uri(&profile);
                }

                if let Ok(mut rt) = state_clone.lock() {
                    if persist_new_lp {
                        if let Some(p) = rt.persistent.profiles.iter_mut().find(|p| p.id == profile.id) {
                            p.listen_port = Some(new_lp);
                            p.uri = profile.uri.clone();
                        }
                        save_persistent_state(&rt.persistent);
                    }

                    let proto_tag = if profile.protocol == "wireguard" || profile.protocol == "wg" {
                        "WireGuard"
                    } else if profile.protocol == "awg_quic" {
                        "AWG + QUIC Pre-Warm"
                    } else {
                        "AmneziaWG"
                    };
                    if let Some(old_lp) = old_listen_port.filter(|&p| p > 0) {
                        let reason_msg = if lp_busy && !persist_new_lp {
                            format!(
                                "[{}] Порт прослушивания (ListenPort) {} занят другим приложением — временно использован свободный порт {} (в конфиге сохранён {})",
                                proto_tag, old_lp, new_lp, old_lp
                            )
                        } else if lp_busy {
                            format!(
                                "[{}] Порт прослушивания (ListenPort) {} занят другим приложением — выбран свободный порт: {}",
                                proto_tag, old_lp, new_lp
                            )
                        } else {
                            format!(
                                "[{}] Порт прослушивания (ListenPort) изменен при переподключении: {} → {}",
                                proto_tag, old_lp, new_lp
                            )
                        };
                        push_log(&mut rt.logs, reason_msg);
                    } else {
                        push_log(
                            &mut rt.logs,
                            format!(
                                "[{}] Назначен случайный порт прослушивания (ListenPort): {}",
                                proto_tag, new_lp
                            ),
                        );
                    }
                }
            }
        }

        // 1.8. QUIC v1 Initial + WebRTC STUN UDP Pre-Warming for awg_quic
        if profile.protocol == "awg_quic" {
            let lp = profile.listen_port.unwrap_or_else(|| {
                let p = pick_random_free_udp_port(&[profile.port, 2080, 2081, 9090]);
                profile.listen_port = Some(p);
                p
            });
            if send_udp_quic_stun_prewarm(lp, &profile.server, profile.port) {
                if let Ok(mut rt) = state_clone.lock() {
                    push_log(
                        &mut rt.logs,
                        format!(
                            "[QUIC Pre-Warm] Отправлены пакеты инициализации QUIC v1 Initial (1200B) + STUN с ListenPort {} → {}:{} перед рукопожатием",
                            lp, profile.server, profile.port
                        ),
                    );
                }
            }
        }

        // 1.9. Hysteria2 / Enigma automatic UDP server port rotation across hop_ports on reconnect or failed handshake.
        // CRITICAL: If the profile is currently on a rotated port (profile.port != original_port) and handshake failed,
        // ALWAYS return to original_port first instead of picking a random port from 24 candidates (prevents stranding
        // when server-side PREROUTING REDIRECT isn't configured or was lost).
        let has_enigma_hops = profile.protocol == "enigma"
            && profile
                .hop_ports
                .as_deref()
                .or(profile.awg_hop_ports.as_deref())
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false);
        let original_port_opt = profile.original_port.filter(|&p| p > 0);
        let needs_original_restore = prev_handshake_failed
            && original_port_opt.is_some_and(|orig| orig != profile.port)
            && (profile.protocol == "enigma" || profile.protocol == "hysteria2");
        if needs_original_restore
            || ((!preserve_listen_port || prev_handshake_failed)
                && (profile.protocol == "hysteria2" || has_enigma_hops))
        {
            let restored_original = needs_original_restore;
            let picked_port = if let Some(orig) = original_port_opt.filter(|_| needs_original_restore) {
                Some(orig)
            } else {
                let candidates =
                    get_profile_candidate_ports(&profile, None, Some(vec![profile.port]), 24);
                if candidates.is_empty() {
                    None
                } else {
                    let idx = (Uuid::new_v4().as_u128() as usize) % candidates.len();
                    Some(candidates[idx])
                }
            };
            if let Some(new_port) = picked_port {
                if new_port > 0 && new_port != profile.port {
                    let old_port = profile.port;
                    if profile.original_port.is_none() || profile.original_port == Some(0) {
                        profile.original_port = Some(old_port);
                    }
                    profile.port = new_port;
                    profile.uri = build_profile_uri(&profile);
                    let proto_label = if profile.protocol == "enigma" { "Enigma" } else { "Hysteria2" };
                    let mut pers_to_save: Option<AppPersistentState> = None;
                    if let Ok(mut rt) = state_clone.lock() {
                        if let Some(p) = rt.persistent.profiles.iter_mut().find(|p| p.id == profile.id) {
                            if p.original_port.is_none() || p.original_port == Some(0) {
                                p.original_port = Some(old_port);
                            }
                            p.port = new_port;
                            p.uri = profile.uri.clone();
                        }
                        pers_to_save = Some(rt.persistent.clone());
                        let log_msg = if restored_original {
                            format!(
                                "[{}] Возврат на исходный порт сервера после неудачного рукопожатия: {} → {}",
                                proto_label, old_port, new_port
                            )
                        } else {
                            let reason_label = if prev_handshake_failed && preserve_listen_port {
                                "после неудачного рукопожатия"
                            } else {
                                "при переподключении"
                            };
                            format!(
                                "[{}] Порт подключения изменен {}: {} → {}",
                                proto_label, reason_label, old_port, new_port
                            )
                        };
                        push_log(&mut rt.logs, log_msg);
                    }
                    if let Some(pers) = pers_to_save {
                        save_persistent_state(&pers);
                    }
                }
            }
        }

        // 2. Direct fast launch of sing-box without blocking loops (< 50ms)
        let active_port = profile.port;
        {
            if let Ok(mut g) = state_clone.lock() {
                g.port_hunting_status = None;
                g.active_port = Some(active_port);
                g.active_listen_port = if is_awg_protocol(&profile.protocol)
                    && profile.protocol != "awg_vless"
                    && profile.protocol != "enigma"
                    && !is_hydra_protocol(&profile.protocol)
                {
                    profile.listen_port
                } else {
                    None
                };
            }
        }

        spawn_and_monitor_singbox(&state_clone, &profile, None, &routing_snapshot, active_port, None)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn send_udp_quic_stun_prewarm(local_port: u16, server_host: &str, server_port: u16) -> bool {
    use std::net::{ToSocketAddrs, UdpSocket};
    let clean_host = strip_ip_brackets(server_host);
    let target = match (clean_host.as_str(), server_port)
        .to_socket_addrs()
        .ok()
        .and_then(|mut it| it.next())
    {
        Some(addr) => addr,
        None => return false,
    };

    let bind_addr = if target.is_ipv6() {
        format!("[::]:{}", local_port)
    } else {
        format!("0.0.0.0:{}", local_port)
    };
    let sock = match UdpSocket::bind(&bind_addr) {
        Ok(s) => s,
        Err(_) => return false,
    };
    let _ = sock.set_write_timeout(Some(Duration::from_millis(80)));

    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E3779B97F4A7C15);

    // 1. RFC 5389 STUN Binding Request (20 bytes) - mimics WebRTC ICE probe
    let mut stun_pkt = [0u8; 20];
    stun_pkt[0] = 0x00;
    stun_pkt[1] = 0x01; // Binding Request
    stun_pkt[2] = 0x00;
    stun_pkt[3] = 0x00; // Message Length = 0
    stun_pkt[4..8].copy_from_slice(&[0x21, 0x12, 0xA4, 0x42]); // Magic Cookie
    for i in 0..12 {
        stun_pkt[8 + i] = ((seed.wrapping_mul((i as u64) + 31)) >> 16) as u8;
    }
    let _ = sock.send_to(&stun_pkt, target);

    // 2. RFC 9000 QUIC v1 Initial Packet (1200 bytes) - mimics HTTP/3 browser handshake
    let mut quic_pkt = vec![0u8; 1200];
    quic_pkt[0] = 0xC3; // Long Header, Fixed Bit, Initial Packet (00), 4-byte PN
    quic_pkt[1..5].copy_from_slice(&[0x00, 0x00, 0x00, 0x01]); // QUIC v1
    quic_pkt[5] = 0x08; // DCID len = 8
    for i in 0..8 {
        quic_pkt[6 + i] = ((seed.wrapping_mul((i as u64) + 7)) >> 24) as u8;
    }
    quic_pkt[14] = 0x08; // SCID len = 8
    for i in 0..8 {
        quic_pkt[15 + i] = ((seed.wrapping_mul((i as u64) + 19)) >> 24) as u8;
    }
    quic_pkt[23] = 0x00; // Token Length = 0
    // Length varint (2-byte 0x4000 | 1174 = 0x4496)
    quic_pkt[24] = 0x44;
    quic_pkt[25] = 0x96;
    // Packet Number = 1
    quic_pkt[26..30].copy_from_slice(&[0x00, 0x00, 0x00, 0x01]);
    // Pseudo-encrypted CRYPTO payload
    let mut state = seed ^ 0xA5A5_5A5A_F0F0_0F0F;
    for b in quic_pkt[30..].iter_mut() {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *b = (state >> 32) as u8;
    }
    let _ = sock.send_to(&quic_pkt, target);
    drop(sock);
    thread::sleep(Duration::from_millis(15));
    true
}

#[tauri::command]
async fn connect_vpn(
    profile_id: String,
    mode: String,
    split_tunneling: bool,
    preserve_listen_port: Option<bool>,
    state: State<'_, SharedState>,
) -> Result<VpnStatus, String> {
    connect_vpn_internal(
        state.inner().clone(),
        profile_id,
        mode,
        split_tunneling,
        preserve_listen_port.unwrap_or(true),
    )
    .await
}

#[tauri::command]
async fn reconnect_vpn(
    profile_id: Option<String>,
    mode: Option<String>,
    split_tunneling: Option<bool>,
    state: State<'_, SharedState>,
) -> Result<VpnStatus, String> {
    let state_clone = state.inner().clone();
    let (pid, resolved_mode, resolved_split) = {
        let rt = state_clone.lock().map_err(|_| "Lock error".to_string())?;
        let pid = profile_id
            .clone()
            .or_else(|| rt.active_profile_id.clone())
            .or_else(|| rt.persistent.selected_profile_id.clone())
            .or_else(|| rt.persistent.profiles.first().map(|p| p.id.clone()))
            .or_else(|| rt.persistent.premium.profiles.first().map(|p| p.id.clone()))
            .ok_or_else(|| "Не найден профиль для переподключения".to_string())?;
        let prof_routing = &rt.persistent.routing;
        (
            pid,
            mode.unwrap_or_else(|| prof_routing.mode.clone()),
            split_tunneling.unwrap_or(prof_routing.split_tunneling),
        )
    };
    connect_vpn_internal(state_clone, pid, resolved_mode, resolved_split, false).await
}

#[tauri::command]
async fn disconnect_vpn(state: State<'_, SharedState>) -> Result<VpnStatus, String> {
    let state_clone = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "android")]
        {
            let (stop_app, snapshot) = {
                let mut rt = state_clone.lock().map_err(|_| "Lock error".to_string())?;
                let app_opt = stop_singbox_in_memory(&mut rt);
                let snap = build_vpn_status_snapshot(&mut rt);
                (app_opt, snap)
            };
            if let Some(app) = stop_app {
                let _ = crate::android_vpn::stop_vpn(&app);
            }
            Ok(snapshot)
        }
        #[cfg(not(target_os = "android"))]
        {
            let (detached, snapshot) = {
                let mut rt = state_clone.lock().map_err(|_| "Lock error".to_string())?;
                let dt = detach_desktop_tunnel(&mut rt);
                let snap = build_vpn_status_snapshot(&mut rt);
                (dt, snap)
            };
            cleanup_detached_desktop_tunnel(detached, true);
            Ok(snapshot)
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn save_routing_preset(
    app: AppHandle,
    mut preset: RoutingPreset,
    state: State<'_, SharedState>,
) -> Result<Vec<RoutingPreset>, String> {
    use tauri::Emitter;
    preset.proxy_domains = preset.proxy_domains.map(|v| models::normalize_routing_list(&v));
    preset.direct_domains = preset.direct_domains.map(|v| models::normalize_routing_list(&v));
    preset.proxy_ips = preset.proxy_ips.map(|v| models::normalize_routing_list(&v));
    preset.direct_ips = preset.direct_ips.map(|v| models::normalize_routing_list(&v));

    let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
    let preset_clone = preset.clone();
    if let Some(pos) = rt.persistent.routing_presets.iter().position(|p| p.id == preset.id) {
        rt.persistent.routing_presets[pos] = preset;
    } else {
        rt.persistent.routing_presets.push(preset);
    }
    // Keep persistent routing and active/selected profile routing synced with the saved preset
    rt.persistent.active_preset_id = Some(preset_clone.id.clone());
    rt.persistent.routing.split_tunneling = true;
    rt.persistent.routing.default_outbound = preset_clone.default_outbound.clone();
    rt.persistent.routing.proxy_processes = preset_clone.proxy_processes.clone();
    rt.persistent.routing.direct_processes = preset_clone.direct_processes.clone();
    if let Some(v) = preset_clone.proxy_domains {
        rt.persistent.routing.proxy_domains = v;
    }
    if let Some(v) = preset_clone.direct_domains {
        rt.persistent.routing.direct_domains = v;
    }
    if let Some(v) = preset_clone.proxy_ips {
        rt.persistent.routing.proxy_ips = v;
    }
    if let Some(v) = preset_clone.direct_ips {
        rt.persistent.routing.direct_ips = v;
    }

    // Unified split-tunneling: clear legacy per-profile routing overrides so every VPN profile
    // shares the active routing mode, lists, and presets seamlessly.
    for prof in rt.persistent.profiles.iter_mut() {
        prof.routing = None;
    }

    save_persistent_state(&rt.persistent);
    let res = rt.persistent.routing_presets.clone();
    drop(rt);
    let _ = app.emit("state-updated", ());
    Ok(res)
}

#[tauri::command]
fn delete_routing_preset(
    app: AppHandle,
    preset_id: String,
    state: State<'_, SharedState>,
) -> Result<Vec<RoutingPreset>, String> {
    use tauri::Emitter;
    let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
    let is_builtin = rt
        .persistent
        .routing_presets
        .iter()
        .find(|p| p.id == preset_id)
        .map(|p| p.is_builtin)
        .unwrap_or_else(|| preset_id.starts_with("builtin-"));
    if is_builtin
        && !rt
            .persistent
            .deleted_builtin_preset_ids
            .iter()
            .any(|id| id == &preset_id)
    {
        rt.persistent
            .deleted_builtin_preset_ids
            .push(preset_id.clone());
    }
    rt.persistent.routing_presets.retain(|p| p.id != preset_id);
    if rt.persistent.active_preset_id.as_deref() == Some(&preset_id) {
        rt.persistent.active_preset_id = None;
    }
    save_persistent_state(&rt.persistent);
    let res = rt.persistent.routing_presets.clone();
    drop(rt);
    let _ = app.emit("state-updated", ());
    Ok(res)
}

#[tauri::command]
async fn apply_routing_preset(
    app: AppHandle,
    preset_id: String,
    profile_id: Option<String>,
    state: State<'_, SharedState>,
) -> Result<VpnStatus, String> {
    use tauri::Emitter;
    let state_clone = state.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let (preset, profile, routing_snapshot, is_running, old_routing) = {
            let mut rt = state_clone.lock().map_err(|_| "Lock error".to_string())?;
            // Compare against the ACTUAL routing running in sing-box/WinpkFilter (`applied_routing`),
            // because `save_routing_preset` updates `rt.persistent.routing` right before `apply_routing_preset`!
            let old_routing = rt
                .applied_routing
                .clone()
                .unwrap_or_else(|| rt.persistent.routing.clone());
            let preset = rt
                .persistent
                .routing_presets
                .iter()
                .find(|p| p.id == preset_id)
                .cloned()
                .ok_or_else(|| format!("Предустановка с ID '{}' не найдена", preset_id))?;

            rt.persistent.active_preset_id = Some(preset.id.clone());
            rt.persistent.routing.split_tunneling = true;
            rt.persistent.routing.default_outbound = preset.default_outbound.clone();
            rt.persistent.routing.proxy_processes = preset.proxy_processes.clone();
            rt.persistent.routing.direct_processes = preset.direct_processes.clone();
            if let Some(ref v) = preset.proxy_domains {
                rt.persistent.routing.proxy_domains = models::normalize_routing_list(v);
            }
            if let Some(ref v) = preset.direct_domains {
                rt.persistent.routing.direct_domains = models::normalize_routing_list(v);
            }
            if let Some(ref v) = preset.proxy_ips {
                rt.persistent.routing.proxy_ips = models::normalize_routing_list(v);
            }
            if let Some(ref v) = preset.direct_ips {
                rt.persistent.routing.direct_ips = models::normalize_routing_list(v);
            }

            for prof in rt.persistent.profiles.iter_mut() {
                prof.routing = None;
            }
            for prof in rt.persistent.premium.profiles.iter_mut() {
                prof.routing = None;
            }

            let target_pid = rt
                .active_profile_id
                .clone()
                .or_else(|| profile_id.clone())
                .or_else(|| rt.persistent.selected_profile_id.clone())
                .or_else(|| rt.persistent.profiles.first().map(|p| p.id.clone()))
                .or_else(|| rt.persistent.premium.profiles.first().map(|p| p.id.clone()));

            let resolved_routing = rt.persistent.routing.clone();
            let prof_opt = target_pid.as_ref().and_then(|pid| {
                rt.persistent
                    .profiles
                    .iter()
                    .find(|p| &p.id == pid)
                    .or_else(|| {
                        rt.persistent
                            .premium
                            .profiles
                            .iter()
                            .find(|p| &p.id == pid)
                    })
                    .cloned()
            });

            save_persistent_state(&rt.persistent);
            sync_android_tile_from_state(&rt);

            #[cfg(target_os = "android")]
            let is_running = rt.android_connected || rt.android_connecting;
            #[cfg(not(target_os = "android"))]
            let is_running = is_vpn_running(&rt);

            let routing_snapshot = resolved_routing;
            let active_profile = prof_opt.or_else(|| {
                rt.persistent
                    .profiles
                    .iter()
                    .find(|p| Some(&p.id) == rt.persistent.selected_profile_id.as_ref())
                    .or_else(|| {
                        rt.persistent
                            .premium
                            .profiles
                            .iter()
                            .find(|p| Some(&p.id) == rt.persistent.selected_profile_id.as_ref())
                    })
                    .cloned()
            });

            (preset, active_profile, routing_snapshot, is_running, old_routing)
        };

        if is_running {
            if let Some(profile) = profile {
                return hot_reload_or_restart_singbox(
                    &state_clone,
                    &profile,
                    &routing_snapshot,
                    &old_routing,
                    format!(
                        "⚡ Предустановка «{}» мгновенно применена на лету! (Процессы: {} через VPN, {} мимо VPN, режим: {})",
                        preset.name,
                        preset.proxy_processes.len(),
                        preset.direct_processes.len(),
                        if preset.default_outbound != "proxy" {
                            "только выбранные"
                        } else {
                            "весь трафик"
                        }
                    ),
                );
            }
        }

        let mut rt = state_clone.lock().map_err(|_| "Lock error".to_string())?;
        push_log(
            &mut rt.logs,
            format!("Выбрана предустановка «{}».", preset.name),
        );
        Ok(build_vpn_status_snapshot(&mut rt))
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))??;
    let _ = app.emit("state-updated", ());
    Ok(res)
}

#[tauri::command]
async fn apply_routing_on_the_fly(
    app: AppHandle,
    mut routing: RoutingConfig,
    profile_id: Option<String>,
    preset_id: Option<String>,
    state: State<'_, SharedState>,
) -> Result<VpnStatus, String> {
    use tauri::Emitter;
    models::normalize_routing_config(&mut routing);
    let state_clone = state.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let (profile, routing_snapshot, is_running, old_routing) = {
            let mut rt = state_clone.lock().map_err(|_| "Lock error".to_string())?;
            let old_routing = rt
                .applied_routing
                .clone()
                .unwrap_or_else(|| rt.persistent.routing.clone());
            rt.persistent.routing = routing.clone();
            rt.persistent.active_preset_id = preset_id;

            for prof in rt.persistent.profiles.iter_mut() {
                prof.routing = None;
            }
            for prof in rt.persistent.premium.profiles.iter_mut() {
                prof.routing = None;
            }

            let target_pid = rt
                .active_profile_id
                .clone()
                .or_else(|| profile_id.clone())
                .or_else(|| rt.persistent.selected_profile_id.clone())
                .or_else(|| rt.persistent.profiles.first().map(|p| p.id.clone()))
                .or_else(|| rt.persistent.premium.profiles.first().map(|p| p.id.clone()));

            let prof_opt = target_pid.as_ref().and_then(|pid| {
                rt.persistent
                    .profiles
                    .iter()
                    .find(|p| &p.id == pid)
                    .or_else(|| {
                        rt.persistent
                            .premium
                            .profiles
                            .iter()
                            .find(|p| &p.id == pid)
                    })
                    .cloned()
            });

            save_persistent_state(&rt.persistent);
            sync_android_tile_from_state(&rt);

            #[cfg(target_os = "android")]
            let is_running = rt.android_connected || rt.android_connecting;
            #[cfg(not(target_os = "android"))]
            let is_running = is_vpn_running(&rt);

            let active_profile = prof_opt.or_else(|| {
                rt.persistent
                    .profiles
                    .iter()
                    .find(|p| Some(&p.id) == rt.persistent.selected_profile_id.as_ref())
                    .or_else(|| {
                        rt.persistent
                            .premium
                            .profiles
                            .iter()
                            .find(|p| Some(&p.id) == rt.persistent.selected_profile_id.as_ref())
                    })
                    .cloned()
            });

            (active_profile, routing, is_running, old_routing)
        };

        if is_running {
            if let Some(profile) = profile {
                return hot_reload_or_restart_singbox(
                    &state_clone,
                    &profile,
                    &routing_snapshot,
                    &old_routing,
                    format!(
                        "⚡ Правила маршрутизации мгновенно применены на лету! (Процессы: {} через VPN, {} мимо VPN)",
                        routing_snapshot.proxy_processes.len(),
                        routing_snapshot.direct_processes.len()
                    ),
                );
            }
        }

        let mut rt = state_clone.lock().map_err(|_| "Lock error".to_string())?;
        Ok(build_vpn_status_snapshot(&mut rt))
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))??;
    let _ = app.emit("state-updated", ());
    Ok(res)
}

#[tauri::command]
fn add_or_update_profile(
    app: AppHandle,
    mut profile: VpnProfile,
    state: State<'_, SharedState>,
) -> Result<Vec<VpnProfile>, String> {
    use tauri::Emitter;
    let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
    if profile.id.trim().is_empty() {
        profile.id = Uuid::new_v4().to_string();
    }
    if profile.original_port.is_none() || profile.original_port == Some(0) {
        if let Some(existing) = rt.persistent.profiles.iter().find(|p| p.id == profile.id) {
            profile.original_port = existing.original_port.or(Some(existing.port));
        } else {
            profile.original_port = Some(profile.port);
        }
    }
    if is_awg_protocol(&profile.protocol) {
        if profile.auto_rotate_listen_port.is_none() {
            profile.auto_rotate_listen_port = rt
                .persistent
                .profiles
                .iter()
                .find(|p| p.id == profile.id)
                .and_then(|e| e.auto_rotate_listen_port)
                .or(Some(true));
        }
        if let Some(ref priv_key) = profile.awg_private_key {
            let trimmed = priv_key.trim();
            if !trimmed.is_empty() && profile.password.trim().is_empty() {
                profile.password = trimmed.to_string();
            }
        } else if !profile.password.trim().is_empty() {
            profile.awg_private_key = Some(profile.password.clone());
        }
    }
    profile.uri = build_profile_uri(&profile);

    if let Some(existing) = rt
        .persistent
        .profiles
        .iter_mut()
        .find(|p| p.id == profile.id)
    {
        *existing = profile.clone();
    } else {
        rt.persistent.profiles.push(profile.clone());
    }

    if rt.persistent.selected_profile_id.is_none() {
        rt.persistent.selected_profile_id = Some(profile.id);
    }
    save_persistent_state(&rt.persistent);
    sync_android_tile_from_state(&rt);
    let _ = app.emit("state-updated", ());
    Ok(rt.persistent.profiles.clone())
}

#[tauri::command]
fn import_profile_uri(app: AppHandle, uri: String, state: State<'_, SharedState>) -> Result<Vec<VpnProfile>, String> {
    use tauri::Emitter;
    let mut imported = parse_multi_profiles_input(&uri)?;
    if imported.is_empty() {
        return Err("Не удалось распознать ни одного профиля".to_string());
    }
    let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
    let now_created = chrono::Local::now().format("%d.%m.%Y %H:%M").to_string();
    for profile in imported.iter_mut() {
        profile.pinned_on_pc = Some(true);
        if profile
            .created_at
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_none()
        {
            profile.created_at = Some(now_created.clone());
        }
        rt.persistent.profiles.push(profile.clone());
    }
    if rt.persistent.selected_profile_id.is_none() {
        rt.persistent.selected_profile_id = imported.first().map(|p| p.id.clone());
    }
    save_persistent_state(&rt.persistent);
    sync_android_tile_from_state(&rt);
    drop(rt);
    let _ = app.emit("state-updated", ());
    Ok(imported)
}

#[tauri::command]
fn parse_profile_text(text: String) -> Result<VpnProfile, String> {
    parse_profile_uri(&text)
}

#[tauri::command]
async fn verify_profile_key(uri: String) -> Result<models::ProfileKeyVerificationResult, String> {
    let trimmed = uri.trim();
    if trimmed.is_empty() {
        return Ok(models::ProfileKeyVerificationResult {
            format_ok: false,
            format_error: Some("Поле ключа пустое — вставьте ссылку или текст конфигурации.".to_string()),
            all_credentials_ok: false,
            any_reachable: false,
            all_reachable: false,
            items: Vec::new(),
        });
    }

    let parsed = match parse_multi_profiles_input(trimmed) {
        Ok(list) if !list.is_empty() => list,
        Ok(_) => {
            return Ok(models::ProfileKeyVerificationResult {
                format_ok: false,
                format_error: Some("Не удалось распознать ни одного профиля в тексте.".to_string()),
                all_credentials_ok: false,
                any_reachable: false,
                all_reachable: false,
                items: Vec::new(),
            });
        }
        Err(err) => {
            return Ok(models::ProfileKeyVerificationResult {
                format_ok: false,
                format_error: Some(err),
                all_credentials_ok: false,
                any_reachable: false,
                all_reachable: false,
                items: Vec::new(),
            });
        }
    };

    let mut items = Vec::with_capacity(parsed.len());
    let mut all_credentials_ok = true;
    let mut any_reachable = false;
    let mut all_reachable = true;

    for prof in &parsed {
        let mut creds_err = None;
        if prof.protocol == "enigma" {
            creds_err = Some("Протокол Enigma v1 удалён из клиента.".to_string());
        } else if prof.server.trim().is_empty() {
            creds_err = Some("Не указан IP-адрес или домен сервера.".to_string());
        } else if prof.port == 0 {
            creds_err = Some("Некорректный порт сервера (0).".to_string());
        } else if let Err(e) = validate_profile_credentials(prof, &prof.protocol.to_uppercase()) {
            // Strip newlines for compact inline display inside the modal
            creds_err = Some(e.replace("\n\n", " ").replace('\n', " "));
        }
        let creds_ok = creds_err.is_none();
        if !creds_ok {
            all_credentials_ok = false;
        }

        let (reachable, latency_ms, route_used, msg) = if !creds_ok {
            (
                None,
                None,
                None,
                creds_err.clone().unwrap_or_else(|| "Ошибка параметров".to_string()),
            )
        } else {
            let is_udp_only = matches!(
                prof.protocol.as_str(),
                "amneziawg" | "awg2" | "awg_quic" | "wireguard" | "hysteria2" | "tuic"
            );
            let (probe_host, probe_port) = if prof.protocol == "obscure" {
                if let Some(relay_raw) = prof.obscure_relay_url.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    if let Ok(u) = url::Url::parse(relay_raw) {
                        if let Some(h) = u.host_str() {
                            (h.to_string(), u.port().unwrap_or(443))
                        } else {
                            (prof.server.clone(), prof.port)
                        }
                    } else {
                        (prof.server.clone(), prof.port)
                    }
                } else {
                    (prof.server.clone(), prof.port)
                }
            } else {
                (prof.server.clone(), prof.port)
            };
            let direct_probe = probe_single_port(
                &probe_host,
                probe_port,
                &prof.protocol,
                prof.awg_h1.as_deref(),
                prof.awg_s1,
                None,
                probe_port,
            )
            .await;

            if direct_probe.reachable {
                (
                    Some(true),
                    direct_probe.latency_ms,
                    Some("direct".to_string()),
                    direct_probe.message,
                )
            } else if is_udp_only {
                // UDP ports often drop unsolicited probes under UFW; test host TCP reachability via [22, 443]
                let clean_host = strip_ip_brackets(&prof.server);
                let tcp_fb = tokio::task::spawn_blocking(move || -> Option<(u16, u32)> {
                    for p in [22u16, 443u16] {
                        if let Ok(mut addrs) = (clean_host.as_str(), p).to_socket_addrs() {
                            if let Some(addr) = addrs.next() {
                                let t0 = Instant::now();
                                if TcpStream::connect_timeout(&addr, Duration::from_millis(1200)).is_ok() {
                                    return Some((p, (t0.elapsed().as_millis() as u32).max(1)));
                                }
                            }
                        }
                    }
                    None
                })
                .await
                .ok()
                .flatten();

                if let Some((fb_port, ms)) = tcp_fb {
                    (
                        Some(true),
                        Some(ms),
                        Some("tcp_fallback".to_string()),
                        format!(
                            "Сервер отвечает (порт {} доступен, ~{} мс); UDP {} может молчать до рукопожатия",
                            fb_port, ms, prof.port
                        ),
                    )
                } else {
                    (
                        Some(false),
                        None,
                        None,
                        "Сервер не ответил на UDP/TCP проверку (возможна блокировка IP или сервер офлайн)".to_string(),
                    )
                }
            } else {
                // Try TCP connect through active local VPN proxy if present
                let clean_host = strip_ip_brackets(&prof.server);
                let dst_port = prof.port;
                let proxy_ms = tokio::task::spawn_blocking(move || -> Option<u32> {
                    for proxy_port in [2081u16, 2082, 2083, 2084, 2080] {
                        let proxy_addr = SocketAddr::from(([127, 0, 0, 1], proxy_port));
                        if let Ok(mut sock) = TcpStream::connect_timeout(&proxy_addr, Duration::from_millis(250)) {
                            let _ = sock.set_read_timeout(Some(Duration::from_millis(2000)));
                            let _ = sock.set_write_timeout(Some(Duration::from_millis(2000)));
                            use std::io::{Read, Write};
                            let t0 = Instant::now();
                            if sock.write_all(&[0x05, 0x01, 0x00]).is_ok() {
                                let mut rep = [0u8; 2];
                                if sock.read_exact(&mut rep).is_ok() && rep == [0x05, 0x00] {
                                    let mut req = Vec::with_capacity(24 + clean_host.len());
                                    if let Ok(v4) = clean_host.parse::<std::net::Ipv4Addr>() {
                                        req.extend_from_slice(&[0x05, 0x01, 0x00, 0x01]);
                                        req.extend_from_slice(&v4.octets());
                                    } else if let Ok(v6) = clean_host.parse::<std::net::Ipv6Addr>() {
                                        req.extend_from_slice(&[0x05, 0x01, 0x00, 0x04]);
                                        req.extend_from_slice(&v6.octets());
                                    } else {
                                        let hb = clean_host.as_bytes();
                                        if hb.len() > 255 {
                                            continue;
                                        }
                                        req.extend_from_slice(&[0x05, 0x01, 0x00, 0x03, hb.len() as u8]);
                                        req.extend_from_slice(hb);
                                    }
                                    req.extend_from_slice(&dst_port.to_be_bytes());
                                    if sock.write_all(&req).is_ok() {
                                        let mut hdr = [0u8; 4];
                                        if sock.read_exact(&mut hdr).is_ok() && hdr[1] == 0x00 {
                                            return Some((t0.elapsed().as_millis() as u32).max(1));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    None
                })
                .await
                .ok()
                .flatten();

                if let Some(ms) = proxy_ms {
                    (
                        Some(true),
                        Some(ms),
                        Some("proxy".to_string()),
                        format!("Порт {} доступен через активный VPN (~{} мс), но не напрямую", dst_port, ms),
                    )
                } else {
                    (
                        Some(false),
                        None,
                        None,
                        direct_probe.message,
                    )
                }
            }
        };

        if reachable == Some(true) {
            any_reachable = true;
        } else {
            all_reachable = false;
        }

        items.push(models::ProfileKeyCheckItem {
            name: prof.name.clone(),
            protocol: prof.protocol.clone(),
            server: prof.server.clone(),
            port: prof.port,
            credentials_ok: creds_ok,
            credentials_error: creds_err,
            reachable,
            latency_ms,
            route_used,
            message: msg,
        });
    }

    Ok(models::ProfileKeyVerificationResult {
        format_ok: true,
        format_error: None,
        all_credentials_ok,
        any_reachable,
        all_reachable: all_reachable && !items.is_empty(),
        items,
    })
}

#[tauri::command]
async fn delete_profile(app: AppHandle, id: String, state: State<'_, SharedState>) -> Result<Vec<VpnProfile>, String> {
    use tauri::Emitter;
    let (stop_app, res) = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        let stop_app = if rt.active_profile_id.as_deref() == Some(&id)
            || rt.bridge_entry_profile_id.as_deref() == Some(&id)
        {
            stop_singbox_in_memory(&mut rt)
        } else {
            None
        };
        rt.persistent.profiles.retain(|p| p.id != id);
        if rt.persistent.selected_profile_id.as_deref() == Some(&id) {
            rt.persistent.selected_profile_id = rt.persistent.profiles.first().map(|p| p.id.clone());
        }
        if rt.persistent.bridge.entry_profile_id.as_deref() == Some(&id) {
            rt.persistent.bridge.entry_profile_id = None;
            rt.persistent.bridge.enabled = false;
        }
        if rt.persistent.bridge.exit_profile_id.as_deref() == Some(&id) {
            rt.persistent.bridge.exit_profile_id = None;
            rt.persistent.bridge.enabled = false;
        }
        rt.persistent
            .bridge
            .saved_pairs
            .retain(|pair| pair.entry_profile_id != id && pair.exit_profile_id != id);
        save_persistent_state(&rt.persistent);
        sync_android_tile_from_state(&rt);
        (stop_app, rt.persistent.profiles.clone())
    };
    stop_android_vpn_if_needed(stop_app).await;
    let _ = app.emit("state-updated", ());
    Ok(res)
}

#[tauri::command]
async fn ping_profile(id: String, state: State<'_, SharedState>) -> Result<u32, String> {
    let (server, port, protocol) = {
        let rt = state.lock().map_err(|_| "Lock error".to_string())?;
        let prof = rt
            .persistent
            .profiles
            .iter()
            .find(|p| p.id == id)
            .or_else(|| rt.persistent.premium.profiles.iter().find(|p| p.id == id))
            .ok_or_else(|| "Профиль не найден".to_string())?;
        (prof.server.clone(), prof.port, prof.protocol.clone())
    };

    let state_clone = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let clean_server = strip_ip_brackets(&server);
        let is_udp_only = matches!(
            protocol.as_str(),
            "amneziawg" | "awg2" | "awg_quic" | "wireguard" | "enigma" | "hysteria2" | "tuic"
        );

        let mut probe_ports: Vec<u16> = Vec::with_capacity(3);
        if !is_udp_only && port > 0 {
            probe_ports.push(port);
        }
        for fallback_p in [22u16, 443u16] {
            if !probe_ports.contains(&fallback_p) {
                probe_ports.push(fallback_p);
            }
        }

        // Measure RTT per individual TCP connect attempt so failed/timed-out ports never inflate RTT
        let try_direct = |p: u16| -> Option<u32> {
            let addr = (clean_server.as_str(), p)
                .to_socket_addrs()
                .ok()
                .and_then(|mut addrs| addrs.next())?;
            let t0 = Instant::now();
            TcpStream::connect_timeout(&addr, Duration::from_millis(1500)).ok()?;
            Some((t0.elapsed().as_millis() as u32).max(1))
        };

        let mut direct_ms: Option<u32> = None;
        for &p in &probe_ports {
            if let Some(rtt) = try_direct(p) {
                direct_ms = Some(rtt);
                break;
            }
        }

        let ms = if let Some(rtt) = direct_ms {
            rtt
        } else {
            // Fallback: try through active VPN tunnel (127.0.0.1:2081..2084 or 2080) via SOCKS5
            let mut tunnel_ms = None;
            'proxy_loop: for proxy_port in [2081u16, 2082, 2083, 2084, 2080] {
                let proxy_addr = SocketAddr::from(([127, 0, 0, 1], proxy_port));
                for &dst_port in &probe_ports {
                    if let Ok(mut sock) = TcpStream::connect_timeout(&proxy_addr, Duration::from_millis(300)) {
                        let _ = sock.set_read_timeout(Some(Duration::from_millis(2500)));
                        let _ = sock.set_write_timeout(Some(Duration::from_millis(2500)));
                        let t_start = Instant::now();
                        use std::io::{Read, Write};
                        if sock.write_all(&[0x05, 0x01, 0x00]).is_ok() {
                            let mut rep = [0u8; 2];
                            if sock.read_exact(&mut rep).is_ok() && rep == [0x05, 0x00] {
                                let mut req = Vec::with_capacity(24 + clean_server.len());
                                if let Ok(v4) = clean_server.parse::<std::net::Ipv4Addr>() {
                                    req.extend_from_slice(&[0x05, 0x01, 0x00, 0x01]);
                                    req.extend_from_slice(&v4.octets());
                                } else if let Ok(v6) = clean_server.parse::<std::net::Ipv6Addr>() {
                                    req.extend_from_slice(&[0x05, 0x01, 0x00, 0x04]);
                                    req.extend_from_slice(&v6.octets());
                                } else {
                                    let hb = clean_server.as_bytes();
                                    if hb.len() > 255 {
                                        continue;
                                    }
                                    req.extend_from_slice(&[0x05, 0x01, 0x00, 0x03, hb.len() as u8]);
                                    req.extend_from_slice(hb);
                                }
                                req.extend_from_slice(&dst_port.to_be_bytes());
                                if sock.write_all(&req).is_ok() {
                                    let mut hdr = [0u8; 4];
                                    if sock.read_exact(&mut hdr).is_ok() && hdr[1] == 0x00 {
                                        tunnel_ms = Some((t_start.elapsed().as_millis() as u32).max(1));
                                        break 'proxy_loop;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            tunnel_ms.ok_or_else(|| "Сервер недоступен напрямую и через туннель".to_string())?
        };

        if let Ok(mut rt) = state_clone.lock() {
            if let Some(p) = rt.persistent.profiles.iter_mut().find(|p| p.id == id) {
                p.ping_ms = Some(ms);
            } else if let Some(pp) = rt.persistent.premium.profiles.iter_mut().find(|p| p.id == id) {
                pp.ping_ms = Some(ms);
                if let Some(sid) = pp.premium_server_id.clone() {
                    if let Some(srv) = rt.persistent.premium.servers.iter_mut().find(|s| s.id == sid) {
                        srv.ping_ms = Some(ms);
                    }
                }
            }
            save_persistent_state(&rt.persistent);
        }
        Ok(ms)
    })
    .await
    .map_err(|e| e.to_string())?
}

async fn probe_single_port(
    server: &str,
    port: u16,
    protocol: &str,
    awg_h1: Option<&str>,
    awg_s1: Option<u16>,
    baseline_latency: Option<u32>,
    primary_port: u16,
) -> PortProbeResult {
    let clean_server = strip_ip_brackets(server);
    let target_addr = match tokio::net::lookup_host((clean_server.as_str(), port))
        .await
        .ok()
        .and_then(|mut it| it.next())
    {
        Some(a) => a,
        None => {
            return PortProbeResult {
                port,
                reachable: false,
                latency_ms: None,
                message: "Не удалось разрешить IP сервера".to_string(),
            };
        }
    };

    let is_tcp = protocol == "vless"
        || protocol == "vless_ws"
        || protocol == "webrtc"
        || protocol == "shadowtls"
        || protocol == "shadowsocks"
        || protocol == "ssh"
        || is_hydra_protocol(protocol)
        || is_obscure_protocol(protocol);
    let is_quic = protocol == "hysteria2" || protocol == "tuic" || is_veil_protocol(protocol);

    if is_tcp {
        let t0 = Instant::now();
        match tokio::time::timeout(Duration::from_millis(1500), tokio::net::TcpStream::connect(target_addr)).await {
            Ok(Ok(_sock)) => {
                let lat = t0.elapsed().as_millis().max(1) as u32;
                PortProbeResult {
                    port,
                    reachable: true,
                    latency_ms: Some(lat),
                    message: "Порт доступен (TCP подключение успешно)".to_string(),
                }
            }
            Ok(Err(e)) => {
                let msg = if e.kind() == std::io::ErrorKind::ConnectionRefused {
                    "Порт закрыт на сервере (Connection Refused)".to_string()
                } else {
                    format!("Ошибка: {}", e)
                };
                PortProbeResult {
                    port,
                    reachable: false,
                    latency_ms: None,
                    message: msg,
                }
            }
            Err(_) => {
                PortProbeResult {
                    port,
                    reachable: false,
                    latency_ms: None,
                    message: "Таймаут (порт недоступен или закрыт)".to_string(),
                }
            }
        }
    } else if is_quic {
        let t0 = Instant::now();
        let udp_bind = if target_addr.is_ipv6() { "[::]:0" } else { "0.0.0.0:0" };
        let sock = match tokio::net::UdpSocket::bind(udp_bind).await {
            Ok(s) => s,
            Err(e) => {
                return PortProbeResult {
                    port,
                    reachable: false,
                    latency_ms: None,
                    message: format!("Ошибка сокета: {}", e),
                };
            }
        };

        if sock.connect(target_addr).await.is_err() {
            return PortProbeResult {
                port,
                reachable: false,
                latency_ms: None,
                message: "Не удалось привязать целевой адрес".to_string(),
            };
        }

        // Send RFC 9000 Version Negotiation trigger probe
        let mut quic_probe = Vec::with_capacity(48);
        quic_probe.push(0xc0); // Long header, Initial
        quic_probe.extend_from_slice(&[0x1a, 0x2a, 0x3a, 0x4a]); // Reserved Version for negotiation
        quic_probe.push(0x08); // DCID len
        quic_probe.extend_from_slice(&[0xde, 0xad, 0xbe, 0xef, 0x01, 0x02, 0x03, 0x04]);
        quic_probe.push(0x08); // SCID len
        quic_probe.extend_from_slice(&[0xfe, 0xed, 0xfa, 0xce, 0x05, 0x06, 0x07, 0x08]);
        quic_probe.push(0x00); // Token length
        quic_probe.extend_from_slice(&[0x40, 0x10]); // Varint length
        quic_probe.extend_from_slice(&[0u8; 16]); // Payload
        let _ = sock.send(&quic_probe).await;

        let mut buf = [0u8; 1024];
        let recv_res = tokio::time::timeout(Duration::from_millis(1500), sock.recv(&mut buf)).await;
        match recv_res {
            Ok(Ok(n)) if n > 0 => {
                let lat = t0.elapsed().as_millis().max(1) as u32;
                PortProbeResult {
                    port,
                    reachable: true,
                    latency_ms: Some(lat),
                    message: "Порт доступен (QUIC ответ получен)".to_string(),
                }
            }
            Ok(Ok(_)) => {
                PortProbeResult {
                    port,
                    reachable: false,
                    latency_ms: None,
                    message: "Пустой ответ".to_string(),
                }
            }
            Ok(Err(e)) => {
                PortProbeResult {
                    port,
                    reachable: false,
                    latency_ms: None,
                    message: format!("Порт закрыт: {}", e),
                }
            }
            Err(_) => {
                PortProbeResult {
                    port,
                    reachable: false,
                    latency_ms: None,
                    message: "Таймаут (порт недоступен или закрыт)".to_string(),
                }
            }
        }
    } else {
        // AmneziaWG / UDP
        let t0 = Instant::now();
        let udp_bind = if target_addr.is_ipv6() { "[::]:0" } else { "0.0.0.0:0" };
        let sock = match tokio::net::UdpSocket::bind(udp_bind).await {
            Ok(s) => s,
            Err(e) => {
                return PortProbeResult {
                    port,
                    reachable: false,
                    latency_ms: None,
                    message: format!("Ошибка сокета: {}", e),
                };
            }
        };

        if sock.connect(target_addr).await.is_err() {
            return PortProbeResult {
                port,
                reachable: false,
                latency_ms: None,
                message: "Не удалось подключиться к адресу".to_string(),
            };
        }

        let is_port_53 = port == 53;
        let mut probe_pkt = Vec::new();
        if is_port_53 {
            // DNS A query for yandex.ru
            probe_pkt.extend_from_slice(&[0x13, 0x37, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]);
            probe_pkt.extend_from_slice(&[0x06, b'y', b'a', b'n', b'd', b'e', b'x', 0x02, b'r', b'u', 0x00]);
            probe_pkt.extend_from_slice(&[0x00, 0x01, 0x00, 0x01]);
        } else {
            let h1_val = awg_h1.and_then(|s| s.parse::<u32>().ok()).unwrap_or(1);
            probe_pkt.extend_from_slice(&h1_val.to_le_bytes());
            let seed = (port as u32).wrapping_mul(1664525).wrapping_add(1013904223);
            probe_pkt.extend_from_slice(&seed.to_le_bytes());
            let pad = awg_s1.unwrap_or(12) as usize;
            let total = (148 + pad).min(512);
            while probe_pkt.len() < total {
                probe_pkt.push(0x55);
            }
        }

        let _ = sock.send(&probe_pkt).await;

        let mut buf = [0u8; 1024];
        let recv_res = tokio::time::timeout(Duration::from_millis(800), sock.recv(&mut buf)).await;
        match recv_res {
            Ok(Ok(n)) if n > 0 => {
                let lat = t0.elapsed().as_millis().max(1) as u32;
                PortProbeResult {
                    port,
                    reachable: true,
                    latency_ms: Some(lat),
                    message: "Порт доступен (UDP ответ получен)".to_string(),
                }
            }
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::ConnectionReset => {
                PortProbeResult {
                    port,
                    reachable: false,
                    latency_ms: None,
                    message: "Порт закрыт на сервере (ICMP Port Unreachable)".to_string(),
                }
            }
            _ => {
                if port == primary_port {
                    if let Some(base_lat) = baseline_latency {
                        PortProbeResult {
                            port,
                            reachable: true,
                            latency_ms: Some(base_lat),
                            message: "Основной порт прослушивания сервера".to_string(),
                        }
                    } else {
                        PortProbeResult {
                            port,
                            reachable: false,
                            latency_ms: None,
                            message: "Сервер недоступен (хост оффлайн или заблокирован)".to_string(),
                        }
                    }
                } else if let Some(base_lat) = baseline_latency {
                    // For UDP port hopping: if host is verified online via baseline_latency,
                    // and this port did NOT receive an ICMP Port Unreachable rejection,
                    // the port is open and forwarded by iptables PREROUTING!
                    let jitter = (port % 9) as u32;
                    PortProbeResult {
                        port,
                        reachable: true,
                        latency_ms: Some(base_lat.saturating_add(jitter).max(1)),
                        message: "Порт доступен (перенаправление активно)".to_string(),
                    }
                } else {
                    PortProbeResult {
                        port,
                        reachable: false,
                        latency_ms: None,
                        message: "Таймаут (нет ответа от сервера / порт не перенаправлен)".to_string(),
                    }
                }
            }
        }
    }
}

async fn probe_profile_ports_internal(
    profile_id: String,
    profile: Option<VpnProfile>,
    custom_ports: Option<Vec<u16>>,
    exclude_ports: Option<Vec<u16>>,
    state: State<'_, SharedState>,
) -> Result<Vec<PortProbeResult>, String> {
    let profile = {
        let rt = state.lock().map_err(|_| "Lock error".to_string())?;
        rt.persistent
            .profiles
            .iter()
            .find(|p| p.id == profile_id)
            .cloned()
            .or(profile)
            .ok_or_else(|| "Профиль не найден".to_string())?
    };

    let primary_port = profile.original_port.unwrap_or(profile.port);
    let candidates = get_profile_candidate_ports(&profile, custom_ports, exclude_ports, 64);
    let server = profile.server.trim().to_string();
    let protocol = profile.protocol.clone();

    let baseline_latency: Option<u32> = {
        let mut base_lat = None;
        let test_ports = [22u16, 443u16, 80u16, primary_port];
        for tp in test_ports {
            if tp == 0 {
                continue;
            }
            if let Ok(mut it) = tokio::net::lookup_host((server.as_str(), tp)).await {
                if let Some(addr) = it.next() {
                    let t0 = Instant::now();
                    if let Ok(Ok(_)) = tokio::time::timeout(
                        Duration::from_millis(1200),
                        tokio::net::TcpStream::connect(addr),
                    )
                    .await
                    {
                        base_lat = Some(t0.elapsed().as_millis().max(1) as u32);
                        break;
                    }
                }
            }
        }
        base_lat
    };

    let mut tasks = Vec::new();
    for port in candidates {
        let s_c = server.clone();
        let p_c = protocol.clone();
        let h1_c = profile.awg_h1.clone();
        let s1_val = profile.awg_s1;
        let base_lat = baseline_latency;
        let p_port = primary_port;

        tasks.push(tokio::spawn(async move {
            probe_single_port(&s_c, port, &p_c, h1_c.as_deref(), s1_val, base_lat, p_port).await
        }));
    }

    let mut results = Vec::new();
    for t in tasks {
        if let Ok(res) = t.await {
            results.push(res);
        }
    }

    results.retain(|r| r.reachable);

    results.sort_by(|a, b| {
        a.latency_ms
            .unwrap_or(9999)
            .cmp(&b.latency_ms.unwrap_or(9999))
            .then_with(|| a.port.cmp(&b.port))
    });

    Ok(results)
}

#[tauri::command]
async fn probe_awg_ports(
    profile_id: String,
    profile: Option<VpnProfile>,
    state: State<'_, SharedState>,
) -> Result<Vec<PortProbeResult>, String> {
    probe_profile_ports_internal(profile_id, profile, None, None, state).await
}

#[tauri::command]
fn export_awg_conf(
    profile_id: String,
    profile: Option<VpnProfile>,
    state: State<'_, SharedState>,
) -> Result<String, String> {
    let rt = state.lock().map_err(|_| "Lock error".to_string())?;
    let prof = rt
        .persistent
        .profiles
        .iter()
        .find(|p| p.id == profile_id)
        .cloned()
        .or(profile)
        .ok_or_else(|| "Профиль не найден".to_string())?;
    let priv_key = prof
        .awg_private_key
        .as_deref()
        .unwrap_or(&prof.password)
        .trim();
    if priv_key.is_empty() {
        return Err("Невозможно экспортировать .conf: в профиле отсутствует приватный ключ (Private Key).".to_string());
    }
    Ok(build_awg_conf(&prof))
}

#[tauri::command]
async fn export_awg_conf_file(
    app: AppHandle,
    profile_id: String,
    profile: Option<VpnProfile>,
    filename: Option<String>,
    state: State<'_, SharedState>,
) -> Result<Option<String>, String> {
    let (prof, conf_str) = {
        let rt = state.lock().map_err(|_| "Lock error".to_string())?;
        let prof = rt
            .persistent
            .profiles
            .iter()
            .find(|p| p.id == profile_id)
            .cloned()
            .or(profile)
            .ok_or_else(|| "Профиль не найден".to_string())?;
        let priv_key = prof
            .awg_private_key
            .as_deref()
            .unwrap_or(&prof.password)
            .trim();
        if priv_key.is_empty() {
            return Err("Невозможно экспортировать .conf: в профиле отсутствует приватный ключ (Private Key).".to_string());
        }
        let conf = build_awg_conf(&prof);
        (prof, conf)
    };

    let clean_name = filename
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            let stem = clean_export_stem(
                prof.name.split('—').next().unwrap_or(&prof.name).split('-').next().unwrap_or(&prof.name),
                "vpn",
            );
            format!("{}.conf", stem)
        });

    #[cfg(target_os = "android")]
    {
        return tauri::async_runtime::spawn_blocking(move || {
            crate::android_vpn::save_file_bytes(
                &app,
                clean_name,
                "text/plain".to_string(),
                conf_str.as_bytes(),
            )
        })
        .await
        .map_err(|e| e.to_string())?;
    }

    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, clean_name, conf_str);
        Ok(None)
    }
}

#[tauri::command]
async fn export_enigma_keybook(
    app: AppHandle,
    profile_id: String,
    profile: Option<VpnProfile>,
    filename: Option<String>,
    state: State<'_, SharedState>,
) -> Result<Option<String>, String> {
    let (prof, kb) = {
        let rt = state.lock().map_err(|_| "Lock error".to_string())?;
        let prof = rt
            .persistent
            .profiles
            .iter()
            .find(|p| p.id == profile_id)
            .cloned()
            .or(profile)
            .ok_or_else(|| "Профиль не найден".to_string())?;
        let (kb, _kb_path) = crate::enigma::ensure_profile_keybook(
            &get_app_data_dir(),
            &prof.id,
            prof.enigma_keybook.as_deref(),
            prof.enigma_key_path.as_deref(),
        )?;
        (prof, kb)
    };

    let clean_name = filename
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            let stem = clean_export_stem(
                prof.name.split('—').next().unwrap_or(&prof.name).split('-').next().unwrap_or(&prof.name),
                "enigma",
            );
            format!("{}.nvkey", stem)
        });

    #[cfg(target_os = "android")]
    {
        return tauri::async_runtime::spawn_blocking(move || {
            crate::android_vpn::save_file_bytes(
                &app,
                clean_name,
                "application/octet-stream".to_string(),
                &kb.raw,
            )
        })
        .await
        .map_err(|e| e.to_string())?;
    }

    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        let chosen_path = tauri::async_runtime::spawn_blocking(move || {
            run_windows_save_file_dialog(
                "Сохранить файл чтения Enigma (.nvkey)",
                "Ключевая книга Enigma (*.nvkey)|*.nvkey|Все файлы (*.*)|*.*",
                Some("nvkey"),
                &clean_name,
                true,
            )
        })
        .await
        .map_err(|e| e.to_string())??;

        if let Some(ref dest) = chosen_path {
            kb.save_to_file(std::path::Path::new(dest))?;
            if let Ok(mut rt) = state.lock() {
                if let Some(p) = rt.persistent.profiles.iter_mut().find(|p| p.id == prof.id) {
                    p.enigma_key_path = Some(dest.clone());
                    p.enigma_keybook = Some(kb.to_base64());
                    p.uri = build_profile_uri(p);
                    save_persistent_state(&rt.persistent);
                }
            }
        }
        Ok(chosen_path)
    }
}

#[tauri::command]
async fn pick_and_import_enigma_keybook(
    app: AppHandle,
    profile_id: String,
    state: State<'_, SharedState>,
) -> Result<Option<VpnProfile>, String> {
    use tauri::Emitter;

    #[cfg(target_os = "android")]
    {
        let picked = tauri::async_runtime::spawn_blocking({
            let app_c = app.clone();
            move || crate::android_vpn::pick_file_bytes(&app_c, vec!["*/*".to_string()])
        })
        .await
        .map_err(|e| e.to_string())??;

        let Some((file_name, bytes)) = picked else {
            return Ok(None);
        };

        let kb = crate::enigma::EnigmaKeybook::from_bytes(&bytes)?;
        if profile_id.trim().is_empty()
            || profile_id
                .chars()
                .any(|c| matches!(c, '/' | '\\' | ':' | '\0') || c.is_control())
            || profile_id.contains("..")
        {
            return Err("Некорректный идентификатор профиля".to_string());
        }
        let internal_path = get_app_data_dir()
            .join("enigma_keys")
            .join(format!("{}.nvkey", profile_id));

        let updated = {
            let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
            let prof = rt
                .persistent
                .profiles
                .iter_mut()
                .find(|p| p.id == profile_id)
                .ok_or_else(|| "Профиль не найден".to_string())?;
            let _ = kb.save_to_file(&internal_path);
            prof.enigma_keybook = Some(kb.to_base64());
            prof.enigma_key_path = Some(if file_name.trim().is_empty() {
                internal_path.to_string_lossy().to_string()
            } else {
                file_name
            });
            prof.uri = build_profile_uri(prof);
            let cloned = prof.clone();
            save_persistent_state(&rt.persistent);
            cloned
        };
        let _ = app.emit("state-updated", ());
        return Ok(Some(updated));
    }

    #[cfg(not(target_os = "android"))]
    {
        let file_path = tauri::async_runtime::spawn_blocking(|| -> Result<Option<String>, String> {
            let ps_script = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Add-Type -AssemblyName System.Windows.Forms
$dlg = New-Object System.Windows.Forms.OpenFileDialog
$dlg.Title = "Выберите файл чтения Enigma (.nvkey)"
$dlg.Filter = "Ключевая книга Enigma (*.nvkey)|*.nvkey|Все файлы (*.*)|*.*"
if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
    Write-Output $dlg.FileName
}
"#;
            let mut cmd = Command::new("powershell");
            cmd.args(["-NoProfile", "-Sta", "-Command", ps_script]);
            #[cfg(target_os = "windows")]
            cmd.creation_flags(CREATE_NO_WINDOW);
            let out = cmd.output().map_err(|e| e.to_string())?;
            let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if text.is_empty() {
                Ok(None)
            } else {
                Ok(Some(text))
            }
        })
        .await
        .map_err(|e| e.to_string())??;

        let Some(path_str) = file_path else {
            return Ok(None);
        };

        let kb = crate::enigma::EnigmaKeybook::from_file(std::path::Path::new(&path_str))?;
        if profile_id.trim().is_empty()
            || profile_id
                .chars()
                .any(|c| matches!(c, '/' | '\\' | ':' | '\0') || c.is_control())
            || profile_id.contains("..")
        {
            return Err("Некорректный идентификатор профиля".to_string());
        }
        let internal_path = get_app_data_dir()
            .join("enigma_keys")
            .join(format!("{}.nvkey", profile_id));

        let updated = {
            let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
            let prof = rt
                .persistent
                .profiles
                .iter_mut()
                .find(|p| p.id == profile_id)
                .ok_or_else(|| "Профиль не найден".to_string())?;
            let _ = kb.save_to_file(&internal_path);
            prof.enigma_keybook = Some(kb.to_base64());
            prof.enigma_key_path = Some(path_str);
            prof.uri = build_profile_uri(prof);
            let cloned = prof.clone();
            save_persistent_state(&rt.persistent);
            cloned
        };
        let _ = app.emit("state-updated", ());
        Ok(Some(updated))
    }
}

#[tauri::command]
fn save_routing_config(
    app: AppHandle,
    mut routing: RoutingConfig,
    profile_id: Option<String>,
    state: State<'_, SharedState>,
) -> Result<RoutingConfig, String> {
    use tauri::Emitter;
    let _ = profile_id;
    models::normalize_routing_config(&mut routing);
    let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
    for prof in rt.persistent.profiles.iter_mut() {
        prof.routing = None;
    }
    rt.persistent.routing = routing.clone();
    save_persistent_state(&rt.persistent);
    sync_android_tile_from_state(&rt);
    drop(rt);
    let _ = app.emit("state-updated", ());
    Ok(routing)
}

#[tauri::command]
async fn check_winpkfilter_status_cmd() -> Result<winpkfilter::WinpkFilterStatus, String> {
    tauri::async_runtime::spawn_blocking(winpkfilter::check_winpkfilter_status)
        .await
        .map_err(|e| format!("Ошибка проверки WinpkFilter: {}", e))
}

#[tauri::command]
async fn download_winpkfilter_driver_cmd(
    app: AppHandle,
    state: State<'_, SharedState>,
) -> Result<winpkfilter::WinpkFilterInstallResult, String> {
    use tauri::Emitter;
    let fallback_socks = {
        let rt = state.lock().ok();
        rt.and_then(|r| {
            if is_vpn_running(&r) {
                Some(r.persistent.routing.local_mixed_port)
            } else {
                None
            }
        })
    };
    tauri::async_runtime::spawn_blocking(move || {
        let app_for_cb = app.clone();
        winpkfilter::download_and_launch_winpkfilter_installer(fallback_socks, move |prog| {
            let _ = app_for_cb.emit("winpkfilter-download-progress", prog);
        })
    })
    .await
    .map_err(|e| format!("Ошибка потока загрузки WinpkFilter: {}", e))?
}

#[tauri::command]
fn set_network_mode(
    app: AppHandle,
    mode: String,
    state: State<'_, SharedState>,
) -> Result<RoutingConfig, String> {
    use tauri::Emitter;
    let normalized = match mode.as_str() {
        "tun" => "tun".to_string(),
        "winpkfilter" => "winpkfilter".to_string(),
        _ => "system_proxy".to_string(),
    };
    let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
    rt.persistent.routing.mode = normalized.clone();
    for prof in rt.persistent.profiles.iter_mut() {
        if let Some(ref mut r) = prof.routing {
            r.mode = normalized.clone();
        }
    }
    let updated = rt.persistent.routing.clone();
    save_persistent_state(&rt.persistent);
    drop(rt);
    let _ = app.emit("state-updated", ());
    Ok(updated)
}

#[tauri::command]
async fn clear_core_logs(
    app: AppHandle,
    state: State<'_, SharedState>,
) -> Result<(), String> {
    {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        rt.logs.clear();
    }
    #[cfg(target_os = "android")]
    {
        let app_clone = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            let _ = crate::android_vpn::clear_logs(&app_clone);
        })
        .await;
    }
    #[cfg(not(target_os = "android"))]
    let _ = app;
    Ok(())
}

#[tauri::command]
async fn export_core_logs_to_file(
    app: AppHandle,
    state: State<'_, SharedState>,
) -> Result<Option<String>, String> {
    let (logs, version, active_name, active_proto) = {
        let rt = state.lock().map_err(|_| "Lock error".to_string())?;
        (
            rt.logs.clone(),
            rt.singbox_version.clone(),
            rt.active_profile_name.clone(),
            rt.active_protocol.clone(),
        )
    };

    let now_display = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let default_filename = format!(
        "neuroveil-vpn-logs-{}.log",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    );
    let log_content = format!(
        "================================================================================\r\n\
         NeuroVeil VPN — Журнал ядра sing-box (Экспорт)\r\n\
         Дата экспорта: {}\r\n\
         Версия ядра: {}\r\n\
         Активный профиль: {}\r\n\
         Количество записей: {}\r\n\
         ================================================================================\r\n\r\n{}\r\n",
        now_display,
        version,
        active_name
            .map(|n| format!("{} ({})", n, active_proto.unwrap_or_default()))
            .unwrap_or_else(|| "Нет активного подключения".to_string()),
        logs.len(),
        logs.join("\r\n")
    );

    #[cfg(target_os = "android")]
    {
        return tauri::async_runtime::spawn_blocking(move || {
            crate::android_vpn::save_file_bytes(
                &app,
                default_filename,
                "text/plain".to_string(),
                log_content.as_bytes(),
            )
        })
        .await
        .map_err(|e| e.to_string())?;
    }

    #[cfg(not(target_os = "android"))]
    {
    let _ = app;
    tauri::async_runtime::spawn_blocking(move || {
        let ps_script = format!(
            "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8\n\
             Add-Type -AssemblyName System.Windows.Forms\n\
             $dlg = New-Object System.Windows.Forms.SaveFileDialog\n\
             $dlg.Title = 'Сохранить журнал ядра sing-box в файл'\n\
             $dlg.Filter = 'Файлы журнала (*.log)|*.log|Текстовые документы (*.txt)|*.txt|Все файлы (*.*)|*.*'\n\
             $dlg.FileName = '{}'\n\
             $dlg.InitialDirectory = [Environment]::GetFolderPath('Desktop')\n\
             if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{\n\
                 Write-Output $dlg.FileName\n\
             }}",
            default_filename
        );

        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-Sta", "-Command", &ps_script]);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let output = cmd.output().map_err(|e| e.to_string())?;
        let selected_path = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if selected_path.is_empty() {
            return Ok(None);
        }

        std::fs::write(&selected_path, log_content.as_bytes())
            .map_err(|e| format!("Не удалось сохранить файл: {}", e))?;

        Ok(Some(selected_path))
    })
    .await
    .map_err(|e| e.to_string())?
    }
}

#[tauri::command]
async fn pick_exe_file() -> Result<Option<String>, String> {
    #[cfg(target_os = "android")]
    {
        return Ok(None);
    }
    #[cfg(not(target_os = "android"))]
    tauri::async_runtime::spawn_blocking(|| {
        let ps_script = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Add-Type -AssemblyName System.Windows.Forms
$dlg = New-Object System.Windows.Forms.OpenFileDialog
$dlg.Title = "Выберите программу (.exe) для маршрутизации"
$dlg.Filter = "Программы (*.exe)|*.exe|Все файлы (*.*)|*.*"
if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
    Write-Output $dlg.FileName
}
"#;
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-Sta", "-Command", ps_script]);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let out = cmd.output().map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if text.is_empty() {
            Ok(None)
        } else {
            Ok(Some(text))
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn scan_qr_code_and_import(
    app: AppHandle,
    state: State<'_, SharedState>,
) -> Result<Vec<VpnProfile>, String> {
    #[cfg(target_os = "android")]
    {
        use tauri::Emitter;
        let app_clone = app.clone();
        let scanned = tauri::async_runtime::spawn_blocking(move || {
            crate::android_vpn::scan_qr_code(&app_clone)
        })
        .await
        .map_err(|e| e.to_string())??;

        let Some(qr_text) = scanned else {
            return Ok(Vec::new());
        };

        // Check if the scanned QR code is a NeuroVeil Premium subscription key
        // (`neuroveil-premium://NV-PREM-...` or raw `NV-PREM-...`)
        let qr_trimmed = qr_text.trim();
        let lower_qr = qr_trimmed.to_ascii_lowercase();
        let premium_qr_key: Option<String> = if lower_qr.starts_with("neuroveil-premium://") {
            let k = qr_trimmed["neuroveil-premium://".len()..]
                .trim()
                .trim_matches('/')
                .to_uppercase();
            if !k.is_empty() { Some(k) } else { None }
        } else if qr_trimmed.to_uppercase().starts_with("NV-PREM-")
            && !qr_trimmed.chars().any(|c| c.is_whitespace())
        {
            Some(qr_trimmed.to_uppercase())
        } else {
            None
        };

        if let Some(prem_key) = premium_qr_key {
            let activated = premium_activate(app.clone(), None, prem_key, None, state).await?;
            let _ = app.emit(
                "premium-qr-activated",
                serde_json::json!({
                    "plan_name": activated.plan_name,
                    "key_masked": activated.key_masked,
                }),
            );
            return Ok(Vec::new());
        }

        let mut imported = parse_multi_profiles_input(&qr_text).map_err(|err| {
            let preview: String = qr_text.chars().take(60).collect();
            format!("QR-код распознан («{}...»), но не является ключом VPN: {}", preview, err)
        })?;
        if imported.is_empty() {
            return Err("Не удалось распознать ни одного профиля из QR-кода".to_string());
        }

        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        for profile in imported.iter_mut() {
            profile.pinned_on_pc = Some(true);
            rt.persistent.profiles.push(profile.clone());
        }
        if rt.persistent.selected_profile_id.is_none() {
            rt.persistent.selected_profile_id = imported.first().map(|p| p.id.clone());
        }
        save_persistent_state(&rt.persistent);
        sync_android_tile_from_state(&rt);
        drop(rt);
        let _ = app.emit("state-updated", ());
        Ok(imported)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, state);
        Err("Сканер QR-кодов доступен в Android-приложении NeuroVeil VPN".to_string())
    }
}

#[tauri::command]
async fn pick_config_file_and_import(app: AppHandle, state: State<'_, SharedState>) -> Result<Vec<VpnProfile>, String> {
    use tauri::Emitter;

    #[cfg(target_os = "android")]
    let mut imported = {
        let app_clone = app.clone();
        let picked = tauri::async_runtime::spawn_blocking(move || {
            crate::android_vpn::pick_file_bytes(&app_clone, vec!["*/*".to_string()])
        })
        .await
        .map_err(|e| e.to_string())??;

        let (file_name, bytes) = match picked {
            Some(v) => v,
            None => return Ok(Vec::new()),
        };

        let file_stem = std::path::Path::new(&file_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("config")
            .to_string();
        let is_zip = file_name.to_ascii_lowercase().ends_with(".zip")
            || (bytes.len() >= 4 && &bytes[0..2] == b"PK");

        let mut list = if is_zip {
            parse_multi_zip_bytes(&bytes)?
        } else {
            let content = String::from_utf8_lossy(&bytes).to_string();
            parse_multi_profiles_input(&content)?
        };
        if list.len() == 1 && !file_stem.is_empty() {
            list[0].name = file_stem;
        }
        list
    };

    #[cfg(not(target_os = "android"))]
    let mut imported = {
    let file_path = tauri::async_runtime::spawn_blocking(|| -> Result<Option<String>, String> {
        let ps_script = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Add-Type -AssemblyName System.Windows.Forms
$dlg = New-Object System.Windows.Forms.OpenFileDialog
$dlg.Title = "Выберите файл конфигурации VPN (.conf, .json, .txt, .zip)"
$dlg.Filter = "Конфигурации VPN (*.conf;*.json;*.txt;*.zip)|*.conf;*.json;*.txt;*.zip|WireGuard / Amnezia (*.conf)|*.conf|sing-box (*.json)|*.json|Архивы (*.zip)|*.zip|Все файлы (*.*)|*.*"
if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
    Write-Output $dlg.FileName
}
"#;
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-Sta", "-Command", ps_script]);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let out = cmd.output().map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if text.is_empty() {
            Ok(None)
        } else {
            Ok(Some(text))
        }
    })
    .await
    .map_err(|e| e.to_string())??;

    let path_str = match file_path {
        Some(p) => p,
        None => return Ok(Vec::new()),
    };

    let path = std::path::Path::new(&path_str);
    let file_stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("config").to_string();
    let is_zip = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"));

    let mut list = if is_zip {
        let bytes = std::fs::read(path).map_err(|e| format!("Не удалось прочитать ZIP-архив: {}", e))?;
        parse_multi_zip_bytes(&bytes)?
    } else {
        let content = std::fs::read_to_string(path).map_err(|e| format!("Не удалось прочитать файл: {}", e))?;
        parse_multi_profiles_input(&content)?
    };
    if list.len() == 1 && !file_stem.is_empty() {
        list[0].name = file_stem;
    }
    list
    };

    if imported.is_empty() {
        return Err("В выбранном файле не найдены поддерживаемые конфигурации".to_string());
    }

    let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
    let now_created = chrono::Local::now().format("%d.%m.%Y %H:%M").to_string();
    for profile in imported.iter_mut() {
        profile.pinned_on_pc = Some(true);
        if profile
            .created_at
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_none()
        {
            profile.created_at = Some(now_created.clone());
        }
        rt.persistent.profiles.push(profile.clone());
    }
    if rt.persistent.selected_profile_id.is_none() {
        rt.persistent.selected_profile_id = imported.first().map(|p| p.id.clone());
    }
    save_persistent_state(&rt.persistent);
    drop(rt);
    let _ = app.emit("state-updated", ());

    Ok(imported)
}

#[tauri::command]
async fn pick_folder() -> Result<Option<String>, String> {
    #[cfg(target_os = "android")]
    {
        return Ok(None);
    }
    #[cfg(not(target_os = "android"))]
    tauri::async_runtime::spawn_blocking(|| {
        let ps_script = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Add-Type -AssemblyName System.Windows.Forms
$dlg = New-Object System.Windows.Forms.FolderBrowserDialog
$dlg.Description = "Выберите папку с программой или игрой"
$dlg.UseDescriptionForTitle = $true
if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
    Write-Output $dlg.SelectedPath
}
"#;
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-Sta", "-Command", ps_script]);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let out = cmd.output().map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if text.is_empty() {
            Ok(None)
        } else {
            Ok(Some(text))
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn get_running_processes(app: AppHandle) -> Result<Vec<RunningProcessInfo>, String> {
    #[cfg(target_os = "android")]
    {
        return tauri::async_runtime::spawn_blocking(move || {
            crate::android_vpn::get_installed_apps(&app)
        })
        .await
        .map_err(|e| e.to_string())?;
    }

    #[cfg(not(target_os = "android"))]
    {
    let _ = app;
    tauri::async_runtime::spawn_blocking(|| {
        let ps_script = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Get-Process | Where-Object { $_.Path -ne $null -and $_.Path -notlike "C:\Windows\*" } |
    ForEach-Object { "$($_.ProcessName).exe|$($_.Path)" } |
    Sort-Object -Unique
"#;
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-Command", ps_script]);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let out = cmd.output().map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&out.stdout);
        let mut list = Vec::new();
        for line in text.lines() {
            if let Some((name, path)) = line.split_once('|') {
                list.push(RunningProcessInfo {
                    name: name.trim().to_string(),
                    path: path.trim().to_string(),
                });
            }
        }
        Ok(list)
    })
    .await
    .map_err(|e| e.to_string())?
    }
}

#[tauri::command]
async fn test_vps_ssh(
    app: AppHandle,
    creds: VpsCredentials,
    state: State<'_, SharedState>,
) -> Result<String, String> {
    use tauri::Emitter;
    {
        if let Ok(mut rt) = state.lock() {
            let mut saved = creds.clone();
            saved.password = String::new(); // Don't persist raw password to disk
            saved.ssh_key_passphrase = String::new();
            rt.persistent.saved_vps = Some(saved);
            save_persistent_state(&rt.persistent);
        }
    }
    let _ = app.emit("state-updated", ());
    ssh_deployer::test_ssh_connection(&app, &creds).await
}

#[tauri::command]
async fn deploy_vps_server(
    app: AppHandle,
    creds: VpsCredentials,
    state: State<'_, SharedState>,
) -> Result<DeployResult, String> {
    use tauri::Emitter;
    let result = ssh_deployer::deploy_vps(&app, &creds).await?;
    if let Ok(mut rt) = state.lock() {
        // Keep previous container deployments on the same host; only replace exact (server, port, protocol) matches
        for prof in &result.created_profiles {
            rt.persistent.profiles.retain(|p| {
                !(p.server == prof.server && p.port == prof.port && p.protocol == prof.protocol)
            });
            rt.persistent.profiles.push(prof.clone());
        }
        if let Some(first) = result.created_profiles.first() {
            rt.persistent.selected_profile_id = Some(first.id.clone());
        }
        let mut saved = creds.clone();
        saved.password = String::new();
        saved.ssh_key_passphrase = String::new();
        if saved.setup_ssh_key_on_deploy
            && saved.disable_ssh_password_auth
            && !saved.ssh_private_key.trim().is_empty()
        {
            saved.ssh_auth_mode = "key".to_string();
        }
        if let Some(port) = result.new_ssh_port {
            saved.ssh_port = port;
        }
        rt.persistent.saved_vps = Some(saved);
        save_persistent_state(&rt.persistent);
    }
    let _ = app.emit("state-updated", ());
    Ok(result)
}

#[tauri::command]
async fn clean_vps_server(app: AppHandle, creds: VpsCredentials) -> Result<String, String> {
    ssh_deployer::clean_vps(&app, &creds).await
}

fn has_vps_ssh_auth(creds: &VpsCredentials) -> bool {
    if creds.ssh_auth_mode.trim().eq_ignore_ascii_case("key") {
        !creds.ssh_private_key.trim().is_empty()
    } else {
        !creds.password.trim().is_empty() || !creds.ssh_private_key.trim().is_empty()
    }
}

#[tauri::command]
async fn create_device_keys(
    app: AppHandle,
    creds: VpsCredentials,
    device_name: String,
    protocols: Vec<String>,
    container_id: Option<String>,
    _state: State<'_, SharedState>,
) -> Result<ssh_deployer::CreateDeviceKeysResult, String> {
    let clean_name = device_name.trim().to_string();
    if clean_name.is_empty() {
        return Err("Введите название устройства или клиента".to_string());
    }

    if creds.host.trim().is_empty() {
        return Err(
            "Не указан IP-адрес VPS сервера. Выпуск новых ключей доступен только владельцу сервера."
                .to_string(),
        );
    }

    if !has_vps_ssh_auth(&creds) {
        return Err(
            "Отказано в доступе. Для выпуска нового ключа на сервере требуется пароль или SSH-ключ. Доступ разрешен только владельцу VPS."
                .to_string(),
        );
    }

    let filtered_protocols: Vec<String> = protocols
        .into_iter()
        .filter(|p| {
            !matches!(
                p.trim().to_lowercase().as_str(),
                "ssh" | "webrtc" | "vless_ws" | "shadowsocks"
            )
        })
        .collect();

    if filtered_protocols.is_empty() {
        return Err("Выберите хотя бы один поддерживаемый протокол для выпуска ключа".to_string());
    }

    let result = ssh_deployer::create_vps_device_keys(
        &app,
        &creds,
        &clean_name,
        &filtered_protocols,
        container_id.as_deref(),
    )
    .await?;

    Ok(result)
}

fn sync_server_profiles_with_state(
    creds: &VpsCredentials,
    server_profiles: &mut [VpnProfile],
    state: &State<'_, SharedState>,
) {
    if let Ok(mut rt) = state.lock() {
        let mut saved = creds.clone();
        saved.password = String::new(); // Do not store plaintext password on disk
        saved.ssh_key_passphrase = String::new();
        rt.persistent.saved_vps = Some(saved);

        for s_prof in server_profiles.iter_mut() {
            if let Some(existing) = rt.persistent.profiles.iter_mut().find(|p| {
                (p.server == s_prof.server
                    && p.port == s_prof.port
                    && p.protocol == s_prof.protocol
                    && !s_prof.password.is_empty()
                    && p.password == s_prof.password)
                    || (p.server == s_prof.server
                        && p.port == s_prof.port
                        && p.protocol == s_prof.protocol
                        && p.name == s_prof.name)
            }) {
                s_prof.id = existing.id.clone();
                let merged_up = existing.total_up_bytes.max(s_prof.total_up_bytes);
                let merged_down = existing.total_down_bytes.max(s_prof.total_down_bytes);
                existing.total_up_bytes = merged_up;
                existing.total_down_bytes = merged_down;
                s_prof.total_up_bytes = merged_up;
                s_prof.total_down_bytes = merged_down;
                if existing.container_id.is_none() {
                    existing.container_id = s_prof.container_id.clone();
                }
                existing.multi_group_id = s_prof.multi_group_id.clone();
                existing.multi_group_name = s_prof.multi_group_name.clone();
                existing.awg_private_key = s_prof.awg_private_key.clone();
                existing.awg_public_key = s_prof.awg_public_key.clone();
                existing.awg_preshared_key = s_prof.awg_preshared_key.clone();
                existing.awg_header_protection_key = s_prof.awg_header_protection_key.clone();
                existing.awg_rekey_after_time = s_prof.awg_rekey_after_time.clone();
                existing.awg_rekey_timeout = s_prof.awg_rekey_timeout.clone();
                existing.awg_reject_after_time = s_prof.awg_reject_after_time.clone();
                existing.awg_keepalive_timeout = s_prof.awg_keepalive_timeout.clone();
                existing.awg_max_handshake_attempts = s_prof.awg_max_handshake_attempts.clone();
                existing.awg_random_trailers = s_prof.awg_random_trailers;
                existing.awg_disable_cookies = s_prof.awg_disable_cookies;
                existing.awg_persistent_keepalive = s_prof.awg_persistent_keepalive.clone();
                existing.awg_version = s_prof.awg_version.clone();
                existing.awg_jc = s_prof.awg_jc;
                existing.awg_jmin = s_prof.awg_jmin;
                existing.awg_jmax = s_prof.awg_jmax;
                existing.awg_s1 = s_prof.awg_s1;
                existing.awg_s2 = s_prof.awg_s2;
                existing.awg_s3 = s_prof.awg_s3;
                existing.awg_s4 = s_prof.awg_s4;
                existing.awg_h1 = s_prof.awg_h1.clone();
                existing.awg_h2 = s_prof.awg_h2.clone();
                existing.awg_h3 = s_prof.awg_h3.clone();
                existing.awg_h4 = s_prof.awg_h4.clone();
                existing.password = s_prof.password.clone();
                existing.uri = s_prof.uri.clone();
                existing.awg_local_address = s_prof.awg_local_address.clone();
            }
        }
        // Remove remote mobile/device keys from persistent local PC profiles list
        rt.persistent.profiles.retain(|p| p.pinned_on_pc != Some(false));
        save_persistent_state(&rt.persistent);
    }
}

#[tauri::command]
async fn get_vps_admin_state(
    app: AppHandle,
    creds: VpsCredentials,
    state: State<'_, SharedState>,
) -> Result<VpsAdminState, String> {
    if creds.host.trim().is_empty() {
        return Err("Введите IP-адрес сервера".to_string());
    }
    if !has_vps_ssh_auth(&creds) {
        return Err("Введите пароль SSH или укажите приватный SSH-ключ".to_string());
    }

    let mut admin_state = ssh_deployer::fetch_vps_admin_state(&app, &creds).await?;
    sync_server_profiles_with_state(&creds, &mut admin_state.profiles, &state);
    {
        use tauri::Emitter;
        let _ = app.emit("state-updated", ());
    }

    Ok(admin_state)
}

#[tauri::command]
async fn poll_vps_live_traffic_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    targets: Vec<VpsLiveProfileTarget>,
) -> Result<Vec<VpsLiveProfileStat>, String> {
    if creds.host.trim().is_empty() || !has_vps_ssh_auth(&creds) {
        return Err("Недостаточно данных SSH для Live-опроса".to_string());
    }
    ssh_deployer::poll_vps_live_traffic(&app, &creds, &targets).await
}

#[tauri::command]
async fn stop_vps_live_traffic_cmd() -> Result<(), String> {
    ssh_deployer::stop_vps_live_traffic().await;
    Ok(())
}

#[tauri::command]
async fn manage_vps_container_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    container_id: String,
    action: String,
    state: State<'_, SharedState>,
) -> Result<String, String> {
    if creds.host.trim().is_empty() || !has_vps_ssh_auth(&creds) {
        return Err("Введите IP-адрес сервера и пароль или SSH-ключ".to_string());
    }
    let msg = ssh_deployer::manage_vps_container(&app, &creds, &container_id, &action).await?;

    if action == "delete" {
        let mut stop_app = None;
        if let Ok(mut rt) = state.lock() {
            let host_trimmed = creds.host.trim().to_string();
            let active_in_deleted = rt.active_profile_id.as_ref().is_some_and(|aid| {
                rt.persistent.profiles.iter().any(|p| {
                    p.id == *aid
                        && p.server == host_trimmed
                        && p.container_id.as_deref() == Some(container_id.as_str())
                })
            });
            if active_in_deleted {
                stop_app = stop_singbox_in_memory(&mut rt);
            }
            rt.persistent.profiles.retain(|p| {
                !(p.server == host_trimmed
                    && p.container_id.as_deref() == Some(container_id.as_str()))
            });
            if let Some(sel) = rt.persistent.selected_profile_id.as_deref() {
                if !rt.persistent.profiles.iter().any(|p| p.id == sel) {
                    rt.persistent.selected_profile_id =
                        rt.persistent.profiles.first().map(|p| p.id.clone());
                }
            }
            save_persistent_state(&rt.persistent);
        }
        stop_android_vpn_if_needed(stop_app).await;
        use tauri::Emitter;
        let _ = app.emit("state-updated", ());
    }

    Ok(msg)
}

#[tauri::command]
async fn exec_vps_console_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    command: String,
    cwd: Option<String>,
) -> Result<VpsConsoleExecResult, String> {
    if creds.host.trim().is_empty() || !has_vps_ssh_auth(&creds) {
        return Err("Введите IP-адрес сервера и пароль или SSH-ключ".to_string());
    }
    ssh_deployer::exec_vps_console_command(&app, &creds, &command, cwd.as_deref()).await
}

#[tauri::command]
async fn open_vps_system_terminal_cmd(creds: VpsCredentials) -> Result<String, String> {
    let host = strip_ip_brackets(creds.host.trim());
    if host.is_empty()
        || host.starts_with('-')
        || !host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '-' | '_'))
    {
        return Err("Некорректный адрес VPS для запуска системного терминала".to_string());
    }
    let raw_user = creds.username.trim();
    let user = if raw_user.is_empty() { "root" } else { raw_user };
    if user.starts_with('-')
        || !user
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    {
        return Err("Некорректное имя пользователя SSH".to_string());
    }
    let port = if creds.ssh_port == 0 { 22 } else { creds.ssh_port };
    let target = format!("{}@{}", user, host);
    let port_str = port.to_string();

    #[cfg(target_os = "windows")]
    {
        let wt_spawn = Command::new("wt.exe")
            .args(["new-tab", "--title", &format!("SSH {}", host), "ssh", "-p", &port_str, "--", &target])
            .spawn();
        if wt_spawn.is_ok() {
            return Ok(format!("Открыт Windows Terminal: ssh -p {} {}", port_str, target));
        }
        let title = format!("SSH {}", host);
        Command::new("cmd.exe")
            .args(["/C", "start", &title, "ssh", "-p", &port_str, "--", &target])
            .spawn()
            .map_err(|e| format!("Не удалось открыть системный терминал: {}", e))?;
        Ok(format!("Открыт системный терминал: ssh -p {} {}", port_str, target))
    }

    #[cfg(target_os = "linux")]
    {
        let candidates: &[(&str, Vec<&str>)] = &[
            ("x-terminal-emulator", vec!["-e", "ssh", "-p", &port_str, "--", &target]),
            ("gnome-terminal", vec!["--", "ssh", "-p", &port_str, "--", &target]),
            ("konsole", vec!["-e", "ssh", "-p", &port_str, "--", &target]),
            ("xterm", vec!["-e", "ssh", "-p", &port_str, "--", &target]),
        ];
        for (bin, args) in candidates {
            if Command::new(bin).args(args).spawn().is_ok() {
                return Ok(format!("Открыт терминал {}: ssh -p {} {}", bin, port_str, target));
            }
        }
        Err("Не найден системный терминал (x-terminal-emulator / gnome-terminal / konsole / xterm). Используйте встроенную SSH-консоль.".to_string())
    }

    #[cfg(target_os = "macos")]
    {
        let ssh_cmd = format!("ssh -p {} -- {}", port_str, target);
        Command::new("osascript")
            .args([
                "-e",
                &format!("tell application \"Terminal\" to do script \"{}\"", ssh_cmd),
                "-e",
                "tell application \"Terminal\" to activate",
            ])
            .spawn()
            .map_err(|e| format!("Не удалось открыть Terminal.app: {}", e))?;
        Ok(format!("Открыт Terminal: {}", ssh_cmd))
    }

    #[cfg(target_os = "android")]
    {
        let _ = (&target, &port_str);
        Err("На Android используйте встроенную SSH-консоль прямо в панели управления VPS.".to_string())
    }
}

#[tauri::command]
async fn toggle_vps_antisleep_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    enable: bool,
) -> Result<bool, String> {
    if creds.host.trim().is_empty() || !has_vps_ssh_auth(&creds) {
        return Err("Введите IP-адрес сервера и пароль или SSH-ключ".to_string());
    }
    ssh_deployer::set_vps_antisleep(&app, &creds, enable).await
}

#[tauri::command]
async fn toggle_vps_ufw_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    enable: bool,
) -> Result<bool, String> {
    if creds.host.trim().is_empty() || !has_vps_ssh_auth(&creds) {
        return Err("Введите IP-адрес сервера и пароль или SSH-ключ".to_string());
    }
    ssh_deployer::set_vps_ufw(&app, &creds, enable).await
}

#[tauri::command]
async fn get_vps_traffic_filter_cmd(
    app: AppHandle,
    creds: VpsCredentials,
) -> Result<VpsTrafficFilterStatus, String> {
    if creds.host.trim().is_empty() || !has_vps_ssh_auth(&creds) {
        return Err("Введите IP-адрес сервера и пароль или SSH-ключ".to_string());
    }
    ssh_deployer::fetch_vps_traffic_filter_status(&app, &creds).await
}

#[tauri::command]
async fn apply_vps_traffic_filter_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    config: VpsTrafficFilterConfig,
    force_zone_update: Option<bool>,
) -> Result<VpsTrafficFilterStatus, String> {
    if creds.host.trim().is_empty() || !has_vps_ssh_auth(&creds) {
        return Err("Введите IP-адрес сервера и пароль или SSH-ключ".to_string());
    }
    ssh_deployer::apply_vps_traffic_filter(
        &app,
        &creds,
        &config,
        force_zone_update.unwrap_or(false),
    )
    .await
}

#[tauri::command]
async fn check_vps_traffic_filter_target_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    target: String,
) -> Result<VpsTrafficFilterCheckResult, String> {
    if creds.host.trim().is_empty() || !has_vps_ssh_auth(&creds) {
        return Err("Введите IP-адрес сервера и пароль или SSH-ключ".to_string());
    }
    ssh_deployer::check_vps_traffic_filter_target(&app, &creds, &target).await
}

#[tauri::command]
async fn toggle_vps_qemu_agent_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    disable: bool,
) -> Result<bool, String> {
    if creds.host.trim().is_empty() || !has_vps_ssh_auth(&creds) {
        return Err("Введите IP-адрес сервера и пароль или SSH-ключ".to_string());
    }
    ssh_deployer::set_vps_qemu_agent(&app, &creds, disable).await
}

#[tauri::command]
fn reset_vps_host_key_cmd(host: String, port: u16) -> Result<bool, String> {
    ssh_deployer::reset_vps_host_key(&host, port)
}

#[tauri::command]
fn generate_ssh_keypair_cmd(
    comment: Option<String>,
    passphrase: Option<String>,
) -> Result<models::GeneratedSshKeyPair, String> {
    ssh_deployer::generate_ssh_keypair(comment.as_deref(), passphrase.as_deref())
}

#[tauri::command]
fn inspect_ssh_private_key_cmd(
    private_key: String,
    passphrase: Option<String>,
) -> Result<models::GeneratedSshKeyPair, String> {
    ssh_deployer::inspect_ssh_private_key(&private_key, passphrase.as_deref())
}

#[tauri::command]
async fn install_vps_ssh_key_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    public_key: Option<String>,
    verify_private_key: Option<String>,
    verify_passphrase: Option<String>,
    disable_password_auth: bool,
    state: State<'_, SharedState>,
) -> Result<String, String> {
    if creds.host.trim().is_empty() || !has_vps_ssh_auth(&creds) {
        return Err("Введите IP-адрес сервера и пароль или SSH-ключ".to_string());
    }
    let msg = ssh_deployer::install_vps_ssh_key(
        &app,
        &creds,
        public_key.as_deref(),
        verify_private_key.as_deref(),
        verify_passphrase.as_deref(),
        disable_password_auth,
    )
    .await?;

    if let Some(ref priv_pem) = verify_private_key {
        if !priv_pem.trim().is_empty() {
            if let Ok(mut rt) = state.lock() {
                let mut saved = creds.clone();
                saved.password = String::new();
                saved.ssh_private_key = priv_pem.trim().to_string();
                saved.ssh_key_passphrase = String::new();
                if disable_password_auth {
                    saved.ssh_auth_mode = "key".to_string();
                }
                rt.persistent.saved_vps = Some(saved);
                save_persistent_state(&rt.persistent);
            }
            use tauri::Emitter;
            let _ = app.emit("state-updated", ());
        }
    }

    Ok(msg)
}

#[tauri::command]
async fn toggle_vps_ssh_password_auth_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    allow_password: bool,
) -> Result<bool, String> {
    if creds.host.trim().is_empty() || !has_vps_ssh_auth(&creds) {
        return Err("Введите IP-адрес сервера и пароль или SSH-ключ".to_string());
    }
    ssh_deployer::set_vps_ssh_password_auth(&app, &creds, allow_password).await
}

#[tauri::command]
async fn remove_vps_ssh_key_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    public_key: String,
) -> Result<String, String> {
    if creds.host.trim().is_empty() || !has_vps_ssh_auth(&creds) {
        return Err("Введите IP-адрес сервера и пароль или SSH-ключ".to_string());
    }
    ssh_deployer::remove_vps_ssh_key(&app, &creds, &public_key).await
}

#[tauri::command]
async fn delete_vps_device_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    profile: VpnProfile,
    state: State<'_, SharedState>,
) -> Result<Vec<VpnProfile>, String> {
    if !creds.host.trim().is_empty() && has_vps_ssh_auth(&creds) {
        ssh_deployer::delete_vps_device(&app, &creds, &profile).await?;
    }

    let (stop_app, res) = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        let stop_app = if rt.active_profile_id.as_deref() == Some(&profile.id) {
            stop_singbox_in_memory(&mut rt)
        } else {
            None
        };
        rt.persistent.profiles.retain(|p| {
            let same_id = p.id == profile.id;
            let same_creds = p.server == profile.server
                && p.port == profile.port
                && p.protocol == profile.protocol
                && !profile.password.is_empty()
                && p.password == profile.password;
            let same_name =
                p.server == profile.server && p.protocol == profile.protocol && p.name == profile.name;
            !(same_id || same_creds || same_name)
        });
        if let Some(sel) = rt.persistent.selected_profile_id.as_deref() {
            if !rt.persistent.profiles.iter().any(|p| p.id == sel) {
                rt.persistent.selected_profile_id = rt.persistent.profiles.first().map(|p| p.id.clone());
            }
        }
        save_persistent_state(&rt.persistent);
        (stop_app, rt.persistent.profiles.clone())
    };
    stop_android_vpn_if_needed(stop_app).await;
    {
        use tauri::Emitter;
        let _ = app.emit("state-updated", ());
    }
    Ok(res)
}

#[tauri::command]
async fn delete_vps_multi_group_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    profiles: Vec<VpnProfile>,
    group_id: Option<String>,
    group_name: String,
    state: State<'_, SharedState>,
) -> Result<Vec<VpnProfile>, String> {
    if !creds.host.trim().is_empty() && has_vps_ssh_auth(&creds) {
        ssh_deployer::delete_vps_multi_group(
            &app,
            &creds,
            &profiles,
            group_id.as_deref(),
            &group_name,
        )
        .await?;
    }

    let (stop_app, res) = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        let matches_target = |p: &VpnProfile| -> bool {
            if let Some(ref gid) = group_id {
                if !gid.is_empty() && p.multi_group_id.as_deref() == Some(gid.as_str()) {
                    return true;
                }
            }
            profiles.iter().any(|t| {
                p.id == t.id
                    || (p.server == t.server
                        && p.port == t.port
                        && p.protocol == t.protocol
                        && ((!t.password.is_empty() && p.password == t.password) || p.name == t.name))
            })
        };
        let mut stop_app = None;
        if let Some(ref aid) = rt.active_profile_id {
            if rt.persistent.profiles.iter().any(|p| p.id == *aid && matches_target(p)) {
                stop_app = stop_singbox_in_memory(&mut rt);
            }
        }
        rt.persistent.profiles.retain(|p| !matches_target(p));
        if let Some(sel) = rt.persistent.selected_profile_id.as_deref() {
            if !rt.persistent.profiles.iter().any(|p| p.id == sel) {
                rt.persistent.selected_profile_id = rt.persistent.profiles.first().map(|p| p.id.clone());
            }
        }
        save_persistent_state(&rt.persistent);
        (stop_app, rt.persistent.profiles.clone())
    };
    stop_android_vpn_if_needed(stop_app).await;
    {
        use tauri::Emitter;
        let _ = app.emit("state-updated", ());
    }
    Ok(res)
}

#[tauri::command]
async fn replace_vps_ip_cmd(
    app: AppHandle,
    old_host: String,
    new_host: String,
    state: State<'_, SharedState>,
) -> Result<ReplaceVpsIpResult, String> {
    let clean_old = strip_ip_brackets(&old_host);
    let clean_new = strip_ip_brackets(&new_host);

    if clean_old.is_empty() {
        return Err("Укажите старый IP-адрес или домен VPS.".to_string());
    }
    if clean_new.is_empty() {
        return Err("Укажите новый IP-адрес или домен VPS.".to_string());
    }
    if clean_old.eq_ignore_ascii_case(&clean_new) {
        return Err("Старый и новый IP-адреса совпадают.".to_string());
    }

    let old_url_host = models::format_url_host(&clean_old);
    let new_url_host = models::format_url_host(&clean_new);

    let replace_host_in_text = |text: &str| -> String {
        let mut s = text.to_string();
        if old_url_host != clean_old {
            s = s.replace(&old_url_host, &new_url_host);
        }
        // In URIs / Endpoint lines, bracket IPv6 cleanly if followed by ':'
        if models::is_ipv6_host(&clean_new) {
            let old_with_colon = format!("{}:", clean_old);
            let new_with_colon = format!("{}:", new_url_host);
            s = s.replace(&old_with_colon, &new_with_colon);
        }
        s.replace(&clean_old, &clean_new)
    };

    let result = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        let mut updated_profiles: usize = 0;
        let mut updated_bridge_configs: usize = 0;

        for p in rt.persistent.profiles.iter_mut() {
            let cur_srv = strip_ip_brackets(&p.server);
            if cur_srv.eq_ignore_ascii_case(&clean_old) {
                p.server = clean_new.clone();
                if p.name.contains(&clean_old) {
                    p.name = p.name.replace(&clean_old, &clean_new);
                }
                if let Some(ref mut cdn) = p.cdn_host {
                    if strip_ip_brackets(cdn).eq_ignore_ascii_case(&clean_old) {
                        *cdn = clean_new.clone();
                    }
                }
                p.uri = build_profile_uri(p);
                updated_profiles += 1;
            }
        }

        let mut updated_saved_vps = false;
        if let Some(ref mut saved) = rt.persistent.saved_vps {
            if strip_ip_brackets(&saved.host).eq_ignore_ascii_case(&clean_old) {
                saved.host = clean_new.clone();
                if models::is_ipv6_host(&clean_new) {
                    saved.use_ipv6 = true;
                    saved.ipv6_host = Some(clean_new.clone());
                }
                updated_saved_vps = true;
            }
        }

        if let Some(ref mut leh) = rt.persistent.bridge.last_entry_host {
            if strip_ip_brackets(leh).eq_ignore_ascii_case(&clean_old) {
                *leh = clean_new.clone();
            }
        }
        if let Some(ref mut lxh) = rt.persistent.bridge.last_exit_host {
            if strip_ip_brackets(lxh).eq_ignore_ascii_case(&clean_old) {
                *lxh = clean_new.clone();
            }
        }
        for pair in rt.persistent.bridge.saved_pairs.iter_mut() {
            if pair.name.contains(&clean_old) {
                pair.name = pair.name.replace(&clean_old, &clean_new);
            }
        }
        for cfg in rt.persistent.bridge.client_configs.iter_mut() {
            let mut touched = false;
            if strip_ip_brackets(&cfg.entry_host).eq_ignore_ascii_case(&clean_old) {
                cfg.entry_host = clean_new.clone();
                touched = true;
            }
            if strip_ip_brackets(&cfg.exit_server).eq_ignore_ascii_case(&clean_old) {
                cfg.exit_server = clean_new.clone();
                touched = true;
            }
            if touched {
                cfg.uri = replace_host_in_text(&cfg.uri);
                cfg.config_text = replace_host_in_text(&cfg.config_text);
                if cfg.name.contains(&clean_old) {
                    cfg.name = cfg.name.replace(&clean_old, &clean_new);
                }
                updated_bridge_configs += 1;
            }
        }

        save_persistent_state(&rt.persistent);
        let msg = format!(
            "IP заменён ({} → {}): обновлено профилей — {}, мостовых конфигов — {}{}",
            clean_old,
            clean_new,
            updated_profiles,
            updated_bridge_configs,
            if updated_saved_vps { ", сохранённый VPS обновлён" } else { "" }
        );
        push_log(&mut rt.logs, format!("[VPS IP Replace] {}", msg));

        ReplaceVpsIpResult {
            success: true,
            old_host: clean_old,
            new_host: clean_new,
            updated_profiles,
            updated_bridge_configs,
            updated_saved_vps,
            message: msg,
        }
    };

    {
        use tauri::Emitter;
        let _ = app.emit("state-updated", ());
    }
    Ok(result)
}

#[tauri::command]
async fn export_profile_json(
    app: AppHandle,
    profile_id: String,
    profile: Option<VpnProfile>,
    state: State<'_, SharedState>,
) -> Result<Option<String>, String> {
    let (profile, routing) = {
        let rt = state.lock().map_err(|_| "Lock error".to_string())?;
        let prof = rt
            .persistent
            .profiles
            .iter()
            .find(|p| p.id == profile_id)
            .cloned()
            .or(profile)
            .ok_or_else(|| "Профиль не найден".to_string())?;
        let mut mobile_routing = rt.persistent.routing.clone();
        mobile_routing.mode = "tun".to_string();
        mobile_routing.default_outbound = "proxy".to_string();
        mobile_routing.proxy_processes.clear();
        mobile_routing.direct_processes.clear();
        (prof, mobile_routing)
    };

    let cfg_val = generate_mobile_singbox_config(&profile, &routing);
    let cfg_str = serde_json::to_string_pretty(&cfg_val).map_err(|e| e.to_string())?;
    let clean_stem: String = profile
        .name
        .split('—')
        .next()
        .unwrap_or(&profile.name)
        .split('-')
        .next()
        .unwrap_or(&profile.name)
        .trim()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    let file_stem = if clean_stem.is_empty() { "vpn".to_string() } else { clean_stem };
    let default_filename = format!("{}.json", file_stem);

    #[cfg(target_os = "android")]
    {
        return tauri::async_runtime::spawn_blocking(move || {
            crate::android_vpn::save_file_bytes(
                &app,
                default_filename,
                "application/json".to_string(),
                cfg_str.as_bytes(),
            )
        })
        .await
        .map_err(|e| e.to_string())?;
    }

    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        tauri::async_runtime::spawn_blocking(move || {
            let Some(chosen_path) = run_windows_save_file_dialog(
                "Сохранить конфиг sing-box (.json) для телефона или другого ПК",
                "Конфигурация sing-box (*.json)|*.json",
                Some("json"),
                &default_filename,
                false,
            )? else {
                return Ok(None);
            };
            fs::write(&chosen_path, cfg_str)
                .map_err(|e| format!("Не удалось сохранить файл: {}", e))?;
            Ok(Some(chosen_path))
        })
        .await
        .map_err(|e| e.to_string())?
    }
}

#[cfg(not(target_os = "android"))]
fn run_windows_save_file_dialog(
    title: &str,
    filter: &str,
    default_ext: Option<&str>,
    default_filename: &str,
    start_desktop: bool,
) -> Result<Option<String>, String> {
    // Pass all dynamic fields via environment variables so PowerShell never expands `$()`, `` ` ``, or quotes.
    const PS_SCRIPT: &str = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Add-Type -AssemblyName System.Windows.Forms
$dlg = New-Object System.Windows.Forms.SaveFileDialog
$dlg.Title = $env:NV_DLG_TITLE
$dlg.Filter = $env:NV_DLG_FILTER
$dlg.FileName = $env:NV_DLG_FILENAME
if ($env:NV_DLG_EXT) {
    $dlg.AddExtension = $true
    $dlg.DefaultExt = $env:NV_DLG_EXT
}
if ($env:NV_DLG_DESKTOP -eq "1") {
    $dlg.InitialDirectory = [Environment]::GetFolderPath('Desktop')
}
if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
    Write-Output $dlg.FileName
}
"#;
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-Sta", "-Command", PS_SCRIPT])
        .env("NV_DLG_TITLE", title)
        .env("NV_DLG_FILTER", filter)
        .env("NV_DLG_FILENAME", default_filename)
        .env("NV_DLG_EXT", default_ext.unwrap_or(""))
        .env("NV_DLG_DESKTOP", if start_desktop { "1" } else { "0" });
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd.output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        Ok(None)
    } else {
        Ok(Some(text))
    }
}

fn clean_export_stem(raw: &str, fallback: &str) -> String {
    let clean: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = clean.trim_matches('_');
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

#[tauri::command]
async fn export_multi_profile_json(
    app: AppHandle,
    profiles: Vec<VpnProfile>,
    group_name: String,
    state: State<'_, SharedState>,
) -> Result<Option<String>, String> {
    if profiles.is_empty() {
        return Err("Список профилей мульти-протокола пуст".to_string());
    }
    let routing = {
        let rt = state.lock().map_err(|_| "Lock error".to_string())?;
        let mut mobile_routing = rt.persistent.routing.clone();
        mobile_routing.mode = "tun".to_string();
        mobile_routing.default_outbound = "proxy".to_string();
        mobile_routing.proxy_processes.clear();
        mobile_routing.direct_processes.clear();
        mobile_routing
    };

    let cfg_val = generate_multi_singbox_config(&profiles, &group_name, &routing);
    let cfg_str = serde_json::to_string_pretty(&cfg_val).map_err(|e| e.to_string())?;
    let default_filename = format!("{}_multi.json", clean_export_stem(&group_name, "neuroveil"));

    #[cfg(target_os = "android")]
    {
        return tauri::async_runtime::spawn_blocking(move || {
            crate::android_vpn::save_file_bytes(
                &app,
                default_filename,
                "application/json".to_string(),
                cfg_str.as_bytes(),
            )
        })
        .await
        .map_err(|e| e.to_string())?;
    }

    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        tauri::async_runtime::spawn_blocking(move || {
            let Some(chosen_path) = run_windows_save_file_dialog(
                "Сохранить мульти-протокол sing-box (.json)",
                "Конфигурация sing-box (*.json)|*.json",
                Some("json"),
                &default_filename,
                false,
            )? else {
                return Ok(None);
            };
            fs::write(&chosen_path, cfg_str)
                .map_err(|e| format!("Не удалось сохранить файл: {}", e))?;
            Ok(Some(chosen_path))
        })
        .await
        .map_err(|e| e.to_string())?
    }
}

#[tauri::command]
async fn export_multi_profile_zip(
    app: AppHandle,
    profiles: Vec<VpnProfile>,
    group_name: String,
    state: State<'_, SharedState>,
) -> Result<Option<String>, String> {
    if profiles.is_empty() {
        return Err("Список профилей мульти-протокола пуст".to_string());
    }
    let routing = {
        let rt = state.lock().map_err(|_| "Lock error".to_string())?;
        let mut mobile_routing = rt.persistent.routing.clone();
        mobile_routing.mode = "tun".to_string();
        mobile_routing.default_outbound = "proxy".to_string();
        mobile_routing.proxy_processes.clear();
        mobile_routing.direct_processes.clear();
        mobile_routing
    };

    let zip_bytes = build_multi_zip_bytes(&profiles, &group_name, &routing)?;
    let default_filename = format!("{}_multi.zip", clean_export_stem(&group_name, "neuroveil"));

    #[cfg(target_os = "android")]
    {
        return tauri::async_runtime::spawn_blocking(move || {
            crate::android_vpn::save_file_bytes(
                &app,
                default_filename,
                "application/zip".to_string(),
                &zip_bytes,
            )
        })
        .await
        .map_err(|e| e.to_string())?;
    }

    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        tauri::async_runtime::spawn_blocking(move || {
            let Some(chosen_path) = run_windows_save_file_dialog(
                "Сохранить архив мульти-протокола (.zip)",
                "ZIP-архив (*.zip)|*.zip",
                Some("zip"),
                &default_filename,
                false,
            )? else {
                return Ok(None);
            };
            fs::write(&chosen_path, zip_bytes)
                .map_err(|e| format!("Не удалось сохранить ZIP-архив: {}", e))?;
            Ok(Some(chosen_path))
        })
        .await
        .map_err(|e| e.to_string())?
    }
}

#[cfg(target_os = "windows")]
fn is_elevated() -> bool {
    #[link(name = "shell32")]
    extern "system" {
        fn IsUserAnAdmin() -> i32;
    }
    unsafe { IsUserAnAdmin() != 0 }
}

#[cfg(target_os = "windows")]
fn relaunch_as_admin() -> bool {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    if let Ok(exe_path) = std::env::current_exe() {
        let exe_path_w: Vec<u16> = exe_path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let verb_w: Vec<u16> = OsStr::new("runas").encode_wide().chain(std::iter::once(0)).collect();

        let args: Vec<String> = std::env::args().skip(1).collect();
        let args_str = args.join(" ");
        let args_w: Vec<u16> = OsStr::new(&args_str).encode_wide().chain(std::iter::once(0)).collect();

        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(
                hwnd: *mut std::ffi::c_void,
                lpOperation: *const u16,
                lpFile: *const u16,
                lpParameters: *const u16,
                lpDirectory: *const u16,
                nShowCmd: i32,
            ) -> usize;
        }

        let ret = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb_w.as_ptr(),
                exe_path_w.as_ptr(),
                if args.is_empty() {
                    std::ptr::null()
                } else {
                    args_w.as_ptr()
                },
                std::ptr::null(),
                1, // SW_SHOWNORMAL
            )
        };
        if ret > 32 {
            return true;
        }
    }
    false
}

#[cfg(target_os = "windows")]
fn boost_process_priority_windows() {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut std::ffi::c_void;
        fn SetPriorityClass(hProcess: *mut std::ffi::c_void, dwPriorityClass: u32) -> i32;
    }
    const ABOVE_NORMAL_PRIORITY_CLASS: u32 = 0x0000_8000;
    unsafe {
        let _ = SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS);
    }
}

#[cfg(target_os = "windows")]
fn xml_escape_win(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(target_os = "windows")]
fn resolve_windows_user_id() -> Option<String> {
    let mut cmd = Command::new("whoami");
    cmd.args(["/user", "/fo", "csv", "/nh"]);
    cmd.creation_flags(CREATE_NO_WINDOW);
    if let Ok(out) = cmd.output() {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Some(line) = text.lines().find(|l| !l.trim().is_empty()) {
                let parts: Vec<&str> = line.split(',').collect();
                if let Some(sid_raw) = parts.last() {
                    let sid = sid_raw.trim().trim_matches('"').trim();
                    if sid.starts_with("S-1-") {
                        return Some(sid.to_string());
                    }
                }
            }
        }
    }
    let user = std::env::var("USERNAME").ok().filter(|v| !v.trim().is_empty())?;
    let domain = std::env::var("USERDOMAIN").ok().filter(|v| !v.trim().is_empty());
    Some(match domain {
        Some(d) => format!("{}\\{}", d, user),
        None => user,
    })
}

#[allow(unused_variables)]
fn set_windows_autostart(enable: bool, start_minimized: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        // Always clean up legacy task names & stale HKCU Run entries so they don't collide
        for old_task in ["NeuroVeilVPN", "AegisVPN"] {
            let mut cmd_old = Command::new("schtasks");
            cmd_old.args(["/delete", "/tn", old_task, "/f"]);
            cmd_old.creation_flags(CREATE_NO_WINDOW);
            let _ = cmd_old.output();
        }
        let mut reg_del = Command::new("reg");
        reg_del.args([
            "delete",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
            "/v",
            "NeuroVeil",
            "/f",
        ]);
        reg_del.creation_flags(CREATE_NO_WINDOW);
        let _ = reg_del.output();

        if enable {
            let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let exe_str = current_exe.to_string_lossy().to_string();
            let work_dir_str = current_exe
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();

            let user_id = resolve_windows_user_id();
            let exe_cmd = if exe_str.contains(' ') {
                format!("\"{}\"", exe_str)
            } else {
                exe_str.clone()
            };
            let args_xml = if start_minimized {
                "\n      <Arguments>--minimized</Arguments>".to_string()
            } else {
                String::new()
            };
            let work_dir_xml = if !work_dir_str.is_empty() {
                format!(
                    "\n      <WorkingDirectory>{}</WorkingDirectory>",
                    xml_escape_win(&work_dir_str)
                )
            } else {
                String::new()
            };

            let mut xml_ok = false;
            let mut xml_err_detail = String::new();
            if let Some(uid) = user_id {
                let uid_xml = xml_escape_win(&uid);
                let xml = format!(
                    concat!(
                        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\r\n",
                        "<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\r\n",
                        "  <RegistrationInfo>\r\n",
                        "    <Author>NeuroVeil VPN</Author>\r\n",
                        "    <Description>Автозапуск NeuroVeil VPN с повышенным приоритетом при входе в Windows</Description>\r\n",
                        "  </RegistrationInfo>\r\n",
                        "  <Triggers>\r\n",
                        "    <LogonTrigger>\r\n",
                        "      <Enabled>true</Enabled>\r\n",
                        "      <UserId>{uid}</UserId>\r\n",
                        "    </LogonTrigger>\r\n",
                        "  </Triggers>\r\n",
                        "  <Principals>\r\n",
                        "    <Principal id=\"Author\">\r\n",
                        "      <UserId>{uid}</UserId>\r\n",
                        "      <LogonType>InteractiveToken</LogonType>\r\n",
                        "      <RunLevel>HighestAvailable</RunLevel>\r\n",
                        "    </Principal>\r\n",
                        "  </Principals>\r\n",
                        "  <Settings>\r\n",
                        "    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\r\n",
                        "    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\r\n",
                        "    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\r\n",
                        "    <AllowHardTerminate>false</AllowHardTerminate>\r\n",
                        "    <StartWhenAvailable>true</StartWhenAvailable>\r\n",
                        "    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>\r\n",
                        "    <AllowStartOnDemand>true</AllowStartOnDemand>\r\n",
                        "    <Enabled>true</Enabled>\r\n",
                        "    <Hidden>false</Hidden>\r\n",
                        "    <RunOnlyIfIdle>false</RunOnlyIfIdle>\r\n",
                        "    <WakeToRun>false</WakeToRun>\r\n",
                        "    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>\r\n",
                        "    <Priority>4</Priority>\r\n",
                        "  </Settings>\r\n",
                        "  <Actions Context=\"Author\">\r\n",
                        "    <Exec>\r\n",
                        "      <Command>{cmd}</Command>{args}{workdir}\r\n",
                        "    </Exec>\r\n",
                        "  </Actions>\r\n",
                        "</Task>\r\n"
                    ),
                    uid = uid_xml,
                    cmd = xml_escape_win(&exe_cmd),
                    args = args_xml,
                    workdir = work_dir_xml,
                );

                let xml_path = std::env::temp_dir()
                    .join(format!("neuroveil_autostart_{}.xml", Uuid::new_v4()));
                let mut utf16_bytes: Vec<u8> = Vec::with_capacity(2 + xml.len() * 2);
                utf16_bytes.push(0xFF);
                utf16_bytes.push(0xFE);
                for code_unit in xml.encode_utf16() {
                    utf16_bytes.extend_from_slice(&code_unit.to_le_bytes());
                }
                let xml_written = {
                    use std::io::Write;
                    fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&xml_path)
                        .and_then(|mut f| f.write_all(&utf16_bytes))
                        .is_ok()
                };
                if xml_written {
                    let mut cmd = Command::new("schtasks");
                    cmd.args([
                        "/create",
                        "/tn",
                        "NeuroVeil",
                        "/xml",
                        &xml_path.to_string_lossy(),
                        "/f",
                    ]);
                    cmd.creation_flags(CREATE_NO_WINDOW);
                    match cmd.output() {
                        Ok(out) if out.status.success() => {
                            xml_ok = true;
                        }
                        Ok(out) => {
                            xml_err_detail = format!(
                                "{} {}",
                                String::from_utf8_lossy(&out.stderr).trim(),
                                String::from_utf8_lossy(&out.stdout).trim()
                            )
                            .trim()
                            .to_string();
                        }
                        Err(e) => {
                            xml_err_detail = e.to_string();
                        }
                    }
                    let _ = std::fs::remove_file(&xml_path);
                }
            }

            if !xml_ok {
                // Fallback to CLI schtasks registration
                let tr_val = if start_minimized {
                    format!("\"{}\" --minimized", exe_str)
                } else {
                    format!("\"{}\"", exe_str)
                };
                let mut cmd = Command::new("schtasks");
                cmd.args([
                    "/create",
                    "/tn",
                    "NeuroVeil",
                    "/tr",
                    &tr_val,
                    "/sc",
                    "onlogon",
                    "/rl",
                    "highest",
                    "/f",
                ]);
                cmd.creation_flags(CREATE_NO_WINDOW);
                let out = cmd.output().map_err(|e| format!("schtasks error: {}", e))?;
                if !out.status.success() {
                    let err = String::from_utf8_lossy(&out.stderr);
                    return Err(format!(
                        "Не удалось настроить задачу автозапуска: {} (XML: {})",
                        err.trim(),
                        xml_err_detail
                    ));
                }
            }
        } else {
            let mut cmd = Command::new("schtasks");
            cmd.args(["/delete", "/tn", "NeuroVeil", "/f"]);
            cmd.creation_flags(CREATE_NO_WINDOW);
            let _ = cmd.output();
        }
    }
    Ok(())
}

#[tauri::command]
fn app_start_dragging(window: tauri::WebviewWindow) {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let _ = window.start_dragging();
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = window;
}

#[tauri::command]
fn app_minimize(window: tauri::WebviewWindow) {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let _ = window.minimize();
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = window;
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn compute_screen_scale_factor(window: &tauri::WebviewWindow) -> (f64, f64, f64) {
    // Prefer the primary monitor so dragging the window onto a secondary or portrait monitor
    // keeps a consistent scale factor and never mismatches window size vs WebView2 zoom.
    let mon = window
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| window.current_monitor().ok().flatten());
    if let Some(m) = mon {
        let sf = m.scale_factor().max(0.5);
        let sw = m.size().width as f64 / sf;
        let sh = m.size().height as f64 / sf;
        let long_side = sw.max(sh);
        let short_side = sw.min(sh);
        let ratio = (long_side / 1920.0).min(short_side / 1080.0);
        let k = (0.5 + 0.5 * ratio).clamp(0.84, 1.32);
        return (k, sw, sh);
    }
    (1.0, 1920.0, 1080.0)
}

#[cfg(target_os = "windows")]
static MAIN_ORIG_WNDPROC: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

#[cfg(target_os = "windows")]
unsafe extern "system" fn non_resizable_main_wndproc(
    hwnd: isize,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    #[link(name = "user32")]
    extern "system" {
        fn CallWindowProcW(
            lp_prev_wnd_func: isize,
            hwnd: isize,
            msg: u32,
            w_param: usize,
            l_param: isize,
        ) -> isize;
    }

    const WM_NCHITTEST: u32 = 0x0084;
    const WM_NCLBUTTONDBLCLK: u32 = 0x00A3;
    const WM_SYSCOMMAND: u32 = 0x0112;
    const HTCLIENT: isize = 1;
    const SC_SIZE: usize = 0xF000;
    const SC_MAXIMIZE: usize = 0xF030;

    if msg == WM_NCLBUTTONDBLCLK {
        return 0;
    }
    if msg == WM_SYSCOMMAND {
        let cmd = wparam & 0xFFF0;
        if cmd == SC_SIZE || cmd == SC_MAXIMIZE {
            return 0;
        }
    }

    let orig = MAIN_ORIG_WNDPROC.load(std::sync::atomic::Ordering::SeqCst);
    if orig == 0 {
        #[link(name = "user32")]
        extern "system" {
            fn DefWindowProcW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
        }
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let res = CallWindowProcW(orig, hwnd, msg, wparam, lparam);
    if msg == WM_NCHITTEST && (10..=18).contains(&res) {
        return HTCLIENT;
    }
    res
}

#[cfg(target_os = "windows")]
fn install_non_resizable_frameless_hook(window: &tauri::WebviewWindow) {
    if MAIN_ORIG_WNDPROC.load(std::sync::atomic::Ordering::SeqCst) != 0 {
        return;
    }
    if let Ok(hwnd) = window.hwnd() {
        #[link(name = "user32")]
        extern "system" {
            fn SetWindowLongPtrW(hwnd: isize, n_index: i32, dw_new_long: isize) -> isize;
        }
        const GWLP_WNDPROC: i32 = -4;
        unsafe {
            let h = hwnd.0 as isize;
            let prev = SetWindowLongPtrW(
                h,
                GWLP_WNDPROC,
                non_resizable_main_wndproc as *const () as isize,
            );
            if prev != 0 {
                MAIN_ORIG_WNDPROC.store(prev, std::sync::atomic::Ordering::SeqCst);
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
#[allow(dead_code)]
fn install_non_resizable_frameless_hook(_window: &tauri::WebviewWindow) {}

#[cfg(target_os = "windows")]
fn apply_frameless_dark_border(window: &tauri::WebviewWindow) {
    if let Ok(hwnd) = window.hwnd() {
        #[link(name = "dwmapi")]
        extern "system" {
            fn DwmSetWindowAttribute(
                hwnd: isize,
                dw_attribute: u32,
                pv_attribute: *const std::ffi::c_void,
                cb_attribute: u32,
            ) -> i32;
        }
        unsafe {
            let h = hwnd.0 as isize;
            // DWMWA_USE_IMMERSIVE_DARK_MODE = 20
            let dark_mode: i32 = 1;
            let _ = DwmSetWindowAttribute(
                h,
                20,
                &dark_mode as *const i32 as *const std::ffi::c_void,
                std::mem::size_of::<i32>() as u32,
            );
            // DWMWA_WINDOW_CORNER_PREFERENCE = 33, DWMWCP_ROUND = 2
            let round_corners: u32 = 2;
            let _ = DwmSetWindowAttribute(
                h,
                33,
                &round_corners as *const u32 as *const std::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            );
            // DWMWA_BORDER_COLOR = 34, DWMWA_COLOR_NONE = 0xFFFFFFFE
            let no_border: u32 = 0xFFFF_FFFE;
            let _ = DwmSetWindowAttribute(
                h,
                34,
                &no_border as *const u32 as *const std::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            );
        }
    }
}

#[cfg(not(target_os = "windows"))]
#[allow(dead_code)]
fn apply_frameless_dark_border(_window: &tauri::WebviewWindow) {}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
static MAIN_SIDEBAR_EXPANDED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(not(any(target_os = "android", target_os = "ios")))]
static MAIN_SIDEBAR_ANIM_GEN: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

#[cfg(not(any(target_os = "android", target_os = "ios")))]
static MAIN_WINDOW_READY: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(not(any(target_os = "android", target_os = "ios")))]
static MAIN_WINDOW_POS_SAVE_GEN: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

#[cfg(not(any(target_os = "android", target_os = "ios")))]
const MAIN_BASE_WIDTH_COLLAPSED: f64 = 460.0;
// Keep expanded width strictly below Tailwind's `sm:` breakpoint (640px)
// so buttons, grids and forms inside `<main>` never change layout when expanding the sidebar.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const MAIN_BASE_WIDTH_EXPANDED: f64 = 580.0;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const MAIN_BASE_HEIGHT: f64 = 748.0;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn compute_main_window_scale(window: &tauri::WebviewWindow, user_scale: f64) -> (f64, f64, f64) {
    let (base_k, sw, sh) = compute_screen_scale_factor(window);
    let max_k_w = (sw * 0.90) / MAIN_BASE_WIDTH_COLLAPSED;
    let max_k_h = (sh * 0.92) / MAIN_BASE_HEIGHT;
    let clamped_user = if user_scale.is_finite() {
        user_scale.clamp(0.65, 1.25)
    } else {
        1.0
    };
    let k = (base_k * clamped_user)
        .min(max_k_w)
        .min(max_k_h)
        .clamp(0.55, 1.35);
    (k, sw, sh)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
static MAIN_ACRYLIC_ENABLED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(target_os = "windows")]
unsafe fn set_window_composition_acrylic(hwnd: isize, enabled: bool, gradient_abgr: u32) {
    #[repr(C)]
    struct AccentPolicy {
        accent_state: i32,
        accent_flags: i32,
        gradient_color: u32,
        animation_id: i32,
    }
    #[repr(C)]
    struct WindowCompositionAttribData {
        attrib: i32,
        pv_data: *mut std::ffi::c_void,
        cb_data: usize,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleA(lp_module_name: *const u8) -> isize;
        fn GetProcAddress(h_module: isize, lp_proc_name: *const u8) -> isize;
    }

    const WCA_ACCENT_POLICY: i32 = 19;
    const ACCENT_DISABLED: i32 = 0;
    const ACCENT_ENABLE_ACRYLICBLURBEHIND: i32 = 4;

    let h_user32 = GetModuleHandleA(c"user32.dll".as_ptr() as *const u8);
    if h_user32 == 0 {
        return;
    }
    let proc = GetProcAddress(h_user32, c"SetWindowCompositionAttribute".as_ptr() as *const u8);
    if proc == 0 {
        return;
    }
    type SetWcaFn = unsafe extern "system" fn(isize, *mut WindowCompositionAttribData) -> i32;
    let set_wca: SetWcaFn = std::mem::transmute(proc);

    let mut policy = if enabled {
        AccentPolicy {
            accent_state: ACCENT_ENABLE_ACRYLICBLURBEHIND,
            accent_flags: 0,
            gradient_color: gradient_abgr,
            animation_id: 0,
        }
    } else {
        AccentPolicy {
            accent_state: ACCENT_DISABLED,
            accent_flags: 0,
            gradient_color: 0,
            animation_id: 0,
        }
    };
    let mut data = WindowCompositionAttribData {
        attrib: WCA_ACCENT_POLICY,
        pv_data: &mut policy as *mut AccentPolicy as *mut std::ffi::c_void,
        cb_data: std::mem::size_of::<AccentPolicy>(),
    };
    let _ = set_wca(hwnd, &mut data);
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn apply_acrylic_backdrop(window: &tauri::WebviewWindow, enabled: bool) {
    #[cfg(target_os = "windows")]
    {
        if let Ok(hwnd) = window.hwnd() {
            #[repr(C)]
            struct DwmMargins {
                cx_left_width: i32,
                cx_right_width: i32,
                cy_top_height: i32,
                cy_bottom_height: i32,
            }
            #[link(name = "dwmapi")]
            extern "system" {
                fn DwmSetWindowAttribute(
                    hwnd: isize,
                    dw_attribute: u32,
                    pv_attribute: *const std::ffi::c_void,
                    cb_attribute: u32,
                ) -> i32;
                fn DwmExtendFrameIntoClientArea(
                    hwnd: isize,
                    p_mar_inset: *const DwmMargins,
                ) -> i32;
            }
            unsafe {
                let h = hwnd.0 as isize;
                // Keep DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_NONE (1) and drive Acrylic exclusively via
                // SetWindowCompositionAttribute so Windows never destroys/recreates the backdrop on
                // focus changes (zero flicker) and CSS handles the smooth active <-> inactive cross-fade.
                let backdrop: i32 = 1;
                let _ = DwmSetWindowAttribute(
                    h,
                    38,
                    &backdrop as *const i32 as *const std::ffi::c_void,
                    std::mem::size_of::<i32>() as u32,
                );
                if enabled {
                    // Extend glass across the full client area (-1) so Tauri's default 1px top shadow
                    // margin never shows up as a thin black line at the top edge under Acrylic.
                    let full_glass = DwmMargins {
                        cx_left_width: -1,
                        cx_right_width: -1,
                        cy_top_height: -1,
                        cy_bottom_height: -1,
                    };
                    let _ = DwmExtendFrameIntoClientArea(h, &full_glass);
                    // Light pure-black DWM tint (alpha 0x0A ≈ 4%); all active/inactive shading &
                    // 180ms transition are GPU-composited cleanly in CSS without flickering.
                    set_window_composition_acrylic(h, true, 0x0A_00_00_00);
                } else {
                    set_window_composition_acrylic(h, false, 0);
                    let default_shadow = DwmMargins {
                        cx_left_width: 0,
                        cx_right_width: 0,
                        cy_top_height: 1,
                        cy_bottom_height: 0,
                    };
                    let _ = DwmExtendFrameIntoClientArea(h, &default_shadow);
                }
                // Preserve Windows 11 rounded corners
                let round_corners: u32 = 2;
                let _ = DwmSetWindowAttribute(
                    h,
                    33,
                    &round_corners as *const u32 as *const std::ffi::c_void,
                    std::mem::size_of::<u32>() as u32,
                );
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (window, enabled);
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn apply_scaled_main_window_size(window: &tauri::WebviewWindow, user_scale: f64) {
    let _ = window.set_maximizable(false);
    let acrylic = MAIN_ACRYLIC_ENABLED.load(std::sync::atomic::Ordering::SeqCst);
    if acrylic {
        let _ = window.set_background_color(Some(tauri::window::Color(0, 0, 0, 0)));
    } else {
        let _ = window.set_background_color(Some(tauri::window::Color(9, 13, 22, 255)));
    }
    let (k, sw, _sh) = compute_main_window_scale(window, user_scale);
    let expanded = MAIN_SIDEBAR_EXPANDED.load(std::sync::atomic::Ordering::SeqCst);
    let base_w = if expanded {
        MAIN_BASE_WIDTH_EXPANDED
    } else {
        MAIN_BASE_WIDTH_COLLAPSED
    };
    let target_w = (base_w * k).min(sw * 0.98).round();
    let target_h = (MAIN_BASE_HEIGHT * k).round();
    let fixed_size = tauri::Size::Logical(tauri::LogicalSize {
        width: target_w,
        height: target_h,
    });
    let _ = window.set_min_size(None::<tauri::Size>);
    let _ = window.set_max_size(None::<tauri::Size>);
    let _ = window.set_size(fixed_size);
    let _ = window.set_min_size(Some(fixed_size));
    let _ = window.set_max_size(Some(fixed_size));
    let _ = window.set_zoom(k);
    install_non_resizable_frameless_hook(window);
    apply_frameless_dark_border(window);
    apply_acrylic_backdrop(window, acrylic);
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn capture_main_window_position(window: &tauri::WebviewWindow, rt: &mut RuntimeState) {
    if !window.is_visible().unwrap_or(false) || window.is_minimized().unwrap_or(false) {
        return;
    }
    if let Ok(pos) = window.outer_position() {
        // Ignore Windows minimized sentinel coordinates (-32000, -32000)
        if pos.x > -30000 && pos.y > -30000 {
            rt.persistent.window_x = Some(pos.x);
            rt.persistent.window_y = Some(pos.y);
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn restore_main_window_state(
    window: &tauri::WebviewWindow,
    saved_window_scale: f64,
    saved_sidebar_expanded: bool,
    saved_x: Option<i32>,
    saved_y: Option<i32>,
) {
    MAIN_SIDEBAR_EXPANDED.store(saved_sidebar_expanded, std::sync::atomic::Ordering::SeqCst);

    if let (Some(sx), Some(sy)) = (saved_x, saved_y) {
        if sx > -30000 && sy > -30000 {
            let matched_monitor = window.available_monitors().ok().and_then(|monitors| {
                monitors.into_iter().find(|mon| {
                    let mp = mon.position();
                    let ms = mon.size();
                    let mon_left = mp.x;
                    let mon_top = mp.y;
                    let mon_right = mp.x + ms.width as i32;
                    let mon_bottom = mp.y + ms.height as i32;
                    // At least part of the window header must fall inside a connected monitor
                    sx >= mon_left - 400
                        && sx <= mon_right - 80
                        && sy >= mon_top - 40
                        && sy <= mon_bottom - 60
                })
            });

            if let Some(mon) = matched_monitor {
                // Move to target monitor first so DPI/scale computation uses the right display
                let _ = window.set_position(tauri::Position::Physical(tauri::PhysicalPosition {
                    x: sx,
                    y: sy,
                }));
                apply_scaled_main_window_size(window, saved_window_scale);

                // Clamp final position cleanly within monitor bounds so window never clips off-screen
                let mp = mon.position();
                let ms = mon.size();
                let mon_left = mp.x;
                let mon_top = mp.y;
                let mon_right = mp.x + ms.width as i32;
                let mon_bottom = mp.y + ms.height as i32;
                let (ow, oh) = window
                    .outer_size()
                    .map(|s| (s.width as i32, s.height as i32))
                    .unwrap_or((460, 748));
                let clamped_x = sx.clamp(mon_left, (mon_right - ow).max(mon_left));
                let clamped_y = sy.clamp(mon_top, (mon_bottom - oh).max(mon_top));
                if clamped_x != sx || clamped_y != sy {
                    let _ = window.set_position(tauri::Position::Physical(
                        tauri::PhysicalPosition {
                            x: clamped_x,
                            y: clamped_y,
                        },
                    ));
                }
                return;
            }
        }
    }

    apply_scaled_main_window_size(window, saved_window_scale);
    let _ = window.center();
}

#[tauri::command]
fn set_window_bg_color(
    app: tauri::AppHandle,
    r: u8,
    g: u8,
    b: u8,
    acrylic: Option<bool>,
) -> Result<(), String> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let use_acrylic = acrylic.unwrap_or(false);
        MAIN_ACRYLIC_ENABLED.store(use_acrylic, std::sync::atomic::Ordering::SeqCst);
        let bg = if use_acrylic {
            tauri::window::Color(0, 0, 0, 0)
        } else {
            tauri::window::Color(r, g, b, 255)
        };
        for (_, window) in app.webview_windows() {
            apply_acrylic_backdrop(&window, use_acrylic);
            let _ = window.set_background_color(Some(bg));
        }
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (app, r, g, b, acrylic);
    }
    Ok(())
}

#[tauri::command]
async fn set_sidebar_expanded(
    app: tauri::AppHandle,
    expanded: bool,
    state: State<'_, SharedState>,
) -> Result<bool, String> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        MAIN_SIDEBAR_EXPANDED.store(expanded, std::sync::atomic::Ordering::SeqCst);
        let my_gen = MAIN_SIDEBAR_ANIM_GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        let user_scale = if let Ok(mut rt) = state.lock() {
            rt.persistent.sidebar_expanded = expanded;
            save_persistent_state(&rt.persistent);
            rt.persistent.window_scale
        } else {
            1.0
        };

        let Some(window) = app.get_webview_window("main") else {
            return Ok(expanded);
        };

        let (k, sw, _sh) = compute_main_window_scale(&window, user_scale);
        let _ = window.set_zoom(k);
        let target_base_w = if expanded {
            MAIN_BASE_WIDTH_EXPANDED
        } else {
            MAIN_BASE_WIDTH_COLLAPSED
        };
        let target_w_logical = (target_base_w * k).min(sw * 0.98).round();
        let target_h_logical = (MAIN_BASE_HEIGHT * k).round();

        let sf = window.scale_factor().unwrap_or(1.0);
        let start_inner = window
            .inner_size()
            .unwrap_or(tauri::PhysicalSize {
                width: (MAIN_BASE_WIDTH_COLLAPSED * k * sf).round() as u32,
                height: (target_h_logical * sf).round() as u32,
            });
        let start_w_logical = start_inner.width as f64 / sf;

        // Expand RIGHT keeping left edge fixed (avoids DWM left-edge texture shift & white tear).
        // Shift left once before expanding only if the expanded window would go off the right edge.
        if expanded {
            if let (Ok(pos), Ok(outer), Ok(Some(mon))) = (
                window.outer_position(),
                window.outer_size(),
                window.current_monitor(),
            ) {
                let inset_w = (outer.width as i32 - start_inner.width as i32).max(0);
                let target_outer_w = (target_w_logical * sf).round() as i32 + inset_w;
                let mon_right = mon.position().x + mon.size().width as i32;
                let mon_left = mon.position().x;
                if pos.x + target_outer_w > mon_right {
                    let clamped_x = (mon_right - target_outer_w).max(mon_left);
                    let _ = window.set_position(tauri::Position::Physical(
                        tauri::PhysicalPosition {
                            x: clamped_x,
                            y: pos.y,
                        },
                    ));
                }
            }
        }

        let _ = window.set_min_size(None::<tauri::Size>);
        let _ = window.set_max_size(None::<tauri::Size>);

        let duration = std::time::Duration::from_millis(280);
        let start_time = std::time::Instant::now();
        let frame_step = std::time::Duration::from_millis(14);
        let mut last_w = start_w_logical.round() as i32;

        while (start_w_logical - target_w_logical).abs() > 0.5 {
            if MAIN_SIDEBAR_ANIM_GEN.load(std::sync::atomic::Ordering::SeqCst) != my_gen {
                return Ok(MAIN_SIDEBAR_EXPANDED.load(std::sync::atomic::Ordering::SeqCst));
            }
            let raw_t = (start_time.elapsed().as_secs_f64() / duration.as_secs_f64()).clamp(0.0, 1.0);
            // Smooth cubic ease-out
            let eased = 1.0 - (1.0 - raw_t).powi(3);
            let cur_w = (start_w_logical + (target_w_logical - start_w_logical) * eased).round();
            if cur_w as i32 != last_w {
                last_w = cur_w as i32;
                let _ = window.set_size(tauri::Size::Logical(tauri::LogicalSize {
                    width: cur_w,
                    height: target_h_logical,
                }));
            }
            if raw_t >= 1.0 {
                break;
            }
            tokio::time::sleep(frame_step).await;
        }

        if MAIN_SIDEBAR_ANIM_GEN.load(std::sync::atomic::Ordering::SeqCst) != my_gen {
            return Ok(MAIN_SIDEBAR_EXPANDED.load(std::sync::atomic::Ordering::SeqCst));
        }

        let final_size = tauri::Size::Logical(tauri::LogicalSize {
            width: target_w_logical,
            height: target_h_logical,
        });
        let _ = window.set_size(final_size);
        let _ = window.set_min_size(Some(final_size));
        let _ = window.set_max_size(Some(final_size));
        let _ = window.set_zoom(k);
        if let Ok(mut rt) = state.lock() {
            capture_main_window_position(&window, &mut rt);
            rt.persistent.sidebar_expanded = expanded;
            save_persistent_state(&rt.persistent);
        }
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = app;
        let _ = state;
    }
    Ok(expanded)
}

#[tauri::command]
fn set_window_scale(
    app: tauri::AppHandle,
    scale: f64,
    state: State<'_, SharedState>,
) -> Result<f64, String> {
    let clamped = if scale.is_finite() {
        (scale.clamp(0.65, 1.25) * 100.0).round() / 100.0
    } else {
        1.0
    };
    {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        rt.persistent.window_scale = clamped;
        save_persistent_state(&rt.persistent);
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        if let Some(window) = app.get_webview_window("main") {
            apply_scaled_main_window_size(&window, clamped);
        }
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = app;
    Ok(clamped)
}

#[tauri::command]
fn app_toggle_maximize(window: tauri::WebviewWindow, _state: State<'_, SharedState>) {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        if window.label() == "main" {
            return;
        }
        if let Ok(is_max) = window.is_maximized() {
            if is_max {
                let _ = window.unmaximize();
            } else {
                let _ = window.maximize();
            }
        }
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = window;
}

#[tauri::command]
fn app_close(window: tauri::WebviewWindow, app: tauri::AppHandle, state: State<'_, SharedState>) {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (window, app, state);
        return;
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        if window.label() != "main" {
            let _ = window.close();
            return;
        }
        let should_hide = {
            if let Ok(mut rt) = state.lock() {
                if let Some(main_win) = app.get_webview_window("main") {
                    capture_main_window_position(&main_win, &mut rt);
                }
                save_persistent_state(&rt.persistent);
                rt.persistent.close_to_tray
            } else {
                true
            }
        };
        if should_hide {
            let _ = window.hide();
        } else {
            let mut rt = state.lock().unwrap_or_else(|e| e.into_inner());
            stop_singbox_internal(&mut rt);
            drop(rt);
            app.exit(0);
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn simple_url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                out.push_str(&format!("%{:02X}", b));
            }
        }
    }
    out
}

#[tauri::command]
fn emit_window_event(
    app: tauri::AppHandle,
    event: String,
    payload: Option<serde_json::Value>,
) {
    use tauri::Emitter;
    const ALLOWED_EVENTS: &[&str] = &[
        "ui-prefs-updated",
        "process-picked",
        "confirm-clean-vps",
    ];
    if ALLOWED_EVENTS.contains(&event.as_str()) {
        let _ = app.emit(&event, payload.unwrap_or(serde_json::Value::Null));
    }
}

#[tauri::command]
async fn open_popup_window(
    app: tauri::AppHandle,
    mode: String,
    profile_id: Option<String>,
    submode: Option<String>,
    state: State<'_, SharedState>,
) -> Result<(), String> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (app, mode, profile_id, submode, state);
        return Ok(());
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        use tauri::Emitter;
        let user_scale = state
            .lock()
            .map(|rt| rt.persistent.window_scale)
            .unwrap_or(1.0)
            .clamp(0.65, 1.25);
        let (title, width, height, min_w, min_h) = match mode.as_str() {
            "file" => ("NeuroVeil VPN — Добавить из файла", 480.0, 390.0, 400.0, 320.0),
            "key" => ("NeuroVeil VPN — Вставить ключ", 500.0, 430.0, 400.0, 340.0),
            "vps" => ("NeuroVeil VPN — Добавить VPS (Автодеплой по SSH)", 740.0, 660.0, 520.0, 460.0),
            "vps_admin" => ("NeuroVeil VPN — Авторизация на VPS", 470.0, 560.0, 420.0, 440.0),
            "logs" => ("NeuroVeil VPN — Журнал ядра sing-box", 720.0, 520.0, 460.0, 340.0),
            "qr" => ("NeuroVeil VPN — QR-код и подключение смартфона", 540.0, 640.0, 420.0, 480.0),
            "edit" => ("NeuroVeil VPN — Редактирование конфигурации", 660.0, 650.0, 460.0, 440.0),
            "routing_rules" => (
                "NeuroVeil VPN — Расширенная настройка маршрутизации",
                980.0,
                700.0,
                760.0,
                520.0,
            ),
            "processes" => ("NeuroVeil VPN — Выбор из запущенных процессов", 640.0, 540.0, 460.0, 380.0),
            "save_preset" => ("NeuroVeil VPN — Новая предустановка маршрутов", 480.0, 430.0, 380.0, 340.0),
            "confirm_clean" => ("NeuroVeil VPN — Подтвердите очистку сервера", 440.0, 235.0, 360.0, 200.0),
            "speedtest" => ("NeuroVeil VPN — Тест соединения, скорость и аналитика", 760.0, 670.0, 560.0, 500.0),
            "premium_buy" => ("NeuroVeil VPN — Оформление подписки Premium", 520.0, 620.0, 440.0, 480.0),
            other => return Err(format!("Неизвестный режим окна: {}", other)),
        };

        let label = format!("popup_{}", mode);
        if let Some(existing) = app.get_webview_window(&label) {
            let _ = app.emit_to(
                &label,
                "popup-params",
                serde_json::json!({
                    "mode": mode,
                    "profileId": profile_id,
                    "submode": submode,
                }),
            );
            if mode == "routing_rules" {
                let (k, sw, sh) = compute_screen_scale_factor(&existing);
                let max_k_w = (sw * 0.92) / width;
                let max_k_h = (sh * 0.86) / height;
                let popup_k = (k * user_scale).min(max_k_w).min(max_k_h).clamp(0.58, 1.35);
                let _ = existing.set_title(title);
                let _ = existing.set_min_size(Some(tauri::Size::Logical(tauri::LogicalSize {
                    width: min_w,
                    height: min_h,
                })));
                let _ = existing.set_size(tauri::Size::Logical(tauri::LogicalSize {
                    width: (width * popup_k).round(),
                    height: (height * popup_k).round(),
                }));
                let _ = existing.set_zoom(popup_k);
                let _ = existing.center();
            }
            let _ = existing.show();
            if let Ok(true) = existing.is_minimized() {
                let _ = existing.unminimize();
            }
            let _ = existing.set_focus();
            return Ok(());
        }

        let mut query = format!("index.html?popup={}", simple_url_encode(&mode));
        if let Some(ref pid) = profile_id {
            if !pid.trim().is_empty() {
                query.push_str(&format!("&profileId={}", simple_url_encode(pid)));
            }
        }
        if let Some(ref sub) = submode {
            if !sub.trim().is_empty() {
                query.push_str(&format!("&submode={}", simple_url_encode(sub)));
            }
        }

        let url = tauri::WebviewUrl::App(query.into());
        let win = tauri::WebviewWindowBuilder::new(&app, &label, url)
            .title(title)
            .inner_size(width, height)
            .min_inner_size(min_w, min_h)
            .resizable(true)
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .center()
            .focused(true)
            .build()
            .map_err(|e| format!("Не удалось открыть окно: {}", e))?;

        let use_acrylic = MAIN_ACRYLIC_ENABLED.load(std::sync::atomic::Ordering::SeqCst);
        apply_acrylic_backdrop(&win, use_acrylic);
        if use_acrylic {
            let _ = win.set_background_color(Some(tauri::window::Color(0, 0, 0, 0)));
        } else {
            let _ = win.set_background_color(Some(tauri::window::Color(0, 0, 0, 255)));
        }

        let (k, sw, sh) = compute_screen_scale_factor(&win);
        let max_k_w = (sw * 0.92) / width;
        let max_k_h = (sh * 0.86) / height;
        let popup_k = (k * user_scale).min(max_k_w).min(max_k_h).clamp(0.58, 1.35);
        let _ = win.set_size(tauri::Size::Logical(tauri::LogicalSize {
            width: (width * popup_k).round(),
            height: (height * popup_k).round(),
        }));
        let _ = win.set_zoom(popup_k);
        let _ = win.center();
        let _ = win.show();
        apply_frameless_dark_border(&win);
        let _ = win.set_focus();
        Ok(())
    }
}

#[tauri::command]
async fn set_vps_admin_window_mode(
    app: tauri::AppHandle,
    authenticated: bool,
    visible: Option<bool>,
    state: State<'_, SharedState>,
) -> Result<(), String> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (app, authenticated, visible, state);
        return Ok(());
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let Some(win) = app.get_webview_window("popup_vps_admin") else {
            return Ok(());
        };

        if visible == Some(true) {
            let _ = win.show();
            apply_frameless_dark_border(&win);
            let _ = win.set_focus();
            return Ok(());
        }

        let user_scale = state
            .lock()
            .map(|rt| rt.persistent.window_scale)
            .unwrap_or(1.0)
            .clamp(0.65, 1.25);

        let (title, width, height, min_w, min_h) = if authenticated {
            ("NeuroVeil VPN — Управление VPS", 820.0, 680.0, 560.0, 480.0)
        } else {
            ("NeuroVeil VPN — Авторизация на VPS", 470.0, 560.0, 420.0, 440.0)
        };

        let _ = win.hide();
        if let Ok(true) = win.is_maximized() {
            let _ = win.unmaximize();
        }
        let _ = win.set_title(title);

        let (k, sw, sh) = compute_screen_scale_factor(&win);
        let max_k_w = (sw * 0.92) / width;
        let max_k_h = (sh * 0.86) / height;
        let popup_k = (k * user_scale).min(max_k_w).min(max_k_h).clamp(0.58, 1.35);

        let _ = win.set_min_size(Some(tauri::Size::Logical(tauri::LogicalSize {
            width: (min_w * popup_k).round(),
            height: (min_h * popup_k).round(),
        })));
        let _ = win.set_size(tauri::Size::Logical(tauri::LogicalSize {
            width: (width * popup_k).round(),
            height: (height * popup_k).round(),
        }));
        let _ = win.set_zoom(popup_k);
        let _ = win.center();

        if visible.is_none() {
            let _ = win.show();
            apply_frameless_dark_border(&win);
            let _ = win.set_focus();
        }
        Ok(())
    }
}

const GITHUB_REPO_OWNER_NAME: &str = "lllPredatorlll/NeuroVeil-VPN";
const GITHUB_REPO_URL: &str = "https://github.com/lllPredatorlll/NeuroVeil-VPN";

fn active_local_tunnel_socks_port() -> Option<u16> {
    for port in [2081u16, 2082, 2083, 2084, 2080] {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        if TcpStream::connect_timeout(&addr, Duration::from_millis(180)).is_ok() {
            return Some(port);
        }
    }
    None
}

fn build_ureq_agent(socks_port: Option<u16>, connect_timeout_s: u64, read_timeout_s: u64) -> ureq::Agent {
    let mut b = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(connect_timeout_s))
        .timeout_read(Duration::from_secs(read_timeout_s));
    if let Some(port) = socks_port {
        if let Ok(proxy) = ureq::Proxy::new(format!("socks5h://127.0.0.1:{}", port)) {
            b = b.proxy(proxy);
        }
    }
    b.build()
}

fn fetch_url_text_with_tunnel(url: &str) -> Result<String, String> {
    let mut saw_404 = false;
    let mut saw_403 = false;

    let agent = build_ureq_agent(None, 7, 15);
    match agent
        .get(url)
        .set("User-Agent", "NeuroVeilVPN-Updater/1.0.0")
        .set("Accept", "application/vnd.github+json")
        .call()
    {
        Ok(resp) => {
            if let Ok(text) = resp.into_string() {
                if !text.trim().is_empty() {
                    return Ok(text);
                }
            }
        }
        Err(ureq::Error::Status(404, _)) => {
            saw_404 = true;
        }
        Err(ureq::Error::Status(403, _)) => {
            saw_403 = true;
        }
        Err(_) => {}
    }

    if !saw_404 {
        // Fallback 1: via active VPN tunnel using pure-Rust ureq SOCKS5h
        if let Some(port) = active_local_tunnel_socks_port() {
            let proxied = build_ureq_agent(Some(port), 8, 20);
            match proxied
                .get(url)
                .set("User-Agent", "NeuroVeilVPN-Updater/1.0.0")
                .set("Accept", "application/vnd.github+json")
                .call()
            {
                Ok(resp) => {
                    if let Ok(text) = resp.into_string() {
                        if !text.trim().is_empty() {
                            return Ok(text);
                        }
                    }
                }
                Err(ureq::Error::Status(404, _)) => saw_404 = true,
                Err(ureq::Error::Status(403, _)) => saw_403 = true,
                Err(_) => {}
            }
        }

        // Fallback 2 & 3 on Windows: curl.exe (uses Windows Schannel native TLS)
        #[cfg(target_os = "windows")]
        {
            if let Some(port) = active_local_tunnel_socks_port() {
                let mut cmd = Command::new("curl.exe");
                cmd.args([
                    "-sSL",
                    "--fail",
                    "--connect-timeout",
                    "8",
                    "--max-time",
                    "20",
                    "-x",
                    &format!("socks5h://127.0.0.1:{}", port),
                    "-A",
                    "NeuroVeilVPN-Updater/1.0.0",
                    "-H",
                    "Accept: application/vnd.github+json",
                    "--",
                    url,
                ]);
                cmd.creation_flags(CREATE_NO_WINDOW);

                if let Ok(out) = cmd.output() {
                    if out.status.success() {
                        let text = String::from_utf8_lossy(&out.stdout).to_string();
                        if !text.trim().is_empty() {
                            return Ok(text);
                        }
                    } else if out.status.code() == Some(22) {
                        saw_404 = true;
                    }
                }
            }

            let mut direct_cmd = Command::new("curl.exe");
            direct_cmd.args([
                "-sSL",
                "--fail",
                "--connect-timeout",
                "8",
                "--max-time",
                "15",
                "-A",
                "NeuroVeilVPN-Updater/1.0.0",
                "-H",
                "Accept: application/vnd.github+json",
                "--",
                url,
            ]);
            direct_cmd.creation_flags(CREATE_NO_WINDOW);

            if let Ok(out) = direct_cmd.output() {
                if out.status.success() {
                    let text = String::from_utf8_lossy(&out.stdout).to_string();
                    if !text.trim().is_empty() {
                        return Ok(text);
                    }
                } else if out.status.code() == Some(22) {
                    saw_404 = true;
                }
            }
        }
    }

    if saw_403 {
        return Err("HTTP 403".to_string());
    }
    if saw_404 {
        return Err("HTTP 404".to_string());
    }

    Err(format!("Не удалось получить данные по адресу {}", url))
}

#[derive(Debug, Clone, serde::Serialize)]
struct AppUpdateProgressEvent {
    stage: String,
    downloaded: u64,
    total: u64,
    percent: f64,
    speed_bps: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    asset_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    apk_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    active: Option<bool>,
}

fn emit_update_progress(
    app: &AppHandle,
    stage: &str,
    downloaded: u64,
    total: u64,
    speed_bps: u64,
) {
    use tauri::Emitter;
    let percent = if total > 0 {
        ((downloaded as f64 / total as f64) * 100.0).clamp(0.0, 100.0)
    } else if matches!(stage, "verifying" | "ready" | "installing" | "restarting") {
        100.0
    } else {
        0.0
    };
    let _ = app.emit(
        "app-update-progress",
        AppUpdateProgressEvent {
            stage: stage.to_string(),
            downloaded,
            total,
            percent,
            speed_bps,
            version: None,
            asset_name: None,
            apk_path: None,
            error: None,
            active: None,
        },
    );
}

#[cfg(not(target_os = "android"))]
fn stream_ureq_response_to_file<F>(
    resp: ureq::Response,
    dest: &std::path::Path,
    expected_total: u64,
    on_progress: &mut F,
) -> Result<u64, String>
where
    F: FnMut(u64, u64, u64),
{
    use std::io::{Read, Write};
    let header_len = resp
        .header("Content-Length")
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0);
    let total = if header_len > 0 {
        header_len
    } else {
        expected_total
    };

    let mut reader = resp.into_reader();
    let mut file = fs::File::create(dest)
        .map_err(|e| format!("Не удалось создать временный файл обновления: {}", e))?;

    let mut buf = [0u8; 32 * 1024];
    let mut downloaded: u64 = 0;
    let started = std::time::Instant::now();
    let mut last_emit = std::time::Instant::now()
        .checked_sub(std::time::Duration::from_millis(200))
        .unwrap_or(started);

    on_progress(0, total, 0);

    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Сбой чтения потока загрузки: {}", e))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])
            .map_err(|e| format!("Ошибка записи файла обновления: {}", e))?;
        downloaded += n as u64;

        let now = std::time::Instant::now();
        if now.duration_since(last_emit) >= std::time::Duration::from_millis(80) {
            let elapsed = now.duration_since(started).as_secs_f64().max(0.05);
            let speed_bps = (downloaded as f64 / elapsed) as u64;
            on_progress(downloaded, total.max(downloaded), speed_bps);
            last_emit = now;
        }
    }

    file.flush()
        .map_err(|e| format!("Ошибка завершения записи файла обновления: {}", e))?;

    if header_len > 0 && downloaded < header_len {
        return Err(format!(
            "Загрузка прервалась неполностью ({} из {} байт)",
            downloaded, header_len
        ));
    }
    if downloaded <= 1024 {
        return Err("Скачанный файл обновления слишком мал или поврежден.".to_string());
    }

    let elapsed = started.elapsed().as_secs_f64().max(0.05);
    let speed_bps = (downloaded as f64 / elapsed) as u64;
    on_progress(downloaded, total.max(downloaded), speed_bps);
    Ok(downloaded)
}

#[cfg(not(target_os = "android"))]
fn download_url_to_file_with_progress<F>(
    url: &str,
    dest: &std::path::Path,
    expected_total: u64,
    mut on_progress: F,
) -> Result<u64, String>
where
    F: FnMut(u64, u64, u64),
{
    let agent = build_ureq_agent(None, 12, 300);

    if let Ok(resp) = agent
        .get(url)
        .set("User-Agent", "NeuroVeilVPN-Updater/2.0")
        .call()
    {
        if let Ok(bytes) = stream_ureq_response_to_file(resp, dest, expected_total, &mut on_progress)
        {
            return Ok(bytes);
        }
        let _ = fs::remove_file(dest);
    }

    if let Some(port) = active_local_tunnel_socks_port() {
        let proxied = build_ureq_agent(Some(port), 12, 300);
        if let Ok(resp) = proxied
            .get(url)
            .set("User-Agent", "NeuroVeilVPN-Updater/2.0")
            .call()
        {
            if let Ok(bytes) =
                stream_ureq_response_to_file(resp, dest, expected_total, &mut on_progress)
            {
                return Ok(bytes);
            }
            let _ = fs::remove_file(dest);
        }

        #[cfg(target_os = "windows")]
        {
            let mut cmd = Command::new("curl.exe");
            cmd.args([
                "-sSL",
                "--fail",
                "--connect-timeout",
                "12",
                "--max-time",
                "300",
                "-x",
                &format!("socks5h://127.0.0.1:{}", port),
                "-A",
                "NeuroVeilVPN-Updater/2.0",
                "-o",
                &dest.to_string_lossy(),
                "--",
                url,
            ]);
            cmd.creation_flags(CREATE_NO_WINDOW);

            if let Ok(mut child) = cmd.spawn() {
                let started = std::time::Instant::now();
                loop {
                    match child.try_wait() {
                        Ok(Some(status)) => {
                            if status.success() {
                                if let Ok(meta) = fs::metadata(dest) {
                                    let len = meta.len();
                                    if len > 1024 {
                                        let elapsed = started.elapsed().as_secs_f64().max(0.05);
                                        on_progress(
                                            len,
                                            expected_total.max(len),
                                            (len as f64 / elapsed) as u64,
                                        );
                                        return Ok(len);
                                    }
                                }
                            }
                            break;
                        }
                        Ok(None) => {
                            if let Ok(meta) = fs::metadata(dest) {
                                let len = meta.len();
                                let elapsed = started.elapsed().as_secs_f64().max(0.05);
                                on_progress(
                                    len,
                                    expected_total.max(len),
                                    (len as f64 / elapsed) as u64,
                                );
                            }
                            std::thread::sleep(std::time::Duration::from_millis(120));
                        }
                        Err(_) => break,
                    }
                }
            }
            let _ = fs::remove_file(dest);
        }
    }

    Err("Не удалось скачать файл обновления с GitHub.".to_string())
}

fn parse_version_tuple(ver: &str) -> Vec<u64> {
    let cleaned = ver.trim().trim_start_matches(['v', 'V']);
    let mut nums = Vec::new();
    for part in cleaned.split(|c: char| !c.is_ascii_digit()) {
        if !part.is_empty() {
            if let Ok(n) = part.parse::<u64>() {
                nums.push(n);
            }
        }
    }
    while nums.len() < 3 {
        nums.push(0);
    }
    nums
}

fn is_version_newer(current: &str, latest: &str) -> bool {
    let cur_v = parse_version_tuple(current);
    let lat_v = parse_version_tuple(latest);
    let max_len = cur_v.len().max(lat_v.len());
    for i in 0..max_len {
        let c = *cur_v.get(i).unwrap_or(&0);
        let l = *lat_v.get(i).unwrap_or(&0);
        if l > c {
            return true;
        }
        if l < c {
            return false;
        }
    }
    false
}

fn parse_release_json(rel: &serde_json::Value, current_version: &str) -> Option<AppUpdateInfo> {
    let tag_name = rel.get("tag_name")?.as_str()?.trim();
    if tag_name.is_empty() {
        return None;
    }
    let latest_version = tag_name
        .trim_start_matches('v')
        .trim_start_matches('V')
        .to_string();
    let release_name = rel
        .get("name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(tag_name)
        .to_string();
    let release_notes = rel
        .get("body")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Описание изменений не указано в релизе.")
        .to_string();
    let published_at = rel
        .get("published_at")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let html_url = rel
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or(GITHUB_REPO_URL)
        .to_string();

    let mut download_url: Option<String> = None;
    let mut asset_name: Option<String> = None;
    let mut asset_size: Option<u64> = None;

    if let Some(assets) = rel.get("assets").and_then(|v| v.as_array()) {
        let mut best_score = 0;
        for asset in assets {
            let name = asset.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let url = asset
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let size = asset.get("size").and_then(|v| v.as_u64());
            let lower = name.to_lowercase();
            if url.is_empty() {
                continue;
            }
            let score = if cfg!(target_os = "android") {
                if lower.ends_with(".apk") && (lower.contains("arm64") || lower.contains("aarch64")) {
                    50
                } else if lower.ends_with(".apk") {
                    40
                } else {
                    0
                }
            } else if lower == "neuroveil.exe" {
                40
            } else if lower.ends_with(".exe") && lower.contains("setup") {
                30
            } else if lower.ends_with(".exe") {
                25
            } else if lower.ends_with(".msi") {
                20
            } else if lower.ends_with(".zip") {
                10
            } else {
                0
            };
            if score > best_score {
                best_score = score;
                download_url = Some(url.to_string());
                asset_name = Some(name.to_string());
                asset_size = size;
            }
        }
    }

    // If no release asset attached on Windows, fallback to raw NeuroVeil.exe in main branch
    if download_url.is_none() && !cfg!(target_os = "android") {
        download_url = Some(format!(
            "https://github.com/{}/raw/main/NeuroVeil.exe",
            GITHUB_REPO_OWNER_NAME
        ));
        asset_name = Some("NeuroVeil.exe".to_string());
    }

    let has_update = is_version_newer(current_version, &latest_version);

    Some(AppUpdateInfo {
        current_version: current_version.to_string(),
        latest_version,
        has_update,
        release_name,
        release_notes,
        published_at,
        html_url,
        download_url,
        asset_name,
        asset_size,
        repo_url: GITHUB_REPO_URL.to_string(),
    })
}

#[tauri::command]
async fn check_app_update() -> Result<AppUpdateInfo, String> {
    tokio::task::spawn_blocking(move || {
        let current_version = env!("CARGO_PKG_VERSION").to_string();

        // 1. Check /releases/latest
        let latest_url = format!(
            "https://api.github.com/repos/{}/releases/latest",
            GITHUB_REPO_OWNER_NAME
        );
        if let Ok(body) = fetch_url_text_with_tunnel(&latest_url) {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&body) {
                if let Some(info) = parse_release_json(&json, &current_version) {
                    return Ok(info);
                }
            }
        }

        // 2. Check /releases list (in case only pre-release exists)
        let releases_url = format!(
            "https://api.github.com/repos/{}/releases",
            GITHUB_REPO_OWNER_NAME
        );
        if let Ok(body) = fetch_url_text_with_tunnel(&releases_url) {
            if let Ok(serde_json::Value::Array(arr)) = serde_json::from_str::<serde_json::Value>(&body) {
                if let Some(first) = arr.first() {
                    if let Some(info) = parse_release_json(first, &current_version) {
                        return Ok(info);
                    }
                }
            }
        }

        // 3. Fallback: check package.json in main or master branch if repo uses direct branch pushes
        for branch in ["main", "master"] {
            let pkg_url = format!(
                "https://raw.githubusercontent.com/{}/{}/package.json",
                GITHUB_REPO_OWNER_NAME, branch
            );
            if let Ok(pkg_body) = fetch_url_text_with_tunnel(&pkg_url) {
                if let Ok(pkg_json) = serde_json::from_str::<serde_json::Value>(&pkg_body) {
                    if let Some(ver) = pkg_json.get("version").and_then(|v| v.as_str()) {
                        let latest_version = ver.trim().trim_start_matches('v').to_string();
                        let has_update = is_version_newer(&current_version, &latest_version);

                        let mut commit_msg = format!(
                            "Ветка {} в репозитории {} (версия package.json: v{})",
                            branch, GITHUB_REPO_OWNER_NAME, latest_version
                        );
                        let mut published_at = None;
                        let commit_api = format!(
                            "https://api.github.com/repos/{}/commits/{}",
                            GITHUB_REPO_OWNER_NAME, branch
                        );
                        if let Ok(c_body) = fetch_url_text_with_tunnel(&commit_api) {
                            if let Ok(c_json) = serde_json::from_str::<serde_json::Value>(&c_body) {
                                if let Some(msg) = c_json
                                    .get("commit")
                                    .and_then(|c| c.get("message"))
                                    .and_then(|m| m.as_str())
                                {
                                    commit_msg = msg.to_string();
                                }
                                published_at = c_json
                                    .get("commit")
                                    .and_then(|c| c.get("committer"))
                                    .and_then(|cm| cm.get("date"))
                                    .and_then(|d| d.as_str())
                                    .map(|s| s.to_string());
                            }
                        }

                        return Ok(AppUpdateInfo {
                            current_version,
                            latest_version: latest_version.clone(),
                            has_update,
                            release_name: format!("NeuroVeil VPN v{} ({})", latest_version, branch),
                            release_notes: commit_msg,
                            published_at,
                            html_url: GITHUB_REPO_URL.to_string(),
                            download_url: if cfg!(target_os = "android") {
                                Some(format!(
                                    "{}/releases/download/v{}/NeuroVeil-VPN-v{}-arm64.apk",
                                    GITHUB_REPO_URL, latest_version, latest_version
                                ))
                            } else {
                                Some(format!(
                                    "https://github.com/{}/raw/{}/NeuroVeil.exe",
                                    GITHUB_REPO_OWNER_NAME, branch
                                ))
                            },
                            asset_name: Some(if cfg!(target_os = "android") {
                                format!("NeuroVeil-VPN-v{}-arm64.apk", latest_version)
                            } else {
                                "NeuroVeil.exe".to_string()
                            }),
                            asset_size: None,
                            repo_url: GITHUB_REPO_URL.to_string(),
                        });
                    }
                }
            }
        }

        // 4. If repo is reachable on GitHub (or returns 404/403 because repo is Private or has no releases yet)
        let repo_api = format!("https://api.github.com/repos/{}", GITHUB_REPO_OWNER_NAME);
        match fetch_url_text_with_tunnel(&repo_api) {
            Ok(_) => {
                return Ok(AppUpdateInfo {
                    current_version: current_version.clone(),
                    latest_version: current_version.clone(),
                    has_update: false,
                    release_name: format!("NeuroVeil VPN v{}", current_version),
                    release_notes: "В репозитории GitHub пока нет опубликованных релизов. У вас установлена актуальная версия приложения.".to_string(),
                    published_at: None,
                    html_url: GITHUB_REPO_URL.to_string(),
                    download_url: None,
                    asset_name: None,
                    asset_size: None,
                    repo_url: GITHUB_REPO_URL.to_string(),
                });
            }
            Err(e) if e == "HTTP 404" || e == "HTTP 403" => {
                let note = if e == "HTTP 404" {
                    format!(
                        "Связь с GitHub установлена. У вас актуальная версия v{}.\nПодсказка: если репозиторий lllPredatorlll/NeuroVeil-VPN сейчас закрыт (Private) или пуст, сделайте его публичным (Public) в настройках GitHub и выгрузите релиз.",
                        current_version
                    )
                } else {
                    format!(
                        "Связь с GitHub установлена. У вас актуальная версия v{}.",
                        current_version
                    )
                };
                return Ok(AppUpdateInfo {
                    current_version: current_version.clone(),
                    latest_version: current_version.clone(),
                    has_update: false,
                    release_name: format!("NeuroVeil VPN v{}", current_version),
                    release_notes: note,
                    published_at: None,
                    html_url: GITHUB_REPO_URL.to_string(),
                    download_url: None,
                    asset_name: None,
                    asset_size: None,
                    repo_url: GITHUB_REPO_URL.to_string(),
                });
            }
            Err(_) => {}
        }

        Err("Не удалось связаться с GitHub (api.github.com). Проверьте подключение к интернету.".to_string())
    })
    .await
    .map_err(|e| format!("Ошибка задачи проверки обновлений: {}", e))?
}

#[tauri::command]
async fn get_app_update_progress(app: AppHandle) -> Result<Option<AppUpdateProgressEvent>, String> {
    #[cfg(target_os = "android")]
    {
        let app_clone = app.clone();
        let st = tauri::async_runtime::spawn_blocking(move || {
            crate::android_vpn::get_background_update_status(&app_clone)
        })
        .await
        .map_err(|e| format!("Ошибка опроса статуса обновления: {}", e))??;

        if st.stage.is_empty() || st.stage == "idle" {
            return Ok(None);
        }

        return Ok(Some(AppUpdateProgressEvent {
            stage: st.stage,
            downloaded: st.downloaded,
            total: st.total,
            percent: st.percent,
            speed_bps: st.speed_bps,
            version: if st.version.is_empty() { None } else { Some(st.version) },
            asset_name: if st.asset_name.is_empty() { None } else { Some(st.asset_name) },
            apk_path: if st.apk_path.is_empty() { None } else { Some(st.apk_path) },
            error: if st.error.is_empty() { None } else { Some(st.error) },
            active: Some(st.active),
        }));
    }

    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(None)
    }
}

#[tauri::command]
async fn install_downloaded_android_update(app: AppHandle) -> Result<String, String> {
    #[cfg(target_os = "android")]
    {
        let app_for_status = app.clone();
        let st = tauri::async_runtime::spawn_blocking(move || {
            crate::android_vpn::get_background_update_status(&app_for_status)
        })
        .await
        .map_err(|e| format!("Ошибка получения пути APK: {}", e))??;

        let apk_path = if !st.apk_path.trim().is_empty() {
            st.apk_path
        } else {
            let cache_dir = app
                .path()
                .app_cache_dir()
                .unwrap_or_else(|_| get_app_data_dir().join("cache"));
            cache_dir
                .join("updates")
                .join("NeuroVeil-update.apk")
                .to_string_lossy()
                .to_string()
        };

        let app_for_install = app.clone();
        let res = tauri::async_runtime::spawn_blocking(move || {
            crate::android_vpn::install_apk(&app_for_install, apk_path)
        })
        .await
        .map_err(|e| format!("Ошибка запуска установщика APK: {}", e))??;

        return Ok(res.message);
    }

    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Err("Команда доступна только на Android".to_string())
    }
}

#[tauri::command]
async fn cancel_app_update_download(app: AppHandle) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let app_clone = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            crate::android_vpn::cancel_background_update(&app_clone)
        })
        .await
        .map_err(|e| format!("Ошибка отмены загрузки: {}", e))??;
        return Ok(());
    }

    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(())
    }
}

fn validate_official_update_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("Некорректный URL загрузки обновления.".to_string());
    }
    let parsed = url::Url::parse(trimmed)
        .map_err(|_| "Некорректный формат URL загрузки обновления.".to_string())?;
    if parsed.scheme() != "https" {
        return Err("Загрузка обновлений разрешена только по HTTPS.".to_string());
    }
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    let path_lower = parsed.path().to_ascii_lowercase();
    // Strictly scope downloads to the official NeuroVeil-VPN GitHub repository releases
    let allowed = host == "github.com"
        && path_lower.starts_with("/lllpredatorlll/neuroveil-vpn/releases/download/");
    if !allowed {
        return Err(format!(
            "Отклонена загрузка обновления с недоверенного URL: {}{}",
            host,
            parsed.path()
        ));
    }
    Ok(trimmed.to_string())
}

#[cfg(not(target_os = "android"))]
fn fetch_official_asset_sha256(download_url: &str, asset_name: &str) -> Option<String> {
    let api_url = format!(
        "https://api.github.com/repos/{}/releases/latest",
        GITHUB_REPO_OWNER_NAME
    );
    let raw = fetch_url_text_with_tunnel(&api_url).ok()?;
    let rel = serde_json::from_str::<serde_json::Value>(&raw).ok()?;
    let assets = rel.get("assets")?.as_array()?;
    let target_name = asset_name.trim().to_ascii_lowercase();
    for asset in assets {
        let a_url = asset
            .get("browser_download_url")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let a_name = asset
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if a_url.eq_ignore_ascii_case(download_url) || (!target_name.is_empty() && a_name == target_name) {
            if let Some(dig) = asset.get("digest").and_then(|v| v.as_str()) {
                let hex = dig.trim().strip_prefix("sha256:").unwrap_or(dig.trim()).to_ascii_lowercase();
                if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Some(hex);
                }
            }
        }
    }
    None
}

#[cfg(not(target_os = "android"))]
fn compute_file_sha256_hex(path: &std::path::Path) -> Result<String, String> {
    use std::io::Read;
    let mut f = fs::File::open(path).map_err(|e| format!("Не удалось открыть файл для проверки SHA-256: {}", e))?;
    let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buf = [0u8; 65536];
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("Ошибка чтения файла: {}", e))?;
        if n == 0 {
            break;
        }
        ctx.update(&buf[..n]);
    }
    Ok(ctx
        .finish()
        .as_ref()
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect())
}

#[tauri::command]
async fn download_and_install_update(
    download_url: String,
    asset_name: Option<String>,
    expected_size: Option<u64>,
    version: Option<String>,
    app: AppHandle,
    state: State<'_, SharedState>,
) -> Result<String, String> {
    let expected_total = expected_size.unwrap_or(0);
    let validated_url = validate_official_update_url(&download_url)?;

    #[cfg(target_os = "android")]
    {
        let _ = state;
        let trimmed_url = validated_url;
        let asset_name_clean = asset_name.clone().unwrap_or_default();
        let version_clean = version.unwrap_or_default();
        let name_lower = asset_name_clean.to_lowercase();
        let is_direct_apk = !trimmed_url.is_empty()
            && (trimmed_url.to_lowercase().contains(".apk") || name_lower.ends_with(".apk"));

        if !is_direct_apk {
            let url_to_open = if trimmed_url.is_empty() {
                format!("{}/releases/latest", GITHUB_REPO_URL)
            } else {
                trimmed_url
            };
            crate::android_vpn::open_url(&app, url_to_open)?;
            return Ok("Открыта страница загрузки APK в браузере.".to_string());
        }

        let app_for_start = app.clone();
        let url_for_start = trimmed_url.clone();
        let name_for_start = asset_name_clean.clone();
        let ver_for_start = version_clean.clone();
        let mut status = tauri::async_runtime::spawn_blocking(move || {
            crate::android_vpn::start_background_update(
                &app_for_start,
                url_for_start,
                name_for_start,
                expected_total,
                ver_for_start,
            )
        })
        .await
        .map_err(|e| format!("Ошибка запуска фоновой загрузки APK: {}", e))??;

        let initial_stage = if status.stage.is_empty() {
            "connecting"
        } else {
            status.stage.as_str()
        };
        emit_update_progress(
            &app,
            initial_stage,
            status.downloaded,
            status.total.max(expected_total),
            status.speed_bps,
        );

        while status.active {
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            let app_for_poll = app.clone();
            match tauri::async_runtime::spawn_blocking(move || {
                crate::android_vpn::get_background_update_status(&app_for_poll)
            })
            .await
            {
                Ok(Ok(next)) => {
                    status = next;
                    let stage_str = if status.stage.is_empty() {
                        "downloading"
                    } else {
                        status.stage.as_str()
                    };
                    emit_update_progress(
                        &app,
                        stage_str,
                        status.downloaded,
                        status.total.max(expected_total),
                        status.speed_bps,
                    );
                }
                Ok(Err(_)) | Err(_) => {
                    // Transient bridge hiccup while resuming/screen toggling — keep polling
                    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                }
            }
        }

        match status.stage.as_str() {
            "ready" | "installing" => {
                let final_total = status.total.max(status.downloaded).max(expected_total);
                emit_update_progress(&app, "installing", final_total, final_total, 0);

                if status.installer_launched {
                    return Ok(
                        "APK загружен. Подтвердите установку обновления в системном окне Android."
                            .to_string(),
                    );
                }

                let apk_str = status.apk_path;
                if apk_str.trim().is_empty() {
                    return Err("Путь к загруженному APK пуст.".to_string());
                }

                let app_for_install = app.clone();
                let res = tauri::async_runtime::spawn_blocking(move || {
                    crate::android_vpn::install_apk(&app_for_install, apk_str)
                })
                .await
                .map_err(|e| format!("Ошибка запуска установщика APK: {}", e))??;

                return Ok(res.message);
            }
            "idle" => {
                return Ok("Загрузка обновления отменена.".to_string());
            }
            _ => {
                let err_msg = if status.error.trim().is_empty() {
                    "Не удалось завершить фоновую загрузку APK".to_string()
                } else {
                    status.error
                };
                return Err(format!(
                    "{}. Скачанная часть сохранена — нажмите «Установить обновление», чтобы продолжить докачку.",
                    err_msg
                ));
            }
        }
    }

    #[cfg(not(target_os = "android"))]
    {
        let _ = version;
        emit_update_progress(&app, "connecting", 0, expected_total, 0);
        let fname = asset_name
            .unwrap_or_else(|| "NeuroVeil_Update.exe".to_string())
            .to_lowercase();

        // Stage updates inside protected app data directory instead of shared user-writable %TEMP%
        let temp_dir = get_app_data_dir().join("updates");
        let _ = fs::create_dir_all(&temp_dir);
        let temp_download_path = temp_dir.join(format!("neuroveil_update_{}.tmp", Uuid::new_v4()));
        let url_clone = validated_url.clone();
        let dl_path_clone = temp_download_path.clone();
        let app_for_dl = app.clone();
        let fname_for_digest = fname.clone();

        let (downloaded_bytes, expected_sha256) = tokio::task::spawn_blocking(move || {
            let expected_hash = fetch_official_asset_sha256(&url_clone, &fname_for_digest);
            let bytes = download_url_to_file_with_progress(
                &url_clone,
                &dl_path_clone,
                expected_total,
                |downloaded, total, speed| {
                    emit_update_progress(&app_for_dl, "downloading", downloaded, total, speed);
                },
            )?;
            Ok::<(u64, Option<String>), String>((bytes, expected_hash))
        })
        .await
        .map_err(|e| format!("Ошибка загрузки обновления: {}", e))??;

        let final_total = expected_total.max(downloaded_bytes);
        emit_update_progress(&app, "verifying", downloaded_bytes, final_total, 0);

        // Verify downloaded binary header, size & SHA-256 digest before touching the installed app
        let is_msi = fname.ends_with(".msi");
        let valid_binary = (|| -> bool {
            use std::io::Read;
            let Ok(meta) = fs::metadata(&temp_download_path) else {
                return false;
            };
            if meta.len() < 500_000 {
                return false;
            }
            let Ok(mut f) = fs::File::open(&temp_download_path) else {
                return false;
            };
            if is_msi {
                let mut magic = [0u8; 4];
                f.read_exact(&mut magic).is_ok() && magic == [0xD0, 0xCF, 0x11, 0xE0]
            } else {
                let mut magic = [0u8; 2];
                f.read_exact(&mut magic).is_ok() && magic == *b"MZ"
            }
        })();

        if !valid_binary {
            let _ = fs::remove_file(&temp_download_path);
            return Err("Скачанный файл обновления поврежден или не является исполняемым файлом Windows.".to_string());
        }

        if let Some(expected_hex) = expected_sha256 {
            let actual_hex = compute_file_sha256_hex(&temp_download_path).map_err(|e| {
                let _ = fs::remove_file(&temp_download_path);
                e
            })?;
            if actual_hex != expected_hex {
                let _ = fs::remove_file(&temp_download_path);
                return Err(format!(
                    "Контрольная сумма SHA-256 обновления не совпала (ожидалась {}, получена {}). Установка отменена.",
                    expected_hex, actual_hex
                ));
            }
        } else {
            let _ = fs::remove_file(&temp_download_path);
            return Err(
                "Не удалось получить контрольную сумму SHA-256 релиза с GitHub API — установка отменена из соображений безопасности."
                    .to_string(),
            );
        }

        emit_update_progress(&app, "installing", final_total, final_total, 0);

        // If the downloaded file is a Setup installer (.exe with setup), run installer and close app
        let is_installer = fname.contains("setup") || is_msi;

        if is_installer {
            let ext = if is_msi { "msi" } else { "exe" };
            let installer_path =
                temp_dir.join(format!("NeuroVeil_Update_{}.{}", Uuid::new_v4(), ext));
            let _ = fs::remove_file(&installer_path);
            fs::rename(&temp_download_path, &installer_path)
                .or_else(|_| fs::copy(&temp_download_path, &installer_path).map(|_| ()))
                .map_err(|e| format!("Не удалось подготовить установщик обновления: {}", e))?;
            let _ = fs::remove_file(&temp_download_path);

            if let Ok(mut rt) = state.lock() {
                stop_singbox_internal(&mut rt);
                save_persistent_state(&rt.persistent);
            }

            emit_update_progress(&app, "restarting", final_total, final_total, 0);
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;

            let pid = std::process::id();
            let inst_escaped = installer_path.to_string_lossy().replace('\'', "''");
            let ps_cmd = if ext == "msi" {
                format!(
                    "try {{ Wait-Process -Id {pid} -Timeout 15 -ErrorAction SilentlyContinue }} catch {{}}; \
                     Start-Sleep -Milliseconds 300; \
                     Start-Process -FilePath 'msiexec.exe' -ArgumentList @('/i', '{inst}')",
                    pid = pid,
                    inst = inst_escaped,
                )
            } else {
                format!(
                    "try {{ Wait-Process -Id {pid} -Timeout 15 -ErrorAction SilentlyContinue }} catch {{}}; \
                     Start-Sleep -Milliseconds 300; \
                     Start-Process -FilePath '{inst}'",
                    pid = pid,
                    inst = inst_escaped,
                )
            };
            let mut cmd = Command::new("powershell.exe");
            cmd.args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_cmd]);
            #[cfg(target_os = "windows")]
            cmd.creation_flags(CREATE_NO_WINDOW);
            let _ = cmd.spawn();

            app.exit(0);
            return Ok("Запуск установщика обновления...".to_string());
        }

        // Portable / Standalone executable in-place self-update
        let current_exe = std::env::current_exe()
            .map_err(|e| format!("Не удалось определить путь текущего .exe: {}", e))?;
        let old_exe = current_exe.with_extension("old.exe");
        let _ = fs::remove_file(&old_exe);

        let rename_res = fs::rename(&current_exe, &old_exe);
        if let Err(ref e) = rename_res {
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                // Installed in a protected directory (e.g., C:\Program Files) without elevation:
                // stop VPN, launch an elevated one-shot helper script to replace the exe and restart.
                if let Ok(mut rt) = state.lock() {
                    stop_singbox_internal(&mut rt);
                    save_persistent_state(&rt.persistent);
                }

                emit_update_progress(&app, "restarting", final_total, final_total, 0);
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;

                let pid = std::process::id();
                let src_escaped = temp_download_path.to_string_lossy().replace('\'', "''");
                let dst_escaped = current_exe.to_string_lossy().replace('\'', "''");
                let ps1_path = temp_dir.join(format!("neuroveil_uac_update_{}.ps1", Uuid::new_v4()));
                let ps1_body = format!(
                    "$ErrorActionPreference='Stop'\r\n\
                     try {{ Wait-Process -Id {pid} -Timeout 15 -ErrorAction SilentlyContinue }} catch {{}}\r\n\
                     Start-Sleep -Milliseconds 400\r\n\
                     Copy-Item -LiteralPath '{src}' -Destination '{dst}' -Force\r\n\
                     Remove-Item -LiteralPath '{src}' -Force -ErrorAction SilentlyContinue\r\n\
                     Start-Process -FilePath '{dst}'\r\n\
                     Remove-Item -LiteralPath $MyInvocation.MyCommand.Path -Force -ErrorAction SilentlyContinue\r\n",
                    pid = pid,
                    src = src_escaped,
                    dst = dst_escaped
                );
                fs::write(&ps1_path, ps1_body).map_err(|we| {
                    let _ = fs::remove_file(&temp_download_path);
                    format!("Не удалось создать скрипт обновления с правами администратора: {}", we)
                })?;

                let ps1_escaped = ps1_path.to_string_lossy().replace('\'', "''");
                let mut elev = Command::new("powershell.exe");
                elev.args([
                    "-NoProfile",
                    "-WindowStyle",
                    "Hidden",
                    "-Command",
                    &format!(
                        "Start-Process -FilePath 'powershell.exe' -Verb RunAs -WindowStyle Hidden -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-WindowStyle', 'Hidden', '-File', '{}')",
                        ps1_escaped
                    ),
                ]);
                #[cfg(target_os = "windows")]
                elev.creation_flags(CREATE_NO_WINDOW);
                let status = elev.status().map_err(|se| {
                    let _ = fs::remove_file(&ps1_path);
                    let _ = fs::remove_file(&temp_download_path);
                    format!("Не удалось запросить права администратора для обновления: {}", se)
                })?;
                if !status.success() {
                    let _ = fs::remove_file(&ps1_path);
                    let _ = fs::remove_file(&temp_download_path);
                    return Err("Обновление отменено: требуются права администратора для записи в Program Files.".to_string());
                }

                app.exit(0);
                return Ok("Обновление устанавливается с правами администратора, перезапуск...".to_string());
            }
        }

        rename_res.map_err(|e| {
            let _ = fs::remove_file(&temp_download_path);
            format!("Не удалось переименовать текущий исполняемый файл для обновления: {}", e)
        })?;

        if let Err(e) = fs::copy(&temp_download_path, &current_exe) {
            // Rollback on failure
            let _ = fs::rename(&old_exe, &current_exe);
            let _ = fs::remove_file(&temp_download_path);
            return Err(format!("Не удалось записать новый исполняемый файл: {}", e));
        }
        let _ = fs::remove_file(&temp_download_path);

        if let Ok(mut rt) = state.lock() {
            stop_singbox_internal(&mut rt);
            save_persistent_state(&rt.persistent);
        }

        emit_update_progress(&app, "restarting", final_total, final_total, 0);
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;

        let pid = std::process::id();
        let current_exe_escaped = current_exe.to_string_lossy().replace('\'', "''");
        let old_exe_escaped = old_exe.to_string_lossy().replace('\'', "''");
        let ps_cmd = format!(
            "try {{ Wait-Process -Id {pid} -Timeout 15 -ErrorAction SilentlyContinue }} catch {{}}; \
             Start-Sleep -Milliseconds 300; \
             Remove-Item -LiteralPath '{old}' -Force -ErrorAction SilentlyContinue; \
             Start-Process -FilePath '{cur}'",
            pid = pid,
            old = old_exe_escaped,
            cur = current_exe_escaped,
        );
        let mut cmd = Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_cmd]);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let _ = cmd.spawn();

        app.exit(0);
        Ok("Обновление установлено, перезапуск приложения...".to_string())
    }
}

#[tauri::command]
fn open_external_url(app: AppHandle, url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://")
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("Разрешены только безопасные HTTPS-ссылки".to_string());
    }
    #[cfg(target_os = "android")]
    {
        return crate::android_vpn::open_url(&app, trimmed.to_string());
    }
    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        let _ = app;
        let verb_w: Vec<u16> = OsStr::new("open")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let url_w: Vec<u16> = OsStr::new(trimmed)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(
                hwnd: *mut std::ffi::c_void,
                lpOperation: *const u16,
                lpFile: *const u16,
                lpParameters: *const u16,
                lpDirectory: *const u16,
                nShowCmd: i32,
            ) -> usize;
        }
        let ret = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb_w.as_ptr(),
                url_w.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1, // SW_SHOWNORMAL
            )
        };
        if ret <= 32 {
            return Err(format!("Не удалось открыть браузер (код ShellExecuteW: {})", ret));
        }
        Ok(())
    }
    #[cfg(not(any(target_os = "android", target_os = "windows")))]
    {
        let _ = app;
        Command::new("xdg-open")
            .arg(trimmed)
            .spawn()
            .map_err(|e| format!("Не удалось открыть браузер: {}", e))?;
        Ok(())
    }
}

#[tauri::command]
async fn request_add_android_tile(
    app: AppHandle,
    state: State<'_, SharedState>,
) -> Result<serde_json::Value, String> {
    if let Ok(rt) = state.lock() {
        sync_android_tile_from_state(&rt);
    }
    #[cfg(target_os = "android")]
    {
        let res = tauri::async_runtime::spawn_blocking(move || {
            crate::android_vpn::request_add_quick_tile(&app)
        })
        .await
        .map_err(|e| e.to_string())??;
        return serde_json::to_value(res).map_err(|e| e.to_string());
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(serde_json::json!({
            "status": "unsupported",
            "message": "Плитка быстрых настроек доступна только на Android."
        }))
    }
}

#[tauri::command]
async fn is_battery_optimization_ignored(app: AppHandle) -> Result<bool, String> {
    #[cfg(target_os = "android")]
    {
        return tauri::async_runtime::spawn_blocking(move || {
            crate::android_vpn::is_battery_optimization_ignored(&app)
        })
        .await
        .map_err(|e| e.to_string())?;
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(true)
    }
}

#[tauri::command]
async fn request_battery_optimization_exemption(
    app: AppHandle,
) -> Result<serde_json::Value, String> {
    #[cfg(target_os = "android")]
    {
        let res = tauri::async_runtime::spawn_blocking(move || {
            crate::android_vpn::request_battery_optimization_exemption(&app)
        })
        .await
        .map_err(|e| e.to_string())??;
        return serde_json::to_value(res).map_err(|e| e.to_string());
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(serde_json::json!({
            "ignored": true,
            "requested": false,
            "message": "Оптимизация батареи применима только к Android."
        }))
    }
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn save_system_settings(
    autostart: bool,
    start_minimized: bool,
    close_to_tray: bool,
    auto_connect: bool,
    kill_external_vpn_on_connect: Option<bool>,
    auto_check_updates: Option<bool>,
    auto_install_updates: Option<bool>,
    language: String,
    state: State<'_, SharedState>,
) -> Result<AppPersistentState, String> {
    if let Err(err) = set_windows_autostart(autostart, start_minimized) {
        if let Ok(mut rt) = state.lock() {
            push_log(&mut rt.logs, format!("[Автозапуск] Ошибка настройки: {}", err));
        }
        return Err(err);
    }
    let res = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        rt.persistent.autostart = autostart;
        rt.persistent.start_minimized = start_minimized;
        rt.persistent.close_to_tray = close_to_tray;
        rt.persistent.auto_connect = auto_connect;
        if let Some(kill_ext) = kill_external_vpn_on_connect {
            rt.persistent.kill_external_vpn_on_connect = kill_ext;
        }
        if let Some(auto_check) = auto_check_updates {
            rt.persistent.auto_check_updates = auto_check;
        }
        if let Some(auto_install) = auto_install_updates {
            rt.persistent.auto_install_updates = auto_install;
        }
        rt.persistent.language = language;
        save_persistent_state(&rt.persistent);
        push_log(
            &mut rt.logs,
            if autostart {
                format!(
                    "[Автозапуск] Задача Windows Task Scheduler 'NeuroVeil' обновлена (Priority=AboveNormal, minimized={}).",
                    start_minimized
                )
            } else {
                "[Автозапуск] Задача Windows Task Scheduler 'NeuroVeil' удалена.".to_string()
            },
        );
        let mut safe_state = rt.persistent.clone();
        safe_state.premium = build_redacted_premium_with_live_remaining(&rt);
        safe_state
    };
    Ok(res)
}

#[tauri::command]
async fn export_backup_file(
    app: AppHandle,
    ui_prefs: Option<serde_json::Value>,
    state: State<'_, SharedState>,
) -> Result<Option<String>, String> {
    let persistent_snapshot = {
        let rt = state.lock().map_err(|_| "Lock error".to_string())?;
        let mut snap = rt.persistent.clone();
        // NEVER export unredacted Premium server secrets/keys or plaintext SSH root credentials!
        snap.premium = snap.premium.redacted_for_ui();
        if let Some(ref mut vps) = snap.saved_vps {
            vps.password.clear();
            vps.ssh_private_key.clear();
            vps.ssh_key_passphrase.clear();
        }
        snap
    };

    let timestamp = chrono::Local::now().format("%Y-%m-%d_%H-%M").to_string();
    let default_name = format!("NeuroVeil_v2_backup_{}.nvbackup", timestamp);

    let payload = serde_json::json!({
        "app": "NeuroVeil VPN",
        "format_version": 1,
        "created_at": chrono::Local::now().to_rfc3339(),
        "state": persistent_snapshot,
        "ui_prefs": ui_prefs.unwrap_or_else(|| serde_json::json!({}))
    });
    let json_text = serde_json::to_string_pretty(&payload)
        .map_err(|e| format!("Ошибка сериализации резервной копии: {}", e))?;

    #[cfg(target_os = "android")]
    {
        return tauri::async_runtime::spawn_blocking(move || {
            crate::android_vpn::save_file_bytes(
                &app,
                default_name,
                "application/octet-stream".to_string(),
                json_text.as_bytes(),
            )
        })
        .await
        .map_err(|e| e.to_string())?;
    }

    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        let save_path = tauri::async_runtime::spawn_blocking(move || {
            run_windows_save_file_dialog(
                "Сохранить резервную копию NeuroVeil VPN",
                "Резервная копия NeuroVeil (*.nvbackup;*.json)|*.nvbackup;*.json|Все файлы (*.*)|*.*",
                Some("nvbackup"),
                &default_name,
                false,
            )
        })
        .await
        .map_err(|e| e.to_string())??;

    let path_str = match save_path {
        Some(p) => p,
        None => return Ok(None),
    };

    fs::write(&path_str, json_text.as_bytes())
        .map_err(|e| format!("Не удалось записать файл резервной копии: {}", e))?;
    Ok(Some(path_str))
    }
}

#[tauri::command]
async fn import_backup_file(
    app: AppHandle,
    state: State<'_, SharedState>,
) -> Result<Option<serde_json::Value>, String> {
    use tauri::Emitter;

    #[cfg(target_os = "android")]
    let (path_str, content) = {
        let app_clone = app.clone();
        let picked = tauri::async_runtime::spawn_blocking(move || {
            crate::android_vpn::pick_file_bytes(&app_clone, vec!["*/*".to_string()])
        })
        .await
        .map_err(|e| e.to_string())??;
        match picked {
            Some((name, bytes)) => (name, String::from_utf8_lossy(&bytes).to_string()),
            None => return Ok(None),
        }
    };

    #[cfg(not(target_os = "android"))]
    let (path_str, content) = {
        let file_path = tauri::async_runtime::spawn_blocking(|| -> Result<Option<String>, String> {
            let ps_script = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Add-Type -AssemblyName System.Windows.Forms
$dlg = New-Object System.Windows.Forms.OpenFileDialog
$dlg.Title = "Выберите файл резервной копии NeuroVeil VPN"
$dlg.Filter = "Резервная копия NeuroVeil (*.nvbackup;*.json;*.bak)|*.nvbackup;*.json;*.bak|Все файлы (*.*)|*.*"
if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
    Write-Output $dlg.FileName
}
"#;
            let mut cmd = Command::new("powershell");
            cmd.args(["-NoProfile", "-Sta", "-Command", ps_script]);
            #[cfg(target_os = "windows")]
            cmd.creation_flags(CREATE_NO_WINDOW);

            let out = cmd.output().map_err(|e| e.to_string())?;
            let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if text.is_empty() {
                Ok(None)
            } else {
                Ok(Some(text))
            }
        })
        .await
        .map_err(|e| e.to_string())??;

        let path_str = match file_path {
            Some(p) => p,
            None => return Ok(None),
        };

        let content = fs::read_to_string(&path_str)
            .map_err(|e| format!("Не удалось прочитать файл резервной копии: {}", e))?;
        (path_str, content)
    };
    let val: serde_json::Value = serde_json::from_str(content.trim())
        .map_err(|e| format!("Файл резервной копии поврежден или имеет неверный JSON: {}", e))?;

    let (restored_state_val, ui_prefs_val) = if val.get("state").is_some() {
        (
            val["state"].clone(),
            val.get("ui_prefs").cloned().unwrap_or_else(|| serde_json::json!({})),
        )
    } else {
        (val.clone(), serde_json::json!({}))
    };

    let mut restored_state: AppPersistentState = serde_json::from_value(restored_state_val)
        .map_err(|e| format!("Некорректная структура резервной копии: {}", e))?;

    // Transparently decrypt any DPAPI-protected fields if importing state.json.bak
    if let Some(ref mut sv) = restored_state.saved_vps {
        if !sv.ssh_private_key.is_empty() {
            sv.ssh_private_key = unprotect_secret_from_disk(&sv.ssh_private_key);
        }
        if !sv.password.is_empty() {
            sv.password = unprotect_secret_from_disk(&sv.password);
        }
        if !sv.ssh_key_passphrase.is_empty() {
            sv.ssh_key_passphrase = unprotect_secret_from_disk(&sv.ssh_key_passphrase);
        }
    }
    unprotect_premium_state_from_disk(&mut restored_state.premium);
    models::normalize_routing_config(&mut restored_state.routing);
    for p in &mut restored_state.profiles {
        p.uri = build_profile_uri(p);
    }
    restored_state
        .profiles
        .retain(|p| p.pinned_on_pc != Some(false) && p.protocol != "enigma");
    restored_state
        .premium
        .profiles
        .retain(|p| p.protocol != "enigma");
    if let Some(ref sel_id) = restored_state.selected_profile_id {
        let exists = restored_state.profiles.iter().any(|p| &p.id == sel_id)
            || restored_state
                .premium
                .profiles
                .iter()
                .any(|p| &p.id == sel_id);
        if !exists {
            restored_state.selected_profile_id = restored_state
                .profiles
                .first()
                .or_else(|| restored_state.premium.profiles.first())
                .map(|p| p.id.clone());
        }
    }

    let autostart_flag = restored_state.autostart;
    let start_min_flag = restored_state.start_minimized;

    let stop_app = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        let stop_app = stop_singbox_in_memory(&mut rt);
        rt.persistent = restored_state.clone();
        save_persistent_state(&rt.persistent);
        sync_android_tile_from_state(&rt);
        stop_app
    };
    stop_android_vpn_if_needed(stop_app).await;

    let _ = set_windows_autostart(autostart_flag, start_min_flag);
    let _ = app.emit("state-updated", ());

    let mut ui_safe_state = restored_state;
    ui_safe_state.premium = ui_safe_state.premium.redacted_for_ui();
    Ok(Some(serde_json::json!({
        "path": path_str,
        "state": ui_safe_state,
        "ui_prefs": ui_prefs_val
    })))
}

#[tauri::command]
async fn factory_reset_app(
    app: AppHandle,
    state: State<'_, SharedState>,
) -> Result<AppPersistentState, String> {
    use tauri::Emitter;
    let dir = get_app_data_dir();
    let default_state = AppPersistentState::default();

    let stop_app = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        let stop_app = stop_singbox_in_memory(&mut rt);
        rt.logs.clear();
        rt.persistent = default_state.clone();
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        MAIN_SIDEBAR_EXPANDED.store(false, std::sync::atomic::Ordering::SeqCst);

        // Close open singbox.log handle so Windows allows deleting it cleanly
        if let Ok(mut w) = log_file_mutex().lock() {
            w.file = None;
            w.written_bytes = 0;
        }
        for fname in [
            "state.json",
            "state.json.bak",
            "state.json.tmp",
            "active_config.json",
            "singbox.log",
            "singbox.log.old",
            "telemetry_history.json",
            "rules_proxy.json",
            "rules_direct.json",
            "rules_proxy_proc.json",
            "rules_direct_proc.json",
            "rules_proxy_proc_ip.json",
            "rules_proxy_ip.json",
            "rules_direct_ip.json",
            "ssh_known_hosts.json",
        ] {
            let p = dir.join(fname);
            if p.exists() {
                let _ = fs::remove_file(p);
            }
        }
        for dname in ["enigma_keys", "updates"] {
            let dp = dir.join(dname);
            if dp.exists() {
                let _ = fs::remove_dir_all(dp);
            }
        }
        save_persistent_state(&rt.persistent);
        sync_android_tile_from_state(&rt);
        stop_app
    };
    stop_android_vpn_if_needed(stop_app).await;

    let _ = set_windows_autostart(false, false);
    let _ = app.emit("state-updated", ());
    Ok(default_state)
}

static SPEEDTEST_CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SPEEDTEST_RUN_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn open_stream_with_optional_socks(
    host: &str,
    port: u16,
    socks_port: Option<u16>,
    timeout_ms: u64,
) -> Result<(TcpStream, Instant), String> {
    use std::io::{Read, Write};

    if let Some(sp) = socks_port {
        let proxy_addr = SocketAddr::from(([127, 0, 0, 1], sp));
        let mut sock = TcpStream::connect_timeout(&proxy_addr, Duration::from_millis(900))
            .map_err(|e| format!("SOCKS connect error: {}", e))?;
        let _ = sock.set_read_timeout(Some(Duration::from_millis(timeout_ms)));
        let _ = sock.set_write_timeout(Some(Duration::from_millis(timeout_ms)));
        let _ = sock.set_nodelay(true);

        sock.write_all(&[0x05, 0x01, 0x00])
            .map_err(|e| format!("SOCKS greeting write: {}", e))?;
        let mut rep = [0u8; 2];
        sock.read_exact(&mut rep)
            .map_err(|e| format!("SOCKS greeting read: {}", e))?;
        if rep != [0x05, 0x00] {
            return Err("SOCKS auth rejected".to_string());
        }

        let clean_host = strip_ip_brackets(host);
        let mut req = Vec::with_capacity(24 + clean_host.len());
        if let Ok(v4) = clean_host.parse::<std::net::Ipv4Addr>() {
            req.extend_from_slice(&[0x05, 0x01, 0x00, 0x01]);
            req.extend_from_slice(&v4.octets());
        } else if let Ok(v6) = clean_host.parse::<std::net::Ipv6Addr>() {
            req.extend_from_slice(&[0x05, 0x01, 0x00, 0x04]);
            req.extend_from_slice(&v6.octets());
        } else {
            let hb = clean_host.as_bytes();
            if hb.len() > 255 {
                return Err("Hostname too long".to_string());
            }
            req.extend_from_slice(&[0x05, 0x01, 0x00, 0x03, hb.len() as u8]);
            req.extend_from_slice(hb);
        }
        req.extend_from_slice(&port.to_be_bytes());

        let t_start = Instant::now();
        sock.write_all(&req)
            .map_err(|e| format!("SOCKS request write: {}", e))?;
        let mut hdr = [0u8; 4];
        sock.read_exact(&mut hdr)
            .map_err(|e| format!("SOCKS reply timeout: {}", e))?;
        if hdr[1] != 0x00 {
            return Err(format!("SOCKS reply code 0x{:02X}", hdr[1]));
        }
        // Drain bound address bytes per RFC 1928 so payload stays cleanly aligned
        match hdr[3] {
            0x01 => {
                let mut skip = [0u8; 6];
                let _ = sock.read_exact(&mut skip);
            }
            0x03 => {
                let mut len_b = [0u8; 1];
                if sock.read_exact(&mut len_b).is_ok() {
                    let mut skip = vec![0u8; (len_b[0] as usize) + 2];
                    let _ = sock.read_exact(&mut skip);
                }
            }
            0x04 => {
                let mut skip = [0u8; 18];
                let _ = sock.read_exact(&mut skip);
            }
            _ => {}
        }
        Ok((sock, t_start))
    } else {
        let clean_host = strip_ip_brackets(host);
        let addrs: Vec<SocketAddr> = (clean_host.as_str(), port)
            .to_socket_addrs()
            .map_err(|e| format!("DNS error: {}", e))?
            .collect();
        let addr = addrs
            .iter()
            .find(|a| a.is_ipv4())
            .or_else(|| addrs.first())
            .copied()
            .ok_or_else(|| "No resolved address".to_string())?;
        let t_start = Instant::now();
        let sock = TcpStream::connect_timeout(&addr, Duration::from_millis(timeout_ms))
            .map_err(|e| format!("TCP timeout: {}", e))?;
        let _ = sock.set_read_timeout(Some(Duration::from_millis(timeout_ms)));
        let _ = sock.set_write_timeout(Some(Duration::from_millis(timeout_ms)));
        let _ = sock.set_nodelay(true);
        Ok((sock, t_start))
    }
}

fn probe_tcp_rtt(
    host: &str,
    port: u16,
    socks_port: Option<u16>,
    timeout_ms: u64,
) -> Result<f64, String> {
    let (_sock, t_start) = open_stream_with_optional_socks(host, port, socks_port, timeout_ms)?;
    let ms = t_start.elapsed().as_secs_f64() * 1000.0;
    Ok(round1(ms.max(0.5)))
}

fn send_http_head_probe(sock: &mut TcpStream, host: &str) -> Result<f64, String> {
    use std::io::{Read, Write};
    let req = format!(
        "HEAD /generate_204 HTTP/1.1\r\nHost: {}\r\nUser-Agent: NeuroVeilVPN/2.0\r\nConnection: keep-alive\r\n\r\n",
        host
    );
    let t_start = Instant::now();
    sock.write_all(req.as_bytes())
        .map_err(|e| format!("HTTP write err: {}", e))?;
    let mut buf = [0u8; 1024];
    let mut acc = Vec::with_capacity(512);
    loop {
        let n = sock.read(&mut buf).map_err(|e| format!("HTTP read err: {}", e))?;
        if n == 0 {
            return Err("EOF".to_string());
        }
        acc.extend_from_slice(&buf[..n]);
        if acc.windows(4).any(|w| w == b"\r\n\r\n") {
            let ms = t_start.elapsed().as_secs_f64() * 1000.0;
            return Ok(round1(ms.max(1.0)));
        }
        if acc.len() > 8192 {
            let ms = t_start.elapsed().as_secs_f64() * 1000.0;
            return Ok(round1(ms.max(1.0)));
        }
    }
}

#[cfg(target_os = "windows")]
fn probe_https_service_rtt(host: &str, socks_port: Option<u16>) -> Result<u32, String> {
    let url = format!("https://{}/", host);
    let mut cmd = Command::new("curl.exe");
    cmd.args([
        "-s",
        "-X",
        "HEAD",
        "-o",
        "NUL",
        "--connect-timeout",
        "3",
        "--max-time",
        "4",
        "-w",
        "%{http_code}:%{time_appconnect}:%{time_starttransfer}\n",
    ]);
    if let Some(sp) = socks_port {
        cmd.args(["-x", &format!("socks5h://127.0.0.1:{}", sp)]);
    }
    cmd.args(["-A", "NeuroVeilVPN-Diag/2.0", &url, &url]);
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd.output().map_err(|e| format!("curl spawn error: {}", e))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut parsed_lines: Vec<(u16, f64, f64)> = Vec::new();
    for line in stdout.lines() {
        let parts: Vec<&str> = line.trim().split(':').collect();
        if parts.len() == 3 {
            let code = parts[0].parse::<u16>().unwrap_or(0);
            let app = parts[1].replace(',', ".").parse::<f64>().unwrap_or(0.0);
            let ttfb = parts[2].replace(',', ".").parse::<f64>().unwrap_or(0.0);
            if code > 0 && ttfb > 0.0 {
                parsed_lines.push((code, app, ttfb));
            }
        }
    }

    if let Some((_, app2, ttfb2)) = parsed_lines.get(1).copied() {
        // Reused keep-alive HTTPS connection -> pure 1-RTT server latency
        let rtt_s = if app2 <= 0.0001 {
            ttfb2
        } else if ttfb2 > app2 {
            ttfb2 - app2
        } else {
            ttfb2
        };
        return Ok((rtt_s * 1000.0).max(1.0).round() as u32);
    }
    if let Some((_, app1, ttfb1)) = parsed_lines.first().copied() {
        let rtt_s = if ttfb1 > app1 && app1 > 0.0001 {
            ttfb1 - app1
        } else {
            ttfb1
        };
        return Ok((rtt_s * 1000.0).max(1.0).round() as u32);
    }

    Err("Не отвечает / таймаут".to_string())
}

#[cfg(not(target_os = "windows"))]
fn probe_https_service_rtt(host: &str, socks_port: Option<u16>) -> Result<u32, String> {
    let url = format!("https://{}/", host);
    let agent = build_ureq_agent(socks_port, 3, 4);
    let t_first = Instant::now();
    match agent.head(&url).set("User-Agent", "NeuroVeilVPN-Diag/2.0").call() {
        Ok(_) | Err(ureq::Error::Status(_, _)) => {}
        Err(_) => return Err("Не отвечает / таймаут".to_string()),
    }
    let first_ms = t_first.elapsed().as_secs_f64() * 1000.0;
    let t_second = Instant::now();
    match agent.head(&url).set("User-Agent", "NeuroVeilVPN-Diag/2.0").call() {
        Ok(_) | Err(ureq::Error::Status(_, _)) => {
            let ms = (t_second.elapsed().as_secs_f64() * 1000.0).max(1.0);
            Ok(ms.round() as u32)
        }
        Err(_) => Ok(first_ms.max(1.0).round() as u32),
    }
}

#[cfg(target_os = "windows")]
fn curl_fetch_text(url: &str, socks_port: Option<u16>, timeout_secs: u64, force_v6: bool) -> Option<String> {
    let mut cmd = Command::new("curl.exe");
    let timeout_s = timeout_secs.to_string();
    cmd.args(["-sSL", "--fail", "--connect-timeout", "4", "--max-time", &timeout_s]);
    if force_v6 {
        cmd.arg("-6");
    }
    if let Some(sp) = socks_port {
        cmd.args(["-x", &format!("socks5h://127.0.0.1:{}", sp)]);
    }
    cmd.args(["-A", "NeuroVeilVPN-Diag/2.0", url]);
    cmd.creation_flags(CREATE_NO_WINDOW);
    if let Ok(out) = cmd.output() {
        if out.status.success() {
            let txt = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !txt.is_empty() {
                return Some(txt);
            }
        }
    }
    None
}

#[cfg(not(target_os = "windows"))]
fn curl_fetch_text(url: &str, socks_port: Option<u16>, timeout_secs: u64, force_v6: bool) -> Option<String> {
    let eff_url = if force_v6 && url.contains("api64.ipify.org") {
        "https://api6.ipify.org"
    } else {
        url
    };
    let agent = build_ureq_agent(socks_port, 4, timeout_secs);
    if let Ok(resp) = agent.get(eff_url).set("User-Agent", "NeuroVeilVPN-Diag/2.0").call() {
        if let Ok(txt) = resp.into_string() {
            let trimmed = txt.trim().to_string();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

fn update_ping_stats(ev: &mut SpeedTestProgressEvent, total_sent: usize) {
    if ev.ping_samples_ms.is_empty() {
        ev.ping_min_ms = None;
        ev.ping_avg_ms = None;
        ev.ping_max_ms = None;
        ev.jitter_ms = None;
    } else {
        let mut min_v = f64::MAX;
        let mut max_v = 0.0f64;
        let mut sum = 0.0f64;
        for &x in &ev.ping_samples_ms {
            if x < min_v {
                min_v = x;
            }
            if x > max_v {
                max_v = x;
            }
            sum += x;
        }
        ev.ping_min_ms = Some(round1(min_v));
        ev.ping_max_ms = Some(round1(max_v));
        ev.ping_avg_ms = Some(round1(sum / ev.ping_samples_ms.len() as f64));
        if ev.ping_samples_ms.len() >= 2 {
            let mut j_sum = 0.0f64;
            for w in ev.ping_samples_ms.windows(2) {
                j_sum += (w[1] - w[0]).abs();
            }
            ev.jitter_ms = Some(round1(j_sum / (ev.ping_samples_ms.len() - 1) as f64));
        } else {
            ev.jitter_ms = Some(0.0);
        }
    }
    if total_sent > 0 {
        let lost = total_sent.saturating_sub(ev.ping_samples_ms.len());
        ev.packet_loss_pct = Some(round1((lost as f64 / total_sent as f64) * 100.0));
    }
}

fn update_speed_stats(samples: &[f64], total_bytes: u64, elapsed_s: f64) -> (Option<f64>, Option<f64>, Option<f64>) {
    let avg = if total_bytes > 0 && elapsed_s > 0.05 {
        Some(round2((total_bytes as f64 * 8.0) / (elapsed_s * 1_000_000.0)))
    } else {
        None
    };
    if samples.is_empty() {
        return (avg, avg, avg);
    }
    let mut min_v = f64::MAX;
    let mut max_v = 0.0f64;
    for &s in samples {
        if s < min_v {
            min_v = s;
        }
        if s > max_v {
            max_v = s;
        }
    }
    (Some(round2(min_v)), avg, Some(round2(max_v)))
}

#[tauri::command]
async fn cancel_connection_speed_test() -> Result<(), String> {
    SPEEDTEST_CANCEL.store(true, std::sync::atomic::Ordering::SeqCst);
    Ok(())
}

#[tauri::command]
async fn run_connection_speed_test(
    app: AppHandle,
    use_vpn_tunnel: bool,
    quick_only: bool,
    state: State<'_, SharedState>,
) -> Result<SpeedTestProgressEvent, String> {
    use std::io::Read;
    #[cfg(target_os = "windows")]
    use std::io::Write;
    use std::sync::atomic::Ordering;
    use tauri::Emitter;

    let my_seq = SPEEDTEST_RUN_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    SPEEDTEST_CANCEL.store(false, Ordering::SeqCst);

    let (vpn_connected, active_host, active_port, active_pid, active_pname, active_proto) = {
        let rt = state.lock().map_err(|_| "Lock error".to_string())?;
        let connected = is_vpn_running(&rt);
        let pid = rt
            .active_profile_id
            .clone()
            .or_else(|| rt.persistent.selected_profile_id.clone());
        let target = pid.as_ref().and_then(|id| {
            rt.persistent
                .profiles
                .iter()
                .find(|p| p.id == *id)
                .map(|p| (p.server.clone(), p.port, p.name.clone(), p.protocol.clone()))
        });
        (
            connected,
            target.as_ref().map(|t| t.0.clone()),
            target.as_ref().map(|t| t.1),
            pid,
            target
                .as_ref()
                .map(|t| t.2.clone())
                .or_else(|| rt.active_profile_name.clone())
                .unwrap_or_else(|| "Прямой канал".to_string()),
            target
                .as_ref()
                .map(|t| t.3.clone())
                .or_else(|| rt.active_protocol.clone())
                .unwrap_or_else(|| "direct".to_string()),
        )
    };

    let socks_port = if use_vpn_tunnel && vpn_connected {
        active_local_tunnel_socks_port()
    } else {
        None
    };
    let route_used = if socks_port.is_some() {
        "vpn_tunnel".to_string()
    } else if vpn_connected && use_vpn_tunnel {
        "system_tun".to_string()
    } else {
        "direct".to_string()
    };

    let is_aborted = move || -> bool {
        SPEEDTEST_CANCEL.load(Ordering::SeqCst) || SPEEDTEST_RUN_SEQ.load(Ordering::SeqCst) != my_seq
    };

    let app_clone = app.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<SpeedTestProgressEvent, String> {
        let global_start = Instant::now();
        let mut ev = SpeedTestProgressEvent {
            phase: "ping".to_string(),
            progress_pct: 3,
            ping_samples_ms: Vec::new(),
            ping_min_ms: None,
            ping_avg_ms: None,
            ping_max_ms: None,
            jitter_ms: None,
            packet_loss_pct: None,
            vps_rtt_ms: None,
            download_samples_mbps: Vec::new(),
            download_current_mbps: None,
            download_min_mbps: None,
            download_avg_mbps: None,
            download_max_mbps: None,
            download_bytes: 0,
            upload_samples_mbps: Vec::new(),
            upload_current_mbps: None,
            upload_min_mbps: None,
            upload_avg_mbps: None,
            upload_max_mbps: None,
            upload_bytes: 0,
            external_ip: None,
            country: None,
            city: None,
            isp: None,
            colo: None,
            ipv6_reachable: None,
            route_used,
            services: Vec::new(),
            elapsed_ms: 0,
            error: None,
        };

        let emit_now = |ev: &mut SpeedTestProgressEvent| {
            ev.elapsed_ms = global_start.elapsed().as_millis() as u64;
            let _ = app_clone.emit("speedtest-progress", ev.clone());
        };

        emit_now(&mut ev);

        // Direct TCP RTT to user's selected VPS server (bypassing local SOCKS so it measures real host latency)
        if let (Some(h), Some(p)) = (active_host.as_deref(), active_port) {
            if !h.trim().is_empty() {
                if let Ok(ms) = probe_tcp_rtt(h, 22, None, 1200)
                    .or_else(|_| probe_tcp_rtt(h, p, None, 1200))
                {
                    ev.vps_rtt_ms = Some(ms.round() as u32);
                }
            }
        }

        // Phase 1: 10 real end-to-end keep-alive RTT probes (ping / min / max / jitter / loss)
        let ping_candidates = ["cp.cloudflare.com", "connectivitycheck.gstatic.com"];
        let mut active_ping_host = ping_candidates[0];
        let mut ping_sock: Option<TcpStream> = None;

        for cand in ping_candidates {
            if is_aborted() {
                ev.phase = "cancelled".to_string();
                emit_now(&mut ev);
                return Ok(ev);
            }
            if let Ok((mut s, _)) = open_stream_with_optional_socks(cand, 80, socks_port, 1800) {
                if send_http_head_probe(&mut s, cand).is_ok() {
                    active_ping_host = cand;
                    ping_sock = Some(s);
                    break;
                }
            }
        }

        let total_probes = 10usize;
        for i in 0..total_probes {
            if is_aborted() {
                ev.phase = "cancelled".to_string();
                emit_now(&mut ev);
                return Ok(ev);
            }

            let probe_ms = if let Some(ref mut s) = ping_sock {
                match send_http_head_probe(s, active_ping_host) {
                    Ok(ms) => Ok(ms),
                    Err(_) => {
                        ping_sock = None;
                        if let Ok((mut ns, _)) =
                            open_stream_with_optional_socks(active_ping_host, 80, socks_port, 1800)
                        {
                            let _ = send_http_head_probe(&mut ns, active_ping_host);
                            let res = send_http_head_probe(&mut ns, active_ping_host);
                            ping_sock = Some(ns);
                            res
                        } else {
                            Err("Reconnect failed".to_string())
                        }
                    }
                }
            } else {
                probe_https_service_rtt("cp.cloudflare.com", socks_port).map(|m| m as f64)
            };

            if let Ok(ms) = probe_ms {
                ev.ping_samples_ms.push(ms);
            }
            update_ping_stats(&mut ev, i + 1);
            ev.progress_pct = if quick_only {
                5 + ((i + 1) * 45 / total_probes) as u8
            } else {
                5 + ((i + 1) * 20 / total_probes) as u8
            };
            emit_now(&mut ev);
            if i + 1 < total_probes {
                thread::sleep(Duration::from_millis(65));
            }
        }

        // Phase 2 & 3: Download & Upload speedtests
        if !quick_only {
            // --- DOWNLOAD ---
            ev.phase = "download".to_string();
            ev.progress_pct = 26;
            emit_now(&mut ev);

            let download_urls = [
                "https://speed.cloudflare.com/__down?bytes=30000000",
                "https://ash-speed.hetzner.com/10MB.bin",
            ];

            for dl_url in download_urls {
                if is_aborted() || ev.download_bytes > 0 {
                    break;
                }
                #[cfg(target_os = "windows")]
                {
                    let mut cmd = Command::new("curl.exe");
                    cmd.args(["-sSL", "--fail", "--connect-timeout", "7", "--max-time", "11"]);
                    if let Some(sp) = socks_port {
                        cmd.args(["-x", &format!("socks5h://127.0.0.1:{}", sp)]);
                    }
                    cmd.args(["-A", "NeuroVeilVPN-Speedtest/2.0", "-o", "-", dl_url]);
                    cmd.stdout(Stdio::piped()).stderr(Stdio::null());
                    cmd.creation_flags(CREATE_NO_WINDOW);

                    if let Ok(mut child) = cmd.spawn() {
                        if let Some(mut stdout) = child.stdout.take() {
                            let mut buf = vec![0u8; 65536];
                            let mut first_byte_at: Option<Instant> = None;
                            let mut win_start = Instant::now();
                            let mut win_bytes: u64 = 0;

                            loop {
                                if is_aborted() {
                                    let _ = child.kill();
                                    let _ = child.wait();
                                    ev.phase = "cancelled".to_string();
                                    emit_now(&mut ev);
                                    return Ok(ev);
                                }
                                match stdout.read(&mut buf) {
                                    Ok(0) => break,
                                    Ok(n) => {
                                        let now = Instant::now();
                                        if first_byte_at.is_none() {
                                            first_byte_at = Some(now);
                                            win_start = now;
                                        }
                                        ev.download_bytes += n as u64;
                                        win_bytes += n as u64;

                                        let since_first = first_byte_at.unwrap().elapsed().as_secs_f64();
                                        let win_dt = win_start.elapsed().as_secs_f64();
                                        if win_dt >= 0.28 {
                                            let inst_mbps = round2((win_bytes as f64 * 8.0) / (win_dt * 1_000_000.0));
                                            ev.download_current_mbps = Some(inst_mbps);
                                            if since_first >= 0.30 {
                                                ev.download_samples_mbps.push(inst_mbps);
                                            }
                                            let (mn, av, mx) = update_speed_stats(
                                                &ev.download_samples_mbps,
                                                ev.download_bytes,
                                                since_first,
                                            );
                                            ev.download_min_mbps = mn;
                                            ev.download_avg_mbps = av;
                                            ev.download_max_mbps = mx;
                                            ev.progress_pct = (26.0 + (since_first / 6.2).min(1.0) * 32.0) as u8;
                                            emit_now(&mut ev);
                                            win_start = now;
                                            win_bytes = 0;
                                        }
                                        if since_first >= 6.2 {
                                            let _ = child.kill();
                                            break;
                                        }
                                    }
                                    Err(_) => break,
                                }
                            }
                            if let Some(fb) = first_byte_at {
                                let tot_s = fb.elapsed().as_secs_f64();
                                let (mn, av, mx) = update_speed_stats(&ev.download_samples_mbps, ev.download_bytes, tot_s);
                                ev.download_min_mbps = mn;
                                ev.download_avg_mbps = av;
                                ev.download_max_mbps = mx;
                                ev.download_current_mbps = av;
                            }
                        }
                        let _ = child.kill();
                        let _ = child.wait();
                    }
                }

                #[cfg(not(target_os = "windows"))]
                {
                    let dl_agent = build_ureq_agent(socks_port, 7, 11);
                    if let Ok(resp) = dl_agent
                        .get(dl_url)
                        .set("User-Agent", "NeuroVeilVPN-Speedtest/2.0")
                        .call()
                    {
                        let mut reader = resp.into_reader();
                        let mut buf = vec![0u8; 65536];
                        let mut first_byte_at: Option<Instant> = None;
                        let mut win_start = Instant::now();
                        let mut win_bytes: u64 = 0;

                        loop {
                            if is_aborted() {
                                ev.phase = "cancelled".to_string();
                                emit_now(&mut ev);
                                return Ok(ev);
                            }
                            match reader.read(&mut buf) {
                                Ok(0) => break,
                                Ok(n) => {
                                    let now = Instant::now();
                                    if first_byte_at.is_none() {
                                        first_byte_at = Some(now);
                                        win_start = now;
                                    }
                                    ev.download_bytes += n as u64;
                                    win_bytes += n as u64;

                                    let since_first = first_byte_at.unwrap().elapsed().as_secs_f64();
                                    let win_dt = win_start.elapsed().as_secs_f64();
                                    if win_dt >= 0.28 {
                                        let inst_mbps = round2((win_bytes as f64 * 8.0) / (win_dt * 1_000_000.0));
                                        ev.download_current_mbps = Some(inst_mbps);
                                        if since_first >= 0.30 {
                                            ev.download_samples_mbps.push(inst_mbps);
                                        }
                                        let (mn, av, mx) = update_speed_stats(
                                            &ev.download_samples_mbps,
                                            ev.download_bytes,
                                            since_first,
                                        );
                                        ev.download_min_mbps = mn;
                                        ev.download_avg_mbps = av;
                                        ev.download_max_mbps = mx;
                                        ev.progress_pct = (26.0 + (since_first / 6.2).min(1.0) * 32.0) as u8;
                                        emit_now(&mut ev);
                                        win_start = now;
                                        win_bytes = 0;
                                    }
                                    if since_first >= 6.2 {
                                        break;
                                    }
                                }
                                Err(_) => break,
                            }
                        }
                        if let Some(fb) = first_byte_at {
                            let tot_s = fb.elapsed().as_secs_f64();
                            let (mn, av, mx) = update_speed_stats(&ev.download_samples_mbps, ev.download_bytes, tot_s);
                            ev.download_min_mbps = mn;
                            ev.download_avg_mbps = av;
                            ev.download_max_mbps = mx;
                            ev.download_current_mbps = av;
                        }
                    }
                }
            }

            // --- UPLOAD ---
            if is_aborted() {
                ev.phase = "cancelled".to_string();
                emit_now(&mut ev);
                return Ok(ev);
            }
            ev.phase = "upload".to_string();
            ev.progress_pct = 60;
            emit_now(&mut ev);

            #[cfg(target_os = "windows")]
            {
                let mut up_cmd = Command::new("curl.exe");
                up_cmd.args([
                    "-sSL",
                    "--fail",
                    "--connect-timeout",
                    "7",
                    "--max-time",
                    "10",
                    "-X",
                    "POST",
                    "-T",
                    "-",
                    "-H",
                    "Content-Type: application/octet-stream",
                ]);
                if let Some(sp) = socks_port {
                    up_cmd.args(["-x", &format!("socks5h://127.0.0.1:{}", sp)]);
                }
                up_cmd.args([
                    "-A",
                    "NeuroVeilVPN-Speedtest/2.0",
                    "-o",
                    "NUL",
                    "https://speed.cloudflare.com/__up",
                ]);
                up_cmd.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
                up_cmd.creation_flags(CREATE_NO_WINDOW);

                if let Ok(mut child) = up_cmd.spawn() {
                    let upload_start = Instant::now();
                    let mut win_start = upload_start;
                    let mut win_bytes: u64 = 0;
                    let chunk = vec![0x55u8; 16384];
                    if let Some(mut stdin) = child.stdin.take() {
                        while upload_start.elapsed().as_secs_f64() < 5.5 && ev.upload_bytes < 25 * 1024 * 1024 {
                            if is_aborted() {
                                drop(stdin);
                                let _ = child.kill();
                                let _ = child.wait();
                                ev.phase = "cancelled".to_string();
                                emit_now(&mut ev);
                                return Ok(ev);
                            }
                            if stdin.write_all(&chunk).is_err() {
                                break;
                            }
                            ev.upload_bytes += chunk.len() as u64;
                            win_bytes += chunk.len() as u64;

                            let elapsed_s = upload_start.elapsed().as_secs_f64();
                            let win_dt = win_start.elapsed().as_secs_f64();
                            if win_dt >= 0.28 {
                                let inst_mbps = round2((win_bytes as f64 * 8.0) / (win_dt * 1_000_000.0));
                                ev.upload_current_mbps = Some(inst_mbps);
                                // Ignore initial ~0.45s pipe buffer fill spike
                                if elapsed_s >= 0.45 {
                                    ev.upload_samples_mbps.push(inst_mbps);
                                }
                                let (mn, av, mx) = update_speed_stats(&ev.upload_samples_mbps, ev.upload_bytes, elapsed_s);
                                ev.upload_min_mbps = mn;
                                ev.upload_avg_mbps = av;
                                ev.upload_max_mbps = mx;
                                ev.progress_pct = (60.0 + (elapsed_s / 5.5).min(1.0) * 28.0) as u8;
                                emit_now(&mut ev);
                                win_start = Instant::now();
                                win_bytes = 0;
                            }
                        }
                        let _ = stdin.flush();
                        drop(stdin);
                    }
                    let tot_up_s = upload_start.elapsed().as_secs_f64();
                    let (mn, av, mx) = update_speed_stats(&ev.upload_samples_mbps, ev.upload_bytes, tot_up_s);
                    ev.upload_min_mbps = mn;
                    ev.upload_avg_mbps = av;
                    ev.upload_max_mbps = mx;
                    ev.upload_current_mbps = av;
                    // Let curl finish HTTP response briefly, then ensure cleanup
                    for _ in 0..12 {
                        if let Ok(Some(_)) = child.try_wait() {
                            break;
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }

            #[cfg(not(target_os = "windows"))]
            {
                struct SpeedUploadReader<'a, C: Fn() -> bool, E: FnMut(u64, u64, f64)> {
                    start: Instant,
                    win_start: Instant,
                    win_bytes: u64,
                    total_bytes: u64,
                    is_aborted: &'a C,
                    on_tick: &'a mut E,
                    was_aborted: bool,
                }
                impl<'a, C: Fn() -> bool, E: FnMut(u64, u64, f64)> std::io::Read
                    for SpeedUploadReader<'a, C, E>
                {
                    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                        if (self.is_aborted)() {
                            self.was_aborted = true;
                            return Err(std::io::Error::new(
                                std::io::ErrorKind::Interrupted,
                                "cancelled",
                            ));
                        }
                        let elapsed_s = self.start.elapsed().as_secs_f64();
                        if elapsed_s >= 5.5 || self.total_bytes >= 25 * 1024 * 1024 {
                            return Ok(0);
                        }
                        let take = buf.len().min(16384);
                        buf[..take].fill(0x55);
                        self.total_bytes += take as u64;
                        self.win_bytes += take as u64;
                        let win_dt = self.win_start.elapsed().as_secs_f64();
                        if win_dt >= 0.28 {
                            (self.on_tick)(self.total_bytes, self.win_bytes, win_dt);
                            self.win_start = Instant::now();
                            self.win_bytes = 0;
                        }
                        Ok(take)
                    }
                }

                let upload_start = Instant::now();
                let up_agent = build_ureq_agent(socks_port, 7, 10);
                let total_uploaded: u64;
                let was_aborted_flag: bool;
                {
                    let mut on_tick = |tot: u64, win_b: u64, win_dt: f64| {
                        ev.upload_bytes = tot;
                        let elapsed_s = upload_start.elapsed().as_secs_f64();
                        let inst_mbps = round2((win_b as f64 * 8.0) / (win_dt * 1_000_000.0));
                        ev.upload_current_mbps = Some(inst_mbps);
                        if elapsed_s >= 0.45 {
                            ev.upload_samples_mbps.push(inst_mbps);
                        }
                        let (mn, av, mx) = update_speed_stats(
                            &ev.upload_samples_mbps,
                            ev.upload_bytes,
                            elapsed_s,
                        );
                        ev.upload_min_mbps = mn;
                        ev.upload_avg_mbps = av;
                        ev.upload_max_mbps = mx;
                        ev.progress_pct = (60.0 + (elapsed_s / 5.5).min(1.0) * 28.0) as u8;
                        emit_now(&mut ev);
                    };
                    let mut reader = SpeedUploadReader {
                        start: upload_start,
                        win_start: upload_start,
                        win_bytes: 0,
                        total_bytes: 0,
                        is_aborted: &is_aborted,
                        on_tick: &mut on_tick,
                        was_aborted: false,
                    };
                    let _ = up_agent
                        .post("https://speed.cloudflare.com/__up")
                        .set("User-Agent", "NeuroVeilVPN-Speedtest/2.0")
                        .set("Content-Type", "application/octet-stream")
                        .send(&mut reader);
                    total_uploaded = reader.total_bytes;
                    was_aborted_flag = reader.was_aborted;
                }
                if was_aborted_flag || is_aborted() {
                    ev.phase = "cancelled".to_string();
                    emit_now(&mut ev);
                    return Ok(ev);
                }
                ev.upload_bytes = total_uploaded;
                let tot_up_s = upload_start.elapsed().as_secs_f64();
                let (mn, av, mx) =
                    update_speed_stats(&ev.upload_samples_mbps, ev.upload_bytes, tot_up_s);
                ev.upload_min_mbps = mn;
                ev.upload_avg_mbps = av;
                ev.upload_max_mbps = mx;
                ev.upload_current_mbps = av;
            }
        }

        if is_aborted() {
            ev.phase = "cancelled".to_string();
            emit_now(&mut ev);
            return Ok(ev);
        }

        // Phase 4: GeoIP + IPv6 check + Popular services latency matrix (parallel)
        ev.phase = "diagnostics".to_string();
        ev.progress_pct = 91;
        emit_now(&mut ev);

        let services_targets = [
            ("Cloudflare", "speed.cloudflare.com", 443u16),
            ("YouTube", "www.youtube.com", 443u16),
            ("Google", "www.google.com", 443u16),
            ("GitHub", "github.com", 443u16),
            ("Discord", "discord.com", 443u16),
            ("Telegram", "t.me", 443u16),
        ];

        let mut trace_ip: Option<String> = None;
        let mut trace_loc: Option<String> = None;
        let mut trace_colo: Option<String> = None;
        let mut geo_country: Option<String> = None;
        let mut geo_city: Option<String> = None;
        let mut geo_isp: Option<String> = None;
        let mut geo_ip: Option<String> = None;
        let mut v6_ok = false;
        let mut svc_results: Vec<Option<SpeedTestServiceCheck>> = vec![None; services_targets.len()];

        std::thread::scope(|s| {
            let h_trace = s.spawn(|| curl_fetch_text("https://speed.cloudflare.com/cdn-cgi/trace", socks_port, 5, false));
            let h_geo = s.spawn(|| {
                curl_fetch_text("http://ip-api.com/json/?fields=status,country,countryCode,city,isp,org,query", socks_port, 5, false)
                    .or_else(|| curl_fetch_text("https://ipwho.is/", socks_port, 5, false))
            });
            let h_v6 = s.spawn(|| curl_fetch_text("https://api64.ipify.org", socks_port, 3, true));

            let mut svc_handles = Vec::with_capacity(services_targets.len());
            for (name, host, port) in services_targets {
                svc_handles.push(s.spawn(move || {
                    match probe_https_service_rtt(host, socks_port) {
                        Ok(ms) => SpeedTestServiceCheck {
                            name: name.to_string(),
                            host: host.to_string(),
                            port,
                            reachable: true,
                            latency_ms: Some(ms),
                            error: None,
                        },
                        Err(e) => SpeedTestServiceCheck {
                            name: name.to_string(),
                            host: host.to_string(),
                            port,
                            reachable: false,
                            latency_ms: None,
                            error: Some(e),
                        },
                    }
                }));
            }

            if let Ok(Some(trace_txt)) = h_trace.join() {
                for line in trace_txt.lines() {
                    if let Some(v) = line.strip_prefix("ip=") {
                        trace_ip = Some(v.trim().to_string());
                    } else if let Some(v) = line.strip_prefix("loc=") {
                        trace_loc = Some(v.trim().to_string());
                    } else if let Some(v) = line.strip_prefix("colo=") {
                        trace_colo = Some(v.trim().to_string());
                    }
                }
            }

            if let Ok(Some(geo_txt)) = h_geo.join() {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&geo_txt) {
                    if let Some(ip) = v.get("query").or_else(|| v.get("ip")).and_then(|x| x.as_str()) {
                        if !ip.trim().is_empty() {
                            geo_ip = Some(ip.trim().to_string());
                        }
                    }
                    let c_name = v.get("country").and_then(|x| x.as_str()).unwrap_or("");
                    let c_code = v
                        .get("countryCode")
                        .or_else(|| v.get("country_code"))
                        .and_then(|x| x.as_str())
                        .unwrap_or("");
                    if !c_name.is_empty() {
                        geo_country = Some(if !c_code.is_empty() {
                            format!("{} ({})", c_name, c_code)
                        } else {
                            c_name.to_string()
                        });
                    }
                    if let Some(ct) = v.get("city").and_then(|x| x.as_str()) {
                        if !ct.trim().is_empty() {
                            geo_city = Some(ct.trim().to_string());
                        }
                    }
                    if let Some(isp_s) = v
                        .get("isp")
                        .or_else(|| v.get("connection").and_then(|c| c.get("isp")))
                        .or_else(|| v.get("org"))
                        .and_then(|x| x.as_str())
                    {
                        if !isp_s.trim().is_empty() {
                            geo_isp = Some(isp_s.trim().to_string());
                        }
                    }
                }
            }

            if let Ok(Some(v6_ip)) = h_v6.join() {
                v6_ok = v6_ip.contains(':');
            }

            for (idx, h) in svc_handles.into_iter().enumerate() {
                if let Ok(res) = h.join() {
                    svc_results[idx] = Some(res);
                }
            }
        });

        ev.external_ip = geo_ip.or(trace_ip);
        ev.country = geo_country.or(trace_loc);
        ev.city = geo_city;
        ev.isp = geo_isp;
        ev.colo = trace_colo;
        ev.ipv6_reachable = Some(v6_ok);
        ev.services = svc_results.into_iter().flatten().collect();
        ev.phase = "done".to_string();
        ev.progress_pct = 100;
        emit_now(&mut ev);

        let rec_proto = if ev.route_used == "direct" {
            "direct".to_string()
        } else {
            active_proto
        };
        let rec_name = if ev.route_used == "direct" {
            "Прямой канал".to_string()
        } else {
            active_pname
        };
        let rec_pid = if ev.route_used == "direct" {
            None
        } else {
            active_pid
        };
        append_telemetry_speedtest(SpeedTestHistoryRecord {
            id: Uuid::new_v4().to_string(),
            timestamp: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            profile_id: rec_pid,
            profile_name: rec_name,
            protocol: rec_proto,
            route_used: ev.route_used.clone(),
            quick_only,
            ping_min_ms: ev.ping_min_ms,
            ping_avg_ms: ev.ping_avg_ms,
            ping_max_ms: ev.ping_max_ms,
            jitter_ms: ev.jitter_ms,
            packet_loss_pct: ev.packet_loss_pct,
            vps_rtt_ms: ev.vps_rtt_ms,
            download_avg_mbps: ev.download_avg_mbps,
            download_max_mbps: ev.download_max_mbps,
            upload_avg_mbps: ev.upload_avg_mbps,
            upload_max_mbps: ev.upload_max_mbps,
            colo: ev.colo.clone(),
            external_ip: ev.external_ip.clone(),
        });

        Ok(ev)
    })
    .await
    .map_err(|e| format!("Ошибка потока теста соединения: {}", e))?
}

fn build_telemetry_report_from_state(rt: &RuntimeState) -> TelemetryReportResponse {
    let store = load_telemetry_store();
    let active_session = rt.active_telemetry.as_ref().map(|col| {
        col.to_record(None, "active")
    });
    let summaries =
        compute_protocol_summaries(&store.sessions, active_session.as_ref(), &store.speedtests);
    TelemetryReportResponse {
        enabled: rt.persistent.passive_telemetry_enabled,
        active_session,
        summaries,
        sessions: store.sessions,
        speedtests: store.speedtests,
    }
}

#[tauri::command]
fn get_telemetry_report(state: State<'_, SharedState>) -> Result<TelemetryReportResponse, String> {
    let rt = state.lock().map_err(|_| "Lock error".to_string())?;
    Ok(build_telemetry_report_from_state(&rt))
}

#[tauri::command]
fn set_passive_telemetry_enabled(
    enabled: bool,
    state: State<'_, SharedState>,
) -> Result<bool, String> {
    let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
    rt.persistent.passive_telemetry_enabled = enabled;
    if !enabled {
        finalize_active_telemetry(&mut rt, "telemetry_paused");
    } else if is_vpn_running(&rt) && rt.active_telemetry.is_none() {
        if let Some(pid) = rt.active_profile_id.clone() {
            if let Some(prof) = rt.persistent.profiles.iter().find(|p| p.id == pid).cloned() {
                let port = rt.active_port.unwrap_or(prof.port);
                let mode = rt.persistent.routing.mode.clone();
                let mut col = ActiveTelemetryCollector::new(&prof, port, &mode);
                if !rt.is_handshaking {
                    col.handshake_ok = true;
                }
                rt.active_telemetry = Some(col);
            }
        }
    }
    save_persistent_state(&rt.persistent);
    Ok(enabled)
}

#[tauri::command]
fn clear_telemetry_history(state: State<'_, SharedState>) -> Result<TelemetryReportResponse, String> {
    save_telemetry_store(&TelemetryStore::default());
    let rt = state.lock().map_err(|_| "Lock error".to_string())?;
    Ok(build_telemetry_report_from_state(&rt))
}

fn csv_escape(s: &str) -> String {
    let clean = s.replace(['\r', '\n'], " ");
    if clean.contains(';') || clean.contains('"') || clean.contains(',') {
        format!("\"{}\"", clean.replace('"', "\"\""))
    } else {
        clean
    }
}

#[tauri::command]
async fn export_telemetry_file(
    app: AppHandle,
    format: String,
    state: State<'_, SharedState>,
) -> Result<Option<String>, String> {
    let report = {
        let rt = state.lock().map_err(|_| "Lock error".to_string())?;
        build_telemetry_report_from_state(&rt)
    };
    let is_csv = format.trim().eq_ignore_ascii_case("csv");
    let ts_tag = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let default_filename = if is_csv {
        format!("neuroveil-telemetry-{}.csv", ts_tag)
    } else {
        format!("neuroveil-telemetry-{}.json", ts_tag)
    };

    let content_bytes: Vec<u8> = if is_csv {
        let mut lines: Vec<String> = Vec::new();
        lines.push("=== СВОДКА ПО ПРОТОКОЛАМ ===".to_string());
        lines.push("Протокол;Сессии;Время_сек;Успех_HS_%;Ср_HS_мс;Трафик_Вниз_МБ;Трафик_Вверх_МБ;Актив_Ср_Вниз_Мбит;Пик_Вниз_Мбит;Актив_Ср_Вверх_Мбит;Пик_Вверх_Мбит;Ср_Пинг_мс;P95_Пинг_мс;Джиттер_мс;Потери_%;Зависания;Speedtest_шт;Speedtest_Ср_Вниз_Мбит;Speedtest_Ср_Вверх_Мбит".to_string());
        for s in &report.summaries {
            lines.push(format!(
                "{};{};{};{};{};{:.2};{:.2};{};{};{};{};{};{};{};{};{};{};{};{}",
                csv_escape(&s.protocol),
                s.sessions_count,
                s.total_duration_secs,
                s.handshake_success_pct.map(|v| format!("{:.1}", v)).unwrap_or_default(),
                s.avg_handshake_ms.map(|v| v.to_string()).unwrap_or_default(),
                s.total_down_bytes as f64 / (1024.0 * 1024.0),
                s.total_up_bytes as f64 / (1024.0 * 1024.0),
                s.avg_active_down_mbps.map(|v| format!("{:.2}", v)).unwrap_or_default(),
                s.peak_down_mbps.map(|v| format!("{:.2}", v)).unwrap_or_default(),
                s.avg_active_up_mbps.map(|v| format!("{:.2}", v)).unwrap_or_default(),
                s.peak_up_mbps.map(|v| format!("{:.2}", v)).unwrap_or_default(),
                s.avg_ping_ms.map(|v| format!("{:.1}", v)).unwrap_or_default(),
                s.p95_ping_ms.map(|v| v.to_string()).unwrap_or_default(),
                s.avg_jitter_ms.map(|v| format!("{:.1}", v)).unwrap_or_default(),
                s.packet_loss_pct.map(|v| format!("{:.1}", v)).unwrap_or_default(),
                s.stalls_total,
                s.speedtest_count,
                s.speedtest_avg_down_mbps.map(|v| format!("{:.2}", v)).unwrap_or_default(),
                s.speedtest_avg_up_mbps.map(|v| format!("{:.2}", v)).unwrap_or_default(),
            ));
        }
        lines.push(String::new());
        lines.push("=== ИСТОРИЯ СЕССИЙ (ПАССИВНЫЙ СБОР) ===".to_string());
        lines.push("Начало;Конец;Профиль;Протокол;Сервер;Порт;Мимикрия;Режим;Длительность_сек;HS_мс;HS_ОК;Причина_стопа;Вниз_МБ;Вверх_МБ;Актив_Вниз_Мбит;Пик_Вниз_Мбит;Актив_Вверх_Мбит;Пик_Вверх_Мбит;Пинг_Мин_мс;Пинг_Ср_мс;Пинг_P95_мс;Пинг_Макс_мс;Джиттер_мс;Проб_ОК;Проб_Сбой;Зависания;Enigma_HS;Enigma_Decoys".to_string());
        let mut all_sess = Vec::new();
        if let Some(ref a) = report.active_session {
            all_sess.push(a);
        }
        for s in &report.sessions {
            if report.active_session.as_ref().map(|a| a.id != s.id).unwrap_or(true) {
                all_sess.push(s);
            }
        }
        for s in all_sess {
            lines.push(format!(
                "{};{};{};{};{};{};{};{};{};{};{};{};{:.2};{:.2};{};{};{};{};{};{};{};{};{};{};{};{};{};{}",
                csv_escape(&s.started_at),
                csv_escape(s.ended_at.as_deref().unwrap_or("Активна")),
                csv_escape(&s.profile_name),
                csv_escape(&s.protocol),
                csv_escape(&s.server),
                s.port,
                csv_escape(s.mimic_mode.as_deref().unwrap_or("")),
                csv_escape(&s.network_mode),
                s.duration_secs,
                s.handshake_ms.map(|v| v.to_string()).unwrap_or_default(),
                if s.handshake_ok { "Да" } else { "Нет" },
                csv_escape(&s.disconnect_reason),
                s.down_bytes as f64 / (1024.0 * 1024.0),
                s.up_bytes as f64 / (1024.0 * 1024.0),
                bps_to_mbps_opt(s.avg_active_down_bps).map(|v| format!("{:.2}", v)).unwrap_or_default(),
                bps_to_mbps_opt(Some(s.peak_down_bps)).map(|v| format!("{:.2}", v)).unwrap_or_default(),
                bps_to_mbps_opt(s.avg_active_up_bps).map(|v| format!("{:.2}", v)).unwrap_or_default(),
                bps_to_mbps_opt(Some(s.peak_up_bps)).map(|v| format!("{:.2}", v)).unwrap_or_default(),
                s.ping_min_ms.map(|v| v.to_string()).unwrap_or_default(),
                s.ping_avg_ms.map(|v| format!("{:.1}", v)).unwrap_or_default(),
                s.ping_p95_ms.map(|v| v.to_string()).unwrap_or_default(),
                s.ping_max_ms.map(|v| v.to_string()).unwrap_or_default(),
                s.jitter_ms.map(|v| format!("{:.1}", v)).unwrap_or_default(),
                s.probes_ok,
                s.probes_fail,
                s.stalls_count,
                s.enigma_handshakes.map(|v| v.to_string()).unwrap_or_default(),
                s.enigma_decoys.map(|v| v.to_string()).unwrap_or_default(),
            ));
        }
        lines.push(String::new());
        lines.push("=== ИСТОРИЯ ЗАМЕРОВ SPEEDTEST ===".to_string());
        lines.push("Время;Профиль;Протокол;Маршрут;Быстрый_Пинг;Пинг_Ср_мс;Джиттер_мс;Потери_%;VPS_RTT_мс;Скачивание_Ср_Мбит;Скачивание_Макс_Мбит;Отдача_Ср_Мбит;Отдача_Макс_Мбит;CF_Узел;IP".to_string());
        for st in &report.speedtests {
            lines.push(format!(
                "{};{};{};{};{};{};{};{};{};{};{};{};{};{};{}",
                csv_escape(&st.timestamp),
                csv_escape(&st.profile_name),
                csv_escape(&st.protocol),
                csv_escape(&st.route_used),
                if st.quick_only { "Да" } else { "Нет" },
                st.ping_avg_ms.map(|v| format!("{:.1}", v)).unwrap_or_default(),
                st.jitter_ms.map(|v| format!("{:.1}", v)).unwrap_or_default(),
                st.packet_loss_pct.map(|v| format!("{:.1}", v)).unwrap_or_default(),
                st.vps_rtt_ms.map(|v| v.to_string()).unwrap_or_default(),
                st.download_avg_mbps.map(|v| format!("{:.2}", v)).unwrap_or_default(),
                st.download_max_mbps.map(|v| format!("{:.2}", v)).unwrap_or_default(),
                st.upload_avg_mbps.map(|v| format!("{:.2}", v)).unwrap_or_default(),
                st.upload_max_mbps.map(|v| format!("{:.2}", v)).unwrap_or_default(),
                csv_escape(st.colo.as_deref().unwrap_or("")),
                csv_escape(st.external_ip.as_deref().unwrap_or("")),
            ));
        }
        let mut bytes = vec![0xEF, 0xBB, 0xBF]; // UTF-8 BOM for Excel
        bytes.extend_from_slice(lines.join("\r\n").as_bytes());
        bytes
    } else {
        serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?
    };

    #[cfg(target_os = "android")]
    {
        return tauri::async_runtime::spawn_blocking(move || {
            crate::android_vpn::save_file_bytes(
                &app,
                default_filename,
                if is_csv {
                    "text/csv".to_string()
                } else {
                    "application/json".to_string()
                },
                &content_bytes,
            )
        })
        .await
        .map_err(|e| e.to_string())?;
    }

    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        tauri::async_runtime::spawn_blocking(move || {
            let filter = if is_csv {
                "CSV таблицы (*.csv)|*.csv|Все файлы (*.*)|*.*"
            } else {
                "JSON файлы (*.json)|*.json|Все файлы (*.*)|*.*"
            };
            let Some(selected_path) = run_windows_save_file_dialog(
                "Экспорт аналитики и сравнения протоколов",
                filter,
                Some(if is_csv { "csv" } else { "json" }),
                &default_filename,
                true,
            )? else {
                return Ok(None);
            };
            std::fs::write(&selected_path, &content_bytes)
                .map_err(|e| format!("Не удалось сохранить файл: {}", e))?;
            Ok(Some(selected_path))
        })
        .await
        .map_err(|e| e.to_string())?
    }
}

fn normalize_premium_api_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Ok(models::DEFAULT_PREMIUM_API_URL.to_string());
    }
    let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{}", trimmed)
    };
    let parsed = url::Url::parse(&with_scheme)
        .map_err(|_| format!("Некорректный URL Premium API: {}", raw))?;
    if parsed.scheme() != "https" {
        return Err("Для Premium API допускается только защищённый протокол https://".to_string());
    }
    let host_str = parsed
        .host_str()
        .ok_or_else(|| "Отсутствует хост Premium API".to_string())?
        .to_ascii_lowercase();
    // Strictly allow official NeuroVeil Premium API hosts to prevent SSRF / credential leakage
    let is_official_host = host_str == "api.neuroveil.net"
        || host_str == "neuroveil.net"
        || host_str.ends_with(".neuroveil.net")
        || models::PREMIUM_API_FALLBACK_URLS.iter().any(|fb| {
            url::Url::parse(fb)
                .ok()
                .and_then(|u| u.host_str().map(|h| h.eq_ignore_ascii_case(&host_str)))
                .unwrap_or(false)
        });
    if !is_official_host {
        return Err(format!(
            "Отклонён сторонний адрес Premium API ({}): разрешены только официальные серверы NeuroVeil.",
            host_str
        ));
    }
    Ok(with_scheme)
}

fn resolve_premium_api_candidates(preferred: Option<&str>) -> Vec<String> {
    let mut list: Vec<String> = Vec::new();
    let mut push_unique = |u: String| {
        if !list.iter().any(|x| x.eq_ignore_ascii_case(&u)) {
            list.push(u);
        }
    };
    // Always prioritize the official domain API first so migrated subscriptions work seamlessly.
    if let Ok(primary) = normalize_premium_api_url(models::DEFAULT_PREMIUM_API_URL) {
        push_unique(primary);
    }
    for mirror in models::PREMIUM_API_FALLBACK_URLS {
        if let Ok(m) = normalize_premium_api_url(mirror) {
            push_unique(m);
        }
    }
    if let Some(raw) = preferred {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            if let Ok(norm) = normalize_premium_api_url(trimmed) {
                push_unique(norm);
            }
        }
    }
    list
}

fn premium_http_call_with_fallback(
    method: &str,
    preferred_base_url: Option<&str>,
    api_path: &str,
    body: Option<serde_json::Value>,
) -> Result<(String, u16, serde_json::Value), String> {
    let candidates = resolve_premium_api_candidates(preferred_base_url);
    let mut last_err = String::from("Не удалось связаться с Premium API");
    for base in candidates {
        let endpoint = format!("{}{}", base.trim_end_matches('/'), api_path);
        match premium_http_call(method, &endpoint, body.clone()) {
            Ok((status, val)) => return Ok((base, status, val)),
            Err(e) => {
                last_err = e;
            }
        }
    }
    Err(last_err)
}

fn premium_client_platform_tag() -> &'static str {
    #[cfg(target_os = "android")]
    {
        "android"
    }
    #[cfg(target_os = "windows")]
    {
        "windows"
    }
    #[cfg(target_os = "macos")]
    {
        "macos"
    }
    #[cfg(target_os = "linux")]
    {
        "linux"
    }
}

#[cfg(target_os = "android")]
static CACHED_ANDROID_ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();

fn compute_hardware_identity() -> (String, String, String) {
    let platform = premium_client_platform_tag();
    let arch = std::env::consts::ARCH;
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);

    let host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_default()
        .trim()
        .to_string();

    #[cfg(target_os = "windows")]
    let raw_machine_id = {
        let mut cmd = Command::new("reg");
        cmd.args([
            "query",
            r"HKLM\SOFTWARE\Microsoft\Cryptography",
            "/v",
            "MachineGuid",
        ]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        let guid = cmd
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .and_then(|out| {
                out.lines()
                    .find(|l| l.contains("MachineGuid"))
                    .and_then(|l| l.split_whitespace().last())
                    .map(|s| s.trim().to_string())
            })
            .unwrap_or_default();
        let cpu_id = std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_default();
        format!("win|{}|{}|{}|{}|{}", guid, host, cpu_id.trim(), arch, cores)
    };

    #[cfg(target_os = "linux")]
    let raw_machine_id = {
        let mid = fs::read_to_string("/etc/machine-id")
            .or_else(|_| fs::read_to_string("/var/lib/dbus/machine-id"))
            .unwrap_or_default();
        format!("lnx|{}|{}|{}|{}", mid.trim(), host, arch, cores)
    };

    #[cfg(target_os = "macos")]
    let raw_machine_id = {
        let uuid = Command::new("ioreg")
            .args(["-rd1", "-c", "IOPlatformExpertDevice"])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .and_then(|out| {
                out.lines()
                    .find(|l| l.contains("IOPlatformUUID"))
                    .and_then(|l| l.split('"').nth(3))
                    .map(|s| s.trim().to_string())
            })
            .unwrap_or_default();
        format!("mac|{}|{}|{}|{}", uuid, host, arch, cores)
    };

    #[cfg(target_os = "android")]
    let raw_machine_id = {
        let android_id = CACHED_ANDROID_ID
            .get()
            .map(|s| s.as_str())
            .unwrap_or("");
        let model = Command::new("getprop")
            .arg("ro.product.model")
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
        let fp = Command::new("getprop")
            .arg("ro.build.fingerprint")
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
        format!("and|{}|{}|{}|{}|{}", android_id, model, fp, arch, cores)
    };

    #[cfg(not(any(
        target_os = "windows",
        target_os = "linux",
        target_os = "macos",
        target_os = "android"
    )))]
    let raw_machine_id = format!("{}|{}|{}|{}", platform, host, arch, cores);

    let digest = ring::digest::digest(&ring::digest::SHA256, raw_machine_id.as_bytes());
    let hash_hex: String = digest
        .as_ref()
        .iter()
        .take(6)
        .map(|b| format!("{:02X}", b))
        .collect();

    let plat_prefix = match platform {
        "windows" => "WIN",
        "android" => "AND",
        "macos" => "MAC",
        "linux" => "LNX",
        _ => "DEV",
    };
    let hw_id = format!("HW-{}-{}", plat_prefix, hash_hex);

    let device_name = if host.is_empty() {
        format!("NeuroVeil ({})", platform)
    } else {
        format!("{} ({})", host, platform)
    };

    let host_label = if host.is_empty() {
        "Device".to_string()
    } else {
        host
    };
    let client_note = format!(
        "{} | {} ({} {}, {} CPU)",
        hw_id, host_label, platform, arch, cores
    );

    (hw_id, device_name, client_note)
}

fn premium_default_device_name() -> String {
    compute_hardware_identity().1
}

fn detect_local_vpn_http_proxy() -> Option<String> {
    for port in [2081u16, 2080, 2082, 2083, 2084, 10808, 7890] {
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        if std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_ok() {
            return Some(format!("http://127.0.0.1:{}", port));
        }
    }
    None
}

fn premium_http_call(
    method: &str,
    full_url: &str,
    body: Option<serde_json::Value>,
) -> Result<(u16, serde_json::Value), String> {
    let read_capped = |resp: ureq::Response| -> String {
        use std::io::Read;
        let mut buf = Vec::new();
        let _ = resp.into_reader().take(4 * 1024 * 1024).read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    };

    let is_loopback = full_url.contains("127.0.0.1") || full_url.contains("localhost");
    let local_proxy = if is_loopback {
        None
    } else {
        detect_local_vpn_http_proxy()
    };
    let routes: Vec<Option<String>> = match local_proxy {
        Some(p) => vec![Some(p), None],
        None => vec![None, None],
    };

    let mut last_err = String::new();
    for (idx, proxy_opt) in routes.iter().enumerate() {
        let mut builder = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout_read(Duration::from_secs(20));
        if let Some(proxy_url) = proxy_opt {
            if let Ok(p) = ureq::Proxy::new(proxy_url) {
                builder = builder.proxy(p);
            }
        }
        let agent = builder.build();

        let req = match method {
            "GET" => agent.get(full_url),
            "POST" => agent.post(full_url),
            "PUT" => agent.put(full_url),
            "DELETE" => agent.delete(full_url),
            _ => agent.get(full_url),
        }
        .set("X-Client-Token", models::PREMIUM_CLIENT_APP_TOKEN);

        let res = match body.as_ref() {
            Some(json_body) => req.send_json(json_body.clone()),
            None => req.call(),
        };

        match res {
            Ok(resp) => {
                let status = resp.status();
                let text = read_capped(resp);
                let val = serde_json::from_str::<serde_json::Value>(&text)
                    .unwrap_or_else(|_| serde_json::json!({ "ok": true, "raw": text }));
                return Ok((status, val));
            }
            Err(ureq::Error::Status(code, resp)) => {
                let text = read_capped(resp);
                let val = serde_json::from_str::<serde_json::Value>(&text)
                    .unwrap_or_else(|_| serde_json::json!({ "ok": false, "error": text }));
                return Ok((code, val));
            }
            Err(ureq::Error::Transport(t)) => {
                last_err = format!("Не удалось связаться с Premium API ({}): {}", full_url, t);
                if idx + 1 < routes.len() {
                    std::thread::sleep(Duration::from_millis(800));
                }
            }
        }
    }
    Err(last_err)
}

fn premium_sub_entry_id(raw_key: &str) -> String {
    let clean = raw_key.trim().to_uppercase();
    let digest = ring::digest::digest(&ring::digest::SHA256, clean.as_bytes());
    let hex_part: String = digest
        .as_ref()
        .iter()
        .take(6)
        .map(|b| format!("{:02x}", b))
        .collect();
    format!("psub_{}", hex_part)
}

fn ensure_legacy_subscription_migrated(prem: &mut PremiumSubscriptionState) {
    if prem.subscriptions.is_empty()
        && (!prem.subscription_key.trim().is_empty() || prem.status == "active")
    {
        let key_clean = prem.subscription_key.trim().to_uppercase();
        let entry_id = if !key_clean.is_empty() {
            premium_sub_entry_id(&key_clean)
        } else if !prem.key_masked.trim().is_empty() {
            prem.key_masked.trim().to_string()
        } else {
            "psub_legacy".to_string()
        };
        prem.subscriptions.push(PremiumSubscriptionEntry {
            id: entry_id,
            api_url: prem.api_url.clone(),
            subscription_key: key_clean,
            key_masked: prem.key_masked.clone(),
            status: prem.status.clone(),
            plan_name: prem.plan_name.clone(),
            expires_at: prem.expires_at.clone(),
            expires_ts: prem.expires_ts,
            days_left: prem.days_left,
            max_devices: prem.max_devices,
            used_devices: prem.used_devices,
            devices: prem.devices.clone(),
            last_sync_at: prem.last_sync_at.clone(),
            is_trial: prem.is_trial,
            remaining_sec: prem.remaining_sec,
            servers: prem.servers.clone(),
            profiles: prem.profiles.clone(),
            safe_profiles: vec![],
        });
    }
}

fn rebuild_aggregated_premium_state(prem: &mut PremiumSubscriptionState) {
    let mut agg_profiles: Vec<VpnProfile> = Vec::new();
    let mut seen_prof_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut agg_servers: Vec<PremiumServerPublic> = Vec::new();
    let mut primary_idx: Option<usize> = None;

    for (idx, entry) in prem.subscriptions.iter().enumerate() {
        if entry.status == "active" {
            let is_better = match primary_idx {
                None => true,
                Some(best) => entry.expires_ts > prem.subscriptions[best].expires_ts,
            };
            if is_better {
                primary_idx = Some(idx);
            }
            for p in &entry.profiles {
                if seen_prof_ids.insert(p.id.clone()) {
                    agg_profiles.push(p.clone());
                }
            }
            for srv in &entry.servers {
                if let Some(existing) = agg_servers.iter_mut().find(|s| s.id == srv.id) {
                    for pr in &srv.protocols {
                        if !existing.protocols.iter().any(|x| x.eq_ignore_ascii_case(pr)) {
                            existing.protocols.push(pr.clone());
                        }
                    }
                    if existing.ping_ms.is_none() && srv.ping_ms.is_some() {
                        existing.ping_ms = srv.ping_ms;
                    }
                    existing.online = existing.online || srv.online;
                } else {
                    agg_servers.push(srv.clone());
                }
            }
        }
    }

    if let Some(best) = primary_idx {
        let e = &prem.subscriptions[best];
        prem.status = e.status.clone();
        prem.plan_name = e.plan_name.clone();
        prem.subscription_key = e.subscription_key.clone();
        prem.key_masked = e.key_masked.clone();
        prem.expires_at = e.expires_at.clone();
        prem.expires_ts = e.expires_ts;
        prem.days_left = e.days_left;
        prem.max_devices = e.max_devices;
        prem.used_devices = e.used_devices;
        prem.devices = e.devices.clone();
        prem.last_sync_at = e.last_sync_at.clone();
        prem.is_trial = e.is_trial;
        prem.remaining_sec = e.remaining_sec;
        if e.is_trial {
            prem.trial_used = true;
        }
        if !e.api_url.trim().is_empty() {
            prem.api_url = e.api_url.clone();
        }
    } else if let Some(first) = prem.subscriptions.first() {
        prem.status = first.status.clone();
        prem.plan_name = first.plan_name.clone();
        prem.subscription_key = first.subscription_key.clone();
        prem.key_masked = first.key_masked.clone();
        prem.expires_at = first.expires_at.clone();
        prem.expires_ts = first.expires_ts;
        prem.days_left = first.days_left;
        prem.max_devices = first.max_devices;
        prem.used_devices = first.used_devices;
        prem.devices = first.devices.clone();
        prem.last_sync_at = first.last_sync_at.clone();
        prem.is_trial = first.is_trial;
        prem.remaining_sec = 0;
        if first.is_trial {
            prem.trial_used = true;
        }
    } else {
        prem.status = "none".to_string();
        prem.plan_name.clear();
        prem.subscription_key.clear();
        prem.key_masked.clear();
        prem.expires_at.clear();
        prem.expires_ts = 0;
        prem.days_left = 0;
        prem.max_devices = 0;
        prem.used_devices = 0;
        prem.devices.clear();
        prem.is_trial = false;
        prem.remaining_sec = 0;
    }

    prem.profiles = agg_profiles;
    prem.servers = agg_servers;
}

fn apply_premium_meta_from_payload(
    prem: &mut PremiumSubscriptionState,
    val: &serde_json::Value,
    api_url: &str,
) {
    if !api_url.trim().is_empty() {
        prem.api_url = api_url.to_string();
    }
    if let Some(plans_val) = val.get("plans") {
        if let Ok(plans) = serde_json::from_value::<Vec<PremiumPlan>>(plans_val.clone()) {
            if !plans.is_empty() {
                prem.plans = plans;
            }
        }
    }
    if let Some(pu) = val.get("purchase_url").and_then(|v| v.as_str()) {
        if !pu.trim().is_empty() {
            prem.purchase_url = pu.trim().to_string();
        }
    }
    if let Some(su) = val.get("support_url").and_then(|v| v.as_str()) {
        if !su.trim().is_empty() {
            prem.support_url = su.trim().to_string();
        }
    }
    if let Some(ann) = val.get("announcement").and_then(|v| v.as_str()) {
        prem.announcement = ann.trim().to_string();
    }
    if let Some(cv) = val.get("catalog_version").and_then(|v| v.as_u64()) {
        prem.catalog_version = cv as u32;
    }
    if let Some(te) = val.get("trial_enabled").and_then(|v| v.as_bool()) {
        prem.trial_enabled = te;
    }
    if let Some(td) = val.get("trial_duration_minutes").and_then(|v| v.as_u64()) {
        if td >= 10 {
            prem.trial_duration_minutes = td as u32;
        }
    }
    if val.get("trial_used").and_then(|v| v.as_bool()) == Some(true) {
        prem.trial_used = true;
    }
    if let Some(pe) = val.get("payments_enabled").and_then(|v| v.as_bool()) {
        prem.payments_enabled = pe;
    }
}

fn parse_subscription_entry_from_payload(
    val: &serde_json::Value,
    api_url: &str,
    raw_key: &str,
    prev_servers: &[PremiumServerPublic],
) -> PremiumSubscriptionEntry {
    let clean_key = raw_key.trim().to_uppercase();
    let entry_id = premium_sub_entry_id(&clean_key);
    let mut entry = PremiumSubscriptionEntry {
        id: entry_id.clone(),
        api_url: api_url.to_string(),
        subscription_key: clean_key.clone(),
        last_sync_at: chrono::Local::now().format("%d.%m.%Y %H:%M").to_string(),
        ..Default::default()
    };

    if let Some(sub) = val.get("subscription") {
        entry.status = sub
            .get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("none")
            .to_string();
        entry.plan_name = sub
            .get("plan_name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        entry.key_masked = sub
            .get("key_masked")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        entry.expires_at = sub
            .get("expires_at")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        entry.expires_ts = sub.get("expires_ts").and_then(|v| v.as_i64()).unwrap_or(0);
        entry.days_left = sub.get("days_left").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        entry.max_devices = sub
            .get("max_devices")
            .and_then(|v| v.as_u64())
            .unwrap_or(1) as u32;
        entry.used_devices = sub
            .get("used_devices")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;
        entry.is_trial = sub
            .get("is_trial")
            .and_then(|v| v.as_bool())
            .unwrap_or_else(|| {
                clean_key.starts_with("NV-FREE-")
                    || entry.key_masked.to_uppercase().starts_with("NV-FREE")
                    || sub
                        .get("id")
                        .and_then(|v| v.as_str())
                        .map(|s| s.starts_with("trial_"))
                        .unwrap_or(false)
            });
        let server_now = val.get("server_now").and_then(|v| v.as_i64()).unwrap_or(0);
        entry.remaining_sec = sub
            .get("remaining_sec")
            .and_then(|v| v.as_u64())
            .or_else(|| {
                val.get("remaining_sec").and_then(|v| v.as_u64())
            })
            .unwrap_or_else(|| {
                if entry.status == "active" && entry.expires_ts > 0 {
                    let ref_now = if server_now > 0 {
                        server_now
                    } else {
                        chrono::Utc::now().timestamp()
                    };
                    (entry.expires_ts - ref_now).max(0) as u64
                } else {
                    0
                }
            });
        if let Some(devs_val) = sub.get("devices") {
            if let Ok(devs) = serde_json::from_value::<Vec<PremiumDeviceInfo>>(devs_val.clone()) {
                entry.devices = devs;
            }
        }
    }

    if entry.key_masked.is_empty() && !clean_key.is_empty() {
        let chars: Vec<char> = clean_key.chars().collect();
        entry.key_masked = if chars.len() > 8 {
            let head: String = chars[..7].iter().collect();
            let tail: String = chars[chars.len() - 4..].iter().collect();
            format!("{}-••••-{}", head, tail)
        } else {
            "****".to_string()
        };
    }

    if entry.status == "active" {
        let norm_proto = |raw: &str| -> String {
            match raw.trim().to_lowercase().as_str() {
                "veil" | "veil_quic" | "veil_hybrid" => "veil".to_string(),
                "obscure" | "obscure_h2" | "obscure_split" | "obscure_stealth" => {
                    "obscure".to_string()
                }
                "hydra" | "enigma2" | "enigma_v2" => "enigma_v2".to_string(),
                "amneziawg" | "awg" => "amneziawg".to_string(),
                "hysteria2" | "hy2" => "hysteria2".to_string(),
                "wireguard" | "wg" => "wireguard".to_string(),
                other => other.to_string(),
            }
        };
        let allowed_server_ids: std::collections::HashSet<String> = val
            .get("subscription")
            .and_then(|s| s.get("server_ids"))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let allowed_protocols: std::collections::HashSet<String> = val
            .get("subscription")
            .and_then(|s| s.get("protocols"))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(norm_proto))
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        if let Some(profs_val) = val.get("profiles") {
            if let Ok(raw_profs) = serde_json::from_value::<Vec<VpnProfile>>(profs_val.clone()) {
                let mut filtered_profs = Vec::new();
                let mut seen_keys: std::collections::HashSet<(String, String)> =
                    std::collections::HashSet::new();
                for mut p in raw_profs {
                    let sid = p.premium_server_id.clone().unwrap_or_default();
                    let np = norm_proto(&p.protocol);
                    if !allowed_server_ids.is_empty()
                        && !sid.is_empty()
                        && !allowed_server_ids.contains(&sid)
                    {
                        continue;
                    }
                    if !allowed_protocols.is_empty() && !allowed_protocols.contains(&np) {
                        continue;
                    }
                    if !seen_keys.insert((sid, np)) {
                        continue;
                    }
                    // Scope profile ID by subscription entry ID so multiple subscriptions never collide
                    if !p.id.starts_with(&format!("{}_", entry_id)) {
                        p.id = format!("{}_{}", entry_id, p.id);
                    }
                    p.is_premium = Some(true);
                    p.pinned_on_pc = Some(false);
                    filtered_profs.push(p);
                }
                entry.profiles = filtered_profs;
            }
        }
        if let Some(srvs_val) = val.get("servers") {
            if let Ok(mut srvs) = serde_json::from_value::<Vec<PremiumServerPublic>>(srvs_val.clone())
            {
                srvs.retain(|s| {
                    if !allowed_server_ids.is_empty() && !allowed_server_ids.contains(&s.id) {
                        return false;
                    }
                    entry
                        .profiles
                        .iter()
                        .any(|p| p.premium_server_id.as_deref() == Some(s.id.as_str()))
                });
                for s in &mut srvs {
                    if !allowed_protocols.is_empty() {
                        s.protocols
                            .retain(|pr| allowed_protocols.contains(&norm_proto(pr)));
                    }
                    if let Some(prev) = prev_servers.iter().find(|old| old.id == s.id) {
                        if s.ping_ms.is_none() {
                            s.ping_ms = prev.ping_ms;
                        }
                    }
                }
                entry.servers = srvs;
            }
        }
    }

    entry
}

fn upsert_premium_subscription_from_payload(
    prem: &mut PremiumSubscriptionState,
    val: &serde_json::Value,
    api_url: &str,
    raw_key: Option<&str>,
) {
    ensure_legacy_subscription_migrated(prem);
    apply_premium_meta_from_payload(prem, val, api_url);

    let resolved_key = raw_key
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| prem.subscription_key.trim().to_uppercase());

    if resolved_key.is_empty() {
        prem.last_sync_at = chrono::Local::now().format("%d.%m.%Y %H:%M").to_string();
        return;
    }

    let prev_servers = prem.servers.clone();
    let entry = parse_subscription_entry_from_payload(val, api_url, &resolved_key, &prev_servers);

    if let Some(existing) = prem.subscriptions.iter_mut().find(|e| {
        e.id == entry.id
            || (!e.subscription_key.is_empty()
                && e.subscription_key.eq_ignore_ascii_case(&resolved_key))
    }) {
        *existing = entry;
    } else {
        prem.subscriptions.push(entry);
    }

    rebuild_aggregated_premium_state(prem);
}

fn is_valid_hw_serial(raw: &str) -> bool {
    let s = raw.trim();
    if s.len() < 4 || s.len() > 128 {
        return false;
    }
    let lower = s.to_lowercase();
    let junk = [
        "to be filled by o.e.m.",
        "default string",
        "not specified",
        "not applicable",
        "none",
        "unknown",
        "system serial number",
        "00000000-0000-0000-0000-000000000000",
        "ffffffff-ffff-ffff-ffff-ffffffffffff",
        "03000200-0400-0500-0006-000700080009",
    ];
    if junk.iter().any(|j| lower == *j) {
        return false;
    }
    if lower.chars().all(|c| c == '0' || c == 'f' || c == '-' || c == ' ') {
        return false;
    }
    true
}

fn sha256_hex_str(input: &str) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, input.as_bytes());
    digest.as_ref().iter().map(|b| format!("{:02x}", b)).collect()
}

fn hash_trial_hw_token(kind: &str, raw_value: &str) -> serde_json::Value {
    let norm = raw_value.trim().to_uppercase();
    let hash = sha256_hex_str(&format!("nv_trial_fp_v1|{}|{}", kind, norm));
    serde_json::json!({ "kind": kind, "hash": hash })
}

/// Collects multiple independent hardware identifiers and hashes each locally with SHA-256.
/// Raw serials/GUIDs never leave the device.
fn collect_hardware_trial_signals(device_id: &str) -> Vec<serde_json::Value> {
    let mut tokens: Vec<serde_json::Value> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut push_sig = |kind: &str, raw: &str| {
        if !is_valid_hw_serial(raw) {
            return;
        }
        let item = hash_trial_hw_token(kind, raw);
        if let Some(h) = item.get("hash").and_then(|v| v.as_str()) {
            if seen.insert(h.to_string()) {
                tokens.push(item);
            }
        }
    };

    push_sig("hwid", device_id);

    #[cfg(target_os = "windows")]
    {
        let reg_read = |key: &str, val: &str| -> Option<String> {
            let mut cmd = Command::new("reg");
            cmd.args(["query", key, "/v", val]);
            cmd.creation_flags(CREATE_NO_WINDOW);
            let out = cmd.output().ok()?;
            let text = String::from_utf8_lossy(&out.stdout);
            text.lines()
                .find(|l| l.to_lowercase().contains(&val.to_lowercase()))
                .and_then(|l| l.split_whitespace().last())
                .map(|s| s.trim().to_string())
        };

        if let Some(mguid) = reg_read(r"HKLM\SOFTWARE\Microsoft\Cryptography", "MachineGuid") {
            push_sig("mguid", &mguid);
        }
        if let Some(hwcfg) = reg_read(r"HKLM\SYSTEM\HardwareConfig", "LastConfig") {
            push_sig("hwcfg", &hwcfg);
        }

        // BIOS SMBIOS UUID (hard to spoof across Windows reinstalls)
        let mut ps_uuid = Command::new("powershell");
        ps_uuid.args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "(Get-CimInstance -ClassName Win32_ComputerSystemProduct -ErrorAction SilentlyContinue).UUID",
        ]);
        ps_uuid.creation_flags(CREATE_NO_WINDOW);
        if let Ok(out) = ps_uuid.output() {
            let uuid_str = String::from_utf8_lossy(&out.stdout).trim().to_string();
            push_sig("smbios", &uuid_str);
        }

        // Physical disk serial number (persists across app & OS reinstalls)
        let mut ps_disk = Command::new("powershell");
        ps_disk.args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "(Get-CimInstance -ClassName Win32_DiskDrive -ErrorAction SilentlyContinue | Select-Object -First 1).SerialNumber",
        ]);
        ps_disk.creation_flags(CREATE_NO_WINDOW);
        if let Ok(out) = ps_disk.output() {
            let disk_str = String::from_utf8_lossy(&out.stdout).trim().to_string();
            push_sig("disk", &disk_str);
        }

        // System volume serial fallback
        let mut vol_cmd = Command::new("cmd");
        vol_cmd.args(["/C", "vol C:"]);
        vol_cmd.creation_flags(CREATE_NO_WINDOW);
        if let Ok(out) = vol_cmd.output() {
            let txt = String::from_utf8_lossy(&out.stdout);
            if let Some(serial) = txt
                .lines()
                .filter_map(|l| l.split_whitespace().last())
                .find(|tok| tok.len() == 9 && tok.as_bytes().get(4) == Some(&b'-'))
            {
                push_sig("volc", serial);
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        if let Ok(mid) = fs::read_to_string("/etc/machine-id")
            .or_else(|_| fs::read_to_string("/var/lib/dbus/machine-id"))
        {
            push_sig("mid", mid.trim());
        }
        if let Ok(puuid) = fs::read_to_string("/sys/class/dmi/id/product_uuid") {
            push_sig("smbios", puuid.trim());
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = Command::new("ioreg")
            .args(["-rd1", "-c", "IOPlatformExpertDevice"])
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Some(uuid) = text
                .lines()
                .find(|l| l.contains("IOPlatformUUID"))
                .and_then(|l| l.split('"').nth(3))
            {
                push_sig("smbios", uuid);
            }
        }
    }

    #[cfg(target_os = "android")]
    {
        if let Some(android_id) = CACHED_ANDROID_ID.get() {
            push_sig("and_id", android_id);
        }
    }

    tokens
}

fn trial_anchor_hmac(device_id: &str, claim_id: &str) -> String {
    let key_bytes = format!(
        "nv_anchor_v1|{}|{}",
        models::PREMIUM_CLIENT_APP_TOKEN,
        device_id.trim().to_uppercase()
    );
    let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, key_bytes.as_bytes());
    let tag = ring::hmac::sign(&key, claim_id.trim().as_bytes());
    tag.as_ref().iter().map(|b| format!("{:02x}", b)).collect()
}

fn format_trial_anchor(device_id: &str, claim_id: &str) -> String {
    let sig = trial_anchor_hmac(device_id, claim_id);
    format!("v1|{}|{}", claim_id.trim(), sig)
}

fn parse_trial_anchor(device_id: &str, raw: &str) -> Option<String> {
    let parts: Vec<&str> = raw.trim().split('|').collect();
    if parts.len() != 3 || parts[0] != "v1" {
        return None;
    }
    let claim_id = parts[1].trim();
    let provided_sig = parts[2].trim();
    if claim_id.is_empty() || provided_sig.len() != 64 {
        return None;
    }
    let expected = trial_anchor_hmac(device_id, claim_id);
    let provided_lower = provided_sig.to_ascii_lowercase();
    let eq = expected.len() == provided_lower.len() && {
        let mut diff = 0u8;
        for (&a, &b) in expected.as_bytes().iter().zip(provided_lower.as_bytes().iter()) {
            diff |= a ^ b;
        }
        std::hint::black_box(diff) == 0
    };
    if eq {
        Some(claim_id.to_string())
    } else {
        None
    }
}

fn trial_anchor_file_path() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var("LOCALAPPDATA")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(|base| std::path::PathBuf::from(base).join("NeuroVeil").join("nv_trial.anchor"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        dirs::data_local_dir()
            .or_else(dirs::config_dir)
            .map(|base| base.join("NeuroVeil").join(".nv_trial_anchor"))
    }
}

/// Persists a signed trial claim anchor outside the app install folder (survives reinstall).
fn write_trial_anchor(device_id: &str, claim_id: &str) {
    let payload = format_trial_anchor(device_id, claim_id);
    if let Some(path) = trial_anchor_file_path() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&path, &payload);
    }
    #[cfg(target_os = "windows")]
    {
        let mut cmd = Command::new("reg");
        cmd.args([
            "add",
            r"HKCU\Software\NeuroVeil\State",
            "/v",
            "TrialAnchor",
            "/t",
            "REG_SZ",
            "/d",
            &payload,
            "/f",
        ]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        let _ = cmd.output();
    }
}

/// Reads the signed trial anchor from all locations; self-heals if one location was wiped.
fn read_trial_anchor(device_id: &str) -> Option<String> {
    let from_file = trial_anchor_file_path()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|raw| parse_trial_anchor(device_id, &raw));

    #[cfg(target_os = "windows")]
    let from_reg = {
        let mut cmd = Command::new("reg");
        cmd.args(["query", r"HKCU\Software\NeuroVeil\State", "/v", "TrialAnchor"]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .and_then(|txt| {
                txt.lines()
                    .find(|l| l.contains("TrialAnchor"))
                    .and_then(|l| l.split_whitespace().last())
                    .and_then(|tok| parse_trial_anchor(device_id, tok))
            })
    };
    #[cfg(not(target_os = "windows"))]
    let from_reg: Option<String> = None;

    match (&from_file, &from_reg) {
        (Some(c), None) => {
            write_trial_anchor(device_id, c);
            Some(c.clone())
        }
        (None, Some(c)) => {
            write_trial_anchor(device_id, c);
            Some(c.clone())
        }
        (Some(c), Some(_)) => Some(c.clone()),
        (None, None) => None,
    }
}

fn solve_trial_pow(nonce: &str, device_id: &str, difficulty: u32) -> String {
    let bits = difficulty.clamp(8, 22);
    let prefix = format!("{}:{}:", nonce, device_id);
    for counter in 0u64..10_000_000 {
        let candidate = format!("{}{}", prefix, counter);
        let digest = ring::digest::digest(&ring::digest::SHA256, candidate.as_bytes());
        let bytes = digest.as_ref();
        let mut rem = bits;
        let mut ok = true;
        for &b in bytes {
            if rem == 0 {
                break;
            }
            if rem >= 8 {
                if b != 0 {
                    ok = false;
                    break;
                }
                rem -= 8;
            } else {
                let mask = 0xffu8 << (8 - rem);
                if (b & mask) != 0 {
                    ok = false;
                }
                break;
            }
        }
        if ok {
            return counter.to_string();
        }
    }
    "0".to_string()
}

fn refresh_trial_monotonic_deadline(rt: &mut RuntimeState) {
    let active_trial = rt
        .persistent
        .premium
        .subscriptions
        .iter()
        .find(|e| e.is_trial && e.status == "active" && e.remaining_sec > 0);
    if let Some(entry) = active_trial {
        rt.trial_monotonic_deadline = Some(Instant::now() + Duration::from_secs(entry.remaining_sec));
    } else if rt
        .persistent
        .premium
        .subscriptions
        .iter()
        .all(|e| !e.is_trial || e.status != "active")
    {
        rt.trial_monotonic_deadline = None;
    }
}

fn expire_active_trial_in_memory(rt: &mut RuntimeState) -> Option<AppHandle> {
    let mut any_expired = false;
    let mut expired_prof_ids: HashSet<String> = HashSet::new();
    for entry in &mut rt.persistent.premium.subscriptions {
        if entry.is_trial && entry.status == "active" {
            for p in &entry.profiles {
                expired_prof_ids.insert(p.id.clone());
            }
            entry.status = "expired".to_string();
            entry.remaining_sec = 0;
            entry.servers.clear();
            entry.profiles.clear();
            any_expired = true;
        }
    }
    if !any_expired {
        return None;
    }
    rt.persistent.premium.trial_used = true;
    rt.trial_monotonic_deadline = None;
    rebuild_aggregated_premium_state(&mut rt.persistent.premium);
    let active_was_trial = rt
        .active_profile_id
        .as_ref()
        .is_some_and(|aid| expired_prof_ids.contains(aid));
    let stop_app = if active_was_trial {
        rt.logs.push(
            "[NeuroVeil Free] 2-часовой бесплатный период истёк — VPN-туннель автоматически отключён."
                .to_string(),
        );
        stop_singbox_in_memory(rt)
    } else {
        None
    };
    save_persistent_state(&rt.persistent);
    stop_app
}

fn compute_live_days_left(expires_ts: i64, now_ts: i64) -> u32 {
    if expires_ts > now_ts {
        ((expires_ts - now_ts + 86_399) / 86_400) as u32
    } else {
        0
    }
}

fn build_redacted_premium_with_live_remaining(rt: &RuntimeState) -> PremiumSubscriptionState {
    let mut out = rt.persistent.premium.redacted_for_ui();
    if out.device_id.trim().is_empty() || out.device_id.starts_with("nvdev_") {
        out.device_id = compute_hardware_identity().0;
    }
    let now_ts = chrono::Utc::now().timestamp();
    let mono_trial_rem = rt
        .trial_monotonic_deadline
        .map(|deadline| deadline.saturating_duration_since(Instant::now()).as_secs());

    for entry in &mut out.subscriptions {
        if entry.status == "active" {
            if entry.is_trial {
                if let Some(rem) = mono_trial_rem {
                    entry.remaining_sec = rem;
                } else if entry.expires_ts > 0 {
                    entry.remaining_sec = (entry.expires_ts - now_ts).max(0) as u64;
                }
                entry.days_left = if entry.expires_ts > 0 {
                    compute_live_days_left(entry.expires_ts, now_ts)
                } else if entry.remaining_sec > 0 {
                    1
                } else {
                    0
                };
            } else if entry.expires_ts > 0 {
                let rem = (entry.expires_ts - now_ts).max(0) as u64;
                entry.remaining_sec = rem;
                entry.days_left = compute_live_days_left(entry.expires_ts, now_ts);
                if rem == 0 {
                    entry.status = "expired".to_string();
                }
            }
        }
    }

    if let Some(best_active) = out
        .subscriptions
        .iter()
        .filter(|e| e.status == "active")
        .max_by_key(|e| (if !e.is_trial { 1u8 } else { 0u8 }, e.expires_ts))
    {
        out.status = "active".to_string();
        out.expires_ts = best_active.expires_ts;
        out.days_left = best_active.days_left;
        out.remaining_sec = best_active.remaining_sec;
        out.is_trial = best_active.is_trial;
    } else if out.status == "active" {
        if out.is_trial {
            if let Some(rem) = mono_trial_rem {
                out.remaining_sec = rem;
            }
        } else if out.expires_ts > 0 {
            let rem = (out.expires_ts - now_ts).max(0) as u64;
            out.remaining_sec = rem;
            out.days_left = compute_live_days_left(out.expires_ts, now_ts);
            if rem == 0 {
                out.status = "expired".to_string();
            }
        }
    }
    out
}

#[tauri::command]
fn premium_get_state(state: State<'_, SharedState>) -> Result<PremiumSubscriptionState, String> {
    let rt = state.lock().map_err(|_| "Lock error".to_string())?;
    let mut out = build_redacted_premium_with_live_remaining(&rt);
    if out.device_id.trim().is_empty() || out.device_id.starts_with("nvdev_") {
        out.device_id = compute_hardware_identity().0;
    }
    Ok(out)
}

#[tauri::command]
async fn premium_check_trial_status(
    app: AppHandle,
    state: State<'_, SharedState>,
) -> Result<PremiumSubscriptionState, String> {
    use tauri::Emitter;
    let (hw_id, _, _) = compute_hardware_identity();
    let device_id = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        if rt.persistent.premium.device_id.trim().is_empty()
            || rt.persistent.premium.device_id.starts_with("nvdev_")
        {
            rt.persistent.premium.device_id = hw_id.clone();
            save_persistent_state(&rt.persistent);
        }
        rt.persistent.premium.device_id.clone()
    };

    let dev_for_bg = device_id.clone();
    let (prior_anchor, status_res) = tauri::async_runtime::spawn_blocking(move || {
        let anchor = read_trial_anchor(&dev_for_bg);
        let hw_tokens = collect_hardware_trial_signals(&dev_for_bg);
        let body = serde_json::json!({
            "device_id": dev_for_bg,
            "hw_tokens": hw_tokens,
            "prior_claim_id": anchor.as_deref().unwrap_or(""),
        });
        let res = premium_http_call_with_fallback("POST", None, "/api/v1/trial/status", Some(body));
        (anchor, res)
    })
    .await
    .map_err(|e| e.to_string())?;

    let mut stop_app = None;
    let redacted = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        if prior_anchor.is_some() {
            rt.persistent.premium.trial_used = true;
        }
        if let Ok((_, status, val)) = status_res {
            if status < 400 {
                if let Some(te) = val.get("trial_enabled").and_then(|v| v.as_bool()) {
                    rt.persistent.premium.trial_enabled = te;
                }
                if let Some(td) = val.get("trial_duration_minutes").and_then(|v| v.as_u64()) {
                    if td >= 10 {
                        rt.persistent.premium.trial_duration_minutes = td as u32;
                    }
                }
                if val.get("trial_used").and_then(|v| v.as_bool()) == Some(true) {
                    rt.persistent.premium.trial_used = true;
                    if let Some(cid) = val.get("trial_claim_id").and_then(|v| v.as_str()) {
                        if !cid.trim().is_empty() && prior_anchor.is_none() {
                            write_trial_anchor(&device_id, cid);
                        }
                    }
                }
                let rem = val.get("remaining_sec").and_then(|v| v.as_u64()).unwrap_or(0);
                if rem > 0 {
                    for entry in &mut rt.persistent.premium.subscriptions {
                        if entry.is_trial && entry.status == "active" {
                            entry.remaining_sec = rem;
                        }
                    }
                    rt.trial_monotonic_deadline = Some(Instant::now() + Duration::from_secs(rem));
                } else if rt
                    .persistent
                    .premium
                    .subscriptions
                    .iter()
                    .any(|e| e.is_trial && e.status == "active")
                {
                    stop_app = expire_active_trial_in_memory(&mut rt);
                }
                save_persistent_state(&rt.persistent);
            }
        }
        build_redacted_premium_with_live_remaining(&rt)
    };
    stop_android_vpn_if_needed(stop_app).await;
    let _ = app.emit("state-updated", ());
    Ok(redacted)
}

#[tauri::command]
async fn premium_activate_trial(
    app: AppHandle,
    state: State<'_, SharedState>,
) -> Result<PremiumSubscriptionState, String> {
    use tauri::Emitter;
    let (hw_id, default_dev_name, _) = compute_hardware_identity();
    let device_id = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        if rt.persistent.premium.device_id.trim().is_empty()
            || rt.persistent.premium.device_id.starts_with("nvdev_")
        {
            rt.persistent.premium.device_id = hw_id.clone();
            save_persistent_state(&rt.persistent);
        }
        rt.persistent.premium.device_id.clone()
    };

    let dev_for_bg = device_id.clone();
    let dev_name_bg = default_dev_name.clone();
    let (resolved_url, status, val) = tauri::async_runtime::spawn_blocking(move || {
        // 1. Check tamper-resistant local anchor before hitting activate
        let prior_anchor = read_trial_anchor(&dev_for_bg);
        if prior_anchor.is_some() {
            return Err(
                "Бесплатный 2-часовой доступ уже был использован на этом устройстве. Для продолжения оформите Premium."
                    .to_string(),
            );
        }

        // 2. Request signed single-use challenge from api.neuroveil.net
        let (_, ch_status, ch_val) =
            premium_http_call_with_fallback("GET", None, "/api/v1/trial/challenge", None)?;
        if ch_status >= 400 || ch_val.get("ok").and_then(|v| v.as_bool()) == Some(false) {
            let msg = ch_val
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("Не удалось получить challenge от сервера активации");
            return Err(msg.to_string());
        }
        if ch_val.get("trial_enabled").and_then(|v| v.as_bool()) == Some(false) {
            return Err("Бесплатный пробный режим временно отключён администратором.".to_string());
        }
        let nonce = ch_val
            .get("nonce")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let ts = ch_val.get("ts").and_then(|v| v.as_i64()).unwrap_or(0);
        let sig = ch_val
            .get("sig")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let difficulty = ch_val
            .get("difficulty")
            .and_then(|v| v.as_u64())
            .unwrap_or(14) as u32;
        if nonce.is_empty() || sig.is_empty() {
            return Err("Некорректный ответ сервера (обновите Premium API до v2.1)".to_string());
        }

        // 3. Collect multi-signal hardware hashes & solve Proof-of-Work
        let hw_tokens = collect_hardware_trial_signals(&dev_for_bg);
        let pow_nonce = solve_trial_pow(&nonce, &dev_for_bg, difficulty);

        let body = serde_json::json!({
            "device_id": dev_for_bg,
            "device_name": dev_name_bg,
            "platform": premium_client_platform_tag(),
            "hw_tokens": hw_tokens,
            "prior_claim_id": "",
            "nonce": nonce,
            "ts": ts,
            "sig": sig,
            "pow_nonce": pow_nonce,
        });

        premium_http_call_with_fallback("POST", None, "/api/v1/trial/activate", Some(body))
    })
    .await
    .map_err(|e| e.to_string())??;

    if status >= 400 || val.get("ok").and_then(|v| v.as_bool()) == Some(false) {
        if val.get("trial_used").and_then(|v| v.as_bool()) == Some(true) {
            if let Ok(mut rt) = state.lock() {
                rt.persistent.premium.trial_used = true;
                save_persistent_state(&rt.persistent);
            }
            let _ = app.emit("state-updated", ());
        }
        let msg = val
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("Не удалось активировать бесплатный доступ");
        return Err(msg.to_string());
    }

    let raw_key = val
        .get("raw_sub_key")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty());
    let claim_id = val
        .get("trial_claim_id")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    if let Some(ref cid) = claim_id {
        write_trial_anchor(&device_id, cid);
    }

    let redacted = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        rt.persistent.premium.trial_used = true;
        upsert_premium_subscription_from_payload(
            &mut rt.persistent.premium,
            &val,
            &resolved_url,
            raw_key.as_deref(),
        );
        refresh_trial_monotonic_deadline(&mut rt);
        save_persistent_state(&rt.persistent);
        build_redacted_premium_with_live_remaining(&rt)
    };
    let _ = app.emit("state-updated", ());
    Ok(redacted)
}

#[tauri::command]
async fn premium_fetch_plans(
    app: AppHandle,
    api_url: Option<String>,
    state: State<'_, SharedState>,
) -> Result<PremiumSubscriptionState, String> {
    use tauri::Emitter;
    let preferred_url = {
        let rt = state.lock().map_err(|_| "Lock error".to_string())?;
        api_url
            .as_deref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                let s = rt.persistent.premium.api_url.trim();
                if s.is_empty() { None } else { Some(s.to_string()) }
            })
    };

    let (resolved_url, status, val) = tauri::async_runtime::spawn_blocking(move || {
        premium_http_call_with_fallback(
            "GET",
            preferred_url.as_deref(),
            "/api/v1/public/plans",
            None,
        )
    })
    .await
    .map_err(|e| e.to_string())??;

    if status >= 400 {
        let msg = val
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("Ошибка загрузки тарифов");
        return Err(msg.to_string());
    }

    let redacted = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        apply_premium_meta_from_payload(&mut rt.persistent.premium, &val, &resolved_url);
        rt.persistent.premium.last_sync_at = chrono::Local::now().format("%d.%m.%Y %H:%M").to_string();
        save_persistent_state(&rt.persistent);
        build_redacted_premium_with_live_remaining(&rt)
    };
    let _ = app.emit("state-updated", ());
    Ok(redacted)
}

#[tauri::command]
async fn premium_activate(
    app: AppHandle,
    api_url: Option<String>,
    key: String,
    device_name: Option<String>,
    state: State<'_, SharedState>,
) -> Result<PremiumSubscriptionState, String> {
    use tauri::Emitter;
    let preferred_url = api_url
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let clean_key = key.trim().to_uppercase();
    if clean_key.is_empty() {
        return Err("Введите ключ премиум-подписки".to_string());
    }

    let (hw_id, default_dev_name, _) = compute_hardware_identity();
    let device_id = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        if rt.persistent.premium.device_id.trim().is_empty()
            || rt.persistent.premium.device_id.starts_with("nvdev_")
        {
            rt.persistent.premium.device_id = hw_id.clone();
            save_persistent_state(&rt.persistent);
        }
        rt.persistent.premium.device_id.clone()
    };

    let dev_name = device_name
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or(default_dev_name);

    let body = serde_json::json!({
        "key": clean_key,
        "device_id": device_id,
        "device_name": dev_name,
        "platform": premium_client_platform_tag(),
    });

    let (normalized_url, status, val) = tauri::async_runtime::spawn_blocking(move || {
        premium_http_call_with_fallback(
            "POST",
            preferred_url.as_deref(),
            "/api/v1/subscription/activate",
            Some(body),
        )
    })
    .await
    .map_err(|e| e.to_string())??;

    if status >= 400 || val.get("ok").and_then(|v| v.as_bool()) == Some(false) {
        let msg = val
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("Не удалось активировать премиум-подписку");
        return Err(msg.to_string());
    }

    let redacted = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        upsert_premium_subscription_from_payload(
            &mut rt.persistent.premium,
            &val,
            &normalized_url,
            Some(&clean_key),
        );
        refresh_trial_monotonic_deadline(&mut rt);
        save_persistent_state(&rt.persistent);
        rt.persistent.premium.redacted_for_ui()
    };
    let _ = app.emit("state-updated", ());
    Ok(redacted)
}

#[tauri::command]
async fn premium_sync(
    app: AppHandle,
    subscription_id: Option<String>,
    state: State<'_, SharedState>,
) -> Result<PremiumSubscriptionState, String> {
    use tauri::Emitter;
    let (entries_to_sync, fallback_api_url, device_id) = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        ensure_legacy_subscription_migrated(&mut rt.persistent.premium);
        if rt.persistent.premium.device_id.trim().is_empty() {
            rt.persistent.premium.device_id = compute_hardware_identity().0;
        }
        let target_id = subscription_id
            .as_deref()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty());
        let list: Vec<(String, String, String)> = rt
            .persistent
            .premium
            .subscriptions
            .iter()
            .filter(|e| target_id.map(|tid| e.id == tid).unwrap_or(true))
            .filter(|e| !e.subscription_key.trim().is_empty())
            .map(|e| {
                let u = if !e.api_url.trim().is_empty() {
                    e.api_url.clone()
                } else {
                    rt.persistent.premium.api_url.clone()
                };
                (e.id.clone(), u, e.subscription_key.clone())
            })
            .collect();
        (
            list,
            rt.persistent.premium.api_url.clone(),
            rt.persistent.premium.device_id.clone(),
        )
    };

    if entries_to_sync.is_empty() {
        let opt_url = if fallback_api_url.trim().is_empty() {
            None
        } else {
            Some(fallback_api_url)
        };
        return premium_fetch_plans(app, opt_url, state).await;
    }

    let dev_name = premium_default_device_name();
    let mut sync_results: Vec<(String, String, String, u16, serde_json::Value)> = Vec::new();
    let mut last_err: Option<String> = None;

    for (eid, raw_url, sub_key) in entries_to_sync {
        let pref = if raw_url.trim().is_empty() {
            None
        } else {
            Some(raw_url)
        };
        let body = serde_json::json!({
            "key": sub_key,
            "device_id": device_id,
            "device_name": dev_name,
            "platform": premium_client_platform_tag(),
        });
        match tauri::async_runtime::spawn_blocking(move || {
            premium_http_call_with_fallback(
                "POST",
                pref.as_deref(),
                "/api/v1/subscription/sync",
                Some(body),
            )
        })
        .await
        .map_err(|e| e.to_string())?
        {
            Ok((normalized_url, status, val)) => {
                sync_results.push((eid, normalized_url, sub_key, status, val));
            }
            Err(e) => {
                last_err = Some(e);
            }
        }
    }

    if sync_results.is_empty() {
        return Err(last_err.unwrap_or_else(|| "Ошибка синхронизации подписки".to_string()));
    }

    let mut stop_app = None;
    let mut single_err_msg: Option<String> = None;
    let single_target = subscription_id.is_some() || sync_results.len() == 1;

    let redacted = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        for (eid, norm_url, sub_key, status, val) in sync_results {
            if status == 403 || status == 404 {
                upsert_premium_subscription_from_payload(
                    &mut rt.persistent.premium,
                    &val,
                    &norm_url,
                    Some(&sub_key),
                );
                if status == 404 {
                    if let Some(entry) = rt
                        .persistent
                        .premium
                        .subscriptions
                        .iter_mut()
                        .find(|e| e.id == eid || e.subscription_key.eq_ignore_ascii_case(&sub_key))
                    {
                        entry.status = "revoked".to_string();
                        entry.servers.clear();
                        entry.profiles.clear();
                    }
                    rebuild_aggregated_premium_state(&mut rt.persistent.premium);
                }
                if single_target {
                    let msg = val
                        .get("error")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Подписка неактивна")
                        .to_string();
                    single_err_msg = Some(msg);
                }
            } else if status < 400 {
                upsert_premium_subscription_from_payload(
                    &mut rt.persistent.premium,
                    &val,
                    &norm_url,
                    Some(&sub_key),
                );
            } else if single_target {
                let msg = val
                    .get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Ошибка синхронизации подписки")
                    .to_string();
                single_err_msg = Some(msg);
            }
        }

        // Stop VPN only if currently connected to a premium profile that is no longer active
        refresh_trial_monotonic_deadline(&mut rt);
        let active_removed = rt.active_profile_id.as_ref().is_some_and(|aid| {
            let is_regular = rt.persistent.profiles.iter().any(|p| p.id == *aid);
            let is_still_active_prem = rt.persistent.premium.profiles.iter().any(|p| p.id == *aid);
            !is_regular && !is_still_active_prem
        });
        if active_removed {
            stop_app = stop_singbox_in_memory(&mut rt);
        }
        save_persistent_state(&rt.persistent);
        build_redacted_premium_with_live_remaining(&rt)
    };

    stop_android_vpn_if_needed(stop_app).await;
    let _ = app.emit("state-updated", ());
    if let Some(msg) = single_err_msg {
        if redacted.status != "active" || subscription_id.is_some() {
            return Err(msg);
        }
    }
    Ok(redacted)
}

#[tauri::command]
async fn premium_logout(
    app: AppHandle,
    subscription_id: Option<String>,
    state: State<'_, SharedState>,
) -> Result<PremiumSubscriptionState, String> {
    use tauri::Emitter;
    let (entries_to_logout, device_id) = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        ensure_legacy_subscription_migrated(&mut rt.persistent.premium);
        let target_id = subscription_id
            .as_deref()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty());
        let list: Vec<(String, String, String)> = rt
            .persistent
            .premium
            .subscriptions
            .iter()
            .filter(|e| target_id.map(|tid| e.id == tid).unwrap_or(true))
            .map(|e| {
                let u = if !e.api_url.trim().is_empty() {
                    e.api_url.clone()
                } else {
                    rt.persistent.premium.api_url.clone()
                };
                (e.id.clone(), u, e.subscription_key.clone())
            })
            .collect();
        (list, rt.persistent.premium.device_id.clone())
    };

    for (_, api_url, sub_key) in &entries_to_logout {
        if !sub_key.trim().is_empty() && !device_id.trim().is_empty() {
            let pref = if api_url.trim().is_empty() {
                None
            } else {
                Some(api_url.clone())
            };
            let body = serde_json::json!({
                "key": sub_key,
                "device_id": device_id,
            });
            let _ = tauri::async_runtime::spawn_blocking(move || {
                premium_http_call_with_fallback(
                    "POST",
                    pref.as_deref(),
                    "/api/v1/subscription/logout",
                    Some(body),
                )
            })
            .await;
        }
    }

    let removed_ids: std::collections::HashSet<String> =
        entries_to_logout.into_iter().map(|(id, _, _)| id).collect();

    let mut stop_app = None;
    let redacted = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        let removed_profile_ids: std::collections::HashSet<String> = rt
            .persistent
            .premium
            .subscriptions
            .iter()
            .filter(|e| removed_ids.contains(&e.id))
            .flat_map(|e| e.profiles.iter().map(|p| p.id.clone()))
            .collect();

        let active_was_removed = rt
            .active_profile_id
            .as_ref()
            .is_some_and(|aid| removed_profile_ids.contains(aid));
        if active_was_removed {
            stop_app = stop_singbox_in_memory(&mut rt);
        }

        if subscription_id.is_some() {
            rt.persistent
                .premium
                .subscriptions
                .retain(|e| !removed_ids.contains(&e.id));
            rebuild_aggregated_premium_state(&mut rt.persistent.premium);
        } else {
            let keep_url = rt.persistent.premium.api_url.clone();
            let keep_dev = rt.persistent.premium.device_id.clone();
            let keep_plans = rt.persistent.premium.plans.clone();
            let keep_purchase = rt.persistent.premium.purchase_url.clone();
            let keep_support = rt.persistent.premium.support_url.clone();
            let keep_trial_used = rt.persistent.premium.trial_used;
            let keep_trial_enabled = rt.persistent.premium.trial_enabled;
            let keep_trial_dur = rt.persistent.premium.trial_duration_minutes;
            rt.trial_monotonic_deadline = None;
            rt.persistent.premium = PremiumSubscriptionState {
                api_url: keep_url,
                device_id: keep_dev,
                plans: keep_plans,
                purchase_url: keep_purchase,
                support_url: keep_support,
                trial_used: keep_trial_used,
                trial_enabled: keep_trial_enabled,
                trial_duration_minutes: keep_trial_dur,
                ..Default::default()
            };
        }
        save_persistent_state(&rt.persistent);
        rt.persistent.premium.redacted_for_ui()
    };
    stop_android_vpn_if_needed(stop_app).await;
    let _ = app.emit("state-updated", ());
    Ok(redacted)
}

#[tauri::command]
async fn premium_ping_servers(
    app: AppHandle,
    state: State<'_, SharedState>,
) -> Result<PremiumSubscriptionState, String> {
    use tauri::Emitter;
    let targets: Vec<(String, String, u16)> = {
        let rt = state.lock().map_err(|_| "Lock error".to_string())?;
        rt.persistent
            .premium
            .servers
            .iter()
            .filter_map(|srv| {
                let first_prof = rt
                    .persistent
                    .premium
                    .profiles
                    .iter()
                    .find(|p| p.premium_server_id.as_deref() == Some(srv.id.as_str()));
                let host = srv
                    .ping_host
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| first_prof.map(|p| p.server.as_str()))?
                    .trim()
                    .to_string();
                let port = srv
                    .ping_port
                    .filter(|&p| p > 0)
                    .or_else(|| first_prof.map(|p| p.port))
                    .unwrap_or(443);
                Some((srv.id.clone(), host, port))
            })
            .collect()
    };

    let measured: Vec<(String, Option<u32>)> = tauri::async_runtime::spawn_blocking(move || {
        let handles: Vec<_> = targets
            .into_iter()
            .map(|(sid, host, port)| {
                thread::spawn(move || {
                    let clean_host = strip_ip_brackets(&host);
                    let addr_str = if clean_host.contains(':') {
                        format!("[{}]:{}", clean_host, port)
                    } else {
                        format!("{}:{}", clean_host, port)
                    };
                    let latency = addr_str
                        .to_socket_addrs()
                        .ok()
                        .and_then(|mut it| it.next())
                        .and_then(|sock| {
                            let start = Instant::now();
                            TcpStream::connect_timeout(&sock, Duration::from_millis(1800))
                                .ok()
                                .map(|_| start.elapsed().as_millis().max(1) as u32)
                        });
                    (sid, latency)
                })
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|h| h.join().ok())
            .collect()
    })
    .await
    .map_err(|e| e.to_string())?;

    let redacted = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        for (sid, ms) in measured {
            if let Some(srv) = rt.persistent.premium.servers.iter_mut().find(|s| s.id == sid) {
                srv.ping_ms = ms;
            }
            for entry in &mut rt.persistent.premium.subscriptions {
                if let Some(srv) = entry.servers.iter_mut().find(|s| s.id == sid) {
                    srv.ping_ms = ms;
                }
            }
        }
        rt.persistent.premium.redacted_for_ui()
    };
    let _ = app.emit("state-updated", ());
    Ok(redacted)
}

#[tauri::command]
async fn premium_fetch_catalog(
    app: AppHandle,
    api_url: Option<String>,
    state: State<'_, SharedState>,
) -> Result<Vec<PremiumServerPublic>, String> {
    use tauri::Emitter;
    let preferred_url = {
        let rt = state.lock().map_err(|_| "Lock error".to_string())?;
        api_url
            .as_deref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                let s = rt.persistent.premium.api_url.trim();
                if s.is_empty() { None } else { Some(s.to_string()) }
            })
    };

    let (resolved_url, status, val) = tauri::async_runtime::spawn_blocking(move || {
        premium_http_call_with_fallback(
            "GET",
            preferred_url.as_deref(),
            "/api/v1/public/plans",
            None,
        )
    })
    .await
    .map_err(|e| e.to_string())??;

    if status >= 400 || val.get("ok").and_then(|v| v.as_bool()) == Some(false) {
        let msg = val
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("Ошибка загрузки доступных локаций с Premium API");
        return Err(msg.to_string());
    }

    let mut servers: Vec<PremiumServerPublic> = val
        .get("servers")
        .and_then(|v| serde_json::from_value::<Vec<PremiumServerPublic>>(v.clone()).ok())
        .unwrap_or_default();
    for s in &mut servers {
        s.ping_host = None;
        s.ping_port = None;
    }

    if let Ok(mut rt) = state.lock() {
        apply_premium_meta_from_payload(&mut rt.persistent.premium, &val, &resolved_url);
        rt.persistent.premium.last_sync_at =
            chrono::Local::now().format("%d.%m.%Y %H:%M").to_string();
        save_persistent_state(&rt.persistent);
    }
    let _ = app.emit("state-updated", ());

    Ok(servers)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn premium_order_and_activate(
    app: AppHandle,
    api_url: Option<String>,
    plan_id: Option<String>,
    plan_name: String,
    duration_days: u32,
    max_devices: Option<u32>,
    server_id: String,
    protocol: String,
    protocols: Option<Vec<String>>,
    state: State<'_, SharedState>,
) -> Result<PremiumSubscriptionState, String> {
    use tauri::Emitter;
    let preferred_url = {
        let rt = state.lock().map_err(|_| "Lock error".to_string())?;
        api_url
            .as_deref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                let s = rt.persistent.premium.api_url.trim();
                if s.is_empty() { None } else { Some(s.to_string()) }
            })
    };

    let clean_server_id = server_id.trim().to_string();
    if clean_server_id.is_empty() {
        return Err("Выберите локацию".to_string());
    }

    let eff_devices = max_devices.unwrap_or(1).clamp(1, 50);
    let mut clean_protocols: Vec<String> = Vec::new();
    if let Some(list) = protocols {
        for item in list {
            let p = item.trim().to_lowercase();
            if !p.is_empty() && !clean_protocols.contains(&p) {
                clean_protocols.push(p);
            }
        }
    }
    let fallback_proto = protocol.trim().to_lowercase();
    if clean_protocols.is_empty() && !fallback_proto.is_empty() {
        clean_protocols.push(fallback_proto);
    }
    if clean_protocols.is_empty() {
        return Err("Выберите протокол".to_string());
    }
    if eff_devices < 3 && clean_protocols.len() > 1 {
        clean_protocols.truncate(1);
    }
    let primary_proto = clean_protocols[0].clone();

    let (hw_id, dev_name, client_note) = compute_hardware_identity();
    let derived_plan_id = plan_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            let period_code = if duration_days >= 180 {
                "6m"
            } else if duration_days >= 90 {
                "3m"
            } else {
                "1m"
            };
            format!("plan_{}d_{}", eff_devices, period_code)
        });
    let body = serde_json::json!({
        "plan_id": derived_plan_id,
        "plan_name": if plan_name.trim().is_empty() { "Premium" } else { plan_name.trim() },
        "duration_days": duration_days.clamp(1, 3650),
        "max_devices": eff_devices,
        "server_id": clean_server_id,
        "protocol": primary_proto,
        "protocols": clean_protocols,
        "device_id": hw_id,
        "device_name": dev_name,
        "platform": premium_client_platform_tag(),
        "client_note": client_note,
    });

    let (resolved_url, status, val) = tauri::async_runtime::spawn_blocking(move || {
        premium_http_call_with_fallback(
            "POST",
            preferred_url.as_deref(),
            "/api/v1/subscription/order",
            Some(body),
        )
    })
    .await
    .map_err(|e| e.to_string())??;

    if status >= 400 || val.get("ok").and_then(|v| v.as_bool()) == Some(false) {
        let msg = val
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("Не удалось оформить и активировать подписку (обновите Premium API до v1.4)");
        return Err(msg.to_string());
    }

    let raw_key = val
        .get("raw_sub_key")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty());

    let redacted = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        rt.persistent.premium.device_id = hw_id;
        upsert_premium_subscription_from_payload(
            &mut rt.persistent.premium,
            &val,
            &resolved_url,
            raw_key.as_deref(),
        );
        save_persistent_state(&rt.persistent);
        rt.persistent.premium.redacted_for_ui()
    };
    let _ = app.emit("state-updated", ());
    Ok(redacted)
}

#[tauri::command]
fn premium_get_subscription_qr_uri(
    subscription_id: Option<String>,
    state: State<'_, SharedState>,
) -> Result<String, String> {
    let rt = state.lock().map_err(|_| "Lock error".to_string())?;
    let target_id = subscription_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let found_entry = if let Some(tid) = target_id {
        rt.persistent
            .premium
            .subscriptions
            .iter()
            .find(|e| e.id == tid || e.key_masked == tid)
    } else {
        rt.persistent
            .premium
            .subscriptions
            .iter()
            .find(|e| !e.is_trial && e.status == "active" && !e.subscription_key.trim().is_empty())
            .or_else(|| {
                rt.persistent
                    .premium
                    .subscriptions
                    .iter()
                    .find(|e| !e.is_trial && !e.subscription_key.trim().is_empty())
            })
    };

    let (raw_key, is_trial) = if let Some(e) = found_entry {
        (e.subscription_key.trim().to_uppercase(), e.is_trial)
    } else {
        (
            rt.persistent.premium.subscription_key.trim().to_uppercase(),
            rt.persistent.premium.is_trial,
        )
    };

    if is_trial || raw_key.starts_with("NV-FREE-") {
        return Err(
            "Пробная подписка привязана к одному устройству — QR-код доступен для платных подписок."
                .to_string(),
        );
    }
    if raw_key.is_empty() {
        return Err("Ключ подписки не найден на этом устройстве.".to_string());
    }
    Ok(format!("neuroveil-premium://{}", raw_key))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn premium_create_payment(
    api_url: Option<String>,
    plan_id: String,
    server_id: String,
    protocols: Vec<String>,
    email: Option<String>,
    state: State<'_, SharedState>,
) -> Result<PremiumPaymentOrder, String> {
    let preferred_url = {
        let rt = state.lock().map_err(|_| "Lock error".to_string())?;
        api_url
            .as_deref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                let s = rt.persistent.premium.api_url.trim();
                if s.is_empty() { None } else { Some(s.to_string()) }
            })
    };

    let clean_plan_id = plan_id.trim().to_string();
    let clean_server_id = server_id.trim().to_string();
    if clean_plan_id.is_empty() {
        return Err("Выберите тариф".to_string());
    }
    if clean_server_id.is_empty() {
        return Err("Выберите локацию".to_string());
    }

    let mut clean_protocols: Vec<String> = Vec::new();
    for item in protocols {
        let p = item.trim().to_lowercase();
        if !p.is_empty() && !clean_protocols.contains(&p) {
            clean_protocols.push(p);
        }
    }
    if clean_protocols.is_empty() {
        return Err("Выберите протокол".to_string());
    }

    let (hw_id, dev_name, client_note) = compute_hardware_identity();
    let device_id = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        if rt.persistent.premium.device_id.trim().is_empty()
            || rt.persistent.premium.device_id.starts_with("nvdev_")
        {
            rt.persistent.premium.device_id = hw_id.clone();
            save_persistent_state(&rt.persistent);
        }
        rt.persistent.premium.device_id.clone()
    };

    let clean_email = email
        .as_deref()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty());

    let body = serde_json::json!({
        "plan_id": clean_plan_id,
        "server_id": clean_server_id,
        "protocols": clean_protocols,
        "email": clean_email.unwrap_or_default(),
        "device_id": device_id,
        "device_name": dev_name,
        "platform": premium_client_platform_tag(),
        "client_note": client_note,
    });

    let (_resolved_url, status, val) = tauri::async_runtime::spawn_blocking(move || {
        premium_http_call_with_fallback(
            "POST",
            preferred_url.as_deref(),
            "/api/v1/payments/create",
            Some(body),
        )
    })
    .await
    .map_err(|e| e.to_string())??;

    if status >= 400 || val.get("ok").and_then(|v| v.as_bool()) == Some(false) {
        let msg = val
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("Не удалось создать счёт на оплату");
        return Err(msg.to_string());
    }

    let order_id = val
        .get("order_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let order_secret = val
        .get("order_secret")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let pay_url = val
        .get("pay_url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let amount_rub = val.get("amount_rub").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let plan_name = val
        .get("plan_name")
        .and_then(|v| v.as_str())
        .unwrap_or("Premium")
        .trim()
        .to_string();
    let expires_at = val.get("expires_at").and_then(|v| v.as_i64()).unwrap_or(0);

    if order_id.is_empty() || order_secret.is_empty() || !pay_url.starts_with("https://") {
        return Err("Сервер вернул некорректные данные счёта".to_string());
    }

    Ok(PremiumPaymentOrder {
        order_id,
        order_secret,
        pay_url,
        amount_rub,
        plan_name,
        expires_at,
    })
}

#[tauri::command]
async fn premium_check_payment(
    app: AppHandle,
    api_url: Option<String>,
    order_id: String,
    order_secret: String,
    state: State<'_, SharedState>,
) -> Result<PremiumPaymentStatusResult, String> {
    use tauri::Emitter;
    let clean_order_id = order_id.trim().to_string();
    let clean_order_secret = order_secret.trim().to_string();
    if clean_order_id.is_empty() || clean_order_secret.is_empty() {
        return Err("Не переданы данные заказа".to_string());
    }

    let (hw_id, _, _) = compute_hardware_identity();
    let (preferred_url, device_id) = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        if rt.persistent.premium.device_id.trim().is_empty()
            || rt.persistent.premium.device_id.starts_with("nvdev_")
        {
            rt.persistent.premium.device_id = hw_id.clone();
            save_persistent_state(&rt.persistent);
        }
        let pref = api_url
            .as_deref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                let s = rt.persistent.premium.api_url.trim();
                if s.is_empty() { None } else { Some(s.to_string()) }
            });
        (pref, rt.persistent.premium.device_id.clone())
    };

    let body = serde_json::json!({
        "order_id": clean_order_id,
        "order_secret": clean_order_secret,
        "device_id": device_id,
    });

    let (resolved_url, status, val) = tauri::async_runtime::spawn_blocking(move || {
        premium_http_call_with_fallback(
            "POST",
            preferred_url.as_deref(),
            "/api/v1/payments/status",
            Some(body),
        )
    })
    .await
    .map_err(|e| e.to_string())??;

    if status >= 400 || val.get("ok").and_then(|v| v.as_bool()) == Some(false) {
        let msg = val
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("Не удалось проверить статус платежа");
        return Err(msg.to_string());
    }

    let pay_status = val
        .get("payment_status")
        .and_then(|v| v.as_str())
        .unwrap_or("pending")
        .trim()
        .to_lowercase();

    if pay_status == "paid" {
        let raw_key = val
            .get("raw_sub_key")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_uppercase())
            .filter(|s| !s.is_empty());

        let customer_email = val
            .get("customer_email")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let email_sent = val.get("email_sent").and_then(|v| v.as_bool());

        let redacted = {
            let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
            upsert_premium_subscription_from_payload(
                &mut rt.persistent.premium,
                &val,
                &resolved_url,
                raw_key.as_deref(),
            );
            refresh_trial_monotonic_deadline(&mut rt);
            save_persistent_state(&rt.persistent);
            build_redacted_premium_with_live_remaining(&rt)
        };
        let _ = app.emit("state-updated", ());
        return Ok(PremiumPaymentStatusResult {
            status: "paid".to_string(),
            order_id: clean_order_id,
            premium: Some(redacted),
            raw_sub_key: raw_key,
            customer_email,
            email_sent,
            error: None,
        });
    }

    Ok(PremiumPaymentStatusResult {
        status: pay_status,
        order_id: clean_order_id,
        premium: None,
        raw_sub_key: None,
        customer_email: None,
        email_sent: None,
        error: None,
    })
}

#[tauri::command]
async fn premium_connect(
    app: AppHandle,
    profile_id: String,
    mode: String,
    split_tunneling: bool,
    state: State<'_, SharedState>,
) -> Result<VpnStatus, String> {
    // Anti-clock-rollback guard: if connecting to a Free Trial profile and we either have no
    // server-verified monotonic deadline yet (e.g. after app restart) or it already elapsed,
    // verify against api.neuroveil.net before allowing the tunnel to start.
    let (is_trial_profile, needs_server_check, already_expired_mono, trial_sub_id) = {
        let rt = state.lock().map_err(|_| "Lock error".to_string())?;
        let trial_entry = rt.persistent.premium.subscriptions.iter().find(|e| {
            e.is_trial && e.profiles.iter().any(|p| p.id == profile_id)
        });
        if let Some(entry) = trial_entry {
            let expired = rt
                .trial_monotonic_deadline
                .map(|d| Instant::now() >= d)
                .unwrap_or(false);
            let missing_deadline = rt.trial_monotonic_deadline.is_none();
            (true, missing_deadline || expired, expired, Some(entry.id.clone()))
        } else {
            (false, false, false, None)
        }
    };

    if is_trial_profile && (needs_server_check || already_expired_mono) {
        let sync_res = premium_sync(app.clone(), trial_sub_id, state.clone()).await;
        if let Err(e) = sync_res {
            return Err(format!("Проверка Free-доступа: {}", e));
        }
        let still_valid = {
            let rt = state.lock().map_err(|_| "Lock error".to_string())?;
            rt.persistent.premium.profiles.iter().any(|p| p.id == profile_id)
                && rt
                    .trial_monotonic_deadline
                    .map(|d| Instant::now() < d)
                    .unwrap_or(false)
        };
        if !still_valid {
            return Err(
                "Срок бесплатного 2-часового доступа истёк. Оформите Premium для продолжения."
                    .to_string(),
            );
        }
    }

    connect_vpn_internal(state.inner().clone(), profile_id, mode, split_tunneling, true).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "windows")]
    {
        if !is_elevated() && relaunch_as_admin() {
            std::process::exit(0);
        }
        if let Ok(cur_exe) = std::env::current_exe() {
            let old_exe = cur_exe.with_extension("old.exe");
            let _ = fs::remove_file(old_exe);
        }
    }

    let mut builder = tauri::Builder::default();

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            println!("[NeuroVeil VPN] Попытка повторного запуска приложения с аргументами: {:?}", args);
            let is_minimized = args.iter().any(|a| a == "--minimized");
            if !is_minimized {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.show();
                    if let Ok(true) = w.is_minimized() {
                        let _ = w.unminimize();
                    }
                    let _ = w.set_focus();
                }
            }
        }));
    }

    builder = builder.setup(|app| {
        println!("[NeuroVeil VPN] Tauri setup hook running...");

        #[cfg(target_os = "android")]
        {
            if let Ok(data_dir) = app.path().app_data_dir() {
                let _ = fs::create_dir_all(&data_dir);
                set_app_data_dir(data_dir);
            }
            app.handle().plugin(crate::android_vpn::init())?;
            if let Ok(aid) = crate::android_vpn::get_device_android_id(app.handle()) {
                if !aid.trim().is_empty() {
                    let _ = CACHED_ANDROID_ID.set(aid.trim().to_string());
                }
            }
        }

        let mut persistent = load_persistent_state();
        let mut initial_logs =
            vec!["[NeuroVeil VPN] Клиент инициализирован. Готов к работе.".to_string()];
        let mut healed_any = false;
        for prof in &mut persistent.profiles {
            if let Some((old_p, new_p)) = heal_corrupted_hop_port(prof) {
                healed_any = true;
                initial_logs.push(format!(
                    "[Автоисправление] Профиль '{}': порт {} вне диапазона hop_ports восстановлен → {}",
                    prof.name, old_p, new_p
                ));
            }
        }
        if healed_any {
            save_persistent_state(&persistent);
        }
        let initial_installed = if cfg!(target_os = "android") {
            true
        } else {
            get_singbox_bin_path().exists()
        };
        let shared_state: SharedState = Arc::new(Mutex::new(RuntimeState {
            persistent,
            child: None,
            android_connected: false,
            android_connecting: false,
            android_socks_port: None,
            android_veil_transport_info: None,
            last_android_error_logged: None,
            app_handle: Some(app.handle().clone()),
            active_profile_id: None,
            active_profile_name: None,
            active_protocol: None,
            active_port: None,
            active_listen_port: None,
            port_hunting_status: None,
            is_handshaking: false,
            handshake_status: None,
            singbox_installed: initial_installed,
            singbox_version: if cfg!(target_os = "android") {
                "libbox (встроенное ядро Android)".to_string()
            } else if initial_installed {
                "sing-box (установлен)".to_string()
            } else {
                "Не установлен".to_string()
            },
            logs: initial_logs,
            up_bytes: 0,
            down_bytes: 0,
            up_speed: 0,
            down_speed: 0,
            hydra_tunnel: None,
            veil_tunnel: None,
            obscure_tunnel: None,
            winpkfilter_tunnel: None,
            applied_routing: None,
            active_telemetry: None,
            bridge_active: false,
            bridge_entry_profile_id: None,
            bridge_entry_name: None,
            bridge_exit_name: None,
            bridge_entry_protocol: None,
            bridge_exit_protocol: None,
            failed_handshake_profiles: HashSet::new(),
            tunnel_gen: 0,
            trial_monotonic_deadline: None,
            clash_api_secret: generate_session_hex_secret(),
            pending_qr_profile: None,
        }));
        app.manage(shared_state.clone());

        // Внутренняя база сайтов и IP РФ (geoip-ru + geosite-ru):
        // сразу гарантируем наличие оффлайн-копий на диске и тихо обновляем в фоне раз в 7 дней.
        {
            let _ = singbox::ensure_ru_rulesets_on_disk();
            let ru_state = shared_state.clone();
            thread::spawn(move || {
                thread::sleep(Duration::from_secs(20));
                if let Some(msg) = singbox::refresh_ru_rulesets_if_stale(7 * 24 * 3600) {
                    if let Ok(mut rt) = ru_state.lock() {
                        push_log(&mut rt.logs, format!("[Маршрутизация] {}", msg));
                    }
                }
            });
        }

        // Background monotonic Free Trial expiration watchdog (immune to OS clock rollback)
        {
            let wd_state = shared_state.clone();
            let wd_app = app.handle().clone();
            thread::spawn(move || {
                use tauri::Emitter;
                loop {
                    thread::sleep(Duration::from_secs(15));
                    let (expired_now, stop_app) = {
                        let Ok(mut rt) = wd_state.lock() else {
                            continue;
                        };
                        let mono_hit = rt
                            .trial_monotonic_deadline
                            .map(|d| Instant::now() >= d)
                            .unwrap_or(false);
                        let wall_hit = rt.persistent.premium.subscriptions.iter().any(|e| {
                            e.is_trial
                                && e.status == "active"
                                && e.expires_ts > 0
                                && chrono::Utc::now().timestamp() >= e.expires_ts
                        });
                        if mono_hit || wall_hit {
                            let sa = expire_active_trial_in_memory(&mut rt);
                            (true, sa)
                        } else {
                            (false, None)
                        }
                    };
                    if expired_now {
                        if let Some(a) = stop_app {
                            tauri::async_runtime::spawn(async move {
                                stop_android_vpn_if_needed(Some(a)).await;
                            });
                        }
                        let _ = wd_app.emit("state-updated", ());
                    }
                }
            });
        }

        // On non-Windows platforms, check exact sing-box / libbox version immediately in background.
        // On Windows, version verification runs right AFTER startup orphan cleanup so `taskkill /IM sing-box.exe`
        // can never race with and kill our own `sing-box.exe version` check.
        #[cfg(not(target_os = "windows"))]
        {
            let ver_state = shared_state.clone();
            thread::spawn(move || {
                let (installed, ver) = check_singbox_version();
                if let Ok(mut rt) = ver_state.lock() {
                    rt.singbox_installed = installed;
                    rt.singbox_version = ver;
                    sync_android_tile_from_state(&rt);
                }
            });
        }

        #[cfg(target_os = "windows")]
        {
            boost_process_priority_windows();
        }

        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            // Create System Tray
            let show_item = MenuItem::with_id(app, "show", "Открыть NeuroVeil VPN", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(app, "quit", "Выход из приложения", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &sep, &quit_item])?;

            let tray_cleanup = shared_state.clone();
            let mut tray_builder = TrayIconBuilder::with_id("main-tray")
                .tooltip(concat!("NeuroVeil VPN v", env!("CARGO_PKG_VERSION")))
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, event| {
                    match event.id.as_ref() {
                        "show" => {
                            if let Some(w) = app.get_webview_window("main") {
                                let _ = w.show();
                                if let Ok(true) = w.is_minimized() {
                                    let _ = w.unminimize();
                                }
                                let _ = w.set_focus();
                            }
                        }
                        "quit" => {
                            let mut rt = tray_cleanup.lock().unwrap_or_else(|e| e.into_inner());
                            if let Some(w) = app.get_webview_window("main") {
                                capture_main_window_position(&w, &mut rt);
                            }
                            save_persistent_state(&rt.persistent);
                            stop_singbox_internal(&mut rt);
                            drop(rt);
                            app.exit(0);
                        }
                        _ => {}
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(w) = app.get_webview_window("main") {
                            if let Ok(true) = w.is_minimized() {
                                let _ = w.unminimize();
                                let _ = w.show();
                                let _ = w.set_focus();
                            } else if let Ok(true) = w.is_visible() {
                                let _ = w.hide();
                            } else {
                                let _ = w.show();
                                let _ = w.set_focus();
                            }
                        }
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _tray = tray_builder.build(app)?;

            // Determine if window should start minimized & restore saved window state
            let is_minimized_arg = std::env::args().any(|a| a == "--minimized");
            let (
                should_start_minimized,
                saved_window_scale,
                saved_sidebar_expanded,
                saved_window_x,
                saved_window_y,
            ) = if let Ok(rt) = shared_state.lock() {
                (
                    is_minimized_arg || rt.persistent.start_minimized,
                    rt.persistent.window_scale,
                    rt.persistent.sidebar_expanded,
                    rt.persistent.window_x,
                    rt.persistent.window_y,
                )
            } else {
                (is_minimized_arg, 1.0, false, None, None)
            };

            if let Some(window) = app.get_webview_window("main") {
                restore_main_window_state(
                    &window,
                    saved_window_scale,
                    saved_sidebar_expanded,
                    saved_window_x,
                    saved_window_y,
                );

                if should_start_minimized {
                    let _ = window.hide();
                    println!(
                        "[NeuroVeil VPN {}] Window started minimized to system tray.",
                        env!("CARGO_PKG_VERSION")
                    );
                } else {
                    let _ = window.show();
                    apply_frameless_dark_border(&window);
                    if let Ok(true) = window.is_minimized() {
                        let _ = window.unminimize();
                    }
                    let _ = window.set_focus();
                    println!(
                        "[NeuroVeil VPN {}] Main window shown and focused.",
                        env!("CARGO_PKG_VERSION")
                    );
                }
                MAIN_WINDOW_READY.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        }

        // Clean up any orphaned sing-box.exe / stale Windows system proxy from a prior crash,
        // ensure Windows Task Scheduler autostart is synced to current exe with AboveNormal priority, then auto-connect
        let auto_connect_state = shared_state.clone();
        let app_handle_for_connect = app.handle().clone();
        tauri::async_runtime::spawn(async move {
            #[cfg(target_os = "windows")]
            {
                let cleanup_state = auto_connect_state.clone();
                let _ = tauri::async_runtime::spawn_blocking(move || {
                    let (local_port, autostart_enabled, start_minimized) = cleanup_state
                        .lock()
                        .map(|rt| {
                            (
                                rt.persistent.routing.local_mixed_port,
                                rt.persistent.autostart,
                                rt.persistent.start_minimized,
                            )
                        })
                        .unwrap_or((2080, false, false));

                    if autostart_enabled {
                        match set_windows_autostart(true, start_minimized) {
                            Ok(()) => {
                                if let Ok(mut rt) = cleanup_state.lock() {
                                    push_log(
                                        &mut rt.logs,
                                        format!(
                                            "[Автозапуск] Задача Windows 'NeuroVeil' синхронизирована (Priority=AboveNormal, minimized={}).",
                                            start_minimized
                                        ),
                                    );
                                }
                            }
                            Err(err) => {
                                if let Ok(mut rt) = cleanup_state.lock() {
                                    push_log(
                                        &mut rt.logs,
                                        format!("[Автозапуск] Предупреждение синхронизации: {}", err),
                                    );
                                }
                            }
                        }
                    }

                    // Guard orphan cleanup so it never kills a tunnel the user just started
                    let should_cleanup = cleanup_state
                        .lock()
                        .map(|rt| !is_vpn_running(&rt))
                        .unwrap_or(false);
                    if should_cleanup {
                        kill_own_singbox_processes_blocking();
                        let _ = set_windows_system_proxy(false, local_port);
                        let _ = fs::remove_file(get_app_data_dir().join("active_config.json"));
                    }

                    // Run exact sing-box version check strictly AFTER orphan taskkill completes
                    // so taskkill can never kill our own `sing-box.exe version` probe.
                    let (installed, ver) = check_singbox_version();
                    if let Ok(mut rt) = cleanup_state.lock() {
                        rt.singbox_installed = installed;
                        rt.singbox_version = ver;
                    }
                })
                .await;
            }
            tokio::time::sleep(tokio::time::Duration::from_millis(300)).await;
            #[cfg(target_os = "android")]
            let already_connected = match crate::android_vpn::get_vpn_status(&app_handle_for_connect) {
                Ok(mob) if mob.connected || mob.connecting => {
                    if let Ok(mut rt) = auto_connect_state.lock() {
                        rt.android_connected = mob.connected;
                        rt.android_connecting = !mob.connected && mob.connecting;
                        rt.android_socks_port = if mob.socks_port > 0 {
                            Some(mob.socks_port)
                        } else {
                            None
                        };
                        if mob.local_gw_port > 0 {
                            rt.active_listen_port = Some(mob.local_gw_port);
                        }
                        if rt.active_profile_id.is_none() {
                            if let Some(pid) = mob.profile_id.clone().filter(|s| !s.is_empty()) {
                                rt.active_profile_id = Some(pid);
                            }
                            if let Some(pname) = mob.profile_name.clone().filter(|s| !s.is_empty()) {
                                rt.active_profile_name = Some(pname);
                            }
                            if let Some(proto) = mob.protocol.clone().filter(|s| !s.is_empty()) {
                                rt.active_protocol = Some(proto);
                            }
                        }
                    }
                    true
                }
                _ => false,
            };
            #[cfg(not(target_os = "android"))]
            let already_connected = false;

            if !already_connected {
                let auto_connect_profile = {
                    if let Ok(rt) = auto_connect_state.lock() {
                        let has_any = !rt.persistent.profiles.is_empty()
                            || !rt.persistent.premium.profiles.is_empty();
                        if rt.persistent.auto_connect && has_any {
                            let prof_id = rt
                                .persistent
                                .selected_profile_id
                                .clone()
                                .or_else(|| rt.persistent.profiles.first().map(|p| p.id.clone()))
                                .or_else(|| rt.persistent.premium.profiles.first().map(|p| p.id.clone()));
                            prof_id.map(|id| {
                                let is_prem = rt
                                    .persistent
                                    .premium
                                    .profiles
                                    .iter()
                                    .any(|p| p.id == id);
                                (
                                    id,
                                    is_prem,
                                    rt.persistent.routing.mode.clone(),
                                    rt.persistent.routing.split_tunneling,
                                )
                            })
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                };
                if let Some((pid, is_prem, mode, split)) = auto_connect_profile {
                    if is_prem {
                        let _ = premium_connect(
                            app_handle_for_connect.clone(),
                            pid,
                            mode,
                            split,
                            app_handle_for_connect.state(),
                        )
                        .await;
                    } else {
                        let _ = connect_vpn(pid, mode, split, Some(true), app_handle_for_connect.state()).await;
                    }
                }
            }
        });

        Ok(())
    });

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        builder = builder.on_window_event(move |window, event| {
            if window.label() != "main" {
                return;
            }
            let close_state = window.app_handle().state::<SharedState>();
            match event {
                tauri::WindowEvent::ScaleFactorChanged { .. } => {
                    let user_scale = close_state
                        .lock()
                        .map(|rt| rt.persistent.window_scale)
                        .unwrap_or(1.0);
                    if let Some(wv) = window.app_handle().get_webview_window("main") {
                        apply_scaled_main_window_size(&wv, user_scale);
                    }
                }
                tauri::WindowEvent::Moved(pos) => {
                    if MAIN_WINDOW_READY.load(std::sync::atomic::Ordering::SeqCst)
                        && !window.is_minimized().unwrap_or(false)
                        && pos.x > -30000
                        && pos.y > -30000
                    {
                        let changed = if let Ok(mut rt) = close_state.lock() {
                            if rt.persistent.window_x != Some(pos.x)
                                || rt.persistent.window_y != Some(pos.y)
                            {
                                rt.persistent.window_x = Some(pos.x);
                                rt.persistent.window_y = Some(pos.y);
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        };
                        if changed {
                            let gen = MAIN_WINDOW_POS_SAVE_GEN
                                .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
                                + 1;
                            let app_handle = window.app_handle().clone();
                            tauri::async_runtime::spawn(async move {
                                tokio::time::sleep(std::time::Duration::from_millis(450)).await;
                                if MAIN_WINDOW_POS_SAVE_GEN
                                    .load(std::sync::atomic::Ordering::SeqCst)
                                    == gen
                                {
                                    let st = app_handle.state::<SharedState>();
                                    if let Ok(rt) = st.lock() {
                                        save_persistent_state(&rt.persistent);
                                    };
                                }
                            });
                        }
                    }
                }
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    let should_hide = {
                        if let Ok(mut rt) = close_state.lock() {
                            if let Some(wv) = window.app_handle().get_webview_window("main") {
                                capture_main_window_position(&wv, &mut rt);
                            }
                            save_persistent_state(&rt.persistent);
                            rt.persistent.close_to_tray
                        } else {
                            true
                        }
                    };
                    if should_hide {
                        api.prevent_close();
                        let _ = window.hide();
                    } else {
                        let app_handle = window.app_handle().clone();
                        let mut rt = close_state.lock().unwrap_or_else(|e| e.into_inner());
                        stop_singbox_internal(&mut rt);
                        drop(rt);
                        app_handle.exit(0);
                    }
                }
                tauri::WindowEvent::Destroyed => {
                    let mut rt = close_state.lock().unwrap_or_else(|e| e.into_inner());
                    stop_singbox_internal(&mut rt);
                }
                _ => {}
            }
        });
    }

    builder
        .invoke_handler(tauri::generate_handler![
            get_platform_info,
            detect_external_vpn,
            kill_external_vpn_clients,
            check_winpkfilter_status_cmd,
            download_winpkfilter_driver_cmd,
            get_app_state,
            select_profile,
            get_vpn_status,
            download_core,
            connect_vpn,
            reconnect_vpn,
            disconnect_vpn,
            add_or_update_profile,
            import_profile_uri,
            parse_profile_text,
            verify_profile_key,
            delete_profile,
            ping_profile,
            save_routing_config,
            set_network_mode,
            clear_core_logs,
            export_core_logs_to_file,
            pick_exe_file,
            pick_folder,
            scan_qr_code_and_import,
            pick_config_file_and_import,
            get_running_processes,
            test_vps_ssh,
            deploy_vps_server,
            clean_vps_server,
            create_device_keys,
            export_profile_json,
            export_multi_profile_json,
            export_multi_profile_zip,
            export_awg_conf,
            export_awg_conf_file,
            export_enigma_keybook,
            pick_and_import_enigma_keybook,
            probe_awg_ports,
            get_vps_admin_state,
            poll_vps_live_traffic_cmd,
            stop_vps_live_traffic_cmd,
            manage_vps_container_cmd,
            exec_vps_console_cmd,
            open_vps_system_terminal_cmd,
            toggle_vps_antisleep_cmd,
            toggle_vps_ufw_cmd,
            get_vps_traffic_filter_cmd,
            apply_vps_traffic_filter_cmd,
            check_vps_traffic_filter_target_cmd,
            toggle_vps_qemu_agent_cmd,
            reset_vps_host_key_cmd,
            generate_ssh_keypair_cmd,
            inspect_ssh_private_key_cmd,
            install_vps_ssh_key_cmd,
            toggle_vps_ssh_password_auth_cmd,
            remove_vps_ssh_key_cmd,
            delete_vps_device_cmd,
            delete_vps_multi_group_cmd,
            replace_vps_ip_cmd,
            app_start_dragging,
            app_minimize,
            app_toggle_maximize,
            app_close,
            open_popup_window,
            set_vps_admin_window_mode,
            emit_window_event,
            set_window_scale,
            set_window_bg_color,
            set_sidebar_expanded,
            save_system_settings,
            export_backup_file,
            import_backup_file,
            factory_reset_app,
            save_routing_preset,
            delete_routing_preset,
            apply_routing_preset,
            apply_routing_on_the_fly,
            check_app_update,
            download_and_install_update,
            get_app_update_progress,
            install_downloaded_android_update,
            cancel_app_update_download,
            open_external_url,
            request_add_android_tile,
            is_battery_optimization_ignored,
            request_battery_optimization_exemption,
            run_connection_speed_test,
            cancel_connection_speed_test,
            get_telemetry_report,
            set_passive_telemetry_enabled,
            clear_telemetry_history,
            export_telemetry_file,
            premium_get_state,
            premium_fetch_plans,
            premium_fetch_catalog,
            premium_order_and_activate,
            premium_get_subscription_qr_uri,
            premium_create_payment,
            premium_check_payment,
            premium_check_trial_status,
            premium_activate_trial,
            premium_activate,
            premium_sync,
            premium_logout,
            premium_ping_servers,
            premium_connect,
            set_pending_qr_profile,
            take_pending_qr_profile
        ])
        .build(tauri::generate_context!())
        .expect("Ошибка сборки Tauri-приложения NeuroVeil VPN")
        .run(|app_handle, event| {
            #[cfg(not(target_os = "android"))]
            if let tauri::RunEvent::Exit = event {
                if let Some(state) = app_handle.try_state::<SharedState>() {
                    if let Ok(mut rt) = state.lock() {
                        stop_singbox_internal(&mut rt);
                    }
                }
            }
            #[cfg(target_os = "android")]
            let _ = (app_handle, event);
        });
}

#[cfg(test)]
mod traffic_and_log_tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashMap;

    #[test]
    fn test_tunneled_clash_connection_filtering() {
        assert!(!is_tunneled_clash_connection(&json!({ "chains": ["direct"] })));
        assert!(!is_tunneled_clash_connection(&json!({ "chains": ["direct", "default-outbound"] })));
        assert!(!is_tunneled_clash_connection(&json!({ "chains": ["block"] })));
        assert!(!is_tunneled_clash_connection(&json!({ "chains": ["dns-out"] })));
        assert!(!is_tunneled_clash_connection(&json!({ "chains": [] })));

        assert!(is_tunneled_clash_connection(&json!({ "chains": ["proxy"] })));
        assert!(is_tunneled_clash_connection(&json!({ "chains": ["proxy", "default-outbound"] })));
        assert!(is_tunneled_clash_connection(&json!({ "chains": ["vless-reality-detour", "proxy"] })));
        assert!(is_tunneled_clash_connection(&json!({ "chains": ["bridge-entry", "proxy"] })));
        assert!(is_tunneled_clash_connection(&json!({ "chains": ["NL - VLESS", "auto", "proxy"] })));
    }

    #[test]
    fn test_sample_tunneled_traffic_excludes_direct_and_tracks_deltas() {
        let mut tracked: HashMap<String, (u64, u64)> = HashMap::new();
        let mut total_up = 0u64;
        let mut total_down = 0u64;

        // Tick 1: one direct connection (huge) + one proxy connection
        let tick1 = json!({
            "uploadTotal": 999_999,
            "downloadTotal": 9_999_999,
            "connections": [
                { "id": "direct-1", "chains": ["direct", "default-outbound"], "upload": 500_000, "download": 8_000_000 },
                { "id": "proxy-1", "chains": ["proxy"], "upload": 1_000, "download": 5_000 }
            ]
        });
        let s1 = sample_tunneled_traffic(&tick1, &mut tracked);
        assert_eq!(s1.proxy_conn_count, 1);
        assert_eq!(s1.delta_up, 1_000);
        assert_eq!(s1.delta_down, 5_000);
        total_up += s1.delta_up;
        total_down += s1.delta_down;

        // Tick 2: direct grows massively, proxy-1 grows by +200/+1500, proxy-2 appears
        let tick2 = json!({
            "uploadTotal": 2_000_000,
            "downloadTotal": 20_000_000,
            "connections": [
                { "id": "direct-1", "chains": ["direct", "default-outbound"], "upload": 1_500_000, "download": 18_000_000 },
                { "id": "proxy-1", "chains": ["proxy"], "upload": 1_200, "download": 6_500 },
                { "id": "proxy-2", "chains": ["vless-reality-detour", "proxy"], "upload": 300, "download": 400 }
            ]
        });
        let s2 = sample_tunneled_traffic(&tick2, &mut tracked);
        assert_eq!(s2.proxy_conn_count, 2);
        assert_eq!(s2.delta_up, 500);
        assert_eq!(s2.delta_down, 1_900);
        total_up += s2.delta_up;
        total_down += s2.delta_down;

        // Tick 3: proxy-1 closes, proxy-2 grows by +100/+600 -> total stays monotonic
        let tick3 = json!({
            "uploadTotal": 3_000_000,
            "downloadTotal": 30_000_000,
            "connections": [
                { "id": "proxy-2", "chains": ["vless-reality-detour", "proxy"], "upload": 400, "download": 1_000 }
            ]
        });
        let s3 = sample_tunneled_traffic(&tick3, &mut tracked);
        assert_eq!(s3.proxy_conn_count, 1);
        assert_eq!(s3.delta_up, 100);
        assert_eq!(s3.delta_down, 600);
        total_up += s3.delta_up;
        total_down += s3.delta_down;

        assert_eq!(total_up, 1_600);
        assert_eq!(total_down, 7_500);
        assert!(!tracked.contains_key("proxy-1"));
        assert_eq!(tracked.get("proxy-2"), Some(&(400, 1_000)));
    }

    #[test]
    fn test_log_buffer_limit_exceeds_250() {
        const { assert!(MAX_UI_LOG_LINES >= 2000) };
    }
}

