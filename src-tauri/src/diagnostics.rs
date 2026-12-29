use super::*;

pub(crate) static SPEEDTEST_CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub(crate) static SPEEDTEST_RUN_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(crate) fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

pub(crate) fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub(crate) fn open_stream_with_optional_socks(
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

pub(crate) fn probe_tcp_rtt(
    host: &str,
    port: u16,
    socks_port: Option<u16>,
    timeout_ms: u64,
) -> Result<f64, String> {
    let (_sock, t_start) = open_stream_with_optional_socks(host, port, socks_port, timeout_ms)?;
    let ms = t_start.elapsed().as_secs_f64() * 1000.0;
    Ok(round1(ms.max(0.5)))
}

pub(crate) fn send_http_head_probe(sock: &mut TcpStream, host: &str) -> Result<f64, String> {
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
pub(crate) fn probe_https_service_rtt(host: &str, socks_port: Option<u16>) -> Result<u32, String> {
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
pub(crate) fn probe_https_service_rtt(host: &str, socks_port: Option<u16>) -> Result<u32, String> {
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
pub(crate) fn curl_fetch_text(url: &str, socks_port: Option<u16>, timeout_secs: u64, force_v6: bool) -> Option<String> {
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
pub(crate) fn curl_fetch_text(url: &str, socks_port: Option<u16>, timeout_secs: u64, force_v6: bool) -> Option<String> {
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

pub(crate) fn update_ping_stats(ev: &mut SpeedTestProgressEvent, total_sent: usize) {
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

pub(crate) fn update_speed_stats(samples: &[f64], total_bytes: u64, elapsed_s: f64) -> (Option<f64>, Option<f64>, Option<f64>) {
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
pub(crate) async fn cancel_connection_speed_test() -> Result<(), String> {
    SPEEDTEST_CANCEL.store(true, std::sync::atomic::Ordering::SeqCst);
    Ok(())
}

#[tauri::command]
pub(crate) async fn run_connection_speed_test(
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

pub(crate) fn build_telemetry_report_from_state(rt: &RuntimeState) -> TelemetryReportResponse {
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
pub(crate) fn get_telemetry_report(state: State<'_, SharedState>) -> Result<TelemetryReportResponse, String> {
    let rt = state.lock().map_err(|_| "Lock error".to_string())?;
    Ok(build_telemetry_report_from_state(&rt))
}

#[tauri::command]
pub(crate) fn set_passive_telemetry_enabled(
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
pub(crate) fn clear_telemetry_history(state: State<'_, SharedState>) -> Result<TelemetryReportResponse, String> {
    save_telemetry_store(&TelemetryStore::default());
    let rt = state.lock().map_err(|_| "Lock error".to_string())?;
    Ok(build_telemetry_report_from_state(&rt))
}

pub(crate) fn csv_escape(s: &str) -> String {
    let clean = s.replace(['\r', '\n'], " ");
    if clean.contains(';') || clean.contains('"') || clean.contains(',') {
        format!("\"{}\"", clean.replace('"', "\"\""))
    } else {
        clean
    }
}

#[tauri::command]
pub(crate) async fn export_telemetry_file(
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

fn is_safe_diagnostic_ipv4(ip: std::net::Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_loopback()
        || ip.is_unspecified()
        || o[0] == 10
        || (o[0] == 192 && o[1] == 168)
        || (o[0] == 172 && (16..=31).contains(&o[1]))
        || ip == std::net::Ipv4Addr::new(1, 1, 1, 1)
        || ip == std::net::Ipv4Addr::new(1, 0, 0, 1)
        || ip == std::net::Ipv4Addr::new(8, 8, 8, 8)
        || ip == std::net::Ipv4Addr::new(8, 8, 4, 4)
        || ip == std::net::Ipv4Addr::new(9, 9, 9, 9)
}

fn is_safe_diagnostic_ipv6(ip: std::net::Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_safe_diagnostic_ipv4(v4);
    }
    let seg0 = ip.segments()[0];
    ip.is_loopback()
        || ip.is_unspecified()
        || (seg0 & 0xffc0) == 0xfe80 // link-local
        || (seg0 & 0xfe00) == 0xfc00 // ULA
}

fn redact_ip_or_host_value(val: &str) -> Option<String> {
    let core = val.trim_matches(|c: char| {
        matches!(
            c,
            ',' | ';' | '.' | '"' | '\'' | '(' | ')' | '[' | ']' | '<' | '>'
        )
    });
    if core.is_empty() {
        return None;
    }
    // [ipv6]:port
    if let Some(rest) = core.strip_prefix('[') {
        if let Some((ip_str, after)) = rest.split_once(']') {
            if let Ok(v6) = ip_str.parse::<std::net::Ipv6Addr>() {
                if !is_safe_diagnostic_ipv6(v6) {
                    return Some(format!("[<IPv6>]{}", after));
                }
                return None;
            }
        }
    }
    // bare IPv6
    if core.contains(':') {
        if let Ok(v6) = core.parse::<std::net::Ipv6Addr>() {
            if !is_safe_diagnostic_ipv6(v6) {
                return Some("<IPv6>".to_string());
            }
            return None;
        }
    }
    // IPv4 (with optional :port)
    let (host_part, port_part) = match core.rsplit_once(':') {
        Some((h, p)) if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => (h, Some(p)),
        _ => (core, None),
    };
    if let Ok(v4) = host_part.parse::<std::net::Ipv4Addr>() {
        if !is_safe_diagnostic_ipv4(v4) {
            return Some(match port_part {
                Some(p) => format!("<IP>:{}", p),
                None => "<IP>".to_string(),
            });
        }
    }
    None
}

fn is_secret_key_name(k: &str) -> bool {
    let kl = k
        .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-')
        .to_ascii_lowercase();
    matches!(
        kl.as_str(),
        "secret"
            | "psk"
            | "password"
            | "pass"
            | "token"
            | "auth"
            | "private_key"
            | "privatekey"
            | "sub_key"
            | "api_key"
            | "authorization"
            | "bearer"
            | "order_secret"
            | "cookie"
    )
}

/// Redacts sensitive tokens, subscription keys, VPN URIs, emails, user paths, and public IPs
/// from diagnostic log lines before sharing with support.
pub(crate) fn redact_support_log_line(line: &str) -> String {
    let mut out = line.to_string();

    // 1. Mask all Windows / Unix home folder usernames (any drive letter, multiple occurrences)
    for marker in ["\\users\\", "/users/", "/home/"] {
        let mut search_from = 0usize;
        while search_from < out.len() {
            let lower_tail = out[search_from..].to_ascii_lowercase();
            let Some(rel) = lower_tail.find(marker) else {
                break;
            };
            let after = search_from + rel + marker.len();
            if after >= out.len() {
                break;
            }
            let sep_rel = out[after..]
                .find(|c: char| c == '\\' || c == '/' || c.is_whitespace() || matches!(c, '"' | '\'' | ')' | ']' | ',' | ';'))
                .unwrap_or(out.len() - after);
            if sep_rel > 0 && &out[after..after + sep_rel] != "<USER>" {
                out.replace_range(after..after + sep_rel, "<USER>");
                search_from = after + "<USER>".len();
            } else {
                search_from = after + sep_rel;
            }
        }
    }

    // 2. Mask shareable VPN / subscription URIs
    for scheme in [
        "vless://",
        "hysteria2://",
        "hy2://",
        "awg://",
        "veil://",
        "obscure://",
        "hydra://",
        "nvkey://",
        "nvsub://",
        "nvpreset://",
        "neuroveil-premium://",
        "trojan://",
        "tuic://",
        "ss://",
    ] {
        let mut search_from = 0usize;
        while search_from < out.len() {
            let Some(rel) = out[search_from..].to_ascii_lowercase().find(scheme) else {
                break;
            };
            let start = search_from + rel;
            let end_rel = out[start..]
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ')' | ']' | '>'))
                .unwrap_or(out.len() - start);
            let replacement = format!("{}<REDACTED>", scheme);
            out.replace_range(start..start + end_rel, &replacement);
            search_from = start + replacement.len();
        }
    }

    // 3. Token-level redaction (NV-* keys, key=value & space-separated secrets, emails, public IPv4/IPv6)
    let mut rebuilt = String::with_capacity(out.len());
    let mut redact_next_tokens: u8 = 0;

    for chunk in out.split_inclusive(|c: char| c.is_whitespace()) {
        let trimmed = chunk.trim_end_matches(|c: char| c.is_whitespace());
        let ws = &chunk[trimmed.len()..];
        let core = trimmed.trim_matches(|c: char| {
            matches!(
                c,
                ',' | ';' | '"' | '\'' | '(' | ')' | '[' | ']' | '<' | '>'
            )
        });
        let core_lower = core.to_ascii_lowercase();

        if redact_next_tokens > 0 && !trimmed.is_empty() {
            redact_next_tokens -= 1;
            // Handle "Authorization: Bearer <token>" (keep "Bearer" label and redact the following token)
            if core_lower == "bearer" || core_lower == "basic" {
                rebuilt.push_str(trimmed);
                rebuilt.push_str(ws);
                redact_next_tokens = 1;
                continue;
            }
            rebuilt.push_str("<REDACTED>");
            rebuilt.push_str(ws);
            continue;
        }

        // Subscription keys like NV-XXXX-XXXX-XXXX or NV-FREE-XXXX (even when quoted)
        if (core_lower.starts_with("nv-")
            || core_lower.contains("nv-free-")
            || core_lower.contains("nv-prem-"))
            && core.len() >= 9
        {
            rebuilt.push_str("NV-****-****");
            rebuilt.push_str(ws);
            continue;
        }

        // Key=value / key:value secrets (and embedded key=IP)
        if let Some((k, v)) = trimmed.split_once('=').or_else(|| {
            // Avoid splitting IPv6 or [ipv6]:port on ':'
            if trimmed.matches(':').count() == 1 {
                trimmed.split_once(':')
            } else {
                None
            }
        }) {
            if is_secret_key_name(k) {
                if v.trim().is_empty() {
                    // Space-separated secret like "Authorization: Bearer ..." or "password: secret"
                    rebuilt.push_str(trimmed);
                    rebuilt.push_str(ws);
                    redact_next_tokens = 1;
                } else {
                    rebuilt.push_str(k);
                    rebuilt.push_str("=<REDACTED>");
                    rebuilt.push_str(ws);
                }
                continue;
            }
            if let Some(masked_v) = redact_ip_or_host_value(v) {
                let sep = if trimmed.contains('=') { '=' } else { ':' };
                rebuilt.push_str(k);
                rebuilt.push(sep);
                rebuilt.push_str(&masked_v);
                rebuilt.push_str(ws);
                continue;
            }
        }

        // Email addresses
        if core.contains('@')
            && core.contains('.')
            && !core.starts_with('@')
            && !core.ends_with('@')
        {
            rebuilt.push_str("<EMAIL>");
            rebuilt.push_str(ws);
            continue;
        }

        // Public IPv4 / IPv6
        if let Some(masked_ip) = redact_ip_or_host_value(trimmed) {
            rebuilt.push_str(&masked_ip);
            rebuilt.push_str(ws);
            continue;
        }

        rebuilt.push_str(chunk);
    }

    rebuilt
}

#[tauri::command]
pub(crate) fn build_support_diagnostics_report(
    state: State<'_, SharedState>,
) -> Result<String, String> {
    #[cfg(target_os = "windows")]
    let wpf_status = Some(crate::winpkfilter::check_winpkfilter_status());
    #[cfg(not(target_os = "windows"))]
    let wpf_status: Option<crate::winpkfilter::WinpkFilterStatus> = None;

    let rt = state.lock().map_err(|_| "Lock error".to_string())?;
    let p = &rt.persistent;
    let r = &p.routing;

    let connected = is_vpn_running(&rt);
    #[cfg(target_os = "android")]
    let connecting = rt.android_connecting || rt.is_handshaking;
    #[cfg(not(target_os = "android"))]
    let connecting = rt.is_handshaking;

    let active_proto = rt
        .active_protocol
        .as_deref()
        .unwrap_or("none");
    let sb_ver = if rt.singbox_version.trim().is_empty() {
        "unknown"
    } else {
        rt.singbox_version.as_str()
    };

    let mut lines: Vec<String> = Vec::with_capacity(72);
    lines.push("=== NeuroVeil VPN Support Diagnostics ===".to_string());
    lines.push(format!(
        "App: v{} | OS: {} / {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
    lines.push(format!(
        "Timestamp: {}",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S %z")
    ));
    lines.push(format!(
        "Core: sing-box {} (installed={})",
        sb_ver, rt.singbox_installed
    ));
    if let Some(wpf) = wpf_status {
        let ver = if wpf.driver_version.trim().is_empty() {
            "n/a"
        } else {
            wpf.driver_version.as_str()
        };
        lines.push(format!(
            "WinpkFilter: driver_installed={} | service_running={} | native_ready={} | version={}",
            wpf.driver_installed, wpf.driver_running, wpf.ready, ver
        ));
    }
    lines.push(format!(
        "VPN State: connected={} | connecting={} | protocol={} | mode={}",
        connected, connecting, active_proto, r.mode
    ));
    lines.push(format!(
        "Routing: split={} | default_out={} | tun_stack={} | bypass_ru={} | bypass_lan={} | block_ipv6={} | dns_leak_protect={} | tls_frag={}",
        r.split_tunneling,
        r.default_outbound,
        r.tun_stack,
        r.bypass_ru,
        r.bypass_lan,
        r.block_ipv6,
        r.dns_leak_protect,
        r.tls_fragment
    ));
    lines.push(format!(
        "Rules: proxy(apps={}, domains={}, ips={}) | direct(apps={}, domains={}, ips={}) | presets={}",
        r.proxy_processes.len(),
        r.proxy_domains.len(),
        r.proxy_ips.len(),
        r.direct_processes.len(),
        r.direct_domains.len(),
        r.direct_ips.len(),
        p.routing_presets.len()
    ));
    lines.push(format!(
        "Profiles: local={} | premium_status={} | premium_subs={} | premium_profiles={}",
        p.profiles.len(),
        p.premium.status,
        p.premium.subscriptions.len(),
        p.premium.profiles.len()
    ));

    let total_logs = rt.logs.len();
    let skip = total_logs.saturating_sub(50);
    lines.push(format!(
        "--- Recent Logs ({} of {} lines, sensitive data redacted) ---",
        total_logs.saturating_sub(skip),
        total_logs
    ));
    if total_logs == 0 {
        lines.push("(no logs yet)".to_string());
    } else {
        for raw_line in rt.logs.iter().skip(skip) {
            lines.push(redact_support_log_line(raw_line));
        }
    }
    lines.push("=== End of Diagnostics ===".to_string());

    Ok(lines.join("\n"))
}

