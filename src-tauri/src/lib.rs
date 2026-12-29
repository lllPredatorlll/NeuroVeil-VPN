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
mod backup;
mod desktop_window;
mod diagnostics;
mod profiles;
mod vps_commands;
mod premium;
mod state_crypto;
mod updater;

use premium::*;
use state_crypto::*;
use desktop_window::*;
use profiles::*;
use updater::*;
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
    pending_qr_gen: u64,
    pending_qr_window_gen: u64,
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
    rt.pending_qr_gen = rt.pending_qr_gen.wrapping_add(1);
    rt.pending_qr_profile = Some(profile);
    Ok(())
}

#[tauri::command]
fn take_pending_qr_profile(
    state: State<'_, SharedState>,
) -> Result<Option<VpnProfile>, String> {
    let rt = state.lock().map_err(|_| "Lock error".to_string())?;
    // Non-destructive read so React StrictMode double-mount or concurrent `profiles` hydration
    // never drops the pending VPS QR profile before `loadQrForProfile` completes.
    // Cleared when `popup_qr` closes or overwritten on the next `set_pending_qr_profile`.
    Ok(rt.pending_qr_profile.clone())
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

// State persistence & Windows DPAPI secret encryption live in state_crypto.rs.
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
    models::normalize_routing_preset(&mut preset);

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
            rt.persistent.routing.proxy_processes = models::normalize_process_list(&preset.proxy_processes);
            rt.persistent.routing.direct_processes = models::normalize_process_list(&preset.direct_processes);
            if let Some(ref v) = preset.proxy_domains {
                rt.persistent.routing.proxy_domains = models::normalize_domain_list(v);
            }
            if let Some(ref v) = preset.direct_domains {
                rt.persistent.routing.direct_domains = models::normalize_domain_list(v);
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

// GitHub release updater, SHA-256 verification & Android update bridge live in updater.rs.
// System settings, redacted backup export/import & factory reset live in backup.rs.

// Speedtest engine & passive telemetry analytics live in diagnostics.rs.
// NeuroVeil Premium subscriptions, PoW trial & Lava payments live in premium.rs.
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
            pending_qr_gen: 0,
            pending_qr_window_gen: 0,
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
                if matches!(event, tauri::WindowEvent::Destroyed) {
                    clear_popup_reveal_state(window.label());
                    if window.label() == "popup_qr" {
                        if let Ok(mut rt) = window.app_handle().state::<SharedState>().lock() {
                            if rt.pending_qr_gen == rt.pending_qr_window_gen {
                                rt.pending_qr_profile = None;
                            }
                        }
                    }
                }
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
            disconnect_vpn,
            profiles::add_or_update_profile,
            profiles::import_profile_uri,
            profiles::parse_profile_text,
            profiles::verify_profile_key,
            profiles::delete_profile,
            profiles::ping_profile,
            save_routing_config,
            set_network_mode,
            clear_core_logs,
            export_core_logs_to_file,
            pick_exe_file,
            pick_folder,
            profiles::scan_qr_code_and_import,
            profiles::pick_config_file_and_import,
            get_running_processes,
            vps_commands::test_vps_ssh,
            vps_commands::deploy_vps_server,
            vps_commands::clean_vps_server,
            vps_commands::create_device_keys,
            profiles::export_profile_json,
            profiles::export_multi_profile_json,
            profiles::export_multi_profile_zip,
            profiles::export_awg_conf,
            profiles::export_awg_conf_file,
            profiles::export_enigma_keybook,
            profiles::pick_and_import_enigma_keybook,
            profiles::probe_awg_ports,
            vps_commands::get_vps_admin_state,
            vps_commands::poll_vps_live_traffic_cmd,
            vps_commands::stop_vps_live_traffic_cmd,
            vps_commands::manage_vps_container_cmd,
            vps_commands::exec_vps_console_cmd,
            vps_commands::open_vps_system_terminal_cmd,
            vps_commands::toggle_vps_antisleep_cmd,
            vps_commands::toggle_vps_ufw_cmd,
            vps_commands::get_vps_traffic_filter_cmd,
            vps_commands::apply_vps_traffic_filter_cmd,
            vps_commands::check_vps_traffic_filter_target_cmd,
            vps_commands::toggle_vps_qemu_agent_cmd,
            vps_commands::reset_vps_host_key_cmd,
            vps_commands::generate_ssh_keypair_cmd,
            vps_commands::inspect_ssh_private_key_cmd,
            vps_commands::install_vps_ssh_key_cmd,
            vps_commands::toggle_vps_ssh_password_auth_cmd,
            vps_commands::remove_vps_ssh_key_cmd,
            vps_commands::delete_vps_device_cmd,
            vps_commands::delete_vps_multi_group_cmd,
            vps_commands::replace_vps_ip_cmd,
            desktop_window::app_start_dragging,
            desktop_window::app_minimize,
            desktop_window::app_toggle_maximize,
            desktop_window::app_close,
            desktop_window::open_popup_window,
            desktop_window::set_vps_admin_window_mode,
            desktop_window::emit_window_event,
            desktop_window::set_window_scale,
            desktop_window::set_window_bg_color,
            desktop_window::show_popup_window_ready,
            desktop_window::set_sidebar_expanded,
            backup::save_system_settings,
            backup::export_backup_file,
            backup::import_backup_file,
            backup::factory_reset_app,
            backup::export_routing_preset_uri,
            backup::export_routing_preset_file,
            backup::import_routing_preset_text,
            backup::import_routing_preset_file,
            save_routing_preset,
            delete_routing_preset,
            apply_routing_preset,
            apply_routing_on_the_fly,
            updater::check_app_update,
            updater::download_and_install_update,
            updater::get_app_update_progress,
            updater::install_downloaded_android_update,
            updater::cancel_app_update_download,
            updater::open_external_url,
            updater::request_add_android_tile,
            updater::is_battery_optimization_ignored,
            updater::request_battery_optimization_exemption,
            diagnostics::run_connection_speed_test,
            diagnostics::cancel_connection_speed_test,
            diagnostics::get_telemetry_report,
            diagnostics::set_passive_telemetry_enabled,
            diagnostics::clear_telemetry_history,
            diagnostics::export_telemetry_file,
            diagnostics::build_support_diagnostics_report,
            premium::premium_get_state,
            premium::premium_fetch_plans,
            premium::premium_fetch_catalog,
            premium::premium_get_subscription_qr_uri,
            premium::premium_create_payment,
            premium::premium_get_pending_order,
            premium::premium_set_pending_order,
            premium::premium_check_payment,
            premium::premium_check_trial_status,
            premium::premium_activate_trial,
            premium::premium_activate,
            premium::premium_sync,
            premium::premium_logout,
            premium::premium_ping_servers,
            premium::premium_connect,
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
