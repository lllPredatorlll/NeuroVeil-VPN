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
        }
    }
}

fn default_outbound_val() -> String {
    "proxy".to_string()
}

fn default_tun_stack() -> String {
    "gvisor".to_string()
}

fn default_tun_mtu() -> u16 {
    1500
}

fn default_udp_timeout_secs() -> u32 {
    1200
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutingConfig {
    pub mode: String, // "tun" | "system_proxy"
    pub split_tunneling: bool,
    pub bypass_ru: bool,
    pub bypass_lan: bool,
    #[serde(default = "default_outbound_val")]
    pub default_outbound: String, // "proxy" (all except direct) | "direct" (only proxy list)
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
    #[serde(default)]
    pub is_builtin: bool,
}

#[cfg(target_os = "android")]
pub fn default_routing_presets() -> Vec<RoutingPreset> {
    vec![
        RoutingPreset {
            id: "builtin-android-ru-direct".to_string(),
            name: "РУ-сервисы мимо VPN (Весь трафик через VPN)".to_string(),
            description: Some("Весь трафик телефона идёт через VPN, а популярные российские приложения (Ozon, Wildberries, Сбер, Т-Банк, Альфа, ВТБ, Госуслуги, Яндекс, VK, Авито, операторы) исключены на уровне Android VpnService и работают напрямую.".to_string()),
            default_outbound: "proxy".to_string(),
            proxy_processes: vec![],
            direct_processes: vec![
                "ru.ozon.app.android".to_string(),
                "ru.ozon.fintech.finance".to_string(),
                "ru.ozon.fresh".to_string(),
                "ru.ozon.ozon_pvz".to_string(),
                "com.wildberries.ru".to_string(),
                "ru.sberbankmobile".to_string(),
                "ru.sberbank.sberbankid".to_string(),
                "com.idamob.tinkoff.android".to_string(),
                "ru.tinkoff.investing".to_string(),
                "ru.alfabank.mobile.android".to_string(),
                "ru.vtb24.mobilebanking.android".to_string(),
                "ru.gazprombank.android.mobilebank.app".to_string(),
                "ru.raiffeisennews".to_string(),
                "ru.sovcomcard.halva.v1".to_string(),
                "ru.rostel".to_string(),
                "ru.gosuslugi.pos".to_string(),
                "ru.yandex.searchplugin".to_string(),
                "ru.yandex.yandexmaps".to_string(),
                "ru.yandex.taxi".to_string(),
                "ru.yandex.music".to_string(),
                "ru.yandex.mail".to_string(),
                "ru.yandex.disk".to_string(),
                "ru.beru.android".to_string(),
                "ru.kinopoisk".to_string(),
                "ru.foodfox.client".to_string(),
                "com.vkontakte.android".to_string(),
                "com.vk.vkvideo".to_string(),
                "com.vk.im".to_string(),
                "ru.ok.android".to_string(),
                "ru.mail.mailapp".to_string(),
                "com.avito.android".to_string(),
                "ru.dublgis.dgismobile".to_string(),
                "ru.mts.mymts".to_string(),
                "ru.megafon.mlk".to_string(),
                "ru.beeline.services".to_string(),
                "ru.tele2.mytele2".to_string(),
                "ru.magnit.app".to_string(),
                "ru.pyaterochka.app.browser".to_string(),
                "ru.pochta.app".to_string(),
                "ru.rzd.pass".to_string(),
                "ru.rutube.app".to_string(),
                "ru.vk.store".to_string(),
            ],
            is_builtin: true,
        },
        RoutingPreset {
            id: "builtin-android-social".to_string(),
            name: "Telegram + Discord + YouTube (Только они)".to_string(),
            description: Some("Через VPN идут только Telegram, Discord, YouTube, Instagram, X и ChatGPT. Все остальные приложения (включая Ozon, банки и Госуслуги) работают напрямую.".to_string()),
            default_outbound: "direct".to_string(),
            proxy_processes: vec![
                "org.telegram.messenger".to_string(),
                "org.telegram.messenger.web".to_string(),
                "org.thunderdog.challegram".to_string(),
                "com.discord".to_string(),
                "com.google.android.youtube".to_string(),
                "app.revanced.android.youtube".to_string(),
                "com.instagram.android".to_string(),
                "com.twitter.android".to_string(),
                "com.openai.chatgpt".to_string(),
            ],
            direct_processes: vec![],
            is_builtin: true,
        },
        RoutingPreset {
            id: "builtin-android-browsers".to_string(),
            name: "Только браузеры".to_string(),
            description: Some("Через VPN идут только браузеры (Chrome, Firefox, Brave, Opera, Edge, Samsung Internet). Все остальные приложения работают напрямую.".to_string()),
            default_outbound: "direct".to_string(),
            proxy_processes: vec![
                "com.android.chrome".to_string(),
                "org.mozilla.firefox".to_string(),
                "com.brave.browser".to_string(),
                "com.opera.browser".to_string(),
                "com.microsoft.emmx".to_string(),
                "com.sec.android.app.sbrowser".to_string(),
            ],
            direct_processes: vec![],
            is_builtin: true,
        },
        RoutingPreset {
            id: "builtin-all-vpn".to_string(),
            name: "Полный VPN (Весь трафик)".to_string(),
            description: Some("Абсолютно весь трафик устройства направляется в защищённый туннель без исключений по приложениям.".to_string()),
            default_outbound: "proxy".to_string(),
            proxy_processes: vec![],
            direct_processes: vec![],
            is_builtin: true,
        },
    ]
}

#[cfg(not(target_os = "android"))]
pub fn default_routing_presets() -> Vec<RoutingPreset> {
    vec![
        RoutingPreset {
            id: "builtin-games-direct".to_string(),
            name: "Игры мимо VPN (Весь ПК через VPN)".to_string(),
            description: Some("Весь интернет и программы идут через VPN, а игры (Мир Танков, Steam, CS2, Dota 2, Riot, Epic, War Thunder) и торренты работают напрямую без пинга.".to_string()),
            default_outbound: "proxy".to_string(),
            proxy_processes: vec![],
            direct_processes: vec![
                "Tanki.exe".to_string(),
                "WorldOfTanks.exe".to_string(),
                "lgc.exe".to_string(),
                "wgc.exe".to_string(),
                "wotlauncher.exe".to_string(),
                "aces.exe".to_string(),
                "steam.exe".to_string(),
                "steamwebhelper.exe".to_string(),
                "cs2.exe".to_string(),
                "dota2.exe".to_string(),
                "valorant.exe".to_string(),
                "riotclientservices.exe".to_string(),
                "leagueclient.exe".to_string(),
                "epicgameslauncher.exe".to_string(),
                "gta5.exe".to_string(),
                "battle.net.exe".to_string(),
                "genshinimpact.exe".to_string(),
                "qbittorrent.exe".to_string(),
                "utorrent.exe".to_string(),
            ],
            is_builtin: true,
        },
        RoutingPreset {
            id: "builtin-discord-tg".to_string(),
            name: "Discord + Telegram (Только они)".to_string(),
            description: Some("Только мессенджеры Discord и Telegram шифруются через VPN. Весь остальной ПК, браузеры и игры работают через провайдера напрямую.".to_string()),
            default_outbound: "direct".to_string(),
            proxy_processes: vec![
                "Discord.exe".to_string(),
                "Telegram.exe".to_string(),
                "DiscordCanary.exe".to_string(),
                "DiscordPTB.exe".to_string(),
            ],
            direct_processes: vec![],
            is_builtin: true,
        },
        RoutingPreset {
            id: "builtin-browsers".to_string(),
            name: "Только браузеры".to_string(),
            description: Some("Веб-браузеры (Chrome, Edge, Firefox, Brave, Opera, Яндекс) идут через VPN. Любые другие приложения и игры работают напрямую.".to_string()),
            default_outbound: "direct".to_string(),
            proxy_processes: vec![
                "chrome.exe".to_string(),
                "msedge.exe".to_string(),
                "firefox.exe".to_string(),
                "brave.exe".to_string(),
                "browser.exe".to_string(),
                "opera.exe".to_string(),
            ],
            direct_processes: vec![],
            is_builtin: true,
        },
        RoutingPreset {
            id: "builtin-media-social".to_string(),
            name: "Discord + YouTube + Spotify".to_string(),
            description: Some("Маршрутизация Discord, YouTube (браузеры) и Spotify через туннель, весь остальной ПК работает напрямую.".to_string()),
            default_outbound: "direct".to_string(),
            proxy_processes: vec![
                "Discord.exe".to_string(),
                "Telegram.exe".to_string(),
                "Spotify.exe".to_string(),
                "chrome.exe".to_string(),
                "msedge.exe".to_string(),
                "firefox.exe".to_string(),
            ],
            direct_processes: vec![],
            is_builtin: true,
        },
        RoutingPreset {
            id: "builtin-all-vpn".to_string(),
            name: "Полный VPN (Весь трафик ПК)".to_string(),
            description: Some("Абсолютно весь трафик ПК направляется в защищенный туннель без каких-либо исключений.".to_string()),
            default_outbound: "proxy".to_string(),
            proxy_processes: vec![],
            direct_processes: vec![],
            is_builtin: true,
        },
    ]
}

impl Default for RoutingConfig {
    fn default() -> Self {
        Self {
            mode: "system_proxy".to_string(),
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateBridgeClientRequest {
    #[serde(default)]
    pub name: String,
    pub protocol: String,
    pub entry_host: String,
    #[serde(default = "default_ssh_port_u16")]
    pub entry_ssh_port: u16,
    #[serde(default = "default_root_user")]
    pub entry_username: String,
    pub entry_password: String,
    pub exit_profile_id: String,
    #[serde(default)]
    pub custom_port: u16,
    #[serde(default)]
    pub reality_sni: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteBridgeClientRequest {
    pub config_id: String,
    #[serde(default)]
    pub remove_from_server: bool,
    #[serde(default)]
    pub entry_password: String,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgePairDeployRequest {
    #[serde(default)]
    pub pair_name: String,
    pub entry_host: String,
    #[serde(default = "default_ssh_port_u16")]
    pub entry_ssh_port: u16,
    #[serde(default = "default_root_user")]
    pub entry_username: String,
    pub entry_password: String,
    pub entry_protocol: String,
    pub exit_host: String,
    #[serde(default = "default_ssh_port_u16")]
    pub exit_ssh_port: u16,
    #[serde(default = "default_root_user")]
    pub exit_username: String,
    pub exit_password: String,
    pub exit_protocol: String,
    #[serde(default = "default_true")]
    pub save_pair_preset: bool,
    #[serde(default = "default_true")]
    pub auto_connect_after_deploy: bool,
}

fn default_ssh_port_u16() -> u16 {
    22
}

fn default_root_user() -> String {
    "root".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgePairDeployResult {
    pub success: bool,
    pub message: String,
    pub entry_profile: VpnProfile,
    pub exit_profile: VpnProfile,
    pub saved_pair: Option<BridgePairPreset>,
    pub entry_new_ssh_port: Option<u16>,
    pub exit_new_ssh_port: Option<u16>,
    pub auto_connected: bool,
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
    #[serde(default = "default_lang")]
    pub language: String,
    #[serde(default)]
    pub window_width: Option<f64>,
    #[serde(default)]
    pub window_height: Option<f64>,
    #[serde(default)]
    pub window_maximized: Option<bool>,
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
            language: "ru".to_string(),
            window_width: None,
            window_height: None,
            window_maximized: None,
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
    pub ssh_key_passphrase: String,
    #[serde(default)]
    pub setup_ssh_key_on_deploy: bool,
    #[serde(default)]
    pub disable_ssh_password_auth: bool,
    #[serde(default)]
    pub ssh_proxy: String, // Optional local SOCKS5/HTTP proxy e.g. "127.0.0.1:10808"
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
    "www.cloudflare.com".to_string()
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
    3
}

pub fn default_premium_plans() -> Vec<PremiumPlan> {
    vec![
        PremiumPlan {
            id: "plan_1m".to_string(),
            name: "1 месяц".to_string(),
            price: "299 ₽".to_string(),
            period: "30 дней".to_string(),
            duration_days: 30,
            max_devices: 3,
            badge: String::new(),
            features: vec![
                "Все премиум-локации без ограничений".to_string(),
                "Veil Hybrid, Obscure Stealth, Hydra v2, VLESS".to_string(),
                "До 3 устройств одновременно".to_string(),
                "Высокая скорость без лимита трафика".to_string(),
            ],
        },
        PremiumPlan {
            id: "plan_3m".to_string(),
            name: "3 месяца".to_string(),
            price: "749 ₽".to_string(),
            period: "90 дней".to_string(),
            duration_days: 90,
            max_devices: 5,
            badge: "Популярный".to_string(),
            features: vec![
                "Экономия 17% от базового тарифа".to_string(),
                "Приоритетные каналы и автообход DPI".to_string(),
                "До 5 устройств (ПК + Android)".to_string(),
                "Мгновенное переключение стран в 1 клик".to_string(),
            ],
        },
        PremiumPlan {
            id: "plan_12m".to_string(),
            name: "1 год".to_string(),
            price: "2 490 ₽".to_string(),
            period: "365 дней".to_string(),
            duration_days: 365,
            max_devices: 7,
            badge: "Выгодно -30%".to_string(),
            features: vec![
                "Максимальная скидка на весь год".to_string(),
                "До 7 устройств одновременно".to_string(),
                "Доступ ко всем новым серверам и протоколам".to_string(),
                "Приоритетная поддержка в Telegram".to_string(),
            ],
        },
    ]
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

/// Unique built-in client sync token shared between the official NeuroVeil VPN client
/// and the Premium API deployed by NeuroVeil Admin (`NV_CLIENT_TOKEN` / `X-Client-Token`).
pub const PREMIUM_CLIENT_APP_TOKEN: &str =
    "nv_cli_9d38109c164137dc90f8b9dde799daa7a56646b726411e47a85e7527459d2d8b";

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
    pub servers: Vec<PremiumServerPublic>,
    /// Internal full VPN profiles used strictly inside Rust backend for connecting.
    /// Cleared before sending to frontend UI so secrets/URIs cannot be extracted.
    #[serde(default)]
    pub profiles: Vec<VpnProfile>,
    /// Safe metadata-only list exposed to the UI.
    #[serde(default)]
    pub safe_profiles: Vec<PremiumProfileSafeView>,
}

fn default_premium_status() -> String {
    "none".to_string()
}

fn default_purchase_url() -> String {
    "https://t.me/neuroveil_vpn_bot".to_string()
}

fn default_support_url() -> String {
    "https://t.me/neuroveil_support".to_string()
}

impl Default for PremiumSubscriptionState {
    fn default() -> Self {
        Self {
            api_url: String::new(),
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
        }
    }
}

impl PremiumSubscriptionState {
    /// Returns a UI-safe clone with all raw VPN secrets, hostnames, ports, URIs, and keybooks stripped.
    pub fn redacted_for_ui(&self) -> Self {
        let mut out = self.clone();
        out.safe_profiles = self
            .profiles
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
            .collect();
        out.profiles.clear();
        // Strip ping_host/ping_port from UI server cards so raw IPs aren't exposed
        for s in &mut out.servers {
            s.ping_host = None;
            s.ping_port = None;
        }
        // Mask subscription key in UI state (keep raw key only in Rust persistent state)
        if !out.subscription_key.is_empty() && out.key_masked.is_empty() {
            let k = out.subscription_key.trim();
            out.key_masked = if k.len() > 8 {
                format!("{}-••••-{}", &k[..7], &k[k.len() - 4..])
            } else {
                "****".to_string()
            };
        }
        out.subscription_key.clear();
        out
    }
}

