//! System settings persistence, redacted backup export/import, and factory reset commands.

use super::*;

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) fn save_system_settings(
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
pub(crate) async fn export_backup_file(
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
pub(crate) async fn import_backup_file(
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

        const MAX_BACKUP_BYTES: u64 = 10 * 1024 * 1024;
        let meta = fs::metadata(&path_str)
            .map_err(|e| format!("Не удалось прочитать файл резервной копии: {}", e))?;
        if meta.len() > MAX_BACKUP_BYTES {
            return Err("Файл резервной копии слишком большой (максимум 10 МБ).".to_string());
        }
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
    ui_safe_state.saved_vps = ui_safe_state.saved_vps.as_ref().map(|v| v.redacted_for_ui());
    Ok(Some(serde_json::json!({
        "path": path_str,
        "state": ui_safe_state,
        "ui_prefs": ui_prefs_val
    })))
}

#[tauri::command]
pub(crate) async fn factory_reset_app(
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

fn sanitize_preset_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim()
        .replace(' ', "_");
    if cleaned.is_empty() {
        "preset".to_string()
    } else {
        cleaned.chars().take(48).collect()
    }
}

const MAX_PRESET_BYTES: usize = 1024 * 1024;

fn parse_preset_payload_text(raw: &str) -> Result<RoutingPreset, String> {
    use base64::Engine as _;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Пустые данные пресета".to_string());
    }
    if trimmed.len() > MAX_PRESET_BYTES {
        return Err("Размер пресета превышает лимит (1 МБ).".to_string());
    }
    let json_text = if trimmed.as_bytes().len() >= 11
        && trimmed.as_bytes()[..11].eq_ignore_ascii_case(b"nvpreset://")
    {
        let encoded = &trimmed[11..];
        let payload = encoded
            .split(['#', '?'])
            .next()
            .unwrap_or("")
            .trim();
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(payload)
            .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(payload))
            .or_else(|_| base64::engine::general_purpose::STANDARD.decode(payload))
            .map_err(|_| "Некорректная ссылка nvpreset:// (ошибка base64)".to_string())?;
        if bytes.len() > MAX_PRESET_BYTES {
            return Err("Распакованный пресет превышает лимит (1 МБ).".to_string());
        }
        String::from_utf8(bytes)
            .map_err(|_| "Некорректная кодировка UTF-8 в ссылке nvpreset://".to_string())?
    } else {
        trimmed.to_string()
    };

    let val: serde_json::Value = serde_json::from_str(json_text.trim())
        .map_err(|e| format!("Некорректный JSON пресета: {}", e))?;
    let preset_val = if val.get("preset").is_some() {
        val["preset"].clone()
    } else {
        val
    };
    let mut preset: RoutingPreset = serde_json::from_value(preset_val)
        .map_err(|e| format!("Некорректная структура пресета: {}", e))?;
    if preset.name.trim().is_empty() {
        preset.name = "Импортированный пресет".to_string();
    }
    if preset.default_outbound != "direct" && preset.default_outbound != "proxy" {
        preset.default_outbound = "direct".to_string();
    }
    preset.is_builtin = false;
    Ok(preset)
}

fn merge_or_insert_routing_preset(
    rt: &mut RuntimeState,
    mut incoming: RoutingPreset,
) -> (RoutingPreset, bool, usize) {
    let mut removed = models::normalize_routing_preset(&mut incoming);
    // Full Unicode lowercase so Cyrillic preset names ("Игры" == "игры") deduplicate cleanly.
    // Never mutate `is_builtin` presets (they are regenerated on startup), and only merge when mode matches.
    let target_name_lower = incoming.name.to_lowercase();

    if let Some(existing) = rt.persistent.routing_presets.iter_mut().find(|p| {
        !p.is_builtin
            && p.name.trim().to_lowercase() == target_name_lower
            && p.default_outbound == incoming.default_outbound
    }) {
        // Smart merge with deduplication when importing a preset with matching name and routing mode
        existing.proxy_processes.extend(incoming.proxy_processes);
        existing.direct_processes.extend(incoming.direct_processes);
        let mut pdom = existing.proxy_domains.clone().unwrap_or_default();
        pdom.extend(incoming.proxy_domains.unwrap_or_default());
        existing.proxy_domains = Some(pdom);
        let mut ddom = existing.direct_domains.clone().unwrap_or_default();
        ddom.extend(incoming.direct_domains.unwrap_or_default());
        existing.direct_domains = Some(ddom);
        let mut pips = existing.proxy_ips.clone().unwrap_or_default();
        pips.extend(incoming.proxy_ips.unwrap_or_default());
        existing.proxy_ips = Some(pips);
        let mut dips = existing.direct_ips.clone().unwrap_or_default();
        dips.extend(incoming.direct_ips.unwrap_or_default());
        existing.direct_ips = Some(dips);
        removed += models::normalize_routing_preset(existing);
        return (existing.clone(), true, removed);
    }

    if incoming.id.trim().is_empty()
        || rt
            .persistent
            .routing_presets
            .iter()
            .any(|p| p.id == incoming.id)
    {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        incoming.id = format!("custom-preset-{}", ts);
    }
    rt.persistent.routing_presets.push(incoming.clone());
    (incoming, false, removed)
}

#[tauri::command]
pub(crate) fn export_routing_preset_uri(
    preset_id: String,
    state: State<'_, SharedState>,
) -> Result<String, String> {
    use base64::Engine as _;
    let mut preset = {
        let rt = state.lock().map_err(|_| "Lock error".to_string())?;
        rt.persistent
            .routing_presets
            .iter()
            .find(|p| p.id == preset_id)
            .cloned()
            .ok_or_else(|| "Предустановка не найдена".to_string())?
    };
    models::normalize_routing_preset(&mut preset);
    let compact = serde_json::json!({
        "v": 1,
        "preset": preset
    });
    let json_bytes = serde_json::to_vec(&compact).map_err(|e| e.to_string())?;
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json_bytes);
    Ok(format!("nvpreset://{}", b64))
}

#[tauri::command]
pub(crate) async fn export_routing_preset_file(
    app: AppHandle,
    preset_id: String,
    state: State<'_, SharedState>,
) -> Result<Option<String>, String> {
    let mut preset = {
        let rt = state.lock().map_err(|_| "Lock error".to_string())?;
        rt.persistent
            .routing_presets
            .iter()
            .find(|p| p.id == preset_id)
            .cloned()
            .ok_or_else(|| "Предустановка не найдена".to_string())?
    };
    models::normalize_routing_preset(&mut preset);

    let default_name = format!(
        "NeuroVeil_preset_{}.nvpreset",
        sanitize_preset_filename(&preset.name)
    );
    let payload = serde_json::json!({
        "app": "NeuroVeil VPN",
        "format": "nvpreset",
        "format_version": 1,
        "exported_at": chrono::Local::now().to_rfc3339(),
        "preset": preset
    });
    let json_text = serde_json::to_string_pretty(&payload)
        .map_err(|e| format!("Ошибка сериализации пресета: {}", e))?;

    #[cfg(target_os = "android")]
    {
        return tauri::async_runtime::spawn_blocking(move || {
            crate::android_vpn::save_file_bytes(
                &app,
                default_name,
                "application/json".to_string(),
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
                "Экспорт пресета маршрутизации NeuroVeil VPN",
                "Пресет NeuroVeil (*.nvpreset;*.json)|*.nvpreset;*.json|Все файлы (*.*)|*.*",
                Some("nvpreset"),
                &default_name,
                false,
            )
        })
        .await
        .map_err(|e| e.to_string())??;

        let Some(path_str) = save_path else {
            return Ok(None);
        };
        fs::write(&path_str, json_text.as_bytes())
            .map_err(|e| format!("Не удалось записать файл пресета: {}", e))?;
        Ok(Some(path_str))
    }
}

#[tauri::command]
pub(crate) fn import_routing_preset_text(
    app: AppHandle,
    raw_text: String,
    state: State<'_, SharedState>,
) -> Result<serde_json::Value, String> {
    use tauri::Emitter;
    let parsed = parse_preset_payload_text(&raw_text)?;
    let (imported, merged, deduped_removed, all_presets) = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        let (imp, merged, removed) = merge_or_insert_routing_preset(&mut rt, parsed);
        save_persistent_state(&rt.persistent);
        (imp, merged, removed, rt.persistent.routing_presets.clone())
    };
    let _ = app.emit("state-updated", ());
    Ok(serde_json::json!({
        "preset": imported,
        "presets": all_presets,
        "merged": merged,
        "deduped_removed": deduped_removed
    }))
}

#[tauri::command]
pub(crate) async fn import_routing_preset_file(
    app: AppHandle,
    state: State<'_, SharedState>,
) -> Result<Option<serde_json::Value>, String> {
    use tauri::Emitter;

    #[cfg(target_os = "android")]
    let content = {
        let app_clone = app.clone();
        let picked = tauri::async_runtime::spawn_blocking(move || {
            crate::android_vpn::pick_file_bytes(&app_clone, vec!["*/*".to_string()])
        })
        .await
        .map_err(|e| e.to_string())??;
        match picked {
            Some((_name, bytes)) => String::from_utf8_lossy(&bytes).to_string(),
            None => return Ok(None),
        }
    };

    #[cfg(not(target_os = "android"))]
    let content = {
        let file_path = tauri::async_runtime::spawn_blocking(|| -> Result<Option<String>, String> {
            let ps_script = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Add-Type -AssemblyName System.Windows.Forms
$dlg = New-Object System.Windows.Forms.OpenFileDialog
$dlg.Title = "Импорт пресета маршрутизации NeuroVeil VPN"
$dlg.Filter = "Пресет NeuroVeil (*.nvpreset;*.json)|*.nvpreset;*.json|Все файлы (*.*)|*.*"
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
        let meta = fs::metadata(&path_str)
            .map_err(|e| format!("Не удалось прочитать файл пресета: {}", e))?;
        if meta.len() > MAX_PRESET_BYTES as u64 {
            return Err("Файл пресета слишком большой (максимум 1 МБ).".to_string());
        }
        fs::read_to_string(&path_str)
            .map_err(|e| format!("Не удалось прочитать файл пресета: {}", e))?
    };

    let parsed = parse_preset_payload_text(&content)?;
    let (imported, merged, deduped_removed, all_presets) = {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        let (imp, merged, removed) = merge_or_insert_routing_preset(&mut rt, parsed);
        save_persistent_state(&rt.persistent);
        (imp, merged, removed, rt.persistent.routing_presets.clone())
    };
    let _ = app.emit("state-updated", ());
    Ok(Some(serde_json::json!({
        "preset": imported,
        "presets": all_presets,
        "merged": merged,
        "deduped_removed": deduped_removed
    })))
}
