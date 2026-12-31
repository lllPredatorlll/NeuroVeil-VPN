//! Tauri command wrappers for VPS deployment, VPS Admin, SSH keys & traffic filter.

use super::*;

/// Hydrate an empty `ssh_private_key` from the DPAPI-protected key held in `SharedState`
/// when the UI indicates `has_saved_ssh_key == true` for the same VPS host.
fn resolve_vps_creds_with_saved(
    creds: &VpsCredentials,
    state: &State<'_, SharedState>,
) -> VpsCredentials {
    let mut resolved = creds.clone();
    if resolved.ssh_private_key.trim().is_empty() && resolved.has_saved_ssh_key {
        if let Ok(rt) = state.lock() {
            if let Some(ref saved) = rt.persistent.saved_vps {
                let saved_key = saved.ssh_private_key.trim();
                let same_host = saved.host.trim().is_empty()
                    || resolved.host.trim().is_empty()
                    || saved.host.trim().eq_ignore_ascii_case(resolved.host.trim());
                if !saved_key.is_empty() && same_host {
                    resolved.ssh_private_key = saved_key.to_string();
                }
            }
        }
    }
    resolved
}

#[tauri::command]
pub(crate) async fn test_vps_ssh(
    app: AppHandle,
    creds: VpsCredentials,
    state: State<'_, SharedState>,
) -> Result<String, String> {
    use tauri::Emitter;
    let creds = resolve_vps_creds_with_saved(&creds, &state);
    {
        if let Ok(mut rt) = state.lock() {
            let mut saved = creds.clone();
            saved.password = String::new(); // Don't persist raw password to disk
            saved.ssh_key_passphrase = String::new();
            saved.has_saved_ssh_key = !saved.ssh_private_key.trim().is_empty();
            rt.persistent.saved_vps = Some(saved);
            save_persistent_state(&rt.persistent);
        }
    }
    let _ = app.emit("state-updated", ());
    ssh_deployer::test_ssh_connection(&app, &creds).await
}

#[tauri::command]
pub(crate) async fn deploy_vps_server(
    app: AppHandle,
    creds: VpsCredentials,
    state: State<'_, SharedState>,
) -> Result<DeployResult, String> {
    use tauri::Emitter;
    let creds = resolve_vps_creds_with_saved(&creds, &state);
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
        saved.has_saved_ssh_key = !saved.ssh_private_key.trim().is_empty();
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
pub(crate) async fn clean_vps_server(
    app: AppHandle,
    creds: VpsCredentials,
    state: State<'_, SharedState>,
) -> Result<String, String> {
    let creds = resolve_vps_creds_with_saved(&creds, &state);
    ssh_deployer::clean_vps(&app, &creds).await
}

pub(crate) fn has_vps_ssh_auth(creds: &VpsCredentials) -> bool {
    if creds.ssh_auth_mode.trim().eq_ignore_ascii_case("key") {
        !creds.ssh_private_key.trim().is_empty()
    } else {
        !creds.password.trim().is_empty() || !creds.ssh_private_key.trim().is_empty()
    }
}

#[tauri::command]
pub(crate) async fn create_device_keys(
    app: AppHandle,
    creds: VpsCredentials,
    device_name: String,
    protocols: Vec<String>,
    container_id: Option<String>,
    state: State<'_, SharedState>,
) -> Result<ssh_deployer::CreateDeviceKeysResult, String> {
    let creds = resolve_vps_creds_with_saved(&creds, &state);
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

pub(crate) fn sync_server_profiles_with_state(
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
pub(crate) async fn get_vps_admin_state(
    app: AppHandle,
    creds: VpsCredentials,
    state: State<'_, SharedState>,
) -> Result<VpsAdminState, String> {
    let creds = resolve_vps_creds_with_saved(&creds, &state);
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
pub(crate) async fn poll_vps_live_traffic_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    targets: Vec<VpsLiveProfileTarget>,
    state: State<'_, SharedState>,
) -> Result<Vec<VpsLiveProfileStat>, String> {
    let creds = resolve_vps_creds_with_saved(&creds, &state);
    if creds.host.trim().is_empty() || !has_vps_ssh_auth(&creds) {
        return Err("Недостаточно данных SSH для Live-опроса".to_string());
    }
    ssh_deployer::poll_vps_live_traffic(&app, &creds, &targets).await
}

#[tauri::command]
pub(crate) async fn stop_vps_live_traffic_cmd() -> Result<(), String> {
    ssh_deployer::stop_vps_live_traffic().await;
    Ok(())
}

#[tauri::command]
pub(crate) async fn manage_vps_container_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    container_id: String,
    action: String,
    state: State<'_, SharedState>,
) -> Result<String, String> {
    let creds = resolve_vps_creds_with_saved(&creds, &state);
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
pub(crate) async fn exec_vps_console_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    command: String,
    cwd: Option<String>,
    state: State<'_, SharedState>,
) -> Result<VpsConsoleExecResult, String> {
    let creds = resolve_vps_creds_with_saved(&creds, &state);
    if creds.host.trim().is_empty() || !has_vps_ssh_auth(&creds) {
        return Err("Введите IP-адрес сервера и пароль или SSH-ключ".to_string());
    }
    ssh_deployer::exec_vps_console_command(&app, &creds, &command, cwd.as_deref()).await
}

#[tauri::command]
pub(crate) async fn open_vps_system_terminal_cmd(
    creds: VpsCredentials,
    state: State<'_, SharedState>,
) -> Result<String, String> {
    let creds = resolve_vps_creds_with_saved(&creds, &state);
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
pub(crate) async fn toggle_vps_antisleep_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    enable: bool,
    state: State<'_, SharedState>,
) -> Result<bool, String> {
    let creds = resolve_vps_creds_with_saved(&creds, &state);
    if creds.host.trim().is_empty() || !has_vps_ssh_auth(&creds) {
        return Err("Введите IP-адрес сервера и пароль или SSH-ключ".to_string());
    }
    ssh_deployer::set_vps_antisleep(&app, &creds, enable).await
}

#[tauri::command]
pub(crate) async fn toggle_vps_ufw_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    enable: bool,
    state: State<'_, SharedState>,
) -> Result<bool, String> {
    let creds = resolve_vps_creds_with_saved(&creds, &state);
    if creds.host.trim().is_empty() || !has_vps_ssh_auth(&creds) {
        return Err("Введите IP-адрес сервера и пароль или SSH-ключ".to_string());
    }
    ssh_deployer::set_vps_ufw(&app, &creds, enable).await
}

#[tauri::command]
pub(crate) async fn get_vps_traffic_filter_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    state: State<'_, SharedState>,
) -> Result<VpsTrafficFilterStatus, String> {
    let creds = resolve_vps_creds_with_saved(&creds, &state);
    if creds.host.trim().is_empty() || !has_vps_ssh_auth(&creds) {
        return Err("Введите IP-адрес сервера и пароль или SSH-ключ".to_string());
    }
    ssh_deployer::fetch_vps_traffic_filter_status(&app, &creds).await
}

#[tauri::command]
pub(crate) async fn apply_vps_traffic_filter_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    config: VpsTrafficFilterConfig,
    force_zone_update: Option<bool>,
    state: State<'_, SharedState>,
) -> Result<VpsTrafficFilterStatus, String> {
    let creds = resolve_vps_creds_with_saved(&creds, &state);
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
pub(crate) async fn check_vps_traffic_filter_target_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    target: String,
    state: State<'_, SharedState>,
) -> Result<VpsTrafficFilterCheckResult, String> {
    let creds = resolve_vps_creds_with_saved(&creds, &state);
    if creds.host.trim().is_empty() || !has_vps_ssh_auth(&creds) {
        return Err("Введите IP-адрес сервера и пароль или SSH-ключ".to_string());
    }
    ssh_deployer::check_vps_traffic_filter_target(&app, &creds, &target).await
}

#[tauri::command]
pub(crate) async fn toggle_vps_qemu_agent_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    disable: bool,
    state: State<'_, SharedState>,
) -> Result<bool, String> {
    let creds = resolve_vps_creds_with_saved(&creds, &state);
    if creds.host.trim().is_empty() || !has_vps_ssh_auth(&creds) {
        return Err("Введите IP-адрес сервера и пароль или SSH-ключ".to_string());
    }
    ssh_deployer::set_vps_qemu_agent(&app, &creds, disable).await
}

#[tauri::command]
pub(crate) fn reset_vps_host_key_cmd(host: String, port: u16) -> Result<bool, String> {
    ssh_deployer::reset_vps_host_key(&host, port)
}

#[tauri::command]
pub(crate) fn generate_ssh_keypair_cmd(
    comment: Option<String>,
    passphrase: Option<String>,
) -> Result<models::GeneratedSshKeyPair, String> {
    ssh_deployer::generate_ssh_keypair(comment.as_deref(), passphrase.as_deref())
}

#[tauri::command]
pub(crate) fn inspect_ssh_private_key_cmd(
    private_key: String,
    passphrase: Option<String>,
) -> Result<models::GeneratedSshKeyPair, String> {
    ssh_deployer::inspect_ssh_private_key(&private_key, passphrase.as_deref())
}

#[tauri::command]
pub(crate) async fn install_vps_ssh_key_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    public_key: Option<String>,
    verify_private_key: Option<String>,
    verify_passphrase: Option<String>,
    disable_password_auth: bool,
    state: State<'_, SharedState>,
) -> Result<String, String> {
    let creds = resolve_vps_creds_with_saved(&creds, &state);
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
                saved.has_saved_ssh_key = true;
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
pub(crate) async fn toggle_vps_ssh_password_auth_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    allow_password: bool,
    state: State<'_, SharedState>,
) -> Result<bool, String> {
    let creds = resolve_vps_creds_with_saved(&creds, &state);
    if creds.host.trim().is_empty() || !has_vps_ssh_auth(&creds) {
        return Err("Введите IP-адрес сервера и пароль или SSH-ключ".to_string());
    }
    ssh_deployer::set_vps_ssh_password_auth(&app, &creds, allow_password).await
}

#[tauri::command]
pub(crate) async fn remove_vps_ssh_key_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    public_key: String,
    state: State<'_, SharedState>,
) -> Result<String, String> {
    let creds = resolve_vps_creds_with_saved(&creds, &state);
    if creds.host.trim().is_empty() || !has_vps_ssh_auth(&creds) {
        return Err("Введите IP-адрес сервера и пароль или SSH-ключ".to_string());
    }
    ssh_deployer::remove_vps_ssh_key(&app, &creds, &public_key).await
}

#[tauri::command]
pub(crate) async fn delete_vps_device_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    profile: VpnProfile,
    state: State<'_, SharedState>,
) -> Result<Vec<VpnProfile>, String> {
    let creds = resolve_vps_creds_with_saved(&creds, &state);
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
pub(crate) async fn delete_vps_multi_group_cmd(
    app: AppHandle,
    creds: VpsCredentials,
    profiles: Vec<VpnProfile>,
    group_id: Option<String>,
    group_name: String,
    state: State<'_, SharedState>,
) -> Result<Vec<VpnProfile>, String> {
    let creds = resolve_vps_creds_with_saved(&creds, &state);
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
pub(crate) async fn replace_vps_ip_cmd(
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
