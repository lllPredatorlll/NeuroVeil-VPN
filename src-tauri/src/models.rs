use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VpnProfile {
    pub id: String,
    pub name: String,
    pub protocol: String, // "hysteria2" | "tuic"
    pub server: String,
    pub port: u16,
    #[serde(default)]
    pub vless_port: Option<u16>,            // VLESS Reality TCP port for Hybrid AWG over VLESS Reality (awg_vless)
    #[serde(default)]
    pub listen_port: Option<u16>,           // Local listen port (e.g. WireGuard/AWG ListenPort)
    #[serde(default)]
    pub auto_rotate_listen_port: Option<bool>, // Rotate local ListenPort on every connect/reconnect (Amnezia behavior)
    #[serde(default)]
    pub original_port: Option<u16>,
    #[serde(default = "default_sni")]
    pub sni: String,
    pub insecure: bool,
    pub password: String,
    pub uuid: Option<String>,          // Required for TUIC v5
    pub obfs_password: Option<String>, // Optional Salamander obfuscation for Hysteria 2
    #[serde(default)]
    pub hop_ports: Option<String>,     // Optional Port Hopping range e.g. "20000:65000"
    #[serde(default)]
    pub hop_interval: Option<String>,  // Optional Port Hopping interval e.g. "30s"
    #[serde(default)]
    pub reality_public_key: Option<String>, // VLESS Reality public key
    #[serde(default)]
    pub reality_short_id: Option<String>,   // VLESS Reality short ID (hex)
    #[serde(default)]
    pub reality_flow: Option<String>,       // e.g. "xtls-rprx-vision"
    #[serde(default)]
    pub ss_method: Option<String>,          // Shadowsocks cipher method
    #[serde(default)]
    pub ss_plugin: Option<String>,          // Shadowsocks plugin
    #[serde(default)]
    pub ss_plugin_opts: Option<String>,     // Shadowsocks plugin options
    #[serde(default)]
    pub awg_private_key: Option<String>,    // AmneziaWG client private key
    #[serde(default)]
    pub awg_public_key: Option<String>,     // AmneziaWG server public key
    #[serde(default)]
    pub awg_preshared_key: Option<String>,  // AmneziaWG optional preshared key
    #[serde(default)]
    pub awg_local_address: Option<String>,  // AmneziaWG client address e.g. "10.8.0.2/32"
    #[serde(default)]
    pub awg_jc: Option<u16>,                // Junk packet count
    #[serde(default)]
    pub awg_jmin: Option<u16>,              // Min junk packet size
    #[serde(default)]
    pub awg_jmax: Option<u16>,              // Max junk packet size
    #[serde(default)]
    pub awg_s1: Option<u16>,                // Handshake init padding
    #[serde(default)]
    pub awg_s2: Option<u16>,                // Handshake response padding
    #[serde(default)]
    pub awg_s3: Option<u16>,                // AWG 3.1 cookie under-load padding
    #[serde(default)]
    pub awg_s4: Option<u16>,                // AWG 3.1 transport data padding
    #[serde(default)]
    pub awg_h1: Option<String>,             // Magic header 1
    #[serde(default)]
    pub awg_h2: Option<String>,             // Magic header 2
    #[serde(default)]
    pub awg_h3: Option<String>,             // Magic header 3
    #[serde(default)]
    pub awg_h4: Option<String>,             // Magic header 4
    #[serde(default)]
    pub awg_i1: Option<String>,             // AWG 3.1 init prefix 1
    #[serde(default)]
    pub awg_i2: Option<String>,             // AWG 3.1 init prefix 2
    #[serde(default)]
    pub awg_i3: Option<String>,             // AWG 3.1 init prefix 3
    #[serde(default)]
    pub awg_i4: Option<String>,             // AWG 3.1 init prefix 4
    #[serde(default)]
    pub awg_hop_ports: Option<String>,      // Port hunting range/list e.g. "20000:65000"
    #[serde(default)]
    pub awg_port_probing: Option<bool>,     // Enable automatic port probing / failover
    #[serde(default)]
    pub auto_port_hunting: Option<bool>,    // Enable automatic port hunting loop until connection is established
    #[serde(default)]
    pub awg_header_protection_key: Option<String>, // Base64 32-byte header protection key for AWG 3.1
    #[serde(default)]
    pub awg_rekey_after_time: Option<String>,      // AWG 3.1 rekey interval e.g. "100-120"
    #[serde(default)]
    pub awg_rekey_timeout: Option<String>,         // AWG 3.1 rekey timeout e.g. "3-7"
    #[serde(default)]
    pub awg_reject_after_time: Option<String>,     // AWG 3.1 reject interval e.g. "150-180"
    #[serde(default)]
    pub awg_keepalive_timeout: Option<String>,     // AWG 3.1 keepalive timeout e.g. "5-15"
    #[serde(default)]
    pub awg_max_handshake_attempts: Option<String>,// AWG 3.1 max handshake attempts e.g. "15-20"
    #[serde(default)]
    pub awg_random_trailers: Option<bool>,         // AWG 3.1 random trailers toggle
    #[serde(default)]
    pub awg_disable_cookies: Option<bool>,         // AWG 3.1 disable cookies toggle
    #[serde(default)]
    pub awg_persistent_keepalive: Option<String>,  // Persistent keepalive e.g. "25-35" or "25"
    #[serde(default)]
    pub awg_version: Option<String>,               // "3.1" | "2.0"
    #[serde(default)]
    pub tls_fragment: Option<bool>,         // TLS ClientHello fragmentation
    #[serde(default)]
    pub shadowtls_password: Option<String>, // ShadowTLS v3 password
    #[serde(default)]
    pub shadowtls_sni: Option<String>,      // Target decoy domain for ShadowTLS (e.g. "www.microsoft.com")
    #[serde(default)]
    pub ws_path: Option<String>,            // WebSocket path for VLESS-WS (e.g. "/neuroveil-ws")
    #[serde(default)]
    pub cdn_host: Option<String>,           // Cloudflare or custom CDN host/Worker domain
    pub up_mbps: u32,
    pub down_mbps: u32,
    pub uri: String,
    pub ping_ms: Option<u32>,
    #[serde(default)]
    pub pinned_on_pc: Option<bool>,
    #[serde(default)]
    pub routing: Option<RoutingConfig>,
    #[serde(default)]
    pub total_up_bytes: u64,
    #[serde(default)]
    pub total_down_bytes: u64,
    #[serde(default)]
    pub container_id: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub multi_group_id: Option<String>,
    #[serde(default)]
    pub multi_group_name: Option<String>,
    #[serde(default)]
    pub enigma_keybook: Option<String>,
    #[serde(default)]
    pub enigma_key_path: Option<String>,
    #[serde(default)]
    pub enigma_mimic: Option<String>,
    #[serde(default)]
    pub hydra_relay_url: Option<String>,
    #[serde(default)]
    pub hydra_max_chunk_kb: Option<u16>,
    #[serde(default)]
    pub hydra_pool_size: Option<u16>,
    #[serde(default)]
    pub awg_local_address_v6: Option<String>,
    #[serde(default)]
    pub veil_secret: Option<String>,
    #[serde(default)]
    pub veil_cert_sha256: Option<String>,
    #[serde(default)]
    pub veil_padding: Option<bool>,
    #[serde(default)]
    pub veil_quic_obfs: Option<bool>,
    #[serde(default)]
    pub veil_auto_fallback: Option<bool>,
    #[serde(default)]
    pub obscure_mode: Option<String>,
    #[serde(default)]
    pub obscure_relay_url: Option<String>,
    #[serde(default)]
    pub obscure_chunk_kb: Option<u16>,
    #[serde(default)]
    pub obscure_pool_size: Option<u16>,
    #[serde(default)]
    pub is_premium: Option<bool>,
    #[serde(default)]
    pub premium_server_id: Option<String>,
    #[serde(default)]
    pub premium_country_code: Option<String>,
    #[serde(default)]
    pub premium_country_name: Option<String>,
    #[serde(default)]
    pub premium_city: Option<String>,
    #[serde(default)]
    pub vps_is_active: bool,
    #[serde(default)]
    pub vps_data_flowing: bool,
    #[serde(default)]
    pub vps_active_bps: u64,
    #[serde(default)]
    pub vps_last_handshake_secs: Option<u64>,
    #[serde(default)]
    pub vps_active_conns: u32,
}

impl Default for VpnProfile {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            protocol: "amneziawg".to_string(),
            server: String::new(),
            port: 51820,
            vless_port: None,
            listen_port: None,
            auto_rotate_listen_port: Some(true),
            original_port: None,
            sni: String::new(),
            insecure: false,
            password: String::new(),
            uuid: None,
            obfs_password: None,
            hop_ports: None,
            hop_interval: None,
            reality_public_key: None,
            reality_short_id: None,
            reality_flow: None,
            ss_method: None,
            ss_plugin: None,
            ss_plugin_opts: None,
            awg_private_key: None,
            awg_public_key: None,
            awg_preshared_key: None,
            awg_local_address: None,
            awg_jc: None,
            awg_jmin: None,
            awg_jmax: None,
            awg_s1: None,
            awg_s2: None,
            awg_s3: None,
            awg_s4: None,
            awg_h1: None,
            awg_h2: None,
            awg_h3: None,
            awg_h4: None,
            awg_i1: None,
            awg_i2: None,
            awg_i3: None,
            awg_i4: None,
            awg_hop_ports: None,
            awg_port_probing: None,
            auto_port_hunting: None,
            awg_header_protection_key: None,
            awg_rekey_after_time: None,
            awg_rekey_timeout: None,
            awg_reject_after_time: None,
            awg_keepalive_timeout: None,
            awg_max_handshake_attempts: None,
            awg_random_trailers: None,
            awg_disable_cookies: None,
            awg_persistent_keepalive: None,
            awg_version: None,
            tls_fragment: Some(true),
            shadowtls_password: None,
            shadowtls_sni: None,
            ws_path: None,
            cdn_host: None,
            up_mbps: 100,
            down_mbps: 100,
            uri: String::new(),
            ping_ms: None,
            pinned_on_pc: None,
            routing: None,
            total_up_bytes: 0,
            total_down_bytes: 0,
            container_id: None,
            created_at: None,
            multi_group_id: None,
            multi_group_name: None,
            enigma_keybook: None,
            enigma_key_path: None,
            enigma_mimic: None,
            hydra_relay_url: None,
            hydra_max_chunk_kb: None,
            hydra_pool_size: None,
            awg_local_address_v6: None,
            veil_secret: None,
            veil_cert_sha256: None,
            veil_padding: None,
            veil_quic_obfs: None,
            veil_auto_fallback: None,
            obscure_mode: None,
            obscure_relay_url: None,
            obscure_chunk_kb: None,
            obscure_pool_size: None,
            is_premium: None,
            premium_server_id: None,
            premium_country_code: None,
            premium_country_name: None,
            premium_city: None,
            vps_is_active: false,
            vps_data_flowing: false,
            vps_active_bps: 0,
            vps_last_handshake_secs: None,
            vps_active_conns: 0,
        }
    }
}

fn default_outbound_val() -> String {
    "proxy".to_string()
}

fn default_tun_stack() -> String {
    "mixed".to_string()
}

fn default_tun_mtu() -> u16 {
    1500
}

fn default_udp_timeout_secs() -> u32 {
    1200
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutingConfig {
    pub mode: String, // "tun" | "system_proxy" | "winpkfilter"
    pub split_tunneling: bool,
    #[serde(default = "default_true")]
    pub bypass_ru: bool,
    pub bypass_lan: bool,
    #[serde(default = "default_outbound_val")]
    pub default_outbound: String, // "proxy" (all except direct) | "direct" (only proxy list + direct exceptions)
    pub direct_domains: Vec<String>,
    pub proxy_domains: Vec<String>,
    #[serde(default)]
    pub direct_ips: Vec<String>,
    #[serde(default)]
    pub proxy_ips: Vec<String>,
    pub direct_processes: Vec<String>,
    #[serde(default)]
    pub proxy_processes: Vec<String>,
    pub remote_dns: String,
    pub direct_dns: String,
    pub local_mixed_port: u16,
    pub clash_api_port: u16,
    #[serde(default = "default_true")]
    pub tls_fragment: bool,
    #[serde(default)]
    pub kill_switch: bool,
    #[serde(default = "default_true")]
    pub block_ipv6: bool,
    #[serde(default = "default_true")]
    pub dns_leak_protect: bool,
    #[serde(default = "default_tun_stack")]
    pub tun_stack: String, // "gvisor" | "mixed" | "system"
    #[serde(default = "default_tun_mtu")]
    pub tun_mtu: u16, // 1500 (default/games) | 1400 | 1280 | 9000
    #[serde(default = "default_udp_timeout_secs")]
    pub udp_timeout_secs: u32, // UDP NAT idle timeout in seconds (default 1200 = 20m)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunningProcessInfo {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutingPreset {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default = "default_outbound_val")]
    pub default_outbound: String, // "proxy" | "direct"
    #[serde(default)]
    pub proxy_processes: Vec<String>,
    #[serde(default)]
    pub direct_processes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy_domains: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direct_domains: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy_ips: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direct_ips: Option<Vec<String>>,
    #[serde(default)]
    pub is_builtin: bool,
}

/// Splits domain/IP entries on commas, semicolons, or newlines, trims whitespace,
/// and removes empty or duplicate entries (case-insensitive).
fn parse_canonical_ip(raw: &str) -> Option<std::net::IpAddr> {
    if let Some(inner) = raw.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        match inner.parse::<std::net::IpAddr>() {
            Ok(ip @ std::net::IpAddr::V6(_)) => Some(ip),
            _ => None,
        }
    } else if raw.contains('[') || raw.contains(']') {
        None
    } else {
        raw.parse::<std::net::IpAddr>().ok()
    }
}

fn normalize_ip_or_cidr(s: &str) -> Option<String> {
    if let Some((ip_part, prefix_part)) = s.split_once('/') {
        let ip = parse_canonical_ip(ip_part)?;
        let prefix = prefix_part.parse::<u8>().ok()?;
        let valid_prefix = match ip {
            std::net::IpAddr::V4(_) => prefix <= 32,
            std::net::IpAddr::V6(_) => prefix <= 128,
        };
        if !valid_prefix {
            return None;
        }
        Some(format!("{}/{}", ip, prefix))
    } else {
        parse_canonical_ip(s).map(|ip| ip.to_string())
    }
}

pub fn normalize_routing_list(items: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for raw in items {
        for line in raw.split(['\n', '\r']) {
            // Strip inline `#` comments before whitespace tokenization so annotated lists never break sing-box ip_cidr
            let uncommented = line.split_once('#').map(|(a, _)| a).unwrap_or(line);
            for part in uncommented.split([',', ';', ' ', '\t']) {
                let trimmed = part.trim().trim_matches('"').trim();
                let Some(canonical) = normalize_ip_or_cidr(trimmed) else {
                    continue;
                };
                if seen.insert(canonical.clone()) {
                    out.push(canonical);
                }
            }
        }
    }
    out
}

/// Normalizes and deduplicates process/folder entries (case-insensitive, unified Windows slashes).
pub fn normalize_process_list(items: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for raw in items {
        let cleaned = raw.trim().trim_matches('"').trim();
        if cleaned.is_empty() {
            continue;
        }
        let mut normalized = if cleaned.contains('\\') || cleaned.contains('/') {
            cleaned.replace('/', "\\")
        } else {
            cleaned.to_string()
        };
        while normalized.len() > 3 && normalized.ends_with('\\') {
            normalized.pop();
        }
        let key = normalized.to_ascii_lowercase();
        if seen.insert(key) {
            out.push(normalized);
        }
    }
    out
}

/// Normalizes domain suffixes (strips `#` comments, http(s)://, credentials, paths, fragments, ports, wildcard `*.`),
/// converts IDN / Cyrillic domains (e.g. `.рф`, `*.рф`, `https://сайт.рф`) to ASCII Punycode via `url::Host::parse`,
/// rejects raw IPv4/IPv6/CIDR literals, and deduplicates exact entries (including `.tld` vs `tld`)
/// while preserving explicit subdomains (required for WinpkFilter DNS IP seeding).
pub fn normalize_domain_list(items: &[String]) -> Vec<String> {
    let mut cleaned_list: Vec<String> = Vec::new();
    let mut seen_bare = std::collections::HashSet::new();

    for raw in items {
        for line in raw.split(['\n', '\r']) {
            // Strip line comments (`# ...` at start of line or after whitespace) without cutting URL fragments mid-token
            let trimmed_line = line.trim();
            if trimmed_line.is_empty() || trimmed_line.starts_with('#') {
                continue;
            }
            let uncommented = trimmed_line
                .match_indices('#')
                .find(|&(idx, _)| {
                    idx > 0
                        && matches!(
                            trimmed_line.as_bytes()[idx - 1],
                            b' ' | b'\t' | b',' | b';'
                        )
                })
                .map(|(idx, _)| &trimmed_line[..idx])
                .unwrap_or(trimmed_line);
            for part in uncommented.split([',', ';', ' ', '\t']) {
                let mut s = part.trim().trim_matches('"').trim().to_lowercase();
                if s.is_empty() || s.starts_with('#') {
                    continue;
                }
                // Reject raw IPv4/IPv6/CIDR literals before stripping `/` or `:`
                let ip_candidate = s
                    .split_once('/')
                    .map(|(a, _)| a)
                    .unwrap_or(s.as_str())
                    .trim_matches(|c| c == '[' || c == ']');
                if ip_candidate.parse::<std::net::IpAddr>().is_ok() {
                    continue;
                }
                if let Some(rest) = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://")) {
                    s = rest.to_string();
                }
                if let Some((before_hash, _)) = s.split_once('#') {
                    s = before_hash.to_string();
                }
                if let Some((host, _)) = s.split_once('/') {
                    s = host.to_string();
                }
                if let Some((host, _)) = s.split_once('?') {
                    s = host.to_string();
                }
                if let Some((_, after_at)) = s.rsplit_once('@') {
                    s = after_at.to_string();
                }
                if let Some((host, _)) = s.split_once(':') {
                    s = host.to_string();
                }
                if let Some(rest) = s.strip_prefix("*.") {
                    s = rest.to_string();
                }
                // Strip trailing dots first, then preserve explicit TLD dot-prefix like ".ru" / ".xn--p1ai"
                let trimmed_end = s.trim_end_matches('.');
                let had_leading_dot = trimmed_end.starts_with('.');
                let bare_raw = trimmed_end.trim_start_matches('.');
                if bare_raw.is_empty() || bare_raw.contains(' ') {
                    continue;
                }
                let bare = if bare_raw.is_ascii() {
                    bare_raw.to_string()
                } else {
                    match url::Host::parse(bare_raw) {
                        Ok(url::Host::Domain(ascii_dom)) => ascii_dom,
                        _ => continue,
                    }
                };
                if bare.is_empty()
                    || bare.parse::<std::net::IpAddr>().is_ok()
                    || !bare
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.' || b == b'_')
                {
                    continue;
                }
                let final_dom = if had_leading_dot && !bare.contains('.') {
                    format!(".{}", bare)
                } else {
                    bare.clone()
                };
                if seen_bare.insert(bare) {
                    cleaned_list.push(final_dom);
                }
            }
        }
    }

    cleaned_list
}

/// Smart deduplication for a routing preset. Returns how many redundant/duplicate entries were removed.
pub fn normalize_routing_preset(preset: &mut RoutingPreset) -> usize {
    let before = preset.proxy_processes.len()
        + preset.direct_processes.len()
        + preset.proxy_domains.as_ref().map(|v| v.len()).unwrap_or(0)
        + preset.direct_domains.as_ref().map(|v| v.len()).unwrap_or(0)
        + preset.proxy_ips.as_ref().map(|v| v.len()).unwrap_or(0)
        + preset.direct_ips.as_ref().map(|v| v.len()).unwrap_or(0);

    preset.name = preset.name.trim().to_string();
    preset.proxy_processes = normalize_process_list(&preset.proxy_processes);
    preset.direct_processes = normalize_process_list(&preset.direct_processes);
    preset.proxy_domains = preset.proxy_domains.as_ref().map(|v| normalize_domain_list(v));
    preset.direct_domains = preset.direct_domains.as_ref().map(|v| normalize_domain_list(v));
    preset.proxy_ips = preset.proxy_ips.as_ref().map(|v| normalize_routing_list(v));
    preset.direct_ips = preset.direct_ips.as_ref().map(|v| normalize_routing_list(v));

    let after = preset.proxy_processes.len()
        + preset.direct_processes.len()
        + preset.proxy_domains.as_ref().map(|v| v.len()).unwrap_or(0)
        + preset.direct_domains.as_ref().map(|v| v.len()).unwrap_or(0)
        + preset.proxy_ips.as_ref().map(|v| v.len()).unwrap_or(0)
        + preset.direct_ips.as_ref().map(|v| v.len()).unwrap_or(0);

    before.saturating_sub(after)
}

pub fn normalize_routing_config(cfg: &mut RoutingConfig) {
    // Российские сайты и IP мимо VPN — встроенная внутренняя функция клиента
    cfg.bypass_ru = true;
    cfg.proxy_processes = normalize_process_list(&cfg.proxy_processes);
    cfg.direct_processes = normalize_process_list(&cfg.direct_processes);
    cfg.direct_domains = normalize_domain_list(&cfg.direct_domains);
    cfg.proxy_domains = normalize_domain_list(&cfg.proxy_domains);
    cfg.direct_ips = normalize_routing_list(&cfg.direct_ips);
    cfg.proxy_ips = normalize_routing_list(&cfg.proxy_ips);
}

pub fn default_routing_presets() -> Vec<RoutingPreset> {
    Vec::new()
}

impl Default for RoutingConfig {
    fn default() -> Self {
        Self {
            mode: "tun".to_string(),
            split_tunneling: true,
            bypass_ru: true,
            bypass_lan: true,
            default_outbound: "proxy".to_string(),
            direct_domains: vec![
                ".ru".to_string(),
                ".su".to_string(),
                ".xn--p1ai".to_string(), // .рф
                "yandex.ru".to_string(),
                "yandex.net".to_string(),
                "yandex.com".to_string(),
                "yastatic.net".to_string(),
                "vk.com".to_string(),
                "userapi.com".to_string(),
                "vkuser.net".to_string(),
                "vkuservideo.net".to_string(),
                "vk-cdn.net".to_string(),
                "mycdn.me".to_string(),
                "gosuslugi.ru".to_string(),
                "gu-st.ru".to_string(),
                "sberbank.ru".to_string(),
                "sberbank.com".to_string(),
                "tbank.ru".to_string(),
                "ozon.ru".to_string(),
                "ozone.ru".to_string(),
                "ozonusercontent.com".to_string(),
                "ozon.st".to_string(),
                "ozon.com".to_string(),
                "wildberries.ru".to_string(),
                "wbstatic.net".to_string(),
                "wbbasket.ru".to_string(),
                "steamcontent.com".to_string(),
                "steamserver.net".to_string(),
            ],
            proxy_domains: vec![
                "youtube.com".to_string(),
                "googlevideo.com".to_string(),
                "discord.com".to_string(),
                "discordapp.com".to_string(),
                "discord.gg".to_string(),
                "openai.com".to_string(),
                "chatgpt.com".to_string(),
                "instagram.com".to_string(),
                "x.com".to_string(),
                "twitter.com".to_string(),
            ],
            direct_processes: vec![],
            proxy_processes: vec![],
            direct_ips: vec![],
            proxy_ips: vec![],
            remote_dns: "https://1.1.1.1/dns-query".to_string(),
            direct_dns: "77.88.8.8".to_string(),
            local_mixed_port: 2080,
            clash_api_port: 9090,
            tls_fragment: true,
            kill_switch: false,
            block_ipv6: true,
            dns_leak_protect: true,
            tun_stack: default_tun_stack(),
            tun_mtu: default_tun_mtu(),
            udp_timeout_secs: default_udp_timeout_secs(),
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_lang() -> String {
    "ru".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgePairPreset {
    pub id: String,
    pub name: String,
    pub entry_profile_id: String,
    pub exit_profile_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeClientConfig {
    pub id: String,
    pub name: String,
    pub protocol: String,
    pub entry_host: String,
    #[serde(default = "default_ssh_port_u16")]
    pub entry_ssh_port: u16,
    #[serde(default = "default_root_user")]
    pub entry_username: String,
    pub listen_port: u16,
    pub exit_profile_id: String,
    pub exit_profile_name: String,
    pub exit_server: String,
    pub exit_protocol: String,
    pub config_format: String,
    pub config_text: String,
    pub uri: String,
    pub service_name: String,
    pub runtime: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BridgeConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub entry_profile_id: Option<String>,
    #[serde(default)]
    pub exit_profile_id: Option<String>,
    #[serde(default)]
    pub saved_pairs: Vec<BridgePairPreset>,
    #[serde(default)]
    pub client_configs: Vec<BridgeClientConfig>,
    #[serde(default)]
    pub last_entry_host: Option<String>,
    #[serde(default)]
    pub last_entry_ssh_port: Option<u16>,
    #[serde(default)]
    pub last_entry_username: Option<String>,
    #[serde(default)]
    pub last_entry_protocol: Option<String>,
    #[serde(default)]
    pub last_exit_host: Option<String>,
    #[serde(default)]
    pub last_exit_ssh_port: Option<u16>,
    #[serde(default)]
    pub last_exit_username: Option<String>,
    #[serde(default)]
    pub last_exit_protocol: Option<String>,
}

fn default_ssh_port_u16() -> u16 {
    22
}

fn default_root_user() -> String {
    "root".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppPersistentState {
    pub profiles: Vec<VpnProfile>,
    pub selected_profile_id: Option<String>,
    pub routing: RoutingConfig,
    #[serde(default = "default_routing_presets")]
    pub routing_presets: Vec<RoutingPreset>,
    #[serde(default)]
    pub deleted_builtin_preset_ids: Vec<String>,
    #[serde(default)]
    pub active_preset_id: Option<String>,
    pub saved_vps: Option<VpsCredentials>,
    #[serde(default)]
    pub autostart: bool,
    #[serde(default)]
    pub start_minimized: bool,
    #[serde(default = "default_true")]
    pub close_to_tray: bool,
    #[serde(default)]
    pub auto_connect: bool,
    #[serde(default = "default_true")]
    pub kill_external_vpn_on_connect: bool,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default)]
    pub auto_install_updates: bool,
    #[serde(default = "default_lang")]
    pub language: String,
    #[serde(default)]
    pub window_width: Option<f64>,
    #[serde(default)]
    pub window_height: Option<f64>,
    #[serde(default)]
    pub window_maximized: Option<bool>,
    #[serde(default)]
    pub window_x: Option<i32>,
    #[serde(default)]
    pub window_y: Option<i32>,
    #[serde(default)]
    pub sidebar_expanded: bool,
    #[serde(default = "default_window_scale")]
    pub window_scale: f64,
    #[serde(default = "default_true")]
    pub passive_telemetry_enabled: bool,
    #[serde(default)]
    pub bridge: BridgeConfig,
    #[serde(default)]
    pub premium: PremiumSubscriptionState,
}

fn default_window_scale() -> f64 {
    1.0
}

impl Default for AppPersistentState {
    fn default() -> Self {
        Self {
            profiles: vec![],
            selected_profile_id: None,
            routing: RoutingConfig::default(),
            routing_presets: default_routing_presets(),
            deleted_builtin_preset_ids: vec![],
            active_preset_id: None,
            saved_vps: None,
            autostart: false,
            start_minimized: false,
            close_to_tray: true,
            auto_connect: false,
            kill_external_vpn_on_connect: true,
            auto_check_updates: true,
            auto_install_updates: false,
            language: "ru".to_string(),
            window_width: None,
            window_height: None,
            window_maximized: None,
            window_x: None,
            window_y: None,
            sidebar_expanded: false,
            window_scale: 1.0,
            passive_telemetry_enabled: true,
            bridge: BridgeConfig::default(),
            premium: PremiumSubscriptionState::default(),
        }
    }
}

fn default_vless_port() -> u16 {
    443
}

fn default_reality_sni() -> String {
    "www.microsoft.com".to_string()
}

fn default_ss_port() -> u16 {
    8388
}

fn default_ss_method() -> String {
    "2022-blake3-aes-128-gcm".to_string()
}

fn default_shadowtls_port() -> u16 {
    8443
}

fn default_vless_ws_port() -> u16 {
    2096
}

fn default_webrtc_port() -> u16 {
    3478
}

fn default_awg_port() -> u16 {
    51820
}

fn default_awg_hop_ports() -> String {
    "20000:65000".to_string()
}

fn default_awg2_port() -> u16 {
    51821
}

fn default_wg_port() -> u16 {
    51820
}

pub fn is_hydra_protocol(proto: &str) -> bool {
    let p = proto.trim().to_lowercase();
    p == "enigma_v2" || p == "hydra" || p == "enigma2"
}

pub fn is_veil_protocol(proto: &str) -> bool {
    let p = proto.trim().to_lowercase();
    p == "veil" || p == "veil_quic"
}

pub fn is_obscure_protocol(proto: &str) -> bool {
    let p = proto.trim().to_lowercase();
    p == "obscure" || p == "obscure_h2" || p == "obscure_split"
}

pub fn is_veil_family_protocol(proto: &str) -> bool {
    is_veil_protocol(proto) || is_obscure_protocol(proto)
}

pub fn is_awg_protocol(proto: &str) -> bool {
    let p = proto.trim().to_lowercase();
    p == "amneziawg"
        || p == "awg"
        || p == "awg2"
        || p == "awg_quic"
        || p == "awg_vless"
        || p == "amneziawg2"
        || p == "amnezia31"
        || p == "awg3"
        || p == "wireguard"
        || p == "wg"
        || p == "enigma"
        || p == "enigma_v2"
        || p == "enigma2"
        || p == "hydra"
}

/// Strip surrounding `[...]` from IPv6 literals and trim whitespace.
pub fn strip_ip_brackets(host: &str) -> String {
    host.trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim()
        .to_string()
}

/// Returns true if `host` parses as an IPv6 address (with or without brackets).
pub fn is_ipv6_host(host: &str) -> bool {
    let clean = strip_ip_brackets(host);
    clean.parse::<std::net::Ipv6Addr>().is_ok()
}

/// Formats `host` and `port` as `[ipv6]:port` for IPv6 literals or `host:port` otherwise.
pub fn format_host_port(host: &str, port: u16) -> String {
    let clean = strip_ip_brackets(host);
    if clean.parse::<std::net::Ipv6Addr>().is_ok() {
        format!("[{}]:{}", clean, port)
    } else {
        format!("{}:{}", clean, port)
    }
}

/// Formats host for URL authority (brackets IPv6 literals without port).
pub fn format_url_host(host: &str) -> String {
    let clean = strip_ip_brackets(host);
    if clean.parse::<std::net::Ipv6Addr>().is_ok() {
        format!("[{}]", clean)
    } else {
        clean
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VpsCredentials {
    pub host: String,
    pub ssh_port: u16,
    pub username: String,
    pub password: String,
    #[serde(default = "default_vless_port")]
    pub vless_port: u16,
    #[serde(default = "default_hy2_port")]
    pub hy2_port: u16,
    #[serde(default = "default_tuic_port")]
    pub tuic_port: u16,
    #[serde(default = "default_ss_port")]
    pub ss_port: u16,
    #[serde(default = "default_ss_method")]
    pub ss_method: String,
    #[serde(default = "default_awg_port")]
    pub awg_port: u16,
    #[serde(default = "default_awg_hop_ports")]
    pub awg_hop_ports: String,
    #[serde(default)]
    pub awg_jc: Option<u16>,
    #[serde(default)]
    pub awg_jmin: Option<u16>,
    #[serde(default)]
    pub awg_jmax: Option<u16>,
    #[serde(default)]
    pub awg_s1: Option<u16>,
    #[serde(default)]
    pub awg_s2: Option<u16>,
    #[serde(default)]
    pub awg_s3: Option<u16>,
    #[serde(default)]
    pub awg_s4: Option<u16>,
    #[serde(default)]
    pub awg_h1: Option<String>,
    #[serde(default)]
    pub awg_h2: Option<String>,
    #[serde(default)]
    pub awg_h3: Option<String>,
    #[serde(default)]
    pub awg_h4: Option<String>,
    #[serde(default)]
    pub awg_i1: Option<String>,
    #[serde(default)]
    pub awg_i2: Option<String>,
    #[serde(default)]
    pub awg_i3: Option<String>,
    #[serde(default)]
    pub awg_i4: Option<String>,
    #[serde(default)]
    pub awg_header_protection_key: Option<String>,
    #[serde(default)]
    pub awg_rekey_after_time: Option<String>,
    #[serde(default)]
    pub awg_rekey_timeout: Option<String>,
    #[serde(default)]
    pub awg_reject_after_time: Option<String>,
    #[serde(default)]
    pub awg_keepalive_timeout: Option<String>,
    #[serde(default)]
    pub awg_max_handshake_attempts: Option<String>,
    #[serde(default)]
    pub awg_random_trailers: Option<bool>,
    #[serde(default)]
    pub awg_disable_cookies: Option<bool>,
    #[serde(default)]
    pub awg_persistent_keepalive: Option<String>,
    #[serde(default)]
    pub awg_port_probing: Option<bool>,
    #[serde(default)]
    pub deploy_awg2: bool,
    #[serde(default = "default_awg2_port")]
    pub awg2_port: u16,
    #[serde(default)]
    pub deploy_wg: bool,
    #[serde(default = "default_wg_port")]
    pub wg_port: u16,
    #[serde(default = "default_awg_hop_ports")]
    pub awg2_hop_ports: String,
    #[serde(default)]
    pub awg2_jc: Option<u16>,
    #[serde(default)]
    pub awg2_jmin: Option<u16>,
    #[serde(default)]
    pub awg2_jmax: Option<u16>,
    #[serde(default)]
    pub awg2_s1: Option<u16>,
    #[serde(default)]
    pub awg2_s2: Option<u16>,
    #[serde(default)]
    pub awg2_h1: Option<String>,
    #[serde(default)]
    pub awg2_h2: Option<String>,
    #[serde(default)]
    pub awg2_h3: Option<String>,
    #[serde(default)]
    pub awg2_h4: Option<String>,
    #[serde(default = "default_sni")]
    pub sni: String,
    #[serde(default = "default_reality_sni")]
    pub reality_sni: String,
    #[serde(default = "default_true")]
    pub deploy_vless: bool,
    #[serde(default = "default_true")]
    pub deploy_hy2: bool,
    #[serde(default)]
    pub deploy_tuic: bool,
    #[serde(default)]
    pub deploy_ss: bool,
    #[serde(default)]
    pub deploy_awg: bool,
    #[serde(default)]
    pub deploy_ssh: bool,
    #[serde(default)]
    pub deploy_shadowtls: bool,
    #[serde(default = "default_shadowtls_port")]
    pub shadowtls_port: u16,
    #[serde(default = "default_reality_sni")]
    pub shadowtls_sni: String,
    #[serde(default)]
    pub deploy_vless_ws: bool,
    #[serde(default = "default_vless_ws_port")]
    pub vless_ws_port: u16,
    #[serde(default)]
    pub cdn_domain: Option<String>,
    #[serde(default)]
    pub deploy_webrtc: bool,
    #[serde(default = "default_webrtc_port")]
    pub webrtc_port: u16,
    #[serde(default)]
    pub deploy_awg_quic: bool,
    #[serde(default = "default_true")]
    pub deploy_awg_vless: bool,
    #[serde(default)]
    pub deploy_enigma: bool,
    #[serde(default = "default_enigma_port")]
    pub enigma_port: u16,
    #[serde(default = "default_awg_hop_ports")]
    pub enigma_hop_ports: String,
    #[serde(default)]
    pub deploy_hydra: bool,
    #[serde(default = "default_hydra_port")]
    pub hydra_port: u16,
    #[serde(default = "default_reality_sni")]
    pub hydra_sni: String,
    #[serde(default)]
    pub hydra_relay_url: Option<String>,
    #[serde(default)]
    pub deploy_veil: bool,
    #[serde(default = "default_veil_port")]
    pub veil_port: u16,
    #[serde(default = "default_veil_sni")]
    pub veil_sni: String,
    #[serde(default)]
    pub veil_domain: Option<String>,
    #[serde(default)]
    pub veil_facade_url: Option<String>,
    #[serde(default)]
    pub veil_quic_obfs: bool,
    #[serde(default)]
    pub deploy_obscure: bool,
    #[serde(default = "default_obscure_port")]
    pub obscure_port: u16,
    #[serde(default = "default_veil_sni")]
    pub obscure_sni: String,
    #[serde(default = "default_obscure_mode")]
    pub obscure_mode: String,
    #[serde(default)]
    pub obscure_relay_url: Option<String>,
    #[serde(default)]
    pub use_ipv6: bool,
    #[serde(default)]
    pub ipv6_host: Option<String>,
    #[serde(default = "default_true")]
    pub enable_ipv6_tunnel: bool,
    #[serde(default)]
    pub enable_salamander: bool,
    #[serde(default)]
    pub enable_port_hopping: bool,
    #[serde(default)]
    pub enable_ufw: bool,
    #[serde(default)]
    pub block_ru_on_vps: bool,
    #[serde(default = "default_ssh_auth_mode")]
    pub ssh_auth_mode: String,
    #[serde(default)]
    pub ssh_private_key: String,
    #[serde(default)]
    pub has_saved_ssh_key: bool,
    #[serde(default)]
    pub ssh_key_passphrase: String,
    #[serde(default)]
    pub setup_ssh_key_on_deploy: bool,
    #[serde(default)]
    pub disable_ssh_password_auth: bool,
    #[serde(default)]
    pub disable_qemu_agent: bool,
    #[serde(default)]
    pub ssh_proxy: String, // Optional local SOCKS5/HTTP proxy e.g. "127.0.0.1:10808"
}

impl VpsCredentials {
    /// Return a UI-safe copy with SSH private keys and passwords stripped so they are
    /// never hydrated into WebView/React memory across windows.
    pub fn redacted_for_ui(&self) -> Self {
        let mut out = self.clone();
        out.has_saved_ssh_key = !self.ssh_private_key.trim().is_empty() || self.has_saved_ssh_key;
        out.ssh_private_key = String::new();
        out.password = String::new();
        out.ssh_key_passphrase = String::new();
        out
    }
}

fn default_ssh_auth_mode() -> String {
    "password".to_string()
}

fn default_hy2_port() -> u16 {
    8443
}

fn default_tuic_port() -> u16 {
    8444
}

fn default_sni() -> String {
    "www.bing.com".to_string()
}

fn default_enigma_port() -> u16 {
    0
}

fn default_hydra_port() -> u16 {
    2053
}

fn default_veil_port() -> u16 {
    2083
}

fn default_obscure_port() -> u16 {
    2087
}

fn default_veil_sni() -> String {
    "www.microsoft.com".to_string()
}

fn default_obscure_mode() -> String {
    "h2".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VpnStatus {
    pub connected: bool,
    pub active_profile_id: Option<String>,
    pub active_profile_name: Option<String>,
    pub active_protocol: Option<String>,
    pub mode: String,
    pub split_tunneling: bool,
    pub up_bytes: u64,
    pub down_bytes: u64,
    pub up_speed: u64,
    pub down_speed: u64,
    pub singbox_installed: bool,
    pub singbox_version: String,
    pub singbox_path: String,
    pub logs: Vec<String>,
    #[serde(default)]
    pub log_seq: u64,
    #[serde(default)]
    pub active_port: Option<u16>,
    #[serde(default)]
    pub active_listen_port: Option<u16>,
    #[serde(default)]
    pub port_hunting_status: Option<String>,
    #[serde(default)]
    pub is_handshaking: bool,
    #[serde(default)]
    pub handshake_status: Option<String>,
    #[serde(default)]
    pub is_connecting: bool,
    #[serde(default)]
    pub enigma_rotor_info: Option<String>,
    #[serde(default)]
    pub veil_transport_info: Option<String>,
    #[serde(default)]
    pub bridge_active: bool,
    #[serde(default)]
    pub bridge_entry_profile_id: Option<String>,
    #[serde(default)]
    pub bridge_entry_name: Option<String>,
    #[serde(default)]
    pub bridge_exit_name: Option<String>,
    #[serde(default)]
    pub bridge_entry_protocol: Option<String>,
    #[serde(default)]
    pub bridge_exit_protocol: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortProbeResult {
    pub port: u16,
    pub reachable: bool,
    pub latency_ms: Option<u32>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeployResult {
    pub success: bool,
    pub message: String,
    pub created_profiles: Vec<VpnProfile>,
    pub new_ssh_port: Option<u16>,
    #[serde(default)]
    pub container_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VpsContainerInfo {
    pub id: String,
    pub name: String,
    pub runtime: String, // "docker" | "systemd"
    pub status: String,  // "running" | "stopped" | "unknown"
    pub created_at: String,
    pub protocols: Vec<String>,
    pub ports: Vec<u16>,
    pub client_count: usize,
    #[serde(default)]
    pub is_legacy: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VpsMultiProtocolGroup {
    pub id: String,
    pub name: String,
    pub container_id: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub protocols: Vec<String>,
    #[serde(default)]
    pub profile_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VpsSshKeyInfo {
    pub key_type: String,
    pub comment: String,
    pub preview: String,
    pub public_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneratedSshKeyPair {
    pub private_key: String,
    pub public_key: String,
    pub fingerprint: String,
    pub key_type: String,
    pub comment: String,
    pub encrypted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VpsSshLoginEntry {
    pub timestamp: String,
    pub method: String,
    pub user: String,
    pub ip: String,
    #[serde(default)]
    pub key_fingerprint: String,
    #[serde(default)]
    pub suspicious: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileKeyCheckItem {
    pub name: String,
    pub protocol: String,
    pub server: String,
    pub port: u16,
    pub credentials_ok: bool,
    #[serde(default)]
    pub credentials_error: Option<String>,
    #[serde(default)]
    pub reachable: Option<bool>,
    #[serde(default)]
    pub latency_ms: Option<u32>,
    #[serde(default)]
    pub route_used: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileKeyVerificationResult {
    pub format_ok: bool,
    #[serde(default)]
    pub format_error: Option<String>,
    pub all_credentials_ok: bool,
    pub any_reachable: bool,
    pub all_reachable: bool,
    pub items: Vec<ProfileKeyCheckItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalVpnReport {
    pub detected: bool,
    #[serde(default)]
    pub clients: Vec<String>,
    #[serde(default)]
    pub adapters: Vec<String>,
    #[serde(default)]
    pub proxy_ports: Vec<u16>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KillExternalVpnResult {
    #[serde(default)]
    pub killed: Vec<String>,
    #[serde(default)]
    pub failed: Vec<String>,
    pub remaining: ExternalVpnReport,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VpsTrafficFilterConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub enable_kernel_ipset: bool,
    #[serde(default = "default_true")]
    pub enable_geoip: bool,
    #[serde(default = "default_true")]
    pub enable_domains: bool,
    #[serde(default)]
    pub allow_domains: Vec<String>,
    #[serde(default)]
    pub allow_ips: Vec<String>,
    #[serde(default)]
    pub custom_block_domains: Vec<String>,
    #[serde(default)]
    pub custom_block_ips: Vec<String>,
}

impl Default for VpsTrafficFilterConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            enable_kernel_ipset: true,
            enable_geoip: true,
            enable_domains: true,
            allow_domains: vec![],
            allow_ips: vec![],
            custom_block_domains: vec![],
            custom_block_ips: vec![],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VpsTrafficFilterStatus {
    pub config: VpsTrafficFilterConfig,
    #[serde(default)]
    pub ipset_available: bool,
    #[serde(default)]
    pub ipset_v4_entries: u32,
    #[serde(default)]
    pub ipset_v6_entries: u32,
    #[serde(default)]
    pub ipset_allow_v4_entries: u32,
    #[serde(default)]
    pub ipset_allow_v6_entries: u32,
    #[serde(default)]
    pub iptables_v4_active: bool,
    #[serde(default)]
    pub iptables_v6_active: bool,
    #[serde(default)]
    pub geoip_srs_present: bool,
    #[serde(default)]
    pub geoip_srs_size: u64,
    #[serde(default)]
    pub singbox_containers_total: u32,
    #[serde(default)]
    pub singbox_containers_filtered: u32,
    #[serde(default)]
    pub veil_services_total: u32,
    #[serde(default)]
    pub veil_services_filtered: u32,
    #[serde(default)]
    pub zone_updated_at: String,
    #[serde(default)]
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VpsTrafficFilterCheckResult {
    pub target: String,
    #[serde(default)]
    pub resolved_ips: Vec<String>,
    #[serde(default)]
    pub matched_allow_domain: bool,
    #[serde(default)]
    pub matched_block_domain: bool,
    #[serde(default)]
    pub matched_ipset_allow: bool,
    #[serde(default)]
    pub matched_ipset_block: bool,
    pub verdict: String,
    pub details: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VpsAdminState {
    pub containers: Vec<VpsContainerInfo>,
    pub profiles: Vec<VpnProfile>,
    #[serde(default)]
    pub multi_groups: Vec<VpsMultiProtocolGroup>,
    #[serde(default)]
    pub anti_sleep_enabled: bool,
    #[serde(default)]
    pub ufw_enabled: bool,
    #[serde(default)]
    pub block_ru_enabled: bool,
    #[serde(default = "default_true")]
    pub ssh_password_auth_enabled: bool,
    #[serde(default)]
    pub ssh_authorized_keys: Vec<VpsSshKeyInfo>,
    #[serde(default)]
    pub qemu_agent_active: Option<bool>,
    #[serde(default)]
    pub ssh_recent_logins: Vec<VpsSshLoginEntry>,
    #[serde(default)]
    pub ssh_security_warnings: Vec<String>,
    #[serde(default)]
    pub detected_ipv4: Option<String>,
    #[serde(default)]
    pub detected_ipv6: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VpsConsoleExecResult {
    pub stdout: String,
    pub exit_code: i32,
    pub cwd: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VpsLiveProfileTarget {
    pub key: String,
    pub protocol: String,
    pub port: u16,
    #[serde(default)]
    pub awg_local_address: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VpsLiveProfileStat {
    pub key: String,
    pub total_up_bytes: u64,
    pub total_down_bytes: u64,
    pub vps_is_active: bool,
    pub vps_data_flowing: bool,
    pub vps_active_bps: u64,
    pub vps_last_handshake_secs: Option<u64>,
    pub vps_active_conns: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplaceVpsIpResult {
    pub success: bool,
    pub old_host: String,
    pub new_host: String,
    pub updated_profiles: usize,
    pub updated_bridge_configs: usize,
    pub updated_saved_vps: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_name: String,
    pub release_notes: String,
    pub published_at: Option<String>,
    pub html_url: String,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size: Option<u64>,
    pub repo_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeedTestServiceCheck {
    pub name: String,
    pub host: String,
    pub port: u16,
    pub reachable: bool,
    pub latency_ms: Option<u32>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeedTestProgressEvent {
    pub phase: String,
    pub progress_pct: u8,
    pub ping_samples_ms: Vec<f64>,
    pub ping_min_ms: Option<f64>,
    pub ping_avg_ms: Option<f64>,
    pub ping_max_ms: Option<f64>,
    pub jitter_ms: Option<f64>,
    pub packet_loss_pct: Option<f64>,
    pub vps_rtt_ms: Option<u32>,
    pub download_samples_mbps: Vec<f64>,
    pub download_current_mbps: Option<f64>,
    pub download_min_mbps: Option<f64>,
    pub download_avg_mbps: Option<f64>,
    pub download_max_mbps: Option<f64>,
    pub download_bytes: u64,
    pub upload_samples_mbps: Vec<f64>,
    pub upload_current_mbps: Option<f64>,
    pub upload_min_mbps: Option<f64>,
    pub upload_avg_mbps: Option<f64>,
    pub upload_max_mbps: Option<f64>,
    pub upload_bytes: u64,
    pub external_ip: Option<String>,
    pub country: Option<String>,
    pub city: Option<String>,
    pub isp: Option<String>,
    pub colo: Option<String>,
    pub ipv6_reachable: Option<bool>,
    pub route_used: String,
    pub services: Vec<SpeedTestServiceCheck>,
    pub elapsed_ms: u64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetrySessionRecord {
    pub id: String,
    pub profile_id: String,
    pub profile_name: String,
    pub protocol: String,
    pub server: String,
    pub port: u16,
    #[serde(default)]
    pub mimic_mode: Option<String>,
    pub network_mode: String,
    pub started_at: String,
    #[serde(default)]
    pub ended_at: Option<String>,
    pub duration_secs: u64,
    #[serde(default)]
    pub handshake_ms: Option<u64>,
    pub handshake_ok: bool,
    pub disconnect_reason: String,
    pub up_bytes: u64,
    pub down_bytes: u64,
    pub peak_up_bps: u64,
    pub peak_down_bps: u64,
    #[serde(default)]
    pub avg_active_up_bps: Option<u64>,
    #[serde(default)]
    pub avg_active_down_bps: Option<u64>,
    #[serde(default)]
    pub ping_samples_ms: Vec<u32>,
    #[serde(default)]
    pub ping_min_ms: Option<u32>,
    #[serde(default)]
    pub ping_avg_ms: Option<f64>,
    #[serde(default)]
    pub ping_p95_ms: Option<u32>,
    #[serde(default)]
    pub ping_max_ms: Option<u32>,
    #[serde(default)]
    pub jitter_ms: Option<f64>,
    pub probes_ok: u32,
    pub probes_fail: u32,
    pub stalls_count: u32,
    #[serde(default)]
    pub enigma_handshakes: Option<u64>,
    #[serde(default)]
    pub enigma_decoys: Option<u64>,
    #[serde(default)]
    pub enigma_packets_tx: Option<u64>,
    #[serde(default)]
    pub enigma_packets_rx: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeedTestHistoryRecord {
    pub id: String,
    pub timestamp: String,
    #[serde(default)]
    pub profile_id: Option<String>,
    pub profile_name: String,
    pub protocol: String,
    pub route_used: String,
    pub quick_only: bool,
    #[serde(default)]
    pub ping_min_ms: Option<f64>,
    #[serde(default)]
    pub ping_avg_ms: Option<f64>,
    #[serde(default)]
    pub ping_max_ms: Option<f64>,
    #[serde(default)]
    pub jitter_ms: Option<f64>,
    #[serde(default)]
    pub packet_loss_pct: Option<f64>,
    #[serde(default)]
    pub vps_rtt_ms: Option<u32>,
    #[serde(default)]
    pub download_avg_mbps: Option<f64>,
    #[serde(default)]
    pub download_max_mbps: Option<f64>,
    #[serde(default)]
    pub upload_avg_mbps: Option<f64>,
    #[serde(default)]
    pub upload_max_mbps: Option<f64>,
    #[serde(default)]
    pub colo: Option<String>,
    #[serde(default)]
    pub external_ip: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryProtocolSummary {
    pub protocol: String,
    pub sessions_count: u32,
    pub total_duration_secs: u64,
    #[serde(default)]
    pub handshake_success_pct: Option<f64>,
    #[serde(default)]
    pub avg_handshake_ms: Option<u64>,
    pub total_up_bytes: u64,
    pub total_down_bytes: u64,
    #[serde(default)]
    pub peak_down_mbps: Option<f64>,
    #[serde(default)]
    pub avg_active_down_mbps: Option<f64>,
    #[serde(default)]
    pub peak_up_mbps: Option<f64>,
    #[serde(default)]
    pub avg_active_up_mbps: Option<f64>,
    #[serde(default)]
    pub avg_ping_ms: Option<f64>,
    #[serde(default)]
    pub p95_ping_ms: Option<u32>,
    #[serde(default)]
    pub avg_jitter_ms: Option<f64>,
    #[serde(default)]
    pub packet_loss_pct: Option<f64>,
    pub stalls_total: u32,
    pub speedtest_count: u32,
    #[serde(default)]
    pub speedtest_avg_down_mbps: Option<f64>,
    #[serde(default)]
    pub speedtest_avg_up_mbps: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TelemetryStore {
    #[serde(default)]
    pub sessions: Vec<TelemetrySessionRecord>,
    #[serde(default)]
    pub speedtests: Vec<SpeedTestHistoryRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryReportResponse {
    pub enabled: bool,
    #[serde(default)]
    pub active_session: Option<TelemetrySessionRecord>,
    pub summaries: Vec<TelemetryProtocolSummary>,
    pub sessions: Vec<TelemetrySessionRecord>,
    pub speedtests: Vec<SpeedTestHistoryRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PremiumPlan {
    pub id: String,
    pub name: String,
    pub price: String,
    #[serde(default)]
    pub old_price: String,
    #[serde(default)]
    pub discount_pct: u8,
    pub period: String,
    #[serde(default)]
    pub duration_days: u32,
    #[serde(default = "default_premium_max_devices")]
    pub max_devices: u32,
    #[serde(default)]
    pub badge: String,
    #[serde(default)]
    pub features: Vec<String>,
}

fn default_premium_max_devices() -> u32 {
    1
}

fn format_rub_price(amount: u32) -> String {
    let s = amount.to_string();
    let mut out = String::with_capacity(s.len() + 4);
    for (idx, ch) in s.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(' ');
        }
        out.push(ch);
    }
    let formatted: String = out.chars().rev().collect();
    format!("{} ₽", formatted)
}

fn format_devices_ru(count: u32) -> String {
    match count {
        1 => "1 устройство".to_string(),
        2..=4 => format!("{} устройства", count),
        _ => format!("{} устройств", count),
    }
}

pub fn default_premium_plans() -> Vec<PremiumPlan> {
    let tiers: [(u32, u32); 4] = [(1, 100), (3, 150), (5, 200), (7, 250)];
    let periods: [(&str, &str, u32, u32, u8, &str); 3] = [
        ("1m", "1 месяц", 1, 30, 0, ""),
        ("3m", "3 месяца", 3, 90, 10, "Популярный • -10%"),
        ("6m", "6 месяцев", 6, 180, 20, "Выгодно -20%"),
    ];
    let mut plans = Vec::with_capacity(12);
    for (devices, monthly_rub) in tiers {
        let dev_label = format_devices_ru(devices);
        for (p_code, p_name, months, days, discount_pct, badge) in periods {
            let full_rub = monthly_rub * months;
            let final_rub = (full_rub * (100 - discount_pct as u32) + 50) / 100;
            plans.push(PremiumPlan {
                id: format!("plan_{}d_{}", devices, p_code),
                name: p_name.to_string(),
                price: format_rub_price(final_rub),
                old_price: if discount_pct > 0 {
                    format_rub_price(full_rub)
                } else {
                    String::new()
                },
                discount_pct,
                period: format!("{} дней • {}", days, dev_label),
                duration_days: days,
                max_devices: devices,
                badge: badge.to_string(),
                features: vec![
                    format!("Тариф на {}", dev_label),
                    "Протокол Veil Hybrid (QUIC / H3)".to_string(),
                    "Высокая скорость без лимита трафика".to_string(),
                ],
            });
        }
    }
    plans
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PremiumDeviceInfo {
    pub device_id: String,
    #[serde(default)]
    pub device_name: String,
    #[serde(default)]
    pub platform: String,
    #[serde(default)]
    pub first_seen_at: String,
    #[serde(default)]
    pub last_seen_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PremiumServerPublic {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub country_code: String,
    #[serde(default)]
    pub country_name: String,
    #[serde(default)]
    pub city: String,
    #[serde(default = "default_true")]
    pub online: bool,
    #[serde(default)]
    pub load_percent: u8,
    #[serde(default)]
    pub priority: i32,
    #[serde(default)]
    pub protocols: Vec<String>,
    #[serde(default)]
    pub ping_ms: Option<u32>,
    #[serde(default)]
    pub ping_host: Option<String>,
    #[serde(default)]
    pub ping_port: Option<u16>,
}

/// Safe metadata-only view of a Premium VPN profile exposed to the frontend UI.
/// Never includes server IP, port, password, UUID, keybook, or raw URI.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PremiumProfileSafeView {
    pub id: String,
    pub name: String,
    pub protocol: String,
    #[serde(default)]
    pub server_id: String,
    #[serde(default)]
    pub country_code: String,
    #[serde(default)]
    pub country_name: String,
    #[serde(default)]
    pub city: String,
}

/// Official central NeuroVeil Premium API hosted on Cloudflare Workers + D1.
pub const DEFAULT_PREMIUM_API_URL: &str = "https://api.neuroveil.net";

/// Ordered list of official Premium API endpoints (primary + optional future mirrors).
/// Used transparently by the client without requiring users to enter any API URL.
pub const PREMIUM_API_FALLBACK_URLS: &[&str] = &[DEFAULT_PREMIUM_API_URL];

/// Unique built-in client sync token shared between the official NeuroVeil VPN client
/// and the Premium API deployed on api.neuroveil.net (`CLIENT_TOKEN` / `X-Client-Token`).
pub const PREMIUM_CLIENT_APP_TOKEN: &str =
    "nv_cli_9d38109c164137dc90f8b9dde799daa7a56646b726411e47a85e7527459d2d8b";

/// Single activated Premium subscription entry (supports multiple concurrent subscriptions).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PremiumSubscriptionEntry {
    pub id: String,
    #[serde(default)]
    pub api_url: String,
    #[serde(default)]
    pub subscription_key: String,
    #[serde(default)]
    pub key_masked: String,
    #[serde(default = "default_premium_status")]
    pub status: String, // "active" | "expired" | "revoked" | "none"
    #[serde(default)]
    pub plan_name: String,
    #[serde(default)]
    pub expires_at: String,
    #[serde(default)]
    pub expires_ts: i64,
    #[serde(default)]
    pub days_left: u32,
    #[serde(default)]
    pub max_devices: u32,
    #[serde(default)]
    pub used_devices: u32,
    #[serde(default)]
    pub devices: Vec<PremiumDeviceInfo>,
    #[serde(default)]
    pub last_sync_at: String,
    #[serde(default)]
    pub is_trial: bool,
    #[serde(default)]
    pub remaining_sec: u64,
    #[serde(default)]
    pub servers: Vec<PremiumServerPublic>,
    #[serde(default)]
    pub profiles: Vec<VpnProfile>,
    #[serde(default)]
    pub safe_profiles: Vec<PremiumProfileSafeView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PremiumSubscriptionState {
    #[serde(default)]
    pub api_url: String,
    #[serde(default)]
    pub subscription_key: String,
    #[serde(default)]
    pub key_masked: String,
    #[serde(default)]
    pub device_id: String,
    #[serde(default = "default_premium_status")]
    pub status: String, // "none" | "active" | "expired" | "revoked"
    #[serde(default)]
    pub plan_name: String,
    #[serde(default)]
    pub expires_at: String,
    #[serde(default)]
    pub expires_ts: i64,
    #[serde(default)]
    pub days_left: u32,
    #[serde(default)]
    pub max_devices: u32,
    #[serde(default)]
    pub used_devices: u32,
    #[serde(default)]
    pub devices: Vec<PremiumDeviceInfo>,
    #[serde(default)]
    pub last_sync_at: String,
    #[serde(default = "default_purchase_url")]
    pub purchase_url: String,
    #[serde(default = "default_support_url")]
    pub support_url: String,
    #[serde(default)]
    pub announcement: String,
    #[serde(default)]
    pub catalog_version: u32,
    #[serde(default = "default_premium_plans")]
    pub plans: Vec<PremiumPlan>,
    #[serde(default)]
    pub is_trial: bool,
    #[serde(default)]
    pub remaining_sec: u64,
    #[serde(default)]
    pub servers: Vec<PremiumServerPublic>,
    /// Internal full VPN profiles used strictly inside Rust backend for connecting.
    /// Cleared before sending to frontend UI so secrets/URIs cannot be extracted.
    #[serde(default)]
    pub profiles: Vec<VpnProfile>,
    /// Safe metadata-only list exposed to the UI.
    #[serde(default)]
    pub safe_profiles: Vec<PremiumProfileSafeView>,
    #[serde(default)]
    pub trial_used: bool,
    #[serde(default = "default_trial_enabled")]
    pub trial_enabled: bool,
    #[serde(default = "default_trial_duration_minutes")]
    pub trial_duration_minutes: u32,
    #[serde(default)]
    pub payments_enabled: bool,
    /// All activated subscriptions on this device (multi-subscription support).
    #[serde(default)]
    pub subscriptions: Vec<PremiumSubscriptionEntry>,
    /// Unfinished online payment order persisted securely inside state.json (DPAPI-protected on Windows).
    #[serde(default)]
    pub pending_payment_order: Option<SavedPendingPaymentOrder>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedPendingPaymentOrder {
    pub order: PremiumPaymentOrder,
    pub devices: u32,
    #[serde(default, alias = "locationLabel")]
    pub location_label: String,
    #[serde(default, alias = "protocolsLabel")]
    pub protocols_label: String,
    #[serde(default)]
    pub email: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PremiumPaymentOrder {
    pub order_id: String,
    pub order_secret: String,
    pub pay_url: String,
    pub amount_rub: u32,
    pub plan_name: String,
    pub expires_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PremiumPaymentStatusResult {
    pub status: String, // "pending" | "paid" | "expired" | "failed"
    pub order_id: String,
    pub premium: Option<PremiumSubscriptionState>,
    pub raw_sub_key: Option<String>,
    #[serde(default)]
    pub customer_email: Option<String>,
    #[serde(default)]
    pub email_sent: Option<bool>,
    pub error: Option<String>,
}

fn default_trial_enabled() -> bool {
    true
}

fn default_trial_duration_minutes() -> u32 {
    120
}

fn default_premium_status() -> String {
    "none".to_string()
}

fn default_purchase_url() -> String {
    "https://neuroveil.net".to_string()
}

fn default_support_url() -> String {
    "https://neuroveil.net".to_string()
}

impl Default for PremiumSubscriptionState {
    fn default() -> Self {
        Self {
            api_url: DEFAULT_PREMIUM_API_URL.to_string(),
            subscription_key: String::new(),
            key_masked: String::new(),
            device_id: String::new(),
            status: default_premium_status(),
            plan_name: String::new(),
            expires_at: String::new(),
            expires_ts: 0,
            days_left: 0,
            max_devices: 0,
            used_devices: 0,
            devices: vec![],
            last_sync_at: String::new(),
            purchase_url: default_purchase_url(),
            support_url: default_support_url(),
            announcement: String::new(),
            catalog_version: 0,
            plans: default_premium_plans(),
            servers: vec![],
            profiles: vec![],
            safe_profiles: vec![],
            is_trial: false,
            remaining_sec: 0,
            trial_used: false,
            trial_enabled: default_trial_enabled(),
            trial_duration_minutes: default_trial_duration_minutes(),
            payments_enabled: false,
            subscriptions: vec![],
            pending_payment_order: None,
        }
    }
}

fn mask_sub_key_str(raw: &str) -> String {
    let k = raw.trim();
    if k.is_empty() {
        String::new()
    } else {
        let chars: Vec<char> = k.chars().collect();
        if chars.len() > 8 {
            let head: String = chars[..7].iter().collect();
            let tail: String = chars[chars.len() - 4..].iter().collect();
            format!("{}-••••-{}", head, tail)
        } else {
            "****".to_string()
        }
    }
}

fn to_safe_views(profiles: &[VpnProfile]) -> Vec<PremiumProfileSafeView> {
    profiles
        .iter()
        .map(|p| PremiumProfileSafeView {
            id: p.id.clone(),
            name: p.name.clone(),
            protocol: p.protocol.clone(),
            server_id: p.premium_server_id.clone().unwrap_or_default(),
            country_code: p.premium_country_code.clone().unwrap_or_default(),
            country_name: p.premium_country_name.clone().unwrap_or_default(),
            city: p.premium_city.clone().unwrap_or_default(),
        })
        .collect()
}

impl PremiumSubscriptionState {
    /// Returns a UI-safe clone with all raw VPN secrets, hostnames, ports, URIs, and keybooks stripped.
    pub fn redacted_for_ui(&self) -> Self {
        let mut out = self.clone();
        out.safe_profiles = to_safe_views(&self.profiles);
        out.profiles.clear();
        // Strip ping_host/ping_port from UI server cards so raw IPs aren't exposed
        for s in &mut out.servers {
            s.ping_host = None;
            s.ping_port = None;
        }
        // Mask subscription key in UI state (keep raw key only in Rust persistent state)
        if !out.subscription_key.is_empty() && out.key_masked.is_empty() {
            out.key_masked = mask_sub_key_str(&out.subscription_key);
        }
        // Backwards-compatible fallback: synthesize single entry using exact same psub_<12hex> ID as ensure_legacy_subscription_migrated
        if out.subscriptions.is_empty()
            && (!self.subscription_key.trim().is_empty() || out.status == "active")
        {
            let key_clean = self.subscription_key.trim().to_uppercase();
            let entry_id = if !key_clean.is_empty() {
                let digest = ring::digest::digest(&ring::digest::SHA256, key_clean.as_bytes());
                let hex_part: String = digest
                    .as_ref()
                    .iter()
                    .take(6)
                    .map(|b| format!("{:02x}", b))
                    .collect();
                format!("psub_{}", hex_part)
            } else if !out.key_masked.is_empty() {
                out.key_masked.clone()
            } else {
                "psub_legacy".to_string()
            };
            out.subscriptions.push(PremiumSubscriptionEntry {
                id: entry_id,
                api_url: out.api_url.clone(),
                subscription_key: String::new(),
                key_masked: out.key_masked.clone(),
                status: out.status.clone(),
                plan_name: out.plan_name.clone(),
                expires_at: out.expires_at.clone(),
                expires_ts: out.expires_ts,
                days_left: out.days_left,
                max_devices: out.max_devices,
                used_devices: out.used_devices,
                devices: out.devices.clone(),
                last_sync_at: out.last_sync_at.clone(),
                is_trial: out.is_trial,
                remaining_sec: out.remaining_sec,
                servers: out.servers.clone(),
                profiles: vec![],
                safe_profiles: out.safe_profiles.clone(),
            });
        } else {
            for entry in &mut out.subscriptions {
                entry.safe_profiles = to_safe_views(&entry.profiles);
                entry.profiles.clear();
                for s in &mut entry.servers {
                    s.ping_host = None;
                    s.ping_port = None;
                }
                if !entry.subscription_key.is_empty() && entry.key_masked.is_empty() {
                    entry.key_masked = mask_sub_key_str(&entry.subscription_key);
                }
                entry.subscription_key.clear();
            }
        }
        out.subscription_key.clear();
        out.pending_payment_order = None;
        out
    }
}

