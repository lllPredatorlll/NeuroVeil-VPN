use super::*;

pub(crate) fn get_state_file_path() -> std::path::PathBuf {
    get_app_data_dir().join("state.json")
}

pub(crate) const DPAPI_PREFIX: &str = "dpapi:";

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
            ptr::write_bytes(out_blob.pb_data, 0, out_blob.cb_data as usize);
            let _ = LocalFree(out_blob.pb_data as *mut c_void);
        }
        Some(out)
    }
}

pub(crate) fn protect_secret_for_disk(raw: &str) -> String {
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
        eprintln!("[DPAPI] Warning: CryptProtectData failed while protecting secret for disk");
    }
    raw.to_string()
}

pub(crate) fn unprotect_secret_from_disk(stored: &str) -> String {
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

pub(crate) fn protect_opt_secret_for_disk(opt: &mut Option<String>) {
    if let Some(ref mut s) = opt {
        if !s.trim().is_empty() && !s.starts_with(DPAPI_PREFIX) {
            *s = protect_secret_for_disk(s);
        }
    }
}

pub(crate) fn unprotect_opt_secret_from_disk(opt: &mut Option<String>) {
    if let Some(ref mut s) = opt {
        if s.trim().starts_with(DPAPI_PREFIX) {
            *s = unprotect_secret_from_disk(s);
        }
    }
}

pub(crate) fn protect_premium_profile_for_disk(p: &mut VpnProfile) {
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

pub(crate) fn unprotect_premium_profile_from_disk(p: &mut VpnProfile) {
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

pub(crate) fn protect_premium_state_for_disk(prem: &mut PremiumSubscriptionState) {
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
    if let Some(ref mut pending) = prem.pending_payment_order {
        if !pending.order.order_secret.trim().is_empty() {
            pending.order.order_secret = protect_secret_for_disk(&pending.order.order_secret);
        }
        protect_opt_secret_for_disk(&mut pending.email);
    }
}

pub(crate) fn unprotect_premium_state_from_disk(prem: &mut PremiumSubscriptionState) {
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
    if let Some(ref mut pending) = prem.pending_payment_order {
        if pending.order.order_secret.trim().starts_with(DPAPI_PREFIX) {
            pending.order.order_secret = unprotect_secret_from_disk(&pending.order.order_secret);
        }
        unprotect_opt_secret_from_disk(&mut pending.email);
    }
}

pub(crate) fn try_parse_state_content(raw: &str) -> Option<AppPersistentState> {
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
        for p in &mut state.profiles {
            unprotect_premium_profile_from_disk(p);
        }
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

pub(crate) fn load_persistent_state() -> AppPersistentState {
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

pub(crate) static STATE_IO_LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn save_persistent_state(state: &AppPersistentState) {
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
    for p in &mut disk_state.profiles {
        protect_premium_profile_for_disk(p);
    }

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

