//! High-level WinpkFilter manager backed by NeuroVeil's built-in Rust engine
//! (`winpkfilter_drv` + `winpkfilter_proc` + `winpkfilter_engine`).
//! Zero external `ProxiFyre.exe` / `.NET` dependencies — only requires the signed
//! `WinpkFilter` kernel driver (`ndisrd.sys`).

use serde::{Deserialize, Serialize};
#[cfg(target_os = "windows")]
use std::path::Path;
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
#[cfg(target_os = "windows")]
use std::process::Command;

use crate::models::RoutingConfig;
use crate::winpkfilter_engine::{start_native_engine, NativeEngineHandle};

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WinpkFilterDownloadProgress {
    pub phase: String,
    pub version: String,
    pub file_name: String,
    pub downloaded: u64,
    pub total: u64,
    pub percent: u8,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WinpkFilterInstallResult {
    pub version: String,
    pub file_name: String,
    pub file_path: String,
    pub sha256_verified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WinpkFilterStatus {
    pub driver_installed: bool,
    pub driver_running: bool,
    pub driver_path: String,
    pub driver_version: String,
    pub engine_mode: String,
    pub ready: bool,
    pub message: String,
}

pub struct WinpkFilterHandle {
    engine: Option<NativeEngineHandle>,
    pub app_count: usize,
    pub domain_count: usize,
    pub ip_count: usize,
    pub adapter_count: usize,
    pub relay_port: u16,
    pub driver_version: u32,
    pub proxy_all: bool,
}

impl WinpkFilterHandle {
    pub fn is_running(&self) -> bool {
        self.engine
            .as_ref()
            .map(|e| e.is_running())
            .unwrap_or(false)
    }

    pub fn stop(mut self) {
        if let Some(e) = self.engine.take() {
            e.stop();
        }
    }
}

fn check_ndisrd_driver() -> (bool, bool, String, String) {
    #[cfg(not(target_os = "windows"))]
    {
        return (false, false, String::new(), String::new());
    }

    #[cfg(target_os = "windows")]
    {
        let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
        let driver_file = Path::new(&sys_root)
            .join("System32")
            .join("drivers")
            .join("ndisrd.sys");
        let file_exists = driver_file.is_file();
        let driver_path = if file_exists {
            driver_file.to_string_lossy().to_string()
        } else {
            String::new()
        };

        let mut scm_installed = false;
        let mut scm_running = false;
        if let Ok(output) = Command::new("sc")
            .args(["query", "ndisrd"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            if output.status.success() {
                scm_installed = true;
                let text = String::from_utf8_lossy(&output.stdout).to_ascii_uppercase();
                if text.contains("RUNNING") || text.contains(": 4 ") {
                    scm_running = true;
                }
            }
        }

        // Try direct read-only probe of \\.\NDISRD to verify exact version if accessible
        let mut version_str = String::new();
        let mut device_ok = false;
        if let Ok(drv) = crate::winpkfilter_drv::NdisDriver::open() {
            device_ok = true;
            if let Ok(ver) = drv.get_version() {
                version_str = format!("0x{:08X}", ver);
            }
        }

        let installed = file_exists || scm_installed || device_ok;
        let running = scm_running || device_ok;
        (installed, running, driver_path, version_str)
    }
}

pub fn check_winpkfilter_status() -> WinpkFilterStatus {
    let (driver_installed, driver_running, driver_path, driver_version) = check_ndisrd_driver();

    let ready = driver_installed;
    let message = match (driver_installed, driver_running, !driver_version.is_empty()) {
        (true, true, true) => format!(
            "Драйвер WinpkFilter (ndisrd.sys) активен (версия {}), встроенный движок Rust готов к работе.",
            driver_version
        ),
        (true, true, false) => {
            "Драйвер WinpkFilter (ndisrd.sys) активен. Встроенный движок Rust готов к перехвату выбранных приложений.".to_string()
        }
        (true, false, _) => {
            "Драйвер WinpkFilter (ndisrd.sys) установлен. При подключении NeuroVeil запустит встроенный движок Rust (нужны права администратора).".to_string()
        }
        (false, _, _) => {
            "Драйвер WinpkFilter (ndisrd.sys) не найден. Установите Windows Packet Filter (NT Kernel).".to_string()
        }
    };

    WinpkFilterStatus {
        driver_installed,
        driver_running,
        driver_path,
        driver_version,
        engine_mode: "builtin-rust".to_string(),
        ready,
        message,
    }
}

pub fn start_winpkfilter(
    routing: &RoutingConfig,
    socks_port: u16,
    tcp_only: bool,
    exclude_server_ips: &[std::net::Ipv4Addr],
) -> Result<WinpkFilterHandle, String> {
    #[cfg(target_os = "windows")]
    {
        // Ensure ndisrd service is started if SCM allows it
        let _ = Command::new("sc")
            .args(["start", "ndisrd"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }

    let proxy_all = !routing.split_tunneling || routing.default_outbound == "proxy";

    let engine = start_native_engine(
        &routing.proxy_processes,
        &routing.proxy_domains,
        &routing.proxy_ips,
        &routing.direct_processes,
        &routing.direct_domains,
        &routing.direct_ips,
        socks_port,
        routing.bypass_lan,
        routing.block_ipv6,
        tcp_only,
        proxy_all,
        exclude_server_ips,
    )?;

    let app_count = engine.app_rule_count;
    let domain_count = engine.domain_rule_count;
    let ip_count = engine.ip_rule_count;
    let adapter_count = engine.adapter_count;
    let relay_port = engine.relay_port;
    let driver_version = engine.driver_version;
    let proxy_all = engine.proxy_all;

    Ok(WinpkFilterHandle {
        engine: Some(engine),
        app_count,
        domain_count,
        ip_count,
        adapter_count,
        relay_port,
        driver_version,
        proxy_all,
    })
}

fn build_http_agent(socks_port: Option<u16>) -> ureq::Agent {
    let mut builder = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(10))
        .timeout_read(std::time::Duration::from_secs(30));
    if let Some(port) = socks_port.filter(|&p| p > 0) {
        if let Ok(proxy) = ureq::Proxy::new(format!("socks5://127.0.0.1:{}", port)) {
            builder = builder.proxy(proxy);
        }
    }
    builder.build()
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0F) as usize] as char);
    }
    s
}

/// Fetches the latest official Windows Packet Filter (WinpkFilter) MSI from
/// `wiresock/ndisapi` GitHub releases in the background, verifies MSI header & optional SHA-256,
/// and launches the standard Windows installer (`msiexec.exe /i`).
pub fn download_and_launch_winpkfilter_installer<F>(
    fallback_socks_port: Option<u16>,
    on_progress: F,
) -> Result<WinpkFilterInstallResult, String>
where
    F: Fn(WinpkFilterDownloadProgress),
{
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (fallback_socks_port, on_progress);
        return Err("Установка WinpkFilter поддерживается только на Windows.".to_string());
    }

    #[cfg(target_os = "windows")]
    {
        use std::io::{Read, Write};

        on_progress(WinpkFilterDownloadProgress {
            phase: "checking".to_string(),
            version: String::new(),
            file_name: String::new(),
            downloaded: 0,
            total: 0,
            percent: 0,
            message: "Поиск последнего релиза WinpkFilter на GitHub…".to_string(),
        });

        let api_url = "https://api.github.com/repos/wiresock/ndisapi/releases/latest";
        let mut agent = build_http_agent(None);
        let api_resp = match agent
            .get(api_url)
            .set("User-Agent", "NeuroVeil-VPN")
            .set("Accept", "application/vnd.github+json")
            .call()
        {
            Ok(r) => r,
            Err(direct_err) => {
                if fallback_socks_port.filter(|&p| p > 0).is_some() {
                    agent = build_http_agent(fallback_socks_port);
                    agent
                        .get(api_url)
                        .set("User-Agent", "NeuroVeil-VPN")
                        .set("Accept", "application/vnd.github+json")
                        .call()
                        .map_err(|proxy_err| {
                            format!(
                                "Не удалось получить релиз WinpkFilter с GitHub (напрямую: {}; через прокси: {}).",
                                direct_err, proxy_err
                            )
                        })?
                } else {
                    return Err(format!(
                        "Не удалось получить релиз WinpkFilter с GitHub: {}",
                        direct_err
                    ));
                }
            }
        };

        let release: serde_json::Value = api_resp
            .into_json()
            .map_err(|e| format!("Некорректный ответ GitHub API: {}", e))?;

        let version = release["tag_name"]
            .as_str()
            .unwrap_or("latest")
            .to_string();

        let arch_suffix = if cfg!(target_arch = "aarch64") {
            ".arm64.msi"
        } else if cfg!(target_arch = "x86") {
            ".x86.msi"
        } else {
            ".x64.msi"
        };

        let asset = release["assets"]
            .as_array()
            .and_then(|arr| {
                arr.iter().find(|a| {
                    a["name"]
                        .as_str()
                        .map(|n| n.to_ascii_lowercase().ends_with(arch_suffix))
                        .unwrap_or(false)
                })
            })
            .ok_or_else(|| {
                format!(
                    "В релизе {} не найден MSI-установщик для архитектуры ({}).",
                    version, arch_suffix
                )
            })?;

        let file_name = asset["name"]
            .as_str()
            .ok_or_else(|| "Отсутствует имя файла релиза WinpkFilter.".to_string())?
            .to_string();
        let download_url = asset["browser_download_url"]
            .as_str()
            .ok_or_else(|| "Отсутствует ссылка на загрузку WinpkFilter.".to_string())?
            .to_string();

        if !download_url.starts_with("https://github.com/wiresock/ndisapi/releases/download/") {
            return Err("Небезопасный URL релиза WinpkFilter отклонён.".to_string());
        }

        let expected_size = asset["size"].as_u64().unwrap_or(0);
        let expected_sha256 = asset["digest"]
            .as_str()
            .and_then(|d| d.strip_prefix("sha256:"))
            .map(|h| h.trim().to_ascii_lowercase())
            .filter(|h| h.len() == 64);

        let safe_name = Path::new(&file_name)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Windows.Packet.Filter.x64.msi");
        let unique_id = uuid::Uuid::new_v4().simple().to_string();
        let dest_path = std::env::temp_dir().join(format!("nv_wpf_{}_{}", &unique_id[..12], safe_name));
        let tmp_path = std::env::temp_dir().join(format!("nv_wpf_{}.part", unique_id));

        on_progress(WinpkFilterDownloadProgress {
            phase: "downloading".to_string(),
            version: version.clone(),
            file_name: file_name.clone(),
            downloaded: 0,
            total: expected_size,
            percent: 0,
            message: format!("Скачивание {} ({})…", file_name, version),
        });

        let dl_resp = agent
            .get(&download_url)
            .set("User-Agent", "NeuroVeil-VPN")
            .call()
            .map_err(|e| format!("Ошибка загрузки {}: {}", file_name, e))?;

        let total = dl_resp
            .header("Content-Length")
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|&n| n > 0)
            .unwrap_or(expected_size);

        let mut reader = dl_resp.into_reader();
        let mut out_file = std::fs::File::create(&tmp_path)
            .map_err(|e| format!("Не удалось создать временный файл {}: {}", tmp_path.display(), e))?;
        let mut hasher = ring::digest::Context::new(&ring::digest::SHA256);
        let mut buf = [0u8; 32 * 1024];
        let mut downloaded: u64 = 0;
        let mut last_pct: u8 = 0;
        let mut magic = [0u8; 8];
        let mut magic_len: usize = 0;

        loop {
            let n = reader.read(&mut buf).map_err(|e| {
                let _ = std::fs::remove_file(&tmp_path);
                format!("Ошибка чтения загрузки {}: {}", file_name, e)
            })?;
            if n == 0 {
                break;
            }
            if magic_len < 8 {
                let take = (8 - magic_len).min(n);
                magic[magic_len..magic_len + take].copy_from_slice(&buf[..take]);
                magic_len += take;
            }
            out_file.write_all(&buf[..n]).map_err(|e| {
                let _ = std::fs::remove_file(&tmp_path);
                format!("Ошибка записи {}: {}", file_name, e)
            })?;
            hasher.update(&buf[..n]);
            downloaded += n as u64;

            let pct = downloaded
                .saturating_mul(100)
                .checked_div(total)
                .unwrap_or(0)
                .min(100) as u8;
            if pct >= last_pct.saturating_add(5) || (total > 0 && downloaded >= total) {
                last_pct = pct;
                on_progress(WinpkFilterDownloadProgress {
                    phase: "downloading".to_string(),
                    version: version.clone(),
                    file_name: file_name.clone(),
                    downloaded,
                    total,
                    percent: pct,
                    message: format!("Скачивание {} — {}%", file_name, pct),
                });
            }
        }
        let _ = out_file.flush();
        drop(out_file);

        on_progress(WinpkFilterDownloadProgress {
            phase: "verifying".to_string(),
            version: version.clone(),
            file_name: file_name.clone(),
            downloaded,
            total: total.max(downloaded),
            percent: 100,
            message: "Проверка целостности установщика…".to_string(),
        });

        // Validate MSI OLE compound header and minimum size
        const MSI_MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
        if downloaded < 100_000 || magic_len < 8 || magic != MSI_MAGIC {
            let _ = std::fs::remove_file(&tmp_path);
            return Err("Скачанный файл не является корректным MSI-установщиком WinpkFilter.".to_string());
        }

        let mut sha256_verified = false;
        if let Some(expected_hex) = expected_sha256 {
            let actual_hex = hex_lower(hasher.finish().as_ref());
            if actual_hex != expected_hex {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(format!(
                    "Контрольная сумма SHA-256 не совпала (ожидалась {}, получена {}).",
                    expected_hex, actual_hex
                ));
            }
            sha256_verified = true;
        } else {
            // Fallback integrity check: verify valid Windows Authenticode signature AND NT Kernel publisher
            let sig_out = Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    "$s = Get-AuthenticodeSignature -LiteralPath $env:NV_WPF_MSI; if ($s.Status -eq 'Valid' -and $s.SignerCertificate.Subject -match 'NT Kernel') { 'OK' }",
                ])
                .env("NV_WPF_MSI", &tmp_path)
                .creation_flags(CREATE_NO_WINDOW)
                .output();
            let sig_valid = sig_out
                .map(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "OK")
                .unwrap_or(false);
            if !sig_valid {
                let _ = std::fs::remove_file(&tmp_path);
                return Err("Не удалось подтвердить целостность установщика WinpkFilter (отсутствует SHA-256 и цифровая подпись Authenticode не прошла проверку).".to_string());
            }
        }

        if dest_path.exists() {
            let _ = std::fs::remove_file(&dest_path);
        }
        std::fs::rename(&tmp_path, &dest_path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp_path);
            format!("Не удалось сохранить установщик {}: {}", dest_path.display(), e)
        })?;

        on_progress(WinpkFilterDownloadProgress {
            phase: "launching".to_string(),
            version: version.clone(),
            file_name: file_name.clone(),
            downloaded,
            total: total.max(downloaded),
            percent: 100,
            message: format!("Запуск установщика {}…", file_name),
        });

        // Launch standard Windows MSI installer UI (handles UAC and user confirmation cleanly)
        Command::new("msiexec.exe")
            .args(["/i", &dest_path.to_string_lossy()])
            .spawn()
            .map_err(|e| {
                format!(
                    "Установщик скачан ({}), но не удалось запустить msiexec.exe: {}",
                    dest_path.display(),
                    e
                )
            })?;

        let done_msg = if sha256_verified {
            format!("Установщик {} ({}) запущен (SHA-256 проверен). После установки нажмите «Проверить».", file_name, version)
        } else {
            format!("Установщик {} ({}) запущен. После установки нажмите «Проверить».", file_name, version)
        };
        on_progress(WinpkFilterDownloadProgress {
            phase: "done".to_string(),
            version: version.clone(),
            file_name: file_name.clone(),
            downloaded,
            total: total.max(downloaded),
            percent: 100,
            message: done_msg,
        });

        Ok(WinpkFilterInstallResult {
            version,
            file_name,
            file_path: dest_path.to_string_lossy().to_string(),
            sha256_verified,
        })
    }
}
