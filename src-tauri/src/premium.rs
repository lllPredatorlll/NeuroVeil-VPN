use super::*;
use crate::models::SavedPendingPaymentOrder;

pub(crate) fn normalize_premium_api_url(raw: &str) -> Result<String, String> {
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
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("URL Premium API не должен содержать логин/пароль.".to_string());
    }
    if let Some(port) = parsed.port() {
        if port != 443 {
            return Err(format!("Недопустимый порт Premium API ({}): допускается только 443.", port));
        }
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
    Ok(format!("https://{}", host_str))
}

pub(crate) fn resolve_premium_api_candidates(preferred: Option<&str>) -> Vec<String> {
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

pub(crate) fn premium_http_call_with_fallback(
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

pub(crate) fn premium_client_platform_tag() -> &'static str {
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
pub(crate) static CACHED_ANDROID_ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();

pub(crate) fn compute_hardware_identity() -> (String, String, String) {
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

pub(crate) fn premium_default_device_name() -> String {
    compute_hardware_identity().1
}

pub(crate) fn detect_local_vpn_http_proxy() -> Option<String> {
    for port in [2081u16, 2080, 2082, 2083, 2084, 10808, 7890] {
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        if std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_ok() {
            return Some(format!("http://127.0.0.1:{}", port));
        }
    }
    None
}

pub(crate) fn premium_http_call(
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

pub(crate) fn premium_sub_entry_id(raw_key: &str) -> String {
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

pub(crate) fn ensure_legacy_subscription_migrated(prem: &mut PremiumSubscriptionState) {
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

pub(crate) fn rebuild_aggregated_premium_state(prem: &mut PremiumSubscriptionState) {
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

pub(crate) fn apply_premium_meta_from_payload(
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

pub(crate) fn parse_subscription_entry_from_payload(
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

pub(crate) fn upsert_premium_subscription_from_payload(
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

pub(crate) fn is_valid_hw_serial(raw: &str) -> bool {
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

pub(crate) fn sha256_hex_str(input: &str) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, input.as_bytes());
    digest.as_ref().iter().map(|b| format!("{:02x}", b)).collect()
}

pub(crate) fn hash_trial_hw_token(kind: &str, raw_value: &str) -> serde_json::Value {
    let norm = raw_value.trim().to_uppercase();
    let hash = sha256_hex_str(&format!("nv_trial_fp_v1|{}|{}", kind, norm));
    serde_json::json!({ "kind": kind, "hash": hash })
}

/// Collects multiple independent hardware identifiers and hashes each locally with SHA-256.
/// Raw serials/GUIDs never leave the device.
pub(crate) fn collect_hardware_trial_signals(device_id: &str) -> Vec<serde_json::Value> {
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

pub(crate) fn trial_anchor_hmac(device_id: &str, claim_id: &str) -> String {
    let key_bytes = format!(
        "nv_anchor_v1|{}|{}",
        models::PREMIUM_CLIENT_APP_TOKEN,
        device_id.trim().to_uppercase()
    );
    let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, key_bytes.as_bytes());
    let tag = ring::hmac::sign(&key, claim_id.trim().as_bytes());
    tag.as_ref().iter().map(|b| format!("{:02x}", b)).collect()
}

pub(crate) fn format_trial_anchor(device_id: &str, claim_id: &str) -> String {
    let sig = trial_anchor_hmac(device_id, claim_id);
    format!("v1|{}|{}", claim_id.trim(), sig)
}

pub(crate) fn parse_trial_anchor(device_id: &str, raw: &str) -> Option<String> {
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

pub(crate) fn trial_anchor_file_path() -> Option<std::path::PathBuf> {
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
pub(crate) fn write_trial_anchor(device_id: &str, claim_id: &str) {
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
pub(crate) fn read_trial_anchor(device_id: &str) -> Option<String> {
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

pub(crate) fn solve_trial_pow(nonce: &str, device_id: &str, difficulty: u32) -> String {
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

pub(crate) fn refresh_trial_monotonic_deadline(rt: &mut RuntimeState) {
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

pub(crate) fn expire_active_trial_in_memory(rt: &mut RuntimeState) -> Option<AppHandle> {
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

pub(crate) fn compute_live_days_left(expires_ts: i64, now_ts: i64) -> u32 {
    if expires_ts > now_ts {
        ((expires_ts - now_ts + 86_399) / 86_400) as u32
    } else {
        0
    }
}

pub(crate) fn build_redacted_premium_with_live_remaining(rt: &RuntimeState) -> PremiumSubscriptionState {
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
pub(crate) fn premium_get_state(state: State<'_, SharedState>) -> Result<PremiumSubscriptionState, String> {
    let rt = state.lock().map_err(|_| "Lock error".to_string())?;
    let mut out = build_redacted_premium_with_live_remaining(&rt);
    if out.device_id.trim().is_empty() || out.device_id.starts_with("nvdev_") {
        out.device_id = compute_hardware_identity().0;
    }
    Ok(out)
}

#[tauri::command]
pub(crate) async fn premium_check_trial_status(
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
pub(crate) async fn premium_activate_trial(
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
pub(crate) async fn premium_fetch_plans(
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
pub(crate) async fn premium_activate(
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
pub(crate) async fn premium_sync(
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
pub(crate) async fn premium_logout(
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
pub(crate) async fn premium_ping_servers(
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
pub(crate) async fn premium_fetch_catalog(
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
pub(crate) fn premium_get_subscription_qr_uri(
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
pub(crate) async fn premium_create_payment(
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
pub(crate) fn premium_get_pending_order(
    state: State<'_, SharedState>,
) -> Result<Option<SavedPendingPaymentOrder>, String> {
    let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
    if let Some(ref saved) = rt.persistent.premium.pending_payment_order {
        let now_ts = chrono::Utc::now().timestamp();
        let valid = !saved.order.order_id.trim().is_empty()
            && !saved.order.order_secret.trim().is_empty()
            && !saved.order.pay_url.trim().is_empty()
            && (saved.order.expires_at <= 0 || now_ts <= saved.order.expires_at + 120);
        if !valid {
            rt.persistent.premium.pending_payment_order = None;
            save_persistent_state(&rt.persistent);
            return Ok(None);
        }
        return Ok(Some(saved.clone()));
    }
    Ok(None)
}

#[tauri::command]
pub(crate) fn premium_set_pending_order(
    pending: Option<SavedPendingPaymentOrder>,
    state: State<'_, SharedState>,
) -> Result<(), String> {
    let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
    rt.persistent.premium.pending_payment_order = pending;
    save_persistent_state(&rt.persistent);
    Ok(())
}

#[tauri::command]
pub(crate) async fn premium_check_payment(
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
            // Atomically clear pending order once payment is confirmed
            rt.persistent.premium.pending_payment_order = None;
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

    if matches!(pay_status.as_str(), "expired" | "failed" | "cancelled" | "canceled") {
        if let Ok(mut rt) = state.lock() {
            if rt
                .persistent
                .premium
                .pending_payment_order
                .as_ref()
                .map(|p| p.order.order_id == clean_order_id)
                .unwrap_or(false)
            {
                rt.persistent.premium.pending_payment_order = None;
                save_persistent_state(&rt.persistent);
            }
        }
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
pub(crate) async fn premium_connect(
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

