use super::*;

pub(crate) const GITHUB_REPO_OWNER_NAME: &str = "lllPredatorlll/NeuroVeil-VPN";
pub(crate) const GITHUB_REPO_URL: &str = "https://github.com/lllPredatorlll/NeuroVeil-VPN";

pub(crate) fn active_local_tunnel_socks_port() -> Option<u16> {
    for port in [2081u16, 2082, 2083, 2084, 2080] {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        if TcpStream::connect_timeout(&addr, Duration::from_millis(180)).is_ok() {
            return Some(port);
        }
    }
    None
}

pub(crate) fn build_ureq_agent(socks_port: Option<u16>, connect_timeout_s: u64, read_timeout_s: u64) -> ureq::Agent {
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

pub(crate) fn fetch_url_text_with_tunnel(url: &str) -> Result<String, String> {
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
pub(crate) struct AppUpdateProgressEvent {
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

pub(crate) fn emit_update_progress(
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
pub(crate) fn stream_ureq_response_to_file<F>(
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
pub(crate) fn download_url_to_file_with_progress<F>(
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

pub(crate) fn parse_version_tuple(ver: &str) -> Vec<u64> {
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

pub(crate) fn is_version_newer(current: &str, latest: &str) -> bool {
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

pub(crate) fn parse_release_json(rel: &serde_json::Value, current_version: &str) -> Option<AppUpdateInfo> {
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

    // If no release asset attached on Windows, point to official release download path (matches validator & SHA-256 check)
    if download_url.is_none() && !cfg!(target_os = "android") && !latest_version.is_empty() {
        download_url = Some(format!(
            "{}/releases/download/v{}/NeuroVeil.exe",
            GITHUB_REPO_URL, latest_version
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
pub(crate) async fn check_app_update() -> Result<AppUpdateInfo, String> {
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
                                    "{}/releases/download/v{}/NeuroVeil.exe",
                                    GITHUB_REPO_URL, latest_version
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
pub(crate) async fn get_app_update_progress(app: AppHandle) -> Result<Option<AppUpdateProgressEvent>, String> {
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
pub(crate) async fn install_downloaded_android_update(app: AppHandle) -> Result<String, String> {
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
pub(crate) async fn cancel_app_update_download(app: AppHandle) -> Result<(), String> {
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

pub(crate) fn validate_official_update_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("Некорректный URL загрузки обновления.".to_string());
    }
    let parsed = url::Url::parse(trimmed)
        .map_err(|_| "Некорректный формат URL загрузки обновления.".to_string())?;
    if parsed.scheme() != "https" {
        return Err("Загрузка обновлений разрешена только по HTTPS.".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("URL загрузки обновления не должен содержать учётные данные.".to_string());
    }
    if let Some(port) = parsed.port() {
        if port != 443 {
            return Err("Загрузка обновлений допускается только по стандартному порту 443.".to_string());
        }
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
    Ok(parsed.as_str().to_string())
}

pub(crate) fn fetch_official_asset_sha256(download_url: &str, asset_name: &str) -> Option<String> {
    let mut candidate_apis: Vec<String> = Vec::with_capacity(2);
    // Extract exact release tag from /releases/download/<tag>/<asset> so pre-releases & tagged releases match strictly
    if let Some((_, after)) = download_url.split_once("/releases/download/") {
        if let Some((tag, _)) = after.split_once('/') {
            let clean_tag = tag.trim();
            if !clean_tag.is_empty()
                && clean_tag
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'+'))
            {
                candidate_apis.push(format!(
                    "https://api.github.com/repos/{}/releases/tags/{}",
                    GITHUB_REPO_OWNER_NAME, clean_tag
                ));
            }
        }
    }
    candidate_apis.push(format!(
        "https://api.github.com/repos/{}/releases/latest",
        GITHUB_REPO_OWNER_NAME
    ));

    let target_name = asset_name.trim().to_ascii_lowercase();
    for api_url in candidate_apis {
        let Ok(raw) = fetch_url_text_with_tunnel(&api_url) else {
            continue;
        };
        let Ok(rel) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        let Some(assets) = rel.get("assets").and_then(|v| v.as_array()) else {
            continue;
        };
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
            let exact_url_match = a_url.eq_ignore_ascii_case(download_url);
            let name_match = a_url.is_empty() && !target_name.is_empty() && a_name == target_name;
            if exact_url_match || name_match {
                if let Some(dig) = asset.get("digest").and_then(|v| v.as_str()) {
                    let hex = dig
                        .trim()
                        .strip_prefix("sha256:")
                        .unwrap_or(dig.trim())
                        .to_ascii_lowercase();
                    if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                        return Some(hex);
                    }
                }
            }
        }
    }
    None
}

#[cfg(not(target_os = "android"))]
pub(crate) fn compute_file_sha256_hex(path: &std::path::Path) -> Result<String, String> {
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
pub(crate) async fn download_and_install_update(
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
            let expected_sha256 = fetch_official_asset_sha256(&url_for_start, &name_for_start)
                .ok_or_else(|| {
                    "Не удалось получить официальную контрольную сумму SHA-256 релиза из GitHub API. Автоустановка APK заблокирована в целях безопасности.".to_string()
                })?;
            crate::android_vpn::start_background_update(
                &app_for_start,
                url_for_start,
                name_for_start,
                expected_total,
                ver_for_start,
                expected_sha256,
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

        // Stage updates inside protected app data directory, falling back to user-private
        // %LOCALAPPDATA%\NeuroVeil\updates when installed in read-only Program Files without elevation.
        let temp_dir = {
            let primary = get_app_data_dir().join("updates");
            let primary_ok = fs::create_dir_all(&primary).is_ok()
                && {
                    let probe = primary.join(format!(".write_probe_{}", Uuid::new_v4()));
                    let ok = fs::write(&probe, b"").is_ok();
                    let _ = fs::remove_file(&probe);
                    ok
                };
            if primary_ok {
                primary
            } else if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
                let fallback = std::path::PathBuf::from(local_app_data)
                    .join("NeuroVeil")
                    .join("updates");
                let _ = fs::create_dir_all(&fallback);
                fallback
            } else {
                primary
            }
        };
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

        let verified_sha256 = if let Some(expected_hex) = expected_sha256 {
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
            expected_hex
        } else {
            let _ = fs::remove_file(&temp_download_path);
            return Err(
                "Не удалось получить контрольную сумму SHA-256 релиза с GitHub API — установка отменена из соображений безопасности."
                    .to_string(),
            );
        };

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
                // stop VPN, then pass an inline Base64 -EncodedCommand (no .ps1 file on disk) that
                // re-verifies the exact expected SHA-256 inside the elevated process right before copying
                // to current_exe, closing both .ps1 and .tmp TOCTOU windows.
                if let Ok(mut rt) = state.lock() {
                    stop_singbox_internal(&mut rt);
                    save_persistent_state(&rt.persistent);
                }

                emit_update_progress(&app, "restarting", final_total, final_total, 0);
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;

                let pid = std::process::id();
                let src_escaped = temp_download_path.to_string_lossy().replace('\'', "''");
                let dst_escaped = current_exe.to_string_lossy().replace('\'', "''");
                let elevated_script = format!(
                    "$ErrorActionPreference='Stop'; \
                     try {{ Wait-Process -Id {pid} -Timeout 15 -ErrorAction SilentlyContinue }} catch {{}}; \
                     Start-Sleep -Milliseconds 400; \
                     $actual = (Get-FileHash -LiteralPath '{src}' -Algorithm SHA256).Hash.ToLowerInvariant(); \
                     if ($actual -ne '{sha}') {{ Remove-Item -LiteralPath '{src}' -Force -ErrorAction SilentlyContinue; throw 'SHA-256 verification failed in elevated updater' }}; \
                     Copy-Item -LiteralPath '{src}' -Destination '{dst}' -Force; \
                     Remove-Item -LiteralPath '{src}' -Force -ErrorAction SilentlyContinue; \
                     Start-Process -FilePath '{dst}'",
                    pid = pid,
                    src = src_escaped,
                    dst = dst_escaped,
                    sha = verified_sha256
                );
                let utf16le: Vec<u8> = elevated_script
                    .encode_utf16()
                    .flat_map(|u| u.to_le_bytes())
                    .collect();
                use base64::Engine;
                let encoded_cmd = base64::engine::general_purpose::STANDARD.encode(&utf16le);

                let mut elev = Command::new("powershell.exe");
                elev.args([
                    "-NoProfile",
                    "-WindowStyle",
                    "Hidden",
                    "-Command",
                    &format!(
                        "Start-Process -FilePath 'powershell.exe' -Verb RunAs -WindowStyle Hidden -ArgumentList @('-NoProfile', '-WindowStyle', 'Hidden', '-EncodedCommand', '{}')",
                        encoded_cmd
                    ),
                ]);
                #[cfg(target_os = "windows")]
                elev.creation_flags(CREATE_NO_WINDOW);
                let status = elev.status().map_err(|se| {
                    let _ = fs::remove_file(&temp_download_path);
                    format!("Не удалось запросить права администратора для обновления: {}", se)
                })?;
                if !status.success() {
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
pub(crate) fn open_external_url(app: AppHandle, url: String) -> Result<(), String> {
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
pub(crate) async fn request_add_android_tile(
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
pub(crate) async fn is_battery_optimization_ignored(app: AppHandle) -> Result<bool, String> {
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
pub(crate) async fn request_battery_optimization_exemption(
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

