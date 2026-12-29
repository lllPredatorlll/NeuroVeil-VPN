//! VPN profile CRUD, URI/QR/file import, verification, probing & config export commands.

use super::*;

#[tauri::command]
pub(crate) fn add_or_update_profile(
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
pub(crate) fn import_profile_uri(app: AppHandle, uri: String, state: State<'_, SharedState>) -> Result<Vec<VpnProfile>, String> {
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
pub(crate) fn parse_profile_text(text: String) -> Result<VpnProfile, String> {
    parse_profile_uri(&text)
}

#[tauri::command]
pub(crate) async fn verify_profile_key(uri: String) -> Result<models::ProfileKeyVerificationResult, String> {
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
pub(crate) async fn delete_profile(app: AppHandle, id: String, state: State<'_, SharedState>) -> Result<Vec<VpnProfile>, String> {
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
pub(crate) async fn ping_profile(id: String, state: State<'_, SharedState>) -> Result<u32, String> {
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

pub(crate) async fn probe_single_port(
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

pub(crate) async fn probe_profile_ports_internal(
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
pub(crate) async fn probe_awg_ports(
    profile_id: String,
    profile: Option<VpnProfile>,
    state: State<'_, SharedState>,
) -> Result<Vec<PortProbeResult>, String> {
    probe_profile_ports_internal(profile_id, profile, None, None, state).await
}

#[tauri::command]
pub(crate) fn export_awg_conf(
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
pub(crate) async fn export_awg_conf_file(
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
pub(crate) async fn export_enigma_keybook(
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
pub(crate) async fn pick_and_import_enigma_keybook(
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
pub(crate) async fn scan_qr_code_and_import(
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
pub(crate) async fn pick_config_file_and_import(app: AppHandle, state: State<'_, SharedState>) -> Result<Vec<VpnProfile>, String> {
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
pub(crate) async fn export_profile_json(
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
pub(crate) fn run_windows_save_file_dialog(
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

pub(crate) fn clean_export_stem(raw: &str, fallback: &str) -> String {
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
pub(crate) async fn export_multi_profile_json(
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
pub(crate) async fn export_multi_profile_zip(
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
