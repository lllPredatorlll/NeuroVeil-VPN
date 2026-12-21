use crate::models::{
    format_host_port, is_hydra_protocol, is_obscure_protocol, is_veil_family_protocol,
    is_veil_protocol, strip_ip_brackets, BridgeClientConfig, CreateBridgeClientRequest,
    DeployResult, GeneratedSshKeyPair, VpnProfile, VpsAdminState, VpsConsoleExecResult,
    VpsContainerInfo, VpsCredentials, VpsLiveProfileStat, VpsLiveProfileTarget,
    VpsMultiProtocolGroup, VpsSshKeyInfo, VpsSshLoginEntry, VpsTrafficFilterCheckResult,
    VpsTrafficFilterConfig, VpsTrafficFilterStatus,
};
use crate::singbox::{build_awg_conf, build_bridge_exit_nodes, build_profile_uri, urlencoding};
use base64::Engine as _;
use russh::client::{self, Handle, KeyboardInteractiveAuthResponse};
use russh::keys::{self as russh_keys, HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKey};
use russh::{ChannelMsg, Preferred};
use serde_json::json;
use std::collections::HashSet;
use std::net::{SocketAddr, ToSocketAddrs};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use uuid::Uuid;

const ENIGMA_SRV_C_SRC: &str = include_str!("enigma_srv.c");
const HYDRA_SRV_C_SRC: &str = include_str!("hydra_srv.c");

fn build_enigma_binary_install_cmd() -> String {
    format!(
        r#"
set -e
if ! command -v gcc >/dev/null 2>&1; then
    if command -v apt-get >/dev/null 2>&1; then
        export DEBIAN_FRONTEND=noninteractive
        apt-get update -y >/dev/null 2>&1 || true
        apt-get install -y gcc libc6-dev >/dev/null 2>&1 || true
    elif command -v dnf >/dev/null 2>&1; then
        dnf install -y gcc glibc-devel >/dev/null 2>&1 || true
    elif command -v yum >/dev/null 2>&1; then
        yum install -y gcc glibc-devel >/dev/null 2>&1 || true
    elif command -v apk >/dev/null 2>&1; then
        apk add --no-cache gcc musl-dev >/dev/null 2>&1 || true
    fi
fi
if ! command -v gcc >/dev/null 2>&1; then
    echo "ERR_NO_GCC"
    exit 1
fi
mkdir -p /usr/local/src /usr/local/bin
cat << 'EOF_ENIGMA_C_SRC' > /usr/local/src/neuroveil-enigma-srv.c
{src}
EOF_ENIGMA_C_SRC
gcc -O3 -std=c99 -Wall -Wextra -o /usr/local/bin/neuroveil-enigma-srv.tmp /usr/local/src/neuroveil-enigma-srv.c
chmod +x /usr/local/bin/neuroveil-enigma-srv.tmp
mv -f /usr/local/bin/neuroveil-enigma-srv.tmp /usr/local/bin/neuroveil-enigma-srv
echo "ENIGMA_BIN_OK"
"#,
        src = ENIGMA_SRV_C_SRC
    )
}

fn build_hydra_binary_install_cmd() -> String {
    format!(
        r#"
set -e
NEED_PKGS=0
if ! command -v gcc >/dev/null 2>&1; then NEED_PKGS=1; fi
if [ ! -f /usr/include/openssl/ssl.h ]; then NEED_PKGS=1; fi
if [ "$NEED_PKGS" -eq 1 ]; then
    if command -v apt-get >/dev/null 2>&1; then
        export DEBIAN_FRONTEND=noninteractive
        apt-get update -y >/dev/null 2>&1 || true
        apt-get install -y gcc libc6-dev libssl-dev >/dev/null 2>&1 || true
    elif command -v dnf >/dev/null 2>&1; then
        dnf install -y gcc glibc-devel openssl-devel >/dev/null 2>&1 || true
    elif command -v yum >/dev/null 2>&1; then
        yum install -y gcc glibc-devel openssl-devel >/dev/null 2>&1 || true
    elif command -v apk >/dev/null 2>&1; then
        apk add --no-cache gcc musl-dev openssl-dev >/dev/null 2>&1 || true
    fi
fi
if ! command -v gcc >/dev/null 2>&1; then
    echo "ERR_NO_GCC"
    exit 1
fi
if [ ! -f /usr/include/openssl/ssl.h ]; then
    echo "ERR_NO_OPENSSL_DEV"
    exit 1
fi
mkdir -p /usr/local/src /usr/local/bin
cat << 'EOF_HYDRA_C_SRC' > /usr/local/src/neuroveil-hydra-srv.c
{src}
EOF_HYDRA_C_SRC
gcc -O3 -std=c99 -D_POSIX_C_SOURCE=200809L -Wall -Wextra -o /usr/local/bin/neuroveil-hydra-srv.tmp /usr/local/src/neuroveil-hydra-srv.c -lssl -lcrypto -lpthread
chmod +x /usr/local/bin/neuroveil-hydra-srv.tmp
mv -f /usr/local/bin/neuroveil-hydra-srv.tmp /usr/local/bin/neuroveil-hydra-srv
echo "HYDRA_BIN_OK"
"#,
        src = HYDRA_SRV_C_SRC
    )
}

fn build_enigma_service_start_cmd(cid: &str, cdir: &str, ext_port: u16, wg_port: u16) -> String {
    format!(
        r#"
if command -v systemctl >/dev/null 2>&1 && [ -d /run/systemd/system ]; then
    cat << 'EOF_ENIGMA_SVC' > "/etc/systemd/system/neuroveil-enigma-{cid}.service"
[Unit]
Description=NeuroVeil Enigma v1 Polymorphic Gateway ({cid})
After=network.target

[Service]
Type=simple
ExecStart=/usr/local/bin/neuroveil-enigma-srv {ext_p} {wg_p} {cdir}/enigma.nvkey
Restart=always
RestartSec=2
OOMScoreAdjust=-900
LimitNOFILE=65535

[Install]
WantedBy=multi-user.target
EOF_ENIGMA_SVC
    systemctl daemon-reload >/dev/null 2>&1 || true
    systemctl enable "neuroveil-enigma-{cid}" >/dev/null 2>&1 || true
    systemctl restart "neuroveil-enigma-{cid}"
    sleep 1
    if systemctl is-active --quiet "neuroveil-enigma-{cid}"; then
        echo "ENIGMA_ACTIVE"
    else
        journalctl -u "neuroveil-enigma-{cid}" -n 15 --no-pager || true
        exit 1
    fi
else
    if [ -f "{cdir}/enigma.pid" ]; then
        kill "$(cat "{cdir}/enigma.pid")" >/dev/null 2>&1 || true
    fi
    nohup /usr/local/bin/neuroveil-enigma-srv {ext_p} {wg_p} "{cdir}/enigma.nvkey" >/var/log/neuroveil-enigma-{cid}.log 2>&1 &
    echo $! > "{cdir}/enigma.pid"
    sleep 1
    if kill -0 "$(cat "{cdir}/enigma.pid")" 2>/dev/null; then
        echo "ENIGMA_ACTIVE"
    else
        cat /var/log/neuroveil-enigma-{cid}.log 2>/dev/null || true
        exit 1
    fi
fi
"#,
        cid = cid,
        cdir = cdir,
        ext_p = ext_port,
        wg_p = wg_port
    )
}

fn build_hydra_service_start_cmd(cid: &str, cdir: &str, ext_port: u16, wg_port: u16) -> String {
    format!(
        r#"
if command -v systemctl >/dev/null 2>&1 && [ -d /run/systemd/system ]; then
    cat << 'EOF_HYDRA_SVC' > "/etc/systemd/system/neuroveil-hydra-{cid}.service"
[Unit]
Description=NeuroVeil Enigma v2 Hydra TLS Micro-Flow Gateway ({cid})
After=network.target

[Service]
Type=simple
ExecStart=/usr/local/bin/neuroveil-hydra-srv {ext_p} {wg_p} {cdir}/hydra.nvkey {cdir}/cert.pem {cdir}/key.pem
Restart=always
RestartSec=2
OOMScoreAdjust=-900
LimitNOFILE=65535

[Install]
WantedBy=multi-user.target
EOF_HYDRA_SVC
    systemctl daemon-reload >/dev/null 2>&1 || true
    systemctl enable "neuroveil-hydra-{cid}" >/dev/null 2>&1 || true
    systemctl restart "neuroveil-hydra-{cid}"
    sleep 1
    if systemctl is-active --quiet "neuroveil-hydra-{cid}"; then
        echo "HYDRA_ACTIVE"
    else
        journalctl -u "neuroveil-hydra-{cid}" -n 15 --no-pager || true
        exit 1
    fi
else
    if [ -f "{cdir}/hydra.pid" ]; then
        kill "$(cat "{cdir}/hydra.pid")" >/dev/null 2>&1 || true
    fi
    nohup /usr/local/bin/neuroveil-hydra-srv {ext_p} {wg_p} "{cdir}/hydra.nvkey" "{cdir}/cert.pem" "{cdir}/key.pem" >/var/log/neuroveil-hydra-{cid}.log 2>&1 &
    echo $! > "{cdir}/hydra.pid"
    sleep 1
    if kill -0 "$(cat "{cdir}/hydra.pid")" 2>/dev/null; then
        echo "HYDRA_ACTIVE"
    else
        cat /var/log/neuroveil-hydra-{cid}.log 2>/dev/null || true
        exit 1
    fi
fi
"#,
        cid = cid,
        cdir = cdir,
        ext_p = ext_port,
        wg_p = wg_port
    )
}

const VEIL_PROTO_CARGO_TOML: &str = include_str!("../veil-proto/Cargo.toml");
const VEIL_PROTO_LIB_RS: &str = include_str!("../veil-proto/src/lib.rs");
const VEIL_PROTO_CORE_RS: &str = include_str!("../veil-proto/src/veil_core.rs");
const VEIL_PROTO_OBSCURE_RS: &str = include_str!("../veil-proto/src/obscure.rs");
const VEIL_PROTO_VEIL_RS: &str = include_str!("../veil-proto/src/veil.rs");
const VEIL_PROTO_SERVER_RS: &str = include_str!("../veil-proto/src/veil_server.rs");
const VEIL_PROTO_BIN_RS: &str = include_str!("../veil-proto/src/bin/neuroveil_veil_srv.rs");

fn build_veil_server_quick_install_cmd() -> &'static str {
    r#"set -e
if [ -x /usr/local/bin/neuroveil-veil-srv ] && /usr/local/bin/neuroveil-veil-srv --help >/dev/null 2>&1; then
    echo "VEIL_SRV_READY"
    exit 0
fi

ARCH="$(uname -m)"
case "$ARCH" in
    x86_64|amd64) BIN_NAME="neuroveil-veil-srv-linux-amd64" ;;
    aarch64|arm64) BIN_NAME="neuroveil-veil-srv-linux-arm64" ;;
    *) BIN_NAME="" ;;
esac

if [ -n "$BIN_NAME" ]; then
    DL_URL="https://github.com/lllPredatorlll/NeuroVeil-VPN/releases/latest/download/$BIN_NAME"
    if curl -fsSL --connect-timeout 10 --max-time 60 "$DL_URL" -o /usr/local/bin/neuroveil-veil-srv.tmp 2>/dev/null; then
        chmod +x /usr/local/bin/neuroveil-veil-srv.tmp
        if /usr/local/bin/neuroveil-veil-srv.tmp --help >/dev/null 2>&1; then
            mv -f /usr/local/bin/neuroveil-veil-srv.tmp /usr/local/bin/neuroveil-veil-srv
            echo "VEIL_SRV_READY"
            exit 0
        fi
        rm -f /usr/local/bin/neuroveil-veil-srv.tmp
    fi
fi

echo "VEIL_SRV_NEED_BUILD"
"#
}

fn build_veil_server_source_build_cmd() -> String {
    format!(
        r#"set -e
# Fallback: compile from embedded pure-Rust source via Docker rust image or host cargo
SRC_DIR="/usr/local/src/neuroveil-veil-proto"
mkdir -p "$SRC_DIR/src/bin"
cat << 'EOF_VP_CARGO' > "$SRC_DIR/Cargo.toml"
{cargo_toml}
EOF_VP_CARGO
cat << 'EOF_VP_LIB' > "$SRC_DIR/src/lib.rs"
{lib_rs}
EOF_VP_LIB
cat << 'EOF_VP_CORE' > "$SRC_DIR/src/veil_core.rs"
{core_rs}
EOF_VP_CORE
cat << 'EOF_VP_OBS' > "$SRC_DIR/src/obscure.rs"
{obscure_rs}
EOF_VP_OBS
cat << 'EOF_VP_VEIL' > "$SRC_DIR/src/veil.rs"
{veil_rs}
EOF_VP_VEIL
cat << 'EOF_VP_SRV' > "$SRC_DIR/src/veil_server.rs"
{server_rs}
EOF_VP_SRV
cat << 'EOF_VP_BIN' > "$SRC_DIR/src/bin/neuroveil_veil_srv.rs"
{bin_rs}
EOF_VP_BIN

BUILT=0
if command -v docker >/dev/null 2>&1; then
    if docker run --rm -v "$SRC_DIR":/work -w /work rust:1.85-alpine \
        sh -c "apk add --no-cache musl-dev gcc >/dev/null 2>&1 && RUSTFLAGS='-C target-feature=+crt-static' CARGO_BUILD_JOBS=2 cargo build --release --bin neuroveil-veil-srv"; then
        cp -f "$SRC_DIR/target/release/neuroveil-veil-srv" /usr/local/bin/neuroveil-veil-srv.tmp
        chmod +x /usr/local/bin/neuroveil-veil-srv.tmp
        if /usr/local/bin/neuroveil-veil-srv.tmp --help >/dev/null 2>&1; then
            BUILT=1
        fi
    fi
fi

if [ "$BUILT" -ne 1 ] && command -v cargo >/dev/null 2>&1; then
    if (cd "$SRC_DIR" && CARGO_BUILD_JOBS=2 cargo build --release --bin neuroveil-veil-srv); then
        cp -f "$SRC_DIR/target/release/neuroveil-veil-srv" /usr/local/bin/neuroveil-veil-srv.tmp
        chmod +x /usr/local/bin/neuroveil-veil-srv.tmp
        if /usr/local/bin/neuroveil-veil-srv.tmp --help >/dev/null 2>&1; then
            BUILT=1
        fi
    fi
fi

if [ "$BUILT" -ne 1 ]; then
    if command -v apt-get >/dev/null 2>&1; then
        DEBIAN_FRONTEND=noninteractive apt-get update -qq >/dev/null 2>&1 || true
        DEBIAN_FRONTEND=noninteractive apt-get install -y -qq build-essential pkg-config >/dev/null 2>&1 || true
    fi
    if [ ! -x "$HOME/.cargo/bin/cargo" ]; then
        curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal >/dev/null 2>&1
    fi
    export PATH="$HOME/.cargo/bin:$PATH"
    (cd "$SRC_DIR" && CARGO_BUILD_JOBS=2 cargo build --release --bin neuroveil-veil-srv)
    cp -f "$SRC_DIR/target/release/neuroveil-veil-srv" /usr/local/bin/neuroveil-veil-srv.tmp
    chmod +x /usr/local/bin/neuroveil-veil-srv.tmp
    if /usr/local/bin/neuroveil-veil-srv.tmp --help >/dev/null 2>&1; then
        BUILT=1
    fi
fi

if [ "$BUILT" -ne 1 ]; then
    echo "Failed to build or verify neuroveil-veil-srv" >&2
    exit 1
fi
mv -f /usr/local/bin/neuroveil-veil-srv.tmp /usr/local/bin/neuroveil-veil-srv
rm -rf "$SRC_DIR/target" >/dev/null 2>&1 || true
echo "VEIL_SRV_READY"
"#,
        cargo_toml = VEIL_PROTO_CARGO_TOML,
        lib_rs = VEIL_PROTO_LIB_RS,
        core_rs = VEIL_PROTO_CORE_RS,
        obscure_rs = VEIL_PROTO_OBSCURE_RS,
        veil_rs = VEIL_PROTO_VEIL_RS,
        server_rs = VEIL_PROTO_SERVER_RS,
        bin_rs = VEIL_PROTO_BIN_RS,
    )
}

fn validate_safe_id(raw: &str, label: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(format!("Некорректный идентификатор {}: '{}'", label, trimmed));
    }
    Ok(trimmed.to_string())
}

fn sanitize_safe_sni(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-')
        .take(253)
        .collect();
    let trimmed = cleaned.trim_matches(|c| c == '.' || c == '-');
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

fn sanitize_systemd_label(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_control() && *c != '"' && *c != '\'' && *c != '`')
        .take(128)
        .collect::<String>()
        .trim()
        .to_string()
}

#[allow(clippy::too_many_arguments)]
fn build_veil_service_start_cmd(
    unit_prefix: &str, // "veil" or "obscure"
    cid: &str,
    cdir: &str,
    port: u16,
    secret: &str,
    sni: &str,
    mode: &str, // "veil" or "obscure"
    block_ru: bool,
) -> String {
    let safe_sni = sanitize_safe_sni(sni, "www.cloudflare.com");
    let safe_secret: String = secret
        .trim()
        .chars()
        .filter(|c| !c.is_control() && !c.is_whitespace() && *c != '"' && *c != '\'' && *c != '$' && *c != '`')
        .collect();
    let ru_flag = if block_ru { " --block-ru" } else { "" };
    let quic_flag = if mode == "obscure" { " --no-quic" } else { "" };
    let svc_name = format!("neuroveil-{}-{}", unit_prefix, cid);
    let cert_file = format!("{}/{}-cert.pem", cdir, unit_prefix);
    let key_file = format!("{}/{}-key.pem", cdir, unit_prefix);
    let env_file = format!("{}/{}.env", cdir, unit_prefix);

    format!(
        r#"set -e
mkdir -p "{cdir}"
if [ ! -f "{cert_file}" ] || [ ! -f "{key_file}" ]; then
    openssl ecparam -name prime256v1 -genkey -noout -out "{key_file}" >/dev/null 2>&1 || openssl genrsa -out "{key_file}" 2048 >/dev/null 2>&1
    openssl req -new -x509 -key "{key_file}" -out "{cert_file}" -days 3650 -subj "/CN={sni}" -addext "subjectAltName=DNS:{sni},DNS:localhost" >/dev/null 2>&1 || \
    openssl req -new -x509 -key "{key_file}" -out "{cert_file}" -days 3650 -subj "/CN={sni}" >/dev/null 2>&1
    chmod 600 "{key_file}"
fi
CERT_FP="$(openssl x509 -in "{cert_file}" -noout -fingerprint -sha256 2>/dev/null | sed 's/^.*=//;s/://g' | tr 'A-F' 'a-f')"
cat << 'EOF_V_ENV' > "{env_file}"
VEIL_SECRET={secret}
EOF_V_ENV
chmod 600 "{env_file}"

if command -v systemctl >/dev/null 2>&1 && [ -d /run/systemd/system ]; then
    cat << 'EOF_V_SVC' > "/etc/systemd/system/{svc_name}.service"
[Unit]
Description=NeuroVeil {unit_prefix} Protocol Server ({cid})
After=network.target

[Service]
Type=simple
EnvironmentFile={env_file}
ExecStart=/usr/local/bin/neuroveil-veil-srv --listen 0.0.0.0:{port} --mode {mode} --sni {sni} --cert {cert_file} --key {key_file}{quic_flag}{ru_flag}
Restart=always
RestartSec=2
OOMScoreAdjust=-900
LimitNOFILE=65535

[Install]
WantedBy=multi-user.target
EOF_V_SVC
    systemctl daemon-reload >/dev/null 2>&1 || true
    systemctl enable "{svc_name}" >/dev/null 2>&1 || true
    systemctl restart "{svc_name}"
    sleep 1
    if systemctl is-active --quiet "{svc_name}"; then
        echo "VEIL_SVC_ACTIVE FP=$CERT_FP"
    else
        journalctl -u "{svc_name}" -n 15 --no-pager || true
        exit 1
    fi
else
    if [ -f "{cdir}/{unit_prefix}.pid" ]; then
        kill "$(cat "{cdir}/{unit_prefix}.pid")" >/dev/null 2>&1 || true
    fi
    VEIL_SECRET="{secret}" nohup /usr/local/bin/neuroveil-veil-srv --listen 0.0.0.0:{port} --mode {mode} --sni {sni} --cert "{cert_file}" --key "{key_file}"{quic_flag}{ru_flag} >/var/log/{svc_name}.log 2>&1 &
    echo $! > "{cdir}/{unit_prefix}.pid"
    sleep 1
    if kill -0 "$(cat "{cdir}/{unit_prefix}.pid")" 2>/dev/null; then
        echo "VEIL_SVC_ACTIVE FP=$CERT_FP"
    else
        cat /var/log/{svc_name}.log 2>/dev/null || true
        exit 1
    fi
fi
"#,
        cdir = cdir,
        cert_file = cert_file,
        key_file = key_file,
        env_file = env_file,
        sni = safe_sni,
        secret = safe_secret,
        svc_name = svc_name,
        unit_prefix = unit_prefix,
        cid = cid,
        port = port,
        mode = mode,
        quic_flag = quic_flag,
        ru_flag = ru_flag,
    )
}

fn build_iptables_persist_cmd() -> &'static str {
    r#"if command -v firewall-cmd >/dev/null 2>&1; then
    firewall-cmd --reload >/dev/null 2>&1 || true
fi
mkdir -p /etc/iptables
iptables-save > /etc/iptables/rules.v4 2>/dev/null || true
ip6tables-save > /etc/iptables/rules.v6 2>/dev/null || true
if command -v netfilter-persistent >/dev/null 2>&1; then
    netfilter-persistent save >/dev/null 2>&1 || true
elif command -v systemctl >/dev/null 2>&1 && [ -d /etc/systemd/system ]; then
    cat << 'EOF_NV_IPT_SVC' > /etc/systemd/system/neuroveil-iptables.service
[Unit]
Description=NeuroVeil Restore iptables & ip6tables Rules
After=network-pre.target
Before=network.target docker.service

[Service]
Type=oneshot
ExecStart=/bin/sh -c 'IPT_RESTORE=$(command -v iptables-restore || echo /sbin/iptables-restore); [ -s /etc/iptables/rules.v4 ] && [ -x "$IPT_RESTORE" ] && "$IPT_RESTORE" < /etc/iptables/rules.v4 || true; IP6T_RESTORE=$(command -v ip6tables-restore || echo /sbin/ip6tables-restore); [ -s /etc/iptables/rules.v6 ] && [ -x "$IP6T_RESTORE" ] && "$IP6T_RESTORE" < /etc/iptables/rules.v6 || true'
RemainAfterExit=yes

[Install]
WantedBy=multi-user.target
EOF_NV_IPT_SVC
    systemctl daemon-reload >/dev/null 2>&1 || true
    systemctl enable neuroveil-iptables.service >/dev/null 2>&1 || true
fi"#
}

fn collect_cfg_udp_ports(cfg: &serde_json::Value) -> Vec<u16> {
    let mut ports = Vec::new();
    if let Some(inbounds) = cfg["inbounds"].as_array() {
        for ib in inbounds {
            let t = ib["type"].as_str().unwrap_or("");
            if matches!(t, "hysteria2" | "tuic" | "shadowsocks") {
                if let Some(p) = ib["listen_port"].as_u64().map(|v| v as u16) {
                    if p > 0 && !ports.contains(&p) {
                        ports.push(p);
                    }
                }
            }
        }
    }
    if let Some(endpoints) = cfg["endpoints"].as_array() {
        for ep in endpoints {
            if ep["type"].as_str() == Some("wireguard") {
                if let Some(p) = ep["listen_port"].as_u64().map(|v| v as u16) {
                    if p > 0 && !ports.contains(&p) {
                        ports.push(p);
                    }
                }
            }
        }
    }
    ports
}

fn allocate_free_port(preferred: u16, used: &mut HashSet<u16>, is_high_udp: bool) -> u16 {
    if !is_high_udp && preferred > 0 && !used.contains(&preferred) {
        used.insert(preferred);
        return preferred;
    }
    if is_high_udp && preferred >= 1024 && !used.contains(&preferred) {
        used.insert(preferred);
        return preferred;
    }
    if !is_high_udp {
        let mut candidates = Vec::new();
        if preferred > 0 && preferred < 60000 {
            for step in 1u16..=25u16 {
                let c = preferred.saturating_add(step * 1000);
                if c > 1024 && c < 65000 {
                    candidates.push(c);
                }
            }
            for step in 1u16..=50u16 {
                let c = preferred.saturating_add(step);
                if c > 1024 && c < 65000 {
                    candidates.push(c);
                }
            }
        }
        candidates.extend_from_slice(&[2053, 2083, 2087, 2096, 8443, 8444, 9443, 9444, 7443, 6443]);
        for c in candidates {
            if !used.contains(&c) {
                used.insert(c);
                return c;
            }
        }
    }
    for _ in 0..500 {
        let p = random_u32_in_range(20000, 58000) as u16;
        if !used.contains(&p) {
            used.insert(p);
            return p;
        }
    }
    for p in 20000u16..=59000u16 {
        if !used.contains(&p) {
            used.insert(p);
            return p;
        }
    }
    preferred.max(10443)
}

fn allocate_free_subnet_octet(used: &mut HashSet<u8>) -> u8 {
    for octet in 0u8..=250u8 {
        if !used.contains(&octet) {
            used.insert(octet);
            return octet;
        }
    }
    10
}

fn generate_random_base64_32() -> String {
    use base64::Engine;
    let u1 = Uuid::new_v4();
    let u2 = Uuid::new_v4();
    let bytes = [u1.as_bytes().as_slice(), u2.as_bytes().as_slice()].concat();
    base64::engine::general_purpose::STANDARD.encode(&bytes)
}

fn random_u32_in_range(min: u32, max: u32) -> u32 {
    if min >= max {
        return min;
    }
    let u = Uuid::new_v4();
    let b = u.as_bytes();
    let n = u32::from_ne_bytes([b[0], b[1], b[2], b[3]]);
    min + (n % (max - min + 1))
}

static SSH_KNOWN_HOSTS_LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();

fn known_hosts_path() -> std::path::PathBuf {
    crate::get_app_data_dir().join("ssh_known_hosts.json")
}

fn normalize_host_key_id(host: &str, port: u16) -> String {
    let clean = strip_ip_brackets(host).to_lowercase();
    let p = if port == 0 { 22 } else { port };
    format!("{}:{}", clean, p)
}

fn load_known_hosts() -> std::collections::BTreeMap<String, String> {
    let path = known_hosts_path();
    let Ok(raw) = std::fs::read_to_string(path) else {
        return std::collections::BTreeMap::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_known_hosts(map: &std::collections::BTreeMap<String, String>) {
    let path = known_hosts_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(map) {
        let _ = std::fs::write(path, json);
    }
}

pub fn reset_vps_host_key(host: &str, port: u16) -> Result<bool, String> {
    let lock = SSH_KNOWN_HOSTS_LOCK.get_or_init(|| std::sync::Mutex::new(()));
    let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    let key_id = normalize_host_key_id(host, port);
    let mut map = load_known_hosts();
    let removed = map.remove(&key_id).is_some();
    if removed {
        save_known_hosts(&map);
    }
    Ok(removed)
}

struct SshClientHandler {
    host_key_id: String,
    app: AppHandle,
    mismatch_err: Arc<std::sync::Mutex<Option<String>>>,
}

impl client::Handler for SshClientHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server_public_key: &russh::keys::PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let fp = match server_public_key {
            russh::keys::PublicKeyOrCertificate::PublicKey { key, .. } => {
                key.fingerprint(HashAlg::Sha256).to_string()
            }
            russh::keys::PublicKeyOrCertificate::Certificate(c) => {
                c.public_key().fingerprint(HashAlg::Sha256).to_string()
            }
        };
        let lock = SSH_KNOWN_HOSTS_LOCK.get_or_init(|| std::sync::Mutex::new(()));
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut map = load_known_hosts();
        if let Some(saved_fp) = map.get(&self.host_key_id) {
            if saved_fp == &fp {
                return Ok(true);
            }
            let msg = format!(
                "SSH_HOST_KEY_CHANGED: Отпечаток сервера {} ИЗМЕНИЛСЯ! Сохранённый: {}, полученный: {}. Возможна переустановка ОС на VPS или MITM-подмена. Если вы переустанавливали сервер — нажмите «Сбросить отпечаток».",
                self.host_key_id, saved_fp, fp
            );
            emit_log(&self.app, &msg);
            if let Ok(mut slot) = self.mismatch_err.lock() {
                *slot = Some(msg);
            }
            return Ok(false);
        }
        map.insert(self.host_key_id.clone(), fp.clone());
        save_known_hosts(&map);
        emit_log(
            &self.app,
            &format!("[SSH TOFU] Отпечаток сервера {} запомнен: {}", self.host_key_id, fp),
        );
        Ok(true)
    }
}

static ACTIVE_TUNNEL_DIRECT_SOCKS_PORT: AtomicU16 = AtomicU16::new(0);

pub fn set_active_tunnel_socks_port(port: u16) {
    ACTIVE_TUNNEL_DIRECT_SOCKS_PORT.store(port, Ordering::Relaxed);
}

fn emit_log(app: &AppHandle, msg: &str) {
    let timestamp = chrono::Local::now().format("%H:%M:%S").to_string();
    let line = format!("[{}] {}", timestamp, msg);
    let _ = app.emit("vps-log", line);
}

async fn connect_via_socks5(
    proxy_addr: &str,
    target_host: &str,
    target_port: u16,
) -> Result<TcpStream, String> {
    let mut stream = tokio::time::timeout(Duration::from_secs(10), TcpStream::connect(proxy_addr))
        .await
        .map_err(|_| format!("Таймаут подключения к прокси {}", proxy_addr))?
        .map_err(|e| format!("Не удалось подключиться к прокси {}: {}", proxy_addr, e))?;
    let _ = stream.set_nodelay(true);

    // SOCKS5 greeting + CONNECT with explicit handshake timeout
    let clean_target = strip_ip_brackets(target_host);
    tokio::time::timeout(Duration::from_secs(15), async {
        // SOCKS5 greeting: VER=5, NMETHODS=1, METHOD=0 (No auth)
        stream
            .write_all(&[0x05, 0x01, 0x00])
            .await
            .map_err(|e| e.to_string())?;

        let mut reply = [0u8; 2];
        stream
            .read_exact(&mut reply)
            .await
            .map_err(|e| format!("Прокси {} не ответил по SOCKS5: {}", proxy_addr, e))?;

        if reply[0] != 0x05 || reply[1] != 0x00 {
            return Err(format!("Прокси {} отклонил SOCKS5 без авторизации", proxy_addr));
        }

        // SOCKS5 CONNECT request (ATYP=0x01 IPv4, 0x04 IPv6, 0x03 domain)
        let mut req = Vec::with_capacity(24 + clean_target.len());
        req.push(0x05); // VER
        req.push(0x01); // CMD = CONNECT
        req.push(0x00); // RSV
        if let Ok(v4) = clean_target.parse::<std::net::Ipv4Addr>() {
            req.push(0x01); // ATYP = IPv4
            req.extend_from_slice(&v4.octets());
        } else if let Ok(v6) = clean_target.parse::<std::net::Ipv6Addr>() {
            req.push(0x04); // ATYP = IPv6
            req.extend_from_slice(&v6.octets());
        } else {
            let host_bytes = clean_target.as_bytes();
            if host_bytes.len() > 255 {
                return Err("Имя хоста превышает 255 байт для SOCKS5".to_string());
            }
            req.push(0x03); // ATYP = DOMAINNAME
            req.push(host_bytes.len() as u8);
            req.extend_from_slice(host_bytes);
        }
        req.push((target_port >> 8) as u8);
        req.push((target_port & 0xff) as u8);

        stream.write_all(&req).await.map_err(|e| e.to_string())?;

        let mut hdr = [0u8; 4];
        stream
            .read_exact(&mut hdr)
            .await
            .map_err(|e| format!("Ошибка чтения ответа SOCKS5: {}", e))?;

        if hdr[1] != 0x00 {
            return Err(format!(
                "Прокси не смог соединиться с {} (SOCKS5 код {})",
                format_host_port(&clean_target, target_port),
                hdr[1]
            ));
        }

        // Drain bound address
        match hdr[3] {
            0x01 => {
                let mut buf = [0u8; 6];
                let _ = stream.read_exact(&mut buf).await;
            }
            0x03 => {
                let mut len = [0u8; 1];
                let _ = stream.read_exact(&mut len).await;
                let mut buf = vec![0u8; (len[0] as usize) + 2];
                let _ = stream.read_exact(&mut buf).await;
            }
            0x04 => {
                let mut buf = [0u8; 18];
                let _ = stream.read_exact(&mut buf).await;
            }
            _ => {}
        }
        Ok::<(), String>(())
    })
    .await
    .map_err(|_| format!("Таймаут SOCKS5-рукопожатия через прокси {}", proxy_addr))??;

    Ok(stream)
}

async fn connect_via_http_connect(
    proxy_addr: &str,
    target_host: &str,
    target_port: u16,
) -> Result<TcpStream, String> {
    if target_host.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("Некорректный хост для HTTP CONNECT".to_string());
    }
    let mut stream = tokio::time::timeout(Duration::from_secs(10), TcpStream::connect(proxy_addr))
        .await
        .map_err(|_| format!("Таймаут подключения к HTTP-прокси {}", proxy_addr))?
        .map_err(|e| format!("Не удалось подключиться к HTTP-прокси {}: {}", proxy_addr, e))?;
    let _ = stream.set_nodelay(true);

    let authority = format_host_port(target_host, target_port);
    let req = format!(
        "CONNECT {0} HTTP/1.1\r\nHost: {0}\r\nProxy-Connection: Keep-Alive\r\n\r\n",
        authority
    );
    tokio::time::timeout(Duration::from_secs(15), async {
        stream
            .write_all(req.as_bytes())
            .await
            .map_err(|e| e.to_string())?;

        // Read byte-by-byte until end of HTTP headers (\r\n\r\n) so we never consume SSH banner bytes
        let mut resp_bytes = Vec::with_capacity(256);
        let mut b = [0u8; 1];
        while resp_bytes.len() < 8192 {
            let n = stream
                .read(&mut b)
                .await
                .map_err(|e| format!("Ошибка чтения ответа HTTP CONNECT: {}", e))?;
            if n == 0 {
                break;
            }
            resp_bytes.push(b[0]);
            if resp_bytes.ends_with(b"\r\n\r\n") {
                break;
            }
        }
        let resp = String::from_utf8_lossy(&resp_bytes);
        if !resp.starts_with("HTTP/1.1 200") && !resp.starts_with("HTTP/1.0 200") {
            return Err(format!(
                "HTTP-прокси вернул ошибку: {}",
                resp.lines().next().unwrap_or("Unknown")
            ));
        }
        Ok::<(), String>(())
    })
    .await
    .map_err(|_| format!("Таймаут HTTP CONNECT через прокси {}", proxy_addr))??;

    Ok(stream)
}

async fn detect_active_tunnel_proxies() -> Vec<String> {
    let mut candidate_ports: Vec<u16> = Vec::new();
    let direct_socks = ACTIVE_TUNNEL_DIRECT_SOCKS_PORT.load(Ordering::Relaxed);
    if direct_socks > 0 {
        candidate_ports.push(direct_socks);
    }
    for p in [2081u16, 2082, 2083, 2084, 2080, 10808, 10809, 7890, 1080] {
        if !candidate_ports.contains(&p) {
            candidate_ports.push(p);
        }
    }

    let mut found = Vec::new();
    for port in candidate_ports {
        let addr = format!("127.0.0.1:{}", port);
        if tokio::time::timeout(
            Duration::from_millis(220),
            TcpStream::connect(&addr),
        )
        .await
        .map(|r| r.is_ok())
        .unwrap_or(false)
        {
            found.push(format!("socks5://{}", addr));
        }
    }
    found
}

#[derive(Clone, Copy)]
enum SshAuthMethod<'a> {
    Password(&'a str),
    PublicKey {
        private_key: &'a str,
        passphrase: Option<&'a str>,
    },
}

fn decode_ssh_private_key(
    private_key_pem: &str,
    passphrase: Option<&str>,
) -> Result<PrivateKey, String> {
    let trimmed = private_key_pem.trim();
    if trimmed.is_empty() {
        return Err("Приватный SSH-ключ не указан.".to_string());
    }
    let pass_opt = passphrase.map(|s| s.trim()).filter(|s| !s.is_empty());
    russh_keys::decode_secret_key(trimmed, pass_opt).map_err(|e| {
        let msg = e.to_string();
        if msg.to_lowercase().contains("encrypted") || matches!(e, russh_keys::Error::KeyIsEncrypted) {
            "Приватный SSH-ключ защищён кодовой фразой (passphrase). Введите её и повторите.".to_string()
        } else if pass_opt.is_some()
            && (msg.to_lowercase().contains("decrypt")
                || msg.to_lowercase().contains("corrupt")
                || msg.to_lowercase().contains("mac")
                || msg.to_lowercase().contains("padding"))
        {
            "Неверная кодовая фраза (passphrase) для SSH-ключа или повреждённый ключ.".to_string()
        } else {
            format!("Некорректный формат приватного SSH-ключа: {}", msg)
        }
    })
}

fn is_ssh_auth_failure(err: &str) -> bool {
    err.contains("Неверный логин или пароль SSH")
        || err.contains("Сервер отклонил SSH-ключ")
        || err.contains("Некорректный формат приватного SSH-ключа")
        || err.contains("Приватный SSH-ключ")
        || err.contains("Неверная кодовая фраза")
}

async fn connect_ssh_endpoint_single_with_auth(
    app: &AppHandle,
    host: &str,
    port: u16,
    username: &str,
    auth: SshAuthMethod<'_>,
    proxy_raw: &str,
) -> Result<Handle<SshClientHandler>, String> {
    // Validate key up front before opening TCP connection
    let decoded_key = match auth {
        SshAuthMethod::PublicKey {
            private_key,
            passphrase,
        } => Some(Arc::new(decode_ssh_private_key(private_key, passphrase)?)),
        SshAuthMethod::Password(_) => None,
    };

    let clean_host = strip_ip_brackets(host);
    let proxy_raw = proxy_raw.trim();

    let tcp_stream = if !proxy_raw.is_empty() {
        let clean_proxy = proxy_raw
            .trim_start_matches("socks5://")
            .trim_start_matches("socks5h://")
            .trim_start_matches("http://")
            .trim_start_matches("https://")
            .trim();

        emit_log(
            app,
            &format!(
                "Подключение к {} через активный туннель ({})...",
                format_host_port(&clean_host, port),
                clean_proxy
            ),
        );

        if proxy_raw.starts_with("http://") {
            connect_via_http_connect(clean_proxy, &clean_host, port).await?
        } else {
            match connect_via_socks5(clean_proxy, &clean_host, port).await {
                Ok(s) => s,
                Err(_) => connect_via_http_connect(clean_proxy, &clean_host, port).await?,
            }
        }
    } else {
        let addr_display = format_host_port(&clean_host, port);
        let addrs: Vec<SocketAddr> = (clean_host.as_str(), port)
            .to_socket_addrs()
            .map_err(|e| format!("Не удалось разрешить адрес {}: {}", addr_display, e))?
            .collect();

        let addr = *addrs
            .first()
            .ok_or_else(|| format!("Не найден IP-адрес для {}", addr_display))?;

        let s = tokio::time::timeout(Duration::from_secs(7), TcpStream::connect(addr))
            .await
            .map_err(|_| {
                format!(
                    "Таймаут TCP-соединения с {}. Проверьте IP или блокировку со стороны провайдера.",
                    addr_display
                )
            })?
            .map_err(|e| format!("Ошибка TCP-подключения к {}: {}", addr_display, e))?;
        let _ = s.set_nodelay(true);
        emit_log(
            app,
            &format!(
                "TCP-порт {} открыт ({}). Выполнение SSH-рукопожатия (обмен ключами)...",
                port,
                if addr.is_ipv6() { "IPv6" } else { "IPv4" }
            ),
        );
        s
    };

    let config = Arc::new(client::Config {
        inactivity_timeout: Some(Duration::from_secs(180)),
        preferred: Preferred::DEFAULT,
        ..Default::default()
    });

    let host_key_id = normalize_host_key_id(&clean_host, port);
    let mismatch_err = Arc::new(std::sync::Mutex::new(None));
    let handler = SshClientHandler {
        host_key_id,
        app: app.clone(),
        mismatch_err: mismatch_err.clone(),
    };

    let mut session = tokio::time::timeout(
        Duration::from_secs(25),
        client::connect_stream(config, tcp_stream, handler),
    )
    .await
    .map_err(|_| {
        format!(
            "Таймаут SSH-рукопожатия с {}:{} (сервер не ответил вовремя). Проверьте доступность SSH или используйте VNC-консоль хостинга.",
            clean_host, port
        )
    })?
    .map_err(|e| {
        if let Ok(slot) = mismatch_err.lock() {
            if let Some(ref m) = *slot {
                return m.clone();
            }
        }
        format!("Ошибка SSH-рукопожатия с {}: {}", clean_host, e)
    })?;

    match auth {
        SshAuthMethod::PublicKey { .. } => {
            let key = decoded_key.ok_or_else(|| "Приватный SSH-ключ не загружен.".to_string())?;
            let hash_alg = if key.algorithm().is_rsa() {
                session
                    .best_supported_rsa_hash()
                    .await
                    .ok()
                    .flatten()
                    .flatten()
                    .or(Some(HashAlg::Sha256))
            } else {
                None
            };
            let auth_res = session
                .authenticate_publickey(username.trim(), PrivateKeyWithHashAlg::new(key, hash_alg))
                .await
                .map_err(|e| format!("Ошибка авторизации по SSH-ключу: {}", e))?;
            if !auth_res.success() {
                return Err(
                    "Сервер отклонил SSH-ключ. Убедитесь, что публичный ключ добавлен в ~/.ssh/authorized_keys на VPS."
                        .to_string(),
                );
            }
        }
        SshAuthMethod::Password(password) => {
            let auth_res = session
                .authenticate_password(username.trim(), password)
                .await
                .map_err(|e| format!("Ошибка авторизации SSH: {}", e))?;

            if !auth_res.success() {
                let ki = session
                    .authenticate_keyboard_interactive_start(username.trim(), None::<String>)
                    .await
                    .map_err(|e| format!("Ошибка авторизации SSH: {}", e))?;

                match ki {
                    KeyboardInteractiveAuthResponse::Success => {}
                    KeyboardInteractiveAuthResponse::InfoRequest { prompts, .. } => {
                        let responses = vec![password.to_string(); prompts.len()];
                        let ki2 = session
                            .authenticate_keyboard_interactive_respond(responses)
                            .await
                            .map_err(|e| format!("Ошибка авторизации SSH: {}", e))?;
                        if !matches!(ki2, KeyboardInteractiveAuthResponse::Success) {
                            return Err("Неверный логин или пароль SSH".to_string());
                        }
                    }
                    _ => return Err("Неверный логин или пароль SSH".to_string()),
                }
            }
        }
    }

    Ok(session)
}

async fn connect_ssh_endpoint_with_auth(
    app: &AppHandle,
    host: &str,
    port: u16,
    username: &str,
    auth: SshAuthMethod<'_>,
    proxy_raw: &str,
) -> Result<Handle<SshClientHandler>, String> {
    let trimmed_proxy = proxy_raw.trim();

    // Explicit "auto_vpn" mode: route SSH immediately through active local VPN proxy without waiting for direct timeout
    if trimmed_proxy.eq_ignore_ascii_case("auto_vpn") || trimmed_proxy.eq_ignore_ascii_case("auto")
    {
        let proxies = detect_active_tunnel_proxies().await;
        if proxies.is_empty() {
            return Err(
                "Активный локальный VPN-прокси не найден (подключите рабочий VPN в NeuroVeil или укажите SOCKS5/HTTP прокси вручную)."
                    .to_string(),
            );
        }
        let mut last_err = String::new();
        for p in &proxies {
            match connect_ssh_endpoint_single_with_auth(app, host, port, username, auth, p).await {
                Ok(sess) => {
                    emit_log(
                        app,
                        &format!(
                            "SSH-соединение с {}:{} установлено через активный VPN ({})!",
                            host.trim(),
                            port,
                            p
                        ),
                    );
                    return Ok(sess);
                }
                Err(e) => {
                    if is_ssh_auth_failure(&e) {
                        return Err(e);
                    }
                    emit_log(app, &format!("Через туннель {} не удалось: {}", p, e));
                    last_err = format!("{} -> {}", p, e);
                }
            }
        }
        return Err(format!(
            "Не удалось подключиться к {}:{} через активный VPN ({}). Если на сервере-прокси включён «Блок RU», он может блокировать доступ к этому IP.",
            host.trim(),
            port,
            last_err
        ));
    }

    match connect_ssh_endpoint_single_with_auth(app, host, port, username, auth, trimmed_proxy)
        .await
    {
        Ok(sess) => Ok(sess),
        Err(first_err) => {
            if is_ssh_auth_failure(&first_err) {
                return Err(first_err);
            }
            let proxies = detect_active_tunnel_proxies().await;
            let mut last_tunnel_err: Option<(String, String)> = None;
            for tunnel_proxy in proxies {
                if trimmed_proxy == tunnel_proxy {
                    continue;
                }
                emit_log(
                    app,
                    &format!(
                        "Прямое SSH-подключение не удалось ({}). Повторная попытка через активный VPN ({})...",
                        first_err, tunnel_proxy
                    ),
                );
                match connect_ssh_endpoint_single_with_auth(
                    app,
                    host,
                    port,
                    username,
                    auth,
                    &tunnel_proxy,
                )
                .await
                {
                    Ok(sess) => {
                        emit_log(
                            app,
                            &format!(
                                "SSH-соединение с {}:{} успешно установлено через активный VPN ({})!",
                                host.trim(),
                                port,
                                tunnel_proxy
                            ),
                        );
                        return Ok(sess);
                    }
                    Err(tunnel_err) => {
                        if is_ssh_auth_failure(&tunnel_err) {
                            return Err(tunnel_err);
                        }
                        emit_log(
                            app,
                            &format!(
                                "Попытка через активный туннель {} не удалась: {}",
                                tunnel_proxy, tunnel_err
                            ),
                        );
                        last_tunnel_err = Some((tunnel_proxy, tunnel_err));
                    }
                }
            }
            if let Some((tp, te)) = last_tunnel_err {
                return Err(format!(
                    "{}\nТакже пробовали через активный VPN ({}): {}",
                    first_err, tp, te
                ));
            }
            Err(first_err)
        }
    }
}

async fn connect_ssh_endpoint(
    app: &AppHandle,
    host: &str,
    port: u16,
    username: &str,
    password: &str,
    proxy_raw: &str,
) -> Result<Handle<SshClientHandler>, String> {
    connect_ssh_endpoint_with_auth(
        app,
        host,
        port,
        username,
        SshAuthMethod::Password(password),
        proxy_raw,
    )
    .await
}

async fn connect_ssh(
    app: &AppHandle,
    creds: &VpsCredentials,
) -> Result<Handle<SshClientHandler>, String> {
    let host = creds.host.trim();
    let port = creds.ssh_port;
    let proxy_raw = creds.ssh_proxy.trim();

    let use_key = creds.ssh_auth_mode.trim().eq_ignore_ascii_case("key")
        || (creds.password.trim().is_empty() && !creds.ssh_private_key.trim().is_empty());

    let auth = if use_key {
        SshAuthMethod::PublicKey {
            private_key: creds.ssh_private_key.trim(),
            passphrase: if creds.ssh_key_passphrase.trim().is_empty() {
                None
            } else {
                Some(creds.ssh_key_passphrase.trim())
            },
        }
    } else {
        SshAuthMethod::Password(&creds.password)
    };

    connect_ssh_endpoint_with_auth(app, host, port, &creds.username, auth, proxy_raw).await
}

async fn run_remote_cmd(
    session: &Handle<SshClientHandler>,
    cmd: &str,
) -> Result<(u32, String), String> {
    let channel = session
        .channel_open_session()
        .await
        .map_err(|e| format!("Ошибка открытия SSH-канала: {}", e))?;

    // Linux MAX_ARG_STRLEN is 128 KiB per argv element; sshd runs `bash -c <cmd>`.
    // Stream large scripts over stdin so we never hit `/bin/bash: Argument list too long`.
    let use_stdin_stream = cmd.len() > 32_768;
    if use_stdin_stream {
        channel
            .exec(true, "command -v bash >/dev/null 2>&1 && exec bash -s || exec sh -s")
            .await
            .map_err(|e| format!("Ошибка отправки SSH-команды: {}", e))?;
    } else {
        channel
            .exec(true, cmd)
            .await
            .map_err(|e| format!("Ошибка отправки SSH-команды: {}", e))?;
    }

    let (mut read_half, write_half) = channel.split();
    let script_bytes = if use_stdin_stream {
        let mut b = cmd.as_bytes().to_vec();
        if !b.ends_with(b"\n") {
            b.push(b'\n');
        }
        Some(b)
    } else {
        None
    };

    let write_fut = async move {
        if let Some(bytes) = script_bytes {
            write_half
                .data(std::io::Cursor::new(bytes))
                .await
                .map_err(|e| format!("Ошибка передачи SSH-скрипта в stdin: {}", e))?;
            write_half
                .eof()
                .await
                .map_err(|e| format!("Ошибка закрытия SSH stdin: {}", e))?;
        }
        Ok::<(), String>(())
    };

    let read_fut = async move {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let mut exit_code: Option<u32> = None;

        while let Some(msg) = read_half.wait().await {
            match msg {
                ChannelMsg::Data { ref data } => {
                    stdout.extend_from_slice(data);
                }
                ChannelMsg::ExtendedData { ref data, ext } => {
                    if ext == 1 {
                        stderr.extend_from_slice(data);
                    }
                }
                ChannelMsg::ExitStatus { exit_status } => {
                    exit_code = Some(exit_status);
                }
                ChannelMsg::ExitSignal { .. } => {
                    exit_code = Some(137);
                }
                _ => {}
            }
        }
        (exit_code, stdout, stderr)
    };

    let (write_res, (exit_code_opt, stdout, stderr)) = tokio::join!(write_fut, read_fut);
    let exit_code = match exit_code_opt {
        Some(c) => c,
        None => {
            if let Err(e) = write_res {
                return Err(e);
            }
            return Err("SSH-канал закрылся без кода завершения команды".to_string());
        }
    };
    if let Err(e) = write_res {
        if exit_code == 0 {
            return Err(e);
        }
    }

    let out_str = String::from_utf8_lossy(&stdout).trim().to_string();
    let err_str = String::from_utf8_lossy(&stderr).trim().to_string();

    let combined = if err_str.is_empty() {
        out_str
    } else if out_str.is_empty() {
        err_str
    } else {
        format!("{}\n{}", out_str, err_str)
    };

    Ok((exit_code, combined))
}

async fn detect_vps_public_ips(session: &Handle<SshClientHandler>) -> (Option<String>, Option<String>) {
    let cmd = r#"
V4=$(ip -4 -o addr show scope global 2>/dev/null | awk '$2 !~ /^(docker|br-|veth|tun|wg|awg|virbr|lo)/ {split($4,a,"/"); print a[1]}' | grep -vE '^(10\.|172\.(1[6-9]|2[0-9]|3[0-1])\.|192\.168\.|127\.|169\.254\.)' | head -n 1)
if [ -z "$V4" ]; then
  V4=$(ip -4 -o addr show scope global 2>/dev/null | awk '$2 !~ /^(docker|br-|veth|tun|wg|awg|virbr|lo)/ {split($4,a,"/"); print a[1]}' | head -n 1)
fi
V6=$(ip -6 -o addr show scope global -deprecated 2>/dev/null | awk '$2 !~ /^(docker|br-|veth|tun|wg|awg|virbr|lo)/ {split($4,a,"/"); print a[1]}' | grep -viE '^(fe80:|fc|fd|::1$)' | head -n 1)
if [ -z "$V6" ]; then
  V6=$(ip -6 -o addr show scope global 2>/dev/null | awk '$2 !~ /^(docker|br-|veth|tun|wg|awg|virbr|lo)/ {split($4,a,"/"); print a[1]}' | grep -viE '^(fe80:|fc|fd|::1$)' | head -n 1)
fi
echo "V4=$V4"
echo "V6=$V6"
"#;
    let (_, out) = run_remote_cmd(session, cmd).await.unwrap_or((1, String::new()));
    let mut ipv4: Option<String> = None;
    let mut ipv6: Option<String> = None;
    for line in out.lines() {
        let l = line.trim();
        if let Some(v) = l.strip_prefix("V4=") {
            let clean = v.trim();
            if clean.parse::<std::net::Ipv4Addr>().is_ok() {
                ipv4 = Some(clean.to_string());
            }
        } else if let Some(v) = l.strip_prefix("V6=") {
            let clean = v.trim();
            if clean.parse::<std::net::Ipv6Addr>().is_ok() {
                ipv6 = Some(clean.to_string());
            }
        }
    }
    (ipv4, ipv6)
}

fn resolve_connect_host(creds: &VpsCredentials, detected_v6: Option<&str>) -> String {
    if creds.use_ipv6 {
        if let Some(ref manual_v6) = creds.ipv6_host {
            let clean = strip_ip_brackets(manual_v6);
            if !clean.is_empty() {
                return clean;
            }
        }
        if let Some(v6) = detected_v6 {
            let clean = strip_ip_brackets(v6);
            if !clean.is_empty() {
                return clean;
            }
        }
    }
    strip_ip_brackets(&creds.host)
}

pub async fn test_single_endpoint(
    app: &AppHandle,
    host: &str,
    port: u16,
    username: &str,
    password: &str,
    proxy_raw: &str,
) -> Result<String, String> {
    let clean_host = host.trim();
    if clean_host.is_empty() {
        return Err("Укажите IP-адрес или домен сервера".to_string());
    }
    if password.is_empty() {
        return Err("Укажите пароль root / SSH".to_string());
    }

    emit_log(
        app,
        &format!(
            "Проверка доступности {}:{} (пользователь: {})...",
            clean_host, port, username.trim()
        ),
    );

    let t0 = std::time::Instant::now();
    let sess = connect_ssh_endpoint(app, clean_host, port, username, password, proxy_raw).await?;
    let ping_ms = t0.elapsed().as_millis();

    let (_, info) = run_remote_cmd(
        &sess,
        "uname -srm && (grep PRETTY_NAME /etc/os-release | cut -d= -f2 | tr -d '\"' || true)",
    )
    .await?;

    let _ = sess
        .disconnect(russh::Disconnect::ByApplication, "test completed", "en")
        .await;

    let summary = info.lines().collect::<Vec<_>>().join(" • ");
    let result = format!("{} мс • {}", ping_ms, summary);
    emit_log(
        app,
        &format!("Сервер {}:{} доступен! ({})", clean_host, port, result),
    );
    Ok(result)
}

pub async fn test_ssh_connection(app: &AppHandle, creds: &VpsCredentials) -> Result<String, String> {
    emit_log(
        app,
        &format!(
            "Проверка SSH-подключения к {}:{} (пользователь: {})...",
            creds.host, creds.ssh_port, creds.username
        ),
    );

    let sess = connect_ssh(app, creds).await?;
    let (_, info) = run_remote_cmd(
        &sess,
        "uname -srm && (grep PRETTY_NAME /etc/os-release | cut -d= -f2 | tr -d '\"' || true)",
    )
    .await?;
    let _ = sess
        .disconnect(russh::Disconnect::ByApplication, "check completed", "en")
        .await;
    let summary = info.lines().collect::<Vec<_>>().join(" | ");
    emit_log(app, &format!("Успешное подключение! Система: {}", summary));
    Ok(summary)
}

async fn rollback_failed_container(
    sess: &Handle<SshClientHandler>,
    cid: &str,
    cdir: &str,
    use_docker: bool,
) {
    let docker_part = if use_docker {
        format!("docker rm -f \"neuroveil-{cid}\" >/dev/null 2>&1 || true\n")
    } else {
        String::new()
    };
    let cleanup_cmd = format!(
        "{docker_part}\
         systemctl stop \"neuroveil-{cid}\" \"neuroveil-enigma-{cid}\" \"neuroveil-hydra-{cid}\" \"neuroveil-veil-{cid}\" \"neuroveil-obscure-{cid}\" >/dev/null 2>&1 || true\n\
         systemctl disable \"neuroveil-{cid}\" \"neuroveil-enigma-{cid}\" \"neuroveil-hydra-{cid}\" \"neuroveil-veil-{cid}\" \"neuroveil-obscure-{cid}\" >/dev/null 2>&1 || true\n\
         for pf in \"{cdir}/enigma.pid\" \"{cdir}/hydra.pid\" \"{cdir}/veil.pid\" \"{cdir}/obscure.pid\"; do [ -f \"$pf\" ] && kill \"$(cat \"$pf\" 2>/dev/null)\" >/dev/null 2>&1 || true; done\n\
         rm -f \"/etc/systemd/system/neuroveil-{cid}.service\" \"/etc/systemd/system/neuroveil-enigma-{cid}.service\" \"/etc/systemd/system/neuroveil-hydra-{cid}.service\" \"/etc/systemd/system/neuroveil-veil-{cid}.service\" \"/etc/systemd/system/neuroveil-obscure-{cid}.service\" \"/var/log/neuroveil-enigma-{cid}.log\" \"/var/log/neuroveil-hydra-{cid}.log\" \"/var/log/neuroveil-veil-{cid}.log\" \"/var/log/neuroveil-obscure-{cid}.log\"\n\
         systemctl daemon-reload >/dev/null 2>&1 || true\n\
         rm -rf \"{cdir}\"\n"
    );
    let _ = run_remote_cmd(sess, &cleanup_cmd).await;
}

pub async fn deploy_vps(app: &AppHandle, creds: &VpsCredentials) -> Result<DeployResult, String> {
    let mut creds = creds.clone();
    // Removed standalone protocols (kept disabled so legacy state never deploys them;
    // ShadowTLS v3 keeps its internal 127.0.0.1 loopback backend independently).
    creds.deploy_ss = false;
    creds.deploy_ssh = false;
    creds.deploy_vless_ws = false;
    creds.deploy_webrtc = false;
    creds.deploy_enigma = false;

    let any_proto = creds.deploy_vless
        || creds.deploy_hy2
        || creds.deploy_tuic
        || creds.deploy_awg
        || creds.deploy_awg_quic
        || creds.deploy_awg_vless
        || creds.deploy_awg2
        || creds.deploy_wg
        || creds.deploy_enigma
        || creds.deploy_hydra
        || creds.deploy_veil
        || creds.deploy_obscure
        || creds.deploy_shadowtls;

    if !any_proto {
        return Err("Выберите хотя бы один протокол для развертывания (Veil, Obscure, Enigma v2 Hydra, VLESS Reality, Amnezia 3.1, Гибрид AWG + Reality, WireGuard или Hysteria 2)".to_string());
    }

    let need_vless_server = creds.deploy_vless || creds.deploy_awg_vless;
    let need_awg_server = creds.deploy_awg || creds.deploy_awg_quic || creds.deploy_awg_vless;
    let need_singbox_container = need_vless_server
        || need_awg_server
        || creds.deploy_hy2
        || creds.deploy_tuic
        || creds.deploy_awg2
        || creds.deploy_wg
        || creds.deploy_enigma
        || creds.deploy_hydra
        || creds.deploy_shadowtls;
    let need_container = need_singbox_container || creds.deploy_veil || creds.deploy_obscure;
    if need_awg_server && (creds.awg_port == 0 || creds.awg_port == 51820) {
        creds.awg_port = random_u32_in_range(20000, 55000) as u16;
        emit_log(app, &format!("Авто-рандомизация: выбран порт Amnezia 3.1 UDP {}", creds.awg_port));
    }
    if creds.deploy_awg2 && (creds.awg2_port == 0 || creds.awg2_port == 51821 || creds.awg2_port == 51820) {
        creds.awg2_port = random_u32_in_range(20000, 55000) as u16;
        emit_log(app, &format!("Авто-рандомизация: выбран порт AmneziaWG 2.0 UDP {}", creds.awg2_port));
    }
    if creds.deploy_wg && creds.wg_port == 0 {
        creds.wg_port = 51820;
    }
    if creds.deploy_enigma && (creds.enigma_port == 0 || creds.enigma_port == 51820 || creds.enigma_port == 51821) {
        creds.enigma_port = random_u32_in_range(20000, 55000) as u16;
        emit_log(app, &format!("Авто-рандомизация: выбран внешний порт Enigma v1 UDP {}", creds.enigma_port));
    }
    if creds.deploy_hydra && creds.hydra_port == 0 {
        creds.hydra_port = 2053;
    }
    if creds.deploy_veil && creds.veil_port == 0 {
        creds.veil_port = 2083;
    }
    if creds.deploy_obscure && creds.obscure_port == 0 {
        creds.obscure_port = 2087;
    }
    if need_vless_server && creds.vless_port == 0 {
        creds.vless_port = 443;
    }

    let ssh_port = if creds.ssh_port == 0 { 22 } else { creds.ssh_port };
    let container_id = format!("c_{}", &Uuid::new_v4().simple().to_string()[..6]);
    let container_dir = format!("/opt/neuroveil/containers/{}", container_id);

    emit_log(
        app,
        &format!(
            "=== Старт развертывания нового контейнера {} на {} ===",
            container_id, creds.host
        ),
    );
    let sess = connect_ssh(app, &creds).await?;
    emit_log(app, "SSH-соединение установлено успешно.");

    let (detected_v4, detected_v6) = detect_vps_public_ips(&sess).await;
    if detected_v4.is_some() || detected_v6.is_some() {
        emit_log(
            app,
            &format!(
                "IP-адреса VPS: IPv4={} | IPv6={}",
                detected_v4.as_deref().unwrap_or("—"),
                detected_v6.as_deref().unwrap_or("нет")
            ),
        );
    }

    // 1. Check OS and install dependencies
    emit_log(
        app,
        "Шаг 1/6: Проверка зависимостей (curl, openssl, tar, iproute2, iptables)...",
    );
    let prep_cmd = format!(
        r#"
export DEBIAN_FRONTEND=noninteractive
mkdir -p /etc/ssh/sshd_config.d /opt/neuroveil/containers
echo "Port 22" > /etc/ssh/sshd_config.d/99-neuroveil-ports.conf
if [ "{port}" != "22" ] && [ -n "{port}" ]; then
    echo "Port {port}" >> /etc/ssh/sshd_config.d/99-neuroveil-ports.conf
fi
cat << 'SSHEOF' > /etc/ssh/sshd_config.d/99-neuroveil-performance.conf
UseDNS no
MaxStartups 100:30:300
ClientAliveInterval 30
ClientAliveCountMax 5
LoginGraceTime 30
SSHEOF
rm -f /etc/systemd/system/ssh.socket.d/neuroveil-ports.conf
systemctl daemon-reload >/dev/null 2>&1 || true
systemctl reload ssh >/dev/null 2>&1 || systemctl reload sshd >/dev/null 2>&1 || true

if command -v apt-get >/dev/null 2>&1; then
    apt-get update -y >/dev/null 2>&1 || true
    apt-get install -y curl openssl tar ca-certificates iptables iproute2 >/dev/null 2>&1 || true
elif command -v dnf >/dev/null 2>&1; then
    dnf install -y curl openssl tar ca-certificates iptables iproute >/dev/null 2>&1 || true
elif command -v yum >/dev/null 2>&1; then
    yum install -y curl openssl tar ca-certificates iptables iproute >/dev/null 2>&1 || true
fi
uname -m
"#,
        port = ssh_port
    );
    let (_, arch_out) = run_remote_cmd(&sess, &prep_cmd).await?;
    let arch_line = arch_out.lines().last().unwrap_or("x86_64").trim();
    let sb_arch = if arch_line.contains("aarch64") || arch_line.contains("arm64") {
        "arm64"
    } else {
        "amd64"
    };
    emit_log(
        app,
        &format!(
            "Определена архитектура сервера: {} (sing-box {})",
            arch_line, sb_arch
        ),
    );

    if !need_container {
        // SSH-only deployment
        let _ = run_remote_cmd(
            &sess,
            r#"
mkdir -p /etc/ssh/sshd_config.d
cat << 'EOF' > /etc/ssh/sshd_config.d/99-neuroveil-forwarding.conf
AllowTcpForwarding yes
GatewayPorts clientspecified
TCPKeepAlive yes
ClientAliveInterval 30
ClientAliveCountMax 5
EOF
systemctl reload ssh >/dev/null 2>&1 || systemctl reload sshd >/dev/null 2>&1 || true
"#,
        )
        .await;
        let _ = sess
            .disconnect(russh::Disconnect::ByApplication, "deploy completed", "en")
            .await;

        let connect_host = resolve_connect_host(&creds, detected_v6.as_deref());
        let ssh_name = format!("SSH Tunnel ({})", format_host_port(&connect_host, ssh_port));
        let mut ssh_profile = VpnProfile {
            id: Uuid::new_v4().to_string(),
            name: ssh_name,
            protocol: "ssh".to_string(),
            server: connect_host,
            port: ssh_port,
            sni: if creds.username.trim().is_empty() {
                "root".to_string()
            } else {
                creds.username.trim().to_string()
            },
            password: creds.password.clone(),
            insecure: false,
            up_mbps: 100,
            down_mbps: 100,
            tls_fragment: Some(false),
            pinned_on_pc: Some(true),
            ..Default::default()
        };
        ssh_profile.uri = build_profile_uri(&ssh_profile);

        emit_log(app, "=== Готово! Профиль SSH Tunnel добавлен в клиент ===");
        return Ok(DeployResult {
            success: true,
            message: "Профиль SSH Tunnel настроен и готов к подключению.".to_string(),
            created_profiles: vec![ssh_profile],
            new_ssh_port: None,
            container_id: None,
        });
    }

    // 2. Install sing-box binary (non-destructive if already installed/running!) & check Docker runtime
    let use_docker = if need_singbox_container {
        emit_log(
            app,
            "Шаг 2/6: Проверка ядра sing-box и среды контейнеризации Docker...",
        );
        let install_sb_cmd = format!(
            r#"
set -e
mkdir -p "{cdir}" /opt/neuroveil/containers /tmp/sb-install
if [ ! -x /usr/local/bin/sing-box ]; then
    SB_TAG=$(curl -fsSL https://api.github.com/repos/Leadaxe/sing-box-lx/releases/latest | grep '"tag_name":' | head -n 1 | sed -E 's/.*"([^"]+)".*/\1/')
    if [ -z "$SB_TAG" ]; then SB_TAG="v1.14.4-lx.32"; fi
    SB_VER="${{SB_TAG#v}}"
    URL="https://github.com/Leadaxe/sing-box-lx/releases/download/${{SB_TAG}}/sing-box-${{SB_VER}}-linux-{arch}.tar.gz"
    if ! curl -fsSL "$URL" -o /tmp/sb-install/sb.tar.gz; then
        SB_VER_UP=$(curl -fsSL https://api.github.com/repos/SagerNet/sing-box/releases/latest | grep '"tag_name":' | sed -E 's/.*"v([^"]+)".*/\1/')
        if [ -z "$SB_VER_UP" ]; then SB_VER_UP="1.14.4"; fi
        URL="https://github.com/SagerNet/sing-box/releases/download/v${{SB_VER_UP}}/sing-box-${{SB_VER_UP}}-linux-{arch}.tar.gz"
        curl -fsSL "$URL" -o /tmp/sb-install/sb.tar.gz
    fi
    tar -xzf /tmp/sb-install/sb.tar.gz -C /tmp/sb-install
    mv -f /tmp/sb-install/sing-box-*/sing-box /usr/local/bin/sing-box.tmp
    chmod +x /usr/local/bin/sing-box.tmp
    mv -f /usr/local/bin/sing-box.tmp /usr/local/bin/sing-box
fi
rm -rf /tmp/sb-install

DOCKER_OK=0
if ! command -v docker >/dev/null 2>&1; then
    if command -v apt-get >/dev/null 2>&1; then
        apt-get install -y docker.io >/dev/null 2>&1 || true
    fi
    if ! command -v docker >/dev/null 2>&1; then
        curl -fsSL https://get.docker.com | sh >/dev/null 2>&1 || true
    fi
fi
if command -v docker >/dev/null 2>&1; then
    systemctl enable --now docker >/dev/null 2>&1 || true
    if docker info >/dev/null 2>&1; then
        if docker image inspect debian:bookworm-slim >/dev/null 2>&1 || docker pull debian:bookworm-slim >/dev/null 2>&1; then
            DOCKER_OK=1
        fi
    fi
fi
echo "SB_VER=$(/usr/local/bin/sing-box version | head -n 1)"
echo "DOCKER_OK=$DOCKER_OK"
"#,
            cdir = container_dir,
            arch = sb_arch
        );
        let (code, sb_ver_out) = run_remote_cmd(&sess, &install_sb_cmd).await?;
        if code != 0 {
            return Err(format!("Ошибка установки sing-box на сервере: {}", sb_ver_out));
        }
        let ud = sb_ver_out.lines().any(|l| l.trim() == "DOCKER_OK=1");
        let sb_ver_line = sb_ver_out
            .lines()
            .find(|l| l.starts_with("SB_VER="))
            .map(|l| l.trim_start_matches("SB_VER="))
            .unwrap_or("sing-box");
        emit_log(
            app,
            &format!(
                "Ядро: {} | Среда контейнера: {}",
                sb_ver_line,
                if ud {
                    format!("Docker (neuroveil-{})", container_id)
                } else {
                    format!("Systemd сервис (neuroveil-{})", container_id)
                }
            ),
        );
        ud
    } else {
        emit_log(
            app,
            "Шаг 2/6: Подготовка каталога для нативного ядра NeuroVeil Veil / Obscure...",
        );
        let _ = run_remote_cmd(
            &sess,
            &format!("mkdir -p \"{}\" /opt/neuroveil/containers", container_dir),
        )
        .await?;
        emit_log(
            app,
            &format!(
                "Ядро: neuroveil-veil-srv (Rust) | Среда: Systemd сервис ({})",
                container_id
            ),
        );
        false
    };

    // Probe currently occupied ports and 10.8.X.0/24 subnets on VPS so repeated deploys never conflict
    let (_, probe_out) = run_remote_cmd(
        &sess,
        r#"
echo "===PORTS==="
ss -tulnH 2>/dev/null | awk '{print $5}' | rev | cut -d: -f1 | rev | sort -un || true
grep -hoE '"(listen_port|external_port|wg_port|veil_port|obscure_port|port)"\s*:\s*[0-9]+' /etc/sing-box/config.json /opt/neuroveil/containers/*/config.json /opt/neuroveil/containers/*/enigma.json /opt/neuroveil/containers/*/hydra.json /opt/neuroveil/containers/*/veil.json /opt/neuroveil/containers/*/obscure.json /opt/neuroveil/containers/*/meta.json 2>/dev/null | grep -oE '[0-9]+' || true
echo "===SUBNETS==="
grep -hoE '10\.8\.[0-9]+' /etc/sing-box/config.json /opt/neuroveil/containers/*/config.json 2>/dev/null | sort -u || true
echo "===CONTAINERS==="
ls -1d /opt/neuroveil/containers/*/meta.json /etc/sing-box/config.json 2>/dev/null | wc -l || echo 0
"#,
    )
    .await
    .unwrap_or((0, String::new()));

    let mut used_ports: HashSet<u16> = HashSet::new();
    let mut used_octets: HashSet<u8> = HashSet::new();
    let mut existing_container_count: usize = 0;
    let mut section = "";
    for line in probe_out.lines() {
        let t = line.trim();
        if t == "===PORTS===" {
            section = "ports";
            continue;
        } else if t == "===SUBNETS===" {
            section = "subnets";
            continue;
        } else if t == "===CONTAINERS===" {
            section = "containers";
            continue;
        }
        match section {
            "ports" => {
                if let Ok(p) = t.parse::<u16>() {
                    if p > 0 {
                        used_ports.insert(p);
                    }
                }
            }
            "subnets" => {
                if let Some(oct_str) = t.strip_prefix("10.8.") {
                    if let Ok(o) = oct_str.parse::<u8>() {
                        used_octets.insert(o);
                    }
                }
            }
            "containers" => {
                if let Ok(cnt) = t.parse::<usize>() {
                    existing_container_count = cnt;
                }
            }
            _ => {}
        }
    }

    let is_additional_container = existing_container_count > 0;
    if need_vless_server {
        let orig = creds.vless_port;
        creds.vless_port = allocate_free_port(orig, &mut used_ports, false);
        if creds.vless_port != orig {
            emit_log(app, &format!("Порт {} занят другим контейнером -> для нового контейнера назначен порт VLESS {}", orig, creds.vless_port));
        }
    }
    if creds.deploy_hy2 {
        let orig = creds.hy2_port;
        creds.hy2_port = allocate_free_port(orig, &mut used_ports, false);
        if creds.hy2_port != orig {
            emit_log(app, &format!("Порт {} занят -> для нового контейнера назначен порт Hysteria 2: {}", orig, creds.hy2_port));
        }
    }
    if creds.deploy_tuic {
        let orig = creds.tuic_port;
        creds.tuic_port = allocate_free_port(orig, &mut used_ports, false);
        if creds.tuic_port != orig {
            emit_log(app, &format!("Порт {} занят -> для нового контейнера назначен порт TUIC: {}", orig, creds.tuic_port));
        }
    }
    if creds.deploy_ss || creds.deploy_shadowtls {
        let orig = creds.ss_port;
        creds.ss_port = allocate_free_port(orig, &mut used_ports, false);
        if creds.ss_port != orig {
            emit_log(app, &format!("Порт {} занят -> для нового контейнера назначен порт Shadowsocks: {}", orig, creds.ss_port));
        }
    }
    if creds.deploy_shadowtls {
        let orig = creds.shadowtls_port;
        creds.shadowtls_port = allocate_free_port(orig, &mut used_ports, false);
        if creds.shadowtls_port != orig {
            emit_log(app, &format!("Порт {} занят -> для нового контейнера назначен порт ShadowTLS: {}", orig, creds.shadowtls_port));
        }
    }
    if creds.deploy_vless_ws {
        let orig = creds.vless_ws_port;
        creds.vless_ws_port = allocate_free_port(orig, &mut used_ports, false);
        if creds.vless_ws_port != orig {
            emit_log(app, &format!("Порт {} занят -> для нового контейнера назначен порт VLESS WS: {}", orig, creds.vless_ws_port));
        }
    }
    if creds.deploy_webrtc {
        let orig = creds.webrtc_port;
        creds.webrtc_port = allocate_free_port(orig, &mut used_ports, false);
        if creds.webrtc_port != orig {
            emit_log(app, &format!("Порт {} занят -> для нового контейнера назначен порт WebRTC: {}", orig, creds.webrtc_port));
        }
    }

    let mut awg1_octet = 0u8;
    if need_awg_server {
        creds.awg_port = allocate_free_port(creds.awg_port, &mut used_ports, true);
        awg1_octet = allocate_free_subnet_octet(&mut used_octets);
        emit_log(app, &format!("Amnezia 3.1 в контейнере {}: UDP {} | подсеть 10.8.{}.0/24", container_id, creds.awg_port, awg1_octet));
    }
    let mut awg2_octet = 1u8;
    if creds.deploy_awg2 {
        creds.awg2_port = allocate_free_port(creds.awg2_port, &mut used_ports, true);
        awg2_octet = allocate_free_subnet_octet(&mut used_octets);
        emit_log(app, &format!("AmneziaWG 2.0 в контейнере {}: UDP {} | подсеть 10.8.{}.0/24", container_id, creds.awg2_port, awg2_octet));
    }
    let mut wg_octet = 2u8;
    if creds.deploy_wg {
        creds.wg_port = allocate_free_port(creds.wg_port, &mut used_ports, true);
        wg_octet = allocate_free_subnet_octet(&mut used_octets);
        emit_log(app, &format!("WireGuard в контейнере {}: UDP {} | подсеть 10.8.{}.0/24", container_id, creds.wg_port, wg_octet));
    }
    let mut enigma_octet = 7u8;
    let mut enigma_wg_port = 0u16;
    if creds.deploy_enigma {
        creds.enigma_port = allocate_free_port(creds.enigma_port, &mut used_ports, true);
        enigma_wg_port = allocate_free_port(random_u32_in_range(40000, 58000) as u16, &mut used_ports, true);
        enigma_octet = allocate_free_subnet_octet(&mut used_octets);
        emit_log(
            app,
            &format!(
                "Enigma v1 в контейнере {}: внешний UDP {} -> локальный WG UDP {} | подсеть 10.8.{}.0/24",
                container_id, creds.enigma_port, enigma_wg_port, enigma_octet
            ),
        );
    }
    let mut hydra_octet = 8u8;
    let mut hydra_wg_port = 0u16;
    if creds.deploy_hydra {
        let orig = creds.hydra_port;
        creds.hydra_port = allocate_free_port(orig, &mut used_ports, false);
        hydra_wg_port = allocate_free_port(random_u32_in_range(40000, 58000) as u16, &mut used_ports, true);
        hydra_octet = allocate_free_subnet_octet(&mut used_octets);
        emit_log(
            app,
            &format!(
                "Enigma v2 Hydra в контейнере {}: внешний TLS TCP {} -> локальный WG UDP {} | подсеть 10.8.{}.0/24",
                container_id, creds.hydra_port, hydra_wg_port, hydra_octet
            ),
        );
    }
    let veil_obscure_shared_port =
        creds.deploy_veil && creds.deploy_obscure && creds.veil_port == creds.obscure_port;
    if veil_obscure_shared_port {
        let orig = creds.veil_port;
        creds.veil_port = allocate_free_port(orig, &mut used_ports, false);
        creds.obscure_port = creds.veil_port;
        emit_log(
            app,
            &format!(
                "Veil + Obscure (единый Dual-демон) в контейнере {}: порт UDP+TCP {}",
                container_id, creds.veil_port
            ),
        );
    } else {
        if creds.deploy_veil {
            let orig = creds.veil_port;
            creds.veil_port = allocate_free_port(orig, &mut used_ports, false);
            emit_log(
                app,
                &format!(
                    "Veil (QUIC/H3 + Stealth Fallback) в контейнере {}: порт UDP+TCP {}",
                    container_id, creds.veil_port
                ),
            );
        }
        if creds.deploy_obscure {
            let orig = creds.obscure_port;
            creds.obscure_port = allocate_free_port(orig, &mut used_ports, false);
            emit_log(
                app,
                &format!(
                    "Obscure (Stealth TLS 1.3 H2 / Split-HTTP) в контейнере {}: порт TCP {}",
                    container_id, creds.obscure_port
                ),
            );
        }
    }

    // 3. Generate TLS Certificate & Keys inside container_dir
    let sni = if creds.sni.trim().is_empty() {
        "www.bing.com".to_string()
    } else {
        creds.sni.trim().to_string()
    };

    let (vless_uuid, vless_priv, vless_pub, vless_sid) = if need_vless_server {
        emit_log(app, "Шаг 3/6: Генерация ключей X25519 для VLESS Reality...");
        let (k_code, k_out) = run_remote_cmd(&sess, "/usr/local/bin/sing-box generate reality-keypair").await?;
        if k_code != 0 {
            return Err(format!("Ошибка генерации ключей Reality: {}", k_out));
        }
        let mut priv_key = String::new();
        let mut pub_key = String::new();
        for line in k_out.lines() {
            let l = line.trim();
            if l.starts_with("PrivateKey:") {
                priv_key = l.trim_start_matches("PrivateKey:").trim().to_string();
            } else if l.starts_with("PublicKey:") {
                pub_key = l.trim_start_matches("PublicKey:").trim().to_string();
            }
        }
        if priv_key.is_empty() || pub_key.is_empty() {
            return Err(format!("Не удалось получить ключи Reality из вывода:\n{}", k_out));
        }
        let (_, sid_out) = run_remote_cmd(&sess, "openssl rand -hex 8").await?;
        let sid = sid_out.trim().lines().last().unwrap_or("0123456789abcdef").trim().to_string();
        let uuid = Uuid::new_v4().to_string();

        let reality_save_cmd = format!(
            r#"cat << 'EOF_REAL' > "{cdir}/reality.json"
{{
  "private_key": "{}",
  "public_key": "{}",
  "short_id": "{}"
}}
EOF_REAL
chmod 600 "{cdir}/reality.json"
"#,
            priv_key, pub_key, sid, cdir = container_dir
        );
        let _ = run_remote_cmd(&sess, &reality_save_cmd).await;
        emit_log(app, &format!("Ключи VLESS Reality сохранены в {}/reality.json.", container_dir));
        (uuid, priv_key, pub_key, sid)
    } else {
        (Uuid::new_v4().to_string(), String::new(), String::new(), String::new())
    };

    let awg1_client_ip = format!("10.8.{}.2/32", awg1_octet);
    let awg1_server_ip = format!("10.8.{}.1/24", awg1_octet);
    let awg1_cidr = format!("10.8.{}.0/24", awg1_octet);

    let (
        awg_server_priv,
        awg_server_pub,
        awg_client_priv,
        awg_client_pub,
        awg_hpk,
        awg_psk,
        awg_jc,
        awg_jmin,
        awg_jmax,
        awg_s1,
        awg_s2,
        awg_s3,
        awg_s4,
        awg_h1,
        awg_h2,
        awg_h3,
        awg_h4,
        awg_rekey_after_time,
        awg_rekey_timeout,
        awg_reject_after_time,
        awg_keepalive_timeout,
        awg_max_handshake_attempts,
        awg_persistent_keepalive,
        awg_random_trailers,
        awg_disable_cookies,
    ) = if need_awg_server {
        emit_log(app, "Шаг 3/6: Генерация ключей и параметров для Amnezia 3.1...");
        let (k1_code, k1_out) = run_remote_cmd(&sess, "/usr/local/bin/sing-box generate wg-keypair").await?;
        if k1_code != 0 {
            return Err(format!("Ошибка генерации ключей WireGuard (сервер Amnezia 3.1): {}", k1_out));
        }
        let mut s_priv = String::new();
        let mut s_pub = String::new();
        for line in k1_out.lines() {
            let l = line.trim();
            if l.starts_with("PrivateKey:") {
                s_priv = l.trim_start_matches("PrivateKey:").trim().to_string();
            } else if l.starts_with("PublicKey:") {
                s_pub = l.trim_start_matches("PublicKey:").trim().to_string();
            }
        }

        let (k2_code, k2_out) = run_remote_cmd(&sess, "/usr/local/bin/sing-box generate wg-keypair").await?;
        if k2_code != 0 {
            return Err(format!("Ошибка генерации ключей WireGuard (клиент Amnezia 3.1): {}", k2_out));
        }
        let mut c_priv = String::new();
        let mut c_pub = String::new();
        for line in k2_out.lines() {
            let l = line.trim();
            if l.starts_with("PrivateKey:") {
                c_priv = l.trim_start_matches("PrivateKey:").trim().to_string();
            } else if l.starts_with("PublicKey:") {
                c_pub = l.trim_start_matches("PublicKey:").trim().to_string();
            }
        }

        let hpk = generate_random_base64_32();
        let psk = generate_random_base64_32();
        let jc = creds.awg_jc.unwrap_or_else(|| random_u32_in_range(4, 7) as u16);
        let jmin = creds.awg_jmin.unwrap_or_else(|| random_u32_in_range(10, 25) as u16);
        let jmax = creds.awg_jmax.unwrap_or_else(|| random_u32_in_range(45, 75) as u16);
        let s1 = creds.awg_s1.map(|v| v.max(12)).unwrap_or_else(|| random_u32_in_range(12, 28) as u16);
        let mut s2 = creds.awg_s2.map(|v| v.max(12)).unwrap_or_else(|| random_u32_in_range(12, 28) as u16);
        if s1 + 56 == s2 {
            s2 += 1;
        }
        let s3 = creds.awg_s3.map(|v| v.max(12)).unwrap_or_else(|| random_u32_in_range(12, 28) as u16);
        let s4 = creds.awg_s4.map(|v| v.max(12)).unwrap_or_else(|| random_u32_in_range(12, 28) as u16);
        let h1 = creds.awg_h1.clone().filter(|s| !s.trim().is_empty() && s.trim() != "1").unwrap_or_else(|| random_u32_in_range(100_000_000, 499_999_999).to_string());
        let h2 = creds.awg_h2.clone().filter(|s| !s.trim().is_empty() && s.trim() != "2").unwrap_or_else(|| random_u32_in_range(500_000_000, 999_999_999).to_string());
        let h3 = creds.awg_h3.clone().filter(|s| !s.trim().is_empty() && s.trim() != "3").unwrap_or_else(|| random_u32_in_range(1_000_000_000, 1_499_999_999).to_string());
        let h4 = creds.awg_h4.clone().filter(|s| !s.trim().is_empty() && s.trim() != "4").unwrap_or_else(|| random_u32_in_range(1_500_000_000, 2_140_000_000).to_string());

        let rekey_after = creds.awg_rekey_after_time.clone().filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("{}-{}", random_u32_in_range(90, 110), random_u32_in_range(115, 140)));
        let rekey_to = creds.awg_rekey_timeout.clone().filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("{}-{}", random_u32_in_range(2, 4), random_u32_in_range(5, 8)));
        let reject_after = creds.awg_reject_after_time.clone().filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("{}-{}", random_u32_in_range(140, 160), random_u32_in_range(170, 200)));
        let keepalive_to = creds.awg_keepalive_timeout.clone().filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("{}-{}", random_u32_in_range(4, 7), random_u32_in_range(12, 18)));
        let max_handshake = creds.awg_max_handshake_attempts.clone().filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("{}-{}", random_u32_in_range(12, 16), random_u32_in_range(18, 24)));
        let persistent_ka = creds.awg_persistent_keepalive.clone().filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("{}-{}", random_u32_in_range(20, 25), random_u32_in_range(30, 40)));

        let disable_cookies = creds.awg_disable_cookies.unwrap_or(true);
        let random_trailers = creds.awg_random_trailers.unwrap_or(true);
        let awg_owns_hop = creds.enable_port_hopping
            && !is_additional_container
            && !creds.deploy_hy2
            && !creds.deploy_enigma
            && !creds.awg_hop_ports.trim().is_empty();
        let awg_hop_effective = if awg_owns_hop {
            creds.awg_hop_ports.trim()
        } else {
            ""
        };

        let awg_json_val = json!({
            "server_private_key": s_priv,
            "server_public_key": s_pub,
            "client_private_key": c_priv,
            "client_public_key": c_pub,
            "header_protection_key": hpk,
            "preshared_key": psk,
            "port": creds.awg_port,
            "hop_ports": awg_hop_effective,
            "jc": jc,
            "jmin": jmin,
            "jmax": jmax,
            "s1": s1,
            "s2": s2,
            "s3": s3,
            "s4": s4,
            "h1": h1,
            "h2": h2,
            "h3": h3,
            "h4": h4,
            "rekey_after_time": rekey_after,
            "rekey_timeout": rekey_to,
            "reject_after_time": reject_after,
            "keepalive_timeout": keepalive_to,
            "max_handshake_attempts": max_handshake,
            "random_trailers": random_trailers,
            "disable_cookies": disable_cookies,
            "persistent_keepalive": persistent_ka,
            "devices": [
                {
                    "name": "default",
                    "client_private_key": c_priv,
                    "client_public_key": c_pub,
                    "preshared_key": psk,
                    "ip": awg1_client_ip
                }
            ]
        });
        let awg_json_b64 = base64::engine::general_purpose::STANDARD.encode(
            serde_json::to_string_pretty(&awg_json_val)
                .unwrap_or_default()
                .as_bytes(),
        );
        let awg_save_cmd = format!(
            "set -e\nprintf '%s' '{b64}' | base64 -d > \"{cdir}/awg.json\"\nchmod 600 \"{cdir}/awg.json\"\n",
            b64 = awg_json_b64,
            cdir = container_dir,
        );
        let _ = run_remote_cmd(&sess, &awg_save_cmd).await?;
        (
            s_priv, s_pub, c_priv, c_pub, hpk, psk,
            jc, jmin, jmax, s1, s2, s3, s4,
            h1, h2, h3, h4,
            rekey_after, rekey_to, reject_after, keepalive_to, max_handshake, persistent_ka,
            random_trailers, disable_cookies,
        )
    } else {
        (
            String::new(), String::new(), String::new(), String::new(), String::new(), String::new(),
            0, 0, 0, 0, 0, 0, 0,
            String::new(), String::new(), String::new(), String::new(),
            String::new(), String::new(), String::new(), String::new(), String::new(), String::new(),
            true, true,
        )
    };

    let awg2_client_ip_32 = format!("10.8.{}.2/32", awg2_octet);
    let awg2_client_ip_24 = format!("10.8.{}.2/24", awg2_octet);
    let awg2_server_ip = format!("10.8.{}.1/24", awg2_octet);
    let awg2_cidr = format!("10.8.{}.0/24", awg2_octet);

    let (
        awg2_server_priv,
        awg2_server_pub,
        awg2_client_priv,
        awg2_client_pub,
        awg2_psk,
    ) = if creds.deploy_awg2 {
        emit_log(app, "Шаг 3/6: Генерация ключей для AmneziaWG 2.0 (чистый WireGuard)...");
        let (k1_code, k1_out) = run_remote_cmd(&sess, "/usr/local/bin/sing-box generate wg-keypair").await?;
        if k1_code != 0 {
            return Err(format!("Ошибка генерации ключей WireGuard (сервер AmneziaWG 2.0): {}", k1_out));
        }
        let mut s_priv = String::new();
        let mut s_pub = String::new();
        for line in k1_out.lines() {
            let l = line.trim();
            if l.starts_with("PrivateKey:") {
                s_priv = l.trim_start_matches("PrivateKey:").trim().to_string();
            } else if l.starts_with("PublicKey:") {
                s_pub = l.trim_start_matches("PublicKey:").trim().to_string();
            }
        }

        let (k2_code, k2_out) = run_remote_cmd(&sess, "/usr/local/bin/sing-box generate wg-keypair").await?;
        if k2_code != 0 {
            return Err(format!("Ошибка генерации ключей WireGuard (клиент AmneziaWG 2.0): {}", k2_out));
        }
        let mut c_priv = String::new();
        let mut c_pub = String::new();
        for line in k2_out.lines() {
            let l = line.trim();
            if l.starts_with("PrivateKey:") {
                c_priv = l.trim_start_matches("PrivateKey:").trim().to_string();
            } else if l.starts_with("PublicKey:") {
                c_pub = l.trim_start_matches("PublicKey:").trim().to_string();
            }
        }

        let psk = generate_random_base64_32();

        let awg2_save_cmd = format!(
            r#"cat << 'EOF_AWG2' > "{cdir}/awg2.json"
{{
  "server_private_key": "{s_priv}",
  "server_public_key": "{s_pub}",
  "client_private_key": "{c_priv}",
  "client_public_key": "{c_pub}",
  "preshared_key": "{psk}",
  "port": {p},
  "devices": [
    {{
      "name": "default",
      "client_private_key": "{c_priv}",
      "client_public_key": "{c_pub}",
      "preshared_key": "{psk}",
      "ip": "{client_ip}"
    }}
  ]
}}
EOF_AWG2
chmod 600 "{cdir}/awg2.json"
"#,
            cdir = container_dir,
            s_priv = s_priv,
            s_pub = s_pub,
            c_priv = c_priv,
            c_pub = c_pub,
            psk = psk,
            p = creds.awg2_port,
            client_ip = awg2_client_ip_32
        );
        let _ = run_remote_cmd(&sess, &awg2_save_cmd).await?;
        (s_priv, s_pub, c_priv, c_pub, psk)
    } else {
        (String::new(), String::new(), String::new(), String::new(), String::new())
    };

    let wg_client_ip_32 = format!("10.8.{}.2/32", wg_octet);
    let wg_server_ip = format!("10.8.{}.1/24", wg_octet);
    let wg_cidr = format!("10.8.{}.0/24", wg_octet);

    let (
        wg_server_priv,
        wg_server_pub,
        wg_client_priv,
        wg_client_pub,
        wg_psk,
    ) = if creds.deploy_wg {
        emit_log(app, "Шаг 3/6: Генерация ключей для классического WireGuard...");
        let (k1_code, k1_out) = run_remote_cmd(&sess, "/usr/local/bin/sing-box generate wg-keypair").await?;
        if k1_code != 0 {
            return Err(format!("Ошибка генерации ключей WireGuard (сервер): {}", k1_out));
        }
        let mut s_priv = String::new();
        let mut s_pub = String::new();
        for line in k1_out.lines() {
            let l = line.trim();
            if l.starts_with("PrivateKey:") {
                s_priv = l.trim_start_matches("PrivateKey:").trim().to_string();
            } else if l.starts_with("PublicKey:") {
                s_pub = l.trim_start_matches("PublicKey:").trim().to_string();
            }
        }

        let (k2_code, k2_out) = run_remote_cmd(&sess, "/usr/local/bin/sing-box generate wg-keypair").await?;
        if k2_code != 0 {
            return Err(format!("Ошибка генерации ключей WireGuard (клиент): {}", k2_out));
        }
        let mut c_priv = String::new();
        let mut c_pub = String::new();
        for line in k2_out.lines() {
            let l = line.trim();
            if l.starts_with("PrivateKey:") {
                c_priv = l.trim_start_matches("PrivateKey:").trim().to_string();
            } else if l.starts_with("PublicKey:") {
                c_pub = l.trim_start_matches("PublicKey:").trim().to_string();
            }
        }

        let psk = generate_random_base64_32();

        let wg_save_cmd = format!(
            r#"cat << 'EOF_WG' > "{cdir}/wg.json"
{{
  "server_private_key": "{s_priv}",
  "server_public_key": "{s_pub}",
  "client_private_key": "{c_priv}",
  "client_public_key": "{c_pub}",
  "preshared_key": "{psk}",
  "port": {p},
  "devices": [
    {{
      "name": "default",
      "protocol": "wireguard",
      "client_private_key": "{c_priv}",
      "client_public_key": "{c_pub}",
      "preshared_key": "{psk}",
      "ip": "{client_ip}"
    }}
  ]
}}
EOF_WG
chmod 600 "{cdir}/wg.json"
"#,
            cdir = container_dir,
            s_priv = s_priv,
            s_pub = s_pub,
            c_priv = c_priv,
            c_pub = c_pub,
            psk = psk,
            p = creds.wg_port,
            client_ip = wg_client_ip_32
        );
        let _ = run_remote_cmd(&sess, &wg_save_cmd).await?;
        (s_priv, s_pub, c_priv, c_pub, psk)
    } else {
        (String::new(), String::new(), String::new(), String::new(), String::new())
    };

    let enigma_client_ip_32 = format!("10.8.{}.2/32", enigma_octet);
    let enigma_client_ip_24 = format!("10.8.{}.2/24", enigma_octet);
    let enigma_server_ip = format!("10.8.{}.1/24", enigma_octet);
    let enigma_cidr = format!("10.8.{}.0/24", enigma_octet);

    let (
        enigma_server_priv,
        enigma_server_pub,
        enigma_client_priv,
        enigma_client_pub,
        enigma_psk,
        enigma_keybook_b64,
    ) = if creds.deploy_enigma {
        emit_log(app, "Шаг 3/6: Генерация ключей и книги роторов (.nvkey 16 KB) для Enigma v1...");
        let (s_priv, s_pub) = generate_wg_keypair_remote(&sess).await?;
        let (c_priv, c_pub) = generate_wg_keypair_remote(&sess).await?;
        let psk = generate_random_base64_32();
        let kb_b64 = crate::enigma::EnigmaKeybook::generate()?.to_base64();
        let enigma_hop = if creds.enable_port_hopping && !is_additional_container && !creds.deploy_hy2 {
            "20000:65000"
        } else {
            ""
        };

        let enigma_save_cmd = format!(
            r#"set -e
printf '%s' '{kb_b64}' | base64 -d > "{cdir}/enigma.nvkey"
chmod 600 "{cdir}/enigma.nvkey"
NV_SZ=$(wc -c < "{cdir}/enigma.nvkey" | tr -d ' ')
if [ "$NV_SZ" != "16384" ]; then
    echo "ERR_NVKEY_SIZE=$NV_SZ"
    exit 1
fi
cat << 'EOF_ENIGMA_JSON' > "{cdir}/enigma.json"
{{
  "server_private_key": "{s_priv}",
  "server_public_key": "{s_pub}",
  "client_private_key": "{c_priv}",
  "client_public_key": "{c_pub}",
  "preshared_key": "{psk}",
  "external_port": {ext_p},
  "wg_port": {wg_p},
  "keybook_b64": "{kb_b64}",
  "mimic": "auto",
  "hop_ports": "{enigma_hop}",
  "devices": [
    {{
      "name": "default",
      "protocol": "enigma",
      "client_private_key": "{c_priv}",
      "client_public_key": "{c_pub}",
      "preshared_key": "{psk}",
      "ip": "{client_ip}",
      "mimic": "auto"
    }}
  ]
}}
EOF_ENIGMA_JSON
chmod 600 "{cdir}/enigma.json"
echo "ENIGMA_KEYS_OK"
"#,
            cdir = container_dir,
            kb_b64 = kb_b64,
            s_priv = s_priv,
            s_pub = s_pub,
            c_priv = c_priv,
            c_pub = c_pub,
            psk = psk,
            ext_p = creds.enigma_port,
            wg_p = enigma_wg_port,
            enigma_hop = enigma_hop,
            client_ip = enigma_client_ip_32
        );
        let (ek_code, ek_out) = run_remote_cmd(&sess, &enigma_save_cmd).await?;
        if ek_code != 0 || !ek_out.contains("ENIGMA_KEYS_OK") {
            return Err(format!("Ошибка записи книги ключей Enigma на VPS: {}", ek_out));
        }

        emit_log(app, "Компиляция и установка шлюза Enigma v1 на VPS (C99)... ");
        let (eb_code, eb_out) = run_remote_cmd(&sess, &build_enigma_binary_install_cmd()).await?;
        if eb_code != 0 || !eb_out.contains("ENIGMA_BIN_OK") {
            return Err(format!("Ошибка сборки шлюза Enigma v1 на VPS: {}", eb_out));
        }

        (s_priv, s_pub, c_priv, c_pub, psk, kb_b64)
    } else {
        (String::new(), String::new(), String::new(), String::new(), String::new(), String::new())
    };

    let hydra_client_ip_32 = format!("10.8.{}.2/32", hydra_octet);
    let hydra_client_ip_24 = format!("10.8.{}.2/24", hydra_octet);
    let hydra_server_ip = format!("10.8.{}.1/24", hydra_octet);
    let hydra_cidr = format!("10.8.{}.0/24", hydra_octet);
    let hydra_server_ip6 = format!("fd00:10:8:{}::1/64", hydra_octet);
    let hydra_client_ip6_128 = format!("fd00:10:8:{}::2/128", hydra_octet);
    let hydra_client_ip6_64 = format!("fd00:10:8:{}::2/64", hydra_octet);
    let hydra_cidr6 = format!("fd00:10:8:{}::/64", hydra_octet);
    let hydra_sni = if creds.hydra_sni.trim().is_empty() {
        if !creds.sni.trim().is_empty() {
            creds.sni.trim().to_string()
        } else {
            "www.microsoft.com".to_string()
        }
    } else {
        creds.hydra_sni.trim().to_string()
    };
    let hydra_relay_url = creds
        .hydra_relay_url
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let (
        hydra_server_priv,
        hydra_server_pub,
        hydra_client_priv,
        hydra_client_pub,
        hydra_psk,
        hydra_keybook_b64,
    ) = if creds.deploy_hydra {
        emit_log(app, "Шаг 3/6: Генерация ключей и книги роторов (.nvkey 16 KB) для Enigma v2 Hydra...");
        let (s_priv, s_pub) = generate_wg_keypair_remote(&sess).await?;
        let (c_priv, c_pub) = generate_wg_keypair_remote(&sess).await?;
        let psk = generate_random_base64_32();
        let kb_b64 = crate::enigma::EnigmaKeybook::generate()?.to_base64();
        let relay_val = hydra_relay_url.as_deref().unwrap_or("");
        let client_ip6_val = if creds.enable_ipv6_tunnel {
            hydra_client_ip6_128.as_str()
        } else {
            ""
        };

        let hydra_json_val = json!({
            "server_private_key": s_priv,
            "server_public_key": s_pub,
            "client_private_key": c_priv,
            "client_public_key": c_pub,
            "preshared_key": psk,
            "external_port": creds.hydra_port,
            "wg_port": hydra_wg_port,
            "sni": hydra_sni,
            "relay_url": relay_val,
            "keybook_b64": kb_b64,
            "devices": [
                {
                    "name": "default",
                    "protocol": "enigma_v2",
                    "client_private_key": c_priv,
                    "client_public_key": c_pub,
                    "preshared_key": psk,
                    "ip": hydra_client_ip_32,
                    "ip6": client_ip6_val
                }
            ]
        });
        let hydra_json_b64 = base64::engine::general_purpose::STANDARD.encode(
            serde_json::to_string_pretty(&hydra_json_val)
                .unwrap_or_default()
                .as_bytes(),
        );
        let hydra_save_cmd = format!(
            r#"set -e
printf '%s' '{kb_b64}' | base64 -d > "{cdir}/hydra.nvkey"
chmod 600 "{cdir}/hydra.nvkey"
NV_SZ=$(wc -c < "{cdir}/hydra.nvkey" | tr -d ' ')
if [ "$NV_SZ" != "16384" ]; then
    echo "ERR_HYDRA_NVKEY_SIZE=$NV_SZ"
    exit 1
fi
printf '%s' '{hj_b64}' | base64 -d > "{cdir}/hydra.json"
chmod 600 "{cdir}/hydra.json"
echo "HYDRA_KEYS_OK"
"#,
            cdir = container_dir,
            kb_b64 = kb_b64,
            hj_b64 = hydra_json_b64,
        );
        let (hk_code, hk_out) = run_remote_cmd(&sess, &hydra_save_cmd).await?;
        if hk_code != 0 || !hk_out.contains("HYDRA_KEYS_OK") {
            return Err(format!("Ошибка записи книги ключей Hydra v2 на VPS: {}", hk_out));
        }

        emit_log(app, "Компиляция и установка шлюза Enigma v2 Hydra на VPS (C99 + OpenSSL TLS 1.3)...");
        let (hb_code, hb_out) = run_remote_cmd(&sess, &build_hydra_binary_install_cmd()).await?;
        if hb_code != 0 || !hb_out.contains("HYDRA_BIN_OK") {
            return Err(format!("Ошибка сборки шлюза Enigma v2 Hydra на VPS: {}", hb_out));
        }

        (s_priv, s_pub, c_priv, c_pub, psk, kb_b64)
    } else {
        (String::new(), String::new(), String::new(), String::new(), String::new(), String::new())
    };

    if creds.deploy_hy2 || creds.deploy_tuic || creds.deploy_webrtc || creds.deploy_vless_ws || creds.deploy_hydra {
        let cert_cn = sanitize_safe_sni(
            if creds.deploy_hydra && !(creds.deploy_hy2 || creds.deploy_tuic || creds.deploy_webrtc || creds.deploy_vless_ws) {
                hydra_sni.as_str()
            } else {
                sni.as_str()
            },
            "www.microsoft.com",
        );
        emit_log(
            app,
            &format!(
                "Генерация TLS-сертификата (ECDSA prime256v1) для SNI '{}'...",
                cert_cn
            ),
        );
        let cert_cmd = format!(
            r#"
set -e
openssl ecparam -genkey -name prime256v1 -out "{cdir}/key.pem"
openssl req -new -x509 -key "{cdir}/key.pem" -out "{cdir}/cert.pem" -subj "/CN={cert_cn}" -days 3650
chmod 600 "{cdir}/key.pem" "{cdir}/cert.pem"
"#,
            cdir = container_dir,
            cert_cn = cert_cn
        );
        let (cert_code, cert_out) = run_remote_cmd(&sess, &cert_cmd).await?;
        if cert_code != 0 {
            return Err(format!("Ошибка генерации сертификата: {}", cert_out));
        }
        emit_log(app, &format!("TLS-сертификаты созданы в {}/.", container_dir));
    }

    // 4. Optimize Kernel UDP buffers, IPv4+IPv6 forwarding & BBR
    emit_log(
        app,
        "Шаг 4/6: Оптимизация ядра Linux (TCP BBR, IPv4/IPv6 forwarding + увеличение буферов)...",
    );
    let sysctl_cmd = r#"
cat << 'EOF' > /etc/sysctl.d/99-neuroveil-vpn.conf
net.ipv4.ip_forward = 1
net.ipv6.conf.all.forwarding = 1
net.ipv6.conf.default.forwarding = 1
net.core.rmem_max = 26214400
net.core.wmem_max = 26214400
net.core.rmem_default = 26214400
net.core.wmem_default = 26214400
net.core.default_qdisc = fq
net.ipv4.tcp_congestion_control = bbr
EOF
sysctl --system >/dev/null 2>&1 || true
mkdir -p /etc/ssh/sshd_config.d
cat << 'EOF' > /etc/ssh/sshd_config.d/99-neuroveil-forwarding.conf
AllowTcpForwarding yes
GatewayPorts clientspecified
TCPKeepAlive yes
ClientAliveInterval 30
ClientAliveCountMax 5
EOF
systemctl reload ssh >/dev/null 2>&1 || systemctl reload sshd >/dev/null 2>&1 || true
"#;
    let _ = run_remote_cmd(&sess, sysctl_cmd).await;
    emit_log(
        app,
        "Активация лёгкого фонового анти-слипа VPS (ARP/UDP keepalive + защита от swap)...",
    );
    let _ = run_remote_cmd(&sess, build_vps_antisleep_install_cmd()).await;

    // 5. Construct container config.json
    emit_log(
        app,
        &format!("Шаг 5/6: Формирование конфигурации контейнера {}...", container_id),
    );
    let cfg_cert_path = if use_docker {
        "/etc/sing-box/cert.pem".to_string()
    } else {
        format!("{}/cert.pem", container_dir)
    };
    let cfg_key_path = if use_docker {
        "/etc/sing-box/key.pem".to_string()
    } else {
        format!("{}/key.pem", container_dir)
    };

    let hy2_password = Uuid::new_v4().simple().to_string();
    let hy2_obfs = if creds.enable_salamander {
        Some(Uuid::new_v4().simple().to_string())
    } else {
        None
    };
    let tuic_uuid = Uuid::new_v4().to_string();
    let tuic_password = Uuid::new_v4().simple().to_string();
    let ss_password = if creds.ss_method.starts_with("2022-blake3-aes-128") {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD.encode(Uuid::new_v4().as_bytes())
    } else if creds.ss_method.starts_with("2022-blake3") {
        use base64::Engine;
        let u1 = Uuid::new_v4();
        let u2 = Uuid::new_v4();
        let bytes = [u1.as_bytes().as_slice(), u2.as_bytes().as_slice()].concat();
        base64::engine::general_purpose::STANDARD.encode(&bytes)
    } else {
        Uuid::new_v4().simple().to_string()
    };

    let mut inbounds = Vec::new();
    let mut fw_rules = String::new();
    let mut proto_labels: Vec<String> = Vec::new();
    let mut proto_ports: Vec<u16> = Vec::new();

    if need_vless_server {
        proto_labels.push("VLESS".to_string());
        proto_ports.push(creds.vless_port);
        let reality_sni = if creds.reality_sni.trim().is_empty() {
            "www.microsoft.com".to_string()
        } else {
            creds.reality_sni.trim().to_string()
        };
        let vless_in = json!({
            "type": "vless",
            "tag": "vless-in",
            "listen": "::",
            "listen_port": creds.vless_port,
            "users": [
                {
                    "name": "neuroveil-user",
                    "uuid": vless_uuid,
                    "flow": "xtls-rprx-vision"
                }
            ],
            "tls": {
                "enabled": true,
                "server_name": reality_sni,
                "reality": {
                    "enabled": true,
                    "handshake": {
                        "server": reality_sni,
                        "server_port": 443
                    },
                    "private_key": vless_priv,
                    "short_id": [vless_sid]
                }
            }
        });
        inbounds.push(vless_in);
        fw_rules.push_str(&format!(
            "if command -v ufw >/dev/null 2>&1; then ufw allow {p}/tcp >/dev/null 2>&1 || true; fi\n\
             if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={p}/tcp >/dev/null 2>&1 || true; fi\n\
             iptables -C INPUT -p tcp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT -p tcp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C OUTPUT -p tcp --sport {p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT -p tcp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n",
            p = creds.vless_port
        ));
    }

    if creds.deploy_hy2 {
        proto_labels.push("Hysteria 2".to_string());
        proto_ports.push(creds.hy2_port);
        let mut hy2_in = json!({
            "type": "hysteria2",
            "tag": "hy2-in",
            "listen": "::",
            "listen_port": creds.hy2_port,
            "users": [
                {
                    "name": "neuroveil-user",
                    "password": hy2_password
                }
            ],
            "masquerade": format!("https://{}", sni),
            "tls": {
                "enabled": true,
                "server_name": sni,
                "alpn": ["h3"],
                "certificate_path": cfg_cert_path.clone(),
                "key_path": cfg_key_path.clone()
            }
        });
        if let Some(ref obfs_pw) = hy2_obfs {
            hy2_in["obfs"] = json!({
                "type": "salamander",
                "password": obfs_pw
            });
        }
        inbounds.push(hy2_in);
        fw_rules.push_str(&format!(
            "if command -v ufw >/dev/null 2>&1; then ufw allow {p}/udp >/dev/null 2>&1 || true; fi\n\
             if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={p}/udp >/dev/null 2>&1 || true; fi\n\
             iptables -C INPUT -p udp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT -p udp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C OUTPUT -p udp --sport {p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT -p udp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n",
            p = creds.hy2_port
        ));
        if creds.enable_port_hopping && !is_additional_container {
            fw_rules.push_str(&format!(
                "if command -v ufw >/dev/null 2>&1; then ufw allow 20000:65000/udp >/dev/null 2>&1 || true; fi\n\
                 if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port=20000-65000/udp >/dev/null 2>&1 || true; fi\n\
                 iptables -t nat -C PREROUTING -p udp --dport 20000:65000 -j REDIRECT --to-ports {p} 2>/dev/null || iptables -t nat -A PREROUTING -p udp --dport 20000:65000 -j REDIRECT --to-ports {p} >/dev/null 2>&1 || true\n\
                 iptables -C INPUT -p udp --dport 20000:65000 -j ACCEPT 2>/dev/null || iptables -I INPUT -p udp --dport 20000:65000 -j ACCEPT >/dev/null 2>&1 || true\n",
                p = creds.hy2_port
            ));
        }
    }

    if creds.deploy_tuic {
        proto_labels.push("TUIC v5".to_string());
        proto_ports.push(creds.tuic_port);
        let tuic_in = json!({
            "type": "tuic",
            "tag": "tuic-in",
            "listen": "::",
            "listen_port": creds.tuic_port,
            "users": [
                {
                    "name": "neuroveil-user",
                    "uuid": tuic_uuid,
                    "password": tuic_password
                }
            ],
            "congestion_control": "bbr",
            "tls": {
                "enabled": true,
                "server_name": sni,
                "alpn": ["h3"],
                "certificate_path": cfg_cert_path.clone(),
                "key_path": cfg_key_path.clone()
            }
        });
        inbounds.push(tuic_in);
        fw_rules.push_str(&format!(
            "if command -v ufw >/dev/null 2>&1; then ufw allow {p}/udp >/dev/null 2>&1 || true; fi\n\
             if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={p}/udp >/dev/null 2>&1 || true; fi\n\
             iptables -C INPUT -p udp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT -p udp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C OUTPUT -p udp --sport {p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT -p udp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n",
            p = creds.tuic_port
        ));
    }

    if creds.deploy_ss || creds.deploy_shadowtls {
        let ss_listen = if creds.deploy_ss { "::" } else { "127.0.0.1" };
        if creds.deploy_ss {
            proto_labels.push("Shadowsocks".to_string());
            proto_ports.push(creds.ss_port);
        }
        let ss_in = json!({
            "type": "shadowsocks",
            "tag": "ss-in",
            "listen": ss_listen,
            "listen_port": creds.ss_port,
            "method": creds.ss_method,
            "password": ss_password.clone(),
            "multiplex": {
                "enabled": true
            }
        });
        inbounds.push(ss_in);
        if creds.deploy_ss {
            fw_rules.push_str(&format!(
                "if command -v ufw >/dev/null 2>&1; then ufw allow {p}/tcp >/dev/null 2>&1 || true; ufw allow {p}/udp >/dev/null 2>&1 || true; fi\n\
                 if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={p}/tcp >/dev/null 2>&1 || true; firewall-cmd --permanent --add-port={p}/udp >/dev/null 2>&1 || true; fi\n\
                 iptables -C INPUT -p tcp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT -p tcp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
                 iptables -C INPUT -p udp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT -p udp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
                 iptables -C OUTPUT -p tcp --sport {p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT -p tcp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
                 iptables -C OUTPUT -p udp --sport {p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT -p udp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n",
                p = creds.ss_port
            ));
        }
    }

    let shadowtls_pass = Uuid::new_v4().simple().to_string();
    if creds.deploy_shadowtls {
        proto_labels.push("ShadowTLS v3".to_string());
        proto_ports.push(creds.shadowtls_port);
        let st_sni = if creds.shadowtls_sni.trim().is_empty() {
            "www.microsoft.com".to_string()
        } else {
            creds.shadowtls_sni.trim().to_string()
        };
        let st_in = json!({
            "type": "shadowtls",
            "tag": "shadowtls-in",
            "listen": "::",
            "listen_port": creds.shadowtls_port,
            "version": 3,
            "users": [
                {
                    "name": "neuroveil-user",
                    "password": shadowtls_pass
                }
            ],
            "handshake": {
                "server": st_sni,
                "server_port": 443
            },
            "detour": "ss-in"
        });
        inbounds.push(st_in);
        fw_rules.push_str(&format!(
            "if command -v ufw >/dev/null 2>&1; then ufw allow {p}/tcp >/dev/null 2>&1 || true; fi\n\
             if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={p}/tcp >/dev/null 2>&1 || true; fi\n\
             iptables -C INPUT -p tcp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT -p tcp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C OUTPUT -p tcp --sport {p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT -p tcp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n",
            p = creds.shadowtls_port
        ));
    }

    if creds.deploy_vless_ws {
        proto_labels.push("VLESS WS".to_string());
        proto_ports.push(creds.vless_ws_port);
        let vless_ws_in = json!({
            "type": "vless",
            "tag": "vless-ws-in",
            "listen": "::",
            "listen_port": creds.vless_ws_port,
            "users": [
                {
                    "name": "neuroveil-ws-user",
                    "uuid": vless_uuid.clone()
                }
            ],
            "transport": {
                "type": "ws",
                "path": "/neuroveil-ws"
            },
            "tls": {
                "enabled": true,
                "server_name": sni.clone(),
                "alpn": ["http/1.1"],
                "certificate_path": cfg_cert_path.clone(),
                "key_path": cfg_key_path.clone()
            }
        });
        inbounds.push(vless_ws_in);
        fw_rules.push_str(&format!(
            "if command -v ufw >/dev/null 2>&1; then ufw allow {p}/tcp >/dev/null 2>&1 || true; fi\n\
             if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={p}/tcp >/dev/null 2>&1 || true; fi\n\
             iptables -C INPUT -p tcp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT -p tcp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C OUTPUT -p tcp --sport {p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT -p tcp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n",
            p = creds.vless_ws_port
        ));
    }

    if creds.deploy_webrtc {
        proto_labels.push("WebRTC".to_string());
        proto_ports.push(creds.webrtc_port);
        let webrtc_in = json!({
            "type": "vless",
            "tag": "webrtc-in",
            "listen": "::",
            "listen_port": creds.webrtc_port,
            "users": [
                {
                    "name": "neuroveil-webrtc-user",
                    "uuid": vless_uuid.clone()
                }
            ],
            "transport": {
                "type": "grpc",
                "service_name": "neuroveil-webrtc"
            },
            "tls": {
                "enabled": true,
                "server_name": sni.clone(),
                "alpn": ["h2"],
                "certificate_path": cfg_cert_path.clone(),
                "key_path": cfg_key_path.clone()
            }
        });
        inbounds.push(webrtc_in);
        fw_rules.push_str(&format!(
            "if command -v ufw >/dev/null 2>&1; then ufw allow {p}/tcp >/dev/null 2>&1 || true; fi\n\
             if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={p}/tcp >/dev/null 2>&1 || true; fi\n\
             iptables -C INPUT -p tcp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT -p tcp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C OUTPUT -p tcp --sport {p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT -p tcp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n",
            p = creds.webrtc_port
        ));
    }
    if creds.deploy_veil && creds.veil_port > 0 {
        proto_labels.push("Veil".to_string());
        proto_ports.push(creds.veil_port);
        fw_rules.push_str(&format!(
            "if command -v ufw >/dev/null 2>&1; then ufw allow {p}/udp >/dev/null 2>&1 || true; ufw allow {p}/tcp >/dev/null 2>&1 || true; fi\n\
             if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={p}/udp >/dev/null 2>&1 || true; firewall-cmd --permanent --add-port={p}/tcp >/dev/null 2>&1 || true; fi\n\
             iptables -C INPUT -p udp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT -p udp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C INPUT -p tcp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT -p tcp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n",
            p = creds.veil_port
        ));
    }
    if creds.deploy_obscure && creds.obscure_port > 0 {
        proto_labels.push("Obscure".to_string());
        proto_ports.push(creds.obscure_port);
        fw_rules.push_str(&format!(
            "if command -v ufw >/dev/null 2>&1; then ufw allow {p}/tcp >/dev/null 2>&1 || true; fi\n\
             if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={p}/tcp >/dev/null 2>&1 || true; fi\n\
             iptables -C INPUT -p tcp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT -p tcp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n",
            p = creds.obscure_port
        ));
    }

    let mut endpoints = Vec::new();
    let mut route_rules = Vec::new();
    let mut active_tcp_ports: Vec<u16> = vec![ssh_port];
    if need_vless_server && creds.vless_port > 0 { active_tcp_ports.push(creds.vless_port); }
    if creds.deploy_ss && creds.ss_port > 0 { active_tcp_ports.push(creds.ss_port); }
    if creds.deploy_shadowtls && creds.shadowtls_port > 0 { active_tcp_ports.push(creds.shadowtls_port); }
    if creds.deploy_vless_ws && creds.vless_ws_port > 0 { active_tcp_ports.push(creds.vless_ws_port); }
    if creds.deploy_webrtc && creds.webrtc_port > 0 { active_tcp_ports.push(creds.webrtc_port); }
    if creds.deploy_hydra && creds.hydra_port > 0 { active_tcp_ports.push(creds.hydra_port); }
    if creds.deploy_veil && creds.veil_port > 0 { active_tcp_ports.push(creds.veil_port); }
    if creds.deploy_obscure && creds.obscure_port > 0 { active_tcp_ports.push(creds.obscure_port); }

    let awg1_client_ip6_64 = format!("fd00:10:8:{}::2/64", awg1_octet);
    let awg2_client_ip6_64 = format!("fd00:10:8:{}::2/64", awg2_octet);
    let wg_client_ip6_64 = format!("fd00:10:8:{}::2/64", wg_octet);
    let enigma_client_ip6_64 = format!("fd00:10:8:{}::2/64", enigma_octet);

    if need_awg_server {
        proto_labels.push("Amnezia 3.1".to_string());
        proto_ports.push(creds.awg_port);
        let mut awg1_addrs = vec![awg1_server_ip.clone()];
        let mut awg1_allowed = vec![awg1_client_ip.clone()];
        let mut awg1_src_cidrs = vec![awg1_cidr.clone()];
        let awg1_cidr6 = format!("fd00:10:8:{}::/64", awg1_octet);
        if creds.enable_ipv6_tunnel {
            awg1_addrs.push(format!("fd00:10:8:{}::1/64", awg1_octet));
            awg1_allowed.push(format!("fd00:10:8:{}::2/128", awg1_octet));
            awg1_src_cidrs.push(awg1_cidr6.clone());
        }
        let mut awg_ep = json!({
            "type": "wireguard",
            "tag": "awg-in",
            "listen_port": creds.awg_port,
            "address": awg1_addrs,
            "private_key": awg_server_priv,
            "mtu": 1280,
            "header_protection_key": awg_hpk,
            "random_trailers": awg_random_trailers,
            "disable_cookies": awg_disable_cookies,
            "rekey_after_time": awg_rekey_after_time,
            "rekey_timeout": awg_rekey_timeout,
            "reject_after_time": awg_reject_after_time,
            "keepalive_timeout": awg_keepalive_timeout,
            "max_handshake_attempts": awg_max_handshake_attempts,
            "jc": awg_jc,
            "jmin": awg_jmin,
            "jmax": awg_jmax,
            "s1": awg_s1,
            "s2": awg_s2,
            "s3": awg_s3,
            "s4": awg_s4,
            "peers": [
                {
                    "public_key": awg_client_pub,
                    "pre_shared_key": awg_psk,
                    "allowed_ips": awg1_allowed
                }
            ]
        });
        if let Ok(num) = awg_h1.trim().parse::<u32>() { awg_ep["h1"] = json!(num); } else { awg_ep["h1"] = json!(awg_h1); }
        if let Ok(num) = awg_h2.trim().parse::<u32>() { awg_ep["h2"] = json!(num); } else { awg_ep["h2"] = json!(awg_h2); }
        if let Ok(num) = awg_h3.trim().parse::<u32>() { awg_ep["h3"] = json!(num); } else { awg_ep["h3"] = json!(awg_h3); }
        if let Ok(num) = awg_h4.trim().parse::<u32>() { awg_ep["h4"] = json!(num); } else { awg_ep["h4"] = json!(awg_h4); }
        endpoints.push(awg_ep);

        route_rules.push(json!({
            "inbound": ["awg-in"],
            "outbound": "direct"
        }));
        route_rules.push(json!({
            "source_ip_cidr": awg1_src_cidrs,
            "outbound": "direct"
        }));

        fw_rules.push_str(&format!(
            "if command -v ufw >/dev/null 2>&1; then ufw allow {p}/udp >/dev/null 2>&1 || true; ufw default allow routed >/dev/null 2>&1 || true; fi\n\
             if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={p}/udp >/dev/null 2>&1 || true; firewall-cmd --permanent --add-masquerade >/dev/null 2>&1 || true; fi\n\
             iptables -C INPUT -p udp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT 1 -p udp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C OUTPUT -p udp --sport {p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT 1 -p udp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C FORWARD -s {cidr} -j ACCEPT 2>/dev/null || iptables -I FORWARD -s {cidr} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C FORWARD -d {cidr} -j ACCEPT 2>/dev/null || iptables -I FORWARD -d {cidr} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -t nat -C POSTROUTING -s {cidr} -j MASQUERADE 2>/dev/null || iptables -t nat -A POSTROUTING -s {cidr} -j MASQUERADE >/dev/null 2>&1 || true\n",
            p = creds.awg_port,
            cidr = awg1_cidr
        ));
        if creds.enable_ipv6_tunnel {
            fw_rules.push_str(&format!(
                "ip6tables -C FORWARD -s {c6} -j ACCEPT 2>/dev/null || ip6tables -I FORWARD -s {c6} -j ACCEPT >/dev/null 2>&1 || true\n\
                 ip6tables -C FORWARD -d {c6} -j ACCEPT 2>/dev/null || ip6tables -I FORWARD -d {c6} -j ACCEPT >/dev/null 2>&1 || true\n\
                 ip6tables -t nat -C POSTROUTING -s {c6} -j MASQUERADE 2>/dev/null || ip6tables -t nat -A POSTROUTING -s {c6} -j MASQUERADE >/dev/null 2>&1 || true\n",
                c6 = awg1_cidr6
            ));
        }
        if creds.enable_port_hopping
            && !is_additional_container
            && !creds.deploy_hy2
            && !creds.deploy_enigma
            && !creds.awg_hop_ports.trim().is_empty()
        {
            fw_rules.push_str(&format!(
                "if command -v ufw >/dev/null 2>&1; then ufw allow 20000:65000/udp >/dev/null 2>&1 || true; fi\n\
                 if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port=20000-65000/udp >/dev/null 2>&1 || true; fi\n\
                 iptables -t nat -C PREROUTING -p udp --dport 20000:65000 -j REDIRECT --to-ports {p} 2>/dev/null || iptables -t nat -A PREROUTING -p udp --dport 20000:65000 -j REDIRECT --to-ports {p} >/dev/null 2>&1 || true\n\
                 iptables -C INPUT -p udp --dport 20000:65000 -j ACCEPT 2>/dev/null || iptables -I INPUT 1 -p udp --dport 20000:65000 -j ACCEPT >/dev/null 2>&1 || true\n",
                p = creds.awg_port
            ));
        }
    }

    if creds.deploy_awg2 {
        proto_labels.push("AWG 2.0".to_string());
        proto_ports.push(creds.awg2_port);
        let mut awg2_addrs = vec![awg2_server_ip.clone()];
        let mut awg2_allowed = vec![awg2_client_ip_32.clone()];
        let mut awg2_src_cidrs = vec![awg2_cidr.clone()];
        let awg2_cidr6 = format!("fd00:10:8:{}::/64", awg2_octet);
        if creds.enable_ipv6_tunnel {
            awg2_addrs.push(format!("fd00:10:8:{}::1/64", awg2_octet));
            awg2_allowed.push(format!("fd00:10:8:{}::2/128", awg2_octet));
            awg2_src_cidrs.push(awg2_cidr6.clone());
        }
        let awg2_ep = json!({
            "type": "wireguard",
            "tag": "awg2-in",
            "listen_port": creds.awg2_port,
            "address": awg2_addrs,
            "private_key": awg2_server_priv,
            "mtu": 1420,
            "peers": [
                {
                    "public_key": awg2_client_pub,
                    "pre_shared_key": awg2_psk,
                    "allowed_ips": awg2_allowed
                }
            ]
        });
        endpoints.push(awg2_ep);

        route_rules.push(json!({
            "inbound": ["awg2-in"],
            "outbound": "direct"
        }));
        route_rules.push(json!({
            "source_ip_cidr": awg2_src_cidrs,
            "outbound": "direct"
        }));

        fw_rules.push_str(&format!(
            "if command -v ufw >/dev/null 2>&1; then ufw allow {p}/udp >/dev/null 2>&1 || true; ufw default allow routed >/dev/null 2>&1 || true; fi\n\
             if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={p}/udp >/dev/null 2>&1 || true; firewall-cmd --permanent --add-masquerade >/dev/null 2>&1 || true; fi\n\
             iptables -C INPUT -p udp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT 1 -p udp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C OUTPUT -p udp --sport {p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT 1 -p udp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C FORWARD -s {cidr} -j ACCEPT 2>/dev/null || iptables -I FORWARD -s {cidr} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C FORWARD -d {cidr} -j ACCEPT 2>/dev/null || iptables -I FORWARD -d {cidr} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -t nat -C POSTROUTING -s {cidr} -j MASQUERADE 2>/dev/null || iptables -t nat -A POSTROUTING -s {cidr} -j MASQUERADE >/dev/null 2>&1 || true\n",
            p = creds.awg2_port,
            cidr = awg2_cidr
        ));
        if creds.enable_ipv6_tunnel {
            fw_rules.push_str(&format!(
                "ip6tables -C FORWARD -s {c6} -j ACCEPT 2>/dev/null || ip6tables -I FORWARD -s {c6} -j ACCEPT >/dev/null 2>&1 || true\n\
                 ip6tables -C FORWARD -d {c6} -j ACCEPT 2>/dev/null || ip6tables -I FORWARD -d {c6} -j ACCEPT >/dev/null 2>&1 || true\n\
                 ip6tables -t nat -C POSTROUTING -s {c6} -j MASQUERADE 2>/dev/null || ip6tables -t nat -A POSTROUTING -s {c6} -j MASQUERADE >/dev/null 2>&1 || true\n",
                c6 = awg2_cidr6
            ));
        }
    }

    if creds.deploy_wg {
        proto_labels.push("WireGuard".to_string());
        proto_ports.push(creds.wg_port);
        let mut wg_addrs = vec![wg_server_ip.clone()];
        let mut wg_allowed = vec![wg_client_ip_32.clone()];
        let mut wg_src_cidrs = vec![wg_cidr.clone()];
        let wg_cidr6 = format!("fd00:10:8:{}::/64", wg_octet);
        if creds.enable_ipv6_tunnel {
            wg_addrs.push(format!("fd00:10:8:{}::1/64", wg_octet));
            wg_allowed.push(format!("fd00:10:8:{}::2/128", wg_octet));
            wg_src_cidrs.push(wg_cidr6.clone());
        }
        let wg_ep = json!({
            "type": "wireguard",
            "tag": "wg-in",
            "listen_port": creds.wg_port,
            "address": wg_addrs,
            "private_key": wg_server_priv,
            "mtu": 1420,
            "peers": [
                {
                    "public_key": wg_client_pub,
                    "pre_shared_key": wg_psk,
                    "allowed_ips": wg_allowed
                }
            ]
        });
        endpoints.push(wg_ep);

        route_rules.push(json!({
            "inbound": ["wg-in"],
            "outbound": "direct"
        }));
        route_rules.push(json!({
            "source_ip_cidr": wg_src_cidrs,
            "outbound": "direct"
        }));

        fw_rules.push_str(&format!(
            "if command -v ufw >/dev/null 2>&1; then ufw allow {p}/udp >/dev/null 2>&1 || true; ufw default allow routed >/dev/null 2>&1 || true; fi\n\
             if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={p}/udp >/dev/null 2>&1 || true; firewall-cmd --permanent --add-masquerade >/dev/null 2>&1 || true; fi\n\
             iptables -C INPUT -p udp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT 1 -p udp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C OUTPUT -p udp --sport {p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT 1 -p udp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C FORWARD -s {cidr} -j ACCEPT 2>/dev/null || iptables -I FORWARD -s {cidr} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C FORWARD -d {cidr} -j ACCEPT 2>/dev/null || iptables -I FORWARD -d {cidr} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -t nat -C POSTROUTING -s {cidr} -j MASQUERADE 2>/dev/null || iptables -t nat -A POSTROUTING -s {cidr} -j MASQUERADE >/dev/null 2>&1 || true\n",
            p = creds.wg_port,
            cidr = wg_cidr
        ));
        if creds.enable_ipv6_tunnel {
            fw_rules.push_str(&format!(
                "ip6tables -C FORWARD -s {c6} -j ACCEPT 2>/dev/null || ip6tables -I FORWARD -s {c6} -j ACCEPT >/dev/null 2>&1 || true\n\
                 ip6tables -C FORWARD -d {c6} -j ACCEPT 2>/dev/null || ip6tables -I FORWARD -d {c6} -j ACCEPT >/dev/null 2>&1 || true\n\
                 ip6tables -t nat -C POSTROUTING -s {c6} -j MASQUERADE 2>/dev/null || ip6tables -t nat -A POSTROUTING -s {c6} -j MASQUERADE >/dev/null 2>&1 || true\n",
                c6 = wg_cidr6
            ));
        }
    }

    if creds.deploy_enigma {
        proto_labels.push("Enigma v1".to_string());
        proto_ports.push(creds.enigma_port);
        let mut enigma_addrs = vec![enigma_server_ip.clone()];
        let mut enigma_allowed = vec![enigma_client_ip_32.clone()];
        let mut enigma_src_cidrs = vec![enigma_cidr.clone()];
        let enigma_cidr6 = format!("fd00:10:8:{}::/64", enigma_octet);
        if creds.enable_ipv6_tunnel {
            enigma_addrs.push(format!("fd00:10:8:{}::1/64", enigma_octet));
            enigma_allowed.push(format!("fd00:10:8:{}::2/128", enigma_octet));
            enigma_src_cidrs.push(enigma_cidr6.clone());
        }
        let enigma_ep = json!({
            "type": "wireguard",
            "tag": "enigma-in",
            "listen_port": enigma_wg_port,
            "address": enigma_addrs,
            "private_key": enigma_server_priv,
            "mtu": 1280,
            "peers": [
                {
                    "public_key": enigma_client_pub,
                    "pre_shared_key": enigma_psk,
                    "allowed_ips": enigma_allowed
                }
            ]
        });
        endpoints.push(enigma_ep);

        route_rules.push(json!({
            "inbound": ["enigma-in"],
            "outbound": "direct"
        }));
        route_rules.push(json!({
            "source_ip_cidr": enigma_src_cidrs,
            "outbound": "direct"
        }));

        fw_rules.push_str(&format!(
            "if command -v ufw >/dev/null 2>&1; then ufw allow {ext_p}/udp >/dev/null 2>&1 || true; ufw default allow routed >/dev/null 2>&1 || true; fi\n\
             if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={ext_p}/udp >/dev/null 2>&1 || true; firewall-cmd --permanent --add-masquerade >/dev/null 2>&1 || true; fi\n\
             iptables -C INPUT -p udp --dport {ext_p} -j ACCEPT 2>/dev/null || iptables -I INPUT 1 -p udp --dport {ext_p} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C OUTPUT -p udp --sport {ext_p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT 1 -p udp --sport {ext_p} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C INPUT -p udp ! -i lo --dport {wg_p} -j DROP 2>/dev/null || iptables -I INPUT 1 -p udp ! -i lo --dport {wg_p} -j DROP >/dev/null 2>&1 || true\n\
             ip6tables -C INPUT -p udp ! -i lo --dport {wg_p} -j DROP 2>/dev/null || ip6tables -I INPUT 1 -p udp ! -i lo --dport {wg_p} -j DROP >/dev/null 2>&1 || true\n\
             iptables -C FORWARD -s {cidr} -j ACCEPT 2>/dev/null || iptables -I FORWARD -s {cidr} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C FORWARD -d {cidr} -j ACCEPT 2>/dev/null || iptables -I FORWARD -d {cidr} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -t nat -C POSTROUTING -s {cidr} -j MASQUERADE 2>/dev/null || iptables -t nat -A POSTROUTING -s {cidr} -j MASQUERADE >/dev/null 2>&1 || true\n",
            ext_p = creds.enigma_port,
            wg_p = enigma_wg_port,
            cidr = enigma_cidr
        ));
        if creds.enable_ipv6_tunnel {
            fw_rules.push_str(&format!(
                "ip6tables -C FORWARD -s {c6} -j ACCEPT 2>/dev/null || ip6tables -I FORWARD -s {c6} -j ACCEPT >/dev/null 2>&1 || true\n\
                 ip6tables -C FORWARD -d {c6} -j ACCEPT 2>/dev/null || ip6tables -I FORWARD -d {c6} -j ACCEPT >/dev/null 2>&1 || true\n\
                 ip6tables -t nat -C POSTROUTING -s {c6} -j MASQUERADE 2>/dev/null || ip6tables -t nat -A POSTROUTING -s {c6} -j MASQUERADE >/dev/null 2>&1 || true\n",
                c6 = enigma_cidr6
            ));
        }

        if creds.enable_port_hopping && !is_additional_container && !creds.deploy_hy2 {
            fw_rules.push_str(&format!(
                "if command -v ufw >/dev/null 2>&1; then ufw allow 20000:65000/udp >/dev/null 2>&1 || true; fi\n\
                 if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port=20000-65000/udp >/dev/null 2>&1 || true; fi\n\
                 iptables -t nat -C PREROUTING -p udp --dport 20000:65000 -j REDIRECT --to-ports {ext_p} 2>/dev/null || iptables -t nat -A PREROUTING -p udp --dport 20000:65000 -j REDIRECT --to-ports {ext_p} >/dev/null 2>&1 || true\n\
                 iptables -C INPUT -p udp --dport 20000:65000 -j ACCEPT 2>/dev/null || iptables -I INPUT 1 -p udp --dport 20000:65000 -j ACCEPT >/dev/null 2>&1 || true\n",
                ext_p = creds.enigma_port
            ));
        }
    }

    if creds.deploy_hydra {
        proto_labels.push("Hydra v2".to_string());
        proto_ports.push(creds.hydra_port);
        let mut hydra_addrs = vec![hydra_server_ip.clone()];
        let mut hydra_allowed = vec![hydra_client_ip_32.clone()];
        let mut hydra_src_cidrs = vec![hydra_cidr.clone()];
        if creds.enable_ipv6_tunnel {
            hydra_addrs.push(hydra_server_ip6.clone());
            hydra_allowed.push(hydra_client_ip6_128.clone());
            hydra_src_cidrs.push(hydra_cidr6.clone());
        }
        let hydra_ep = json!({
            "type": "wireguard",
            "tag": "hydra-in",
            "listen_port": hydra_wg_port,
            "address": hydra_addrs,
            "private_key": hydra_server_priv,
            "mtu": 1280,
            "peers": [
                {
                    "public_key": hydra_client_pub,
                    "pre_shared_key": hydra_psk,
                    "allowed_ips": hydra_allowed
                }
            ]
        });
        endpoints.push(hydra_ep);

        route_rules.push(json!({
            "inbound": ["hydra-in"],
            "outbound": "direct"
        }));
        route_rules.push(json!({
            "source_ip_cidr": hydra_src_cidrs,
            "outbound": "direct"
        }));

        fw_rules.push_str(&format!(
            "if command -v ufw >/dev/null 2>&1; then ufw allow {ext_p}/tcp >/dev/null 2>&1 || true; ufw default allow routed >/dev/null 2>&1 || true; fi\n\
             if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={ext_p}/tcp >/dev/null 2>&1 || true; firewall-cmd --permanent --add-masquerade >/dev/null 2>&1 || true; fi\n\
             iptables -C INPUT -p tcp --dport {ext_p} -j ACCEPT 2>/dev/null || iptables -I INPUT 1 -p tcp --dport {ext_p} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C OUTPUT -p tcp --sport {ext_p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT 1 -p tcp --sport {ext_p} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C INPUT -p udp ! -i lo --dport {wg_p} -j DROP 2>/dev/null || iptables -I INPUT 1 -p udp ! -i lo --dport {wg_p} -j DROP >/dev/null 2>&1 || true\n\
             ip6tables -C INPUT -p udp ! -i lo --dport {wg_p} -j DROP 2>/dev/null || ip6tables -I INPUT 1 -p udp ! -i lo --dport {wg_p} -j DROP >/dev/null 2>&1 || true\n\
             iptables -C FORWARD -s {cidr} -j ACCEPT 2>/dev/null || iptables -I FORWARD -s {cidr} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C FORWARD -d {cidr} -j ACCEPT 2>/dev/null || iptables -I FORWARD -d {cidr} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -t nat -C POSTROUTING -s {cidr} -j MASQUERADE 2>/dev/null || iptables -t nat -A POSTROUTING -s {cidr} -j MASQUERADE >/dev/null 2>&1 || true\n",
            ext_p = creds.hydra_port,
            wg_p = hydra_wg_port,
            cidr = hydra_cidr
        ));
        if creds.enable_ipv6_tunnel {
            fw_rules.push_str(&format!(
                "ip6tables -C FORWARD -s {c6} -j ACCEPT 2>/dev/null || ip6tables -I FORWARD -s {c6} -j ACCEPT >/dev/null 2>&1 || true\n\
                 ip6tables -C FORWARD -d {c6} -j ACCEPT 2>/dev/null || ip6tables -I FORWARD -d {c6} -j ACCEPT >/dev/null 2>&1 || true\n\
                 ip6tables -t nat -C POSTROUTING -s {c6} -j MASQUERADE 2>/dev/null || ip6tables -t nat -A POSTROUTING -s {c6} -j MASQUERADE >/dev/null 2>&1 || true\n",
                c6 = hydra_cidr6
            ));
        }
    }

    // Exempt this container's dedicated UDP ports from any port-hopping PREROUTING REDIRECT rules
    // and ensure ip6tables allows all deployed TCP/UDP ports for full dual-stack IPv6 access.
    let mut active_udp_ports: Vec<u16> = Vec::new();
    if creds.deploy_hy2 && creds.hy2_port > 0 { active_udp_ports.push(creds.hy2_port); }
    if creds.deploy_tuic && creds.tuic_port > 0 { active_udp_ports.push(creds.tuic_port); }
    if creds.deploy_ss && creds.ss_port > 0 { active_udp_ports.push(creds.ss_port); }
    if need_awg_server && creds.awg_port > 0 { active_udp_ports.push(creds.awg_port); }
    if creds.deploy_awg2 && creds.awg2_port > 0 { active_udp_ports.push(creds.awg2_port); }
    if creds.deploy_wg && creds.wg_port > 0 { active_udp_ports.push(creds.wg_port); }
    if creds.deploy_enigma && creds.enigma_port > 0 { active_udp_ports.push(creds.enigma_port); }
    for udp_p in &active_udp_ports {
        fw_rules.push_str(&format!(
            "iptables -t nat -C PREROUTING -p udp --dport {p} -j RETURN 2>/dev/null || iptables -t nat -I PREROUTING 1 -p udp --dport {p} -j RETURN >/dev/null 2>&1 || true\n\
             ip6tables -C INPUT -p udp --dport {p} -j ACCEPT 2>/dev/null || ip6tables -I INPUT 1 -p udp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
             ip6tables -C OUTPUT -p udp --sport {p} -j ACCEPT 2>/dev/null || ip6tables -I OUTPUT 1 -p udp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n",
            p = udp_p
        ));
    }
    for tcp_p in &active_tcp_ports {
        fw_rules.push_str(&format!(
            "ip6tables -C INPUT -p tcp --dport {p} -j ACCEPT 2>/dev/null || ip6tables -I INPUT 1 -p tcp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
             ip6tables -C OUTPUT -p tcp --sport {p} -j ACCEPT 2>/dev/null || ip6tables -I OUTPUT 1 -p tcp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n",
            p = tcp_p
        ));
    }

    let mut server_config = json!({
        "log": {
            "level": "info",
            "timestamp": true
        },
        "inbounds": inbounds,
        "outbounds": [
            {
                "type": "direct",
                "tag": "direct"
            }
        ]
    });
    if !endpoints.is_empty() {
        server_config["endpoints"] = json!(endpoints);
    }
    if !route_rules.is_empty() {
        server_config["route"] = json!({
            "rules": route_rules,
            "final": "direct"
        });
    }

    let config_str = serde_json::to_string_pretty(&server_config).unwrap();
    let runtime_name = if use_docker { "docker" } else { "systemd" };
    let container_display_name = format!(
        "Контейнер #{} ({})",
        existing_container_count + 1,
        proto_labels.join(", ")
    );
    let created_at = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
    let meta_json = json!({
        "id": container_id,
        "name": container_display_name,
        "runtime": runtime_name,
        "docker_name": format!("neuroveil-{}", container_id),
        "service_name": format!("neuroveil-{}", container_id),
        "created_at": created_at,
        "protocols": proto_labels,
        "ports": proto_ports,
        "enable_port_hopping": creds.enable_port_hopping && !is_additional_container,
        "has_singbox": need_singbox_container,
        "has_enigma": creds.deploy_enigma,
        "enigma_port": creds.enigma_port,
        "enigma_wg_port": enigma_wg_port,
        "has_hydra": creds.deploy_hydra,
        "hydra_port": creds.hydra_port,
        "hydra_wg_port": hydra_wg_port,
        "has_veil": creds.deploy_veil,
        "veil_port": creds.veil_port,
        "has_obscure": creds.deploy_obscure,
        "obscure_port": creds.obscure_port
    });
    let meta_str = serde_json::to_string_pretty(&meta_json).unwrap();

    let start_container_block = if !need_singbox_container {
        if use_docker {
            "echo \"true\"\n".to_string()
        } else {
            "echo \"active\"\n".to_string()
        }
    } else if use_docker {
        format!(
            r#"
docker rm -f "neuroveil-{cid}" >/dev/null 2>&1 || true
TUN_FLAG=""
if [ -e /dev/net/tun ]; then TUN_FLAG="--device=/dev/net/tun"; fi
docker run -d \
  --name "neuroveil-{cid}" \
  --restart=always \
  --network=host \
  --cap-add=NET_ADMIN \
  $TUN_FLAG \
  -e ENABLE_DEPRECATED_LEGACY_DOMAIN_STRATEGY_OPTIONS=true \
  -v /usr/local/bin/sing-box:/usr/local/bin/sing-box:ro \
  -v "{cdir}":/etc/sing-box \
  debian:bookworm-slim \
  /usr/local/bin/sing-box run -c /etc/sing-box/config.json
sleep 1
docker inspect -f '{{{{.State.Running}}}}' "neuroveil-{cid}"
"#,
            cid = container_id,
            cdir = container_dir
        )
    } else {
        format!(
            r#"
cat << 'EOF_SVC' > "/etc/systemd/system/neuroveil-{cid}.service"
[Unit]
Description=NeuroVeil VPN Container {cid}
After=network.target nss-lookup.target

[Service]
Type=simple
Environment=ENABLE_DEPRECATED_LEGACY_DOMAIN_STRATEGY_OPTIONS=true
ExecStart=/usr/local/bin/sing-box run -c {cdir}/config.json
Restart=on-failure
RestartSec=3
OOMScoreAdjust=-900
LimitNOFILE=1048576

[Install]
WantedBy=multi-user.target
EOF_SVC
systemctl daemon-reload >/dev/null 2>&1 || true
systemctl enable "neuroveil-{cid}" >/dev/null 2>&1
systemctl restart "neuroveil-{cid}"
sleep 1
systemctl is-active "neuroveil-{cid}"
"#,
            cid = container_id,
            cdir = container_dir
        )
    };

    let service_and_fw_cmd = format!(
        r#"
mkdir -p "{cdir}"
cat << 'EOF_CFG' > "{cdir}/config.json"
{config_str}
EOF_CFG
cat << 'EOF_META' > "{cdir}/meta.json"
{meta_str}
EOF_META

if command -v ufw >/dev/null 2>&1; then
    ufw allow 22/tcp >/dev/null 2>&1 || true
    if [ "{port}" != "22" ] && [ -n "{port}" ]; then ufw allow {port}/tcp >/dev/null 2>&1 || true; fi
fi
iptables -C INPUT -p tcp --dport 22 -j ACCEPT 2>/dev/null || iptables -I INPUT -p tcp --dport 22 -j ACCEPT >/dev/null 2>&1 || true
if [ "{port}" != "22" ] && [ -n "{port}" ]; then iptables -C INPUT -p tcp --dport {port} -j ACCEPT 2>/dev/null || iptables -I INPUT -p tcp --dport {port} -j ACCEPT >/dev/null 2>&1 || true; fi

{fw_rules}

{ipt_persist}

{start_container_block}
"#,
        cdir = container_dir,
        config_str = config_str,
        meta_str = meta_str,
        port = ssh_port,
        fw_rules = fw_rules,
        ipt_persist = build_iptables_persist_cmd(),
        start_container_block = start_container_block
    );

    emit_log(
        app,
        &format!(
            "Шаг 6/6: Применение правил фаервола и запуск изолированного контейнера {}...",
            container_id
        ),
    );
    let (svc_code, svc_out) = run_remote_cmd(&sess, &service_and_fw_cmd).await?;
    let started_ok = if use_docker {
        svc_code == 0 && svc_out.lines().any(|l| l.trim() == "true")
    } else {
        svc_code == 0 && svc_out.lines().any(|l| l.trim() == "active")
    };
    if !started_ok {
        let diag_cmd = if use_docker {
            format!("docker logs --tail 25 neuroveil-{}", container_id)
        } else {
            format!("journalctl -u neuroveil-{} -n 25 --no-pager", container_id)
        };
        let (_, journal) = run_remote_cmd(&sess, &diag_cmd).await.unwrap_or((0, String::new()));
        rollback_failed_container(&sess, &container_id, &container_dir, use_docker).await;
        let _ = sess
            .disconnect(russh::Disconnect::ByApplication, "error", "en")
            .await;
        return Err(format!(
            "Контейнер neuroveil-{} не запустился ({}):\n{}",
            container_id, svc_out, journal
        ));
    }

    if creds.deploy_enigma {
        emit_log(
            app,
            &format!(
                "Запуск шлюза Enigma v1 (UDP {} <-> 127.0.0.1:{})...",
                creds.enigma_port, enigma_wg_port
            ),
        );
        let enigma_svc_cmd = build_enigma_service_start_cmd(
            &container_id,
            &container_dir,
            creds.enigma_port,
            enigma_wg_port,
        );
        let (e_code, e_out) = run_remote_cmd(&sess, &enigma_svc_cmd).await?;
        if e_code != 0 || !e_out.contains("ENIGMA_ACTIVE") {
            rollback_failed_container(&sess, &container_id, &container_dir, use_docker).await;
            let _ = sess
                .disconnect(russh::Disconnect::ByApplication, "error", "en")
                .await;
            return Err(format!(
                "Шлюз Enigma v1 (neuroveil-enigma-{}) не запустился: {}",
                container_id, e_out
            ));
        }
    }

    if creds.deploy_hydra {
        emit_log(
            app,
            &format!(
                "Запуск шлюза Enigma v2 Hydra (TLS 1.3 TCP {} <-> 127.0.0.1:{})...",
                creds.hydra_port, hydra_wg_port
            ),
        );
        let hydra_svc_cmd = build_hydra_service_start_cmd(
            &container_id,
            &container_dir,
            creds.hydra_port,
            hydra_wg_port,
        );
        let (h_code, h_out) = run_remote_cmd(&sess, &hydra_svc_cmd).await?;
        if h_code != 0 || !h_out.contains("HYDRA_ACTIVE") {
            rollback_failed_container(&sess, &container_id, &container_dir, use_docker).await;
            let _ = sess
                .disconnect(russh::Disconnect::ByApplication, "error", "en")
                .await;
            return Err(format!(
                "Шлюз Enigma v2 Hydra (neuroveil-hydra-{}) не запустился: {}",
                container_id, h_out
            ));
        }
    }

    let mut deployed_veil_secret = String::new();
    let mut deployed_veil_fp: Option<String> = None;
    let mut deployed_obscure_secret = String::new();
    let mut deployed_obscure_fp: Option<String> = None;

    if creds.deploy_veil || creds.deploy_obscure {
        emit_log(
            app,
            "Установка серверного ядра NeuroVeil Veil / Obscure (neuroveil-veil-srv)...",
        );
        let (v_quick_code, v_quick_out) =
            run_remote_cmd(&sess, build_veil_server_quick_install_cmd()).await?;
        let mut ready = v_quick_code == 0 && v_quick_out.contains("VEIL_SRV_READY");
        let mut last_out = v_quick_out;
        if !ready {
            emit_log(
                app,
                "Готовый бинарник для архитектуры VPS недоступен — выполняется сборка neuroveil-veil-srv из исходников...",
            );
            let build_cmd = build_veil_server_source_build_cmd();
            let (v_build_code, v_build_out) = run_remote_cmd(&sess, &build_cmd).await?;
            ready = v_build_code == 0 && v_build_out.contains("VEIL_SRV_READY");
            last_out = v_build_out;
        }
        if !ready {
            rollback_failed_container(&sess, &container_id, &container_dir, use_docker).await;
            let _ = sess
                .disconnect(russh::Disconnect::ByApplication, "error", "en")
                .await;
            return Err(format!(
                "Не удалось установить сервер neuroveil-veil-srv: {}",
                last_out
            ));
        }
    }

    if veil_obscure_shared_port {
        let veil_sni_eff = if creds.veil_sni.trim().is_empty() {
            "www.cloudflare.com".to_string()
        } else {
            creds.veil_sni.trim().to_string()
        };
        let obscure_sni_eff = if creds.obscure_sni.trim().is_empty() {
            veil_sni_eff.clone()
        } else {
            creds.obscure_sni.trim().to_string()
        };
        let obscure_mode_eff = if creds.obscure_mode.trim().eq_ignore_ascii_case("split") {
            "split".to_string()
        } else {
            "h2".to_string()
        };
        let shared_secret = crate::veil_core::generate_veil_secret()?;
        deployed_veil_secret = shared_secret.clone();
        deployed_obscure_secret = shared_secret.clone();
        emit_log(
            app,
            &format!(
                "Запуск единого сервера Veil + Obscure (Dual QUIC/H3 + TLS/H2/Split) на UDP+TCP {} (SNI: {})...",
                creds.veil_port, veil_sni_eff
            ),
        );
        let d_cmd = build_veil_service_start_cmd(
            "veil",
            &container_id,
            &container_dir,
            creds.veil_port,
            &shared_secret,
            &veil_sni_eff,
            "dual",
            creds.block_ru_on_vps,
        );
        let (d_code, d_out) = run_remote_cmd(&sess, &d_cmd).await?;
        if d_code != 0 || !d_out.contains("VEIL_SVC_ACTIVE") {
            rollback_failed_container(&sess, &container_id, &container_dir, use_docker).await;
            let _ = sess
                .disconnect(russh::Disconnect::ByApplication, "error", "en")
                .await;
            return Err(format!(
                "Сервер Veil + Obscure (neuroveil-veil-{}) не запустился: {}",
                container_id, d_out
            ));
        }
        let shared_fp = d_out
            .split_whitespace()
            .find_map(|tok| tok.strip_prefix("FP="))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        deployed_veil_fp = shared_fp.clone();
        deployed_obscure_fp = shared_fp.clone();

        let veil_meta = json!({
            "port": creds.veil_port,
            "secret": deployed_veil_secret,
            "sni": veil_sni_eff,
            "cert_sha256": deployed_veil_fp,
            "padding": true,
            "auto_fallback": true,
            "shared_dual": true
        });
        let obscure_meta = json!({
            "port": creds.obscure_port,
            "secret": deployed_obscure_secret,
            "sni": obscure_sni_eff,
            "cert_sha256": deployed_obscure_fp,
            "mode": obscure_mode_eff,
            "relay_url": creds.obscure_relay_url.clone().filter(|s| !s.trim().is_empty()),
            "padding": true,
            "pool_size": 3,
            "chunk_kb": 10,
            "shared_dual": true
        });
        let veil_meta_str = serde_json::to_string_pretty(&veil_meta).unwrap_or_default();
        let obscure_meta_str = serde_json::to_string_pretty(&obscure_meta).unwrap_or_default();
        let _ = run_remote_cmd(
            &sess,
            &format!(
                "cat << 'EOF_VEIL_JSON' > \"{cdir}/veil.json\"\n{vbody}\nEOF_VEIL_JSON\nchmod 600 \"{cdir}/veil.json\"\n\
                 cat << 'EOF_OBSCURE_JSON' > \"{cdir}/obscure.json\"\n{obody}\nEOF_OBSCURE_JSON\nchmod 600 \"{cdir}/obscure.json\"",
                cdir = container_dir,
                vbody = veil_meta_str,
                obody = obscure_meta_str
            ),
        )
        .await;
    } else {
        if creds.deploy_veil {
            let veil_sni_eff = if creds.veil_sni.trim().is_empty() {
                "www.cloudflare.com".to_string()
            } else {
                creds.veil_sni.trim().to_string()
            };
            deployed_veil_secret = crate::veil_core::generate_veil_secret()?;
            emit_log(
                app,
                &format!(
                    "Запуск сервера Veil (QUIC/H3 BBR + Stealth Fallback) на UDP+TCP {} (SNI: {})...",
                    creds.veil_port, veil_sni_eff
                ),
            );
            let v_cmd = build_veil_service_start_cmd(
                "veil",
                &container_id,
                &container_dir,
                creds.veil_port,
                &deployed_veil_secret,
                &veil_sni_eff,
                "veil",
                creds.block_ru_on_vps,
            );
            let (v_code, v_out) = run_remote_cmd(&sess, &v_cmd).await?;
            if v_code != 0 || !v_out.contains("VEIL_SVC_ACTIVE") {
                rollback_failed_container(&sess, &container_id, &container_dir, use_docker).await;
                let _ = sess
                    .disconnect(russh::Disconnect::ByApplication, "error", "en")
                    .await;
                return Err(format!(
                    "Сервер Veil (neuroveil-veil-{}) не запустился: {}",
                    container_id, v_out
                ));
            }
            deployed_veil_fp = v_out
                .split_whitespace()
                .find_map(|tok| tok.strip_prefix("FP="))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let veil_meta = json!({
                "port": creds.veil_port,
                "secret": deployed_veil_secret,
                "sni": veil_sni_eff,
                "cert_sha256": deployed_veil_fp,
                "padding": true,
                "auto_fallback": true
            });
            let veil_meta_str = serde_json::to_string_pretty(&veil_meta).unwrap_or_default();
            let _ = run_remote_cmd(
                &sess,
                &format!(
                    "cat << 'EOF_VEIL_JSON' > \"{cdir}/veil.json\"\n{body}\nEOF_VEIL_JSON\nchmod 600 \"{cdir}/veil.json\"",
                    cdir = container_dir,
                    body = veil_meta_str
                ),
            )
            .await;
        }

        if creds.deploy_obscure {
            let obscure_sni_eff = if creds.obscure_sni.trim().is_empty() {
                "www.cloudflare.com".to_string()
            } else {
                creds.obscure_sni.trim().to_string()
            };
            let obscure_mode_eff = if creds.obscure_mode.trim().eq_ignore_ascii_case("split") {
                "split".to_string()
            } else {
                "h2".to_string()
            };
            deployed_obscure_secret = crate::veil_core::generate_veil_secret()?;
            emit_log(
                app,
                &format!(
                    "Запуск сервера Obscure (Stealth TLS 1.3 H2 + Split-HTTP) на TCP {} (SNI: {})...",
                    creds.obscure_port, obscure_sni_eff
                ),
            );
            let o_cmd = build_veil_service_start_cmd(
                "obscure",
                &container_id,
                &container_dir,
                creds.obscure_port,
                &deployed_obscure_secret,
                &obscure_sni_eff,
                "obscure",
                creds.block_ru_on_vps,
            );
            let (o_code, o_out) = run_remote_cmd(&sess, &o_cmd).await?;
            if o_code != 0 || !o_out.contains("VEIL_SVC_ACTIVE") {
                rollback_failed_container(&sess, &container_id, &container_dir, use_docker).await;
                let _ = sess
                    .disconnect(russh::Disconnect::ByApplication, "error", "en")
                    .await;
                return Err(format!(
                    "Сервер Obscure (neuroveil-obscure-{}) не запустился: {}",
                    container_id, o_out
                ));
            }
            deployed_obscure_fp = o_out
                .split_whitespace()
                .find_map(|tok| tok.strip_prefix("FP="))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let obscure_meta = json!({
                "port": creds.obscure_port,
                "secret": deployed_obscure_secret,
                "sni": obscure_sni_eff,
                "cert_sha256": deployed_obscure_fp,
                "mode": obscure_mode_eff,
                "relay_url": creds.obscure_relay_url.clone().filter(|s| !s.trim().is_empty()),
                "padding": true,
                "pool_size": 3,
                "chunk_kb": 10
            });
            let obscure_meta_str = serde_json::to_string_pretty(&obscure_meta).unwrap_or_default();
            let _ = run_remote_cmd(
                &sess,
                &format!(
                    "cat << 'EOF_OBSCURE_JSON' > \"{cdir}/obscure.json\"\n{body}\nEOF_OBSCURE_JSON\nchmod 600 \"{cdir}/obscure.json\"",
                    cdir = container_dir,
                    body = obscure_meta_str
                ),
            )
            .await;
        }
    }

    if creds.block_ru_on_vps {
        emit_log(app, "Применение серверного правила блокировки RU-трафика (geoip:ru + .ru / .рф / .su)...");
        apply_vps_block_ru_on_session(app, &sess, true).await?;
    }

    if creds.enable_ufw {
        emit_log(app, "Настройка автоматического фаервола UFW (закрытие всех портов, кроме SSH и VPN)...");
        apply_vps_ufw_on_session(app, &sess, ssh_port, true).await?;
    } else if is_additional_container {
        let (_, ufw_chk) = run_remote_cmd(
            &sess,
            "if command -v ufw >/dev/null 2>&1 && ufw status 2>/dev/null | head -n 1 | grep -qi \"active\"; then echo active; else echo inactive; fi",
        )
        .await
        .unwrap_or((1, "inactive".to_string()));
        if ufw_chk.lines().any(|l| l.trim() == "active") {
            emit_log(app, "Обнаружен активный UFW — обновление правил для портов нового контейнера...");
            let _ = apply_vps_ufw_on_session(app, &sess, ssh_port, true).await;
        }
    }

    if creds.setup_ssh_key_on_deploy && !creds.ssh_private_key.trim().is_empty() {
        let pass_opt = if creds.ssh_key_passphrase.trim().is_empty() {
            None
        } else {
            Some(creds.ssh_key_passphrase.trim())
        };
        emit_log(app, "Установка SSH-ключа в ~/.ssh/authorized_keys на VPS...");
        let key_info = inspect_ssh_private_key(creds.ssh_private_key.trim(), pass_opt)?;
        let norm_pub = validate_and_normalize_public_key(&key_info.public_key)?;
        install_vps_ssh_key_on_session(app, &sess, &norm_pub).await?;
        verify_ssh_key_login(app, &creds, creds.ssh_private_key.trim(), pass_opt).await?;
        if creds.disable_ssh_password_auth {
            emit_log(app, "Отключение входа по SSH-паролю (ключ подтверждён)...");
            apply_vps_ssh_password_auth_on_session(app, &sess, false).await?;
        }
    }

    if creds.disable_qemu_agent {
        emit_log(app, "Отключение qemu-guest-agent (защита от подстановки SSH-ключей через панель хостера)...");
        let _ = apply_vps_qemu_agent_on_session(app, &sess, true).await;
    }

    let _ = sess
        .disconnect(russh::Disconnect::ByApplication, "deploy completed", "en")
        .await;

    let connect_host = resolve_connect_host(&creds, detected_v6.as_deref());
    let format_prof_name = |label: &str, p: u16| -> String {
        if is_additional_container {
            format!("{} ({})", label, format_host_port(&connect_host, p))
        } else {
            format!("{} ({})", label, connect_host)
        }
    };

    let mut created_profiles = Vec::new();

    if creds.deploy_vless {
        let reality_sni = if creds.reality_sni.trim().is_empty() {
            "www.microsoft.com".to_string()
        } else {
            creds.reality_sni.trim().to_string()
        };
        let mut vless_profile = VpnProfile {
            id: Uuid::new_v4().to_string(),
            name: format_prof_name("VLESS Reality", creds.vless_port),
            protocol: "vless".to_string(),
            server: connect_host.clone(),
            port: creds.vless_port,
            sni: reality_sni,
            insecure: false,
            password: vless_uuid.clone(),
            uuid: Some(vless_uuid.clone()),
            up_mbps: 100,
            down_mbps: 100,
            reality_public_key: Some(vless_pub.clone()),
            reality_short_id: Some(vless_sid.clone()),
            reality_flow: Some("xtls-rprx-vision".to_string()),
            tls_fragment: Some(true),
            pinned_on_pc: Some(true),
            container_id: Some(container_id.clone()),
            ..Default::default()
        };
        vless_profile.uri = build_profile_uri(&vless_profile);
        created_profiles.push(vless_profile);
    }

    if creds.deploy_hy2 {
        let mut hy2_profile = VpnProfile {
            id: Uuid::new_v4().to_string(),
            name: format_prof_name("Hysteria 2", creds.hy2_port),
            protocol: "hysteria2".to_string(),
            server: connect_host.clone(),
            port: creds.hy2_port,
            sni: sni.clone(),
            insecure: true,
            password: hy2_password,
            obfs_password: hy2_obfs,
            up_mbps: 100,
            down_mbps: 100,
            hop_ports: if creds.enable_port_hopping && !is_additional_container {
                Some("20000:65000".to_string())
            } else {
                None
            },
            hop_interval: if creds.enable_port_hopping && !is_additional_container {
                Some("30s".to_string())
            } else {
                None
            },
            pinned_on_pc: Some(true),
            container_id: Some(container_id.clone()),
            ..Default::default()
        };
        hy2_profile.uri = build_profile_uri(&hy2_profile);
        created_profiles.push(hy2_profile);
    }

    if creds.deploy_tuic {
        let mut tuic_profile = VpnProfile {
            id: Uuid::new_v4().to_string(),
            name: format_prof_name("TUIC v5", creds.tuic_port),
            protocol: "tuic".to_string(),
            server: connect_host.clone(),
            port: creds.tuic_port,
            sni: sni.clone(),
            insecure: true,
            password: tuic_password,
            uuid: Some(tuic_uuid),
            up_mbps: 100,
            down_mbps: 100,
            pinned_on_pc: Some(true),
            container_id: Some(container_id.clone()),
            ..Default::default()
        };
        tuic_profile.uri = build_profile_uri(&tuic_profile);
        created_profiles.push(tuic_profile);
    }

    if creds.deploy_ss {
        let mut ss_profile = VpnProfile {
            id: Uuid::new_v4().to_string(),
            name: format_prof_name("Shadowsocks", creds.ss_port),
            protocol: "shadowsocks".to_string(),
            server: connect_host.clone(),
            port: creds.ss_port,
            insecure: false,
            password: ss_password.clone(),
            up_mbps: 100,
            down_mbps: 100,
            ss_method: Some(creds.ss_method.clone()),
            pinned_on_pc: Some(true),
            container_id: Some(container_id.clone()),
            ..Default::default()
        };
        ss_profile.uri = build_profile_uri(&ss_profile);
        created_profiles.push(ss_profile);
    }

    if need_awg_server {
        let mut base_awg_profile = VpnProfile {
            id: Uuid::new_v4().to_string(),
            name: format_prof_name("Amnezia 3.1", creds.awg_port),
            protocol: "amneziawg".to_string(),
            server: connect_host.clone(),
            port: creds.awg_port,
            password: awg_client_priv.clone(),
            awg_private_key: Some(awg_client_priv),
            awg_public_key: Some(awg_server_pub),
            awg_preshared_key: Some(awg_psk),
            awg_local_address: Some(awg1_client_ip),
            awg_local_address_v6: if creds.enable_ipv6_tunnel { Some(awg1_client_ip6_64) } else { None },
            awg_version: Some("3.1".to_string()),
            awg_header_protection_key: Some(awg_hpk),
            awg_jc: Some(awg_jc),
            awg_jmin: Some(awg_jmin),
            awg_jmax: Some(awg_jmax),
            awg_s1: Some(awg_s1),
            awg_s2: Some(awg_s2),
            awg_s3: Some(awg_s3),
            awg_s4: Some(awg_s4),
            awg_h1: Some(awg_h1),
            awg_h2: Some(awg_h2),
            awg_h3: Some(awg_h3),
            awg_h4: Some(awg_h4),
            awg_rekey_after_time: Some(awg_rekey_after_time),
            awg_rekey_timeout: Some(awg_rekey_timeout),
            awg_reject_after_time: Some(awg_reject_after_time),
            awg_keepalive_timeout: Some(awg_keepalive_timeout),
            awg_max_handshake_attempts: Some(awg_max_handshake_attempts),
            awg_random_trailers: Some(awg_random_trailers),
            awg_disable_cookies: Some(awg_disable_cookies),
            awg_persistent_keepalive: Some(awg_persistent_keepalive),
            awg_hop_ports: if creds.enable_port_hopping
                && !is_additional_container
                && !creds.deploy_hy2
                && !creds.deploy_enigma
                && !creds.awg_hop_ports.trim().is_empty()
            {
                Some(creds.awg_hop_ports.clone())
            } else {
                None
            },
            awg_port_probing: Some(creds.awg_port_probing.unwrap_or(true)),
            up_mbps: 100,
            down_mbps: 100,
            pinned_on_pc: Some(true),
            container_id: Some(container_id.clone()),
            ..Default::default()
        };
        base_awg_profile.uri = build_profile_uri(&base_awg_profile);

        if creds.deploy_awg {
            created_profiles.push(base_awg_profile.clone());
        }

        if creds.deploy_awg_quic {
            let mut quic_profile = base_awg_profile.clone();
            quic_profile.id = Uuid::new_v4().to_string();
            quic_profile.name = format_prof_name("AWG + QUIC Pre-Warm", creds.awg_port);
            quic_profile.protocol = "awg_quic".to_string();
            quic_profile.uri = build_profile_uri(&quic_profile);
            created_profiles.push(quic_profile);
        }

        if creds.deploy_awg_vless {
            let reality_sni = if creds.reality_sni.trim().is_empty() {
                "www.microsoft.com".to_string()
            } else {
                creds.reality_sni.trim().to_string()
            };
            let mut hybrid_profile = base_awg_profile.clone();
            hybrid_profile.id = Uuid::new_v4().to_string();
            hybrid_profile.name = format_prof_name("Hybrid AWG + Reality", creds.awg_port);
            hybrid_profile.protocol = "awg_vless".to_string();
            hybrid_profile.vless_port = Some(creds.vless_port);
            hybrid_profile.uuid = Some(vless_uuid.clone());
            hybrid_profile.reality_public_key = Some(vless_pub.clone());
            hybrid_profile.reality_short_id = Some(vless_sid.clone());
            hybrid_profile.reality_flow = Some("xtls-rprx-vision".to_string());
            hybrid_profile.sni = reality_sni;
            hybrid_profile.uri = build_profile_uri(&hybrid_profile);
            created_profiles.push(hybrid_profile);
        }
    }

    if creds.deploy_awg2 {
        let mut awg2_profile = VpnProfile {
            id: Uuid::new_v4().to_string(),
            name: format_prof_name("AmneziaWG 2.0", creds.awg2_port),
            protocol: "awg2".to_string(),
            server: connect_host.clone(),
            port: creds.awg2_port,
            password: awg2_client_priv.clone(),
            awg_private_key: Some(awg2_client_priv),
            awg_public_key: Some(awg2_server_pub),
            awg_preshared_key: Some(awg2_psk),
            awg_local_address: Some(awg2_client_ip_24),
            awg_local_address_v6: if creds.enable_ipv6_tunnel { Some(awg2_client_ip6_64) } else { None },
            awg_version: Some("2.0".to_string()),
            awg_port_probing: Some(false),
            up_mbps: 100,
            down_mbps: 100,
            pinned_on_pc: Some(true),
            container_id: Some(container_id.clone()),
            ..Default::default()
        };
        awg2_profile.uri = build_profile_uri(&awg2_profile);
        created_profiles.push(awg2_profile);
    }

    if creds.deploy_wg {
        let mut wg_profile = VpnProfile {
            id: Uuid::new_v4().to_string(),
            name: format_prof_name("WireGuard", creds.wg_port),
            protocol: "wireguard".to_string(),
            server: connect_host.clone(),
            port: creds.wg_port,
            password: wg_client_priv.clone(),
            awg_private_key: Some(wg_client_priv),
            awg_public_key: Some(wg_server_pub),
            awg_preshared_key: Some(wg_psk),
            awg_local_address: Some(wg_client_ip_32),
            awg_local_address_v6: if creds.enable_ipv6_tunnel { Some(wg_client_ip6_64) } else { None },
            awg_persistent_keepalive: Some("25".to_string()),
            awg_port_probing: Some(false),
            up_mbps: 100,
            down_mbps: 100,
            pinned_on_pc: Some(true),
            container_id: Some(container_id.clone()),
            ..Default::default()
        };
        wg_profile.uri = build_profile_uri(&wg_profile);
        created_profiles.push(wg_profile);
    }

    if creds.deploy_ssh {
        let ssh_name = format!("SSH Tunnel ({})", format_host_port(&connect_host, ssh_port));
        let mut ssh_profile = VpnProfile {
            id: Uuid::new_v4().to_string(),
            name: ssh_name,
            protocol: "ssh".to_string(),
            server: connect_host.clone(),
            port: ssh_port,
            sni: if creds.username.trim().is_empty() {
                "root".to_string()
            } else {
                creds.username.trim().to_string()
            },
            password: creds.password.clone(),
            insecure: false,
            up_mbps: 100,
            down_mbps: 100,
            tls_fragment: Some(false),
            pinned_on_pc: Some(true),
            ..Default::default()
        };
        ssh_profile.uri = build_profile_uri(&ssh_profile);
        created_profiles.push(ssh_profile);
    }

    if creds.deploy_shadowtls {
        let st_sni = if creds.shadowtls_sni.trim().is_empty() {
            "www.microsoft.com".to_string()
        } else {
            creds.shadowtls_sni.trim().to_string()
        };
        let mut st_profile = VpnProfile {
            id: Uuid::new_v4().to_string(),
            name: format_prof_name("ShadowTLS v3", creds.shadowtls_port),
            protocol: "shadowtls".to_string(),
            server: connect_host.clone(),
            port: creds.shadowtls_port,
            password: ss_password.clone(),
            shadowtls_password: Some(shadowtls_pass),
            shadowtls_sni: Some(st_sni),
            ss_method: Some(creds.ss_method.clone()),
            up_mbps: 100,
            down_mbps: 100,
            tls_fragment: Some(false),
            pinned_on_pc: Some(true),
            container_id: Some(container_id.clone()),
            ..Default::default()
        };
        st_profile.uri = build_profile_uri(&st_profile);
        created_profiles.push(st_profile);
    }

    if creds.deploy_vless_ws {
        let cdn_host = creds.cdn_domain.clone().filter(|d| !d.trim().is_empty()).unwrap_or_else(|| connect_host.clone());
        let mut cdn_profile = VpnProfile {
            id: Uuid::new_v4().to_string(),
            name: format_prof_name("Cloudflare CDN WS", creds.vless_ws_port),
            protocol: "vless_ws".to_string(),
            server: connect_host.clone(),
            port: creds.vless_ws_port,
            insecure: true,
            uuid: Some(vless_uuid.clone()),
            password: vless_uuid.clone(),
            ws_path: Some("/neuroveil-ws".to_string()),
            cdn_host: Some(cdn_host),
            sni: sni.clone(),
            up_mbps: 100,
            down_mbps: 100,
            pinned_on_pc: Some(true),
            container_id: Some(container_id.clone()),
            ..Default::default()
        };
        cdn_profile.uri = build_profile_uri(&cdn_profile);
        created_profiles.push(cdn_profile);
    }

    if creds.deploy_webrtc {
        let mut webrtc_profile = VpnProfile {
            id: Uuid::new_v4().to_string(),
            name: format_prof_name("WebRTC Steganography", creds.webrtc_port),
            protocol: "webrtc".to_string(),
            server: connect_host.clone(),
            port: creds.webrtc_port,
            insecure: true,
            uuid: Some(vless_uuid.clone()),
            password: vless_uuid.clone(),
            ws_path: Some("neuroveil-webrtc".to_string()),
            sni: sni.clone(),
            up_mbps: 100,
            down_mbps: 100,
            pinned_on_pc: Some(true),
            container_id: Some(container_id.clone()),
            ..Default::default()
        };
        webrtc_profile.uri = build_profile_uri(&webrtc_profile);
        created_profiles.push(webrtc_profile);
    }

    if creds.deploy_enigma {
        let enigma_hop = if creds.enable_port_hopping && !is_additional_container && !creds.deploy_hy2 {
            Some("20000:65000".to_string())
        } else {
            None
        };
        let mut enigma_profile = VpnProfile {
            id: Uuid::new_v4().to_string(),
            name: format_prof_name("Enigma v1", creds.enigma_port),
            protocol: "enigma".to_string(),
            server: connect_host.clone(),
            port: creds.enigma_port,
            password: enigma_client_priv.clone(),
            awg_private_key: Some(enigma_client_priv),
            awg_public_key: Some(enigma_server_pub),
            awg_preshared_key: Some(enigma_psk),
            awg_local_address: Some(enigma_client_ip_24),
            awg_local_address_v6: if creds.enable_ipv6_tunnel { Some(enigma_client_ip6_64) } else { None },
            awg_hop_ports: enigma_hop.clone(),
            hop_ports: enigma_hop,
            enigma_keybook: Some(enigma_keybook_b64),
            enigma_mimic: Some("auto".to_string()),
            up_mbps: 100,
            down_mbps: 100,
            pinned_on_pc: Some(true),
            container_id: Some(container_id.clone()),
            ..Default::default()
        };
        enigma_profile.uri = build_profile_uri(&enigma_profile);
        created_profiles.push(enigma_profile);
    }

    if creds.deploy_hydra {
        let mut hydra_profile = VpnProfile {
            id: Uuid::new_v4().to_string(),
            name: format_prof_name("Enigma v2 Hydra", creds.hydra_port),
            protocol: "enigma_v2".to_string(),
            server: connect_host.clone(),
            port: creds.hydra_port,
            sni: hydra_sni.clone(),
            password: hydra_client_priv.clone(),
            awg_private_key: Some(hydra_client_priv),
            awg_public_key: Some(hydra_server_pub),
            awg_preshared_key: Some(hydra_psk),
            awg_local_address: Some(hydra_client_ip_24),
            awg_local_address_v6: if creds.enable_ipv6_tunnel { Some(hydra_client_ip6_64) } else { None },
            enigma_keybook: Some(hydra_keybook_b64),
            hydra_relay_url: hydra_relay_url.clone(),
            hydra_max_chunk_kb: Some(10),
            hydra_pool_size: Some(6),
            up_mbps: 100,
            down_mbps: 100,
            pinned_on_pc: Some(true),
            container_id: Some(container_id.clone()),
            ..Default::default()
        };
        hydra_profile.uri = build_profile_uri(&hydra_profile);
        created_profiles.push(hydra_profile);
    }

    if creds.deploy_veil {
        let veil_sni_eff = if creds.veil_sni.trim().is_empty() {
            "www.cloudflare.com".to_string()
        } else {
            creds.veil_sni.trim().to_string()
        };
        let mut veil_profile = VpnProfile {
            id: Uuid::new_v4().to_string(),
            name: format_prof_name("Veil QUIC", creds.veil_port),
            protocol: "veil".to_string(),
            server: connect_host.clone(),
            port: creds.veil_port,
            sni: veil_sni_eff,
            password: deployed_veil_secret.clone(),
            veil_secret: Some(deployed_veil_secret),
            veil_cert_sha256: deployed_veil_fp,
            veil_padding: Some(true),
            veil_auto_fallback: Some(true),
            up_mbps: 100,
            down_mbps: 100,
            pinned_on_pc: Some(true),
            container_id: Some(container_id.clone()),
            ..Default::default()
        };
        veil_profile.uri = build_profile_uri(&veil_profile);
        created_profiles.push(veil_profile);
    }

    if creds.deploy_obscure {
        let obscure_sni_eff = if creds.obscure_sni.trim().is_empty() {
            "www.cloudflare.com".to_string()
        } else {
            creds.obscure_sni.trim().to_string()
        };
        let obs_mode = if creds.obscure_mode.trim().eq_ignore_ascii_case("split") {
            "split".to_string()
        } else {
            "h2".to_string()
        };
        let obs_label = if obs_mode == "split" {
            "Obscure Split-HTTP"
        } else {
            "Obscure Stealth H2"
        };
        let mut obscure_profile = VpnProfile {
            id: Uuid::new_v4().to_string(),
            name: format_prof_name(obs_label, creds.obscure_port),
            protocol: "obscure".to_string(),
            server: connect_host.clone(),
            port: creds.obscure_port,
            sni: obscure_sni_eff,
            password: deployed_obscure_secret.clone(),
            veil_secret: Some(deployed_obscure_secret),
            veil_cert_sha256: deployed_obscure_fp,
            veil_padding: Some(true),
            obscure_mode: Some(obs_mode),
            obscure_relay_url: creds
                .obscure_relay_url
                .clone()
                .filter(|s| !s.trim().is_empty()),
            obscure_chunk_kb: Some(10),
            obscure_pool_size: Some(3),
            up_mbps: 100,
            down_mbps: 100,
            pinned_on_pc: Some(true),
            container_id: Some(container_id.clone()),
            ..Default::default()
        };
        obscure_profile.uri = build_profile_uri(&obscure_profile);
        created_profiles.push(obscure_profile);
    }

    emit_log(
        app,
        &format!(
            "=== Готово! Контейнер {} развернут ({}), профили добавлены в клиент ===",
            container_id, runtime_name
        ),
    );

    Ok(DeployResult {
        success: true,
        message: format!(
            "Контейнер {} успешно создан! Профили готовы к подключению.",
            container_id
        ),
        created_profiles,
        new_ssh_port: None,
        container_id: Some(container_id),
    })
}

#[derive(Clone, Debug)]
struct ResolvedContainer {
    id: String,
    cdir: String,
    runtime: String,
    unit_name: String,
    enable_port_hopping: bool,
}

async fn resolve_container_target(
    sess: &Handle<SshClientHandler>,
    requested_id: Option<&str>,
    port_hint: Option<u16>,
) -> Result<ResolvedContainer, String> {
    let req = requested_id.map(|s| s.trim()).filter(|s| !s.is_empty());

    let inspect_one = |cid: &str, raw_meta: &str| -> ResolvedContainer {
        let meta = serde_json::from_str::<serde_json::Value>(raw_meta).ok();
        let runtime = meta
            .as_ref()
            .and_then(|m| m["runtime"].as_str())
            .unwrap_or("systemd")
            .to_string();
        let unit_name = if runtime == "docker" {
            meta.as_ref()
                .and_then(|m| m["docker_name"].as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("neuroveil-{}", cid))
        } else {
            meta.as_ref()
                .and_then(|m| m["service_name"].as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("neuroveil-{}", cid))
        };
        let enable_port_hopping = meta
            .as_ref()
            .and_then(|m| m["enable_port_hopping"].as_bool())
            .unwrap_or(false);
        ResolvedContainer {
            id: cid.to_string(),
            cdir: format!("/opt/neuroveil/containers/{}", cid),
            runtime,
            unit_name,
            enable_port_hopping,
        }
    };

    if let Some(cid) = req {
        if cid == "legacy-singbox" {
            let (code, _) = run_remote_cmd(sess, "test -f /etc/sing-box/config.json").await?;
            if code != 0 {
                return Err("На сервере не найден /etc/sing-box/config.json.".to_string());
            }
            return Ok(ResolvedContainer {
                id: "legacy-singbox".to_string(),
                cdir: "/etc/sing-box".to_string(),
                runtime: "systemd".to_string(),
                unit_name: "sing-box".to_string(),
                enable_port_hopping: true,
            });
        }
        let cid = validate_safe_id(cid, "контейнера")?;
        let cdir = format!("/opt/neuroveil/containers/{}", cid);
        let (code, _) = run_remote_cmd(sess, &format!("test -f \"{}/config.json\"", cdir)).await?;
        if code != 0 {
            return Err(format!("Контейнер {} не найден на сервере.", cid));
        }
        let (_, meta_raw) = run_remote_cmd(sess, &format!("cat \"{}/meta.json\" 2>/dev/null || true", cdir))
            .await
            .unwrap_or((1, String::new()));
        return Ok(inspect_one(&cid, &meta_raw));
    }

    // Auto-discover containers when container_id is not explicitly specified
    let (_, list_out) = run_remote_cmd(
        sess,
        "for d in /opt/neuroveil/containers/*; do [ -f \"$d/config.json\" ] && basename \"$d\"; done 2>/dev/null || true",
    )
    .await
    .unwrap_or((1, String::new()));

    let cids: Vec<String> = list_out
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();

    if let Some(target_port) = port_hint.filter(|&p| p > 0) {
        for cid in &cids {
            let cdir = format!("/opt/neuroveil/containers/{}", cid);
            let (_, cfg_raw) = run_remote_cmd(sess, &format!("cat \"{}/config.json\" 2>/dev/null || true", cdir))
                .await
                .unwrap_or((1, String::new()));
            if let Ok(cfg) = serde_json::from_str::<serde_json::Value>(&cfg_raw) {
                let in_ib = cfg["inbounds"]
                    .as_array()
                    .map(|arr| arr.iter().any(|ib| ib["listen_port"].as_u64() == Some(target_port as u64)))
                    .unwrap_or(false);
                let in_ep = cfg["endpoints"]
                    .as_array()
                    .map(|arr| arr.iter().any(|ep| ep["listen_port"].as_u64() == Some(target_port as u64)))
                    .unwrap_or(false);
                if in_ib || in_ep {
                    let (_, meta_raw) = run_remote_cmd(sess, &format!("cat \"{}/meta.json\" 2>/dev/null || true", cdir))
                        .await
                        .unwrap_or((1, String::new()));
                    return Ok(inspect_one(cid, &meta_raw));
                }
            }
            for vo_file in ["veil.json", "obscure.json"] {
                let (_, vo_raw) = run_remote_cmd(sess, &format!("cat \"{}/{}\" 2>/dev/null || true", cdir, vo_file))
                    .await
                    .unwrap_or((1, String::new()));
                if let Ok(vj) = serde_json::from_str::<serde_json::Value>(&vo_raw) {
                    if vj["port"].as_u64() == Some(target_port as u64) {
                        let (_, meta_raw) = run_remote_cmd(sess, &format!("cat \"{}/meta.json\" 2>/dev/null || true", cdir))
                            .await
                            .unwrap_or((1, String::new()));
                        return Ok(inspect_one(cid, &meta_raw));
                    }
                }
            }
        }
    }

    let (legacy_code, _) = run_remote_cmd(sess, "test -f /etc/sing-box/config.json").await.unwrap_or((1, String::new()));
    if legacy_code == 0 && (port_hint.is_none() || cids.is_empty()) {
        return Ok(ResolvedContainer {
            id: "legacy-singbox".to_string(),
            cdir: "/etc/sing-box".to_string(),
            runtime: "systemd".to_string(),
            unit_name: "sing-box".to_string(),
            enable_port_hopping: true,
        });
    }

    if let Some(first_cid) = cids.first() {
        let cdir = format!("/opt/neuroveil/containers/{}", first_cid);
        let (_, meta_raw) = run_remote_cmd(sess, &format!("cat \"{}/meta.json\" 2>/dev/null || true", cdir))
            .await
            .unwrap_or((1, String::new()));
        return Ok(inspect_one(first_cid, &meta_raw));
    }

    if legacy_code == 0 {
        return Ok(ResolvedContainer {
            id: "legacy-singbox".to_string(),
            cdir: "/etc/sing-box".to_string(),
            runtime: "systemd".to_string(),
            unit_name: "sing-box".to_string(),
            enable_port_hopping: true,
        });
    }

    Err("На сервере не развернут ни один контейнер VPN. Сначала разверните VPN в разделе «Добавление и Автодеплой».".to_string())
}

fn build_container_restart_cmd(target: &ResolvedContainer, start_if_active: bool) -> String {
    if target.runtime == "docker" {
        if start_if_active {
            format!(
                "if ! docker inspect \"{u}\" >/dev/null 2>&1; then\n\
                   TUN_FLAG=\"\"; if [ -e /dev/net/tun ]; then TUN_FLAG=\"--device=/dev/net/tun\"; fi\n\
                   docker run -d --name \"{u}\" --restart=always --network=host --cap-add=NET_ADMIN $TUN_FLAG -e ENABLE_DEPRECATED_LEGACY_DOMAIN_STRATEGY_OPTIONS=true -v /usr/local/bin/sing-box:/usr/local/bin/sing-box:ro -v \"{cdir}\":/etc/sing-box debian:bookworm-slim /usr/local/bin/sing-box run -c /etc/sing-box/config.json >/dev/null 2>&1 || true\n\
                 else\n\
                   docker restart \"{u}\" >/dev/null 2>&1 || docker start \"{u}\" >/dev/null 2>&1\n\
                 fi\n\
                 sleep 1\n\
                 if [ \"$(docker inspect -f '{{{{.State.Running}}}}' \"{u}\" 2>/dev/null)\" = \"true\" ]; then echo \"active\"; else echo \"inactive\"; exit 1; fi",
                u = target.unit_name,
                cdir = target.cdir
            )
        } else {
            format!("docker stop \"{u}\" >/dev/null 2>&1 || true\necho \"stopped\"", u = target.unit_name)
        }
    } else if start_if_active {
        if target.id != "legacy-singbox" {
            format!(
                "if [ ! -f \"/etc/systemd/system/{u}.service\" ]; then\n\
cat << 'EOF_AUTOSVC' > \"/etc/systemd/system/{u}.service\"\n\
[Unit]\n\
Description=NeuroVeil VPN Container {cid}\n\
After=network.target nss-lookup.target\n\
\n\
[Service]\n\
Type=simple\n\
Environment=ENABLE_DEPRECATED_LEGACY_DOMAIN_STRATEGY_OPTIONS=true\n\
ExecStart=/usr/local/bin/sing-box run -c {cdir}/config.json\n\
Restart=on-failure\n\
RestartSec=3\n\
OOMScoreAdjust=-900\n\
LimitNOFILE=1048576\n\
\n\
[Install]\n\
WantedBy=multi-user.target\n\
EOF_AUTOSVC\n\
systemctl daemon-reload >/dev/null 2>&1 || true\n\
systemctl enable \"{u}\" >/dev/null 2>&1 || true\n\
fi\n\
systemctl restart \"{u}\"\n\
sleep 1\n\
systemctl is-active \"{u}\"",
                u = target.unit_name,
                cid = target.id,
                cdir = target.cdir
            )
        } else {
            format!(
                "systemctl restart \"{u}\"\nsleep 1\nsystemctl is-active \"{u}\"",
                u = target.unit_name
            )
        }
    } else {
        format!("systemctl stop \"{u}\" || true\necho \"stopped\"", u = target.unit_name)
    }
}

pub async fn clean_vps(app: &AppHandle, creds: &VpsCredentials) -> Result<String, String> {
    emit_log(
        app,
        &format!("=== Старт очистки сервера {} ===", creds.host),
    );
    let sess = connect_ssh(app, creds).await?;
    emit_log(
        app,
        "SSH-соединение установлено. Остановка и удаление всех контейнеров и служб VPN...",
    );

    let clean_cmd = format!(
        r#"
if command -v docker >/dev/null 2>&1; then
    NV_CIDS=$(docker ps -aq --filter "name=neuroveil-" 2>/dev/null || true)
    if [ -n "$NV_CIDS" ]; then
        docker rm -f $NV_CIDS >/dev/null 2>&1 || true
    fi
fi
for unit in /etc/systemd/system/neuroveil-*.service; do
    if [ -f "$unit" ]; then
        uname=$(basename "$unit")
        systemctl stop "$uname" >/dev/null 2>&1 || true
        systemctl disable "$uname" >/dev/null 2>&1 || true
        rm -f "$unit"
    fi
done
for pf in /opt/neuroveil/containers/*/enigma.pid /etc/sing-box/enigma.pid /opt/neuroveil/containers/*/hydra.pid /etc/sing-box/hydra.pid; do
    if [ -f "$pf" ]; then
        kill "$(cat "$pf" 2>/dev/null)" >/dev/null 2>&1 || true
    fi
done
rm -rf /opt/neuroveil/containers

systemctl stop sing-box >/dev/null 2>&1 || true
systemctl disable sing-box >/dev/null 2>&1 || true
systemctl stop fail2ban >/dev/null 2>&1 || true
systemctl disable fail2ban >/dev/null 2>&1 || true
systemctl disable neuroveil-iptables >/dev/null 2>&1 || true
rm -f /etc/systemd/system/sing-box.service
rm -f /etc/systemd/system/neuroveil-iptables.service
rm -f /etc/iptables/rules.v4 /etc/iptables/rules.v6
rm -f /etc/systemd/system/ssh.socket.d/neuroveil-ports.conf
systemctl daemon-reload >/dev/null 2>&1 || true
systemctl restart ssh.socket >/dev/null 2>&1 || systemctl restart ssh >/dev/null 2>&1 || systemctl restart sshd >/dev/null 2>&1 || true
rm -rf /etc/sing-box
rm -f /usr/local/bin/sing-box
rm -f /usr/local/bin/neuroveil-enigma-srv
rm -f /usr/local/src/neuroveil-enigma-srv.c
rm -f /var/log/neuroveil-enigma-*.log
rm -f /usr/local/bin/neuroveil-hydra-srv
rm -f /usr/local/src/neuroveil-hydra-srv.c
rm -f /var/log/neuroveil-hydra-*.log
for svc in /etc/systemd/system/neuroveil-veil-*.service /etc/systemd/system/neuroveil-obscure-*.service; do
    [ -f "$svc" ] || continue
    bn="$(basename "$svc" .service)"
    systemctl stop "$bn" >/dev/null 2>&1 || true
    systemctl disable "$bn" >/dev/null 2>&1 || true
    rm -f "$svc"
done
pkill -f neuroveil-veil-srv >/dev/null 2>&1 || true
rm -f /usr/local/bin/neuroveil-veil-srv
rm -rf /usr/local/src/neuroveil-veil-proto
rm -f /var/log/neuroveil-veil-*.log /var/log/neuroveil-obscure-*.log
rm -f /usr/local/bin/neuroveil-antisleep.sh
rm -f /var/run/neuroveil-antisleep.pid
if [ -x /usr/local/bin/neuroveil-block-ru.sh ]; then
    /usr/local/bin/neuroveil-block-ru.sh remove >/dev/null 2>&1 || true
fi
rm -f /usr/local/bin/neuroveil-block-ru.sh
rm -f /etc/systemd/system/neuroveil-block-ru.service
rm -f /etc/cron.d/neuroveil-block-ru
rm -f /opt/neuroveil/block_ru.enabled /opt/neuroveil/geoip-ru.srs /opt/neuroveil/ru-ipv4.zone /opt/neuroveil/ru-ipv6.zone /opt/neuroveil/traffic-filter.json /opt/neuroveil/allow-ips.list /opt/neuroveil/allow-domains.list /opt/neuroveil/custom-block-ips.list /opt/neuroveil/custom-block-domains.list
rm -f /etc/sysctl.d/99-neuroveil-vpn.conf
rm -f /etc/sysctl.d/99-neuroveil-antisleep.conf
rm -f /etc/sysctl.d/99-aegis-vpn.conf
rm -f /etc/ssh/sshd_config.d/99-neuroveil*.conf
rm -f /etc/ssh/sshd_config.d/99-aegis*.conf
systemctl reload ssh >/dev/null 2>&1 || systemctl reload sshd >/dev/null 2>&1 || true

if command -v ufw >/dev/null 2>&1; then
    ufw delete allow {vless_port}/tcp >/dev/null 2>&1 || true
    ufw delete allow {hy2_port}/udp >/dev/null 2>&1 || true
    ufw delete allow {tuic_port}/udp >/dev/null 2>&1 || true
fi
iptables -P INPUT ACCEPT >/dev/null 2>&1 || true
iptables -P FORWARD ACCEPT >/dev/null 2>&1 || true
iptables -P OUTPUT ACCEPT >/dev/null 2>&1 || true
iptables -F >/dev/null 2>&1 || true
iptables -X >/dev/null 2>&1 || true
iptables -t nat -F >/dev/null 2>&1 || true
iptables -t nat -X >/dev/null 2>&1 || true
echo "CLEAN_OK"
"#,
        vless_port = creds.vless_port,
        hy2_port = creds.hy2_port,
        tuic_port = creds.tuic_port
    );

    let (code, out) = run_remote_cmd(&sess, &clean_cmd).await?;
    let _ = sess
        .disconnect(russh::Disconnect::ByApplication, "clean completed", "en")
        .await;
    if code != 0 && !out.contains("CLEAN_OK") {
        return Err(format!("Ошибка при очистке сервера: {}", out));
    }

    emit_log(
        app,
        "Удалены: все контейнеры NeuroVeil, сервис sing-box, конфигурации и правила портов.",
    );

    emit_log(app, "=== Сервер полностью очищен! ===");

    Ok("Сервер успешно очищен от всех контейнеров и компонентов VPN.".to_string())
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct StoredMultiItem {
    protocol: String,
    port: u16,
    credential: String,
    #[serde(default)]
    ip: Option<String>,
    #[serde(default)]
    label: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct StoredMultiGroup {
    id: String,
    name: String,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    items: Vec<StoredMultiItem>,
}

fn profile_credential(p: &VpnProfile) -> String {
    match p.protocol.as_str() {
        "vless" | "vless_ws" | "webrtc" => p
            .uuid
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&p.password)
            .trim()
            .to_string(),
        "shadowtls" => p
            .shadowtls_password
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&p.password)
            .trim()
            .to_string(),
        "amneziawg" | "awg_quic" | "awg_vless" | "awg2" | "enigma" | "enigma_v2" | "hydra" | "wireguard" => p
            .awg_private_key
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&p.password)
            .trim()
            .to_string(),
        _ => p.password.trim().to_string(),
    }
}

fn apply_multi_groups(
    profiles: &mut [VpnProfile],
    cid: &str,
    multi_raw: &str,
) -> Vec<VpsMultiProtocolGroup> {
    let trimmed = multi_raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let Ok(stored_groups) = serde_json::from_str::<Vec<StoredMultiGroup>>(trimmed) else {
        return Vec::new();
    };

    let mut assigned: HashSet<usize> = HashSet::new();
    let mut out_groups: Vec<VpsMultiProtocolGroup> = Vec::new();

    for grp in stored_groups {
        let mut matched_indices: Vec<usize> = Vec::new();
        for item in &grp.items {
            let item_cred = item.credential.trim();
            let item_label = item.label.trim();
            let is_vo = is_veil_family_protocol(&item.protocol);
            // 0. For Veil/Obscure (shared server secret across named clients), prefer exact label match first
            let mut found_idx = if is_vo && !item_label.is_empty() {
                profiles.iter().enumerate().find_map(|(idx, p)| {
                    if assigned.contains(&idx) || matched_indices.contains(&idx) {
                        return None;
                    }
                    let p_name = p.name.trim();
                    let p_base = p_name
                        .rsplit_once(" [")
                        .map(|(b, _)| b.trim())
                        .unwrap_or(p_name);
                    if p.protocol == item.protocol
                        && (item.port == 0 || p.port == item.port)
                        && (p_name == item_label || p_base == item_label)
                    {
                        Some(idx)
                    } else {
                        None
                    }
                })
            } else {
                None
            };
            // 1. Exact credential match (protocol + port + credential)
            if found_idx.is_none() {
                found_idx = profiles.iter().enumerate().find_map(|(idx, p)| {
                    if assigned.contains(&idx) || matched_indices.contains(&idx) {
                        return None;
                    }
                    if p.protocol == item.protocol
                        && (item.port == 0 || p.port == item.port)
                        && !item_cred.is_empty()
                        && profile_credential(p) == item_cred
                    {
                        Some(idx)
                    } else {
                        None
                    }
                });
            }

            // 2. Fallback match by IP or label (e.g. Shadowsocks sharing inbound password)
            if found_idx.is_none() {
                found_idx = profiles.iter().enumerate().find_map(|(idx, p)| {
                    if assigned.contains(&idx) || matched_indices.contains(&idx) {
                        return None;
                    }
                    let ip_match = item
                        .ip
                        .as_deref()
                        .map(|ip| !ip.trim().is_empty() && p.awg_local_address.as_deref() == Some(ip))
                        .unwrap_or(false);
                    let label_match = !item.label.trim().is_empty() && p.name.trim() == item.label.trim();
                    if p.protocol == item.protocol
                        && (item.port == 0 || p.port == item.port)
                        && (ip_match || label_match)
                    {
                        Some(idx)
                    } else {
                        None
                    }
                });
            }

            if let Some(idx) = found_idx {
                matched_indices.push(idx);
            }
        }

        if matched_indices.len() >= 2 {
            let mut proto_list = Vec::new();
            let mut id_list = Vec::new();
            for &idx in &matched_indices {
                assigned.insert(idx);
                profiles[idx].multi_group_id = Some(grp.id.clone());
                profiles[idx].multi_group_name = Some(grp.name.clone());
                proto_list.push(profiles[idx].protocol.clone());
                id_list.push(profiles[idx].id.clone());
            }
            out_groups.push(VpsMultiProtocolGroup {
                id: grp.id,
                name: grp.name,
                container_id: cid.to_string(),
                created_at: grp.created_at,
                protocols: proto_list,
                profile_ids: id_list,
            });
        }
    }

    out_groups
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CreateDeviceKeysResult {
    pub created: Vec<VpnProfile>,
    pub skipped: Vec<String>,
}

async fn generate_wg_keypair_remote(sess: &Handle<SshClientHandler>) -> Result<(String, String), String> {
    let (code, out) = run_remote_cmd(sess, "/usr/local/bin/sing-box generate wg-keypair").await?;
    if code != 0 {
        return Err(format!("Ошибка генерации ключей WireGuard: {}", out));
    }
    let mut priv_key = String::new();
    let mut pub_key = String::new();
    for line in out.lines() {
        let l = line.trim();
        if l.starts_with("PrivateKey:") {
            priv_key = l.trim_start_matches("PrivateKey:").trim().to_string();
        } else if l.starts_with("PublicKey:") {
            pub_key = l.trim_start_matches("PublicKey:").trim().to_string();
        }
    }
    if priv_key.is_empty() || pub_key.is_empty() {
        return Err(format!("Не удалось разобрать ключи WireGuard:\n{}", out));
    }
    Ok((priv_key, pub_key))
}

async fn generate_reality_keypair_remote(
    sess: &Handle<SshClientHandler>,
) -> Result<(String, String, String), String> {
    let (code, out) = run_remote_cmd(sess, "/usr/local/bin/sing-box generate reality-keypair").await?;
    if code != 0 {
        return Err(format!("Ошибка генерации ключей Reality: {}", out));
    }
    let mut priv_key = String::new();
    let mut pub_key = String::new();
    for line in out.lines() {
        let l = line.trim();
        if l.starts_with("PrivateKey:") {
            priv_key = l.trim_start_matches("PrivateKey:").trim().to_string();
        } else if l.starts_with("PublicKey:") {
            pub_key = l.trim_start_matches("PublicKey:").trim().to_string();
        }
    }
    if priv_key.is_empty() || pub_key.is_empty() {
        return Err(format!("Не удалось получить ключи Reality:\n{}", out));
    }
    let (_, sid_out) = run_remote_cmd(sess, "openssl rand -hex 8").await?;
    let sid = sid_out
        .trim()
        .lines()
        .last()
        .unwrap_or("0123456789abcdef")
        .trim()
        .to_string();
    Ok((priv_key, pub_key, sid))
}

async fn probe_vps_used_ports_and_octets(
    sess: &Handle<SshClientHandler>,
    cfg: &serde_json::Value,
) -> (HashSet<u16>, HashSet<u8>) {
    let (_, probe_out) = run_remote_cmd(
        sess,
        r#"
echo "===PORTS==="
ss -tulnH 2>/dev/null | awk '{print $5}' | rev | cut -d: -f1 | rev | sort -un || true
grep -hoE '"(listen_port|external_port|wg_port|veil_port|obscure_port|port)"\s*:\s*[0-9]+' /etc/sing-box/config.json /etc/sing-box/enigma.json /etc/sing-box/hydra.json /opt/neuroveil/containers/*/config.json /opt/neuroveil/containers/*/enigma.json /opt/neuroveil/containers/*/hydra.json /opt/neuroveil/containers/*/veil.json /opt/neuroveil/containers/*/obscure.json /opt/neuroveil/containers/*/meta.json 2>/dev/null | grep -oE '[0-9]+' || true
echo "===SUBNETS==="
grep -hoE '10\.8\.[0-9]+' /etc/sing-box/config.json /opt/neuroveil/containers/*/config.json 2>/dev/null | sort -u || true
"#,
    )
    .await
    .unwrap_or((0, String::new()));

    let mut used_ports: HashSet<u16> = HashSet::new();
    let mut used_octets: HashSet<u8> = HashSet::new();
    let mut section = "";
    for line in probe_out.lines() {
        let t = line.trim();
        if t == "===PORTS===" {
            section = "ports";
            continue;
        } else if t == "===SUBNETS===" {
            section = "subnets";
            continue;
        }
        match section {
            "ports" => {
                if let Ok(p) = t.parse::<u16>() {
                    if p > 0 {
                        used_ports.insert(p);
                    }
                }
            }
            "subnets" => {
                if let Some(oct_str) = t.strip_prefix("10.8.") {
                    if let Ok(o) = oct_str.parse::<u8>() {
                        used_octets.insert(o);
                    }
                }
            }
            _ => {}
        }
    }

    if let Some(inbounds) = cfg["inbounds"].as_array() {
        for ib in inbounds {
            if let Some(p) = ib["listen_port"].as_u64() {
                if p > 0 {
                    used_ports.insert(p as u16);
                }
            }
        }
    }
    if let Some(endpoints) = cfg["endpoints"].as_array() {
        for ep in endpoints {
            if let Some(p) = ep["listen_port"].as_u64() {
                if p > 0 {
                    used_ports.insert(p as u16);
                }
            }
            if let Some(addrs) = ep["address"].as_array() {
                for a in addrs {
                    if let Some(s) = a.as_str() {
                        if let Some(rest) = s.strip_prefix("10.8.") {
                            if let Some(oct_str) = rest.split('.').next() {
                                if let Ok(oct) = oct_str.parse::<u8>() {
                                    used_octets.insert(oct);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    (used_ports, used_octets)
}

async fn ensure_container_tls_certs_remote(
    sess: &Handle<SshClientHandler>,
    target: &ResolvedContainer,
    sni: &str,
    certs_ready: &mut bool,
) -> Result<(String, String), String> {
    if !*certs_ready {
        let cert_cmd = format!(
            r#"
if [ ! -s "{cdir}/cert.pem" ] || [ ! -s "{cdir}/key.pem" ]; then
    openssl ecparam -genkey -name prime256v1 -out "{cdir}/key.pem" && \
    openssl req -new -x509 -key "{cdir}/key.pem" -out "{cdir}/cert.pem" -subj "/CN={sni}" -days 3650 && \
    chmod 600 "{cdir}/key.pem" "{cdir}/cert.pem"
fi
"#,
            cdir = target.cdir,
            sni = sni
        );
        let (code, out) = run_remote_cmd(sess, &cert_cmd).await?;
        if code != 0 {
            return Err(format!("Ошибка генерации TLS-сертификатов контейнера: {}", out));
        }
        *certs_ready = true;
    }

    if target.runtime == "docker" {
        Ok((
            "/etc/sing-box/cert.pem".to_string(),
            "/etc/sing-box/key.pem".to_string(),
        ))
    } else {
        Ok((
            format!("{}/cert.pem", target.cdir),
            format!("{}/key.pem", target.cdir),
        ))
    }
}

fn ensure_route_direct_for_wg(cfg: &mut serde_json::Value, tag: &str, cidr: &str) {
    if !cfg["outbounds"].is_array() {
        cfg["outbounds"] = json!([{ "type": "direct", "tag": "direct" }]);
    } else if let Some(obs) = cfg["outbounds"].as_array_mut() {
        if !obs.iter().any(|o| o["tag"].as_str() == Some("direct")) {
            obs.push(json!({ "type": "direct", "tag": "direct" }));
        }
    }

    if !cfg["route"].is_object() {
        cfg["route"] = json!({ "rules": [], "final": "direct" });
    }
    if cfg["route"]["final"].as_str().unwrap_or("").is_empty() {
        cfg["route"]["final"] = json!("direct");
    }
    if !cfg["route"]["rules"].is_array() {
        cfg["route"]["rules"] = json!([]);
    }
    if let Some(rules) = cfg["route"]["rules"].as_array_mut() {
        let has_inbound_rule = rules.iter().any(|r| {
            r["inbound"]
                .as_array()
                .map(|arr| arr.iter().any(|v| v.as_str() == Some(tag)))
                .unwrap_or(false)
        });
        if !has_inbound_rule {
            rules.push(json!({
                "inbound": [tag],
                "outbound": "direct"
            }));
        }
        let has_cidr_rule = rules.iter().any(|r| {
            r["source_ip_cidr"]
                .as_array()
                .map(|arr| arr.iter().any(|v| v.as_str() == Some(cidr)))
                .unwrap_or(false)
        });
        if !has_cidr_rule {
            rules.push(json!({
                "source_ip_cidr": [cidr],
                "outbound": "direct"
            }));
        }
    }
}

fn append_tcp_fw_rule(fw: &mut String, port: u16) {
    if port == 0 {
        return;
    }
    fw.push_str(&format!(
        "if command -v ufw >/dev/null 2>&1; then ufw allow {p}/tcp >/dev/null 2>&1 || true; fi\n\
         if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={p}/tcp >/dev/null 2>&1 || true; fi\n\
         iptables -C INPUT -p tcp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT -p tcp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
         iptables -C OUTPUT -p tcp --sport {p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT -p tcp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
         ip6tables -C INPUT -p tcp --dport {p} -j ACCEPT 2>/dev/null || ip6tables -I INPUT -p tcp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
         ip6tables -C OUTPUT -p tcp --sport {p} -j ACCEPT 2>/dev/null || ip6tables -I OUTPUT -p tcp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n",
        p = port
    ));
}

fn append_udp_fw_rule(fw: &mut String, port: u16, wg_cidr: Option<&str>) {
    if port == 0 {
        return;
    }
    fw.push_str(&format!(
        "if command -v ufw >/dev/null 2>&1; then ufw allow {p}/udp >/dev/null 2>&1 || true; fi\n\
         if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={p}/udp >/dev/null 2>&1 || true; fi\n\
         iptables -C INPUT -p udp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT 1 -p udp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
         iptables -C OUTPUT -p udp --sport {p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT 1 -p udp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
         ip6tables -C INPUT -p udp --dport {p} -j ACCEPT 2>/dev/null || ip6tables -I INPUT 1 -p udp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
         ip6tables -C OUTPUT -p udp --sport {p} -j ACCEPT 2>/dev/null || ip6tables -I OUTPUT 1 -p udp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
         iptables -t nat -C PREROUTING -p udp --dport {p} -j RETURN 2>/dev/null || iptables -t nat -I PREROUTING 1 -p udp --dport {p} -j RETURN >/dev/null 2>&1 || true\n",
        p = port
    ));
    if let Some(cidr) = wg_cidr {
        fw.push_str(&format!(
            "if command -v ufw >/dev/null 2>&1; then ufw default allow routed >/dev/null 2>&1 || true; fi\n\
             if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-masquerade >/dev/null 2>&1 || true; fi\n\
             iptables -C FORWARD -s {cidr} -j ACCEPT 2>/dev/null || iptables -I FORWARD -s {cidr} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C FORWARD -d {cidr} -j ACCEPT 2>/dev/null || iptables -I FORWARD -d {cidr} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -t nat -C POSTROUTING -s {cidr} -j MASQUERADE 2>/dev/null || iptables -t nat -A POSTROUTING -s {cidr} -j MASQUERADE >/dev/null 2>&1 || true\n",
            cidr = cidr
        ));
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WgVariant {
    Awg31,
    Awg2,
    WireGuard,
}

fn find_wg_endpoint_idx(cfg: &serde_json::Value, variant: WgVariant, target_tag: &str, default_port: u16) -> Option<usize> {
    let endpoints = cfg["endpoints"].as_array()?;
    for (idx, ep) in endpoints.iter().enumerate() {
        if ep["type"].as_str() == Some("wireguard") && ep["tag"].as_str() == Some(target_tag) {
            return Some(idx);
        }
    }
    if target_tag == "enigma-in" || target_tag == "hydra-in" {
        return None;
    }
    for (idx, ep) in endpoints.iter().enumerate() {
        let tag = ep["tag"].as_str().unwrap_or("");
        let tag_excluded = match variant {
            WgVariant::Awg31 => tag == "enigma-in" || tag == "hydra-in" || tag == "awg2-in" || tag == "wg-in",
            WgVariant::Awg2 => tag == "enigma-in" || tag == "hydra-in" || tag == "awg-in" || tag == "wg-in",
            WgVariant::WireGuard => tag == "enigma-in" || tag == "hydra-in" || tag == "awg-in" || tag == "awg2-in",
        };
        if ep["type"].as_str() == Some("wireguard")
            && !tag_excluded
            && ep["listen_port"].as_u64() == Some(default_port as u64)
        {
            return Some(idx);
        }
    }
    if variant == WgVariant::Awg31 {
        for (idx, ep) in endpoints.iter().enumerate() {
            let tag = ep["tag"].as_str().unwrap_or("");
            if ep["type"].as_str() == Some("wireguard")
                && tag != "awg2-in"
                && tag != "wg-in"
                && tag != "enigma-in"
                && tag != "hydra-in"
                && tag != "gw-in"
            {
                return Some(idx);
            }
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
async fn ensure_vless_reality_ready(
    app: &AppHandle,
    sess: &Handle<SshClientHandler>,
    target: &ResolvedContainer,
    creds: &VpsCredentials,
    cfg: &mut serde_json::Value,
    reality_json_opt: &mut Option<serde_json::Value>,
    reality_loaded: &mut bool,
    reality_dirty: &mut bool,
    cfg_dirty: &mut bool,
    host_probe: &mut Option<(HashSet<u16>, HashSet<u8>)>,
    fw_rules: &mut String,
) -> Result<(), String> {
    if !*reality_loaded {
        let (_, real_raw) = run_remote_cmd(sess, &format!("cat \"{}/reality.json\" 2>/dev/null", target.cdir)).await?;
        *reality_json_opt = serde_json::from_str(&real_raw).ok();
        *reality_loaded = true;
    }

    let plain_vless_idx = cfg["inbounds"].as_array().and_then(|arr| {
        arr.iter().position(|ib| {
            ib["type"].as_str() == Some("vless")
                && ib["transport"]["type"].as_str().unwrap_or("").is_empty()
        })
    });

    let reality_valid = reality_json_opt
        .as_ref()
        .map(|j| {
            !j["private_key"].as_str().unwrap_or("").trim().is_empty()
                && !j["public_key"].as_str().unwrap_or("").trim().is_empty()
                && !j["short_id"].as_str().unwrap_or("").trim().is_empty()
        })
        .unwrap_or(false);

    if !reality_valid {
        let (priv_key, pub_key, sid) = generate_reality_keypair_remote(sess).await?;
        *reality_json_opt = Some(json!({
            "private_key": priv_key,
            "public_key": pub_key,
            "short_id": sid
        }));
        *reality_dirty = true;

        if let Some(idx) = plain_vless_idx {
            if let Some(ib) = cfg["inbounds"].as_array_mut().and_then(|a| a.get_mut(idx)) {
                let empty_users = ib["users"].as_array().map(|u| u.is_empty()).unwrap_or(true);
                let empty_priv = ib["tls"]["reality"]["private_key"]
                    .as_str()
                    .unwrap_or("")
                    .trim()
                    .is_empty();
                if empty_users || empty_priv {
                    ib["tls"]["reality"]["private_key"] = json!(priv_key);
                    ib["tls"]["reality"]["short_id"] = json!([sid]);
                    *cfg_dirty = true;
                }
            }
        }
        emit_log(
            app,
            &format!(
                "В контейнере {} отсутствовал reality.json — ключи VLESS Reality сгенерированы автоматически.",
                target.id
            ),
        );
    }

    if plain_vless_idx.is_none() {
        if host_probe.is_none() {
            *host_probe = Some(probe_vps_used_ports_and_octets(sess, cfg).await);
        }
        let (used_ports, _) = host_probe.as_mut().unwrap();
        let pref_port = if creds.vless_port == 0 { 443 } else { creds.vless_port };
        let v_port = allocate_free_port(pref_port, used_ports, false);

        let reality_sni = if creds.reality_sni.trim().is_empty() {
            "www.microsoft.com".to_string()
        } else {
            creds.reality_sni.trim().to_string()
        };
        let rj = reality_json_opt.as_ref().unwrap();
        let v_priv = rj["private_key"].as_str().unwrap_or("").to_string();
        let v_sid = rj["short_id"].as_str().unwrap_or("").to_string();

        if !cfg["inbounds"].is_array() {
            cfg["inbounds"] = json!([]);
        }
        if let Some(inbounds) = cfg["inbounds"].as_array_mut() {
            inbounds.push(json!({
                "type": "vless",
                "tag": "vless-in",
                "listen": "::",
                "listen_port": v_port,
                "users": [],
                "tls": {
                    "enabled": true,
                    "server_name": reality_sni,
                    "reality": {
                        "enabled": true,
                        "handshake": {
                            "server": reality_sni,
                            "server_port": 443
                        },
                        "private_key": v_priv,
                        "short_id": [v_sid]
                    }
                }
            }));
        }
        append_tcp_fw_rule(fw_rules, v_port);
        *cfg_dirty = true;
        emit_log(
            app,
            &format!(
                "В контейнере {} автоматически создан инбаунд VLESS Reality (порт TCP {}).",
                target.id, v_port
            ),
        );
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn ensure_awg_ready(
    app: &AppHandle,
    sess: &Handle<SshClientHandler>,
    target: &ResolvedContainer,
    creds: &VpsCredentials,
    variant: WgVariant,
    cfg: &mut serde_json::Value,
    awg_json_opt: &mut Option<serde_json::Value>,
    awg_loaded: &mut bool,
    awg_dirty: &mut bool,
    cfg_dirty: &mut bool,
    host_probe: &mut Option<(HashSet<u16>, HashSet<u8>)>,
    fw_rules: &mut String,
) -> Result<(), String> {
    let is_clean_wg = matches!(variant, WgVariant::Awg2 | WgVariant::WireGuard);
    let file_name = match variant {
        WgVariant::Awg2 => "awg2.json",
        WgVariant::WireGuard => "wg.json",
        WgVariant::Awg31 => "awg.json",
    };
    let file_path = format!("{}/{}", target.cdir, file_name);
    let target_tag = match variant {
        WgVariant::Awg2 => "awg2-in",
        WgVariant::WireGuard => "wg-in",
        WgVariant::Awg31 => "awg-in",
    };
    let default_port = match variant {
        WgVariant::Awg2 => creds.awg2_port,
        WgVariant::WireGuard => creds.wg_port,
        WgVariant::Awg31 => creds.awg_port,
    };
    let display_name = match variant {
        WgVariant::Awg2 => "AmneziaWG 2.0",
        WgVariant::WireGuard => "WireGuard",
        WgVariant::Awg31 => "Amnezia 3.1",
    };

    if !*awg_loaded {
        let (_, raw) = run_remote_cmd(sess, &format!("cat \"{}\" 2>/dev/null", file_path)).await?;
        *awg_json_opt = serde_json::from_str(&raw).ok();
        *awg_loaded = true;
    }

    let ep_idx = find_wg_endpoint_idx(cfg, variant, target_tag, default_port);
    let mut json_valid = awg_json_opt
        .as_ref()
        .map(|j| !j["server_public_key"].as_str().unwrap_or("").trim().is_empty())
        .unwrap_or(false);

    if json_valid && ep_idx.is_none() {
        let recorded_port = awg_json_opt
            .as_ref()
            .and_then(|j| j["port"].as_u64())
            .unwrap_or(0) as u16;
        let collides_with_other_wg = recorded_port > 0
            && cfg["endpoints"]
                .as_array()
                .map(|arr| {
                    arr.iter().any(|ep| {
                        ep["type"].as_str() == Some("wireguard")
                            && ep["tag"].as_str() != Some(target_tag)
                            && ep["listen_port"].as_u64() == Some(recorded_port as u64)
                    })
                })
                .unwrap_or(false);
        if collides_with_other_wg {
            json_valid = false;
            *awg_json_opt = None;
        }
    }

    if json_valid && ep_idx.is_some() {
        return Ok(());
    }

    if host_probe.is_none() {
        *host_probe = Some(probe_vps_used_ports_and_octets(sess, cfg).await);
    }
    let (used_ports, used_octets) = host_probe.as_mut().unwrap();

    let (ep_existing_port, ep_existing_octet, ep_has_peers) = if let Some(idx) = ep_idx {
        let ep = &cfg["endpoints"][idx];
        let p = ep["listen_port"].as_u64().unwrap_or(0) as u16;
        let oct = ep["address"]
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|v| v.as_str())
            .and_then(|s| s.strip_prefix("10.8."))
            .and_then(|rest| rest.split('.').next())
            .and_then(|o| o.parse::<u8>().ok());
        let has_p = ep["peers"].as_array().map(|a| !a.is_empty()).unwrap_or(false);
        (if p > 0 { Some(p) } else { None }, oct, has_p)
    } else {
        (None, None, false)
    };

    let subnet_octet = ep_existing_octet.unwrap_or_else(|| allocate_free_subnet_octet(used_octets));
    let port = if let Some(ep_p) = ep_existing_port {
        used_ports.insert(ep_p);
        ep_p
    } else if let Some(jp) = awg_json_opt
        .as_ref()
        .and_then(|j| j["port"].as_u64())
        .map(|v| v as u16)
        .filter(|&p| p >= 1024 && !used_ports.contains(&p))
    {
        used_ports.insert(jp);
        jp
    } else {
        let preferred = match variant {
            WgVariant::Awg2 => {
                if creds.awg2_port == 0 || creds.awg2_port == 51821 || creds.awg2_port == 51820 {
                    random_u32_in_range(20000, 55000) as u16
                } else {
                    creds.awg2_port
                }
            }
            WgVariant::WireGuard => {
                if creds.wg_port == 0 {
                    51820
                } else {
                    creds.wg_port
                }
            }
            WgVariant::Awg31 => {
                if creds.awg_port == 0 || creds.awg_port == 51820 {
                    random_u32_in_range(20000, 55000) as u16
                } else {
                    creds.awg_port
                }
            }
        };
        allocate_free_port(preferred, used_ports, true)
    };

    if !json_valid {
        let (s_priv, s_pub) = generate_wg_keypair_remote(sess).await?;
        let psk = generate_random_base64_32();

        if is_clean_wg {
            *awg_json_opt = Some(json!({
                "server_private_key": s_priv,
                "server_public_key": s_pub,
                "client_private_key": "",
                "client_public_key": "",
                "preshared_key": psk,
                "port": port,
                "devices": []
            }));
        } else {
            let hpk = generate_random_base64_32();
            let jc = creds.awg_jc.unwrap_or_else(|| random_u32_in_range(4, 7) as u16);
            let jmin = creds.awg_jmin.unwrap_or_else(|| random_u32_in_range(10, 25) as u16);
            let jmax = creds.awg_jmax.unwrap_or_else(|| random_u32_in_range(45, 75) as u16);
            let s1 = creds.awg_s1.map(|v| v.max(12)).unwrap_or_else(|| random_u32_in_range(12, 28) as u16);
            let mut s2 = creds.awg_s2.map(|v| v.max(12)).unwrap_or_else(|| random_u32_in_range(12, 28) as u16);
            if s1 + 56 == s2 {
                s2 += 1;
            }
            let s3 = creds.awg_s3.map(|v| v.max(12)).unwrap_or_else(|| random_u32_in_range(12, 28) as u16);
            let s4 = creds.awg_s4.map(|v| v.max(12)).unwrap_or_else(|| random_u32_in_range(12, 28) as u16);
            let h1 = creds.awg_h1.clone().filter(|s| !s.trim().is_empty() && s.trim() != "1").unwrap_or_else(|| random_u32_in_range(100_000_000, 499_999_999).to_string());
            let h2 = creds.awg_h2.clone().filter(|s| !s.trim().is_empty() && s.trim() != "2").unwrap_or_else(|| random_u32_in_range(500_000_000, 999_999_999).to_string());
            let h3 = creds.awg_h3.clone().filter(|s| !s.trim().is_empty() && s.trim() != "3").unwrap_or_else(|| random_u32_in_range(1_000_000_000, 1_499_999_999).to_string());
            let h4 = creds.awg_h4.clone().filter(|s| !s.trim().is_empty() && s.trim() != "4").unwrap_or_else(|| random_u32_in_range(1_500_000_000, 2_140_000_000).to_string());
            let rekey_after = creds.awg_rekey_after_time.clone().filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("{}-{}", random_u32_in_range(90, 110), random_u32_in_range(115, 140)));
            let rekey_to = creds.awg_rekey_timeout.clone().filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("{}-{}", random_u32_in_range(2, 4), random_u32_in_range(5, 8)));
            let reject_after = creds.awg_reject_after_time.clone().filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("{}-{}", random_u32_in_range(140, 160), random_u32_in_range(170, 200)));
            let keepalive_to = creds.awg_keepalive_timeout.clone().filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("{}-{}", random_u32_in_range(4, 7), random_u32_in_range(12, 18)));
            let max_handshake = creds.awg_max_handshake_attempts.clone().filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("{}-{}", random_u32_in_range(12, 16), random_u32_in_range(18, 24)));
            let persistent_ka = creds.awg_persistent_keepalive.clone().filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("{}-{}", random_u32_in_range(20, 25), random_u32_in_range(30, 40)));
            let disable_cookies = creds.awg_disable_cookies.unwrap_or(true);
            let random_trailers = creds.awg_random_trailers.unwrap_or(true);
            let has_hy2 = cfg["inbounds"]
                .as_array()
                .map(|a| a.iter().any(|ib| ib["type"].as_str() == Some("hysteria2")))
                .unwrap_or(false);
            let has_enigma = cfg["endpoints"]
                .as_array()
                .map(|a| a.iter().any(|ep| ep["tag"].as_str() == Some("enigma-in")))
                .unwrap_or(false);
            let hop_ports = if target.enable_port_hopping && !has_hy2 && !has_enigma {
                if creds.awg_hop_ports.trim().is_empty() {
                    "20000:65000".to_string()
                } else {
                    creds.awg_hop_ports.trim().to_string()
                }
            } else {
                String::new()
            };

            *awg_json_opt = Some(json!({
                "server_private_key": s_priv,
                "server_public_key": s_pub,
                "client_private_key": "",
                "client_public_key": "",
                "header_protection_key": hpk,
                "preshared_key": psk,
                "port": port,
                "hop_ports": hop_ports,
                "jc": jc,
                "jmin": jmin,
                "jmax": jmax,
                "s1": s1,
                "s2": s2,
                "s3": s3,
                "s4": s4,
                "h1": h1,
                "h2": h2,
                "h3": h3,
                "h4": h4,
                "rekey_after_time": rekey_after,
                "rekey_timeout": rekey_to,
                "reject_after_time": reject_after,
                "keepalive_timeout": keepalive_to,
                "max_handshake_attempts": max_handshake,
                "random_trailers": random_trailers,
                "disable_cookies": disable_cookies,
                "persistent_keepalive": persistent_ka,
                "devices": []
            }));
        }

        if let Some(idx) = ep_idx {
            if !ep_has_peers {
                if let Some(ep) = cfg["endpoints"].as_array_mut().and_then(|a| a.get_mut(idx)) {
                    ep["private_key"] = json!(awg_json_opt.as_ref().unwrap()["server_private_key"]);
                    *cfg_dirty = true;
                }
            }
        }
        *awg_dirty = true;
        emit_log(
            app,
            &format!(
                "В контейнере {} отсутствовал {} — параметры {} созданы автоматически.",
                target.id,
                file_name,
                display_name
            ),
        );
    }

    if ep_idx.is_none() {
        let aj = awg_json_opt.as_mut().unwrap();
        if aj["port"].as_u64() != Some(port as u64) {
            aj["port"] = json!(port);
            *awg_dirty = true;
        }
        let server_priv = aj["server_private_key"].as_str().unwrap_or("").to_string();
        let server_ip = format!("10.8.{}.1/24", subnet_octet);
        let cidr = format!("10.8.{}.0/24", subnet_octet);

        let ep_json = if is_clean_wg {
            json!({
                "type": "wireguard",
                "tag": target_tag,
                "listen_port": port,
                "address": [server_ip],
                "private_key": server_priv,
                "mtu": 1420,
                "peers": []
            })
        } else {
            let mut ep = json!({
                "type": "wireguard",
                "tag": "awg-in",
                "listen_port": port,
                "address": [server_ip],
                "private_key": server_priv,
                "mtu": 1280,
                "header_protection_key": aj["header_protection_key"].as_str().unwrap_or(""),
                "random_trailers": aj["random_trailers"].as_bool().unwrap_or(true),
                "disable_cookies": aj["disable_cookies"].as_bool().unwrap_or(true),
                "rekey_after_time": aj["rekey_after_time"].as_str().unwrap_or("95-125"),
                "rekey_timeout": aj["rekey_timeout"].as_str().unwrap_or("3-7"),
                "reject_after_time": aj["reject_after_time"].as_str().unwrap_or("150-180"),
                "keepalive_timeout": aj["keepalive_timeout"].as_str().unwrap_or("5-15"),
                "max_handshake_attempts": aj["max_handshake_attempts"].as_str().unwrap_or("14-20"),
                "jc": aj["jc"].as_u64().unwrap_or(4),
                "jmin": aj["jmin"].as_u64().unwrap_or(15),
                "jmax": aj["jmax"].as_u64().unwrap_or(65),
                "s1": aj["s1"].as_u64().unwrap_or(15),
                "s2": aj["s2"].as_u64().unwrap_or(25),
                "s3": aj["s3"].as_u64().unwrap_or(16),
                "s4": aj["s4"].as_u64().unwrap_or(20),
                "peers": []
            });
            for hk in ["h1", "h2", "h3", "h4"] {
                if let Some(s) = aj[hk].as_str() {
                    if let Ok(num) = s.trim().parse::<u32>() {
                        ep[hk] = json!(num);
                    } else {
                        ep[hk] = json!(s);
                    }
                } else if let Some(u) = aj[hk].as_u64() {
                    ep[hk] = json!(u);
                }
            }
            ep
        };

        if !cfg["endpoints"].is_array() {
            cfg["endpoints"] = json!([]);
        }
        if let Some(endpoints) = cfg["endpoints"].as_array_mut() {
            endpoints.push(ep_json);
        }
        ensure_route_direct_for_wg(cfg, target_tag, &cidr);
        append_udp_fw_rule(fw_rules, port, Some(&cidr));
        if variant == WgVariant::Awg31 && !aj["hop_ports"].as_str().unwrap_or("").trim().is_empty() {
            for udp_p in collect_cfg_udp_ports(cfg) {
                fw_rules.push_str(&format!(
                    "iptables -t nat -C PREROUTING -p udp --dport {p} -j RETURN 2>/dev/null || iptables -t nat -I PREROUTING 1 -p udp --dport {p} -j RETURN >/dev/null 2>&1 || true\n",
                    p = udp_p
                ));
            }
            fw_rules.push_str(&format!(
                "if command -v ufw >/dev/null 2>&1; then ufw allow 20000:65000/udp >/dev/null 2>&1 || true; fi\n\
                 if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port=20000-65000/udp >/dev/null 2>&1 || true; fi\n\
                 iptables -t nat -C PREROUTING -p udp --dport 20000:65000 -j REDIRECT --to-ports {p} 2>/dev/null || iptables -t nat -A PREROUTING -p udp --dport 20000:65000 -j REDIRECT --to-ports {p} >/dev/null 2>&1 || true\n\
                 iptables -C INPUT -p udp --dport 20000:65000 -j ACCEPT 2>/dev/null || iptables -I INPUT 1 -p udp --dport 20000:65000 -j ACCEPT >/dev/null 2>&1 || true\n",
                p = port
            ));
        }
        *cfg_dirty = true;
        emit_log(
            app,
            &format!(
                "В контейнере {} автоматически создан endpoint {} (порт UDP {}, подсеть {}).",
                target.id, target_tag, port, cidr
            ),
        );
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn ensure_standard_inbound_ready(
    app: &AppHandle,
    sess: &Handle<SshClientHandler>,
    target: &ResolvedContainer,
    creds: &VpsCredentials,
    proto: &str,
    cfg: &mut serde_json::Value,
    cfg_dirty: &mut bool,
    host_probe: &mut Option<(HashSet<u16>, HashSet<u8>)>,
    certs_ready: &mut bool,
    fw_rules: &mut String,
) -> Result<(), String> {
    let has_matching = cfg["inbounds"]
        .as_array()
        .map(|arr| {
            arr.iter().any(|ib| {
                let ib_type = ib["type"].as_str().unwrap_or("");
                let tr_type = ib["transport"]["type"].as_str().unwrap_or("");
                if ib_type == "shadowsocks" && ib["listen"].as_str() == Some("127.0.0.1") {
                    return false;
                }
                match proto {
                    "vless_ws" => ib_type == "vless" && tr_type == "ws",
                    "webrtc" => ib_type == "vless" && tr_type == "grpc",
                    "shadowtls" => ib_type == "shadowtls",
                    other => ib_type == other,
                }
            })
        })
        .unwrap_or(false);

    if has_matching {
        return Ok(());
    }

    if host_probe.is_none() {
        *host_probe = Some(probe_vps_used_ports_and_octets(sess, cfg).await);
    }
    let (used_ports, _) = host_probe.as_mut().unwrap();
    if !cfg["inbounds"].is_array() {
        cfg["inbounds"] = json!([]);
    }

    let sni = if creds.sni.trim().is_empty() {
        "www.bing.com".to_string()
    } else {
        creds.sni.trim().to_string()
    };

    match proto {
        "hysteria2" => {
            let port = allocate_free_port(if creds.hy2_port == 0 { 8443 } else { creds.hy2_port }, used_ports, false);
            let (cert_path, key_path) = ensure_container_tls_certs_remote(sess, target, &sni, certs_ready).await?;
            let mut hy2_in = json!({
                "type": "hysteria2",
                "tag": "hy2-in",
                "listen": "::",
                "listen_port": port,
                "users": [],
                "masquerade": format!("https://{}", sni),
                "tls": {
                    "enabled": true,
                    "server_name": sni,
                    "alpn": ["h3"],
                    "certificate_path": cert_path,
                    "key_path": key_path
                }
            });
            if creds.enable_salamander {
                hy2_in["obfs"] = json!({
                    "type": "salamander",
                    "password": Uuid::new_v4().simple().to_string()
                });
            }
            cfg["inbounds"].as_array_mut().unwrap().push(hy2_in);
            append_udp_fw_rule(fw_rules, port, None);
            *cfg_dirty = true;
            emit_log(app, &format!("В контейнере {} автоматически создан инбаунд Hysteria 2 (порт UDP {}).", target.id, port));
        }
        "tuic" => {
            let port = allocate_free_port(if creds.tuic_port == 0 { 9443 } else { creds.tuic_port }, used_ports, false);
            let (cert_path, key_path) = ensure_container_tls_certs_remote(sess, target, &sni, certs_ready).await?;
            let tuic_in = json!({
                "type": "tuic",
                "tag": "tuic-in",
                "listen": "::",
                "listen_port": port,
                "users": [],
                "congestion_control": "bbr",
                "tls": {
                    "enabled": true,
                    "server_name": sni,
                    "alpn": ["h3"],
                    "certificate_path": cert_path,
                    "key_path": key_path
                }
            });
            cfg["inbounds"].as_array_mut().unwrap().push(tuic_in);
            append_udp_fw_rule(fw_rules, port, None);
            *cfg_dirty = true;
            emit_log(app, &format!("В контейнере {} автоматически создан инбаунд TUIC v5 (порт UDP {}).", target.id, port));
        }
        "shadowsocks" => {
            let port = allocate_free_port(if creds.ss_port == 0 { 8388 } else { creds.ss_port }, used_ports, false);
            let method = if creds.ss_method.trim().is_empty() {
                "2022-blake3-aes-128-gcm".to_string()
            } else {
                creds.ss_method.trim().to_string()
            };
            let ss_password = if method.starts_with("2022-blake3-aes-128") {
                use base64::Engine;
                base64::engine::general_purpose::STANDARD.encode(Uuid::new_v4().as_bytes())
            } else if method.starts_with("2022-blake3") {
                use base64::Engine;
                let u1 = Uuid::new_v4();
                let u2 = Uuid::new_v4();
                let bytes = [u1.as_bytes().as_slice(), u2.as_bytes().as_slice()].concat();
                base64::engine::general_purpose::STANDARD.encode(&bytes)
            } else {
                Uuid::new_v4().simple().to_string()
            };
            let ss_in = json!({
                "type": "shadowsocks",
                "tag": "ss-in",
                "listen": "::",
                "listen_port": port,
                "method": method,
                "password": ss_password,
                "multiplex": { "enabled": true }
            });
            cfg["inbounds"].as_array_mut().unwrap().push(ss_in);
            append_tcp_fw_rule(fw_rules, port);
            append_udp_fw_rule(fw_rules, port, None);
            *cfg_dirty = true;
            emit_log(app, &format!("В контейнере {} автоматически создан инбаунд Shadowsocks (порт {}).", target.id, port));
        }
        "shadowtls" => {
            let ss_detour_tag = cfg["inbounds"]
                .as_array()
                .and_then(|arr| arr.iter().find(|i| i["type"].as_str() == Some("shadowsocks")))
                .and_then(|i| i["tag"].as_str())
                .map(|s| s.to_string());
            let detour_tag = if let Some(t) = ss_detour_tag {
                t
            } else {
                let ss_port = allocate_free_port(if creds.ss_port == 0 { 8388 } else { creds.ss_port }, used_ports, false);
                let method = if creds.ss_method.trim().is_empty() {
                    "2022-blake3-aes-128-gcm".to_string()
                } else {
                    creds.ss_method.trim().to_string()
                };
                let ss_password = if method.starts_with("2022-blake3-aes-128") {
                    use base64::Engine;
                    base64::engine::general_purpose::STANDARD.encode(Uuid::new_v4().as_bytes())
                } else if method.starts_with("2022-blake3") {
                    use base64::Engine;
                    let u1 = Uuid::new_v4();
                    let u2 = Uuid::new_v4();
                    let bytes = [u1.as_bytes().as_slice(), u2.as_bytes().as_slice()].concat();
                    base64::engine::general_purpose::STANDARD.encode(&bytes)
                } else {
                    Uuid::new_v4().simple().to_string()
                };
                cfg["inbounds"].as_array_mut().unwrap().push(json!({
                    "type": "shadowsocks",
                    "tag": "ss-in",
                    "listen": "127.0.0.1",
                    "listen_port": ss_port,
                    "method": method,
                    "password": ss_password,
                    "multiplex": { "enabled": true }
                }));
                "ss-in".to_string()
            };
            let st_port = allocate_free_port(if creds.shadowtls_port == 0 { 8443 } else { creds.shadowtls_port }, used_ports, false);
            let st_sni = if creds.shadowtls_sni.trim().is_empty() {
                "www.microsoft.com".to_string()
            } else {
                creds.shadowtls_sni.trim().to_string()
            };
            cfg["inbounds"].as_array_mut().unwrap().push(json!({
                "type": "shadowtls",
                "tag": "shadowtls-in",
                "listen": "::",
                "listen_port": st_port,
                "version": 3,
                "users": [],
                "handshake": {
                    "server": st_sni,
                    "server_port": 443
                },
                "detour": detour_tag
            }));
            append_tcp_fw_rule(fw_rules, st_port);
            *cfg_dirty = true;
            emit_log(app, &format!("В контейнере {} автоматически создан инбаунд ShadowTLS v3 (порт TCP {}).", target.id, st_port));
        }
        "vless_ws" => {
            let port = allocate_free_port(if creds.vless_ws_port == 0 { 8080 } else { creds.vless_ws_port }, used_ports, false);
            let (cert_path, key_path) = ensure_container_tls_certs_remote(sess, target, &sni, certs_ready).await?;
            cfg["inbounds"].as_array_mut().unwrap().push(json!({
                "type": "vless",
                "tag": "vless-ws-in",
                "listen": "::",
                "listen_port": port,
                "users": [],
                "transport": {
                    "type": "ws",
                    "path": "/neuroveil-ws"
                },
                "tls": {
                    "enabled": true,
                    "server_name": sni,
                    "alpn": ["http/1.1"],
                    "certificate_path": cert_path,
                    "key_path": key_path
                }
            }));
            append_tcp_fw_rule(fw_rules, port);
            *cfg_dirty = true;
            emit_log(app, &format!("В контейнере {} автоматически создан инбаунд VLESS WS (порт TCP {}).", target.id, port));
        }
        "webrtc" => {
            let port = allocate_free_port(if creds.webrtc_port == 0 { 2053 } else { creds.webrtc_port }, used_ports, false);
            let (cert_path, key_path) = ensure_container_tls_certs_remote(sess, target, &sni, certs_ready).await?;
            cfg["inbounds"].as_array_mut().unwrap().push(json!({
                "type": "vless",
                "tag": "webrtc-in",
                "listen": "::",
                "listen_port": port,
                "users": [],
                "transport": {
                    "type": "grpc",
                    "service_name": "neuroveil-webrtc"
                },
                "tls": {
                    "enabled": true,
                    "server_name": sni,
                    "alpn": ["h2"],
                    "certificate_path": cert_path,
                    "key_path": key_path
                }
            }));
            append_tcp_fw_rule(fw_rules, port);
            *cfg_dirty = true;
            emit_log(app, &format!("В контейнере {} автоматически создан инбаунд WebRTC (порт TCP {}).", target.id, port));
        }
        _ => {}
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn ensure_enigma_ready(
    app: &AppHandle,
    sess: &Handle<SshClientHandler>,
    target: &ResolvedContainer,
    creds: &VpsCredentials,
    cfg: &mut serde_json::Value,
    enigma_json_opt: &mut Option<serde_json::Value>,
    enigma_loaded: &mut bool,
    enigma_dirty: &mut bool,
    enigma_need_daemon: &mut bool,
    cfg_dirty: &mut bool,
    host_probe: &mut Option<(HashSet<u16>, HashSet<u8>)>,
    fw_rules: &mut String,
) -> Result<(), String> {
    let file_path = format!("{}/enigma.json", target.cdir);
    if !*enigma_loaded {
        let (_, raw) = run_remote_cmd(sess, &format!("cat \"{}\" 2>/dev/null || true", file_path)).await?;
        *enigma_json_opt = serde_json::from_str(&raw).ok();
        *enigma_loaded = true;
    }

    let ep_idx = find_wg_endpoint_idx(cfg, WgVariant::WireGuard, "enigma-in", 0);
    let json_valid = enigma_json_opt
        .as_ref()
        .map(|j| {
            !j["server_public_key"].as_str().unwrap_or("").trim().is_empty()
                && !j["keybook_b64"].as_str().unwrap_or("").trim().is_empty()
                && j["external_port"].as_u64().unwrap_or(0) > 0
                && j["wg_port"].as_u64().unwrap_or(0) > 0
        })
        .unwrap_or(false);

    if json_valid && ep_idx.is_some() {
        return Ok(());
    }

    if host_probe.is_none() {
        *host_probe = Some(probe_vps_used_ports_and_octets(sess, cfg).await);
    }
    let (used_ports, used_octets) = host_probe.as_mut().unwrap();

    let (ep_existing_wg_port, ep_existing_octet) = if let Some(idx) = ep_idx {
        let ep = &cfg["endpoints"][idx];
        let p = ep["listen_port"].as_u64().unwrap_or(0) as u16;
        let oct = ep["address"]
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|v| v.as_str())
            .and_then(|s| s.strip_prefix("10.8."))
            .and_then(|rest| rest.split('.').next())
            .and_then(|o| o.parse::<u8>().ok());
        (if p > 0 { Some(p) } else { None }, oct)
    } else {
        (None, None)
    };

    let subnet_octet = ep_existing_octet.unwrap_or_else(|| allocate_free_subnet_octet(used_octets));
    let wg_port = if let Some(p) = ep_existing_wg_port {
        used_ports.insert(p);
        p
    } else if let Some(jp) = enigma_json_opt
        .as_ref()
        .and_then(|j| j["wg_port"].as_u64())
        .map(|v| v as u16)
        .filter(|&p| p >= 1024 && !used_ports.contains(&p))
    {
        used_ports.insert(jp);
        jp
    } else {
        allocate_free_port(random_u32_in_range(40000, 58000) as u16, used_ports, true)
    };

    let ext_port = if let Some(jp) = enigma_json_opt
        .as_ref()
        .and_then(|j| j["external_port"].as_u64())
        .map(|v| v as u16)
        .filter(|&p| p >= 1024 && !used_ports.contains(&p))
    {
        used_ports.insert(jp);
        jp
    } else {
        let pref = if creds.enigma_port == 0 || creds.enigma_port == 51820 || creds.enigma_port == 51821 {
            random_u32_in_range(20000, 55000) as u16
        } else {
            creds.enigma_port
        };
        allocate_free_port(pref, used_ports, true)
    };

    if !json_valid {
        let (s_priv, s_pub) = generate_wg_keypair_remote(sess).await?;
        let psk = generate_random_base64_32();
        let kb_b64 = crate::enigma::EnigmaKeybook::generate()?.to_base64();
        let has_hy2 = cfg["inbounds"]
            .as_array()
            .map(|a| a.iter().any(|ib| ib["type"].as_str() == Some("hysteria2")))
            .unwrap_or(false);
        let has_awg = cfg["endpoints"]
            .as_array()
            .map(|a| a.iter().any(|ep| ep["tag"].as_str() == Some("awg-in")))
            .unwrap_or(false);
        let hop_ports = if target.enable_port_hopping && !has_hy2 && !has_awg {
            "20000:65000"
        } else {
            ""
        };
        *enigma_json_opt = Some(json!({
            "server_private_key": s_priv,
            "server_public_key": s_pub,
            "client_private_key": "",
            "client_public_key": "",
            "preshared_key": psk,
            "external_port": ext_port,
            "wg_port": wg_port,
            "keybook_b64": kb_b64,
            "mimic": "auto",
            "hop_ports": hop_ports,
            "devices": []
        }));
        *enigma_dirty = true;
        *enigma_need_daemon = true;
    }

    let ej = enigma_json_opt.as_ref().unwrap();
    let server_priv = ej["server_private_key"].as_str().unwrap_or("").to_string();
    let enigma_owns_hop = !ej["hop_ports"].as_str().unwrap_or("").trim().is_empty();
    let server_ip = format!("10.8.{}.1/24", subnet_octet);
    let cidr = format!("10.8.{}.0/24", subnet_octet);

    if ep_idx.is_none() {
        let ep_json = json!({
            "type": "wireguard",
            "tag": "enigma-in",
            "listen_port": wg_port,
            "address": [server_ip],
            "private_key": server_priv,
            "mtu": 1280,
            "peers": []
        });
        if !cfg["endpoints"].is_array() {
            cfg["endpoints"] = json!([]);
        }
        if let Some(endpoints) = cfg["endpoints"].as_array_mut() {
            endpoints.push(ep_json);
        }
        ensure_route_direct_for_wg(cfg, "enigma-in", &cidr);
        fw_rules.push_str(&format!(
            "if command -v ufw >/dev/null 2>&1; then ufw allow {ext_p}/udp >/dev/null 2>&1 || true; ufw default allow routed >/dev/null 2>&1 || true; fi\n\
             if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={ext_p}/udp >/dev/null 2>&1 || true; firewall-cmd --permanent --add-masquerade >/dev/null 2>&1 || true; fi\n\
             iptables -C INPUT -p udp --dport {ext_p} -j ACCEPT 2>/dev/null || iptables -I INPUT 1 -p udp --dport {ext_p} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C OUTPUT -p udp --sport {ext_p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT 1 -p udp --sport {ext_p} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C INPUT -p udp ! -i lo --dport {wg_p} -j DROP 2>/dev/null || iptables -I INPUT 1 -p udp ! -i lo --dport {wg_p} -j DROP >/dev/null 2>&1 || true\n\
             iptables -C FORWARD -s {cidr} -j ACCEPT 2>/dev/null || iptables -I FORWARD -s {cidr} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C FORWARD -d {cidr} -j ACCEPT 2>/dev/null || iptables -I FORWARD -d {cidr} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -t nat -C POSTROUTING -s {cidr} -j MASQUERADE 2>/dev/null || iptables -t nat -A POSTROUTING -s {cidr} -j MASQUERADE >/dev/null 2>&1 || true\n\
             iptables -t nat -C PREROUTING -p udp --dport {ext_p} -j RETURN 2>/dev/null || iptables -t nat -I PREROUTING 1 -p udp --dport {ext_p} -j RETURN >/dev/null 2>&1 || true\n",
            ext_p = ext_port,
            wg_p = wg_port,
            cidr = cidr
        ));
        if enigma_owns_hop {
            for udp_p in collect_cfg_udp_ports(cfg) {
                fw_rules.push_str(&format!(
                    "iptables -t nat -C PREROUTING -p udp --dport {p} -j RETURN 2>/dev/null || iptables -t nat -I PREROUTING 1 -p udp --dport {p} -j RETURN >/dev/null 2>&1 || true\n",
                    p = udp_p
                ));
            }
            fw_rules.push_str(&format!(
                "if command -v ufw >/dev/null 2>&1; then ufw allow 20000:65000/udp >/dev/null 2>&1 || true; fi\n\
                 if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port=20000-65000/udp >/dev/null 2>&1 || true; fi\n\
                 iptables -C INPUT -p udp --dport 20000:65000 -j ACCEPT 2>/dev/null || iptables -I INPUT 1 -p udp --dport 20000:65000 -j ACCEPT >/dev/null 2>&1 || true\n\
                 iptables -t nat -C PREROUTING -p udp --dport 20000:65000 -j REDIRECT --to-ports {ext_p} 2>/dev/null || iptables -t nat -A PREROUTING -p udp --dport 20000:65000 -j REDIRECT --to-ports {ext_p} >/dev/null 2>&1 || true\n",
                ext_p = ext_port
            ));
        }
        *cfg_dirty = true;
        *enigma_need_daemon = true;
    }

    if *enigma_need_daemon {
        let (has_bin, _) = run_remote_cmd(sess, "test -x /usr/local/bin/neuroveil-enigma-srv").await?;
        if has_bin != 0 {
            emit_log(app, "Компиляция шлюза Enigma v1 на VPS (C99)...");
            let (eb_code, eb_out) = run_remote_cmd(sess, &build_enigma_binary_install_cmd()).await?;
            if eb_code != 0 || !eb_out.contains("ENIGMA_BIN_OK") {
                return Err(format!("Ошибка сборки шлюза Enigma v1 на VPS: {}", eb_out));
            }
        }
        emit_log(
            app,
            &format!(
                "В контейнере {} инициализирована Enigma v1 (UDP {} -> loopback {}).",
                target.id, ext_port, wg_port
            ),
        );
    }

    Ok(())
}

fn extract_wg_ipv6_prefix(wg_ep: &serde_json::Value) -> Option<String> {
    wg_ep["address"].as_array()?.iter().find_map(|v| {
        let s = v.as_str()?;
        let ip_part = s.split('/').next()?;
        if ip_part.contains(':') {
            let idx = ip_part.rfind("::")?;
            Some(ip_part[..idx + 2].to_string())
        } else {
            None
        }
    })
}

#[allow(clippy::too_many_arguments)]
async fn ensure_hydra_ready(
    app: &AppHandle,
    sess: &Handle<SshClientHandler>,
    target: &ResolvedContainer,
    creds: &VpsCredentials,
    cfg: &mut serde_json::Value,
    hydra_json_opt: &mut Option<serde_json::Value>,
    hydra_loaded: &mut bool,
    hydra_dirty: &mut bool,
    hydra_need_daemon: &mut bool,
    cfg_dirty: &mut bool,
    host_probe: &mut Option<(HashSet<u16>, HashSet<u8>)>,
    certs_ready: &mut bool,
    fw_rules: &mut String,
) -> Result<(), String> {
    let file_path = format!("{}/hydra.json", target.cdir);
    if !*hydra_loaded {
        let (_, raw) = run_remote_cmd(sess, &format!("cat \"{}\" 2>/dev/null || true", file_path)).await?;
        *hydra_json_opt = serde_json::from_str(&raw).ok();
        *hydra_loaded = true;
    }

    let ep_idx = find_wg_endpoint_idx(cfg, WgVariant::WireGuard, "hydra-in", 0);
    let json_valid = hydra_json_opt
        .as_ref()
        .map(|j| {
            !j["server_public_key"].as_str().unwrap_or("").trim().is_empty()
                && !j["keybook_b64"].as_str().unwrap_or("").trim().is_empty()
                && j["external_port"].as_u64().unwrap_or(0) > 0
                && j["wg_port"].as_u64().unwrap_or(0) > 0
        })
        .unwrap_or(false);

    if json_valid && ep_idx.is_some() {
        return Ok(());
    }

    if host_probe.is_none() {
        *host_probe = Some(probe_vps_used_ports_and_octets(sess, cfg).await);
    }
    let (used_ports, used_octets) = host_probe.as_mut().unwrap();

    let (ep_existing_wg_port, ep_existing_octet) = if let Some(idx) = ep_idx {
        let ep = &cfg["endpoints"][idx];
        let p = ep["listen_port"].as_u64().unwrap_or(0) as u16;
        let oct = ep["address"]
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|v| v.as_str())
            .and_then(|s| s.strip_prefix("10.8."))
            .and_then(|rest| rest.split('.').next())
            .and_then(|o| o.parse::<u8>().ok());
        (if p > 0 { Some(p) } else { None }, oct)
    } else {
        (None, None)
    };

    let subnet_octet = ep_existing_octet.unwrap_or_else(|| allocate_free_subnet_octet(used_octets));
    let wg_port = if let Some(p) = ep_existing_wg_port {
        used_ports.insert(p);
        p
    } else if let Some(jp) = hydra_json_opt
        .as_ref()
        .and_then(|j| j["wg_port"].as_u64())
        .map(|v| v as u16)
        .filter(|&p| p >= 1024 && !used_ports.contains(&p))
    {
        used_ports.insert(jp);
        jp
    } else {
        allocate_free_port(random_u32_in_range(40000, 58000) as u16, used_ports, true)
    };

    let ext_port = if let Some(jp) = hydra_json_opt
        .as_ref()
        .and_then(|j| j["external_port"].as_u64())
        .map(|v| v as u16)
        .filter(|&p| p >= 1024 && !used_ports.contains(&p))
    {
        used_ports.insert(jp);
        jp
    } else {
        let pref = if creds.hydra_port == 0 { 2053 } else { creds.hydra_port };
        allocate_free_port(pref, used_ports, false)
    };

    let h_sni = if !creds.hydra_sni.trim().is_empty() {
        creds.hydra_sni.trim().to_string()
    } else if !creds.sni.trim().is_empty() {
        creds.sni.trim().to_string()
    } else {
        "www.microsoft.com".to_string()
    };
    let h_relay = creds
        .hydra_relay_url
        .as_deref()
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    let _ = ensure_container_tls_certs_remote(sess, target, &h_sni, certs_ready).await?;

    if !json_valid {
        let (s_priv, s_pub) = generate_wg_keypair_remote(sess).await?;
        let psk = generate_random_base64_32();
        let kb_b64 = crate::enigma::EnigmaKeybook::generate()?.to_base64();
        *hydra_json_opt = Some(json!({
            "server_private_key": s_priv,
            "server_public_key": s_pub,
            "client_private_key": "",
            "client_public_key": "",
            "preshared_key": psk,
            "external_port": ext_port,
            "wg_port": wg_port,
            "sni": h_sni,
            "relay_url": h_relay,
            "keybook_b64": kb_b64,
            "devices": []
        }));
        *hydra_dirty = true;
        *hydra_need_daemon = true;
    }

    let hj = hydra_json_opt.as_ref().unwrap();
    let server_priv = hj["server_private_key"].as_str().unwrap_or("").to_string();
    let server_ip = format!("10.8.{}.1/24", subnet_octet);
    let cidr = format!("10.8.{}.0/24", subnet_octet);
    let server_ip6 = format!("fd00:10:8:{}::1/64", subnet_octet);
    let cidr6 = format!("fd00:10:8:{}::/64", subnet_octet);

    if ep_idx.is_none() {
        let mut addrs = vec![server_ip];
        if creds.enable_ipv6_tunnel {
            addrs.push(server_ip6);
        }
        let ep_json = json!({
            "type": "wireguard",
            "tag": "hydra-in",
            "listen_port": wg_port,
            "address": addrs,
            "private_key": server_priv,
            "mtu": 1280,
            "peers": []
        });
        if !cfg["endpoints"].is_array() {
            cfg["endpoints"] = json!([]);
        }
        if let Some(endpoints) = cfg["endpoints"].as_array_mut() {
            endpoints.push(ep_json);
        }
        ensure_route_direct_for_wg(cfg, "hydra-in", &cidr);
        if creds.enable_ipv6_tunnel {
            ensure_route_direct_for_wg(cfg, "hydra-in", &cidr6);
        }
        append_tcp_fw_rule(fw_rules, ext_port);
        fw_rules.push_str(&format!(
            "if command -v ufw >/dev/null 2>&1; then ufw default allow routed >/dev/null 2>&1 || true; fi\n\
             if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-masquerade >/dev/null 2>&1 || true; fi\n\
             iptables -C INPUT -p udp ! -i lo --dport {wg_p} -j DROP 2>/dev/null || iptables -I INPUT 1 -p udp ! -i lo --dport {wg_p} -j DROP >/dev/null 2>&1 || true\n\
             ip6tables -C INPUT -p udp ! -i lo --dport {wg_p} -j DROP 2>/dev/null || ip6tables -I INPUT 1 -p udp ! -i lo --dport {wg_p} -j DROP >/dev/null 2>&1 || true\n\
             iptables -C FORWARD -s {cidr} -j ACCEPT 2>/dev/null || iptables -I FORWARD -s {cidr} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -C FORWARD -d {cidr} -j ACCEPT 2>/dev/null || iptables -I FORWARD -d {cidr} -j ACCEPT >/dev/null 2>&1 || true\n\
             iptables -t nat -C POSTROUTING -s {cidr} -j MASQUERADE 2>/dev/null || iptables -t nat -A POSTROUTING -s {cidr} -j MASQUERADE >/dev/null 2>&1 || true\n",
            wg_p = wg_port,
            cidr = cidr
        ));
        if creds.enable_ipv6_tunnel {
            fw_rules.push_str(&format!(
                "ip6tables -C FORWARD -s {c6} -j ACCEPT 2>/dev/null || ip6tables -I FORWARD -s {c6} -j ACCEPT >/dev/null 2>&1 || true\n\
                 ip6tables -C FORWARD -d {c6} -j ACCEPT 2>/dev/null || ip6tables -I FORWARD -d {c6} -j ACCEPT >/dev/null 2>&1 || true\n\
                 ip6tables -t nat -C POSTROUTING -s {c6} -j MASQUERADE 2>/dev/null || ip6tables -t nat -A POSTROUTING -s {c6} -j MASQUERADE >/dev/null 2>&1 || true\n",
                c6 = cidr6
            ));
        }
        *cfg_dirty = true;
        *hydra_need_daemon = true;
    }

    if *hydra_need_daemon {
        let (has_bin, _) = run_remote_cmd(sess, "test -x /usr/local/bin/neuroveil-hydra-srv && grep -q 'HYDRA_KA_MAX_BYTES' /usr/local/src/neuroveil-hydra-srv.c 2>/dev/null").await?;
        if has_bin != 0 {
            emit_log(app, "Компиляция шлюза Enigma v2 Hydra на VPS (C99 + OpenSSL TLS 1.3)...");
            let (hb_code, hb_out) = run_remote_cmd(sess, &build_hydra_binary_install_cmd()).await?;
            if hb_code != 0 || !hb_out.contains("HYDRA_BIN_OK") {
                return Err(format!("Ошибка сборки шлюза Enigma v2 Hydra на VPS: {}", hb_out));
            }
        }
        emit_log(
            app,
            &format!(
                "В контейнере {} инициализирована Enigma v2 Hydra (TLS 1.3 TCP {} -> loopback {}).",
                target.id, ext_port, wg_port
            ),
        );
    }

    Ok(())
}

pub async fn create_vps_device_keys(
    app: &AppHandle,
    creds: &VpsCredentials,
    device_name: &str,
    protocols: &[String],
    container_id: Option<&str>,
) -> Result<CreateDeviceKeysResult, String> {
    let clean_name = device_name.trim().to_string();
    if clean_name.is_empty() {
        return Err("Введите название устройства или клиента".to_string());
    }

    let mut unique_protos: Vec<String> = Vec::new();
    for p in protocols {
        let norm = p.trim().to_lowercase();
        if norm == "enigma" {
            return Err("Протокол Enigma v1 удалён из клиента. Используйте Veil, Obscure или Enigma v2 Hydra.".to_string());
        }
        if !norm.is_empty() && !unique_protos.contains(&norm) {
            unique_protos.push(norm);
        }
    }
    if unique_protos.is_empty() {
        return Err("Выберите хотя бы один протокол для выпуска ключа".to_string());
    }

    emit_log(
        app,
        &format!(
            "Создание ключей на сервере {} для устройства «{}» ({})...",
            creds.host,
            clean_name,
            unique_protos.join(", ").to_uppercase()
        ),
    );
    let sess = connect_ssh(app, creds).await?;
    let (_, detected_v6) = detect_vps_public_ips(&sess).await;

    let target = resolve_container_target(&sess, container_id, None).await?;
    let (code, raw_cfg) = run_remote_cmd(&sess, &format!("cat \"{}/config.json\"", target.cdir)).await?;
    if code != 0 || raw_cfg.trim().is_empty() {
        let _ = sess
            .disconnect(russh::Disconnect::ByApplication, "err", "en")
            .await;
        return Err(format!(
            "В контейнере {} не найден config.json.",
            target.id
        ));
    }

    let mut cfg: serde_json::Value = serde_json::from_str(&raw_cfg)
        .map_err(|e| format!("Ошибка чтения серверного config.json: {}", e))?;

    let needs_singbox_binary = unique_protos.iter().any(|p| !is_veil_family_protocol(p));
    if needs_singbox_binary {
        let (sb_check_code, _) = run_remote_cmd(&sess, "test -x /usr/local/bin/sing-box").await?;
        if sb_check_code != 0 {
            emit_log(app, "На сервере не найден /usr/local/bin/sing-box — выполняется автоматическая установка sing-box-lx...");
            let (_, arch_raw) = run_remote_cmd(&sess, "uname -m").await?;
            let sb_arch = if arch_raw.trim().contains("aarch64") || arch_raw.trim().contains("arm64") {
                "arm64"
            } else {
                "amd64"
            };
            let install_sb_cmd = format!(
                r#"
set -e
mkdir -p /tmp/sb-install
SB_TAG=$(curl -fsSL https://api.github.com/repos/Leadaxe/sing-box-lx/releases/latest | grep '"tag_name":' | head -n 1 | sed -E 's/.*"([^"]+)".*/\1/')
if [ -z "$SB_TAG" ]; then SB_TAG="v1.14.4-lx.32"; fi
SB_VER="${{SB_TAG#v}}"
URL="https://github.com/Leadaxe/sing-box-lx/releases/download/${{SB_TAG}}/sing-box-${{SB_VER}}-linux-{arch}.tar.gz"
if ! curl -fsSL "$URL" -o /tmp/sb-install/sb.tar.gz; then
    SB_VER_UP=$(curl -fsSL https://api.github.com/repos/SagerNet/sing-box/releases/latest | grep '"tag_name":' | sed -E 's/.*"v([^"]+)".*/\1/')
    if [ -z "$SB_VER_UP" ]; then SB_VER_UP="1.14.4"; fi
    URL="https://github.com/SagerNet/sing-box/releases/download/v${{SB_VER_UP}}/sing-box-${{SB_VER_UP}}-linux-{arch}.tar.gz"
    curl -fsSL "$URL" -o /tmp/sb-install/sb.tar.gz
fi
tar -xzf /tmp/sb-install/sb.tar.gz -C /tmp/sb-install
mv -f /tmp/sb-install/sing-box-*/sing-box /usr/local/bin/sing-box.tmp
chmod +x /usr/local/bin/sing-box.tmp
mv -f /usr/local/bin/sing-box.tmp /usr/local/bin/sing-box
rm -rf /tmp/sb-install
"#,
                arch = sb_arch
            );
            let (inst_code, inst_out) = run_remote_cmd(&sess, &install_sb_cmd).await?;
            if inst_code != 0 {
                let _ = sess
                    .disconnect(russh::Disconnect::ByApplication, "err", "en")
                    .await;
                return Err(format!("Ошибка установки sing-box на сервере: {}", inst_out));
            }
        }
    }

    let connect_host = resolve_connect_host(creds, detected_v6.as_deref());
    let awg_file = format!("{}/awg.json", target.cdir);
    let awg2_file = format!("{}/awg2.json", target.cdir);
    let wg_file = format!("{}/wg.json", target.cdir);
    let enigma_file = format!("{}/enigma.json", target.cdir);
    let hydra_file = format!("{}/hydra.json", target.cdir);
    let veil_file = format!("{}/veil.json", target.cdir);
    let obscure_file = format!("{}/obscure.json", target.cdir);
    let reality_file = format!("{}/reality.json", target.cdir);

    let mut awg_json_opt: Option<serde_json::Value> = None;
    let mut awg_loaded = false;
    let mut awg2_json_opt: Option<serde_json::Value> = None;
    let mut awg2_loaded = false;
    let mut wg_json_opt: Option<serde_json::Value> = None;
    let mut wg_loaded = false;
    let mut enigma_json_opt: Option<serde_json::Value> = None;
    let mut enigma_loaded = false;
    let mut hydra_json_opt: Option<serde_json::Value> = None;
    let mut hydra_loaded = false;
    let mut veil_json_opt: Option<serde_json::Value> = None;
    let mut veil_loaded = false;
    let mut obscure_json_opt: Option<serde_json::Value> = None;
    let mut obscure_loaded = false;
    let mut reality_json_opt: Option<serde_json::Value> = None;
    let mut reality_loaded = false;

    let mut cfg_dirty = false;
    let mut awg_dirty = false;
    let mut awg2_dirty = false;
    let mut wg_dirty = false;
    let mut enigma_dirty = false;
    let mut enigma_need_daemon = false;
    let mut hydra_dirty = false;
    let mut hydra_need_daemon = false;
    let mut veil_dirty = false;
    let mut obscure_dirty = false;
    let mut veil_binary_ready = false;
    let mut veil_meta_added_port: Option<u16> = None;
    let mut obscure_meta_added_port: Option<u16> = None;
    let mut reality_dirty = false;
    let mut host_probe: Option<(HashSet<u16>, HashSet<u8>)> = None;
    let mut certs_ready = false;
    let mut extra_fw_rules = String::new();

    let mut created_profiles: Vec<VpnProfile> = Vec::new();
    let mut skipped_reasons: Vec<String> = Vec::new();

    for proto in &unique_protos {
        if is_veil_protocol(proto) || is_obscure_protocol(proto) {
            let is_obscure = is_obscure_protocol(proto);
            let vo_file = if is_obscure { &obscure_file } else { &veil_file };
            let loaded_flag = if is_obscure { &mut obscure_loaded } else { &mut veil_loaded };
            let json_slot = if is_obscure { &mut obscure_json_opt } else { &mut veil_json_opt };

            if !*loaded_flag {
                *loaded_flag = true;
                let (_, raw_vo) = run_remote_cmd(&sess, &format!("cat \"{}\" 2>/dev/null || true", vo_file))
                    .await
                    .unwrap_or((1, String::new()));
                if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&raw_vo) {
                    if !parsed["secret"].as_str().unwrap_or("").trim().is_empty()
                        && parsed["port"].as_u64().unwrap_or(0) > 0
                    {
                        *json_slot = Some(parsed);
                    }
                }
            }

            if json_slot.is_none() {
                if !veil_binary_ready {
                    emit_log(
                        app,
                        "Установка серверного ядра NeuroVeil Veil / Obscure (neuroveil-veil-srv)...",
                    );
                    let (q_code, q_out) =
                        run_remote_cmd(&sess, build_veil_server_quick_install_cmd()).await?;
                    let mut ready = q_code == 0 && q_out.contains("VEIL_SRV_READY");
                    let mut last_out = q_out;
                    if !ready {
                        emit_log(
                            app,
                            "Готовый бинарник недоступен — сборка neuroveil-veil-srv из исходников...",
                        );
                        let (b_code, b_out) =
                            run_remote_cmd(&sess, &build_veil_server_source_build_cmd()).await?;
                        ready = b_code == 0 && b_out.contains("VEIL_SRV_READY");
                        last_out = b_out;
                    }
                    if !ready {
                        skipped_reasons.push(format!(
                            "Не удалось установить neuroveil-veil-srv для {}: {}",
                            proto.to_uppercase(),
                            last_out
                        ));
                        continue;
                    }
                    veil_binary_ready = true;
                }

                if host_probe.is_none() {
                    host_probe = Some(probe_vps_used_ports_and_octets(&sess, &cfg).await);
                }
                let (used_ports, _) = host_probe.as_mut().unwrap();
                let preferred_port = if is_obscure {
                    if creds.obscure_port == 0 { 2087 } else { creds.obscure_port }
                } else if creds.veil_port == 0 {
                    2083
                } else {
                    creds.veil_port
                };
                let chosen_port = allocate_free_port(preferred_port, used_ports, false);
                let new_secret = match crate::veil_core::generate_veil_secret() {
                    Ok(s) => s,
                    Err(e) => {
                        skipped_reasons.push(format!("Ошибка генерации секрета {}: {}", proto, e));
                        continue;
                    }
                };
                let sni_eff = if is_obscure {
                    if creds.obscure_sni.trim().is_empty() {
                        "www.cloudflare.com".to_string()
                    } else {
                        creds.obscure_sni.trim().to_string()
                    }
                } else if creds.veil_sni.trim().is_empty() {
                    "www.cloudflare.com".to_string()
                } else {
                    creds.veil_sni.trim().to_string()
                };
                let (_, bru_out) = run_remote_cmd(
                    &sess,
                    "if [ -f /opt/neuroveil/block_ru.enabled ]; then echo 1; else echo 0; fi",
                )
                .await
                .unwrap_or((1, "0".to_string()));
                let block_ru_eff = creds.block_ru_on_vps || bru_out.trim() == "1";

                let svc_prefix = if is_obscure { "obscure" } else { "veil" };
                emit_log(
                    app,
                    &format!(
                        "Авто-развертывание {} в контейнере {} на порту {}...",
                        if is_obscure { "Obscure Stealth" } else { "Veil Hybrid" },
                        target.id,
                        chosen_port
                    ),
                );
                let start_cmd = build_veil_service_start_cmd(
                    svc_prefix,
                    &target.id,
                    &target.cdir,
                    chosen_port,
                    &new_secret,
                    &sni_eff,
                    svc_prefix,
                    block_ru_eff,
                );
                let (sc, so) = run_remote_cmd(&sess, &start_cmd).await?;
                if sc != 0 || !so.contains("VEIL_SVC_ACTIVE") {
                    skipped_reasons.push(format!(
                        "Не удалось запустить сервис {} в {}: {}",
                        svc_prefix, target.id, so
                    ));
                    continue;
                }
                let cert_fp = so
                    .split_whitespace()
                    .find_map(|tok| tok.strip_prefix("FP="))
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());

                if is_obscure {
                    extra_fw_rules.push_str(&format!(
                        "if command -v ufw >/dev/null 2>&1; then ufw allow {p}/tcp >/dev/null 2>&1 || true; fi\n\
                         if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={p}/tcp >/dev/null 2>&1 || true; fi\n\
                         iptables -C INPUT -p tcp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT -p tcp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
                         iptables -C OUTPUT -p tcp --sport {p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT -p tcp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n",
                        p = chosen_port
                    ));
                    let obs_mode = if creds.obscure_mode.trim().eq_ignore_ascii_case("split") {
                        "split".to_string()
                    } else {
                        "h2".to_string()
                    };
                    *json_slot = Some(json!({
                        "port": chosen_port,
                        "secret": new_secret,
                        "sni": sni_eff,
                        "cert_sha256": cert_fp,
                        "mode": obs_mode,
                        "relay_url": creds.obscure_relay_url.clone().filter(|s| !s.trim().is_empty()),
                        "padding": true,
                        "pool_size": 3,
                        "chunk_kb": 10,
                        "clients": []
                    }));
                    obscure_meta_added_port = Some(chosen_port);
                } else {
                    extra_fw_rules.push_str(&format!(
                        "if command -v ufw >/dev/null 2>&1; then ufw allow {p}/udp >/dev/null 2>&1 || true; ufw allow {p}/tcp >/dev/null 2>&1 || true; fi\n\
                         if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={p}/udp >/dev/null 2>&1 || true; firewall-cmd --permanent --add-port={p}/tcp >/dev/null 2>&1 || true; fi\n\
                         iptables -C INPUT -p udp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT -p udp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
                         iptables -C INPUT -p tcp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT -p tcp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
                         iptables -C OUTPUT -p udp --sport {p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT -p udp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
                         iptables -C OUTPUT -p tcp --sport {p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT -p tcp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n",
                        p = chosen_port
                    ));
                    *json_slot = Some(json!({
                        "port": chosen_port,
                        "secret": new_secret,
                        "sni": sni_eff,
                        "cert_sha256": cert_fp,
                        "padding": true,
                        "auto_fallback": true,
                        "clients": []
                    }));
                    veil_meta_added_port = Some(chosen_port);
                }
            }

            let Some(vo_json) = json_slot.as_mut() else {
                continue;
            };
            // Preserve existing initial deploy key when migrating a legacy veil.json/obscure.json without clients[]
            if vo_json.get("clients").and_then(|v| v.as_array()).is_none() {
                vo_json["clients"] = json!([
                    {
                        "id": "default",
                        "name": "Основной",
                        "created_at": ""
                    }
                ]);
            }
            let client_id = Uuid::new_v4().to_string();
            let now_str = chrono::Local::now().format("%d.%m.%Y %H:%M").to_string();
            if let Some(clients) = vo_json["clients"].as_array_mut() {
                clients.push(json!({
                    "id": client_id,
                    "name": clean_name,
                    "created_at": now_str
                }));
            }
            if is_obscure {
                obscure_dirty = true;
            } else {
                veil_dirty = true;
            }

            let port = vo_json["port"].as_u64().unwrap_or(if is_obscure { 2087 } else { 2083 }) as u16;
            let secret = vo_json["secret"].as_str().unwrap_or("").trim().to_string();
            let sni = vo_json["sni"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("www.cloudflare.com")
                .trim()
                .to_string();
            let fp = vo_json["cert_sha256"]
                .as_str()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let padding = vo_json.get("padding").and_then(|v| v.as_bool()).unwrap_or(true);

            let mut prof = if is_obscure {
                let obs_mode = vo_json["mode"].as_str().unwrap_or("h2").trim().to_string();
                let obs_relay = vo_json["relay_url"]
                    .as_str()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                VpnProfile {
                    id: Uuid::new_v4().to_string(),
                    name: format!("{} (Obscure Stealth)", clean_name),
                    protocol: "obscure".to_string(),
                    server: connect_host.clone(),
                    port,
                    sni,
                    password: secret.clone(),
                    veil_secret: Some(secret),
                    veil_cert_sha256: fp,
                    veil_padding: Some(padding),
                    obscure_mode: Some(obs_mode),
                    obscure_relay_url: obs_relay,
                    obscure_chunk_kb: Some(vo_json.get("chunk_kb").and_then(|v| v.as_u64()).unwrap_or(10) as u16),
                    obscure_pool_size: Some(vo_json.get("pool_size").and_then(|v| v.as_u64()).unwrap_or(3) as u16),
                    up_mbps: 100,
                    down_mbps: 100,
                    pinned_on_pc: Some(false),
                    container_id: Some(target.id.clone()),
                    ..Default::default()
                }
            } else {
                VpnProfile {
                    id: Uuid::new_v4().to_string(),
                    name: format!("{} (Veil Hybrid)", clean_name),
                    protocol: "veil".to_string(),
                    server: connect_host.clone(),
                    port,
                    sni,
                    password: secret.clone(),
                    veil_secret: Some(secret),
                    veil_cert_sha256: fp,
                    veil_padding: Some(padding),
                    veil_auto_fallback: Some(vo_json.get("auto_fallback").and_then(|v| v.as_bool()).unwrap_or(true)),
                    up_mbps: 100,
                    down_mbps: 100,
                    pinned_on_pc: Some(false),
                    container_id: Some(target.id.clone()),
                    ..Default::default()
                }
            };
            prof.uri = build_profile_uri(&prof);
            created_profiles.push(prof);
            continue;
        }
        if is_hydra_protocol(proto) {
            if let Err(err) = ensure_hydra_ready(
                app,
                &sess,
                &target,
                creds,
                &mut cfg,
                &mut hydra_json_opt,
                &mut hydra_loaded,
                &mut hydra_dirty,
                &mut hydra_need_daemon,
                &mut cfg_dirty,
                &mut host_probe,
                &mut certs_ready,
                &mut extra_fw_rules,
            )
            .await
            {
                skipped_reasons.push(err);
                continue;
            }

            let Some(hydra_json) = hydra_json_opt.as_mut() else {
                skipped_reasons.push(format!("Не удалось инициализировать hydra.json в {}.", target.id));
                continue;
            };
            let Some(wg_idx) = find_wg_endpoint_idx(&cfg, WgVariant::WireGuard, "hydra-in", 0) else {
                skipped_reasons.push(format!("В контейнере {} не найден endpoint hydra-in.", target.id));
                continue;
            };
            let Some(endpoints) = cfg["endpoints"].as_array_mut() else {
                skipped_reasons.push("В конфиге отсутствует секция endpoints.".to_string());
                continue;
            };

            let (dev_priv, dev_pub) = match generate_wg_keypair_remote(&sess).await {
                Ok(pair) => pair,
                Err(e) => {
                    skipped_reasons.push(e);
                    continue;
                }
            };

            let wg_ep = &mut endpoints[wg_idx];
            let ipv6_prefix = extract_wg_ipv6_prefix(wg_ep);
            let subnet_prefix = wg_ep["address"]
                .as_array()
                .and_then(|arr| arr.first())
                .and_then(|v| v.as_str())
                .and_then(|cidr| {
                    let ip_part = cidr.split('/').next()?;
                    let mut parts: Vec<&str> = ip_part.split('.').collect();
                    if parts.len() == 4 {
                        parts.pop();
                        Some(format!("{}.", parts.join(".")))
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| "10.8.8.".to_string());

            let ext_port = hydra_json["external_port"].as_u64().unwrap_or(if creds.hydra_port == 0 { 2053 } else { creds.hydra_port } as u64) as u16;
            let psk = hydra_json["preshared_key"].as_str().map(|s| s.to_string());
            let kb_b64 = hydra_json["keybook_b64"].as_str().unwrap_or("").to_string();
            let h_sni = hydra_json["sni"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| "www.microsoft.com".to_string());
            let h_relay = hydra_json["relay_url"]
                .as_str()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            let Some(peers) = wg_ep["peers"].as_array_mut() else {
                skipped_reasons.push(format!("В endpoint hydra-in контейнера {} отсутствует массив peers.", target.id));
                continue;
            };
            let mut used_ips = HashSet::new();
            for p in peers.iter() {
                if let Some(arr) = p["allowed_ips"].as_array() {
                    for a in arr {
                        if let Some(s) = a.as_str() {
                            used_ips.insert(s.to_string());
                        }
                    }
                }
            }
            let mut chosen_octet = 2;
            for octet in 2..=254 {
                let candidate = format!("{}{}/32", subnet_prefix, octet);
                if !used_ips.contains(&candidate) {
                    chosen_octet = octet;
                    break;
                }
            }
            let peer_ip_32 = format!("{}{}/32", subnet_prefix, chosen_octet);
            let peer_ip_24 = format!("{}{}/24", subnet_prefix, chosen_octet);
            let peer_ip6_128 = ipv6_prefix.as_ref().map(|p| format!("{}{}/128", p, chosen_octet));
            let peer_ip6_64 = ipv6_prefix.as_ref().map(|p| format!("{}{}/64", p, chosen_octet));

            let mut allowed_ips = vec![peer_ip_32.clone()];
            if let Some(ref ip6) = peer_ip6_128 {
                allowed_ips.push(ip6.clone());
            }
            let mut new_peer = json!({
                "public_key": dev_pub,
                "allowed_ips": allowed_ips
            });
            if let Some(ref p) = psk {
                if !p.trim().is_empty() {
                    new_peer["pre_shared_key"] = json!(p.trim());
                }
            }
            peers.push(new_peer);
            cfg_dirty = true;

            if !hydra_json["devices"].is_array() {
                hydra_json["devices"] = json!([]);
            }
            let dev_label = if unique_protos.len() > 1 {
                format!("{} (Hydra v2)", clean_name)
            } else {
                clean_name.clone()
            };
            if let Some(devs) = hydra_json["devices"].as_array_mut() {
                let mut dev_entry = json!({
                    "name": dev_label,
                    "protocol": "enigma_v2",
                    "client_private_key": dev_priv,
                    "client_public_key": dev_pub,
                    "ip": peer_ip_32,
                    "ip6": peer_ip6_128.clone().unwrap_or_default()
                });
                if let Some(ref p) = psk {
                    if !p.trim().is_empty() {
                        dev_entry["preshared_key"] = json!(p.trim());
                    }
                }
                devs.push(dev_entry);
            }
            if hydra_json["client_private_key"].as_str().unwrap_or("").trim().is_empty() {
                hydra_json["client_private_key"] = json!(dev_priv);
            }
            if hydra_json["client_public_key"].as_str().unwrap_or("").trim().is_empty() {
                hydra_json["client_public_key"] = json!(dev_pub);
            }
            hydra_dirty = true;

            let server_pub = hydra_json["server_public_key"].as_str().unwrap_or("").to_string();
            let mut hydra_prof = VpnProfile {
                id: Uuid::new_v4().to_string(),
                name: dev_label,
                protocol: "enigma_v2".to_string(),
                server: connect_host.clone(),
                port: ext_port,
                sni: h_sni,
                password: dev_priv.clone(),
                awg_private_key: Some(dev_priv),
                awg_public_key: Some(server_pub),
                awg_preshared_key: psk,
                awg_local_address: Some(peer_ip_24),
                awg_local_address_v6: peer_ip6_64,
                enigma_keybook: Some(kb_b64),
                hydra_relay_url: h_relay,
                hydra_max_chunk_kb: Some(10),
                hydra_pool_size: Some(6),
                up_mbps: 100,
                down_mbps: 100,
                pinned_on_pc: Some(false),
                container_id: Some(target.id.clone()),
                ..Default::default()
            };
            hydra_prof.uri = build_profile_uri(&hydra_prof);
            created_profiles.push(hydra_prof);
            continue;
        }

        if proto == "enigma" {
            if let Err(err) = ensure_enigma_ready(
                app,
                &sess,
                &target,
                creds,
                &mut cfg,
                &mut enigma_json_opt,
                &mut enigma_loaded,
                &mut enigma_dirty,
                &mut enigma_need_daemon,
                &mut cfg_dirty,
                &mut host_probe,
                &mut extra_fw_rules,
            )
            .await
            {
                skipped_reasons.push(err);
                continue;
            }

            let Some(enigma_json) = enigma_json_opt.as_mut() else {
                skipped_reasons.push(format!("Не удалось инициализировать enigma.json в {}.", target.id));
                continue;
            };
            let Some(wg_idx) = find_wg_endpoint_idx(&cfg, WgVariant::WireGuard, "enigma-in", 0) else {
                skipped_reasons.push(format!("В контейнере {} не найден endpoint enigma-in.", target.id));
                continue;
            };
            let Some(endpoints) = cfg["endpoints"].as_array_mut() else {
                skipped_reasons.push("В конфиге отсутствует секция endpoints.".to_string());
                continue;
            };

            let (dev_priv, dev_pub) = match generate_wg_keypair_remote(&sess).await {
                Ok(pair) => pair,
                Err(e) => {
                    skipped_reasons.push(e);
                    continue;
                }
            };

            let wg_ep = &mut endpoints[wg_idx];
            let subnet_prefix = wg_ep["address"]
                .as_array()
                .and_then(|arr| arr.first())
                .and_then(|v| v.as_str())
                .and_then(|cidr| {
                    let ip_part = cidr.split('/').next()?;
                    let mut parts: Vec<&str> = ip_part.split('.').collect();
                    if parts.len() == 4 {
                        parts.pop();
                        Some(format!("{}.", parts.join(".")))
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| "10.8.7.".to_string());

            let ext_port = enigma_json["external_port"].as_u64().unwrap_or(creds.enigma_port as u64) as u16;
            let psk = enigma_json["preshared_key"].as_str().map(|s| s.to_string());
            let kb_b64 = enigma_json["keybook_b64"].as_str().unwrap_or("").to_string();
            let mimic = enigma_json["mimic"].as_str().unwrap_or("auto").to_string();
            let hop_opt = enigma_json["hop_ports"]
                .as_str()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            let Some(peers) = wg_ep["peers"].as_array_mut() else {
                skipped_reasons.push(format!("В endpoint enigma-in контейнера {} отсутствует массив peers.", target.id));
                continue;
            };
            let mut used_ips = HashSet::new();
            for p in peers.iter() {
                if let Some(arr) = p["allowed_ips"].as_array() {
                    for a in arr {
                        if let Some(s) = a.as_str() {
                            used_ips.insert(s.to_string());
                        }
                    }
                }
            }
            let mut chosen_octet = 2;
            for octet in 2..=254 {
                let candidate = format!("{}{}/32", subnet_prefix, octet);
                if !used_ips.contains(&candidate) {
                    chosen_octet = octet;
                    break;
                }
            }
            let peer_ip_32 = format!("{}{}/32", subnet_prefix, chosen_octet);
            let peer_ip_24 = format!("{}{}/24", subnet_prefix, chosen_octet);

            let mut new_peer = json!({
                "public_key": dev_pub,
                "allowed_ips": [peer_ip_32]
            });
            if let Some(ref p) = psk {
                if !p.trim().is_empty() {
                    new_peer["pre_shared_key"] = json!(p.trim());
                }
            }
            peers.push(new_peer);
            cfg_dirty = true;

            if !enigma_json["devices"].is_array() {
                enigma_json["devices"] = json!([]);
            }
            let dev_label = if unique_protos.len() > 1 {
                format!("{} (Enigma)", clean_name)
            } else {
                clean_name.clone()
            };
            if let Some(devs) = enigma_json["devices"].as_array_mut() {
                let mut dev_entry = json!({
                    "name": dev_label,
                    "protocol": "enigma",
                    "client_private_key": dev_priv,
                    "client_public_key": dev_pub,
                    "ip": peer_ip_32,
                    "mimic": mimic
                });
                if let Some(ref p) = psk {
                    if !p.trim().is_empty() {
                        dev_entry["preshared_key"] = json!(p.trim());
                    }
                }
                devs.push(dev_entry);
            }
            if enigma_json["client_private_key"].as_str().unwrap_or("").trim().is_empty() {
                enigma_json["client_private_key"] = json!(dev_priv);
            }
            if enigma_json["client_public_key"].as_str().unwrap_or("").trim().is_empty() {
                enigma_json["client_public_key"] = json!(dev_pub);
            }
            enigma_dirty = true;

            let server_pub = enigma_json["server_public_key"].as_str().unwrap_or("").to_string();
            let mut enigma_prof = VpnProfile {
                id: Uuid::new_v4().to_string(),
                name: dev_label,
                protocol: "enigma".to_string(),
                server: connect_host.clone(),
                port: ext_port,
                password: dev_priv.clone(),
                awg_private_key: Some(dev_priv),
                awg_public_key: Some(server_pub),
                awg_preshared_key: psk,
                awg_local_address: Some(peer_ip_24),
                awg_hop_ports: hop_opt.clone(),
                hop_ports: hop_opt,
                enigma_keybook: Some(kb_b64),
                enigma_mimic: Some(mimic),
                up_mbps: 100,
                down_mbps: 100,
                pinned_on_pc: Some(false),
                container_id: Some(target.id.clone()),
                ..Default::default()
            };
            enigma_prof.uri = build_profile_uri(&enigma_prof);
            created_profiles.push(enigma_prof);
            continue;
        }

        if proto == "amneziawg" || proto == "awg_quic" || proto == "awg_vless" || proto == "awg2" || proto == "wireguard" {
            let wg_variant = if proto == "awg2" {
                WgVariant::Awg2
            } else if proto == "wireguard" {
                WgVariant::WireGuard
            } else {
                WgVariant::Awg31
            };
            let target_tag = match wg_variant {
                WgVariant::Awg2 => "awg2-in",
                WgVariant::WireGuard => "wg-in",
                WgVariant::Awg31 => "awg-in",
            };
            let default_port = match wg_variant {
                WgVariant::Awg2 => creds.awg2_port,
                WgVariant::WireGuard => creds.wg_port,
                WgVariant::Awg31 => creds.awg_port,
            };

            let ensure_res = match wg_variant {
                WgVariant::Awg2 => {
                    ensure_awg_ready(
                        app,
                        &sess,
                        &target,
                        creds,
                        WgVariant::Awg2,
                        &mut cfg,
                        &mut awg2_json_opt,
                        &mut awg2_loaded,
                        &mut awg2_dirty,
                        &mut cfg_dirty,
                        &mut host_probe,
                        &mut extra_fw_rules,
                    )
                    .await
                }
                WgVariant::WireGuard => {
                    ensure_awg_ready(
                        app,
                        &sess,
                        &target,
                        creds,
                        WgVariant::WireGuard,
                        &mut cfg,
                        &mut wg_json_opt,
                        &mut wg_loaded,
                        &mut wg_dirty,
                        &mut cfg_dirty,
                        &mut host_probe,
                        &mut extra_fw_rules,
                    )
                    .await
                }
                WgVariant::Awg31 => {
                    ensure_awg_ready(
                        app,
                        &sess,
                        &target,
                        creds,
                        WgVariant::Awg31,
                        &mut cfg,
                        &mut awg_json_opt,
                        &mut awg_loaded,
                        &mut awg_dirty,
                        &mut cfg_dirty,
                        &mut host_probe,
                        &mut extra_fw_rules,
                    )
                    .await
                }
            };
            if let Err(err) = ensure_res {
                skipped_reasons.push(err);
                continue;
            }

            // For hybrid AWG + Reality, auto-provision VLESS Reality + reality.json if missing
            type HybridVlessData = (u16, String, String, Option<String>, Option<String>);
            let mut hybrid_vless_data: Option<HybridVlessData> = None;
            if proto == "awg_vless" {
                if let Err(err) = ensure_vless_reality_ready(
                    app,
                    &sess,
                    &target,
                    creds,
                    &mut cfg,
                    &mut reality_json_opt,
                    &mut reality_loaded,
                    &mut reality_dirty,
                    &mut cfg_dirty,
                    &mut host_probe,
                    &mut extra_fw_rules,
                )
                .await
                {
                    skipped_reasons.push(err);
                    continue;
                }

                let mut vless_found = false;
                if let Some(inbounds) = cfg["inbounds"].as_array_mut() {
                    for inbound in inbounds.iter_mut() {
                        let ib_type = inbound["type"].as_str().unwrap_or("");
                        let tr_type = inbound["transport"]["type"].as_str().unwrap_or("");
                        if ib_type == "vless" && tr_type.is_empty() {
                            let v_port = inbound["listen_port"].as_u64().unwrap_or(creds.vless_port as u64) as u16;
                            let v_sni = inbound["tls"]["server_name"]
                                .as_str()
                                .filter(|s| !s.trim().is_empty())
                                .map(|s| s.to_string())
                                .unwrap_or_else(|| {
                                    if creds.reality_sni.trim().is_empty() {
                                        "www.microsoft.com".to_string()
                                    } else {
                                        creds.reality_sni.trim().to_string()
                                    }
                                });
                            let v_uuid = Uuid::new_v4().to_string();
                            if !inbound["users"].is_array() {
                                inbound["users"] = json!([]);
                            }
                            if let Some(users) = inbound["users"].as_array_mut() {
                                users.push(json!({
                                    "name": format!("{} (Hybrid)", clean_name),
                                    "uuid": v_uuid,
                                    "flow": "xtls-rprx-vision"
                                }));
                                cfg_dirty = true;
                                vless_found = true;
                            }
                            let pk = reality_json_opt
                                .as_ref()
                                .and_then(|j| j["public_key"].as_str())
                                .map(|s| s.to_string());
                            let sid = reality_json_opt
                                .as_ref()
                                .and_then(|j| j["short_id"].as_str())
                                .map(|s| s.to_string());
                            hybrid_vless_data = Some((v_port, v_sni, v_uuid, pk, sid));
                            break;
                        }
                    }
                }
                if !vless_found {
                    skipped_reasons.push(format!(
                        "В контейнере {} не удалось инициализировать VLESS Reality для гибрида AWG + Reality.",
                        target.id
                    ));
                    continue;
                }
            }

            let awg_json_ref = match wg_variant {
                WgVariant::Awg2 => &mut awg2_json_opt,
                WgVariant::WireGuard => &mut wg_json_opt,
                WgVariant::Awg31 => &mut awg_json_opt,
            };
            let Some(awg_json) = awg_json_ref.as_mut() else {
                skipped_reasons.push(format!(
                    "В контейнере {} не удалось инициализировать {} для {}.",
                    target.id,
                    match wg_variant {
                        WgVariant::Awg2 => "awg2.json",
                        WgVariant::WireGuard => "wg.json",
                        WgVariant::Awg31 => "awg.json",
                    },
                    proto
                ));
                continue;
            };

            let wg_idx = find_wg_endpoint_idx(&cfg, wg_variant, target_tag, default_port);
            let Some(wg_idx) = wg_idx else {
                skipped_reasons.push(format!(
                    "В контейнере {} не найден WireGuard endpoint для {}.",
                    target.id, proto
                ));
                continue;
            };
            let Some(endpoints) = cfg["endpoints"].as_array_mut() else {
                skipped_reasons.push("В конфиге контейнера отсутствует секция endpoints.".to_string());
                continue;
            };

            let (dev_priv, dev_pub) = match generate_wg_keypair_remote(&sess).await {
                Ok(pair) => pair,
                Err(e) => {
                    skipped_reasons.push(format!("Ошибка генерации ключей WireGuard для {}: {}", proto, e));
                    continue;
                }
            };

            let wg_ep = &mut endpoints[wg_idx];
            let subnet_prefix = wg_ep["address"]
                .as_array()
                .and_then(|arr| arr.first())
                .and_then(|v| v.as_str())
                .and_then(|cidr| {
                    let ip_part = cidr.split('/').next()?;
                    let mut parts: Vec<&str> = ip_part.split('.').collect();
                    if parts.len() == 4 {
                        parts.pop();
                        Some(format!("{}.", parts.join(".")))
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| match wg_variant {
                    WgVariant::Awg2 => "10.8.1.".to_string(),
                    WgVariant::WireGuard => "10.8.2.".to_string(),
                    WgVariant::Awg31 => "10.8.0.".to_string(),
                });

            let port = wg_ep["listen_port"].as_u64().unwrap_or(default_port as u64) as u16;
            let psk = awg_json["preshared_key"].as_str().map(|s| s.to_string());
            let Some(peers) = wg_ep["peers"].as_array_mut() else {
                skipped_reasons.push(format!("В endpoint wireguard контейнера {} отсутствует массив peers.", target.id));
                continue;
            };
            let mut used_ips = std::collections::HashSet::new();
            for p in peers.iter() {
                if let Some(arr) = p["allowed_ips"].as_array() {
                    for a in arr {
                        if let Some(s) = a.as_str() {
                            used_ips.insert(s.to_string());
                        }
                    }
                }
            }
            let mut chosen_octet = 2;
            for octet in 2..=254 {
                let candidate = format!("{}{}/32", subnet_prefix, octet);
                if !used_ips.contains(&candidate) {
                    chosen_octet = octet;
                    break;
                }
            }
            let peer_ip = format!("{}{}/32", subnet_prefix, chosen_octet);

            let mut new_peer_json = json!({
                "public_key": dev_pub,
                "allowed_ips": [peer_ip]
            });
            if let Some(ref p) = psk {
                if !p.trim().is_empty() {
                    new_peer_json["pre_shared_key"] = json!(p.trim());
                }
            }
            peers.push(new_peer_json);
            cfg_dirty = true;

            if !awg_json["devices"].is_array() {
                let def_priv = awg_json["client_private_key"].as_str().unwrap_or("").to_string();
                let def_pub = awg_json["client_public_key"].as_str().unwrap_or("").to_string();
                let def_ip = format!("{}2/32", subnet_prefix);
                awg_json["devices"] = json!([
                    {
                        "name": "default",
                        "client_private_key": def_priv,
                        "client_public_key": def_pub,
                        "ip": def_ip
                    }
                ]);
            }
            let dev_label = if unique_protos.len() > 1 {
                match proto.as_str() {
                    "awg_quic" => format!("{} (AWG+QUIC)", clean_name),
                    "awg_vless" => format!("{} (AWG+Reality)", clean_name),
                    "awg2" => format!("{} (AWG 2.0)", clean_name),
                    "wireguard" => format!("{} (WireGuard)", clean_name),
                    _ => format!("{} (AWG 3.1)", clean_name),
                }
            } else {
                clean_name.clone()
            };
            if let Some(devs) = awg_json["devices"].as_array_mut() {
                let mut dev_entry = json!({
                    "name": dev_label,
                    "protocol": proto,
                    "client_private_key": dev_priv,
                    "client_public_key": dev_pub,
                    "ip": peer_ip
                });
                if let Some(ref p) = psk {
                    if !p.trim().is_empty() {
                        dev_entry["preshared_key"] = json!(p.trim());
                    }
                }
                if let Some((vp, ref vsni, ref vuuid, _, _)) = hybrid_vless_data {
                    dev_entry["vless_port"] = json!(vp);
                    dev_entry["vless_sni"] = json!(vsni);
                    dev_entry["vless_uuid"] = json!(vuuid);
                }
                devs.push(dev_entry);
            }
            if awg_json["client_private_key"].as_str().unwrap_or("").trim().is_empty() {
                awg_json["client_private_key"] = json!(dev_priv);
            }
            if awg_json["client_public_key"].as_str().unwrap_or("").trim().is_empty() {
                awg_json["client_public_key"] = json!(dev_pub);
            }
            match wg_variant {
                WgVariant::Awg2 => awg2_dirty = true,
                WgVariant::WireGuard => wg_dirty = true,
                WgVariant::Awg31 => awg_dirty = true,
            }

            let server_pub = awg_json["server_public_key"].as_str().unwrap_or("").to_string();
            let client_addr = match wg_variant {
                WgVariant::Awg2 => peer_ip.replace("/32", "/24"),
                WgVariant::WireGuard | WgVariant::Awg31 => peer_ip.clone(),
            };

            let mut awg_profile = if wg_variant == WgVariant::Awg2 {
                VpnProfile {
                    id: Uuid::new_v4().to_string(),
                    name: dev_label,
                    protocol: proto.to_string(),
                    server: connect_host.clone(),
                    port,
                    password: dev_priv.clone(),
                    awg_private_key: Some(dev_priv),
                    awg_public_key: Some(server_pub),
                    awg_preshared_key: psk,
                    awg_local_address: Some(client_addr),
                    awg_version: Some("2.0".to_string()),
                    awg_port_probing: Some(false),
                    up_mbps: 100,
                    down_mbps: 100,
                    pinned_on_pc: Some(false),
                    container_id: Some(target.id.clone()),
                    ..Default::default()
                }
            } else if wg_variant == WgVariant::WireGuard {
                VpnProfile {
                    id: Uuid::new_v4().to_string(),
                    name: dev_label,
                    protocol: "wireguard".to_string(),
                    server: connect_host.clone(),
                    port,
                    password: dev_priv.clone(),
                    awg_private_key: Some(dev_priv),
                    awg_public_key: Some(server_pub),
                    awg_preshared_key: psk,
                    awg_local_address: Some(client_addr),
                    awg_persistent_keepalive: Some("25".to_string()),
                    awg_port_probing: Some(false),
                    up_mbps: 100,
                    down_mbps: 100,
                    pinned_on_pc: Some(false),
                    container_id: Some(target.id.clone()),
                    ..Default::default()
                }
            } else {
                let hop_ports_opt = awg_json["hop_ports"]
                    .as_str()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let hpk = awg_json["header_protection_key"].as_str().map(|s| s.to_string());
                let jc = awg_json["jc"].as_u64().map(|v| v as u16).or(Some(4));
                let jmin = awg_json["jmin"].as_u64().map(|v| v as u16).or(Some(40));
                let jmax = awg_json["jmax"].as_u64().map(|v| v as u16).or(Some(70));
                let s1 = awg_json["s1"].as_u64().map(|v| v as u16).or(Some(15));
                let s2 = awg_json["s2"].as_u64().map(|v| v as u16).or(Some(25));
                let s3 = awg_json["s3"].as_u64().map(|v| v as u16);
                let s4 = awg_json["s4"].as_u64().map(|v| v as u16);
                let h1 = awg_json["h1"].as_str().map(|s| s.to_string()).or_else(|| awg_json["h1"].as_u64().map(|u| u.to_string())).or(Some("1".to_string()));
                let h2 = awg_json["h2"].as_str().map(|s| s.to_string()).or_else(|| awg_json["h2"].as_u64().map(|u| u.to_string())).or(Some("2".to_string()));
                let h3 = awg_json["h3"].as_str().map(|s| s.to_string()).or_else(|| awg_json["h3"].as_u64().map(|u| u.to_string())).or(Some("3".to_string()));
                let h4 = awg_json["h4"].as_str().map(|s| s.to_string()).or_else(|| awg_json["h4"].as_u64().map(|u| u.to_string())).or(Some("4".to_string()));

                let mut prof = VpnProfile {
                    id: Uuid::new_v4().to_string(),
                    name: dev_label,
                    protocol: proto.to_string(),
                    server: connect_host.clone(),
                    port,
                    password: dev_priv.clone(),
                    awg_private_key: Some(dev_priv),
                    awg_public_key: Some(server_pub),
                    awg_preshared_key: psk,
                    awg_local_address: Some(client_addr),
                    awg_version: Some("3.1".to_string()),
                    awg_header_protection_key: hpk,
                    awg_jc: jc,
                    awg_jmin: jmin,
                    awg_jmax: jmax,
                    awg_s1: s1,
                    awg_s2: s2,
                    awg_s3: s3,
                    awg_s4: s4,
                    awg_h1: h1,
                    awg_h2: h2,
                    awg_h3: h3,
                    awg_h4: h4,
                    awg_rekey_after_time: awg_json["rekey_after_time"].as_str().map(|s| s.to_string()),
                    awg_rekey_timeout: awg_json["rekey_timeout"].as_str().map(|s| s.to_string()),
                    awg_reject_after_time: awg_json["reject_after_time"].as_str().map(|s| s.to_string()),
                    awg_keepalive_timeout: awg_json["keepalive_timeout"].as_str().map(|s| s.to_string()),
                    awg_max_handshake_attempts: awg_json["max_handshake_attempts"].as_str().map(|s| s.to_string()),
                    awg_random_trailers: awg_json["random_trailers"].as_bool(),
                    awg_disable_cookies: awg_json["disable_cookies"].as_bool(),
                    awg_persistent_keepalive: awg_json["persistent_keepalive"].as_str().map(|s| s.to_string()),
                    awg_hop_ports: hop_ports_opt.clone(),
                    awg_port_probing: Some(hop_ports_opt.is_some()),
                    up_mbps: 100,
                    down_mbps: 100,
                    pinned_on_pc: Some(false),
                    container_id: Some(target.id.clone()),
                    ..Default::default()
                };
                if let Some((vp, vsni, vuuid, pk, sid)) = hybrid_vless_data {
                    prof.vless_port = Some(vp);
                    prof.sni = vsni;
                    prof.uuid = Some(vuuid);
                    prof.reality_public_key = pk;
                    prof.reality_short_id = sid;
                    prof.reality_flow = Some("xtls-rprx-vision".to_string());
                }
                prof
            };
            awg_profile.uri = build_profile_uri(&awg_profile);
            created_profiles.push(awg_profile);
            continue;
        }

        if proto == "shadowtls" {
            if let Err(err) = ensure_standard_inbound_ready(
                app,
                &sess,
                &target,
                creds,
                "shadowtls",
                &mut cfg,
                &mut cfg_dirty,
                &mut host_probe,
                &mut certs_ready,
                &mut extra_fw_rules,
            )
            .await
            {
                skipped_reasons.push(err);
                continue;
            }

            let mut st_port: Option<u16> = None;
            let mut st_sni = "www.microsoft.com".to_string();
            let mut detour_tag = "ss-in".to_string();
            let st_user_pass = Uuid::new_v4().simple().to_string();
            let mut st_updated = false;
            let prof_name = if unique_protos.len() > 1 {
                format!("{} (ShadowTLS)", clean_name)
            } else {
                clean_name.clone()
            };

            if let Some(inbounds) = cfg["inbounds"].as_array_mut() {
                for inbound in inbounds.iter_mut() {
                    if inbound["type"].as_str() == Some("shadowtls") {
                        st_port = Some(inbound["listen_port"].as_u64().unwrap_or(creds.shadowtls_port as u64) as u16);
                        if let Some(s) = inbound["handshake"]["server"].as_str() {
                            if !s.trim().is_empty() {
                                st_sni = s.to_string();
                            }
                        }
                        if let Some(dt) = inbound["detour"].as_str() {
                            if !dt.trim().is_empty() {
                                detour_tag = dt.to_string();
                            }
                        }
                        if !inbound["users"].is_array() {
                            inbound["users"] = json!([]);
                        }
                        if let Some(users) = inbound["users"].as_array_mut() {
                            users.push(json!({
                                "name": prof_name,
                                "password": st_user_pass
                            }));
                            st_updated = true;
                            cfg_dirty = true;
                        }
                        break;
                    }
                }
            }
            if !st_updated {
                skipped_reasons.push(format!(
                    "В контейнере {} не найден активный инбаунд ShadowTLS v3.",
                    target.id
                ));
                continue;
            }
            let ss_ib = cfg["inbounds"]
                .as_array()
                .and_then(|arr| arr.iter().find(|i| i["tag"].as_str() == Some(detour_tag.as_str())));
            let ss_password = ss_ib
                .and_then(|i| {
                    i["password"].as_str().or_else(|| {
                        i["users"].as_array().and_then(|u| u.first()).and_then(|u| u["password"].as_str())
                    })
                })
                .unwrap_or("")
                .to_string();
            let ss_method = ss_ib
                .and_then(|i| i["method"].as_str())
                .unwrap_or("2022-blake3-aes-128-gcm")
                .to_string();
            let mut st_profile = VpnProfile {
                id: Uuid::new_v4().to_string(),
                name: prof_name,
                protocol: "shadowtls".to_string(),
                server: connect_host.clone(),
                port: st_port.unwrap_or(creds.shadowtls_port),
                sni: st_sni.clone(),
                shadowtls_sni: Some(st_sni),
                shadowtls_password: Some(st_user_pass),
                password: ss_password,
                ss_method: Some(ss_method),
                up_mbps: 100,
                down_mbps: 100,
                tls_fragment: Some(false),
                pinned_on_pc: Some(false),
                container_id: Some(target.id.clone()),
                ..Default::default()
            };
            st_profile.uri = build_profile_uri(&st_profile);
            created_profiles.push(st_profile);
            continue;
        }

        if proto == "vless" {
            if let Err(err) = ensure_vless_reality_ready(
                app,
                &sess,
                &target,
                creds,
                &mut cfg,
                &mut reality_json_opt,
                &mut reality_loaded,
                &mut reality_dirty,
                &mut cfg_dirty,
                &mut host_probe,
                &mut extra_fw_rules,
            )
            .await
            {
                skipped_reasons.push(err);
                continue;
            }
        } else if let Err(err) = ensure_standard_inbound_ready(
            app,
            &sess,
            &target,
            creds,
            proto,
            &mut cfg,
            &mut cfg_dirty,
            &mut host_probe,
            &mut certs_ready,
            &mut extra_fw_rules,
        )
        .await
        {
            skipped_reasons.push(err);
            continue;
        }

        let Some(inbounds) = cfg["inbounds"].as_array_mut() else {
            skipped_reasons.push("В серверном конфиге отсутствует секция inbounds.".to_string());
            continue;
        };

        let new_password = Uuid::new_v4().simple().to_string();
        let new_uuid = Uuid::new_v4().to_string();
        let mut ss_user_pw = String::new();
        let mut inbound_ss_method = None;
        let mut found_port = if proto == "vless" {
            creds.vless_port
        } else if proto == "tuic" {
            creds.tuic_port
        } else if proto == "shadowsocks" {
            creds.ss_port
        } else if proto == "vless_ws" {
            creds.vless_ws_port
        } else if proto == "webrtc" {
            creds.webrtc_port
        } else {
            creds.hy2_port
        };
        let mut found_sni = if proto == "vless" {
            if creds.reality_sni.trim().is_empty() {
                "www.microsoft.com".to_string()
            } else {
                creds.reality_sni.trim().to_string()
            }
        } else if creds.sni.trim().is_empty() {
            "www.bing.com".to_string()
        } else {
            creds.sni.trim().to_string()
        };
        let mut found_obfs: Option<String> = None;
        let mut found_ws_path: Option<String> = None;
        let mut updated = false;

        let prof_name = if unique_protos.len() > 1 {
            let tag = match proto.as_str() {
                "vless" => "VLESS",
                "hysteria2" => "Hy2",
                "tuic" => "TUIC",
                "shadowsocks" => "SS",
                "vless_ws" => "CDN WS",
                "webrtc" => "WebRTC",
                other => other,
            };
            format!("{} ({})", clean_name, tag)
        } else {
            clean_name.clone()
        };

        for inbound in inbounds.iter_mut() {
            let ib_type = inbound["type"].as_str().unwrap_or("");
            let tr_type = inbound["transport"]["type"].as_str().unwrap_or("");
            let matches_plain_vless = proto == "vless" && ib_type == "vless" && tr_type.is_empty();
            let matches_ws = proto == "vless_ws" && ib_type == "vless" && tr_type == "ws";
            let matches_grpc = proto == "webrtc" && ib_type == "vless" && tr_type == "grpc";
            let matches_direct = (proto != "vless" && proto != "vless_ws" && proto != "webrtc") && ib_type == proto;
            if !(matches_plain_vless || matches_ws || matches_grpc || matches_direct) {
                continue;
            }
            if ib_type == "shadowsocks" && inbound["listen"].as_str() == Some("127.0.0.1") {
                continue;
            }

            if let Some(p) = inbound["listen_port"].as_u64() {
                found_port = p as u16;
            }
            if let Some(s) = inbound["tls"]["server_name"].as_str() {
                if !s.trim().is_empty() {
                    found_sni = s.to_string();
                }
            }
            if let Some(obfs_pw) = inbound["obfs"]["password"].as_str() {
                found_obfs = Some(obfs_pw.to_string());
            }
            if proto == "vless_ws" {
                found_ws_path = Some(inbound["transport"]["path"].as_str().unwrap_or("/neuroveil-ws").to_string());
            } else if proto == "webrtc" {
                found_ws_path = Some(inbound["transport"]["service_name"].as_str().unwrap_or("neuroveil-webrtc").to_string());
            }

            if ib_type == "shadowsocks" {
                if let Some(m) = inbound["method"].as_str() {
                    inbound_ss_method = Some(m.to_string());
                }
                ss_user_pw = inbound["password"].as_str().unwrap_or("").to_string();
                if ss_user_pw.is_empty() {
                    ss_user_pw = inbound["users"]
                        .as_array()
                        .and_then(|u| u.first())
                        .and_then(|u| u["password"].as_str())
                        .unwrap_or("")
                        .to_string();
                }
                updated = !ss_user_pw.is_empty();
            } else {
                if !inbound["users"].is_array() {
                    inbound["users"] = json!([]);
                }
                if let Some(users) = inbound["users"].as_array_mut() {
                    if proto == "vless" {
                        users.push(json!({
                            "name": prof_name,
                            "uuid": new_uuid,
                            "flow": "xtls-rprx-vision"
                        }));
                    } else if proto == "vless_ws" || proto == "webrtc" {
                        users.push(json!({
                            "name": prof_name,
                            "uuid": new_uuid
                        }));
                    } else if proto == "tuic" {
                        users.push(json!({
                            "name": prof_name,
                            "uuid": new_uuid,
                            "password": new_password
                        }));
                    } else {
                        users.push(json!({
                            "name": prof_name,
                            "password": new_password
                        }));
                    }
                    updated = true;
                    cfg_dirty = true;
                }
            }
            break;
        }

        if !updated {
            skipped_reasons.push(format!(
                "В контейнере {} не найден активный инбаунд для протокола {}.",
                target.id, proto
            ));
            continue;
        }

        let (reality_pub, reality_sid) = if proto == "vless" {
            if !reality_loaded {
                let (_, real_raw) = run_remote_cmd(&sess, &format!("cat \"{}/reality.json\" 2>/dev/null", target.cdir)).await?;
                reality_json_opt = serde_json::from_str(&real_raw).ok();
                reality_loaded = true;
            }
            if let Some(ref real_json) = reality_json_opt {
                (
                    real_json["public_key"].as_str().map(|s| s.to_string()),
                    real_json["short_id"].as_str().map(|s| s.to_string()),
                )
            } else {
                (None, None)
            }
        } else {
            (None, None)
        };

        let cdn_host = if proto == "vless_ws" {
            Some(
                creds
                    .cdn_domain
                    .clone()
                    .filter(|d| !d.trim().is_empty())
                    .unwrap_or_else(|| connect_host.clone()),
            )
        } else {
            None
        };

        let mut profile = VpnProfile {
            id: Uuid::new_v4().to_string(),
            name: prof_name,
            protocol: proto.to_string(),
            server: connect_host.clone(),
            port: found_port,
            sni: found_sni,
            insecure: proto != "vless",
            password: if proto == "vless" || proto == "vless_ws" || proto == "webrtc" {
                new_uuid.clone()
            } else if proto == "shadowsocks" {
                ss_user_pw
            } else {
                new_password
            },
            uuid: if proto == "tuic" || proto == "vless" || proto == "vless_ws" || proto == "webrtc" {
                Some(new_uuid)
            } else {
                None
            },
            obfs_password: found_obfs,
            up_mbps: 100,
            down_mbps: 100,
            hop_ports: if proto == "hysteria2" && target.enable_port_hopping {
                Some("20000:65000".to_string())
            } else {
                None
            },
            hop_interval: if proto == "hysteria2" && target.enable_port_hopping {
                Some("30s".to_string())
            } else {
                None
            },
            reality_public_key: reality_pub,
            reality_short_id: reality_sid,
            reality_flow: if proto == "vless" { Some("xtls-rprx-vision".to_string()) } else { None },
            ss_method: if proto == "shadowsocks" {
                inbound_ss_method.or_else(|| Some(creds.ss_method.clone()))
            } else {
                None
            },
            ws_path: found_ws_path,
            cdn_host,
            pinned_on_pc: Some(false),
            container_id: Some(target.id.clone()),
            ..Default::default()
        };
        profile.uri = build_profile_uri(&profile);
        created_profiles.push(profile);
    }

    if created_profiles.is_empty() {
        let _ = sess
            .disconnect(russh::Disconnect::ByApplication, "err", "en")
            .await;
        return Err(skipped_reasons.join(" "));
    }

    let mut multi_dirty = false;
    let mut multi_json_str = String::new();
    if created_profiles.len() >= 2 {
        let group_id = Uuid::new_v4().to_string();
        let group_name = clean_name.clone();
        let multi_file = format!("{}/multi_protocols.json", target.cdir);
        let (_, existing_multi_raw) = run_remote_cmd(&sess, &format!("cat \"{}\" 2>/dev/null || true", multi_file))
            .await
            .unwrap_or((1, String::new()));
        let mut stored_groups: Vec<StoredMultiGroup> = serde_json::from_str(&existing_multi_raw).unwrap_or_default();

        let mut items: Vec<StoredMultiItem> = Vec::new();
        for p in &mut created_profiles {
            p.multi_group_id = Some(group_id.clone());
            p.multi_group_name = Some(group_name.clone());
            items.push(StoredMultiItem {
                protocol: p.protocol.clone(),
                port: p.port,
                credential: profile_credential(p),
                ip: p.awg_local_address.clone(),
                label: p.name.clone(),
            });
        }
        stored_groups.push(StoredMultiGroup {
            id: group_id,
            name: group_name,
            created_at: chrono::Local::now().format("%d.%m.%Y %H:%M").to_string(),
            items,
        });
        multi_json_str = serde_json::to_string_pretty(&stored_groups).map_err(|e| e.to_string())?;
        multi_dirty = true;
    }

    if cfg_dirty || awg_dirty || awg2_dirty || wg_dirty || enigma_dirty || enigma_need_daemon || hydra_dirty || hydra_need_daemon || veil_dirty || obscure_dirty || reality_dirty || multi_dirty || !extra_fw_rules.is_empty() {
        let mut cmd_parts = Vec::new();
        if cfg_dirty {
            let new_cfg_str = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
            cmd_parts.push(format!(
                "cat << 'EOF_CFG' > \"{}/config.json\"\n{}\nEOF_CFG",
                target.cdir, new_cfg_str
            ));
        }
        if veil_dirty {
            if let Some(ref vj) = veil_json_opt {
                let new_veil_str = serde_json::to_string_pretty(vj).unwrap_or_default();
                cmd_parts.push(format!(
                    "cat << 'EOF_VEIL' > \"{}\"\n{}\nEOF_VEIL\nchmod 600 \"{}\"",
                    veil_file, new_veil_str, veil_file
                ));
            }
        }
        if obscure_dirty {
            if let Some(ref oj) = obscure_json_opt {
                let new_obscure_str = serde_json::to_string_pretty(oj).unwrap_or_default();
                cmd_parts.push(format!(
                    "cat << 'EOF_OBSCURE' > \"{}\"\n{}\nEOF_OBSCURE\nchmod 600 \"{}\"",
                    obscure_file, new_obscure_str, obscure_file
                ));
            }
        }
        if (veil_meta_added_port.is_some() || obscure_meta_added_port.is_some()) && target.id != "legacy-singbox" {
            let meta_file = format!("{}/meta.json", target.cdir);
            let (_, meta_raw) = run_remote_cmd(&sess, &format!("cat \"{}\" 2>/dev/null || true", meta_file))
                .await
                .unwrap_or((1, String::new()));
            if let Ok(mut meta_val) = serde_json::from_str::<serde_json::Value>(&meta_raw) {
                if let Some(vp) = veil_meta_added_port {
                    meta_val["has_veil"] = json!(true);
                    meta_val["veil_port"] = json!(vp);
                    if let Some(arr) = meta_val["protocols"].as_array_mut() {
                        if !arr.iter().any(|x| x.as_str() == Some("Veil")) {
                            arr.push(json!("Veil"));
                        }
                    }
                    if let Some(arr) = meta_val["ports"].as_array_mut() {
                        if !arr.iter().any(|x| x.as_u64() == Some(vp as u64)) {
                            arr.push(json!(vp));
                        }
                    }
                }
                if let Some(op) = obscure_meta_added_port {
                    meta_val["has_obscure"] = json!(true);
                    meta_val["obscure_port"] = json!(op);
                    if let Some(arr) = meta_val["protocols"].as_array_mut() {
                        if !arr.iter().any(|x| x.as_str() == Some("Obscure")) {
                            arr.push(json!("Obscure"));
                        }
                    }
                    if let Some(arr) = meta_val["ports"].as_array_mut() {
                        if !arr.iter().any(|x| x.as_u64() == Some(op as u64)) {
                            arr.push(json!(op));
                        }
                    }
                }
                if let Ok(meta_str) = serde_json::to_string_pretty(&meta_val) {
                    cmd_parts.push(format!(
                        "cat << 'EOF_META' > \"{}\"\n{}\nEOF_META",
                        meta_file, meta_str
                    ));
                }
            }
        }
        if awg_dirty {
            if let Some(ref awg_json) = awg_json_opt {
                let new_awg_str = serde_json::to_string_pretty(awg_json).unwrap_or_default();
                cmd_parts.push(format!(
                    "cat << 'EOF_AWG' > \"{}\"\n{}\nEOF_AWG\nchmod 600 \"{}\"",
                    awg_file, new_awg_str, awg_file
                ));
            }
        }
        if awg2_dirty {
            if let Some(ref awg2_json) = awg2_json_opt {
                let new_awg2_str = serde_json::to_string_pretty(awg2_json).unwrap_or_default();
                cmd_parts.push(format!(
                    "cat << 'EOF_AWG2' > \"{}\"\n{}\nEOF_AWG2\nchmod 600 \"{}\"",
                    awg2_file, new_awg2_str, awg2_file
                ));
            }
        }
        if wg_dirty {
            if let Some(ref wg_json) = wg_json_opt {
                let new_wg_str = serde_json::to_string_pretty(wg_json).unwrap_or_default();
                cmd_parts.push(format!(
                    "cat << 'EOF_WG' > \"{}\"\n{}\nEOF_WG\nchmod 600 \"{}\"",
                    wg_file, new_wg_str, wg_file
                ));
            }
        }
        if enigma_dirty {
            if let Some(ref ej) = enigma_json_opt {
                let kb_b64 = ej["keybook_b64"].as_str().unwrap_or("");
                if !kb_b64.trim().is_empty() {
                    cmd_parts.push(format!(
                        "printf '%s' '{}' | base64 -d > \"{}/enigma.nvkey\"\nchmod 600 \"{}/enigma.nvkey\"",
                        kb_b64, target.cdir, target.cdir
                    ));
                }
                let new_enigma_str = serde_json::to_string_pretty(ej).unwrap_or_default();
                cmd_parts.push(format!(
                    "cat << 'EOF_ENIGMA' > \"{}\"\n{}\nEOF_ENIGMA\nchmod 600 \"{}\"",
                    enigma_file, new_enigma_str, enigma_file
                ));
            }
        }
        if hydra_dirty {
            if let Some(ref hj) = hydra_json_opt {
                let kb_b64 = hj["keybook_b64"].as_str().unwrap_or("");
                if !kb_b64.trim().is_empty() {
                    cmd_parts.push(format!(
                        "printf '%s' '{}' | base64 -d > \"{}/hydra.nvkey\"\nchmod 600 \"{}/hydra.nvkey\"",
                        kb_b64, target.cdir, target.cdir
                    ));
                }
                let new_hydra_str = serde_json::to_string_pretty(hj).unwrap_or_default();
                cmd_parts.push(format!(
                    "cat << 'EOF_HYDRA' > \"{}\"\n{}\nEOF_HYDRA\nchmod 600 \"{}\"",
                    hydra_file, new_hydra_str, hydra_file
                ));
            }
        }
        if reality_dirty {
            if let Some(ref real_json) = reality_json_opt {
                let new_real_str = serde_json::to_string_pretty(real_json).unwrap_or_default();
                cmd_parts.push(format!(
                    "cat << 'EOF_REAL' > \"{}\"\n{}\nEOF_REAL\nchmod 600 \"{}\"",
                    reality_file, new_real_str, reality_file
                ));
            }
        }
        if multi_dirty {
            let multi_file = format!("{}/multi_protocols.json", target.cdir);
            cmd_parts.push(format!(
                "cat << 'EOF_MULTI' > \"{}\"\n{}\nEOF_MULTI\nchmod 600 \"{}\"",
                multi_file, multi_json_str, multi_file
            ));
        }
        if !extra_fw_rules.trim().is_empty() {
            cmd_parts.push(format!(
                "{}\nif command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --reload >/dev/null 2>&1 || true; fi\n{}",
                extra_fw_rules.trim(),
                build_iptables_persist_cmd()
            ));
        }
        let needs_restart = cfg_dirty || awg_dirty || awg2_dirty || wg_dirty || reality_dirty;
        if needs_restart {
            cmd_parts.push(build_container_restart_cmd(&target, true));
        }
        let update_cmd = cmd_parts.join("\n");

        let (restart_code, restart_out) = run_remote_cmd(&sess, &update_cmd).await?;
        if needs_restart && (restart_code != 0 || !restart_out.lines().any(|l| l.trim() == "active")) {
            let _ = sess
                .disconnect(russh::Disconnect::ByApplication, "err", "en")
                .await;
            return Err(format!(
                "Ошибка перезапуска контейнера {} после добавления устройства: {}",
                target.id, restart_out
            ));
        }

        if enigma_need_daemon {
            if let Some(ref ej) = enigma_json_opt {
                let ext_p = ej["external_port"].as_u64().unwrap_or(creds.enigma_port as u64) as u16;
                let wg_p = ej["wg_port"].as_u64().unwrap_or(0) as u16;
                if ext_p > 0 && wg_p > 0 {
                    let e_cmd = build_enigma_service_start_cmd(&target.id, &target.cdir, ext_p, wg_p);
                    let (ec, eo) = run_remote_cmd(&sess, &e_cmd).await?;
                    if ec != 0 || !eo.contains("ENIGMA_ACTIVE") {
                        let _ = sess
                            .disconnect(russh::Disconnect::ByApplication, "err", "en")
                            .await;
                        return Err(format!(
                            "Ошибка запуска шлюза Enigma v1 в контейнере {}: {}",
                            target.id, eo
                        ));
                    }
                }
            }
        }

        if hydra_need_daemon {
            if let Some(ref hj) = hydra_json_opt {
                let ext_p = hj["external_port"].as_u64().unwrap_or(if creds.hydra_port == 0 { 2053 } else { creds.hydra_port } as u64) as u16;
                let wg_p = hj["wg_port"].as_u64().unwrap_or(0) as u16;
                if ext_p > 0 && wg_p > 0 {
                    let h_cmd = build_hydra_service_start_cmd(&target.id, &target.cdir, ext_p, wg_p);
                    let (hc, ho) = run_remote_cmd(&sess, &h_cmd).await?;
                    if hc != 0 || !ho.contains("HYDRA_ACTIVE") {
                        let _ = sess
                            .disconnect(russh::Disconnect::ByApplication, "err", "en")
                            .await;
                        return Err(format!(
                            "Ошибка запуска шлюза Enigma v2 Hydra в контейнере {}: {}",
                            target.id, ho
                        ));
                    }
                }
            }
        }

        let _ = sess
            .disconnect(russh::Disconnect::ByApplication, "done", "en")
            .await;
    } else {
        let _ = sess
            .disconnect(russh::Disconnect::ByApplication, "done", "en")
            .await;
    }

    for reason in &skipped_reasons {
        emit_log(app, &format!("[Пропущен протокол] {}", reason));
    }

    emit_log(
        app,
        &format!(
            "Создано ключей ({}) для «{}» в контейнере {}!",
            created_profiles.len(),
            clean_name,
            target.id
        ),
    );

    Ok(CreateDeviceKeysResult {
        created: created_profiles,
        skipped: skipped_reasons,
    })
}

pub async fn create_vps_device_user(
    app: &AppHandle,
    creds: &VpsCredentials,
    device_name: &str,
    protocol: &str,
    container_id: Option<&str>,
) -> Result<VpnProfile, String> {
    let res = create_vps_device_keys(
        app,
        creds,
        device_name,
        &[protocol.to_string()],
        container_id,
    )
    .await?;
    res.created
        .into_iter()
        .next()
        .ok_or_else(|| "Не удалось создать ключ для выбранного протокола".to_string())
}

#[allow(clippy::too_many_arguments)]
fn parse_container_profiles(
    cid: &str,
    connect_host: &str,
    creds: &VpsCredentials,
    cfg: &serde_json::Value,
    real_raw: &str,
    awg_raw: &str,
    awg2_raw: &str,
    wg_raw: &str,
    enigma_raw: &str,
    hydra_raw: &str,
    enable_port_hopping: bool,
    multi_container_host: bool,
) -> (Vec<VpnProfile>, Vec<String>, Vec<u16>) {
    let (cached_real_pub, cached_real_sid) = if let Ok(real_json) = serde_json::from_str::<serde_json::Value>(real_raw) {
        (
            real_json["public_key"].as_str().map(|s| s.to_string()),
            real_json["short_id"].as_str().map(|s| s.to_string()),
        )
    } else {
        (None, None)
    };

    let hybrid_vless_uuids: HashSet<String> = serde_json::from_str::<serde_json::Value>(awg_raw)
        .ok()
        .and_then(|j| j["devices"].as_array().cloned())
        .map(|devs| {
            devs.into_iter()
                .filter(|d| d["protocol"].as_str() == Some("awg_vless"))
                .filter_map(|d| d["vless_uuid"].as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();

    let default_inbounds = Vec::new();
    let inbounds = cfg["inbounds"].as_array().unwrap_or(&default_inbounds);

    let mut profiles: Vec<VpnProfile> = Vec::new();
    let mut proto_labels: Vec<String> = Vec::new();
    let mut ports: Vec<u16> = Vec::new();

    let push_label_port = |labels: &mut Vec<String>, port_list: &mut Vec<u16>, lbl: &str, p: u16| {
        if !labels.iter().any(|x| x == lbl) {
            labels.push(lbl.to_string());
        }
        if p > 0 && !port_list.contains(&p) {
            port_list.push(p);
        }
    };

    let format_base_name = |proto_label: &str, port: u16| -> String {
        if multi_container_host && port > 0 {
            format!("{} ({})", proto_label, format_host_port(connect_host, port))
        } else {
            format!("{} ({})", proto_label, connect_host)
        }
    };

    for inbound in inbounds {
        let ib_type = inbound["type"].as_str().unwrap_or("");
        if ib_type != "hysteria2" && ib_type != "tuic" && ib_type != "vless" && ib_type != "shadowsocks" && ib_type != "shadowtls" {
            continue;
        }

        if ib_type == "shadowsocks" && inbound["listen"].as_str() == Some("127.0.0.1") {
            continue;
        }

        if ib_type == "shadowtls" {
            let port = inbound["listen_port"].as_u64().unwrap_or(8443) as u16;
            push_label_port(&mut proto_labels, &mut ports, "ShadowTLS v3", port);
            let st_sni = inbound["handshake"]["server"]
                .as_str()
                .unwrap_or("www.microsoft.com")
                .to_string();
            let detour_tag = inbound["detour"].as_str().unwrap_or("ss-in");
            let ss_ib = inbounds.iter().find(|i| i["tag"].as_str() == Some(detour_tag));
            let ss_password = ss_ib
                .and_then(|i| {
                    i["password"].as_str().or_else(|| {
                        i["users"].as_array().and_then(|u| u.first()).and_then(|u| u["password"].as_str())
                    })
                })
                .unwrap_or("")
                .to_string();
            let ss_method = ss_ib
                .and_then(|i| i["method"].as_str())
                .unwrap_or("2022-blake3-aes-128-gcm")
                .to_string();

            if let Some(users) = inbound["users"].as_array() {
                for u in users {
                    let user_name = u["name"].as_str().unwrap_or("neuroveil-user");
                    let st_pass = u["password"].as_str().unwrap_or("").to_string();
                    if st_pass.is_empty() || ss_password.is_empty() {
                        continue;
                    }
                    let is_base = user_name == "neuroveil-user" || user_name == "default";
                    let prof_name = if is_base {
                        format_base_name("ShadowTLS v3", port)
                    } else {
                        user_name.to_string()
                    };
                    let mut prof = VpnProfile {
                        id: Uuid::new_v4().to_string(),
                        name: prof_name,
                        protocol: "shadowtls".to_string(),
                        server: connect_host.to_string(),
                        port,
                        sni: st_sni.clone(),
                        shadowtls_sni: Some(st_sni.clone()),
                        shadowtls_password: Some(st_pass),
                        password: ss_password.clone(),
                        ss_method: Some(ss_method.clone()),
                        up_mbps: 100,
                        down_mbps: 100,
                        tls_fragment: Some(false),
                        pinned_on_pc: if is_base { Some(true) } else { Some(false) },
                        container_id: Some(cid.to_string()),
                        ..Default::default()
                    };
                    prof.uri = build_profile_uri(&prof);
                    profiles.push(prof);
                }
            }
            continue;
        }

        let transport_type = inbound["transport"]["type"].as_str().unwrap_or("");
        let actual_protocol = if ib_type == "vless" && transport_type == "ws" {
            "vless_ws"
        } else if ib_type == "vless" && transport_type == "grpc" {
            "webrtc"
        } else {
            ib_type
        };

        let port = inbound["listen_port"]
            .as_u64()
            .unwrap_or(match actual_protocol {
                "vless" => 443,
                "vless_ws" => 8080,
                "webrtc" => 2053,
                "tuic" => 9443,
                "shadowsocks" => 8388,
                _ => 8443,
            }) as u16;
        let proto_label = match actual_protocol {
            "vless" => "VLESS Reality",
            "vless_ws" => "VLESS WS",
            "webrtc" => "WebRTC",
            "tuic" => "TUIC v5",
            "shadowsocks" => "Shadowsocks",
            _ => "Hysteria 2",
        };
        push_label_port(&mut proto_labels, &mut ports, proto_label, port);

        let sni = inbound["tls"]["server_name"]
            .as_str()
            .unwrap_or(if actual_protocol == "vless" { "www.microsoft.com" } else { "www.bing.com" })
            .to_string();
        let obfs_password = inbound["obfs"]["password"].as_str().map(|s| s.to_string());
        let ws_path = if actual_protocol == "vless_ws" {
            Some(inbound["transport"]["path"].as_str().unwrap_or("/neuroveil-ws").to_string())
        } else if actual_protocol == "webrtc" {
            Some(inbound["transport"]["service_name"].as_str().unwrap_or("neuroveil-webrtc").to_string())
        } else {
            None
        };
        let cdn_host = if actual_protocol == "vless_ws" {
            Some(creds.cdn_domain.clone().filter(|d| !d.trim().is_empty()).unwrap_or_else(|| connect_host.to_string()))
        } else {
            None
        };

        if let Some(users) = inbound["users"].as_array() {
            for u in users {
                let user_name = u["name"].as_str().unwrap_or("neuroveil-user");
                let uuid = u["uuid"].as_str().map(|s| s.to_string());
                let password = if ib_type == "vless" {
                    uuid.clone().unwrap_or_default()
                } else {
                    u["password"].as_str().unwrap_or("").to_string()
                };
                if password.is_empty() {
                    continue;
                }
                if actual_protocol == "vless"
                    && user_name.ends_with(" (Hybrid)")
                    && hybrid_vless_uuids.contains(password.trim())
                {
                    continue;
                }

                let full_label = match actual_protocol {
                    "vless" => "VLESS Reality",
                    "vless_ws" => "Cloudflare CDN WS",
                    "webrtc" => "WebRTC Steganography",
                    "tuic" => "TUIC v5",
                    "shadowsocks" => "Shadowsocks",
                    _ => "Hysteria 2",
                };
                let is_base = user_name == "neuroveil-user"
                    || user_name == "default"
                    || user_name == "neuroveil-ws-user"
                    || user_name == "neuroveil-webrtc-user";
                let prof_name = if is_base {
                    format_base_name(full_label, port)
                } else {
                    user_name.to_string()
                };
                let mut prof = VpnProfile {
                    id: Uuid::new_v4().to_string(),
                    name: prof_name,
                    protocol: actual_protocol.to_string(),
                    server: connect_host.to_string(),
                    port,
                    sni: sni.clone(),
                    insecure: actual_protocol != "vless",
                    password,
                    uuid,
                    obfs_password: obfs_password.clone(),
                    up_mbps: 100,
                    down_mbps: 100,
                    hop_ports: if actual_protocol == "hysteria2" && enable_port_hopping {
                        Some("20000:65000".to_string())
                    } else {
                        None
                    },
                    hop_interval: if actual_protocol == "hysteria2" && enable_port_hopping {
                        Some("30s".to_string())
                    } else {
                        None
                    },
                    reality_public_key: if actual_protocol == "vless" { cached_real_pub.clone() } else { None },
                    reality_short_id: if actual_protocol == "vless" { cached_real_sid.clone() } else { None },
                    reality_flow: if actual_protocol == "vless" { Some("xtls-rprx-vision".to_string()) } else { None },
                    ss_method: if actual_protocol == "shadowsocks" { inbound["method"].as_str().map(|s| s.to_string()) } else { None },
                    ws_path: ws_path.clone(),
                    cdn_host: cdn_host.clone(),
                    pinned_on_pc: if is_base { Some(true) } else { Some(false) },
                    container_id: Some(cid.to_string()),
                    ..Default::default()
                };
                prof.uri = build_profile_uri(&prof);
                profiles.push(prof);
            }
        } else if ib_type == "shadowsocks" {
            let password = inbound["password"].as_str().unwrap_or("").to_string();
            if !password.is_empty() {
                let prof_name = format_base_name("Shadowsocks", port);
                let mut prof = VpnProfile {
                    id: Uuid::new_v4().to_string(),
                    name: prof_name,
                    protocol: "shadowsocks".to_string(),
                    server: connect_host.to_string(),
                    port,
                    sni: sni.clone(),
                    insecure: false,
                    password,
                    up_mbps: 100,
                    down_mbps: 100,
                    ss_method: inbound["method"].as_str().map(|s| s.to_string()),
                    pinned_on_pc: Some(true),
                    container_id: Some(cid.to_string()),
                    ..Default::default()
                };
                prof.uri = build_profile_uri(&prof);
                profiles.push(prof);
            }
        }
    }

    if let Some(endpoints) = cfg["endpoints"].as_array() {
        let awg_json = serde_json::from_str::<serde_json::Value>(awg_raw).ok();
        let awg2_json = serde_json::from_str::<serde_json::Value>(awg2_raw).ok();
        let wg_json = serde_json::from_str::<serde_json::Value>(wg_raw).ok();
        let enigma_json = serde_json::from_str::<serde_json::Value>(enigma_raw).ok();
        let hydra_json = serde_json::from_str::<serde_json::Value>(hydra_raw).ok();

        for ep in endpoints {
            if ep["type"].as_str() == Some("wireguard") {
                let tag = ep["tag"].as_str().unwrap_or("");
                let ep_port = ep["listen_port"].as_u64().unwrap_or(51820) as u16;
                let is_hydra = tag == "hydra-in"
                    || (tag != "awg-in"
                        && tag != "awg2-in"
                        && tag != "wg-in"
                        && tag != "enigma-in"
                        && ep_port > 0
                        && hydra_json
                            .as_ref()
                            .and_then(|j| j["wg_port"].as_u64())
                            .map(|p| p as u16 == ep_port)
                            .unwrap_or(false));
                if is_hydra {
                    let ext_port = hydra_json
                        .as_ref()
                        .and_then(|j| j["external_port"].as_u64())
                        .map(|p| p as u16)
                        .unwrap_or(ep_port);
                    push_label_port(&mut proto_labels, &mut ports, "Hydra v2", ext_port);
                    let server_pub = hydra_json
                        .as_ref()
                        .and_then(|j| j["server_public_key"].as_str())
                        .unwrap_or("")
                        .to_string();
                    let client_priv = hydra_json
                        .as_ref()
                        .and_then(|j| j["client_private_key"].as_str())
                        .unwrap_or("")
                        .to_string();
                    let psk = hydra_json
                        .as_ref()
                        .and_then(|j| j["preshared_key"].as_str())
                        .map(|s| s.to_string());
                    let kb_b64 = hydra_json
                        .as_ref()
                        .and_then(|j| j["keybook_b64"].as_str())
                        .unwrap_or("")
                        .to_string();
                    let h_sni = hydra_json
                        .as_ref()
                        .and_then(|j| j["sni"].as_str())
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or("www.microsoft.com")
                        .to_string();
                    let h_relay = hydra_json
                        .as_ref()
                        .and_then(|j| j["relay_url"].as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty());

                    if let Some(devices) = hydra_json.as_ref().and_then(|j| j["devices"].as_array()) {
                        for d in devices {
                            let peer_name = d["name"].as_str().unwrap_or("Enigma v2 Hydra");
                            let is_base = peer_name == "default" || peer_name == "pc" || peer_name == "neuroveil-user";
                            let prof_name = if is_base {
                                format_base_name("Enigma v2 Hydra", ext_port)
                            } else {
                                peer_name.to_string()
                            };
                            let c_priv = d["client_private_key"].as_str().unwrap_or(&client_priv).to_string();
                            if c_priv.trim().is_empty() {
                                continue;
                            }
                            let raw_addr = d["ip"].as_str().unwrap_or("10.8.8.2/24");
                            let peer_addr = raw_addr.replace("/32", "/24");
                            let peer_addr_v6 = d["ip6"]
                                .as_str()
                                .map(|s| s.trim())
                                .filter(|s| !s.is_empty())
                                .map(|s| s.replace("/128", "/64"));
                            let peer_psk = d["preshared_key"].as_str().map(|s| s.to_string()).or_else(|| psk.clone());
                            let mut prof = VpnProfile {
                                id: Uuid::new_v4().to_string(),
                                name: prof_name,
                                protocol: "enigma_v2".to_string(),
                                server: connect_host.to_string(),
                                port: ext_port,
                                sni: h_sni.clone(),
                                password: c_priv.clone(),
                                awg_private_key: Some(c_priv),
                                awg_public_key: Some(server_pub.clone()),
                                awg_preshared_key: peer_psk,
                                awg_local_address: Some(peer_addr),
                                awg_local_address_v6: peer_addr_v6,
                                enigma_keybook: if kb_b64.is_empty() { None } else { Some(kb_b64.clone()) },
                                hydra_relay_url: h_relay.clone(),
                                hydra_max_chunk_kb: Some(10),
                                hydra_pool_size: Some(6),
                                up_mbps: 100,
                                down_mbps: 100,
                                pinned_on_pc: if is_base { Some(true) } else { Some(false) },
                                container_id: Some(cid.to_string()),
                                ..Default::default()
                            };
                            prof.uri = build_profile_uri(&prof);
                            profiles.push(prof);
                        }
                    } else if let Some(peers) = ep["peers"].as_array() {
                        if !client_priv.trim().is_empty() {
                            for (idx, p) in peers.iter().enumerate() {
                                let is_base = idx == 0;
                                let prof_name = if is_base {
                                    format_base_name("Enigma v2 Hydra", ext_port)
                                } else {
                                    format!("Enigma v2 Hydra Устройство {}", idx + 1)
                                };
                                let raw_addr = p["allowed_ips"].as_array().and_then(|a| a.first()).and_then(|v| v.as_str()).unwrap_or("10.8.8.2/24");
                                let peer_addr = raw_addr.replace("/32", "/24");
                                let peer_addr_v6 = p["allowed_ips"]
                                    .as_array()
                                    .and_then(|a| a.iter().find_map(|v| v.as_str().filter(|s| s.contains(':'))))
                                    .map(|s| s.replace("/128", "/64"));
                                let peer_psk = p["pre_shared_key"].as_str().map(|s| s.to_string()).or_else(|| psk.clone());
                                let mut prof = VpnProfile {
                                    id: Uuid::new_v4().to_string(),
                                    name: prof_name,
                                    protocol: "enigma_v2".to_string(),
                                    server: connect_host.to_string(),
                                    port: ext_port,
                                    sni: h_sni.clone(),
                                    password: client_priv.clone(),
                                    awg_private_key: Some(client_priv.clone()),
                                    awg_public_key: Some(server_pub.clone()),
                                    awg_preshared_key: peer_psk,
                                    awg_local_address: Some(peer_addr),
                                    awg_local_address_v6: peer_addr_v6,
                                    enigma_keybook: if kb_b64.is_empty() { None } else { Some(kb_b64.clone()) },
                                    hydra_relay_url: h_relay.clone(),
                                    hydra_max_chunk_kb: Some(10),
                                    hydra_pool_size: Some(6),
                                    up_mbps: 100,
                                    down_mbps: 100,
                                    pinned_on_pc: if is_base { Some(true) } else { Some(false) },
                                    container_id: Some(cid.to_string()),
                                    ..Default::default()
                                };
                                prof.uri = build_profile_uri(&prof);
                                profiles.push(prof);
                            }
                        }
                    }
                    continue;
                }

                let is_enigma = tag == "enigma-in"
                    || (tag != "awg-in"
                        && tag != "awg2-in"
                        && tag != "wg-in"
                        && tag != "hydra-in"
                        && ep_port > 0
                        && enigma_json
                            .as_ref()
                            .and_then(|j| j["wg_port"].as_u64())
                            .map(|p| p as u16 == ep_port)
                            .unwrap_or(false));
                if is_enigma {
                    let ext_port = enigma_json
                        .as_ref()
                        .and_then(|j| j["external_port"].as_u64())
                        .map(|p| p as u16)
                        .unwrap_or(ep_port);
                    push_label_port(&mut proto_labels, &mut ports, "Enigma v1", ext_port);
                    let server_pub = enigma_json
                        .as_ref()
                        .and_then(|j| j["server_public_key"].as_str())
                        .unwrap_or("")
                        .to_string();
                    let client_priv = enigma_json
                        .as_ref()
                        .and_then(|j| j["client_private_key"].as_str())
                        .unwrap_or("")
                        .to_string();
                    let psk = enigma_json
                        .as_ref()
                        .and_then(|j| j["preshared_key"].as_str())
                        .map(|s| s.to_string());
                    let kb_b64 = enigma_json
                        .as_ref()
                        .and_then(|j| j["keybook_b64"].as_str())
                        .unwrap_or("")
                        .to_string();
                    let default_mimic = enigma_json
                        .as_ref()
                        .and_then(|j| j["mimic"].as_str())
                        .unwrap_or("auto")
                        .to_string();
                    let hop_opt = enigma_json
                        .as_ref()
                        .and_then(|j| j["hop_ports"].as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty());

                    if let Some(devices) = enigma_json.as_ref().and_then(|j| j["devices"].as_array()) {
                        for d in devices {
                            let peer_name = d["name"].as_str().unwrap_or("Enigma v1");
                            let is_base = peer_name == "default" || peer_name == "pc" || peer_name == "neuroveil-user";
                            let prof_name = if is_base {
                                format_base_name("Enigma v1", ext_port)
                            } else {
                                peer_name.to_string()
                            };
                            let c_priv = d["client_private_key"].as_str().unwrap_or(&client_priv).to_string();
                            if c_priv.trim().is_empty() {
                                continue;
                            }
                            let raw_addr = d["ip"].as_str().unwrap_or("10.8.7.2/24");
                            let peer_addr = raw_addr.replace("/32", "/24");
                            let peer_psk = d["preshared_key"].as_str().map(|s| s.to_string()).or_else(|| psk.clone());
                            let dev_mimic = d["mimic"].as_str().unwrap_or(&default_mimic).to_string();
                            let mut prof = VpnProfile {
                                id: Uuid::new_v4().to_string(),
                                name: prof_name,
                                protocol: "enigma".to_string(),
                                server: connect_host.to_string(),
                                port: ext_port,
                                password: c_priv.clone(),
                                awg_private_key: Some(c_priv),
                                awg_public_key: Some(server_pub.clone()),
                                awg_preshared_key: peer_psk,
                                awg_local_address: Some(peer_addr),
                                awg_hop_ports: hop_opt.clone(),
                                hop_ports: hop_opt.clone(),
                                enigma_keybook: if kb_b64.is_empty() { None } else { Some(kb_b64.clone()) },
                                enigma_mimic: Some(dev_mimic),
                                up_mbps: 100,
                                down_mbps: 100,
                                pinned_on_pc: if is_base { Some(true) } else { Some(false) },
                                container_id: Some(cid.to_string()),
                                ..Default::default()
                            };
                            prof.uri = build_profile_uri(&prof);
                            profiles.push(prof);
                        }
                    } else if let Some(peers) = ep["peers"].as_array() {
                        if !client_priv.trim().is_empty() {
                            for (idx, p) in peers.iter().enumerate() {
                                let is_base = idx == 0;
                                let prof_name = if is_base {
                                    format_base_name("Enigma v1", ext_port)
                                } else {
                                    format!("Enigma v1 Устройство {}", idx + 1)
                                };
                                let raw_addr = p["allowed_ips"].as_array().and_then(|a| a.first()).and_then(|v| v.as_str()).unwrap_or("10.8.7.2/24");
                                let peer_addr = raw_addr.replace("/32", "/24");
                                let peer_psk = p["pre_shared_key"].as_str().map(|s| s.to_string()).or_else(|| psk.clone());
                                let mut prof = VpnProfile {
                                    id: Uuid::new_v4().to_string(),
                                    name: prof_name,
                                    protocol: "enigma".to_string(),
                                    server: connect_host.to_string(),
                                    port: ext_port,
                                    password: client_priv.clone(),
                                    awg_private_key: Some(client_priv.clone()),
                                    awg_public_key: Some(server_pub.clone()),
                                    awg_preshared_key: peer_psk,
                                    awg_local_address: Some(peer_addr),
                                    awg_hop_ports: hop_opt.clone(),
                                    hop_ports: hop_opt.clone(),
                                    enigma_keybook: if kb_b64.is_empty() { None } else { Some(kb_b64.clone()) },
                                    enigma_mimic: Some(default_mimic.clone()),
                                    up_mbps: 100,
                                    down_mbps: 100,
                                    pinned_on_pc: if is_base { Some(true) } else { Some(false) },
                                    container_id: Some(cid.to_string()),
                                    ..Default::default()
                                };
                                prof.uri = build_profile_uri(&prof);
                                profiles.push(prof);
                            }
                        }
                    }
                    continue;
                }

                let is_awg2 = tag == "awg2-in" || (awg2_json.is_some() && tag.contains("awg2"));
                let is_plain_wg = !is_awg2 && (tag == "wg-in" || (wg_json.is_some() && tag.contains("wg") && !tag.contains("awg")));
                let is_clean_wg = is_awg2 || is_plain_wg;
                let active_json = if is_awg2 {
                    awg2_json.as_ref()
                } else if is_plain_wg {
                    wg_json.as_ref()
                } else {
                    awg_json.as_ref()
                };
                let proto_str = if is_awg2 {
                    "awg2"
                } else if is_plain_wg {
                    "wireguard"
                } else {
                    "amneziawg"
                };
                let proto_ver: Option<String> = if is_awg2 {
                    Some("2.0".to_string())
                } else if is_plain_wg {
                    None
                } else {
                    Some("3.1".to_string())
                };
                let proto_name = if is_awg2 {
                    "AmneziaWG 2.0"
                } else if is_plain_wg {
                    "WireGuard"
                } else {
                    "Amnezia 3.1"
                };
                let proto_label = if is_awg2 {
                    "AWG 2.0"
                } else if is_plain_wg {
                    "WireGuard"
                } else {
                    "Amnezia 3.1"
                };
                push_label_port(&mut proto_labels, &mut ports, proto_label, ep_port);

                let port = ep_port;
                let server_pub = active_json.and_then(|j| j["server_public_key"].as_str()).unwrap_or("").to_string();
                let client_priv = active_json.and_then(|j| j["client_private_key"].as_str()).unwrap_or("").to_string();
                let psk = active_json.and_then(|j| j["preshared_key"].as_str()).map(|s| s.to_string());
                let hpk = if is_clean_wg { None } else { active_json.and_then(|j| j["header_protection_key"].as_str()).map(|s| s.to_string()) };
                let hop_ports = if is_clean_wg {
                    None
                } else {
                    active_json
                        .and_then(|j| j["hop_ports"].as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                };
                let jc = if is_clean_wg { None } else { ep["jc"].as_u64().map(|v| v as u16).or(Some(4)) };
                let jmin = if is_clean_wg { None } else { ep["jmin"].as_u64().map(|v| v as u16).or(Some(40)) };
                let jmax = if is_clean_wg { None } else { ep["jmax"].as_u64().map(|v| v as u16).or(Some(70)) };
                let s1 = if is_clean_wg { None } else { ep["s1"].as_u64().map(|v| v as u16).or(Some(15)) };
                let s2 = if is_clean_wg { None } else { ep["s2"].as_u64().map(|v| v as u16).or(Some(25)) };
                let s3 = if is_clean_wg { None } else { ep["s3"].as_u64().map(|v| v as u16) };
                let s4 = if is_clean_wg { None } else { ep["s4"].as_u64().map(|v| v as u16) };
                let h1 = if is_clean_wg { None } else { ep["h1"].as_str().map(|s| s.to_string()).or_else(|| ep["h1"].as_u64().map(|u| u.to_string())) };
                let h2 = if is_clean_wg { None } else { ep["h2"].as_str().map(|s| s.to_string()).or_else(|| ep["h2"].as_u64().map(|u| u.to_string())) };
                let h3 = if is_clean_wg { None } else { ep["h3"].as_str().map(|s| s.to_string()).or_else(|| ep["h3"].as_u64().map(|u| u.to_string())) };
                let h4 = if is_clean_wg { None } else { ep["h4"].as_str().map(|s| s.to_string()).or_else(|| ep["h4"].as_u64().map(|u| u.to_string())) };

                if let Some(devices) = active_json.and_then(|j| j["devices"].as_array()) {
                    for d in devices {
                        let peer_name = d["name"].as_str().unwrap_or(proto_name);
                        let is_base = peer_name == "default" || peer_name == "pc" || peer_name == "neuroveil-user";
                        let prof_name = if is_base {
                            format_base_name(proto_name, port)
                        } else {
                            peer_name.to_string()
                        };
                        let c_priv = d["client_private_key"].as_str().unwrap_or(&client_priv).to_string();
                        if c_priv.trim().is_empty() {
                            continue;
                        }
                        let raw_proto = d["protocol"].as_str().unwrap_or(proto_str);
                        let restored_proto = if !is_clean_wg && (raw_proto == "awg_quic" || raw_proto == "awg_vless" || raw_proto == "amneziawg") {
                            raw_proto
                        } else {
                            proto_str
                        };
                        let raw_addr = d["ip"].as_str().unwrap_or(if is_awg2 {
                            "10.8.1.2/24"
                        } else if is_plain_wg {
                            "10.8.2.2/32"
                        } else {
                            "10.8.0.2/32"
                        });
                        let peer_addr = if is_awg2 { raw_addr.replace("/32", "/24") } else { raw_addr.to_string() };
                        let peer_psk = d["preshared_key"].as_str().map(|s| s.to_string()).or_else(|| psk.clone());
                        let mut prof = VpnProfile {
                            id: Uuid::new_v4().to_string(),
                            name: prof_name,
                            protocol: restored_proto.to_string(),
                            server: connect_host.to_string(),
                            port,
                            password: c_priv.clone(),
                            awg_private_key: Some(c_priv),
                            awg_public_key: Some(server_pub.clone()),
                            awg_preshared_key: peer_psk,
                            awg_local_address: Some(peer_addr),
                            awg_version: proto_ver.clone(),
                            awg_header_protection_key: hpk.clone(),
                            awg_jc: jc,
                            awg_jmin: jmin,
                            awg_jmax: jmax,
                            awg_s1: s1,
                            awg_s2: s2,
                            awg_s3: s3,
                            awg_s4: s4,
                            awg_h1: h1.clone(),
                            awg_h2: h2.clone(),
                            awg_h3: h3.clone(),
                            awg_h4: h4.clone(),
                            awg_rekey_after_time: if is_clean_wg { None } else { active_json.and_then(|j| j["rekey_after_time"].as_str()).map(|s| s.to_string()) },
                            awg_rekey_timeout: if is_clean_wg { None } else { active_json.and_then(|j| j["rekey_timeout"].as_str()).map(|s| s.to_string()) },
                            awg_reject_after_time: if is_clean_wg { None } else { active_json.and_then(|j| j["reject_after_time"].as_str()).map(|s| s.to_string()) },
                            awg_keepalive_timeout: if is_clean_wg { None } else { active_json.and_then(|j| j["keepalive_timeout"].as_str()).map(|s| s.to_string()) },
                            awg_max_handshake_attempts: if is_clean_wg { None } else { active_json.and_then(|j| j["max_handshake_attempts"].as_str()).map(|s| s.to_string()) },
                            awg_random_trailers: if is_clean_wg { None } else { active_json.and_then(|j| j["random_trailers"].as_bool()) },
                            awg_disable_cookies: if is_clean_wg { None } else { active_json.and_then(|j| j["disable_cookies"].as_bool()) },
                            awg_persistent_keepalive: if is_awg2 {
                                None
                            } else if is_plain_wg {
                                Some("25".to_string())
                            } else {
                                active_json.and_then(|j| j["persistent_keepalive"].as_str()).map(|s| s.to_string())
                            },
                            awg_hop_ports: hop_ports.clone(),
                            awg_port_probing: Some(!is_clean_wg && hop_ports.is_some()),
                            pinned_on_pc: if is_base { Some(true) } else { Some(false) },
                            container_id: Some(cid.to_string()),
                            ..Default::default()
                        };
                        if restored_proto == "awg_vless" {
                            prof.vless_port = d["vless_port"].as_u64().map(|v| v as u16);
                            prof.sni = d["vless_sni"].as_str().unwrap_or("").to_string();
                            prof.uuid = d["vless_uuid"].as_str().map(|s| s.to_string());
                            prof.reality_public_key = cached_real_pub.clone();
                            prof.reality_short_id = cached_real_sid.clone();
                            if prof.uuid.is_some() {
                                prof.reality_flow = Some("xtls-rprx-vision".to_string());
                            }
                        }
                        prof.uri = build_profile_uri(&prof);
                        profiles.push(prof);
                    }
                } else if let Some(peers) = ep["peers"].as_array() {
                    if !client_priv.trim().is_empty() {
                        for (idx, p) in peers.iter().enumerate() {
                            let is_base = idx == 0;
                            let peer_name = if is_base {
                                proto_name.to_string()
                            } else {
                                format!("{} Устройство {}", proto_name, idx + 1)
                            };
                            let prof_name = if is_base {
                                format_base_name(proto_name, port)
                            } else {
                                peer_name
                            };
                            let default_ip = if is_awg2 {
                                "10.8.1.2/24"
                            } else if is_plain_wg {
                                "10.8.2.2/32"
                            } else {
                                "10.8.0.2/32"
                            };
                            let raw_addr = p["allowed_ips"].as_array().and_then(|a| a.first()).and_then(|v| v.as_str()).unwrap_or(default_ip);
                            let peer_addr = if is_awg2 { raw_addr.replace("/32", "/24") } else { raw_addr.to_string() };
                            let peer_psk = p["pre_shared_key"].as_str().map(|s| s.to_string()).or_else(|| psk.clone());
                            let mut prof = VpnProfile {
                                id: Uuid::new_v4().to_string(),
                                name: prof_name,
                                protocol: proto_str.to_string(),
                                server: connect_host.to_string(),
                                port,
                                password: client_priv.clone(),
                                awg_private_key: Some(client_priv.clone()),
                                awg_public_key: Some(server_pub.clone()),
                                awg_preshared_key: peer_psk,
                                awg_local_address: Some(peer_addr),
                                awg_version: proto_ver.clone(),
                                awg_header_protection_key: hpk.clone(),
                                awg_jc: jc,
                                awg_jmin: jmin,
                                awg_jmax: jmax,
                                awg_s1: s1,
                                awg_s2: s2,
                                awg_s3: s3,
                                awg_s4: s4,
                                awg_h1: h1.clone(),
                                awg_h2: h2.clone(),
                                awg_h3: h3.clone(),
                                awg_h4: h4.clone(),
                                awg_rekey_after_time: if is_clean_wg { None } else { active_json.and_then(|j| j["rekey_after_time"].as_str()).map(|s| s.to_string()) },
                                awg_rekey_timeout: if is_clean_wg { None } else { active_json.and_then(|j| j["rekey_timeout"].as_str()).map(|s| s.to_string()) },
                                awg_reject_after_time: if is_clean_wg { None } else { active_json.and_then(|j| j["reject_after_time"].as_str()).map(|s| s.to_string()) },
                                awg_keepalive_timeout: if is_clean_wg { None } else { active_json.and_then(|j| j["keepalive_timeout"].as_str()).map(|s| s.to_string()) },
                                awg_max_handshake_attempts: if is_clean_wg { None } else { active_json.and_then(|j| j["max_handshake_attempts"].as_str()).map(|s| s.to_string()) },
                                awg_random_trailers: if is_clean_wg { None } else { active_json.and_then(|j| j["random_trailers"].as_bool()) },
                                awg_disable_cookies: if is_clean_wg { None } else { active_json.and_then(|j| j["disable_cookies"].as_bool()) },
                                awg_persistent_keepalive: if is_awg2 {
                                    None
                                } else if is_plain_wg {
                                    Some("25".to_string())
                                } else {
                                    active_json.and_then(|j| j["persistent_keepalive"].as_str()).map(|s| s.to_string())
                                },
                                awg_hop_ports: hop_ports.clone(),
                                awg_port_probing: Some(!is_clean_wg && hop_ports.is_some()),
                                pinned_on_pc: if is_base { Some(true) } else { Some(false) },
                                container_id: Some(cid.to_string()),
                                ..Default::default()
                            };
                            prof.uri = build_profile_uri(&prof);
                            profiles.push(prof);
                        }
                    }
                }
            }
        }
    }

    (profiles, proto_labels, ports)
}

fn build_vps_antisleep_install_cmd() -> &'static str {
    r#"
cat << 'EOF_AS_SYSCTL' > /etc/sysctl.d/99-neuroveil-antisleep.conf
vm.swappiness = 1
net.ipv4.tcp_keepalive_time = 60
net.ipv4.tcp_keepalive_intvl = 15
net.ipv4.tcp_keepalive_probes = 5
net.ipv4.neigh.default.gc_stale_time = 120
EOF_AS_SYSCTL
sysctl -p /etc/sysctl.d/99-neuroveil-antisleep.conf >/dev/null 2>&1 || true
sysctl -w net.netfilter.nf_conntrack_udp_timeout=120 >/dev/null 2>&1 || true
sysctl -w net.netfilter.nf_conntrack_udp_timeout_stream=180 >/dev/null 2>&1 || true

cat << 'EOF_AS_SH' > /usr/local/bin/neuroveil-antisleep.sh
#!/bin/sh
# NeuroVeil VPN Lightweight VPS Anti-Sleep Keepalive
# Keeps vNIC/ARP, hosting UDP/conntrack tables and sing-box pages warm without log noise.
while true; do
    GW=$(ip -4 route show default 2>/dev/null | awk '{print $3; exit}')
    if [ -n "$GW" ]; then
        ping -c 1 -W 1 -s 16 "$GW" >/dev/null 2>&1 || true
    fi
    ping -c 1 -W 1 -s 16 1.1.1.1 >/dev/null 2>&1 || true
    if command -v timeout >/dev/null 2>&1 && command -v bash >/dev/null 2>&1; then
        timeout 1 bash -c 'printf "\x00" > /dev/udp/1.1.1.1/53' >/dev/null 2>&1 || true
    fi
    for pid in $(pidof sing-box 2>/dev/null || pgrep -x sing-box 2>/dev/null || true); do
        if [ -w "/proc/$pid/oom_score_adj" ]; then
            printf '%s\n' '-900' > "/proc/$pid/oom_score_adj" 2>/dev/null || true
        fi
        cat "/proc/$pid/statm" >/dev/null 2>&1 || true
    done
    sleep 35
done
EOF_AS_SH
chmod 755 /usr/local/bin/neuroveil-antisleep.sh

if command -v systemctl >/dev/null 2>&1 && [ -d /run/systemd/system ]; then
    cat << 'EOF_AS_SVC' > /etc/systemd/system/neuroveil-antisleep.service
[Unit]
Description=NeuroVeil VPN Lightweight Anti-Sleep Keepalive
After=network.target network-online.target

[Service]
Type=simple
ExecStart=/bin/sh /usr/local/bin/neuroveil-antisleep.sh
Restart=always
RestartSec=5
OOMScoreAdjust=-900
Nice=10

[Install]
WantedBy=multi-user.target
EOF_AS_SVC
    systemctl daemon-reload >/dev/null 2>&1 || true
    systemctl enable neuroveil-antisleep.service >/dev/null 2>&1 || true
    systemctl restart neuroveil-antisleep.service >/dev/null 2>&1 || true
    if [ "$(systemctl is-active neuroveil-antisleep.service 2>/dev/null || echo inactive)" = "active" ]; then
        echo "ANTISLEEP_ACTIVE"
    else
        echo "ANTISLEEP_FAILED"
    fi
else
    if [ -f /var/run/neuroveil-antisleep.pid ]; then
        kill "$(cat /var/run/neuroveil-antisleep.pid 2>/dev/null)" >/dev/null 2>&1 || true
    fi
    nohup /bin/sh /usr/local/bin/neuroveil-antisleep.sh >/dev/null 2>&1 &
    echo $! > /var/run/neuroveil-antisleep.pid
    echo "ANTISLEEP_ACTIVE"
fi
"#
}

fn build_vps_antisleep_remove_cmd() -> &'static str {
    r#"
if command -v systemctl >/dev/null 2>&1 && [ -d /run/systemd/system ]; then
    systemctl stop neuroveil-antisleep.service >/dev/null 2>&1 || true
    systemctl disable neuroveil-antisleep.service >/dev/null 2>&1 || true
    rm -f /etc/systemd/system/neuroveil-antisleep.service
    systemctl daemon-reload >/dev/null 2>&1 || true
fi
if [ -f /var/run/neuroveil-antisleep.pid ]; then
    kill "$(cat /var/run/neuroveil-antisleep.pid 2>/dev/null)" >/dev/null 2>&1 || true
    rm -f /var/run/neuroveil-antisleep.pid
fi
rm -f /usr/local/bin/neuroveil-antisleep.sh
rm -f /etc/sysctl.d/99-neuroveil-antisleep.conf
echo "ANTISLEEP_OFF"
"#
}

pub async fn set_vps_antisleep(
    app: &AppHandle,
    creds: &VpsCredentials,
    enable: bool,
) -> Result<bool, String> {
    emit_log(
        app,
        if enable {
            "Установка и запуск лёгкого фонового анти-слипа на VPS..."
        } else {
            "Отключение и удаление фонового анти-слипа на VPS..."
        },
    );
    let sess = connect_ssh(app, creds).await?;
    let cmd = if enable {
        build_vps_antisleep_install_cmd()
    } else {
        build_vps_antisleep_remove_cmd()
    };
    let (code, out) = run_remote_cmd(&sess, cmd).await?;
    let _ = sess
        .disconnect(russh::Disconnect::ByApplication, "done", "en")
        .await;

    if enable {
        if !out.contains("ANTISLEEP_ACTIVE") {
            return Err(format!("Не удалось запустить службу анти-слипа на VPS (code {}): {}", code, out.trim()));
        }
        emit_log(
            app,
            "Анти-слип VPS успешно включён (ARP/UDP keepalive 35с + защита sing-box от swap).",
        );
        Ok(true)
    } else {
        emit_log(app, "Анти-слип VPS отключён.");
        Ok(false)
    }
}

const DEFAULT_REGIONAL_DOMAIN_SUFFIXES: &[&str] = &[
    ".ru",
    ".xn--p1ai",
    ".su",
    "vk.com",
    "vk.me",
    "vk.cc",
    "vkuservideo.net",
    "vkusercdn.net",
    "vk-cdn.net",
    "userapi.com",
    "mycdn.me",
    "yandex.net",
    "yandex.com",
    "yandex.by",
    "yandex.kz",
    "yastatic.net",
    "yandexcloud.net",
    "wbstatic.net",
    "wildberries.by",
    "ozon.com",
    "ozonusercontent.com",
    "avito.st",
    "2gis.com",
    "sberbank.com",
    "tinkoff.com",
    "gosuslugi.com",
    "rt.com",
];

fn sanitize_filter_domain_entry(raw: &str) -> Option<String> {
    let mut s = raw.trim().to_ascii_lowercase();
    if s.is_empty() || s.starts_with('#') {
        return None;
    }
    if let Some(rest) = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://")) {
        s = rest.to_string();
    }
    if let Some((host_part, _)) = s.split_once('/') {
        s = host_part.to_string();
    }
    if let Some((host_part, _)) = s.split_once(':') {
        s = host_part.to_string();
    }
    let clean = s.trim().trim_start_matches("*.").trim_start_matches('.').trim_end_matches('.').to_string();
    if clean.is_empty() || clean.len() > 253 {
        return None;
    }
    if !clean.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_') {
        return None;
    }
    Some(clean)
}

fn sanitize_filter_domains(raw_list: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for item in raw_list {
        for part in item.split(|c: char| c == '\n' || c == '\r' || c == ',' || c == ';' || c.is_whitespace()) {
            if let Some(d) = sanitize_filter_domain_entry(part) {
                if seen.insert(d.clone()) {
                    out.push(d);
                }
            }
        }
    }
    out
}

fn sanitize_filter_ip_cidr(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() || s.starts_with('#') {
        return None;
    }
    if let Some((ip_part, mask_part)) = s.split_once('/') {
        let ip: std::net::IpAddr = ip_part.trim().parse().ok()?;
        let prefix: u8 = mask_part.trim().parse().ok()?;
        let max_prefix = if ip.is_ipv4() { 32 } else { 128 };
        if prefix > max_prefix {
            return None;
        }
        Some(format!("{}/{}", ip, prefix))
    } else {
        let ip: std::net::IpAddr = s.parse().ok()?;
        let prefix = if ip.is_ipv4() { 32 } else { 128 };
        Some(format!("{}/{}", ip, prefix))
    }
}

fn sanitize_filter_ips(raw_list: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for item in raw_list {
        for part in item.split(|c: char| c == '\n' || c == '\r' || c == ',' || c == ';' || c.is_whitespace()) {
            if let Some(cidr) = sanitize_filter_ip_cidr(part) {
                if seen.insert(cidr.clone()) {
                    out.push(cidr);
                }
            }
        }
    }
    out
}

fn sanitize_traffic_filter_config(cfg: &VpsTrafficFilterConfig) -> VpsTrafficFilterConfig {
    VpsTrafficFilterConfig {
        enabled: cfg.enabled,
        enable_kernel_ipset: cfg.enable_kernel_ipset,
        enable_geoip: cfg.enable_geoip,
        enable_domains: cfg.enable_domains,
        allow_domains: sanitize_filter_domains(&cfg.allow_domains),
        allow_ips: sanitize_filter_ips(&cfg.allow_ips),
        custom_block_domains: sanitize_filter_domains(&cfg.custom_block_domains),
        custom_block_ips: sanitize_filter_ips(&cfg.custom_block_ips),
    }
}

fn domain_matches_suffix_list(domain: &str, list: &[String]) -> bool {
    let h = domain.trim().trim_end_matches('.').to_ascii_lowercase();
    if h.is_empty() {
        return false;
    }
    list.iter().any(|item| {
        let d = item.trim().trim_start_matches('.').trim_end_matches('.').to_ascii_lowercase();
        !d.is_empty() && (h == d || h.ends_with(&format!(".{}", d)))
    })
}

fn domain_matches_default_regional(domain: &str) -> bool {
    let h = domain.trim().trim_end_matches('.').to_ascii_lowercase();
    if h.is_empty() {
        return false;
    }
    DEFAULT_REGIONAL_DOMAIN_SUFFIXES.iter().any(|item| {
        let d = item.trim_start_matches('.');
        h == d || h.ends_with(&format!(".{}", d))
    })
}

fn patch_singbox_config_traffic_filter(
    cfg: &mut serde_json::Value,
    filter: &VpsTrafficFilterConfig,
    srs_path: Option<&str>,
) {
    let Some(root) = cfg.as_object_mut() else {
        return;
    };

    let route_val = root
        .entry("route".to_string())
        .or_insert_with(|| json!({ "rules": [], "final": "direct" }));
    let Some(route_obj) = route_val.as_object_mut() else {
        return;
    };

    if !route_obj.contains_key("final") {
        route_obj.insert("final".to_string(), json!("direct"));
    }

    // 1. Clean any previously injected NeuroVeil filter rules (both legacy and inline rule_set tags)
    let mut existing_rules: Vec<serde_json::Value> = route_obj
        .get("rules")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    existing_rules.retain(|r| {
        let has_managed_rs = r
            .get("rule_set")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter().any(|x| {
                    x.as_str()
                        .map(|s| s == "geoip-ru" || s.starts_with("nv-filter-"))
                        .unwrap_or(false)
                })
            })
            .unwrap_or(false);
        if has_managed_rs {
            return false;
        }
        let action = r.get("action").and_then(|v| v.as_str()).unwrap_or("");
        if action == "reject" {
            let is_legacy_domain = r
                .get("domain_suffix")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().any(|x| x.as_str() == Some(".xn--p1ai")))
                .unwrap_or(false);
            if is_legacy_domain {
                return false;
            }
        }
        if action == "sniff" && r.get("timeout").and_then(|v| v.as_str()) == Some("100ms") {
            return false;
        }
        if action == "resolve" && r.as_object().map(|o| o.len() == 1).unwrap_or(false) {
            return false;
        }
        true
    });

    // 2. Clean any previously injected managed rule_sets
    let mut existing_sets: Vec<serde_json::Value> = route_obj
        .get("rule_set")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    existing_sets.retain(|rs| {
        rs.get("tag")
            .and_then(|v| v.as_str())
            .map(|tag| tag != "geoip-ru" && !tag.starts_with("nv-filter-"))
            .unwrap_or(true)
    });

    if filter.enabled {
        let mut prefix_rules: Vec<serde_json::Value> = vec![json!({
            "action": "sniff",
            "timeout": "100ms"
        })];

        // A. Domain exceptions (route direct BEFORE any domain/IP reject)
        if !filter.allow_domains.is_empty() {
            prefix_rules.push(json!({
                "rule_set": ["nv-filter-allow-domains"],
                "outbound": "direct"
            }));
            existing_sets.push(json!({
                "type": "inline",
                "tag": "nv-filter-allow-domains",
                "rules": [{ "domain_suffix": filter.allow_domains }]
            }));
        }

        // B. Domain blocks (default regional domains + custom blocked domains)
        let mut block_domains: Vec<String> = Vec::new();
        if filter.enable_domains {
            block_domains.extend(DEFAULT_REGIONAL_DOMAIN_SUFFIXES.iter().map(|s| s.to_string()));
        }
        for cd in &filter.custom_block_domains {
            if !block_domains.iter().any(|x| x.eq_ignore_ascii_case(cd)) {
                block_domains.push(cd.clone());
            }
        }
        if !block_domains.is_empty() {
            prefix_rules.push(json!({
                "rule_set": ["nv-filter-block-domains"],
                "action": "reject"
            }));
            existing_sets.push(json!({
                "type": "inline",
                "tag": "nv-filter-block-domains",
                "rules": [{ "domain_suffix": block_domains }]
            }));
        }

        // C. Resolve domains before IP/GeoIP matching
        let need_ip_phase = (filter.enable_geoip && srs_path.is_some())
            || !filter.allow_ips.is_empty()
            || !filter.custom_block_ips.is_empty();
        if need_ip_phase {
            prefix_rules.push(json!({ "action": "resolve" }));
        }

        // D. IP/CIDR exceptions (route direct BEFORE GeoIP & custom IP reject)
        if !filter.allow_ips.is_empty() {
            prefix_rules.push(json!({
                "rule_set": ["nv-filter-allow-ips"],
                "outbound": "direct"
            }));
            existing_sets.push(json!({
                "type": "inline",
                "tag": "nv-filter-allow-ips",
                "rules": [{ "ip_cidr": filter.allow_ips }]
            }));
        }

        // E. Custom IP/CIDR blocks
        if !filter.custom_block_ips.is_empty() {
            prefix_rules.push(json!({
                "rule_set": ["nv-filter-block-ips"],
                "action": "reject"
            }));
            existing_sets.push(json!({
                "type": "inline",
                "tag": "nv-filter-block-ips",
                "rules": [{ "ip_cidr": filter.custom_block_ips }]
            }));
        }

        // F. GeoIP binary rule_set
        if filter.enable_geoip {
            if let Some(p) = srs_path {
                prefix_rules.push(json!({
                    "rule_set": ["geoip-ru"],
                    "action": "reject"
                }));
                existing_sets.push(json!({
                    "type": "local",
                    "tag": "geoip-ru",
                    "format": "binary",
                    "path": p
                }));
            }
        }

        prefix_rules.extend(existing_rules);
        route_obj.insert("rules".to_string(), serde_json::Value::Array(prefix_rules));
        if !existing_sets.is_empty() {
            route_obj.insert("rule_set".to_string(), serde_json::Value::Array(existing_sets));
        } else {
            route_obj.remove("rule_set");
        }
    } else {
        route_obj.insert("rules".to_string(), serde_json::Value::Array(existing_rules));
        if existing_sets.is_empty() {
            route_obj.remove("rule_set");
        } else {
            route_obj.insert("rule_set".to_string(), serde_json::Value::Array(existing_sets));
        }
    }
}

async fn apply_vps_ufw_on_session(
    app: &AppHandle,
    sess: &Handle<SshClientHandler>,
    ssh_port: u16,
    enable: bool,
) -> Result<bool, String> {
    if !enable {
        let (_, out) = run_remote_cmd(
            sess,
            "if command -v ufw >/dev/null 2>&1; then ufw --force disable >/dev/null 2>&1 || true; fi; echo UFW_DISABLED",
        )
        .await?;
        let _ = out;
        emit_log(app, "Фаервол UFW на VPS отключён.");
        return Ok(false);
    }

    let mut ssh_ports: std::collections::BTreeSet<u16> = std::collections::BTreeSet::new();
    ssh_ports.insert(if ssh_port == 0 { 22 } else { ssh_port });
    let mut tcp_ports: std::collections::BTreeSet<u16> = std::collections::BTreeSet::new();
    let mut udp_ports: std::collections::BTreeSet<u16> = std::collections::BTreeSet::new();
    let mut has_hopping = false;
    let mut has_dns_hop = false;

    // Detect live sshd & hydra_srv listening ports + NAT port-hopping redirects
    let (_, probe_out) = run_remote_cmd(
        sess,
        r#"
echo "===SSHD==="
ss -tlpnH 2>/dev/null | grep -iE 'sshd|dropbear' | awk '{print $4}' | rev | cut -d: -f1 | rev | grep -E '^[0-9]+$' | sort -un || true
echo "===HYDRA==="
ss -tlpnH 2>/dev/null | grep -i 'hydra' | awk '{print $4}' | rev | cut -d: -f1 | rev | grep -E '^[0-9]+$' | sort -un || true
echo "===NAT==="
iptables -t nat -S PREROUTING 2>/dev/null || true
echo "===DIRS==="
[ -f /etc/sing-box/config.json ] && echo "/etc/sing-box"
for d in /opt/neuroveil/containers/*; do [ -f "$d/config.json" ] && echo "$d"; done 2>/dev/null || true
"#,
    )
    .await
    .unwrap_or((0, String::new()));

    let mut section = "";
    let mut cfg_dirs: Vec<String> = Vec::new();
    for line in probe_out.lines() {
        let t = line.trim();
        if t == "===SSHD===" || t == "===HYDRA===" || t == "===NAT===" || t == "===DIRS===" {
            section = t;
            continue;
        }
        if t.is_empty() {
            continue;
        }
        match section {
            "===SSHD===" => {
                if let Ok(p) = t.parse::<u16>() {
                    if p > 0 {
                        ssh_ports.insert(p);
                    }
                }
            }
            "===HYDRA===" => {
                if let Ok(p) = t.parse::<u16>() {
                    if p > 0 {
                        tcp_ports.insert(p);
                    }
                }
            }
            "===NAT===" => {
                if t.contains("20000:65000") {
                    has_hopping = true;
                }
                if t.contains("--dport 53 ") || t.ends_with("--dport 53") {
                    has_dns_hop = true;
                }
            }
            "===DIRS===" => {
                cfg_dirs.push(t.to_string());
            }
            _ => {}
        }
    }

    // Parse every NeuroVeil container config & metadata to collect exact VPN ports
    for dir in &cfg_dirs {
        let (_, cfg_raw) = run_remote_cmd(sess, &format!("cat \"{}/config.json\" 2>/dev/null || true", dir))
            .await
            .unwrap_or((1, String::new()));
        let (_, meta_raw) = run_remote_cmd(sess, &format!("cat \"{}/meta.json\" 2>/dev/null || true", dir))
            .await
            .unwrap_or((1, String::new()));
        let (_, enigma_raw) = run_remote_cmd(sess, &format!("cat \"{}/enigma.json\" 2>/dev/null || true", dir))
            .await
            .unwrap_or((1, String::new()));
        let (_, hydra_raw) = run_remote_cmd(sess, &format!("cat \"{}/hydra.json\" 2>/dev/null || true", dir))
            .await
            .unwrap_or((1, String::new()));
        let (_, veil_raw) = run_remote_cmd(sess, &format!("cat \"{}/veil.json\" 2>/dev/null || true", dir))
            .await
            .unwrap_or((1, String::new()));
        let (_, obscure_raw) = run_remote_cmd(sess, &format!("cat \"{}/obscure.json\" 2>/dev/null || true", dir))
            .await
            .unwrap_or((1, String::new()));

        if let Ok(cfg) = serde_json::from_str::<serde_json::Value>(&cfg_raw) {
            if let Some(inbounds) = cfg.get("inbounds").and_then(|v| v.as_array()) {
                for ib in inbounds {
                    let typ = ib.get("type").and_then(|v| v.as_str()).unwrap_or("");
                    let port = ib.get("listen_port").and_then(|v| v.as_u64()).unwrap_or(0) as u16;
                    if port == 0 {
                        continue;
                    }
                    match typ {
                        "hysteria2" | "tuic" => {
                            udp_ports.insert(port);
                        }
                        "shadowsocks" => {
                            tcp_ports.insert(port);
                            udp_ports.insert(port);
                        }
                        _ => {
                            tcp_ports.insert(port);
                        }
                    }
                }
            }
            if let Some(endpoints) = cfg.get("endpoints").and_then(|v| v.as_array()) {
                for ep in endpoints {
                    let tag = ep.get("tag").and_then(|v| v.as_str()).unwrap_or("");
                    // Internal loopback WG endpoints for Enigma/Hydra must NOT be exposed externally
                    if tag == "enigma-in" || tag == "hydra-in" {
                        continue;
                    }
                    let port = ep.get("listen_port").and_then(|v| v.as_u64()).unwrap_or(0) as u16;
                    if port > 0 {
                        udp_ports.insert(port);
                    }
                }
            }
        }
        if let Ok(meta) = serde_json::from_str::<serde_json::Value>(&meta_raw) {
            if meta.get("enable_port_hopping").and_then(|v| v.as_bool()).unwrap_or(false) {
                has_hopping = true;
            }
            if let Some(ep) = meta.get("enigma_port").and_then(|v| v.as_u64()) {
                if ep > 0 && meta.get("has_enigma").and_then(|v| v.as_bool()).unwrap_or(false) {
                    udp_ports.insert(ep as u16);
                }
            }
            if let Some(hp) = meta.get("hydra_port").and_then(|v| v.as_u64()) {
                if hp > 0 && meta.get("has_hydra").and_then(|v| v.as_bool()).unwrap_or(false) {
                    tcp_ports.insert(hp as u16);
                }
            }
            if let Some(vp) = meta.get("veil_port").and_then(|v| v.as_u64()) {
                if vp > 0 && meta.get("has_veil").and_then(|v| v.as_bool()).unwrap_or(false) {
                    tcp_ports.insert(vp as u16);
                    udp_ports.insert(vp as u16);
                }
            }
            if let Some(op) = meta.get("obscure_port").and_then(|v| v.as_u64()) {
                if op > 0 && meta.get("has_obscure").and_then(|v| v.as_bool()).unwrap_or(false) {
                    tcp_ports.insert(op as u16);
                }
            }
        }
        if let Ok(ej) = serde_json::from_str::<serde_json::Value>(&enigma_raw) {
            if let Some(p) = ej.get("external_port").and_then(|v| v.as_u64()) {
                if p > 0 {
                    udp_ports.insert(p as u16);
                }
            }
        }
        if let Ok(hj) = serde_json::from_str::<serde_json::Value>(&hydra_raw) {
            if let Some(p) = hj.get("external_port").and_then(|v| v.as_u64()) {
                if p > 0 {
                    tcp_ports.insert(p as u16);
                }
            }
        }
        if let Ok(vj) = serde_json::from_str::<serde_json::Value>(&veil_raw) {
            if let Some(p) = vj.get("port").and_then(|v| v.as_u64()) {
                if p > 0 {
                    tcp_ports.insert(p as u16);
                    udp_ports.insert(p as u16);
                }
            }
        }
        if let Ok(oj) = serde_json::from_str::<serde_json::Value>(&obscure_raw) {
            if let Some(p) = oj.get("port").and_then(|v| v.as_u64()) {
                if p > 0 {
                    tcp_ports.insert(p as u16);
                }
            }
        }
    }

    let mut rules_script = String::new();
    for p in &ssh_ports {
        rules_script.push_str(&format!("ufw allow {}/tcp comment 'NeuroVeil SSH' >/dev/null 2>&1\n", p));
    }
    for p in &tcp_ports {
        if !ssh_ports.contains(p) {
            rules_script.push_str(&format!("ufw allow {}/tcp comment 'NeuroVeil VPN' >/dev/null 2>&1\n", p));
        }
    }
    for p in &udp_ports {
        rules_script.push_str(&format!("ufw allow {}/udp comment 'NeuroVeil VPN' >/dev/null 2>&1\n", p));
    }
    if has_hopping {
        rules_script.push_str("ufw allow 20000:65000/udp comment 'NeuroVeil Hopping' >/dev/null 2>&1\n");
    }
    if has_dns_hop {
        rules_script.push_str("ufw allow 53/udp comment 'NeuroVeil Hopping DNS' >/dev/null 2>&1\n");
    }

    let apply_cmd = format!(
        r#"set -e
if ! command -v ufw >/dev/null 2>&1; then
    if command -v apt-get >/dev/null 2>&1; then
        export DEBIAN_FRONTEND=noninteractive
        apt-get update -qq >/dev/null 2>&1 || true
        apt-get install -y -qq ufw >/dev/null 2>&1 || true
    elif command -v dnf >/dev/null 2>&1; then
        dnf install -y -q ufw >/dev/null 2>&1 || true
    elif command -v yum >/dev/null 2>&1; then
        yum install -y -q ufw >/dev/null 2>&1 || true
    fi
fi
if ! command -v ufw >/dev/null 2>&1; then
    echo "ERR_NO_UFW"
    exit 1
fi

if [ -f /etc/default/ufw ]; then
    sed -i 's/^DEFAULT_FORWARD_POLICY=.*/DEFAULT_FORWARD_POLICY="ACCEPT"/' /etc/default/ufw || true
    sed -i 's/^IPV6=.*/IPV6=yes/' /etc/default/ufw || true
fi

ufw --force reset >/dev/null 2>&1 || true
ufw default deny incoming >/dev/null 2>&1
ufw default allow outgoing >/dev/null 2>&1
ufw default allow routed >/dev/null 2>&1 || true
{rules_script}
ufw --force enable >/dev/null 2>&1
if [ -f /opt/neuroveil/block_ru.enabled ] && [ -x /usr/local/bin/neuroveil-block-ru.sh ]; then
    /usr/local/bin/neuroveil-block-ru.sh apply >/dev/null 2>&1 || true
fi
if ufw status 2>/dev/null | head -n 1 | grep -qi "active"; then
    echo "UFW_ACTIVE"
else
    echo "ERR_UFW_INACTIVE"
    ufw status 2>&1 || true
    exit 1
fi
"#,
        rules_script = rules_script
    );

    let (code, out) = run_remote_cmd(sess, &apply_cmd).await?;
    if code != 0 || !out.contains("UFW_ACTIVE") {
        return Err(format!("Не удалось включить фаервол UFW на VPS (code {}): {}", code, out.trim()));
    }

    let ssh_list: Vec<String> = ssh_ports.iter().map(|p| p.to_string()).collect();
    let tcp_list: Vec<String> = tcp_ports.iter().map(|p| p.to_string()).collect();
    let udp_list: Vec<String> = udp_ports.iter().map(|p| p.to_string()).collect();
    emit_log(
        app,
        &format!(
            "Фаервол UFW активирован (default deny incoming). Открыто: SSH [{}], TCP [{}], UDP [{}]{}.",
            ssh_list.join(", "),
            if tcp_list.is_empty() { "—".to_string() } else { tcp_list.join(", ") },
            if udp_list.is_empty() { "—".to_string() } else { udp_list.join(", ") },
            if has_hopping { " + Port Hopping 20000:65000/udp" } else { "" }
        ),
    );
    Ok(true)
}

pub async fn set_vps_ufw(
    app: &AppHandle,
    creds: &VpsCredentials,
    enable: bool,
) -> Result<bool, String> {
    emit_log(
        app,
        if enable {
            "Настройка и включение автоматического фаервола UFW на VPS..."
        } else {
            "Отключение фаервола UFW на VPS..."
        },
    );
    let sess = connect_ssh(app, creds).await?;
    let res = apply_vps_ufw_on_session(app, &sess, creds.ssh_port, enable).await;
    let _ = sess
        .disconnect(russh::Disconnect::ByApplication, "done", "en")
        .await;
    res
}

fn build_kernel_block_ru_script() -> &'static str {
    r#"#!/bin/sh
set -e

ACTION="${1:-apply}"
ZONE_DIR="/opt/neuroveil"
ZONE_V4="$ZONE_DIR/ru-ipv4.zone"
ZONE_V6="$ZONE_DIR/ru-ipv6.zone"
ALLOW_IPS="$ZONE_DIR/allow-ips.list"
ALLOW_DOMAINS="$ZONE_DIR/allow-domains.list"
CUSTOM_BLOCK_IPS="$ZONE_DIR/custom-block-ips.list"
CUSTOM_BLOCK_DOMAINS="$ZONE_DIR/custom-block-domains.list"

SET_V4="neuroveil_ru"
SET_V4_TMP="neuroveil_ru_tmp"
SET_V6="neuroveil_ru6"
SET_V6_TMP="neuroveil_ru6_tmp"
SET_ALLOW_V4="neuroveil_allow"
SET_ALLOW_V4_TMP="neuroveil_allow_tmp"
SET_ALLOW_V6="neuroveil_allow6"
SET_ALLOW_V6_TMP="neuroveil_allow6_tmp"

remove_rules() {
    if command -v iptables >/dev/null 2>&1; then
        for CHAIN in OUTPUT FORWARD; do
            while iptables -C "$CHAIN" -m conntrack --ctstate NEW -m set --match-set "$SET_ALLOW_V4" dst -j ACCEPT 2>/dev/null; do
                iptables -D "$CHAIN" -m conntrack --ctstate NEW -m set --match-set "$SET_ALLOW_V4" dst -j ACCEPT 2>/dev/null || break
            done
            while iptables -C "$CHAIN" -m conntrack --ctstate NEW -m set --match-set "$SET_V4" dst -j REJECT --reject-with icmp-admin-prohibited 2>/dev/null; do
                iptables -D "$CHAIN" -m conntrack --ctstate NEW -m set --match-set "$SET_V4" dst -j REJECT --reject-with icmp-admin-prohibited 2>/dev/null || break
            done
        done
    fi
    if command -v ip6tables >/dev/null 2>&1; then
        for CHAIN in OUTPUT FORWARD; do
            while ip6tables -C "$CHAIN" -m conntrack --ctstate NEW -m set --match-set "$SET_ALLOW_V6" dst -j ACCEPT 2>/dev/null; do
                ip6tables -D "$CHAIN" -m conntrack --ctstate NEW -m set --match-set "$SET_ALLOW_V6" dst -j ACCEPT 2>/dev/null || break
            done
            while ip6tables -C "$CHAIN" -m conntrack --ctstate NEW -m set --match-set "$SET_V6" dst -j REJECT --reject-with icmp6-adm-prohibited 2>/dev/null; do
                ip6tables -D "$CHAIN" -m conntrack --ctstate NEW -m set --match-set "$SET_V6" dst -j REJECT --reject-with icmp6-adm-prohibited 2>/dev/null || break
            done
        done
    fi
    if command -v ipset >/dev/null 2>&1; then
        for S in "$SET_ALLOW_V4_TMP" "$SET_ALLOW_V4" "$SET_ALLOW_V6_TMP" "$SET_ALLOW_V6" "$SET_V4_TMP" "$SET_V4" "$SET_V6_TMP" "$SET_V6"; do
            ipset destroy "$S" 2>/dev/null || true
        done
    fi
    echo "KERNEL_RU_REMOVED"
}

if [ "$ACTION" = "remove" ]; then
    remove_rules
    exit 0
fi

mkdir -p "$ZONE_DIR"

if ! command -v ipset >/dev/null 2>&1; then
    if command -v apt-get >/dev/null 2>&1; then
        DEBIAN_FRONTEND=noninteractive apt-get update -qq >/dev/null 2>&1 || true
        DEBIAN_FRONTEND=noninteractive apt-get install -y -qq ipset >/dev/null 2>&1 || true
    elif command -v dnf >/dev/null 2>&1; then
        dnf install -y -q ipset >/dev/null 2>&1 || true
    elif command -v yum >/dev/null 2>&1; then
        yum install -y -q ipset >/dev/null 2>&1 || true
    elif command -v apk >/dev/null 2>&1; then
        apk add --no-cache ipset >/dev/null 2>&1 || true
    fi
fi

if ! command -v ipset >/dev/null 2>&1 || ! command -v iptables >/dev/null 2>&1; then
    echo "KERNEL_RU_NO_IPSET"
    exit 0
fi

resolve_domains_v4() {
    FILE="$1"
    [ -f "$FILE" ] || return 0
    while IFS= read -r DOM || [ -n "$DOM" ]; do
        DOM="$(printf '%s' "$DOM" | tr -d '\r' | sed 's/^[[:space:]]*//;s/[[:space:]]*$//')"
        [ -z "$DOM" ] && continue
        case "$DOM" in \#*) continue ;; esac
        if command -v getent >/dev/null 2>&1; then
            getent ahostsv4 "$DOM" 2>/dev/null | awk '{print $1}' | grep -E '^[0-9]{1,3}(\.[0-9]{1,3}){3}$' | sort -u || true
        elif command -v dig >/dev/null 2>&1; then
            dig +short A "$DOM" 2>/dev/null | grep -E '^[0-9]{1,3}(\.[0-9]{1,3}){3}$' | sort -u || true
        fi
    done < "$FILE" | grep -Ev '^(0\.|10\.|127\.|169\.254\.|192\.168\.|172\.(1[6-9]|2[0-9]|3[01])\.)' | sort -u || true
}

resolve_domains_v6() {
    FILE="$1"
    [ -f "$FILE" ] || return 0
    while IFS= read -r DOM || [ -n "$DOM" ]; do
        DOM="$(printf '%s' "$DOM" | tr -d '\r' | sed 's/^[[:space:]]*//;s/[[:space:]]*$//')"
        [ -z "$DOM" ] && continue
        case "$DOM" in \#*) continue ;; esac
        if command -v getent >/dev/null 2>&1; then
            getent ahostsv6 "$DOM" 2>/dev/null | awk '{print $1}' | grep -E '^[0-9a-fA-F:]+$' | grep ':' | sort -u || true
        elif command -v dig >/dev/null 2>&1; then
            dig +short AAAA "$DOM" 2>/dev/null | grep -E '^[0-9a-fA-F:]+$' | grep ':' | sort -u || true
        fi
    done < "$FILE" | grep -Ev '^(::1|fe80:|fc00:|fd00:)' | sort -u || true
}

build_allow_sets() {
    ALLOW_V4_LIST="$ZONE_DIR/.allow_v4.merged"
    ALLOW_V6_LIST="$ZONE_DIR/.allow_v6.merged"
    : > "$ALLOW_V4_LIST"
    : > "$ALLOW_V6_LIST"
    if [ -f "$ALLOW_IPS" ]; then
        grep -E '^[0-9]{1,3}(\.[0-9]{1,3}){3}(/[0-9]{1,2})?$' "$ALLOW_IPS" >> "$ALLOW_V4_LIST" 2>/dev/null || true
        grep -E '^[0-9a-fA-F:]+(/[0-9]{1,3})?$' "$ALLOW_IPS" | grep ':' >> "$ALLOW_V6_LIST" 2>/dev/null || true
    fi
    resolve_domains_v4 "$ALLOW_DOMAINS" >> "$ALLOW_V4_LIST" || true
    resolve_domains_v6 "$ALLOW_DOMAINS" >> "$ALLOW_V6_LIST" || true
    sort -u "$ALLOW_V4_LIST" -o "$ALLOW_V4_LIST" 2>/dev/null || true
    sort -u "$ALLOW_V6_LIST" -o "$ALLOW_V6_LIST" 2>/dev/null || true

    ipset create "$SET_ALLOW_V4" hash:net family inet hashsize 1024 maxelem 16384 -exist 2>/dev/null || true
    ipset destroy "$SET_ALLOW_V4_TMP" 2>/dev/null || true
    {
        echo "create $SET_ALLOW_V4_TMP hash:net family inet hashsize 1024 maxelem 16384"
        sed "s/^/add $SET_ALLOW_V4_TMP /" "$ALLOW_V4_LIST"
    } | ipset restore -! 2>/dev/null || true
    ipset swap "$SET_ALLOW_V4_TMP" "$SET_ALLOW_V4" 2>/dev/null || true
    ipset destroy "$SET_ALLOW_V4_TMP" 2>/dev/null || true
    ALLOW_V4_CNT="$(wc -l < "$ALLOW_V4_LIST" 2>/dev/null | tr -d ' ')"

    ALLOW_V6_CNT=0
    if command -v ip6tables >/dev/null 2>&1; then
        if ipset create "$SET_ALLOW_V6" hash:net family inet6 hashsize 1024 maxelem 16384 -exist 2>/dev/null; then
            ipset destroy "$SET_ALLOW_V6_TMP" 2>/dev/null || true
            {
                echo "create $SET_ALLOW_V6_TMP hash:net family inet6 hashsize 1024 maxelem 16384"
                sed "s/^/add $SET_ALLOW_V6_TMP /" "$ALLOW_V6_LIST"
            } | ipset restore -! 2>/dev/null || true
            ipset swap "$SET_ALLOW_V6_TMP" "$SET_ALLOW_V6" 2>/dev/null || true
            ipset destroy "$SET_ALLOW_V6_TMP" 2>/dev/null || true
            ALLOW_V6_CNT="$(wc -l < "$ALLOW_V6_LIST" 2>/dev/null | tr -d ' ')"
        fi
    fi
    rm -f "$ALLOW_V4_LIST" "$ALLOW_V6_LIST"
}

if [ "$ACTION" = "refresh-exceptions" ]; then
    if ipset list -n "$SET_V4" >/dev/null 2>&1; then
        build_allow_sets
        echo "KERNEL_ALLOW_OK v4=${ALLOW_V4_CNT:-0} v6=${ALLOW_V6_CNT:-0}"
    fi
    exit 0
fi

download_v4() {
    TMP_FILE="$ZONE_V4.tmp"
    rm -f "$TMP_FILE"
    for URL in \
        "https://www.ipdeny.com/ipblocks/data/aggregated/ru-aggregated.zone" \
        "https://raw.githubusercontent.com/herrbischoff/country-ip-blocks/master/ipv4/ru.cidr" \
        "https://raw.githubusercontent.com/ipverse/rir-ip/master/country/ru/ipv4-aggregated.txt"; do
        curl -fsSL --connect-timeout 8 --max-time 25 "$URL" -o "$TMP_FILE" 2>/dev/null || continue
        grep -E '^[0-9]{1,3}(\.[0-9]{1,3}){3}/[0-9]{1,2}$' "$TMP_FILE" \
            | grep -Ev '^(0\.|10\.|127\.|169\.254\.|192\.168\.|172\.(1[6-9]|2[0-9]|3[01])\.)' \
            | sort -u > "$TMP_FILE.clean" || true
        CNT="$(wc -l < "$TMP_FILE.clean" 2>/dev/null | tr -d ' ')"
        if [ "${CNT:-0}" -ge 500 ]; then
            mv -f "$TMP_FILE.clean" "$ZONE_V4"
            rm -f "$TMP_FILE"
            return 0
        fi
        rm -f "$TMP_FILE" "$TMP_FILE.clean"
    done
    return 1
}

download_v6() {
    TMP_FILE="$ZONE_V6.tmp"
    rm -f "$TMP_FILE"
    for URL in \
        "https://www.ipdeny.com/ipv6/ipaddresses/aggregated/ru-aggregated.zone" \
        "https://raw.githubusercontent.com/ipverse/rir-ip/master/country/ru/ipv6-aggregated.txt"; do
        curl -fsSL --connect-timeout 8 --max-time 25 "$URL" -o "$TMP_FILE" 2>/dev/null || continue
        grep -E '^[0-9a-fA-F:]+/[0-9]{1,3}$' "$TMP_FILE" \
            | grep -Ev '^(::1|fe80:|fc00:|fd00:)' \
            | sort -u > "$TMP_FILE.clean" || true
        CNT="$(wc -l < "$TMP_FILE.clean" 2>/dev/null | tr -d ' ')"
        if [ "${CNT:-0}" -ge 50 ]; then
            mv -f "$TMP_FILE.clean" "$ZONE_V6"
            rm -f "$TMP_FILE"
            return 0
        fi
        rm -f "$TMP_FILE" "$TMP_FILE.clean"
    done
    return 1
}

NEED_DL_V4=1
if [ "$ACTION" != "update" ] && [ -f "$ZONE_V4" ]; then
    CNT_CUR="$(wc -l < "$ZONE_V4" 2>/dev/null | tr -d ' ')"
    if [ "${CNT_CUR:-0}" -ge 500 ]; then NEED_DL_V4=0; fi
fi
if [ "$NEED_DL_V4" = "1" ]; then
    download_v4 || true
fi

NEED_DL_V6=1
if [ "$ACTION" != "update" ] && [ -f "$ZONE_V6" ]; then
    CNT_CUR6="$(wc -l < "$ZONE_V6" 2>/dev/null | tr -d ' ')"
    if [ "${CNT_CUR6:-0}" -ge 50 ]; then NEED_DL_V6=0; fi
fi
if [ "$NEED_DL_V6" = "1" ]; then
    download_v6 || true
fi

V4_MERGED="$ZONE_DIR/.block_v4.merged"
: > "$V4_MERGED"
[ -f "$ZONE_V4" ] && cat "$ZONE_V4" >> "$V4_MERGED"
if [ -f "$CUSTOM_BLOCK_IPS" ]; then
    grep -E '^[0-9]{1,3}(\.[0-9]{1,3}){3}(/[0-9]{1,2})?$' "$CUSTOM_BLOCK_IPS" >> "$V4_MERGED" 2>/dev/null || true
fi
resolve_domains_v4 "$CUSTOM_BLOCK_DOMAINS" >> "$V4_MERGED" || true
sort -u "$V4_MERGED" -o "$V4_MERGED" 2>/dev/null || true

V4_CNT="$(wc -l < "$V4_MERGED" 2>/dev/null | tr -d ' ')"
if [ "${V4_CNT:-0}" -lt 1 ]; then
    rm -f "$V4_MERGED"
    echo "KERNEL_RU_NO_ZONE"
    exit 0
fi

ipset create "$SET_V4" hash:net family inet hashsize 4096 maxelem 65536 -exist 2>/dev/null || { rm -f "$V4_MERGED"; echo "KERNEL_RU_NO_MOD"; exit 0; }
ipset destroy "$SET_V4_TMP" 2>/dev/null || true
{
    echo "create $SET_V4_TMP hash:net family inet hashsize 4096 maxelem 65536"
    sed "s/^/add $SET_V4_TMP /" "$V4_MERGED"
} | ipset restore -!
ipset swap "$SET_V4_TMP" "$SET_V4"
ipset destroy "$SET_V4_TMP" 2>/dev/null || true
rm -f "$V4_MERGED"

build_allow_sets

# Enforce strict iptables ordering: Position 1 = ACCEPT allowlist, Position 2 = REJECT blocklist
for CHAIN in OUTPUT FORWARD; do
    while iptables -C "$CHAIN" -m conntrack --ctstate NEW -m set --match-set "$SET_ALLOW_V4" dst -j ACCEPT 2>/dev/null; do
        iptables -D "$CHAIN" -m conntrack --ctstate NEW -m set --match-set "$SET_ALLOW_V4" dst -j ACCEPT 2>/dev/null || break
    done
    while iptables -C "$CHAIN" -m conntrack --ctstate NEW -m set --match-set "$SET_V4" dst -j REJECT --reject-with icmp-admin-prohibited 2>/dev/null; do
        iptables -D "$CHAIN" -m conntrack --ctstate NEW -m set --match-set "$SET_V4" dst -j REJECT --reject-with icmp-admin-prohibited 2>/dev/null || break
    done
    iptables -I "$CHAIN" 1 -m conntrack --ctstate NEW -m set --match-set "$SET_V4" dst -j REJECT --reject-with icmp-admin-prohibited 2>/dev/null || { echo "KERNEL_RU_NO_IPT"; exit 0; }
    iptables -I "$CHAIN" 1 -m conntrack --ctstate NEW -m set --match-set "$SET_ALLOW_V4" dst -j ACCEPT 2>/dev/null || true
done

V6_CNT=0
if command -v ip6tables >/dev/null 2>&1; then
    V6_MERGED="$ZONE_DIR/.block_v6.merged"
    : > "$V6_MERGED"
    [ -f "$ZONE_V6" ] && cat "$ZONE_V6" >> "$V6_MERGED"
    if [ -f "$CUSTOM_BLOCK_IPS" ]; then
        grep -E '^[0-9a-fA-F:]+(/[0-9]{1,3})?$' "$CUSTOM_BLOCK_IPS" | grep ':' >> "$V6_MERGED" 2>/dev/null || true
    fi
    resolve_domains_v6 "$CUSTOM_BLOCK_DOMAINS" >> "$V6_MERGED" || true
    sort -u "$V6_MERGED" -o "$V6_MERGED" 2>/dev/null || true
    V6_CNT="$(wc -l < "$V6_MERGED" 2>/dev/null | tr -d ' ')"
    if [ "${V6_CNT:-0}" -ge 1 ]; then
        if ipset create "$SET_V6" hash:net family inet6 hashsize 2048 maxelem 65536 -exist 2>/dev/null; then
            ipset destroy "$SET_V6_TMP" 2>/dev/null || true
            {
                echo "create $SET_V6_TMP hash:net family inet6 hashsize 2048 maxelem 65536"
                sed "s/^/add $SET_V6_TMP /" "$V6_MERGED"
            } | ipset restore -! 2>/dev/null || true
            ipset swap "$SET_V6_TMP" "$SET_V6" 2>/dev/null || true
            ipset destroy "$SET_V6_TMP" 2>/dev/null || true
            for CHAIN in OUTPUT FORWARD; do
                while ip6tables -C "$CHAIN" -m conntrack --ctstate NEW -m set --match-set "$SET_ALLOW_V6" dst -j ACCEPT 2>/dev/null; do
                    ip6tables -D "$CHAIN" -m conntrack --ctstate NEW -m set --match-set "$SET_ALLOW_V6" dst -j ACCEPT 2>/dev/null || break
                done
                while ip6tables -C "$CHAIN" -m conntrack --ctstate NEW -m set --match-set "$SET_V6" dst -j REJECT --reject-with icmp6-adm-prohibited 2>/dev/null; do
                    ip6tables -D "$CHAIN" -m conntrack --ctstate NEW -m set --match-set "$SET_V6" dst -j REJECT --reject-with icmp6-adm-prohibited 2>/dev/null || break
                done
                ip6tables -I "$CHAIN" 1 -m conntrack --ctstate NEW -m set --match-set "$SET_V6" dst -j REJECT --reject-with icmp6-adm-prohibited 2>/dev/null || true
                ip6tables -I "$CHAIN" 1 -m conntrack --ctstate NEW -m set --match-set "$SET_ALLOW_V6" dst -j ACCEPT 2>/dev/null || true
            done
        else
            V6_CNT=0
        fi
    else
        V6_CNT=0
    fi
    rm -f "$V6_MERGED"
fi

echo "KERNEL_RU_OK v4=$V4_CNT v6=$V6_CNT allow_v4=${ALLOW_V4_CNT:-0} allow_v6=${ALLOW_V6_CNT:-0}"
"#
}

async fn load_vps_traffic_filter_config_on_session(
    sess: &Handle<SshClientHandler>,
) -> VpsTrafficFilterConfig {
    let (_, raw) = run_remote_cmd(
        sess,
        r#"if [ -f /opt/neuroveil/traffic-filter.json ]; then
    echo "HAS_CFG=1"
    cat /opt/neuroveil/traffic-filter.json
elif [ -f /opt/neuroveil/block_ru.enabled ]; then
    echo "HAS_CFG=0"
    echo "LEGACY_ENABLED=1"
else
    echo "HAS_CFG=0"
    echo "LEGACY_ENABLED=0"
fi"#,
    )
    .await
    .unwrap_or((1, String::new()));

    if let Some(idx) = raw.find("HAS_CFG=1") {
        let json_part = raw[idx + "HAS_CFG=1".len()..].trim();
        if let Ok(parsed) = serde_json::from_str::<VpsTrafficFilterConfig>(json_part) {
            return sanitize_traffic_filter_config(&parsed);
        }
    }
    let legacy_enabled = raw.lines().any(|l| l.trim() == "LEGACY_ENABLED=1");
    VpsTrafficFilterConfig {
        enabled: legacy_enabled,
        enable_kernel_ipset: true,
        enable_geoip: true,
        enable_domains: true,
        allow_domains: vec![],
        allow_ips: vec![],
        custom_block_domains: vec![],
        custom_block_ips: vec![],
    }
}

async fn collect_vps_traffic_filter_status_on_session(
    sess: &Handle<SshClientHandler>,
    cfg_override: Option<VpsTrafficFilterConfig>,
) -> VpsTrafficFilterStatus {
    let config = match cfg_override {
        Some(c) => sanitize_traffic_filter_config(&c),
        None => load_vps_traffic_filter_config_on_session(sess).await,
    };

    let (_, probe) = run_remote_cmd(
        sess,
        r#"
IPSET_AVAIL=0
V4_ENT=0
V6_ENT=0
ALLOW_V4_ENT=0
ALLOW_V6_ENT=0
if command -v ipset >/dev/null 2>&1; then
    IPSET_AVAIL=1
    V4_ENT=$(ipset list neuroveil_ru 2>/dev/null | awk '/Number of entries:/ {print $4}' | head -n1)
    V6_ENT=$(ipset list neuroveil_ru6 2>/dev/null | awk '/Number of entries:/ {print $4}' | head -n1)
    ALLOW_V4_ENT=$(ipset list neuroveil_allow 2>/dev/null | awk '/Number of entries:/ {print $4}' | head -n1)
    ALLOW_V6_ENT=$(ipset list neuroveil_allow6 2>/dev/null | awk '/Number of entries:/ {print $4}' | head -n1)
fi
IPT4=0
if command -v iptables >/dev/null 2>&1 && iptables -C OUTPUT -m conntrack --ctstate NEW -m set --match-set neuroveil_ru dst -j REJECT --reject-with icmp-admin-prohibited 2>/dev/null; then
    IPT4=1
fi
IPT6=0
if command -v ip6tables >/dev/null 2>&1 && ip6tables -C OUTPUT -m conntrack --ctstate NEW -m set --match-set neuroveil_ru6 dst -j REJECT --reject-with icmp6-adm-prohibited 2>/dev/null; then
    IPT6=1
fi
SRS_OK=0
SRS_SZ=0
if [ -f /opt/neuroveil/geoip-ru.srs ]; then
    SRS_SZ=$(wc -c < /opt/neuroveil/geoip-ru.srs 2>/dev/null | tr -d ' ')
    if [ "${SRS_SZ:-0}" -ge 1000 ]; then SRS_OK=1; fi
fi
SB_TOT=0
SB_FILT=0
for f in /etc/sing-box/config.json /opt/neuroveil/containers/*/config.json; do
    [ -f "$f" ] || continue
    SB_TOT=$((SB_TOT + 1))
    if grep -qE '"geoip-ru"|"nv-filter-|\.xn--p1ai"' "$f" 2>/dev/null; then
        SB_FILT=$((SB_FILT + 1))
    fi
done
VEIL_TOT=0
VEIL_FILT=0
for svc in /etc/systemd/system/neuroveil-veil-*.service /etc/systemd/system/neuroveil-obscure-*.service; do
    [ -f "$svc" ] || continue
    VEIL_TOT=$((VEIL_TOT + 1))
    if grep -q -- '--block-ru' "$svc" 2>/dev/null; then
        VEIL_FILT=$((VEIL_FILT + 1))
    fi
done
ZONE_TS=""
if [ -f /opt/neuroveil/ru-ipv4.zone ]; then
    ZONE_TS=$(date -r /opt/neuroveil/ru-ipv4.zone '+%d.%m.%Y %H:%M' 2>/dev/null || stat -c '%y' /opt/neuroveil/ru-ipv4.zone 2>/dev/null | cut -d'.' -f1 || true)
fi
echo "IPSET_AVAIL=$IPSET_AVAIL"
echo "V4_ENT=${V4_ENT:-0}"
echo "V6_ENT=${V6_ENT:-0}"
echo "ALLOW_V4_ENT=${ALLOW_V4_ENT:-0}"
echo "ALLOW_V6_ENT=${ALLOW_V6_ENT:-0}"
echo "IPT4=$IPT4"
echo "IPT6=$IPT6"
echo "SRS_OK=$SRS_OK"
echo "SRS_SZ=${SRS_SZ:-0}"
echo "SB_TOT=$SB_TOT"
echo "SB_FILT=$SB_FILT"
echo "VEIL_TOT=$VEIL_TOT"
echo "VEIL_FILT=$VEIL_FILT"
echo "ZONE_TS=$ZONE_TS"
"#,
    )
    .await
    .unwrap_or((1, String::new()));

    let mut st = VpsTrafficFilterStatus {
        config,
        ..Default::default()
    };
    for line in probe.lines() {
        let t = line.trim();
        if let Some(v) = t.strip_prefix("IPSET_AVAIL=") {
            st.ipset_available = v == "1";
        } else if let Some(v) = t.strip_prefix("V4_ENT=") {
            st.ipset_v4_entries = v.parse().unwrap_or(0);
        } else if let Some(v) = t.strip_prefix("V6_ENT=") {
            st.ipset_v6_entries = v.parse().unwrap_or(0);
        } else if let Some(v) = t.strip_prefix("ALLOW_V4_ENT=") {
            st.ipset_allow_v4_entries = v.parse().unwrap_or(0);
        } else if let Some(v) = t.strip_prefix("ALLOW_V6_ENT=") {
            st.ipset_allow_v6_entries = v.parse().unwrap_or(0);
        } else if let Some(v) = t.strip_prefix("IPT4=") {
            st.iptables_v4_active = v == "1";
        } else if let Some(v) = t.strip_prefix("IPT6=") {
            st.iptables_v6_active = v == "1";
        } else if let Some(v) = t.strip_prefix("SRS_OK=") {
            st.geoip_srs_present = v == "1";
        } else if let Some(v) = t.strip_prefix("SRS_SZ=") {
            st.geoip_srs_size = v.parse().unwrap_or(0);
        } else if let Some(v) = t.strip_prefix("SB_TOT=") {
            st.singbox_containers_total = v.parse().unwrap_or(0);
        } else if let Some(v) = t.strip_prefix("SB_FILT=") {
            st.singbox_containers_filtered = v.parse().unwrap_or(0);
        } else if let Some(v) = t.strip_prefix("VEIL_TOT=") {
            st.veil_services_total = v.parse().unwrap_or(0);
        } else if let Some(v) = t.strip_prefix("VEIL_FILT=") {
            st.veil_services_filtered = v.parse().unwrap_or(0);
        } else if let Some(v) = t.strip_prefix("ZONE_TS=") {
            st.zone_updated_at = v.trim().to_string();
        }
    }

    st.summary = if st.config.enabled {
        format!(
            "Фильтр активен • ipset: {} v4 / {} v6 (исключений: {}) • sing-box: {}/{}",
            st.ipset_v4_entries,
            st.ipset_v6_entries,
            st.ipset_allow_v4_entries + st.ipset_allow_v6_entries,
            st.singbox_containers_filtered,
            st.singbox_containers_total
        )
    } else {
        "Фильтр исходящего трафика отключён".to_string()
    };
    st
}

async fn apply_vps_traffic_filter_on_session(
    app: &AppHandle,
    sess: &Handle<SshClientHandler>,
    raw_config: &VpsTrafficFilterConfig,
    force_zone_update: bool,
) -> Result<VpsTrafficFilterStatus, String> {
    let filter = sanitize_traffic_filter_config(raw_config);
    let enable = filter.enabled;

    // 1. Persist canonical filter config and plain lists on VPS
    let filter_json = serde_json::to_string_pretty(&filter)
        .map_err(|e| format!("Ошибка сериализации настроек фильтра: {}", e))?;
    let allow_ips_txt = filter.allow_ips.join("\n");
    let allow_domains_txt = filter.allow_domains.join("\n");
    let custom_block_ips_txt = filter.custom_block_ips.join("\n");
    let custom_block_domains_txt = filter.custom_block_domains.join("\n");

    let save_files_cmd = format!(
        r#"set -e
mkdir -p /opt/neuroveil
cat << 'EOF_NV_FILTER_JSON' > /opt/neuroveil/traffic-filter.json
{filter_json}
EOF_NV_FILTER_JSON
cat << 'EOF_NV_ALLOW_IPS' > /opt/neuroveil/allow-ips.list
{allow_ips_txt}
EOF_NV_ALLOW_IPS
cat << 'EOF_NV_ALLOW_DOM' > /opt/neuroveil/allow-domains.list
{allow_domains_txt}
EOF_NV_ALLOW_DOM
cat << 'EOF_NV_BLOCK_IPS' > /opt/neuroveil/custom-block-ips.list
{custom_block_ips_txt}
EOF_NV_BLOCK_IPS
cat << 'EOF_NV_BLOCK_DOM' > /opt/neuroveil/custom-block-domains.list
{custom_block_domains_txt}
EOF_NV_BLOCK_DOM
"#,
        filter_json = filter_json,
        allow_ips_txt = allow_ips_txt,
        allow_domains_txt = allow_domains_txt,
        custom_block_ips_txt = custom_block_ips_txt,
        custom_block_domains_txt = custom_block_domains_txt
    );
    let (sc, so) = run_remote_cmd(sess, &save_files_cmd).await?;
    if sc != 0 {
        return Err(format!("Не удалось сохранить конфигурацию фильтра на VPS: {}", so.trim()));
    }

    // 2. Download/refresh GeoIP SRS file when enabled & GeoIP layer is on
    let mut has_srs = false;
    if enable && filter.enable_geoip {
        let force_flag = if force_zone_update { "1" } else { "0" };
        let dl_script = format!(
            r#"
mkdir -p /opt/neuroveil
NEED_DL=1
if [ "{force_flag}" = "0" ] && [ -f /opt/neuroveil/geoip-ru.srs ]; then
    SZ=$(wc -c < /opt/neuroveil/geoip-ru.srs 2>/dev/null | tr -d ' ')
    if [ "${{SZ:-0}}" -ge 1000 ]; then NEED_DL=0; fi
fi
if [ "$NEED_DL" = "1" ]; then
    curl -fsSL --connect-timeout 10 --max-time 25 "https://raw.githubusercontent.com/SagerNet/sing-geoip/rule-set/geoip-ru.srs" -o /opt/neuroveil/geoip-ru.srs.tmp 2>/dev/null \
      || curl -fsSL --connect-timeout 10 --max-time 25 "https://cdn.jsdelivr.net/gh/SagerNet/sing-geoip@rule-set/geoip-ru.srs" -o /opt/neuroveil/geoip-ru.srs.tmp 2>/dev/null \
      || true
    if [ -f /opt/neuroveil/geoip-ru.srs.tmp ]; then
        SZ=$(wc -c < /opt/neuroveil/geoip-ru.srs.tmp 2>/dev/null | tr -d ' ')
        if [ "${{SZ:-0}}" -ge 1000 ]; then
            mv -f /opt/neuroveil/geoip-ru.srs.tmp /opt/neuroveil/geoip-ru.srs
        else
            rm -f /opt/neuroveil/geoip-ru.srs.tmp
        fi
    fi
fi
if [ -f /opt/neuroveil/geoip-ru.srs ] && [ "$(wc -c < /opt/neuroveil/geoip-ru.srs | tr -d ' ')" -ge 1000 ]; then
    echo "SRS_OK"
else
    echo "SRS_MISSING"
fi
"#,
            force_flag = force_flag
        );
        let (_, dl_out) = run_remote_cmd(sess, &dl_script)
            .await
            .unwrap_or((1, String::new()));
        has_srs = dl_out.lines().any(|l| l.trim() == "SRS_OK");
        if !has_srs {
            emit_log(
                app,
                "Предупреждение: не удалось скачать базу GeoIP (.srs) — применяются доменные и ipset-правила.",
            );
        }
    }

    // 3. Patch sing-box configs across all containers + legacy /etc/sing-box
    let (_, dirs_out) = run_remote_cmd(
        sess,
        r#"
[ -f /etc/sing-box/config.json ] && echo "legacy|/etc/sing-box"
for d in /opt/neuroveil/containers/*; do
    if [ -f "$d/config.json" ]; then
        cid=$(basename "$d")
        echo "$cid|$d"
    fi
done 2>/dev/null || true
"#,
    )
    .await
    .unwrap_or((0, String::new()));

    let mut updated_count: usize = 0;

    for line in dirs_out.lines() {
        let t = line.trim();
        let Some((cid, dir)) = t.split_once('|') else {
            continue;
        };
        let is_legacy = cid == "legacy";

        let (_, cfg_raw) = run_remote_cmd(sess, &format!("cat \"{}/config.json\" 2>/dev/null || true", dir))
            .await
            .unwrap_or((1, String::new()));
        let Ok(mut cfg) = serde_json::from_str::<serde_json::Value>(&cfg_raw) else {
            continue;
        };
        let has_sb_inbounds = cfg.get("inbounds").and_then(|v| v.as_array()).map(|a| !a.is_empty()).unwrap_or(false)
            || cfg.get("endpoints").and_then(|v| v.as_array()).map(|a| !a.is_empty()).unwrap_or(false);
        if !has_sb_inbounds {
            continue;
        }

        let is_docker = if is_legacy {
            false
        } else {
            let (_, meta_raw) = run_remote_cmd(sess, &format!("cat \"{}/meta.json\" 2>/dev/null || true", dir))
                .await
                .unwrap_or((1, String::new()));
            let meta_docker = serde_json::from_str::<serde_json::Value>(&meta_raw)
                .ok()
                .and_then(|m| m.get("runtime").and_then(|v| v.as_str()).map(|s| s == "docker"))
                .unwrap_or(false);
            if meta_docker {
                true
            } else {
                let (dc, _) = run_remote_cmd(
                    sess,
                    &format!("command -v docker >/dev/null 2>&1 && docker inspect \"neuroveil-{}\" >/dev/null 2>&1", cid),
                )
                .await
                .unwrap_or((1, String::new()));
                dc == 0
            }
        };

        let srs_path_owned = if enable && filter.enable_geoip && has_srs {
            Some(if is_docker {
                "/etc/sing-box/geoip-ru.srs".to_string()
            } else {
                format!("{}/geoip-ru.srs", dir)
            })
        } else {
            None
        };

        patch_singbox_config_traffic_filter(&mut cfg, &filter, srs_path_owned.as_deref());
        let new_cfg_str = serde_json::to_string_pretty(&cfg)
            .map_err(|e| format!("Ошибка сериализации config.json: {}", e))?;

        let copy_srs_cmd = if enable && filter.enable_geoip && has_srs {
            format!("cp -f /opt/neuroveil/geoip-ru.srs \"{}/geoip-ru.srs\"", dir)
        } else {
            String::new()
        };

        let check_and_restart = if is_docker {
            format!(
                r#"docker run --rm -v /usr/local/bin/sing-box:/usr/local/bin/sing-box:ro -v "{dir}":/etc/sing-box debian:bookworm-slim /usr/local/bin/sing-box check -c /etc/sing-box/config.json.tmp >/dev/null 2>&1
mv -f "{dir}/config.json.tmp" "{dir}/config.json"
docker restart "neuroveil-{cid}" >/dev/null 2>&1 || true"#,
                dir = dir,
                cid = cid
            )
        } else if is_legacy {
            format!(
                r#"/usr/local/bin/sing-box check -c "{dir}/config.json.tmp" >/dev/null 2>&1
mv -f "{dir}/config.json.tmp" "{dir}/config.json"
systemctl restart sing-box >/dev/null 2>&1 || true"#,
                dir = dir
            )
        } else {
            format!(
                r#"/usr/local/bin/sing-box check -c "{dir}/config.json.tmp" >/dev/null 2>&1
mv -f "{dir}/config.json.tmp" "{dir}/config.json"
systemctl restart "neuroveil-{cid}" >/dev/null 2>&1 || true"#,
                dir = dir,
                cid = cid
            )
        };

        let update_cmd = format!(
            r#"set -e
{copy_srs_cmd}
cat << 'EOF_FILTER_CFG' > "{dir}/config.json.tmp"
{new_cfg_str}
EOF_FILTER_CFG
{check_and_restart}
echo "CONTAINER_FILTER_OK"
"#,
            copy_srs_cmd = copy_srs_cmd,
            dir = dir,
            new_cfg_str = new_cfg_str,
            check_and_restart = check_and_restart
        );

        let (uc, uo) = run_remote_cmd(sess, &update_cmd).await?;
        if uc != 0 || !uo.contains("CONTAINER_FILTER_OK") {
            let _ = run_remote_cmd(sess, &format!("rm -f \"{}/config.json.tmp\"", dir)).await;
            return Err(format!(
                "Ошибка применения правил фильтра в контейнере {}: {}",
                cid,
                uo.trim()
            ));
        }
        updated_count += 1;
    }

    // 4. Sync Veil/Obscure systemd services cleanly.
    // If domain exceptions exist for regional TLDs and the installed veil-srv binary predates allow-domains.list,
    // delegate enforcement to kernel ipset/iptables (with allowlist priority) so exceptions are never blocked.
    let has_regional_exception = filter
        .allow_domains
        .iter()
        .any(|d| domain_matches_default_regional(d));
    let veil_supports_allow = if enable && filter.enable_domains && has_regional_exception {
        let (_, chk) = run_remote_cmd(
            sess,
            "grep -qa 'allow-domains.list' /usr/local/bin/neuroveil-veil-srv 2>/dev/null && echo YES || echo NO",
        )
        .await
        .unwrap_or((1, String::new()));
        chk.lines().any(|l| l.trim() == "YES")
    } else {
        true
    };
    let enable_veil_flag = enable
        && filter.enable_domains
        && (veil_supports_allow || !filter.enable_kernel_ipset);

    let veil_sync_cmd = if enable_veil_flag {
        r#"
UPDATED_VEIL=0
for svc in /etc/systemd/system/neuroveil-veil-*.service /etc/systemd/system/neuroveil-obscure-*.service; do
    [ -f "$svc" ] || continue
    if ! grep -q -- '--block-ru' "$svc"; then
        sed -i '/^ExecStart=/ s/$/ --block-ru/' "$svc"
        UPDATED_VEIL=$((UPDATED_VEIL + 1))
    fi
done
if [ "$UPDATED_VEIL" -gt 0 ] && command -v systemctl >/dev/null 2>&1; then
    systemctl daemon-reload >/dev/null 2>&1 || true
    for svc in /etc/systemd/system/neuroveil-veil-*.service /etc/systemd/system/neuroveil-obscure-*.service; do
        [ -f "$svc" ] || continue
        bn="$(basename "$svc" .service)"
        if systemctl is-enabled --quiet "$bn" 2>/dev/null || systemctl is-active --quiet "$bn" 2>/dev/null; then
            systemctl restart "$bn" >/dev/null 2>&1 || true
        fi
    done
fi
echo "VEIL_RU_UPDATED=$UPDATED_VEIL"
"#
    } else {
        r#"
UPDATED_VEIL=0
for svc in /etc/systemd/system/neuroveil-veil-*.service /etc/systemd/system/neuroveil-obscure-*.service; do
    [ -f "$svc" ] || continue
    if grep -q -- '--block-ru' "$svc"; then
        sed -i 's/ --block-ru//g' "$svc"
        UPDATED_VEIL=$((UPDATED_VEIL + 1))
    fi
done
if [ "$UPDATED_VEIL" -gt 0 ] && command -v systemctl >/dev/null 2>&1; then
    systemctl daemon-reload >/dev/null 2>&1 || true
    for svc in /etc/systemd/system/neuroveil-veil-*.service /etc/systemd/system/neuroveil-obscure-*.service; do
        [ -f "$svc" ] || continue
        bn="$(basename "$svc" .service)"
        if systemctl is-enabled --quiet "$bn" 2>/dev/null || systemctl is-active --quiet "$bn" 2>/dev/null; then
            systemctl restart "$bn" >/dev/null 2>&1 || true
        fi
    done
fi
echo "VEIL_RU_UPDATED=$UPDATED_VEIL"
"#
    };
    let (_, veil_sync_out) = run_remote_cmd(sess, veil_sync_cmd)
        .await
        .unwrap_or((0, String::new()));
    let updated_veil_count: usize = veil_sync_out
        .lines()
        .find_map(|l| l.trim().strip_prefix("VEIL_RU_UPDATED="))
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);

    // 5. Kernel-level ipset + iptables/ip6tables (with ACCEPT allowlist before REJECT blocklist)
    let kernel_script = build_kernel_block_ru_script();
    let kernel_action = if force_zone_update { "update" } else { "apply" };
    let kernel_enabled = enable && filter.enable_kernel_ipset;
    let kernel_cmd = if kernel_enabled {
        format!(
            r#"set -e
cat << 'EOF_NV_BLOCK_RU' > /usr/local/bin/neuroveil-block-ru.sh
{script}
EOF_NV_BLOCK_RU
chmod +x /usr/local/bin/neuroveil-block-ru.sh
/usr/local/bin/neuroveil-block-ru.sh {kernel_action}
if command -v systemctl >/dev/null 2>&1 && [ -d /run/systemd/system ]; then
    cat << 'EOF_NV_BLOCK_RU_SVC' > /etc/systemd/system/neuroveil-block-ru.service
[Unit]
Description=NeuroVeil Kernel Outbound Traffic Filter (ipset + iptables)
After=network-online.target ufw.service
Wants=network-online.target

[Service]
Type=oneshot
ExecStart=/usr/local/bin/neuroveil-block-ru.sh apply
RemainAfterExit=yes

[Install]
WantedBy=multi-user.target
EOF_NV_BLOCK_RU_SVC
    systemctl daemon-reload >/dev/null 2>&1 || true
    systemctl enable neuroveil-block-ru.service >/dev/null 2>&1 || true
fi
if [ -d /etc/cron.d ]; then
    cat << 'EOF_NV_BLOCK_RU_CRON' > /etc/cron.d/neuroveil-block-ru
15 4 * * 1 root /usr/local/bin/neuroveil-block-ru.sh update >/dev/null 2>&1
*/30 * * * * root [ -s /opt/neuroveil/allow-domains.list -o -s /opt/neuroveil/custom-block-domains.list ] && /usr/local/bin/neuroveil-block-ru.sh refresh-exceptions >/dev/null 2>&1
EOF_NV_BLOCK_RU_CRON
    chmod 644 /etc/cron.d/neuroveil-block-ru 2>/dev/null || true
fi
"#,
            script = kernel_script,
            kernel_action = kernel_action
        )
    } else {
        r#"
if [ -x /usr/local/bin/neuroveil-block-ru.sh ]; then
    /usr/local/bin/neuroveil-block-ru.sh remove >/dev/null 2>&1 || true
fi
if command -v systemctl >/dev/null 2>&1; then
    systemctl disable neuroveil-block-ru.service >/dev/null 2>&1 || true
    systemctl stop neuroveil-block-ru.service >/dev/null 2>&1 || true
fi
rm -f /etc/systemd/system/neuroveil-block-ru.service /etc/cron.d/neuroveil-block-ru /usr/local/bin/neuroveil-block-ru.sh
if command -v systemctl >/dev/null 2>&1; then
    systemctl daemon-reload >/dev/null 2>&1 || true
fi
echo "KERNEL_RU_DISABLED"
"#
        .to_string()
    };
    let (_, kernel_out) = run_remote_cmd(sess, &kernel_cmd)
        .await
        .unwrap_or((1, String::new()));
    let kernel_summary = kernel_out
        .lines()
        .find(|l| l.trim().starts_with("KERNEL_RU_OK"))
        .map(|l| l.trim().to_string());

    let marker_cmd = if enable {
        "mkdir -p /opt/neuroveil && touch /opt/neuroveil/block_ru.enabled"
    } else {
        "rm -f /opt/neuroveil/block_ru.enabled"
    };
    let _ = run_remote_cmd(sess, marker_cmd).await;

    let status = collect_vps_traffic_filter_status_on_session(sess, Some(filter.clone())).await;

    if enable {
        let kernel_note = if let Some(ks) = kernel_summary {
            format!(" + ipset/iptables ({})", ks.trim_start_matches("KERNEL_RU_OK").trim())
        } else {
            String::new()
        };
        let veil_note = if updated_veil_count > 0 {
            format!(", Veil/Obscure: {}", updated_veil_count)
        } else {
            String::new()
        };
        emit_log(
            app,
            &format!(
                "Фильтр исходящего трафика на VPS обновлён (sing-box: {}{}{}).",
                updated_count, kernel_note, veil_note
            ),
        );
    } else {
        emit_log(
            app,
            &format!(
                "Фильтр исходящего трафика на VPS отключён (sing-box: {}, Veil/Obscure: {}, ipset/iptables очищен).",
                updated_count, updated_veil_count
            ),
        );
    }

    Ok(status)
}

async fn apply_vps_block_ru_on_session(
    app: &AppHandle,
    sess: &Handle<SshClientHandler>,
    enable: bool,
) -> Result<bool, String> {
    let mut cfg = load_vps_traffic_filter_config_on_session(sess).await;
    cfg.enabled = enable;
    let st = apply_vps_traffic_filter_on_session(app, sess, &cfg, false).await?;
    Ok(st.config.enabled)
}

pub async fn set_vps_block_ru(
    app: &AppHandle,
    creds: &VpsCredentials,
    enable: bool,
) -> Result<bool, String> {
    emit_log(
        app,
        if enable {
            "Включение фильтра исходящего трафика на VPS..."
        } else {
            "Отключение фильтра исходящего трафика на VPS..."
        },
    );
    let sess = connect_ssh(app, creds).await?;
    let res = apply_vps_block_ru_on_session(app, &sess, enable).await;
    let _ = sess
        .disconnect(russh::Disconnect::ByApplication, "done", "en")
        .await;
    res
}

pub async fn fetch_vps_traffic_filter_status(
    app: &AppHandle,
    creds: &VpsCredentials,
) -> Result<VpsTrafficFilterStatus, String> {
    let sess = connect_ssh(app, creds).await?;
    let res = collect_vps_traffic_filter_status_on_session(&sess, None).await;
    let _ = sess
        .disconnect(russh::Disconnect::ByApplication, "done", "en")
        .await;
    Ok(res)
}

pub async fn apply_vps_traffic_filter(
    app: &AppHandle,
    creds: &VpsCredentials,
    config: &VpsTrafficFilterConfig,
    force_zone_update: bool,
) -> Result<VpsTrafficFilterStatus, String> {
    let sess = connect_ssh(app, creds).await?;
    let res = apply_vps_traffic_filter_on_session(app, &sess, config, force_zone_update).await;
    let _ = sess
        .disconnect(russh::Disconnect::ByApplication, "done", "en")
        .await;
    res
}

pub async fn check_vps_traffic_filter_target(
    app: &AppHandle,
    creds: &VpsCredentials,
    raw_target: &str,
) -> Result<VpsTrafficFilterCheckResult, String> {
    let trimmed = raw_target.trim();
    if trimmed.is_empty() {
        return Err("Введите домен или IP-адрес для проверки".to_string());
    }

    let is_ip = trimmed.parse::<std::net::IpAddr>().is_ok();
    let clean_target = if is_ip {
        trimmed.to_string()
    } else {
        sanitize_filter_domain_entry(trimmed)
            .ok_or_else(|| "Некорректный домен или IP-адрес".to_string())?
    };

    let sess = connect_ssh(app, creds).await?;
    let cfg = load_vps_traffic_filter_config_on_session(&sess).await;

    let matched_allow_domain = !is_ip && domain_matches_suffix_list(&clean_target, &cfg.allow_domains);
    let matched_block_domain = !is_ip
        && !matched_allow_domain
        && ((cfg.enable_domains && domain_matches_default_regional(&clean_target))
            || domain_matches_suffix_list(&clean_target, &cfg.custom_block_domains));

    let check_cmd = if is_ip {
        format!(
            r#"
IP="{ip}"
echo "RES_IP=$IP"
if printf '%s' "$IP" | grep -q ':'; then
    ipset test neuroveil_allow6 "$IP" >/dev/null 2>&1 && echo "IPSET_ALLOW=1"
    ipset test neuroveil_ru6 "$IP" >/dev/null 2>&1 && echo "IPSET_BLOCK=1"
else
    ipset test neuroveil_allow "$IP" >/dev/null 2>&1 && echo "IPSET_ALLOW=1"
    ipset test neuroveil_ru "$IP" >/dev/null 2>&1 && echo "IPSET_BLOCK=1"
fi
"#,
            ip = clean_target
        )
    } else {
        format!(
            r#"
DOM="{dom}"
IPS_V4=$(getent ahostsv4 "$DOM" 2>/dev/null | awk '{{print $1}}' | sort -u | head -n 6 || true)
IPS_V6=$(getent ahostsv6 "$DOM" 2>/dev/null | awk '{{print $1}}' | sort -u | head -n 4 || true)
for IP in $IPS_V4; do
    echo "RES_IP=$IP"
    ipset test neuroveil_allow "$IP" >/dev/null 2>&1 && echo "IPSET_ALLOW=1"
    ipset test neuroveil_ru "$IP" >/dev/null 2>&1 && echo "IPSET_BLOCK=1"
done
for IP in $IPS_V6; do
    echo "RES_IP=$IP"
    ipset test neuroveil_allow6 "$IP" >/dev/null 2>&1 && echo "IPSET_ALLOW=1"
    ipset test neuroveil_ru6 "$IP" >/dev/null 2>&1 && echo "IPSET_BLOCK=1"
done
"#,
            dom = clean_target
        )
    };

    let (_, out) = run_remote_cmd(&sess, &check_cmd)
        .await
        .unwrap_or((0, String::new()));
    let _ = sess
        .disconnect(russh::Disconnect::ByApplication, "done", "en")
        .await;

    let mut resolved_ips: Vec<String> = Vec::new();
    let mut matched_ipset_allow = false;
    let mut matched_ipset_block = false;
    for line in out.lines() {
        let t = line.trim();
        if let Some(ip) = t.strip_prefix("RES_IP=") {
            if !ip.is_empty() && !resolved_ips.iter().any(|x| x == ip) {
                resolved_ips.push(ip.to_string());
            }
        } else if t == "IPSET_ALLOW=1" {
            matched_ipset_allow = true;
        } else if t == "IPSET_BLOCK=1" {
            matched_ipset_block = true;
        }
    }

    let (verdict, details) = if !cfg.enabled {
        (
            "direct".to_string(),
            "Фильтр отключён — трафик идёт напрямую через VPS.".to_string(),
        )
    } else if matched_allow_domain || matched_ipset_allow {
        (
            "allowed_exception".to_string(),
            if matched_allow_domain && matched_ipset_allow {
                "Разрешён по белому списку (домен + ipset ACCEPT).".to_string()
            } else if matched_allow_domain {
                "Разрешён по доменному исключению (нажмите «Применить правила», если IP ещё не в ipset).".to_string()
            } else {
                "Разрешён по IP-исключению (ipset ACCEPT приоритетнее блокировки).".to_string()
            },
        )
    } else if matched_block_domain || matched_ipset_block {
        (
            "blocked".to_string(),
            if matched_block_domain && matched_ipset_block {
                "Заблокирован на уровне доменов и ядра ipset/iptables.".to_string()
            } else if matched_block_domain {
                "Заблокирован доменным правилом (sing-box / Veil).".to_string()
            } else {
                "Заблокирован по IP (ipset/iptables + GeoIP).".to_string()
            },
        )
    } else {
        (
            "direct".to_string(),
            "Не попадает под правила фильтра — проходит через VPS напрямую.".to_string(),
        )
    };

    Ok(VpsTrafficFilterCheckResult {
        target: clean_target,
        resolved_ips,
        matched_allow_domain,
        matched_block_domain,
        matched_ipset_allow,
        matched_ipset_block,
        verdict,
        details,
    })
}

async fn apply_vps_qemu_agent_on_session(
    app: &AppHandle,
    sess: &Handle<SshClientHandler>,
    disable: bool,
) -> Result<bool, String> {
    let cmd = if disable {
        r#"
if command -v systemctl >/dev/null 2>&1; then
    if systemctl list-unit-files qemu-guest-agent.service >/dev/null 2>&1 || [ -f /lib/systemd/system/qemu-guest-agent.service ] || [ -f /usr/lib/systemd/system/qemu-guest-agent.service ]; then
        systemctl stop qemu-guest-agent.service >/dev/null 2>&1 || true
        systemctl disable qemu-guest-agent.service >/dev/null 2>&1 || true
        systemctl mask qemu-guest-agent.service >/dev/null 2>&1 || true
        echo "QEMU_MASKED"
    else
        echo "QEMU_ABSENT"
    fi
else
    echo "QEMU_ABSENT"
fi
"#
    } else {
        r#"
if command -v systemctl >/dev/null 2>&1; then
    systemctl unmask qemu-guest-agent.service >/dev/null 2>&1 || true
    systemctl enable --now qemu-guest-agent.service >/dev/null 2>&1 || true
    if systemctl is-active --quiet qemu-guest-agent.service; then
        echo "QEMU_ACTIVE"
    else
        echo "QEMU_ABSENT"
    fi
else
    echo "QEMU_ABSENT"
fi
"#
    };
    let (_, out) = run_remote_cmd(sess, cmd)
        .await
        .map_err(|e| format!("Ошибка управления qemu-guest-agent: {}", e))?;
    if disable {
        emit_log(
            app,
            if out.contains("QEMU_MASKED") {
                "qemu-guest-agent остановлен и замаскирован (guest-exec заблокирован)."
            } else {
                "qemu-guest-agent не установлен на этом VPS."
            },
        );
        Ok(false)
    } else {
        let active = out.contains("QEMU_ACTIVE");
        emit_log(
            app,
            if active {
                "qemu-guest-agent включён."
            } else {
                "qemu-guest-agent не найден на этом VPS."
            },
        );
        Ok(active)
    }
}

pub async fn set_vps_qemu_agent(
    app: &AppHandle,
    creds: &VpsCredentials,
    disable: bool,
) -> Result<bool, String> {
    emit_log(
        app,
        if disable {
            "Отключение и маскировка qemu-guest-agent на VPS..."
        } else {
            "Включение qemu-guest-agent на VPS..."
        },
    );
    let sess = connect_ssh(app, creds).await?;
    let res = apply_vps_qemu_agent_on_session(app, &sess, disable).await;
    let _ = sess
        .disconnect(russh::Disconnect::ByApplication, "done", "en")
        .await;
    res
}

struct RingCryptoRng(ring::rand::SystemRandom);

#[derive(Debug)]
struct RingRngErr;

impl std::fmt::Display for RingRngErr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "system RNG failure")
    }
}

impl std::error::Error for RingRngErr {}

impl russh_keys::ssh_key::rand_core::TryRng for RingCryptoRng {
    type Error = RingRngErr;

    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        let mut buf = [0u8; 4];
        self.try_fill_bytes(&mut buf)?;
        Ok(u32::from_le_bytes(buf))
    }

    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        let mut buf = [0u8; 8];
        self.try_fill_bytes(&mut buf)?;
        Ok(u64::from_le_bytes(buf))
    }

    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Self::Error> {
        use ring::rand::SecureRandom;
        self.0.fill(dst).map_err(|_| RingRngErr)
    }
}

impl russh_keys::ssh_key::rand_core::TryCryptoRng for RingCryptoRng {}

fn key_algorithm_label(key: &PrivateKey) -> String {
    match key.algorithm() {
        russh_keys::Algorithm::Ed25519 => "Ed25519".to_string(),
        russh_keys::Algorithm::Rsa { .. } => "RSA".to_string(),
        russh_keys::Algorithm::Ecdsa { .. } => "ECDSA".to_string(),
        other => other.to_string(),
    }
}

pub fn generate_ssh_keypair(
    comment: Option<&str>,
    passphrase: Option<&str>,
) -> Result<GeneratedSshKeyPair, String> {
    use ring::rand::SecureRandom;
    let rng = ring::rand::SystemRandom::new();
    let mut seed = [0u8; 32];
    rng.fill(&mut seed)
        .map_err(|_| "Не удалось сгенерировать случайные байты для SSH-ключа.".to_string())?;

    let clean_comment = comment
        .map(|s| {
            s.trim()
                .chars()
                .filter(|c| !c.is_control() && *c != '\r' && *c != '\n')
                .collect::<String>()
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "neuroveil-vpn".to_string());

    let kp = russh_keys::ssh_key::private::Ed25519Keypair::from_seed(&seed);
    let mut priv_key = PrivateKey::new(
        russh_keys::ssh_key::private::KeypairData::Ed25519(kp),
        clean_comment.clone(),
    )
    .map_err(|e| format!("Ошибка создания Ed25519 SSH-ключа: {}", e))?;

    let public_key = priv_key
        .public_key()
        .to_openssh()
        .map_err(|e| format!("Ошибка форматирования публичного SSH-ключа: {}", e))?;
    let fingerprint = priv_key.fingerprint(HashAlg::Sha256).to_string();

    let clean_pass = passphrase.map(|s| s.trim()).filter(|s| !s.is_empty());
    let encrypted = if let Some(pass) = clean_pass {
        let mut crypto_rng = RingCryptoRng(ring::rand::SystemRandom::new());
        priv_key = priv_key
            .encrypt(&mut crypto_rng, pass)
            .map_err(|e| format!("Ошибка шифрования SSH-ключа кодовой фразой: {}", e))?;
        true
    } else {
        false
    };

    let private_key = priv_key
        .to_openssh(russh_keys::ssh_key::LineEnding::LF)
        .map_err(|e| format!("Ошибка экспорта приватного SSH-ключа: {}", e))?
        .to_string();

    Ok(GeneratedSshKeyPair {
        private_key,
        public_key,
        fingerprint,
        key_type: "Ed25519".to_string(),
        comment: clean_comment,
        encrypted,
    })
}

pub fn inspect_ssh_private_key(
    private_key_pem: &str,
    passphrase: Option<&str>,
) -> Result<GeneratedSshKeyPair, String> {
    let key = decode_ssh_private_key(private_key_pem, passphrase)?;
    let public_key = key
        .public_key()
        .to_openssh()
        .map_err(|e| format!("Ошибка извлечения публичного ключа: {}", e))?;
    let fingerprint = key.fingerprint(HashAlg::Sha256).to_string();
    let key_type = key_algorithm_label(&key);
    let comment = key.comment().to_string();
    let encrypted = passphrase.map(|s| !s.trim().is_empty()).unwrap_or(false)
        || private_key_pem.contains("ENCRYPTED")
        || key.is_encrypted();

    Ok(GeneratedSshKeyPair {
        private_key: private_key_pem.trim().to_string(),
        public_key,
        fingerprint,
        key_type,
        comment,
        encrypted,
    })
}

fn validate_and_normalize_public_key(pub_key: &str) -> Result<String, String> {
    let line = pub_key.trim();
    if line.is_empty() {
        return Err("Публичный SSH-ключ не указан.".to_string());
    }
    if line.contains('\n') || line.contains('\r') {
        return Err("Публичный SSH-ключ должен быть одной строкой (например: ssh-ed25519 AAAA... comment).".to_string());
    }
    let parsed = PublicKey::from_openssh(line)
        .map_err(|e| format!("Некорректный формат публичного SSH-ключа: {}", e))?;
    parsed
        .to_openssh()
        .map_err(|e| format!("Ошибка нормализации публичного SSH-ключа: {}", e))
}

fn parse_authorized_keys_output(raw: &str) -> Vec<VpsSshKeyInfo> {
    let mut keys = Vec::new();
    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // Handle standard OpenSSH key line (and optional leading options before key type)
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 2 {
            continue;
        }
        let type_idx = parts.iter().position(|p| {
            p.starts_with("ssh-")
                || p.starts_with("ecdsa-sha2-")
                || p.starts_with("sk-ssh-")
                || p.starts_with("sk-ecdsa-")
        });
        let Some(idx) = type_idx else {
            continue;
        };
        if idx + 1 >= parts.len() {
            continue;
        }
        let key_type = parts[idx].to_string();
        let blob = parts[idx + 1];
        let comment = if idx + 2 < parts.len() {
            parts[idx + 2..].join(" ")
        } else {
            String::new()
        };
        let blob_chars: Vec<char> = blob.chars().collect();
        let preview = if blob_chars.len() > 26 {
            let prefix: String = blob_chars[..14].iter().collect();
            let suffix: String = blob_chars[blob_chars.len() - 10..].iter().collect();
            format!("{}…{}", prefix, suffix)
        } else {
            blob.to_string()
        };
        keys.push(VpsSshKeyInfo {
            key_type,
            comment,
            preview,
            public_key: line.to_string(),
        });
    }
    keys
}

async fn probe_vps_ssh_state(sess: &Handle<SshClientHandler>) -> (bool, Vec<VpsSshKeyInfo>) {
    let (_, pass_out) = run_remote_cmd(
        sess,
        r#"
if command -v sshd >/dev/null 2>&1; then
    VAL="$(sshd -T 2>/dev/null | awk '/^passwordauthentication /{print tolower($2); exit}')"
    if [ "$VAL" = "no" ]; then echo "no"; exit 0; fi
    if [ "$VAL" = "yes" ]; then echo "yes"; exit 0; fi
fi
CFG_VAL="$(grep -hiE '^\s*PasswordAuthentication\s+(yes|no)' /etc/ssh/sshd_config.d/*.conf /etc/ssh/sshd_config 2>/dev/null | head -n 1 | awk '{print tolower($2)}')"
if [ "$CFG_VAL" = "no" ]; then echo "no"; else echo "yes"; fi
"#,
    )
    .await
    .unwrap_or((1, "yes".to_string()));
    let ssh_password_auth_enabled = !pass_out.lines().any(|l| l.trim().eq_ignore_ascii_case("no"));

    let (_, ak_out) = run_remote_cmd(
        sess,
        "cat ~/.ssh/authorized_keys 2>/dev/null || true",
    )
    .await
    .unwrap_or((1, String::new()));
    let ssh_authorized_keys = parse_authorized_keys_output(&ak_out);

    (ssh_password_auth_enabled, ssh_authorized_keys)
}

async fn install_vps_ssh_key_on_session(
    app: &AppHandle,
    sess: &Handle<SshClientHandler>,
    normalized_public_key: &str,
) -> Result<(), String> {
    let key_b64 = base64::engine::general_purpose::STANDARD.encode(normalized_public_key.as_bytes());
    let key_blob = normalized_public_key
        .split_whitespace()
        .nth(1)
        .unwrap_or("")
        .to_string();

    let script = format!(
        r#"
set -e
mkdir -p "$HOME/.ssh"
chmod 700 "$HOME/.ssh"
touch "$HOME/.ssh/authorized_keys"
chmod 600 "$HOME/.ssh/authorized_keys"
NEW_KEY="$(printf '%s' '{key_b64}' | base64 -d)"
if [ -n '{key_blob}' ] && grep -Fq '{key_blob}' "$HOME/.ssh/authorized_keys" 2>/dev/null; then
    echo "NV_SSH_KEY_EXISTS"
else
    # Ensure trailing newline before appending
    if [ -s "$HOME/.ssh/authorized_keys" ]; then
        LAST_CHAR="$(tail -c 1 "$HOME/.ssh/authorized_keys" | wc -l)"
        [ "$LAST_CHAR" -eq 0 ] && printf '\n' >> "$HOME/.ssh/authorized_keys"
    fi
    printf '%s\n' "$NEW_KEY" >> "$HOME/.ssh/authorized_keys"
    chmod 600 "$HOME/.ssh/authorized_keys"
    echo "NV_SSH_KEY_ADDED"
fi
# Make sure PubkeyAuthentication is not explicitly disabled in sshd
if command -v sshd >/dev/null 2>&1; then
    PK_VAL="$(sshd -T 2>/dev/null | awk '/^pubkeyauthentication /{{print tolower($2); exit}}')"
    if [ "$PK_VAL" = "no" ]; then
        if [ -d /etc/ssh/sshd_config.d ] && grep -qiE '^\s*Include\s+/etc/ssh/sshd_config\.d/\*\.conf' /etc/ssh/sshd_config 2>/dev/null; then
            printf 'PubkeyAuthentication yes\n' > /etc/ssh/sshd_config.d/01-neuroveil-pubkey.conf
        else
            sed -i -E 's/^\s*#?\s*PubkeyAuthentication\s+.*/PubkeyAuthentication yes/I' /etc/ssh/sshd_config 2>/dev/null || true
            grep -qiE '^\s*PubkeyAuthentication\s+' /etc/ssh/sshd_config 2>/dev/null || printf '\nPubkeyAuthentication yes\n' >> /etc/ssh/sshd_config
        fi
        if sshd -t 2>/dev/null; then
            (systemctl reload ssh 2>/dev/null || systemctl reload sshd 2>/dev/null || service ssh reload 2>/dev/null || service sshd reload 2>/dev/null || true)
        fi
    fi
fi
"#,
        key_b64 = key_b64,
        key_blob = key_blob
    );

    let (code, out) = run_remote_cmd(sess, &script).await?;
    if code != 0 {
        return Err(format!("Ошибка добавления SSH-ключа на VPS: {}", out.trim()));
    }
    if out.contains("NV_SSH_KEY_EXISTS") {
        emit_log(app, "Публичный SSH-ключ уже присутствует в ~/.ssh/authorized_keys на VPS.");
    } else {
        emit_log(app, "Публичный SSH-ключ успешно добавлен в ~/.ssh/authorized_keys на VPS.");
    }
    Ok(())
}

async fn apply_vps_ssh_password_auth_on_session(
    app: &AppHandle,
    sess: &Handle<SshClientHandler>,
    allow_password: bool,
) -> Result<bool, String> {
    if !allow_password {
        let (_, keys) = probe_vps_ssh_state(sess).await;
        if keys.is_empty() {
            return Err(
                "Отмена: в ~/.ssh/authorized_keys нет ни одного SSH-ключа. Сначала добавьте ключ, чтобы не потерять доступ к VPS."
                    .to_string(),
            );
        }
    }

    let script = if allow_password {
        r#"
set -e
cp -a /etc/ssh/sshd_config /etc/ssh/sshd_config.nv.bak 2>/dev/null || true
if [ -d /etc/ssh/sshd_config.d ] && grep -qiE '^\s*Include\s+/etc/ssh/sshd_config\.d/\*\.conf' /etc/ssh/sshd_config 2>/dev/null; then
    cat << 'EOF_NV_SSH' > /etc/ssh/sshd_config.d/01-neuroveil-ssh.conf
# Managed by NeuroVeil VPN
PubkeyAuthentication yes
PasswordAuthentication yes
KbdInteractiveAuthentication yes
PermitRootLogin yes
EOF_NV_SSH
else
    rm -f /etc/ssh/sshd_config.d/01-neuroveil-ssh.conf 2>/dev/null || true
    sed -i -E '/^# BEGIN NEUROVEIL SSH$/,/^# END NEUROVEIL SSH$/d' /etc/ssh/sshd_config 2>/dev/null || true
    sed -i -E 's/^\s*#?\s*PasswordAuthentication\s+.*/PasswordAuthentication yes/I' /etc/ssh/sshd_config 2>/dev/null || true
    sed -i -E 's/^\s*#?\s*PubkeyAuthentication\s+.*/PubkeyAuthentication yes/I' /etc/ssh/sshd_config 2>/dev/null || true
    sed -i -E 's/^\s*#?\s*PermitRootLogin\s+.*/PermitRootLogin yes/I' /etc/ssh/sshd_config 2>/dev/null || true
fi
if command -v sshd >/dev/null 2>&1; then
    if ! sshd -t 2>/tmp/nv_sshd_err.log; then
        rm -f /etc/ssh/sshd_config.d/01-neuroveil-ssh.conf 2>/dev/null || true
        [ -f /etc/ssh/sshd_config.nv.bak ] && mv -f /etc/ssh/sshd_config.nv.bak /etc/ssh/sshd_config || true
        cat /tmp/nv_sshd_err.log 2>/dev/null || true
        exit 1
    fi
fi
rm -f /etc/ssh/sshd_config.nv.bak 2>/dev/null || true
(systemctl reload ssh 2>/dev/null || systemctl reload sshd 2>/dev/null || service ssh reload 2>/dev/null || service sshd reload 2>/dev/null || systemctl restart ssh 2>/dev/null || systemctl restart sshd 2>/dev/null || true)
echo "NV_SSH_PASS_ENABLED"
"#
    } else {
        r#"
set -e
cp -a /etc/ssh/sshd_config /etc/ssh/sshd_config.nv.bak 2>/dev/null || true
if [ -d /etc/ssh/sshd_config.d ] && grep -qiE '^\s*Include\s+/etc/ssh/sshd_config\.d/\*\.conf' /etc/ssh/sshd_config 2>/dev/null; then
    # OpenSSH uses first-match-wins, so 01-neuroveil-ssh.conf overrides 50-cloud-init.conf
    cat << 'EOF_NV_SSH' > /etc/ssh/sshd_config.d/01-neuroveil-ssh.conf
# Managed by NeuroVeil VPN
PubkeyAuthentication yes
PasswordAuthentication no
KbdInteractiveAuthentication no
PermitRootLogin prohibit-password
EOF_NV_SSH
else
    rm -f /etc/ssh/sshd_config.d/01-neuroveil-ssh.conf 2>/dev/null || true
    sed -i -E 's/^\s*#?\s*PasswordAuthentication\s+.*/PasswordAuthentication no/I' /etc/ssh/sshd_config 2>/dev/null || true
    sed -i -E 's/^\s*#?\s*KbdInteractiveAuthentication\s+.*/KbdInteractiveAuthentication no/I' /etc/ssh/sshd_config 2>/dev/null || true
    sed -i -E 's/^\s*#?\s*ChallengeResponseAuthentication\s+.*/ChallengeResponseAuthentication no/I' /etc/ssh/sshd_config 2>/dev/null || true
    sed -i -E 's/^\s*#?\s*PubkeyAuthentication\s+.*/PubkeyAuthentication yes/I' /etc/ssh/sshd_config 2>/dev/null || true
    sed -i -E 's/^\s*#?\s*PermitRootLogin\s+.*/PermitRootLogin prohibit-password/I' /etc/ssh/sshd_config 2>/dev/null || true
    grep -qiE '^\s*PasswordAuthentication\s+' /etc/ssh/sshd_config 2>/dev/null || printf '\nPasswordAuthentication no\n' >> /etc/ssh/sshd_config
    grep -qiE '^\s*PubkeyAuthentication\s+' /etc/ssh/sshd_config 2>/dev/null || printf 'PubkeyAuthentication yes\n' >> /etc/ssh/sshd_config
fi
if command -v sshd >/dev/null 2>&1; then
    if ! sshd -t 2>/tmp/nv_sshd_err.log; then
        # Compatibility fallback for older OpenSSH without KbdInteractiveAuthentication
        if [ -f /etc/ssh/sshd_config.d/01-neuroveil-ssh.conf ]; then
            sed -i -E '/^KbdInteractiveAuthentication/d' /etc/ssh/sshd_config.d/01-neuroveil-ssh.conf 2>/dev/null || true
        fi
        if ! sshd -t 2>/tmp/nv_sshd_err.log; then
            rm -f /etc/ssh/sshd_config.d/01-neuroveil-ssh.conf 2>/dev/null || true
            [ -f /etc/ssh/sshd_config.nv.bak ] && mv -f /etc/ssh/sshd_config.nv.bak /etc/ssh/sshd_config || true
            cat /tmp/nv_sshd_err.log 2>/dev/null || true
            exit 1
        fi
    fi
fi
rm -f /etc/ssh/sshd_config.nv.bak 2>/dev/null || true
(systemctl reload ssh 2>/dev/null || systemctl reload sshd 2>/dev/null || service ssh reload 2>/dev/null || service sshd reload 2>/dev/null || systemctl restart ssh 2>/dev/null || systemctl restart sshd 2>/dev/null || true)
echo "NV_SSH_PASS_DISABLED"
"#
    };

    let (code, out) = run_remote_cmd(sess, script).await?;
    if code != 0 {
        return Err(format!(
            "Ошибка применения настроек SSH (конфигурация безопасно откачена): {}",
            out.trim()
        ));
    }

    if allow_password {
        emit_log(app, "Вход по SSH-паролю на VPS снова включён.");
        Ok(true)
    } else {
        emit_log(
            app,
            "Вход по SSH-паролю на VPS отключён (разрешён только вход по SSH-ключу, sshd -t пройден).",
        );
        Ok(false)
    }
}

async fn verify_ssh_key_login(
    app: &AppHandle,
    creds: &VpsCredentials,
    private_key: &str,
    passphrase: Option<&str>,
) -> Result<(), String> {
    emit_log(
        app,
        "Контрольная проверка: открытие отдельной SSH-сессии строго по новому SSH-ключу...",
    );
    let verify_sess = connect_ssh_endpoint_with_auth(
        app,
        creds.host.trim(),
        creds.ssh_port,
        &creds.username,
        SshAuthMethod::PublicKey {
            private_key: private_key.trim(),
            passphrase: passphrase.map(|s| s.trim()).filter(|s| !s.is_empty()),
        },
        creds.ssh_proxy.trim(),
    )
    .await
    .map_err(|e| {
        format!(
            "Контрольный вход по SSH-ключу не удался (пароль на сервере НЕ отключался): {}",
            e
        )
    })?;

    let (v_code, v_out) = run_remote_cmd(&verify_sess, "echo NV_SSH_KEY_VERIFY_OK").await?;
    let _ = verify_sess
        .disconnect(russh::Disconnect::ByApplication, "verify done", "en")
        .await;

    if v_code != 0 || !v_out.contains("NV_SSH_KEY_VERIFY_OK") {
        return Err(
            "Контрольная команда по SSH-ключу не выполнилась (пароль на сервере НЕ отключался)."
                .to_string(),
        );
    }

    emit_log(app, "Контрольный вход по SSH-ключу успешно подтверждён!");
    Ok(())
}

pub async fn install_vps_ssh_key(
    app: &AppHandle,
    creds: &VpsCredentials,
    public_key_override: Option<&str>,
    verify_private_key: Option<&str>,
    verify_passphrase: Option<&str>,
    disable_password_auth: bool,
) -> Result<String, String> {
    let effective_priv = verify_private_key
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let k = creds.ssh_private_key.trim();
            if k.is_empty() {
                None
            } else {
                Some(k)
            }
        });
    let effective_pass = verify_passphrase
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let p = creds.ssh_key_passphrase.trim();
            if p.is_empty() {
                None
            } else {
                Some(p)
            }
        });

    let normalized_pub = if let Some(raw_pub) = public_key_override.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        validate_and_normalize_public_key(raw_pub)?
    } else if let Some(priv_pem) = effective_priv {
        let info = inspect_ssh_private_key(priv_pem, effective_pass)?;
        validate_and_normalize_public_key(&info.public_key)?
    } else {
        return Err("Укажите публичный SSH-ключ или выберите/создайте приватный SSH-ключ.".to_string());
    };

    if disable_password_auth && effective_priv.is_none() {
        return Err(
            "Для безопасного отключения входа по паролю нужен приватный SSH-ключ для контрольной проверки входа."
                .to_string(),
        );
    }

    emit_log(app, &format!("Подключение к VPS {} для установки SSH-ключа...", creds.host));
    let sess = connect_ssh(app, creds).await?;

    if let Err(e) = install_vps_ssh_key_on_session(app, &sess, &normalized_pub).await {
        let _ = sess.disconnect(russh::Disconnect::ByApplication, "err", "en").await;
        return Err(e);
    }

    if let Some(priv_pem) = effective_priv {
        if let Err(e) = verify_ssh_key_login(app, creds, priv_pem, effective_pass).await {
            let _ = sess.disconnect(russh::Disconnect::ByApplication, "verify err", "en").await;
            return Err(e);
        }
    }

    let result_msg = if disable_password_auth {
        apply_vps_ssh_password_auth_on_session(app, &sess, false).await?;
        "SSH-ключ установлен, контрольный вход по ключу подтверждён, вход по паролю на VPS отключён."
            .to_string()
    } else if effective_priv.is_some() {
        "SSH-ключ установлен на VPS и контрольный вход по ключу успешно подтверждён.".to_string()
    } else {
        "Публичный SSH-ключ успешно добавлен в ~/.ssh/authorized_keys на VPS.".to_string()
    };

    let _ = sess
        .disconnect(russh::Disconnect::ByApplication, "done", "en")
        .await;
    Ok(result_msg)
}

pub async fn set_vps_ssh_password_auth(
    app: &AppHandle,
    creds: &VpsCredentials,
    allow_password: bool,
) -> Result<bool, String> {
    emit_log(
        app,
        if allow_password {
            "Включение входа по SSH-паролю на VPS..."
        } else {
            "Отключение входа по SSH-паролю на VPS (режим только по SSH-ключу)..."
        },
    );

    if !allow_password && !creds.ssh_private_key.trim().is_empty() {
        verify_ssh_key_login(
            app,
            creds,
            creds.ssh_private_key.trim(),
            if creds.ssh_key_passphrase.trim().is_empty() {
                None
            } else {
                Some(creds.ssh_key_passphrase.trim())
            },
        )
        .await?;
    }

    let sess = connect_ssh(app, creds).await?;
    let res = apply_vps_ssh_password_auth_on_session(app, &sess, allow_password).await;
    let _ = sess
        .disconnect(russh::Disconnect::ByApplication, "done", "en")
        .await;
    res
}

pub async fn remove_vps_ssh_key(
    app: &AppHandle,
    creds: &VpsCredentials,
    public_key: &str,
) -> Result<String, String> {
    let parts: Vec<&str> = public_key.split_whitespace().collect();
    let key_blob = parts
        .iter()
        .position(|p| {
            p.starts_with("ssh-")
                || p.starts_with("ecdsa-sha2-")
                || p.starts_with("sk-ssh-")
                || p.starts_with("sk-ecdsa-")
        })
        .and_then(|idx| parts.get(idx + 1).copied())
        .unwrap_or("")
        .to_string();
    if key_blob.is_empty() {
        return Err("Не удалось определить ключ для удаления.".to_string());
    }

    let sess = connect_ssh(app, creds).await?;
    let (pass_enabled, keys) = probe_vps_ssh_state(&sess).await;
    if !pass_enabled && keys.len() <= 1 {
        let _ = sess
            .disconnect(russh::Disconnect::ByApplication, "guard", "en")
            .await;
        return Err(
            "Нельзя удалить последний SSH-ключ при отключённом входе по паролю — иначе вы потеряете доступ к VPS. Сначала добавьте другой ключ или включите вход по паролю."
                .to_string(),
        );
    }

    let blob_b64 = base64::engine::general_purpose::STANDARD.encode(key_blob.as_bytes());
    let script = format!(
        r#"
set -e
if [ ! -f "$HOME/.ssh/authorized_keys" ]; then
    echo "NV_SSH_KEY_NOT_FOUND"
    exit 0
fi
BLOB="$(printf '%s' '{blob_b64}' | base64 -d)"
grep -Fv -- "$BLOB" "$HOME/.ssh/authorized_keys" > "$HOME/.ssh/authorized_keys.tmp" || true
mv -f "$HOME/.ssh/authorized_keys.tmp" "$HOME/.ssh/authorized_keys"
chmod 600 "$HOME/.ssh/authorized_keys"
echo "NV_SSH_KEY_REMOVED"
"#,
        blob_b64 = blob_b64
    );

    let (code, out) = run_remote_cmd(&sess, &script).await?;
    let _ = sess
        .disconnect(russh::Disconnect::ByApplication, "done", "en")
        .await;

    if code != 0 {
        return Err(format!("Ошибка удаления SSH-ключа с VPS: {}", out.trim()));
    }
    emit_log(app, "SSH-ключ удалён из ~/.ssh/authorized_keys на VPS.");
    Ok("SSH-ключ удалён с VPS.".to_string())
}

pub async fn fetch_vps_admin_state(
    app: &AppHandle,
    creds: &VpsCredentials,
) -> Result<VpsAdminState, String> {
    emit_log(
        app,
        &format!(
            "Авторизация на VPS {} и получение списка контейнеров и ключей...",
            creds.host
        ),
    );
    let sess = connect_ssh(app, creds).await?;
    let (detected_ipv4, detected_ipv6) = detect_vps_public_ips(&sess).await;

    let (_, docker_ps) = run_remote_cmd(
        &sess,
        "command -v docker >/dev/null 2>&1 && docker ps -a --format '{{.Names}}|{{.State}}' 2>/dev/null || true",
    )
    .await
    .unwrap_or((1, String::new()));

    let mut docker_states: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for line in docker_ps.lines() {
        if let Some((name, st)) = line.trim().split_once('|') {
            docker_states.insert(name.trim().to_string(), st.trim().to_string());
        }
    }

    let (legacy_code, legacy_cfg_raw) = run_remote_cmd(&sess, "cat /etc/sing-box/config.json 2>/dev/null || true")
        .await
        .unwrap_or((1, String::new()));
    let (_, cdirs_raw) = run_remote_cmd(
        &sess,
        "for d in /opt/neuroveil/containers/*; do [ -f \"$d/config.json\" ] && basename \"$d\"; done 2>/dev/null || true",
    )
    .await
    .unwrap_or((1, String::new()));

    let container_ids: Vec<String> = cdirs_raw
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();

    let has_legacy = legacy_code == 0 && !legacy_cfg_raw.trim().is_empty();
    let multi_container_host = container_ids.len() + (if has_legacy { 1 } else { 0 }) > 1;
    let connect_host = resolve_connect_host(creds, detected_ipv6.as_deref());

    let sample_probe_1_cmd = concat!(
        "echo '===TS==='; date +%s%3N 2>/dev/null || echo \"$(date +%s)000\"\n",
        "echo '===IN==='; iptables -nvxL INPUT 2>/dev/null || true\n",
        "echo '===OUT==='; iptables -nvxL OUTPUT 2>/dev/null || true\n",
        "echo '===FWD==='; iptables -nvxL FORWARD 2>/dev/null || true\n",
        "echo '===WG==='; wg show all dump 2>/dev/null || true; awg show all dump 2>/dev/null || true\n",
        "if command -v docker >/dev/null 2>&1; then ",
        "for cn in $(docker ps --format '{{.Names}}' 2>/dev/null); do ",
        "docker exec \"$cn\" sh -c 'wg show all dump 2>/dev/null; awg show all dump 2>/dev/null' 2>/dev/null || true; ",
        "done; fi\n"
    );
    let sample_1_started = std::time::Instant::now();
    let (_, sample_1_raw) = run_remote_cmd(&sess, sample_probe_1_cmd)
        .await
        .unwrap_or((1, String::new()));

    let mut containers: Vec<VpsContainerInfo> = Vec::new();
    let mut container_fallback_ts: std::collections::HashMap<String, i64> =
        std::collections::HashMap::new();
    let mut all_profiles: Vec<VpnProfile> = Vec::new();
    let mut all_multi_groups: Vec<VpsMultiProtocolGroup> = Vec::new();

    if has_legacy {
        let (_, legacy_status_out) = run_remote_cmd(&sess, "systemctl is-active sing-box 2>/dev/null || echo inactive")
            .await
            .unwrap_or((1, "inactive".to_string()));
        let (_, real_raw) = run_remote_cmd(&sess, "cat /etc/sing-box/reality.json 2>/dev/null || true").await.unwrap_or((1, String::new()));
        let (_, awg_raw) = run_remote_cmd(&sess, "cat /etc/sing-box/awg.json 2>/dev/null || true").await.unwrap_or((1, String::new()));
        let (_, awg2_raw) = run_remote_cmd(&sess, "cat /etc/sing-box/awg2.json 2>/dev/null || true").await.unwrap_or((1, String::new()));
        let (_, wg_raw) = run_remote_cmd(&sess, "cat /etc/sing-box/wg.json 2>/dev/null || true").await.unwrap_or((1, String::new()));
        let (_, enigma_raw) = run_remote_cmd(&sess, "cat /etc/sing-box/enigma.json 2>/dev/null || true").await.unwrap_or((1, String::new()));
        let (_, hydra_raw) = run_remote_cmd(&sess, "cat /etc/sing-box/hydra.json 2>/dev/null || true").await.unwrap_or((1, String::new()));
        let (_, multi_raw) = run_remote_cmd(&sess, "cat /etc/sing-box/multi_protocols.json 2>/dev/null || true").await.unwrap_or((1, String::new()));

        if let Ok(cfg) = serde_json::from_str::<serde_json::Value>(&legacy_cfg_raw) {
            let (mut profs, protos, ports) = parse_container_profiles(
                "legacy-singbox",
                &connect_host,
                creds,
                &cfg,
                &real_raw,
                &awg_raw,
                &awg2_raw,
                &wg_raw,
                &enigma_raw,
                &hydra_raw,
                creds.enable_port_hopping,
                multi_container_host,
            );
            let m_groups = apply_multi_groups(&mut profs, "legacy-singbox", &multi_raw);
            let client_count = profs.len();
            all_profiles.extend(profs);
            all_multi_groups.extend(m_groups);
            containers.push(VpsContainerInfo {
                id: "legacy-singbox".to_string(),
                name: "Основной сервис (sing-box)".to_string(),
                runtime: "systemd".to_string(),
                status: if legacy_status_out.trim() == "active" { "running".to_string() } else { "stopped".to_string() },
                created_at: "Системный (/etc/sing-box)".to_string(),
                protocols: protos,
                ports,
                client_count,
                is_legacy: true,
            });
        }
    }

    for cid in &container_ids {
        let cdir = format!("/opt/neuroveil/containers/{}", cid);
        let (_, raw_cfg) = run_remote_cmd(&sess, &format!("cat \"{}/config.json\" 2>/dev/null || true", cdir))
            .await
            .unwrap_or((1, String::new()));
        let Ok(cfg) = serde_json::from_str::<serde_json::Value>(&raw_cfg) else {
            continue;
        };
        let (_, meta_raw) = run_remote_cmd(&sess, &format!("cat \"{}/meta.json\" 2>/dev/null || true", cdir))
            .await
            .unwrap_or((1, String::new()));
        let (_, real_raw) = run_remote_cmd(&sess, &format!("cat \"{}/reality.json\" 2>/dev/null || true", cdir))
            .await
            .unwrap_or((1, String::new()));
        let (_, awg_raw) = run_remote_cmd(&sess, &format!("cat \"{}/awg.json\" 2>/dev/null || true", cdir))
            .await
            .unwrap_or((1, String::new()));
        let (_, awg2_raw) = run_remote_cmd(&sess, &format!("cat \"{}/awg2.json\" 2>/dev/null || true", cdir))
            .await
            .unwrap_or((1, String::new()));
        let (_, wg_raw) = run_remote_cmd(&sess, &format!("cat \"{}/wg.json\" 2>/dev/null || true", cdir))
            .await
            .unwrap_or((1, String::new()));
        let (_, enigma_raw) = run_remote_cmd(&sess, &format!("cat \"{}/enigma.json\" 2>/dev/null || true", cdir))
            .await
            .unwrap_or((1, String::new()));
        let (_, hydra_raw) = run_remote_cmd(&sess, &format!("cat \"{}/hydra.json\" 2>/dev/null || true", cdir))
            .await
            .unwrap_or((1, String::new()));
        let (_, veil_raw) = run_remote_cmd(&sess, &format!("cat \"{}/veil.json\" 2>/dev/null || true", cdir))
            .await
            .unwrap_or((1, String::new()));
        let (_, obscure_raw) = run_remote_cmd(&sess, &format!("cat \"{}/obscure.json\" 2>/dev/null || true", cdir))
            .await
            .unwrap_or((1, String::new()));
        let (_, multi_raw) = run_remote_cmd(&sess, &format!("cat \"{}/multi_protocols.json\" 2>/dev/null || true", cdir))
            .await
            .unwrap_or((1, String::new()));

        let meta = serde_json::from_str::<serde_json::Value>(&meta_raw).ok();
        let runtime = meta
            .as_ref()
            .and_then(|m| m["runtime"].as_str())
            .unwrap_or("systemd")
            .to_string();
        let c_name = meta
            .as_ref()
            .and_then(|m| m["name"].as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("Контейнер {}", cid));
        let created_at = meta
            .as_ref()
            .and_then(|m| m["created_at"].as_str())
            .unwrap_or("")
            .to_string();
        if created_at.trim().is_empty() {
            let (_, mtime_out) = run_remote_cmd(
                &sess,
                &format!(
                    "stat -c %Y \"{cdir}/meta.json\" 2>/dev/null || stat -c %Y \"{cdir}/config.json\" 2>/dev/null || echo 0",
                    cdir = cdir
                ),
            )
            .await
            .unwrap_or((1, String::new()));
            if let Ok(ts) = mtime_out.trim().parse::<i64>() {
                if ts > 0 {
                    container_fallback_ts.insert(cid.clone(), ts);
                }
            }
        }
        let enable_port_hopping = meta
            .as_ref()
            .and_then(|m| m["enable_port_hopping"].as_bool())
            .unwrap_or(false);

        let mut status_str = if runtime == "docker" {
            let dname = meta
                .as_ref()
                .and_then(|m| m["docker_name"].as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("neuroveil-{}", cid));
            match docker_states.get(&dname).map(|s| s.as_str()) {
                Some("running") => "running".to_string(),
                _ => "stopped".to_string(),
            }
        } else {
            let sname = meta
                .as_ref()
                .and_then(|m| m["service_name"].as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("neuroveil-{}", cid));
            let (_, act_out) = run_remote_cmd(&sess, &format!("systemctl is-active \"{}\" 2>/dev/null || echo inactive", sname))
                .await
                .unwrap_or((1, "inactive".to_string()));
            if act_out.trim() == "active" {
                "running".to_string()
            } else {
                "stopped".to_string()
            }
        };

        if status_str != "running" && (!veil_raw.trim().is_empty() || !obscure_raw.trim().is_empty()) {
            let check_vo_cmd = format!(
                "if systemctl is-active --quiet \"neuroveil-veil-{cid}\" 2>/dev/null || \
                 systemctl is-active --quiet \"neuroveil-obscure-{cid}\" 2>/dev/null || \
                 ([ -f \"{cdir}/veil.pid\" ] && kill -0 \"$(cat \"{cdir}/veil.pid\" 2>/dev/null)\" 2>/dev/null) || \
                 ([ -f \"{cdir}/obscure.pid\" ] && kill -0 \"$(cat \"{cdir}/obscure.pid\" 2>/dev/null)\" 2>/dev/null); then echo active; else echo inactive; fi",
                cid = cid,
                cdir = cdir
            );
            let (_, vo_out) = run_remote_cmd(&sess, &check_vo_cmd)
                .await
                .unwrap_or((1, "inactive".to_string()));
            if vo_out.trim() == "active" {
                status_str = "running".to_string();
            }
        }

        let (mut profs, mut protos, mut ports) = parse_container_profiles(
            cid,
            &connect_host,
            creds,
            &cfg,
            &real_raw,
            &awg_raw,
            &awg2_raw,
            &wg_raw,
            &enigma_raw,
            &hydra_raw,
            enable_port_hopping,
            multi_container_host,
        );

        let cid_suffix = if multi_container_host {
            format!(" [{}]", cid)
        } else {
            String::new()
        };

        if let Ok(vj) = serde_json::from_str::<serde_json::Value>(&veil_raw) {
            let v_port = vj.get("port").and_then(|v| v.as_u64()).unwrap_or(2083) as u16;
            let v_secret = vj.get("secret").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            let v_sni = vj.get("sni").and_then(|v| v.as_str()).unwrap_or("www.cloudflare.com").trim().to_string();
            let v_fp = vj.get("cert_sha256").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            let v_padding = vj.get("padding").and_then(|v| v.as_bool()).unwrap_or(true);
            let v_fallback = vj.get("auto_fallback").and_then(|v| v.as_bool()).unwrap_or(true);
            if !v_secret.is_empty() && v_port > 0 {
                let clients_arr = vj.get("clients").and_then(|v| v.as_array());
                if let Some(clients) = clients_arr.filter(|a| !a.is_empty()) {
                    for cl in clients {
                        let cl_id = cl.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        let cl_name = cl.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
                        let display_name = if cl_id == "default" || cl_name.is_empty() {
                            format!("Veil QUIC ({}){}", format_host_port(&connect_host, v_port), cid_suffix)
                        } else {
                            format!("{} (Veil Hybrid){}", cl_name, cid_suffix)
                        };
                        let mut vp = VpnProfile {
                            id: Uuid::new_v4().to_string(),
                            name: display_name,
                            protocol: "veil".to_string(),
                            server: connect_host.clone(),
                            port: v_port,
                            sni: v_sni.clone(),
                            password: v_secret.clone(),
                            veil_secret: Some(v_secret.clone()),
                            veil_cert_sha256: v_fp.clone(),
                            veil_padding: Some(v_padding),
                            veil_auto_fallback: Some(v_fallback),
                            up_mbps: 100,
                            down_mbps: 100,
                            pinned_on_pc: Some(cl_id == "default"),
                            container_id: Some(cid.clone()),
                            ..Default::default()
                        };
                        vp.uri = build_profile_uri(&vp);
                        profs.push(vp);
                    }
                } else {
                    let mut vp = VpnProfile {
                        id: Uuid::new_v4().to_string(),
                        name: format!("Veil QUIC ({}){}", format_host_port(&connect_host, v_port), cid_suffix),
                        protocol: "veil".to_string(),
                        server: connect_host.clone(),
                        port: v_port,
                        sni: v_sni,
                        password: v_secret.clone(),
                        veil_secret: Some(v_secret),
                        veil_cert_sha256: v_fp,
                        veil_padding: Some(v_padding),
                        veil_auto_fallback: Some(v_fallback),
                        up_mbps: 100,
                        down_mbps: 100,
                        pinned_on_pc: Some(true),
                        container_id: Some(cid.clone()),
                        ..Default::default()
                    };
                    vp.uri = build_profile_uri(&vp);
                    profs.push(vp);
                }
                if !protos.iter().any(|p| p == "Veil") {
                    protos.push("Veil".to_string());
                }
                if !ports.contains(&v_port) {
                    ports.push(v_port);
                }
            }
        }

        if let Ok(oj) = serde_json::from_str::<serde_json::Value>(&obscure_raw) {
            let o_port = oj.get("port").and_then(|v| v.as_u64()).unwrap_or(2087) as u16;
            let o_secret = oj.get("secret").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            let o_sni = oj.get("sni").and_then(|v| v.as_str()).unwrap_or("www.cloudflare.com").trim().to_string();
            let o_fp = oj.get("cert_sha256").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            let o_mode = oj.get("mode").and_then(|v| v.as_str()).unwrap_or("h2").trim().to_string();
            let o_relay = oj.get("relay_url").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            let o_padding = oj.get("padding").and_then(|v| v.as_bool()).unwrap_or(true);
            let o_chunk_kb = oj.get("chunk_kb").and_then(|v| v.as_u64()).unwrap_or(10) as u16;
            let o_pool_size = oj.get("pool_size").and_then(|v| v.as_u64()).unwrap_or(3) as u16;
            if !o_secret.is_empty() && o_port > 0 {
                let o_label = if o_mode.eq_ignore_ascii_case("split") {
                    "Obscure Split-HTTP"
                } else {
                    "Obscure Stealth H2"
                };
                let clients_arr = oj.get("clients").and_then(|v| v.as_array());
                if let Some(clients) = clients_arr.filter(|a| !a.is_empty()) {
                    for cl in clients {
                        let cl_id = cl.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        let cl_name = cl.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
                        let display_name = if cl_id == "default" || cl_name.is_empty() {
                            format!("{} ({}){}", o_label, format_host_port(&connect_host, o_port), cid_suffix)
                        } else {
                            format!("{} (Obscure Stealth){}", cl_name, cid_suffix)
                        };
                        let mut op = VpnProfile {
                            id: Uuid::new_v4().to_string(),
                            name: display_name,
                            protocol: "obscure".to_string(),
                            server: connect_host.clone(),
                            port: o_port,
                            sni: o_sni.clone(),
                            password: o_secret.clone(),
                            veil_secret: Some(o_secret.clone()),
                            veil_cert_sha256: o_fp.clone(),
                            veil_padding: Some(o_padding),
                            obscure_mode: Some(o_mode.clone()),
                            obscure_relay_url: o_relay.clone(),
                            obscure_chunk_kb: Some(o_chunk_kb),
                            obscure_pool_size: Some(o_pool_size),
                            up_mbps: 100,
                            down_mbps: 100,
                            pinned_on_pc: Some(cl_id == "default"),
                            container_id: Some(cid.clone()),
                            ..Default::default()
                        };
                        op.uri = build_profile_uri(&op);
                        profs.push(op);
                    }
                } else {
                    let mut op = VpnProfile {
                        id: Uuid::new_v4().to_string(),
                        name: format!("{} ({}){}", o_label, format_host_port(&connect_host, o_port), cid_suffix),
                        protocol: "obscure".to_string(),
                        server: connect_host.clone(),
                        port: o_port,
                        sni: o_sni,
                        password: o_secret.clone(),
                        veil_secret: Some(o_secret),
                        veil_cert_sha256: o_fp,
                        veil_padding: Some(o_padding),
                        obscure_mode: Some(o_mode),
                        obscure_relay_url: o_relay,
                        obscure_chunk_kb: Some(o_chunk_kb),
                        obscure_pool_size: Some(o_pool_size),
                        up_mbps: 100,
                        down_mbps: 100,
                        pinned_on_pc: Some(true),
                        container_id: Some(cid.clone()),
                        ..Default::default()
                    };
                    op.uri = build_profile_uri(&op);
                    profs.push(op);
                }
                if !protos.iter().any(|p| p == "Obscure") {
                    protos.push("Obscure".to_string());
                }
                if !ports.contains(&o_port) {
                    ports.push(o_port);
                }
            }
        }

        let m_groups = apply_multi_groups(&mut profs, cid, &multi_raw);
        let client_count = profs.len();
        all_profiles.extend(profs);
        all_multi_groups.extend(m_groups);

        containers.push(VpsContainerInfo {
            id: cid.clone(),
            name: c_name,
            runtime,
            status: status_str,
            created_at,
            protocols: protos,
            ports,
            client_count,
            is_legacy: false,
        });
    }

    let elapsed_before_sample_2 = sample_1_started.elapsed();
    if elapsed_before_sample_2 < std::time::Duration::from_millis(450) {
        tokio::time::sleep(
            std::time::Duration::from_millis(450).saturating_sub(elapsed_before_sample_2),
        )
        .await;
    }

    let sample_probe_2_cmd = concat!(
        "echo '===TS==='; date +%s%3N 2>/dev/null || echo \"$(date +%s)000\"\n",
        "echo '===NOW==='; date +%s 2>/dev/null || echo 0\n",
        "echo '===IN==='; iptables -nvxL INPUT 2>/dev/null || true\n",
        "echo '===OUT==='; iptables -nvxL OUTPUT 2>/dev/null || true\n",
        "echo '===FWD==='; iptables -nvxL FORWARD 2>/dev/null || true\n",
        "echo '===WG==='; wg show all dump 2>/dev/null || true; awg show all dump 2>/dev/null || true\n",
        "if command -v docker >/dev/null 2>&1; then ",
        "for cn in $(docker ps --format '{{.Names}}' 2>/dev/null); do ",
        "docker exec \"$cn\" sh -c 'wg show all dump 2>/dev/null; awg show all dump 2>/dev/null' 2>/dev/null || true; ",
        "done; fi\n",
        "echo '===SS_TCP==='; ss -Hnt state established 2>/dev/null || true\n",
        "echo '===CONNTRACK==='; (conntrack -L 2>/dev/null || cat /proc/net/nf_conntrack 2>/dev/null) | head -n 450 || true\n"
    );
    let (_, sample_2_raw) = run_remote_cmd(&sess, sample_probe_2_cmd)
        .await
        .unwrap_or((1, String::new()));
    let fallback_elapsed_ms = sample_1_started.elapsed().as_millis().max(1) as u64;

    let extract_section = |raw: &str, marker: &str| -> String {
        let mut out = String::new();
        let mut active = false;
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("===") && trimmed.ends_with("===") {
                active = trimmed == marker;
                continue;
            }
            if active {
                out.push_str(line);
                out.push('\n');
            }
        }
        out
    };

    let ipt_in_1 = extract_section(&sample_1_raw, "===IN===");
    let ipt_out_1 = extract_section(&sample_1_raw, "===OUT===");
    let ipt_fwd_1 = extract_section(&sample_1_raw, "===FWD===");
    let wg_dump_1 = extract_section(&sample_1_raw, "===WG===");
    let ts1_ms = extract_section(&sample_1_raw, "===TS===")
        .trim()
        .parse::<u64>()
        .unwrap_or(0);

    let ipt_in_raw = extract_section(&sample_2_raw, "===IN===");
    let ipt_out_raw = extract_section(&sample_2_raw, "===OUT===");
    let ipt_fwd_raw = extract_section(&sample_2_raw, "===FWD===");
    let wg_dump_2 = extract_section(&sample_2_raw, "===WG===");
    let ss_tcp_raw = extract_section(&sample_2_raw, "===SS_TCP===");
    let conntrack_raw = extract_section(&sample_2_raw, "===CONNTRACK===");
    let ts2_ms = extract_section(&sample_2_raw, "===TS===")
        .trim()
        .parse::<u64>()
        .unwrap_or(0);
    let server_now_secs = extract_section(&sample_2_raw, "===NOW===")
        .trim()
        .parse::<u64>()
        .unwrap_or(0);
    let sample_elapsed_ms = if ts2_ms > ts1_ms && ts1_ms > 0 {
        (ts2_ms - ts1_ms).max(200)
    } else {
        fallback_elapsed_ms.max(200)
    };

    #[derive(Clone, Copy, Default)]
    struct WgPeerSample {
        latest_handshake: u64,
        rx_bytes: u64,
        tx_bytes: u64,
    }

    let parse_wg_dump = |raw: &str| -> (
        std::collections::HashMap<(u16, String), WgPeerSample>,
        std::collections::HashMap<String, WgPeerSample>,
    ) {
        let mut iface_ports: std::collections::HashMap<String, u16> =
            std::collections::HashMap::new();
        let mut by_port_ip: std::collections::HashMap<(u16, String), WgPeerSample> =
            std::collections::HashMap::new();
        let mut by_ip: std::collections::HashMap<String, WgPeerSample> =
            std::collections::HashMap::new();

        for line in raw.lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() == 5 {
                if let Ok(lp) = cols[3].trim().parse::<u16>() {
                    iface_ports.insert(cols[0].trim().to_string(), lp);
                }
            } else if cols.len() >= 8 {
                let iface = cols[0].trim();
                let port = iface_ports.get(iface).copied().unwrap_or(0);
                let allowed = cols[4].trim();
                let latest_handshake = cols[5].trim().parse::<u64>().unwrap_or(0);
                let rx_bytes = cols[6].trim().parse::<u64>().unwrap_or(0);
                let tx_bytes = cols[7].trim().parse::<u64>().unwrap_or(0);
                let sample = WgPeerSample {
                    latest_handshake,
                    rx_bytes,
                    tx_bytes,
                };
                for cidr in allowed.split(',') {
                    let ip_clean = cidr.split('/').next().unwrap_or("").trim();
                    if ip_clean.parse::<std::net::Ipv4Addr>().is_ok() {
                        if port > 0 {
                            by_port_ip.insert((port, ip_clean.to_string()), sample);
                        }
                        by_ip
                            .entry(ip_clean.to_string())
                            .and_modify(|prev| {
                                if sample.latest_handshake > prev.latest_handshake
                                    || (sample.latest_handshake == prev.latest_handshake
                                        && sample.rx_bytes + sample.tx_bytes
                                            > prev.rx_bytes + prev.tx_bytes)
                                {
                                    *prev = sample;
                                }
                            })
                            .or_insert(sample);
                    }
                }
            }
        }
        (by_port_ip, by_ip)
    };

    let (wg_port_ip_1, wg_ip_1) = parse_wg_dump(&wg_dump_1);
    let (wg_port_ip_2, wg_ip_2) = parse_wg_dump(&wg_dump_2);

    let mut tcp_conns_by_port: std::collections::HashMap<u16, u32> =
        std::collections::HashMap::new();
    for line in ss_tcp_raw.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() >= 4 {
            let local_addr = cols[2];
            if let Some((_, p_str)) = local_addr.rsplit_once(':') {
                if let Ok(lp) = p_str.parse::<u16>() {
                    *tcp_conns_by_port.entry(lp).or_insert(0) += 1;
                }
            }
        }
    }

    let mut udp_conns_by_port: std::collections::HashMap<u16, u32> =
        std::collections::HashMap::new();
    for line in conntrack_raw.lines() {
        let trimmed = line.trim();
        if !trimmed.contains("udp") {
            continue;
        }
        let is_assured = trimmed.contains("[ASSURED]");
        let mut first_dport: Option<u16> = None;
        let mut first_dst_loopback = false;
        for tok in trimmed.split_whitespace() {
            if first_dport.is_none() {
                if let Some(val) = tok.strip_prefix("dport=") {
                    if let Ok(p) = val.parse::<u16>() {
                        first_dport = Some(p);
                    }
                } else if let Some(val) = tok.strip_prefix("dst=") {
                    if val == "127.0.0.1" || val == "::1" {
                        first_dst_loopback = true;
                    }
                }
            }
        }
        if is_assured && !first_dst_loopback {
            if let Some(dp) = first_dport {
                *udp_conns_by_port.entry(dp).or_insert(0) += 1;
            }
        }
    }

    let parse_port_bytes = |raw: &str, marker_prefix: &str, port: u16| -> u64 {
        let needle = format!("{}:{}", marker_prefix, port);
        let mut sum = 0u64;
        for line in raw.lines() {
            if line.split_whitespace().any(|tok| tok == needle) {
                let mut parts = line.split_whitespace();
                let _pkts = parts.next();
                if let Some(bytes_str) = parts.next() {
                    if let Ok(b) = bytes_str.parse::<u64>() {
                        sum = sum.saturating_add(b);
                    }
                }
            }
        }
        sum
    };

    let parse_ip_bytes = |raw: &str, ip_clean: &str, is_src: bool| -> u64 {
        let mut sum = 0u64;
        for line in raw.lines() {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() >= 9 {
                let bytes_val = cols[1].parse::<u64>().unwrap_or(0);
                let src = cols[7].trim_end_matches("/32");
                let dst = cols[8].trim_end_matches("/32");
                if (is_src && src == ip_clean) || (!is_src && dst == ip_clean) {
                    sum = sum.saturating_add(bytes_val);
                }
            }
        }
        sum
    };

    let mut acct_setup = String::new();
    for p in &mut all_profiles {
        let port = p.port;
        let is_tcp = p.protocol == "vless"
            || p.protocol == "vless_ws"
            || p.protocol == "webrtc"
            || p.protocol == "shadowsocks"
            || p.protocol == "shadowtls"
            || p.protocol == "ssh"
            || is_hydra_protocol(&p.protocol)
            || is_veil_family_protocol(&p.protocol);
        let is_udp = p.protocol != "vless"
            && p.protocol != "vless_ws"
            && p.protocol != "webrtc"
            && p.protocol != "shadowtls"
            && p.protocol != "ssh"
            && !is_hydra_protocol(&p.protocol)
            && !is_obscure_protocol(&p.protocol);
        if is_tcp {
            acct_setup.push_str(&format!(
                "iptables -C INPUT -p tcp --dport {port} -j ACCEPT 2>/dev/null || iptables -I INPUT -p tcp --dport {port} -j ACCEPT 2>/dev/null || true\n\
                 iptables -C OUTPUT -p tcp --sport {port} -j ACCEPT 2>/dev/null || iptables -I OUTPUT -p tcp --sport {port} -j ACCEPT 2>/dev/null || true\n"
            ));
        }
        if is_udp {
            acct_setup.push_str(&format!(
                "iptables -C INPUT -p udp --dport {port} -j ACCEPT 2>/dev/null || iptables -I INPUT -p udp --dport {port} -j ACCEPT 2>/dev/null || true\n\
                 iptables -C OUTPUT -p udp --sport {port} -j ACCEPT 2>/dev/null || iptables -I OUTPUT -p udp --sport {port} -j ACCEPT 2>/dev/null || true\n"
            ));
        }
        let port_up_1 = parse_port_bytes(&ipt_in_1, "dpt", port);
        let port_dn_1 = parse_port_bytes(&ipt_out_1, "spt", port);
        let port_up_2 = parse_port_bytes(&ipt_in_raw, "dpt", port);
        let port_dn_2 = parse_port_bytes(&ipt_out_raw, "spt", port);
        let mut up_b = port_up_2;
        let mut down_b = port_dn_2;
        let mut handled_per_peer = false;

        if let Some(ref peer_ip_cidr) = p.awg_local_address {
            let ip_only = peer_ip_cidr.split('/').next().unwrap_or("").trim();
            if ip_only.parse::<std::net::Ipv4Addr>().is_ok() {
                acct_setup.push_str(&format!(
                    "iptables -C FORWARD -s {ip}/32 -j ACCEPT 2>/dev/null || iptables -I FORWARD -s {ip}/32 -j ACCEPT 2>/dev/null || true\n\
                     iptables -C FORWARD -d {ip}/32 -j ACCEPT 2>/dev/null || iptables -I FORWARD -d {ip}/32 -j ACCEPT 2>/dev/null || true\n",
                    ip = ip_only
                ));
                let peer_up_1 = parse_ip_bytes(&ipt_fwd_1, ip_only, true);
                let peer_dn_1 = parse_ip_bytes(&ipt_fwd_1, ip_only, false);
                let peer_up_2 = parse_ip_bytes(&ipt_fwd_raw, ip_only, true);
                let peer_dn_2 = parse_ip_bytes(&ipt_fwd_raw, ip_only, false);

                let wg1 = wg_port_ip_1
                    .get(&(port, ip_only.to_string()))
                    .or_else(|| wg_ip_1.get(ip_only))
                    .copied();
                let wg2 = wg_port_ip_2
                    .get(&(port, ip_only.to_string()))
                    .or_else(|| wg_ip_2.get(ip_only))
                    .copied();

                if let Some(w2) = wg2 {
                    handled_per_peer = true;
                    up_b = peer_up_2.max(w2.rx_bytes);
                    down_b = peer_dn_2.max(w2.tx_bytes);
                    let wg_delta = wg1
                        .map(|w1| {
                            w2.rx_bytes
                                .saturating_sub(w1.rx_bytes)
                                .saturating_add(w2.tx_bytes.saturating_sub(w1.tx_bytes))
                        })
                        .unwrap_or(0);
                    let fwd_delta = peer_up_2
                        .saturating_sub(peer_up_1)
                        .saturating_add(peer_dn_2.saturating_sub(peer_dn_1));
                    let peer_delta = wg_delta.max(fwd_delta);
                    if peer_delta > 0 {
                        p.vps_data_flowing = true;
                        p.vps_is_active = true;
                        p.vps_active_bps =
                            peer_delta.saturating_mul(1000) / sample_elapsed_ms;
                    }
                    if w2.latest_handshake > 0 && server_now_secs >= w2.latest_handshake {
                        let age = server_now_secs - w2.latest_handshake;
                        p.vps_last_handshake_secs = Some(age);
                        if age <= 180 {
                            p.vps_is_active = true;
                        }
                    }
                    if p.vps_is_active {
                        p.vps_active_conns = 1;
                    }
                } else if peer_up_2 > 0 || peer_dn_2 > 0 {
                    handled_per_peer = true;
                    up_b = peer_up_2;
                    down_b = peer_dn_2;
                    let fwd_delta = peer_up_2
                        .saturating_sub(peer_up_1)
                        .saturating_add(peer_dn_2.saturating_sub(peer_dn_1));
                    if fwd_delta > 0 {
                        p.vps_data_flowing = true;
                        p.vps_is_active = true;
                        p.vps_active_bps =
                            fwd_delta.saturating_mul(1000) / sample_elapsed_ms;
                        p.vps_active_conns = 1;
                    }
                }
            }
        }

        if !handled_per_peer {
            let port_delta = port_up_2
                .saturating_sub(port_up_1)
                .saturating_add(port_dn_2.saturating_sub(port_dn_1));
            let tcp_c = if is_tcp {
                tcp_conns_by_port.get(&port).copied().unwrap_or(0)
            } else {
                0
            };
            let udp_c = if is_udp {
                udp_conns_by_port.get(&port).copied().unwrap_or(0)
            } else {
                0
            };
            let conns = tcp_c.saturating_add(udp_c);
            p.vps_active_conns = conns;
            if port_delta > 0 {
                p.vps_data_flowing = true;
                p.vps_is_active = true;
                p.vps_active_bps = port_delta.saturating_mul(1000) / sample_elapsed_ms;
            }
            if conns > 0 {
                p.vps_is_active = true;
            }
        }

        p.total_up_bytes = up_b;
        p.total_down_bytes = down_b;
    }

    if !acct_setup.is_empty() {
        let _ = run_remote_cmd(&sess, &acct_setup).await;
    }
    let (_, antisleep_out) = run_remote_cmd(
        &sess,
        "if command -v systemctl >/dev/null 2>&1 && [ -d /run/systemd/system ]; then systemctl is-active neuroveil-antisleep.service 2>/dev/null || echo inactive; elif [ -f /var/run/neuroveil-antisleep.pid ] && kill -0 \"$(cat /var/run/neuroveil-antisleep.pid 2>/dev/null)\" 2>/dev/null; then echo active; else echo inactive; fi",
    )
    .await
    .unwrap_or((1, "inactive".to_string()));
    let anti_sleep_enabled = antisleep_out.lines().any(|l| l.trim() == "active");

    let (_, ufw_out) = run_remote_cmd(
        &sess,
        "if command -v ufw >/dev/null 2>&1 && ufw status 2>/dev/null | head -n 1 | grep -qi \"active\"; then echo active; else echo inactive; fi",
    )
    .await
    .unwrap_or((1, "inactive".to_string()));
    let ufw_enabled = ufw_out.lines().any(|l| l.trim() == "active");

    let (_, block_ru_out) = run_remote_cmd(
        &sess,
        "if [ -f /opt/neuroveil/block_ru.enabled ] || grep -qE '\"geoip-ru\"|\"\\.xn--p1ai\"' /etc/sing-box/config.json /opt/neuroveil/containers/*/config.json 2>/dev/null; then echo active; else echo inactive; fi",
    )
    .await
    .unwrap_or((1, "inactive".to_string()));
    let block_ru_enabled = block_ru_out.lines().any(|l| l.trim() == "active");

    let (ssh_password_auth_enabled, ssh_authorized_keys) = probe_vps_ssh_state(&sess).await;

    let (_, qemu_out) = run_remote_cmd(
        &sess,
        r#"
if command -v systemctl >/dev/null 2>&1; then
    if systemctl is-active --quiet qemu-guest-agent.service 2>/dev/null; then
        echo "ACTIVE"
    elif systemctl list-unit-files qemu-guest-agent.service 2>/dev/null | grep -q qemu-guest-agent; then
        echo "INACTIVE"
    else
        echo "ABSENT"
    fi
else
    echo "ABSENT"
fi
"#,
    )
    .await
    .unwrap_or((1, "ABSENT".to_string()));
    let qemu_agent_active: Option<bool> = if qemu_out.lines().any(|l| l.trim() == "ACTIVE") {
        Some(true)
    } else if qemu_out.lines().any(|l| l.trim() == "INACTIVE") {
        Some(false)
    } else {
        None
    };

    let (_, logins_out) = run_remote_cmd(
        &sess,
        r#"
(grep -hE "Accepted (publickey|password)" /var/log/auth.log /var/log/auth.log.1 2>/dev/null || journalctl -u ssh -u sshd --no-pager -n 120 2>/dev/null | grep -E "Accepted (publickey|password)" || true) | tail -n 12
"#,
    )
    .await
    .unwrap_or((1, String::new()));

    let mut ssh_recent_logins: Vec<VpsSshLoginEntry> = Vec::new();
    for line in logins_out.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let method = if t.contains("Accepted publickey") {
            "publickey"
        } else if t.contains("Accepted password") {
            "password"
        } else {
            continue;
        };
        let timestamp = t.split_whitespace().take(3).collect::<Vec<_>>().join(" ");
        let ts_clean = if timestamp.contains('T') {
            t.split_whitespace().next().unwrap_or("").to_string()
        } else {
            timestamp
        };
        let user = t
            .split(" for ")
            .nth(1)
            .and_then(|s| s.split_whitespace().next())
            .unwrap_or("root")
            .to_string();
        let ip = t
            .split(" from ")
            .nth(1)
            .and_then(|s| s.split_whitespace().next())
            .unwrap_or("")
            .to_string();
        let key_fingerprint = t
            .split("SHA256:")
            .nth(1)
            .and_then(|s| s.split_whitespace().next())
            .map(|h| format!("SHA256:{}", h))
            .unwrap_or_default();
        ssh_recent_logins.push(VpsSshLoginEntry {
            timestamp: ts_clean,
            method: method.to_string(),
            user,
            ip,
            key_fingerprint,
            suspicious: false,
        });
    }
    ssh_recent_logins.reverse();

    let mut ssh_security_warnings: Vec<String> = Vec::new();
    if qemu_agent_active == Some(true) {
        ssh_security_warnings.push(
            "qemu-guest-agent активен — панель хостера может выполнять команды и добавлять SSH-ключи внутрь VPS.".to_string(),
        );
    }
    if ssh_password_auth_enabled {
        ssh_security_warnings.push(
            "Вход по паролю SSH включён — рекомендуется установить ключ Ed25519 и отключить пароли.".to_string(),
        );
    }
    for k in &ssh_authorized_keys {
        let lc = k.comment.to_lowercase();
        if lc.contains("temp-collector") || lc.contains("avps-temp") {
            ssh_security_warnings.push(format!(
                "Обнаружен подозрительный временный SSH-ключ: «{}»! Рекомендуется удалить его и проверить входы.",
                k.comment
            ));
        }
    }

    let parse_container_created_ts = |raw: &str| -> Option<i64> {
        let s = raw.trim();
        if s.is_empty() {
            return None;
        }
        if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(s) {
            return Some(dt.timestamp());
        }
        for fmt in [
            "%Y-%m-%d %H:%M:%S",
            "%Y-%m-%d %H:%M",
            "%d.%m.%Y %H:%M:%S",
            "%d.%m.%Y %H:%M",
            "%Y-%m-%d",
            "%d.%m.%Y",
        ] {
            if let Ok(ndt) = chrono::NaiveDateTime::parse_from_str(s, fmt) {
                return Some(ndt.and_utc().timestamp());
            }
            if let Ok(nd) = chrono::NaiveDate::parse_from_str(s, fmt) {
                if let Some(ndt) = nd.and_hms_opt(0, 0, 0) {
                    return Some(ndt.and_utc().timestamp());
                }
            }
        }
        None
    };

    let extract_container_num = |name: &str| -> u64 {
        if let Some(pos) = name.find('#') {
            let digits: String = name[pos + 1..]
                .chars()
                .take_while(|ch| ch.is_ascii_digit())
                .collect();
            if let Ok(n) = digits.parse::<u64>() {
                return n;
            }
        }
        u64::MAX
    };

    containers.sort_by(|a, b| {
        let a_legacy = if a.is_legacy { 0u8 } else { 1u8 };
        let b_legacy = if b.is_legacy { 0u8 } else { 1u8 };
        let a_ts = parse_container_created_ts(&a.created_at)
            .or_else(|| container_fallback_ts.get(&a.id).copied())
            .unwrap_or(i64::MAX);
        let b_ts = parse_container_created_ts(&b.created_at)
            .or_else(|| container_fallback_ts.get(&b.id).copied())
            .unwrap_or(i64::MAX);
        let a_num = extract_container_num(&a.name);
        let b_num = extract_container_num(&b.name);
        (a_legacy, a_ts, a_num, &a.id).cmp(&(b_legacy, b_ts, b_num, &b.id))
    });

    let _ = sess
        .disconnect(russh::Disconnect::ByApplication, "done", "en")
        .await;

    emit_log(
        app,
        &format!(
            "Успешно авторизовано на сервере. Контейнеров: {}, ключей: {}, мульти-групп: {}",
            containers.len(),
            all_profiles.len(),
            all_multi_groups.len()
        ),
    );

    Ok(VpsAdminState {
        containers,
        profiles: all_profiles,
        multi_groups: all_multi_groups,
        anti_sleep_enabled,
        ufw_enabled,
        block_ru_enabled,
        ssh_password_auth_enabled,
        ssh_authorized_keys,
        qemu_agent_active,
        ssh_recent_logins,
        ssh_security_warnings,
        detected_ipv4,
        detected_ipv6,
    })
}

#[derive(Clone, Copy, Default)]
struct LiveWgPeerSample {
    latest_handshake: u64,
    rx_bytes: u64,
    tx_bytes: u64,
}

#[derive(Default)]
struct LiveTrafficSnapshot {
    ts_ms: u64,
    ipt_in: String,
    ipt_out: String,
    ipt_fwd: String,
    wg_port_ip: std::collections::HashMap<(u16, String), LiveWgPeerSample>,
    wg_ip: std::collections::HashMap<String, LiveWgPeerSample>,
}

struct LiveSshSessionState {
    creds_key: (String, u16, String, u64),
    session: Handle<SshClientHandler>,
    prev_snapshot: Option<LiveTrafficSnapshot>,
    docker_wg_containers: Option<Vec<String>>,
    docker_scan_ticks: u32,
}

fn live_creds_key(creds: &VpsCredentials) -> (String, u16, String, u64) {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    creds.ssh_auth_mode.trim().hash(&mut hasher);
    creds.ssh_proxy.trim().hash(&mut hasher);
    creds.password.hash(&mut hasher);
    creds.ssh_private_key.hash(&mut hasher);
    creds.ssh_key_passphrase.hash(&mut hasher);
    (
        creds.host.trim().to_string(),
        creds.ssh_port,
        creds.username.trim().to_string(),
        hasher.finish(),
    )
}

fn live_ssh_pool() -> &'static tokio::sync::Mutex<Option<LiveSshSessionState>> {
    static POOL: std::sync::OnceLock<tokio::sync::Mutex<Option<LiveSshSessionState>>> =
        std::sync::OnceLock::new();
    POOL.get_or_init(|| tokio::sync::Mutex::new(None))
}

pub async fn stop_vps_live_traffic() {
    let prev = {
        let mut guard = live_ssh_pool().lock().await;
        guard.take()
    };
    if let Some(state) = prev {
        let _ = state
            .session
            .disconnect(russh::Disconnect::ByApplication, "live stopped", "en")
            .await;
    }
}

pub async fn poll_vps_live_traffic(
    app: &AppHandle,
    creds: &VpsCredentials,
    targets: &[VpsLiveProfileTarget],
) -> Result<Vec<VpsLiveProfileStat>, String> {
    if targets.is_empty() {
        return Ok(Vec::new());
    }

    let needs_wg = targets.iter().any(|t| {
        t.awg_local_address
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false)
            || matches!(
                t.protocol.as_str(),
                "wireguard" | "amnezia" | "awg" | "awg_reality"
            )
    });
    let needs_tcp = targets.iter().any(|t| {
        t.protocol == "vless"
            || t.protocol == "vless_ws"
            || t.protocol == "webrtc"
            || t.protocol == "shadowsocks"
            || t.protocol == "shadowtls"
            || t.protocol == "ssh"
            || is_hydra_protocol(&t.protocol)
            || is_veil_family_protocol(&t.protocol)
    });
    let needs_udp = targets.iter().any(|t| {
        t.awg_local_address.is_none()
            && t.protocol != "vless"
            && t.protocol != "vless_ws"
            && t.protocol != "webrtc"
            && t.protocol != "shadowtls"
            && t.protocol != "ssh"
            && !is_hydra_protocol(&t.protocol)
            && !is_obscure_protocol(&t.protocol)
    });

    let key = live_creds_key(creds);
    let mut guard = live_ssh_pool().lock().await;

    let creds_changed = guard
        .as_ref()
        .map(|s| s.creds_key != key)
        .unwrap_or(false);
    if creds_changed {
        if let Some(old) = guard.take() {
            let _ = old
                .session
                .disconnect(russh::Disconnect::ByApplication, "creds changed", "en")
                .await;
        }
    }

    if guard.is_none() {
        let sess = connect_ssh(app, creds).await?;
        *guard = Some(LiveSshSessionState {
            creds_key: key.clone(),
            session: sess,
            prev_snapshot: None,
            docker_wg_containers: None,
            docker_scan_ticks: 0,
        });
    }

    let build_probe_cmd = |cached_containers: &Option<Vec<String>>, rescan_docker: bool| -> String {
        let mut cmd = String::with_capacity(768);
        cmd.push_str("echo '===TS==='; date +%s%3N 2>/dev/null || echo \"$(date +%s)000\"\n");
        cmd.push_str("echo '===NOW==='; date +%s 2>/dev/null || echo 0\n");
        cmd.push_str("echo '===IN==='; iptables -nvxL INPUT 2>/dev/null || true\n");
        cmd.push_str("echo '===OUT==='; iptables -nvxL OUTPUT 2>/dev/null || true\n");
        if needs_wg {
            cmd.push_str("echo '===FWD==='; iptables -nvxL FORWARD 2>/dev/null || true\n");
            cmd.push_str(
                "echo '===WG==='; wg show all dump 2>/dev/null || true; awg show all dump 2>/dev/null || true\n",
            );
            if rescan_docker || cached_containers.is_none() {
                cmd.push_str(
                    "if command -v docker >/dev/null 2>&1; then \
                     echo '===DCONT==='; docker ps --format '{{.Names}}' 2>/dev/null || true; \
                     echo '===DWG==='; for cn in $(docker ps --format '{{.Names}}' 2>/dev/null); do \
                     docker exec \"$cn\" sh -c 'wg show all dump 2>/dev/null; awg show all dump 2>/dev/null' 2>/dev/null || true; \
                     done; fi\n",
                );
            } else if let Some(ref cnames) = cached_containers {
                if !cnames.is_empty() {
                    cmd.push_str("echo '===DWG===';\n");
                    for cn in cnames {
                        if cn
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
                        {
                            cmd.push_str(&format!(
                                "docker exec '{}' sh -c 'wg show all dump 2>/dev/null; awg show all dump 2>/dev/null' 2>/dev/null || true\n",
                                cn
                            ));
                        }
                    }
                }
            }
        }
        if needs_tcp {
            cmd.push_str("echo '===SS_TCP==='; ss -Hnt state established 2>/dev/null || true\n");
        }
        if needs_udp {
            cmd.push_str(
                "echo '===CONNTRACK==='; (conntrack -L -p udp 2>/dev/null || grep -m 250 udp /proc/net/nf_conntrack 2>/dev/null) | head -n 250 || true\n",
            );
        }
        cmd
    };

    let (raw, prev_snapshot_opt) = {
        let mut attempt = 0u8;
        loop {
            let state = guard.as_mut().unwrap();
            let rescan_docker = state.docker_wg_containers.is_none() || state.docker_scan_ticks >= 10;
            let probe_cmd = build_probe_cmd(&state.docker_wg_containers, rescan_docker);
            match run_remote_cmd(&state.session, &probe_cmd).await {
                Ok((_, out)) => {
                    if needs_wg {
                        if rescan_docker {
                            state.docker_scan_ticks = 0;
                        } else {
                            state.docker_scan_ticks = state.docker_scan_ticks.saturating_add(1);
                        }
                    }
                    let prev_snap = state.prev_snapshot.take();
                    break (out, prev_snap);
                }
                Err(e) if attempt == 0 => {
                    attempt += 1;
                    if let Some(old) = guard.take() {
                        let _ = old
                            .session
                            .disconnect(russh::Disconnect::ByApplication, "reconnect", "en")
                            .await;
                    }
                    let sess = connect_ssh(app, creds).await.map_err(|_| e)?;
                    *guard = Some(LiveSshSessionState {
                        creds_key: key.clone(),
                        session: sess,
                        prev_snapshot: None,
                        docker_wg_containers: None,
                        docker_scan_ticks: 0,
                    });
                }
                Err(e) => {
                    let _ = guard.take();
                    return Err(e);
                }
            }
        }
    };

    let extract_section = |src: &str, marker: &str| -> String {
        let mut out = String::new();
        let mut active = false;
        for line in src.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("===") && trimmed.ends_with("===") {
                active = trimmed == marker;
                continue;
            }
            if active {
                out.push_str(line);
                out.push('\n');
            }
        }
        out
    };

    let ipt_in = extract_section(&raw, "===IN===");
    let ipt_out = extract_section(&raw, "===OUT===");
    let ipt_fwd = if needs_wg {
        extract_section(&raw, "===FWD===")
    } else {
        String::new()
    };
    let mut wg_dump = if needs_wg {
        extract_section(&raw, "===WG===")
    } else {
        String::new()
    };
    if needs_wg {
        let dwg = extract_section(&raw, "===DWG===");
        if !dwg.is_empty() {
            wg_dump.push('\n');
            wg_dump.push_str(&dwg);
        }
        if raw.contains("===DCONT===") {
            let dcont = extract_section(&raw, "===DCONT===");
            let parsed_cnames: Vec<String> = dcont
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect();
            if let Some(state) = guard.as_mut() {
                state.docker_wg_containers = Some(parsed_cnames);
            }
        }
    }

    let ss_tcp_raw = if needs_tcp {
        extract_section(&raw, "===SS_TCP===")
    } else {
        String::new()
    };
    let conntrack_raw = if needs_udp {
        extract_section(&raw, "===CONNTRACK===")
    } else {
        String::new()
    };
    let ts_ms = extract_section(&raw, "===TS===")
        .trim()
        .parse::<u64>()
        .unwrap_or_else(|_| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0)
        });
    let server_now_secs = extract_section(&raw, "===NOW===")
        .trim()
        .parse::<u64>()
        .unwrap_or(ts_ms / 1000);

    let parse_wg_dump = |dump: &str| -> (
        std::collections::HashMap<(u16, String), LiveWgPeerSample>,
        std::collections::HashMap<String, LiveWgPeerSample>,
    ) {
        let mut iface_ports: std::collections::HashMap<String, u16> =
            std::collections::HashMap::new();
        let mut by_port_ip: std::collections::HashMap<(u16, String), LiveWgPeerSample> =
            std::collections::HashMap::new();
        let mut by_ip: std::collections::HashMap<String, LiveWgPeerSample> =
            std::collections::HashMap::new();
        for line in dump.lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() == 5 {
                if let Ok(lp) = cols[3].trim().parse::<u16>() {
                    iface_ports.insert(cols[0].trim().to_string(), lp);
                }
            } else if cols.len() >= 8 {
                let port = iface_ports.get(cols[0].trim()).copied().unwrap_or(0);
                let latest_handshake = cols[5].trim().parse::<u64>().unwrap_or(0);
                let rx_bytes = cols[6].trim().parse::<u64>().unwrap_or(0);
                let tx_bytes = cols[7].trim().parse::<u64>().unwrap_or(0);
                let sample = LiveWgPeerSample {
                    latest_handshake,
                    rx_bytes,
                    tx_bytes,
                };
                for cidr in cols[4].trim().split(',') {
                    let ip_clean = cidr.split('/').next().unwrap_or("").trim();
                    if ip_clean.parse::<std::net::Ipv4Addr>().is_ok() {
                        if port > 0 {
                            by_port_ip.insert((port, ip_clean.to_string()), sample);
                        }
                        by_ip
                            .entry(ip_clean.to_string())
                            .and_modify(|prev| {
                                if sample.latest_handshake > prev.latest_handshake
                                    || (sample.latest_handshake == prev.latest_handshake
                                        && sample.rx_bytes + sample.tx_bytes
                                            > prev.rx_bytes + prev.tx_bytes)
                                {
                                    *prev = sample;
                                }
                            })
                            .or_insert(sample);
                    }
                }
            }
        }
        (by_port_ip, by_ip)
    };

    let (wg_port_ip_2, wg_ip_2) = if needs_wg {
        parse_wg_dump(&wg_dump)
    } else {
        (
            std::collections::HashMap::new(),
            std::collections::HashMap::new(),
        )
    };

    let sample_elapsed_ms = prev_snapshot_opt
        .as_ref()
        .and_then(|prev| {
            if ts_ms > prev.ts_ms && prev.ts_ms > 0 {
                let dt = ts_ms - prev.ts_ms;
                if dt <= 120_000 {
                    Some(dt.max(500))
                } else {
                    None
                }
            } else {
                None
            }
        });

    let mut tcp_conns_by_port: std::collections::HashMap<u16, u32> =
        std::collections::HashMap::new();
    for line in ss_tcp_raw.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() >= 4 {
            if let Some((_, p_str)) = cols[2].rsplit_once(':') {
                if let Ok(lp) = p_str.parse::<u16>() {
                    *tcp_conns_by_port.entry(lp).or_insert(0) += 1;
                }
            }
        }
    }

    let mut udp_conns_by_port: std::collections::HashMap<u16, u32> =
        std::collections::HashMap::new();
    for line in conntrack_raw.lines() {
        let trimmed = line.trim();
        if !trimmed.contains("udp") || !trimmed.contains("[ASSURED]") {
            continue;
        }
        let mut first_dport: Option<u16> = None;
        let mut first_dst_loopback = false;
        for tok in trimmed.split_whitespace() {
            if first_dport.is_none() {
                if let Some(val) = tok.strip_prefix("dport=") {
                    if let Ok(p) = val.parse::<u16>() {
                        first_dport = Some(p);
                    }
                } else if let Some(val) = tok.strip_prefix("dst=") {
                    if val == "127.0.0.1" || val == "::1" {
                        first_dst_loopback = true;
                    }
                }
            }
        }
        if !first_dst_loopback {
            if let Some(dp) = first_dport {
                *udp_conns_by_port.entry(dp).or_insert(0) += 1;
            }
        }
    }

    let parse_port_bytes = |src: &str, marker_prefix: &str, port: u16| -> u64 {
        let needle = format!("{}:{}", marker_prefix, port);
        let mut sum = 0u64;
        for line in src.lines() {
            if line.split_whitespace().any(|tok| tok == needle) {
                let mut parts = line.split_whitespace();
                let _pkts = parts.next();
                if let Some(bytes_str) = parts.next() {
                    if let Ok(b) = bytes_str.parse::<u64>() {
                        sum = sum.saturating_add(b);
                    }
                }
            }
        }
        sum
    };

    let parse_ip_bytes = |src: &str, ip_clean: &str, is_src: bool| -> u64 {
        let mut sum = 0u64;
        for line in src.lines() {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() >= 9 {
                let bytes_val = cols[1].parse::<u64>().unwrap_or(0);
                let src_ip = cols[7].trim_end_matches("/32");
                let dst_ip = cols[8].trim_end_matches("/32");
                if (is_src && src_ip == ip_clean) || (!is_src && dst_ip == ip_clean) {
                    sum = sum.saturating_add(bytes_val);
                }
            }
        }
        sum
    };

    let mut stats = Vec::with_capacity(targets.len());
    for t in targets {
        let port = t.port;
        let is_tcp = t.protocol == "vless"
            || t.protocol == "vless_ws"
            || t.protocol == "webrtc"
            || t.protocol == "shadowsocks"
            || t.protocol == "shadowtls"
            || t.protocol == "ssh"
            || is_hydra_protocol(&t.protocol)
            || is_veil_family_protocol(&t.protocol);
        let is_udp = t.protocol != "vless"
            && t.protocol != "vless_ws"
            && t.protocol != "webrtc"
            && t.protocol != "shadowtls"
            && t.protocol != "ssh"
            && !is_hydra_protocol(&t.protocol)
            && !is_obscure_protocol(&t.protocol);

        let port_up_2 = parse_port_bytes(&ipt_in, "dpt", port);
        let port_dn_2 = parse_port_bytes(&ipt_out, "spt", port);
        let (port_up_1, port_dn_1) = prev_snapshot_opt
            .as_ref()
            .map(|p| {
                (
                    parse_port_bytes(&p.ipt_in, "dpt", port),
                    parse_port_bytes(&p.ipt_out, "spt", port),
                )
            })
            .unwrap_or((port_up_2, port_dn_2));

        let mut up_b = port_up_2;
        let mut down_b = port_dn_2;
        let mut is_active = false;
        let mut data_flowing = false;
        let mut active_bps = 0u64;
        let mut last_handshake_secs = None;
        let mut active_conns = 0u32;
        let mut handled_per_peer = false;

        if let Some(ref peer_ip_cidr) = t.awg_local_address {
            let ip_only = peer_ip_cidr.split('/').next().unwrap_or("").trim();
            if ip_only.parse::<std::net::Ipv4Addr>().is_ok() {
                let peer_up_2 = parse_ip_bytes(&ipt_fwd, ip_only, true);
                let peer_dn_2 = parse_ip_bytes(&ipt_fwd, ip_only, false);
                let (peer_up_1, peer_dn_1) = prev_snapshot_opt
                    .as_ref()
                    .map(|p| {
                        (
                            parse_ip_bytes(&p.ipt_fwd, ip_only, true),
                            parse_ip_bytes(&p.ipt_fwd, ip_only, false),
                        )
                    })
                    .unwrap_or((peer_up_2, peer_dn_2));

                let wg1 = prev_snapshot_opt.as_ref().and_then(|p| {
                    p.wg_port_ip
                        .get(&(port, ip_only.to_string()))
                        .or_else(|| p.wg_ip.get(ip_only))
                        .copied()
                });
                let wg2 = wg_port_ip_2
                    .get(&(port, ip_only.to_string()))
                    .or_else(|| wg_ip_2.get(ip_only))
                    .copied();

                if let Some(w2) = wg2 {
                    handled_per_peer = true;
                    up_b = peer_up_2.max(w2.rx_bytes);
                    down_b = peer_dn_2.max(w2.tx_bytes);
                    if let Some(elapsed_ms) = sample_elapsed_ms {
                        let wg_delta = wg1
                            .map(|w1| {
                                w2.rx_bytes
                                    .saturating_sub(w1.rx_bytes)
                                    .saturating_add(w2.tx_bytes.saturating_sub(w1.tx_bytes))
                            })
                            .unwrap_or(0);
                        let fwd_delta = peer_up_2
                            .saturating_sub(peer_up_1)
                            .saturating_add(peer_dn_2.saturating_sub(peer_dn_1));
                        let peer_delta = wg_delta.max(fwd_delta);
                        if peer_delta > 0 {
                            data_flowing = true;
                            is_active = true;
                            active_bps = peer_delta.saturating_mul(1000) / elapsed_ms;
                        }
                    }
                    if w2.latest_handshake > 0 && server_now_secs >= w2.latest_handshake {
                        let age = server_now_secs - w2.latest_handshake;
                        last_handshake_secs = Some(age);
                        if age <= 180 {
                            is_active = true;
                        }
                    }
                    if is_active {
                        active_conns = 1;
                    }
                } else if peer_up_2 > 0 || peer_dn_2 > 0 {
                    handled_per_peer = true;
                    up_b = peer_up_2;
                    down_b = peer_dn_2;
                    if let Some(elapsed_ms) = sample_elapsed_ms {
                        let fwd_delta = peer_up_2
                            .saturating_sub(peer_up_1)
                            .saturating_add(peer_dn_2.saturating_sub(peer_dn_1));
                        if fwd_delta > 0 {
                            data_flowing = true;
                            is_active = true;
                            active_bps = fwd_delta.saturating_mul(1000) / elapsed_ms;
                            active_conns = 1;
                        }
                    }
                }
            }
        }

        if !handled_per_peer {
            let tcp_c = if is_tcp {
                tcp_conns_by_port.get(&port).copied().unwrap_or(0)
            } else {
                0
            };
            let udp_c = if is_udp {
                udp_conns_by_port.get(&port).copied().unwrap_or(0)
            } else {
                0
            };
            active_conns = tcp_c.saturating_add(udp_c);
            if let Some(elapsed_ms) = sample_elapsed_ms {
                let port_delta = port_up_2
                    .saturating_sub(port_up_1)
                    .saturating_add(port_dn_2.saturating_sub(port_dn_1));
                if port_delta > 0 {
                    data_flowing = true;
                    is_active = true;
                    active_bps = port_delta.saturating_mul(1000) / elapsed_ms;
                }
            }
            if active_conns > 0 {
                is_active = true;
            }
        }

        stats.push(VpsLiveProfileStat {
            key: t.key.clone(),
            total_up_bytes: up_b,
            total_down_bytes: down_b,
            vps_is_active: is_active,
            vps_data_flowing: data_flowing,
            vps_active_bps: active_bps,
            vps_last_handshake_secs: last_handshake_secs,
            vps_active_conns: active_conns,
        });
    }

    if let Some(state) = guard.as_mut() {
        state.prev_snapshot = Some(LiveTrafficSnapshot {
            ts_ms,
            ipt_in,
            ipt_out,
            ipt_fwd,
            wg_port_ip: wg_port_ip_2,
            wg_ip: wg_ip_2,
        });
    }

    Ok(stats)
}

pub async fn fetch_vps_profiles(
    app: &AppHandle,
    creds: &VpsCredentials,
) -> Result<Vec<VpnProfile>, String> {
    let admin_state = fetch_vps_admin_state(app, creds).await?;
    Ok(admin_state.profiles)
}

pub async fn manage_vps_container(
    app: &AppHandle,
    creds: &VpsCredentials,
    container_id: &str,
    action: &str,
) -> Result<String, String> {
    emit_log(
        app,
        &format!(
            "Выполнение действия '{}' над контейнером {} на {}...",
            action, container_id, creds.host
        ),
    );
    let sess = connect_ssh(app, creds).await?;
    let target = resolve_container_target(&sess, Some(container_id), None).await?;
    let cid_clean = target.id.clone();

    let cmd = match action {
        "start" | "restart" => {
            let enigma_part = format!(
                "if [ -f \"/etc/systemd/system/neuroveil-enigma-{cid}.service\" ]; then systemctl {act} \"neuroveil-enigma-{cid}\" >/dev/null 2>&1 || true; fi\n\
                 if [ -f \"/etc/systemd/system/neuroveil-hydra-{cid}.service\" ]; then systemctl {act} \"neuroveil-hydra-{cid}\" >/dev/null 2>&1 || true; fi\n\
                 if [ -f \"/etc/systemd/system/neuroveil-veil-{cid}.service\" ]; then systemctl {act} \"neuroveil-veil-{cid}\" >/dev/null 2>&1 || true; fi\n\
                 if [ -f \"/etc/systemd/system/neuroveil-obscure-{cid}.service\" ]; then systemctl {act} \"neuroveil-obscure-{cid}\" >/dev/null 2>&1 || true; fi",
                cid = cid_clean,
                act = action
            );
            if target.runtime == "docker" {
                format!(
                    "docker {act} \"{u}\"\n{ep}\nsleep 1\nif [ \"$(docker inspect -f '{{{{.State.Running}}}}' \"{u}\" 2>/dev/null)\" = \"true\" ]; then echo \"OK_RUNNING\"; else echo \"ERR_STATE\"; exit 1; fi",
                    act = action,
                    u = target.unit_name,
                    ep = enigma_part
                )
            } else {
                format!(
                    "if [ -f \"/etc/systemd/system/{u}.service\" ]; then systemctl {act} \"{u}\" >/dev/null 2>&1 || true; fi\n{ep}\nsleep 1\nif systemctl is-active --quiet \"{u}\" 2>/dev/null || systemctl is-active --quiet \"neuroveil-veil-{cid}\" 2>/dev/null || systemctl is-active --quiet \"neuroveil-obscure-{cid}\" 2>/dev/null; then echo \"active\"; else echo \"ERR_STATE\"; exit 1; fi",
                    act = action,
                    u = target.unit_name,
                    cid = cid_clean,
                    ep = enigma_part
                )
            }
        }
        "stop" => {
            let enigma_stop = format!(
                "systemctl stop \"neuroveil-enigma-{cid}\" \"neuroveil-hydra-{cid}\" \"neuroveil-veil-{cid}\" \"neuroveil-obscure-{cid}\" >/dev/null 2>&1 || true\n\
                 if [ -f \"{cdir}/enigma.pid\" ]; then kill \"$(cat \"{cdir}/enigma.pid\" 2>/dev/null)\" >/dev/null 2>&1 || true; fi\n\
                 if [ -f \"{cdir}/hydra.pid\" ]; then kill \"$(cat \"{cdir}/hydra.pid\" 2>/dev/null)\" >/dev/null 2>&1 || true; fi\n\
                 if [ -f \"{cdir}/veil.pid\" ]; then kill \"$(cat \"{cdir}/veil.pid\" 2>/dev/null)\" >/dev/null 2>&1 || true; fi\n\
                 if [ -f \"{cdir}/obscure.pid\" ]; then kill \"$(cat \"{cdir}/obscure.pid\" 2>/dev/null)\" >/dev/null 2>&1 || true; fi",
                cid = cid_clean,
                cdir = target.cdir
            );
            if target.runtime == "docker" {
                format!("docker stop \"{u}\" >/dev/null 2>&1 || true\n{es}\necho \"OK_STOPPED\"", u = target.unit_name, es = enigma_stop)
            } else {
                format!("systemctl stop \"{u}\" >/dev/null 2>&1 || true\n{es}\necho \"OK_STOPPED\"", u = target.unit_name, es = enigma_stop)
            }
        }
        "delete" => {
            if target.id == "legacy-singbox" {
                "systemctl stop sing-box >/dev/null 2>&1 || true\n\
                 systemctl disable sing-box >/dev/null 2>&1 || true\n\
                 systemctl stop neuroveil-enigma-legacy-singbox neuroveil-hydra-legacy-singbox >/dev/null 2>&1 || true\n\
                 systemctl disable neuroveil-enigma-legacy-singbox neuroveil-hydra-legacy-singbox >/dev/null 2>&1 || true\n\
                 rm -f /etc/systemd/system/sing-box.service /etc/systemd/system/neuroveil-enigma-legacy-singbox.service /etc/systemd/system/neuroveil-hydra-legacy-singbox.service\n\
                 systemctl daemon-reload >/dev/null 2>&1 || true\n\
                 rm -rf /etc/sing-box\n\
                 echo \"OK_DELETED\""
                    .to_string()
            } else {
                format!(
                    "if command -v docker >/dev/null 2>&1; then docker rm -f \"{u}\" >/dev/null 2>&1 || true; fi\n\
                     systemctl stop \"{u}\" \"neuroveil-enigma-{cid}\" \"neuroveil-hydra-{cid}\" \"neuroveil-veil-{cid}\" \"neuroveil-obscure-{cid}\" >/dev/null 2>&1 || true\n\
                     systemctl disable \"{u}\" \"neuroveil-enigma-{cid}\" \"neuroveil-hydra-{cid}\" \"neuroveil-veil-{cid}\" \"neuroveil-obscure-{cid}\" >/dev/null 2>&1 || true\n\
                     if [ -f \"{cdir}/enigma.pid\" ]; then kill \"$(cat \"{cdir}/enigma.pid\" 2>/dev/null)\" >/dev/null 2>&1 || true; fi\n\
                     if [ -f \"{cdir}/hydra.pid\" ]; then kill \"$(cat \"{cdir}/hydra.pid\" 2>/dev/null)\" >/dev/null 2>&1 || true; fi\n\
                     if [ -f \"{cdir}/veil.pid\" ]; then kill \"$(cat \"{cdir}/veil.pid\" 2>/dev/null)\" >/dev/null 2>&1 || true; fi\n\
                     if [ -f \"{cdir}/obscure.pid\" ]; then kill \"$(cat \"{cdir}/obscure.pid\" 2>/dev/null)\" >/dev/null 2>&1 || true; fi\n\
                     rm -f \"/etc/systemd/system/{u}.service\" \"/etc/systemd/system/neuroveil-enigma-{cid}.service\" \"/var/log/neuroveil-enigma-{cid}.log\" \"/etc/systemd/system/neuroveil-hydra-{cid}.service\" \"/var/log/neuroveil-hydra-{cid}.log\" \"/etc/systemd/system/neuroveil-veil-{cid}.service\" \"/var/log/neuroveil-veil-{cid}.log\" \"/etc/systemd/system/neuroveil-obscure-{cid}.service\" \"/var/log/neuroveil-obscure-{cid}.log\"\n\
                     systemctl daemon-reload >/dev/null 2>&1 || true\n\
                     rm -rf \"{cdir}\"\n\
                     echo \"OK_DELETED\"",
                    u = target.unit_name,
                    cid = cid_clean,
                    cdir = target.cdir
                )
            }
        }
        other => {
            let _ = sess.disconnect(russh::Disconnect::ByApplication, "err", "en").await;
            return Err(format!("Неизвестное действие над контейнером: {}", other));
        }
    };

    let (code, out) = run_remote_cmd(&sess, &cmd).await?;
    let _ = sess
        .disconnect(russh::Disconnect::ByApplication, "done", "en")
        .await;

    let ok_marker = out
        .lines()
        .any(|l| matches!(l.trim(), "OK_RUNNING" | "OK_STOPPED" | "OK_DELETED" | "active"));
    if code != 0 || !ok_marker {
        return Err(format!("Ошибка управления контейнером {}: {}", target.id, out));
    }

    let msg = match action {
        "start" => format!("Контейнер {} запущен", target.id),
        "restart" => format!("Контейнер {} перезапущен", target.id),
        "stop" => format!("Контейнер {} остановлен", target.id),
        "delete" => format!("Контейнер {} полностью удален с сервера", target.id),
        _ => "Готово".to_string(),
    };
    emit_log(app, &msg);
    Ok(msg)
}

struct RemovalState {
    awg_json: Option<serde_json::Value>,
    awg_dirty: bool,
    awg_empty: bool,
    awg2_json: Option<serde_json::Value>,
    awg2_dirty: bool,
    awg2_empty: bool,
    wg_json: Option<serde_json::Value>,
    wg_dirty: bool,
    wg_empty: bool,
    enigma_json: Option<serde_json::Value>,
    enigma_dirty: bool,
    enigma_empty: bool,
    hydra_json: Option<serde_json::Value>,
    hydra_dirty: bool,
    hydra_empty: bool,
    veil_json: Option<serde_json::Value>,
    veil_dirty: bool,
    veil_empty: bool,
    obscure_json: Option<serde_json::Value>,
    obscure_dirty: bool,
    obscure_empty: bool,
}

fn strip_veil_profile_label(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_cid = trimmed
        .rsplit_once(" [")
        .map(|(head, tail)| if tail.ends_with(']') { head.trim() } else { trimmed })
        .unwrap_or(trimmed);
    for suffix in [" (Veil Hybrid)", " (Obscure Stealth)"] {
        if let Some(base) = without_cid.strip_suffix(suffix) {
            return base.trim().to_string();
        }
    }
    without_cid.to_string()
}

fn remove_profile_in_memory(
    cfg: &mut serde_json::Value,
    state: &mut RemovalState,
    profile: &VpnProfile,
) {
    let proto = profile.protocol.as_str();
    if is_veil_protocol(proto) || is_obscure_protocol(proto) {
        let is_obscure = is_obscure_protocol(proto);
        let target_opt = if is_obscure {
            &mut state.obscure_json
        } else {
            &mut state.veil_json
        };
        if let Some(vo_json) = target_opt.as_mut() {
            let prof_base = strip_veil_profile_label(&profile.name);
            let is_default_name = prof_base.starts_with("Veil QUIC (")
                || prof_base.starts_with("Obscure Stealth H2 (")
                || prof_base.starts_with("Obscure Split-HTTP (");
            let remaining_clients = if let Some(clients) = vo_json["clients"].as_array_mut() {
                let before = clients.len();
                let mut removed_one = false;
                clients.retain(|cl| {
                    if removed_one {
                        return true;
                    }
                    let cl_id = cl.get("id").and_then(|v| v.as_str()).unwrap_or("");
                    let cl_name = cl.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
                    let matched = (is_default_name && cl_id == "default")
                        || (!cl_name.is_empty() && cl_name == prof_base);
                    if matched {
                        removed_one = true;
                        false
                    } else {
                        true
                    }
                });
                if clients.len() == before && clients.len() == 1 {
                    clients.clear();
                }
                clients.len()
            } else {
                // Legacy single-profile veil.json / obscure.json without clients array
                0
            };
            if is_obscure {
                state.obscure_dirty = true;
                state.obscure_empty = remaining_clients == 0;
            } else {
                state.veil_dirty = true;
                state.veil_empty = remaining_clients == 0;
            }
        }
        return;
    }
    if proto == "amneziawg"
        || proto == "awg_quic"
        || proto == "awg_vless"
        || proto == "awg2"
        || proto == "wireguard"
        || proto == "enigma"
        || is_hydra_protocol(proto)
    {
        let is_hydra = is_hydra_protocol(proto);
        let is_enigma = proto == "enigma";
        let is_wg = proto == "wireguard";
        let is_awg2 = !is_hydra
            && !is_enigma
            && !is_wg
            && (proto == "awg2" || profile.awg_version.as_deref() == Some("2.0"));
        let prof_priv = profile
            .awg_private_key
            .as_deref()
            .unwrap_or(&profile.password)
            .trim();
        let prof_ip = profile.awg_local_address.as_deref().unwrap_or("").trim();
        let prof_ip_host = prof_ip.split('/').next().unwrap_or("").trim();
        let mut removed_pub_key: Option<String> = None;
        let mut removed_ip: Option<String> = if !prof_ip.is_empty() {
            Some(prof_ip.to_string())
        } else {
            None
        };
        let mut removed_vless_uuid: Option<String> = profile
            .uuid
            .as_ref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let mut remaining_devices_count = 0usize;

        let target_awg_opt = if is_hydra {
            &mut state.hydra_json
        } else if is_enigma {
            &mut state.enigma_json
        } else if is_wg {
            &mut state.wg_json
        } else if is_awg2 {
            &mut state.awg2_json
        } else {
            &mut state.awg_json
        };

        if let Some(awg_json) = target_awg_opt.as_mut() {
            if let Some(devs) = awg_json["devices"].as_array_mut() {
                devs.retain(|d| {
                    let d_priv = d["client_private_key"].as_str().unwrap_or("").trim();
                    let d_ip = d["ip"].as_str().unwrap_or("").trim();
                    let d_ip_host = d_ip.split('/').next().unwrap_or("").trim();
                    let d_name = d["name"].as_str().unwrap_or("").trim();
                    let is_match = (!prof_priv.is_empty() && d_priv == prof_priv)
                        || (!prof_ip_host.is_empty() && d_ip_host == prof_ip_host)
                        || d_name == profile.name.trim();
                    if is_match {
                        if let Some(pk) = d["client_public_key"].as_str() {
                            removed_pub_key = Some(pk.to_string());
                        }
                        if let Some(ip) = d["ip"].as_str() {
                            removed_ip = Some(ip.to_string());
                        }
                        if removed_vless_uuid.is_none() {
                            removed_vless_uuid = d["vless_uuid"]
                                .as_str()
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty());
                        }
                        false
                    } else {
                        true
                    }
                });
                remaining_devices_count = devs.len();
                if let Some(first) = devs.first() {
                    let f_priv = first["client_private_key"].as_str().unwrap_or("").to_string();
                    let f_pub = first["client_public_key"].as_str().unwrap_or("").to_string();
                    awg_json["client_private_key"] = json!(f_priv);
                    awg_json["client_public_key"] = json!(f_pub);
                } else {
                    awg_json["client_private_key"] = json!("");
                    awg_json["client_public_key"] = json!("");
                }
            } else {
                let base_priv = awg_json["client_private_key"].as_str().unwrap_or("").trim();
                if base_priv == prof_priv || prof_priv.is_empty() {
                    if let Some(pk) = awg_json["client_public_key"].as_str() {
                        removed_pub_key = Some(pk.to_string());
                    }
                    awg_json["client_private_key"] = json!("");
                    awg_json["client_public_key"] = json!("");
                    awg_json["devices"] = json!([]);
                    remaining_devices_count = 0;
                } else {
                    remaining_devices_count = 1;
                }
            }

            if is_hydra {
                state.hydra_dirty = true;
                state.hydra_empty = remaining_devices_count == 0;
            } else if is_enigma {
                state.enigma_dirty = true;
                state.enigma_empty = remaining_devices_count == 0;
            } else if is_wg {
                state.wg_dirty = true;
                state.wg_empty = remaining_devices_count == 0;
            } else if is_awg2 {
                state.awg2_dirty = true;
                state.awg2_empty = remaining_devices_count == 0;
            } else {
                state.awg_dirty = true;
                state.awg_empty = remaining_devices_count == 0;
            }
        }

        if proto == "awg_vless" {
            if let Some(ref vu) = removed_vless_uuid {
                if let Some(inbounds) = cfg["inbounds"].as_array_mut() {
                    for ib in inbounds.iter_mut() {
                        let ib_type = ib["type"].as_str().unwrap_or("");
                        let tr_type = ib["transport"]["type"].as_str().unwrap_or("");
                        if ib_type == "vless" && tr_type.is_empty() {
                            if let Some(users) = ib["users"].as_array_mut() {
                                users.retain(|u| u["uuid"].as_str().unwrap_or("").trim() != vu.as_str());
                            }
                        }
                    }
                }
            }
        }

        if let Some(endpoints) = cfg["endpoints"].as_array_mut() {
            let mut ep_tags_to_remove = Vec::new();
            let mut cidrs_to_remove: Vec<String> = Vec::new();
            endpoints.retain_mut(|ep| {
                if ep["type"].as_str() != Some("wireguard") {
                    return true;
                }
                let ep_port = ep["listen_port"].as_u64().unwrap_or(0) as u16;
                let tag = ep["tag"].as_str().unwrap_or("").to_string();
                let matches_ep = if is_hydra {
                    tag == "hydra-in"
                } else if is_enigma {
                    tag == "enigma-in"
                } else if is_wg {
                    tag == "wg-in"
                        || (profile.port > 0
                            && ep_port == profile.port
                            && tag != "enigma-in"
                            && tag != "hydra-in"
                            && tag != "awg2-in"
                            && tag != "awg-in")
                } else if is_awg2 {
                    tag == "awg2-in"
                        || (profile.port > 0
                            && ep_port == profile.port
                            && tag != "enigma-in"
                            && tag != "hydra-in"
                            && tag != "wg-in")
                } else {
                    tag == "awg-in"
                        || (profile.port > 0
                            && ep_port == profile.port
                            && tag != "enigma-in"
                            && tag != "hydra-in"
                            && tag != "awg2-in"
                            && tag != "wg-in")
                };
                if !matches_ep {
                    return true;
                }

                let rem_ip_host = removed_ip
                    .as_deref()
                    .and_then(|s| s.split('/').next())
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty());

                if let Some(peers) = ep["peers"].as_array_mut() {
                    let initial_len = peers.len();
                    peers.retain(|p| {
                        let p_pub = p["public_key"].as_str().unwrap_or("").trim();
                        if let Some(ref rem_pub) = removed_pub_key {
                            if !rem_pub.is_empty() && p_pub == rem_pub {
                                return false;
                            }
                        }
                        if let Some(rem_host) = rem_ip_host {
                            if let Some(allowed) = p["allowed_ips"].as_array() {
                                if allowed.iter().any(|ip| {
                                    ip.as_str()
                                        .and_then(|s| s.split('/').next())
                                        .map(|h| h.trim() == rem_host)
                                        .unwrap_or(false)
                                }) {
                                    return false;
                                }
                            }
                        }
                        true
                    });
                    if peers.len() == initial_len && remaining_devices_count == 0 && peers.len() == 1 {
                        peers.clear();
                    }
                    if peers.is_empty() {
                        ep_tags_to_remove.push(tag);
                        if let Some(addr_arr) = ep["address"].as_array() {
                            for a in addr_arr {
                                if let Some(s) = a.as_str() {
                                    if let Some(ip_part) = s.split('/').next() {
                                        let mut parts: Vec<&str> = ip_part.split('.').collect();
                                        if parts.len() == 4 {
                                            parts.pop();
                                            cidrs_to_remove.push(format!("{}.0/24", parts.join(".")));
                                        }
                                    }
                                }
                            }
                        }
                        return false;
                    }
                }
                true
            });

            if !ep_tags_to_remove.is_empty() {
                if let Some(rules) = cfg["route"]["rules"].as_array_mut() {
                    rules.retain(|r| {
                        if let Some(inb) = r["inbound"].as_array() {
                            if inb.iter().any(|v| {
                                v.as_str()
                                    .map(|s| ep_tags_to_remove.iter().any(|t| t == s))
                                    .unwrap_or(false)
                            }) {
                                return false;
                            }
                        }
                        if let Some(src_arr) = r["source_ip_cidr"].as_array() {
                            if src_arr.iter().any(|v| {
                                v.as_str()
                                    .map(|s| cidrs_to_remove.iter().any(|c| c == s))
                                    .unwrap_or(false)
                            }) {
                                return false;
                            }
                        }
                        true
                    });
                }
            }
        }
    } else if let Some(inbounds) = cfg["inbounds"].as_array_mut() {
        let prof_pw = profile.password.trim();
        let prof_st_pw = profile.shadowtls_password.as_deref().unwrap_or("").trim();
        let prof_uuid = profile.uuid.as_deref().unwrap_or(prof_pw).trim();
        let prof_name = profile.name.trim();

        inbounds.retain_mut(|ib| {
            let ib_type = ib["type"].as_str().unwrap_or("");
            let tr_type = ib["transport"]["type"].as_str().unwrap_or("");
            let actual_ib_proto = if ib_type == "vless" && tr_type == "ws" {
                "vless_ws"
            } else if ib_type == "vless" && tr_type == "grpc" {
                "webrtc"
            } else {
                ib_type
            };
            let ib_port = ib["listen_port"].as_u64().unwrap_or(0) as u16;
            if actual_ib_proto != proto || (profile.port > 0 && ib_port != profile.port) {
                return true;
            }
            if let Some(users) = ib["users"].as_array_mut() {
                let before = users.len();
                users.retain(|u| {
                    let u_name = u["name"].as_str().unwrap_or("").trim();
                    let u_uuid = u["uuid"].as_str().unwrap_or("").trim();
                    let u_pw = u["password"].as_str().unwrap_or("").trim();
                    let matched = if proto == "shadowtls" {
                        (!prof_st_pw.is_empty() && u_pw == prof_st_pw) || (prof_st_pw.is_empty() && u_name == prof_name)
                    } else {
                        (!prof_uuid.is_empty() && u_uuid == prof_uuid)
                            || (!prof_pw.is_empty() && u_pw == prof_pw)
                            || (!prof_pw.is_empty() && u_uuid == prof_pw)
                            || (prof_uuid.is_empty() && prof_pw.is_empty() && u_name == prof_name)
                    };
                    !matched
                });
                if users.len() == before && users.len() == 1 {
                    users.clear();
                }
                !users.is_empty()
            } else {
                false
            }
        });
    }
}

fn build_multi_prune_script(
    multi_file: &str,
    multi_raw: &str,
    target_group_id: Option<&str>,
    removed_profiles: &[&VpnProfile],
) -> String {
    let trimmed = multi_raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let Ok(mut groups) = serde_json::from_str::<Vec<StoredMultiGroup>>(trimmed) else {
        return String::new();
    };
    let initial_len = groups.len();
    let mut changed = false;

    groups.retain_mut(|g| {
        if let Some(gid) = target_group_id {
            if !gid.is_empty() && g.id == gid {
                changed = true;
                return false;
            }
        }
        let item_before = g.items.len();
        g.items.retain(|it| {
            let it_cred = it.credential.trim();
            let hit = removed_profiles.iter().any(|rp| {
                let rp_cred = profile_credential(rp);
                rp.protocol == it.protocol
                    && (it.port == 0 || rp.port == it.port)
                    && ((!it_cred.is_empty() && rp_cred == it_cred)
                        || (it.ip.is_some() && rp.awg_local_address == it.ip)
                        || (!it.label.trim().is_empty() && rp.name.trim() == it.label.trim()))
            });
            !hit
        });
        if g.items.len() != item_before {
            changed = true;
        }
        g.items.len() >= 2
    });

    if !changed && groups.len() == initial_len {
        return String::new();
    }

    if groups.is_empty() {
        format!("rm -f \"{}\"\n", multi_file)
    } else if let Ok(serialized) = serde_json::to_string_pretty(&groups) {
        format!(
            "cat << 'EOF_MULTI' > \"{multi_file}\"\n{serialized}\nEOF_MULTI\nchmod 600 \"{multi_file}\"\n"
        )
    } else {
        String::new()
    }
}

pub async fn delete_vps_device(
    app: &AppHandle,
    creds: &VpsCredentials,
    profile: &VpnProfile,
) -> Result<(), String> {
    emit_log(
        app,
        &format!(
            "Удаление конфигурации «{}» ({}) с сервера {}...",
            profile.name, profile.protocol, creds.host
        ),
    );
    let sess = connect_ssh(app, creds).await?;

    let target = match resolve_container_target(
        &sess,
        profile.container_id.as_deref(),
        if profile.port > 0 { Some(profile.port) } else { None },
    )
    .await
    {
        Ok(t) => t,
        Err(_) => {
            let _ = sess.disconnect(russh::Disconnect::ByApplication, "done", "en").await;
            return Ok(());
        }
    };

    let (code, raw_cfg) = run_remote_cmd(&sess, &format!("cat \"{}/config.json\" 2>/dev/null", target.cdir)).await?;
    if code != 0 || raw_cfg.trim().is_empty() {
        let _ = sess
            .disconnect(russh::Disconnect::ByApplication, "done", "en")
            .await;
        return Ok(());
    }

    let mut cfg: serde_json::Value = serde_json::from_str(&raw_cfg)
        .map_err(|e| format!("Ошибка разбора серверного config.json: {}", e))?;

    let awg_file = format!("{}/awg.json", target.cdir);
    let awg2_file = format!("{}/awg2.json", target.cdir);
    let wg_file = format!("{}/wg.json", target.cdir);
    let enigma_file = format!("{}/enigma.json", target.cdir);
    let hydra_file = format!("{}/hydra.json", target.cdir);
    let veil_file = format!("{}/veil.json", target.cdir);
    let obscure_file = format!("{}/obscure.json", target.cdir);
    let multi_file = format!("{}/multi_protocols.json", target.cdir);

    let proto = profile.protocol.as_str();
    let needs_awg = proto == "amneziawg" || proto == "awg_quic" || proto == "awg_vless";
    let needs_awg2 = proto == "awg2";
    let needs_wg = proto == "wireguard";
    let needs_enigma = proto == "enigma";
    let needs_hydra = is_hydra_protocol(proto);
    let needs_veil = is_veil_protocol(proto);
    let needs_obscure = is_obscure_protocol(proto);

    let awg_json = if needs_awg {
        let (_, r) = run_remote_cmd(&sess, &format!("cat \"{}\" 2>/dev/null", awg_file))
            .await
            .unwrap_or((1, String::new()));
        serde_json::from_str::<serde_json::Value>(&r).ok()
    } else {
        None
    };
    let awg2_json = if needs_awg2 {
        let (_, r) = run_remote_cmd(&sess, &format!("cat \"{}\" 2>/dev/null", awg2_file))
            .await
            .unwrap_or((1, String::new()));
        serde_json::from_str::<serde_json::Value>(&r).ok()
    } else {
        None
    };
    let wg_json = if needs_wg {
        let (_, r) = run_remote_cmd(&sess, &format!("cat \"{}\" 2>/dev/null", wg_file))
            .await
            .unwrap_or((1, String::new()));
        serde_json::from_str::<serde_json::Value>(&r).ok()
    } else {
        None
    };
    let enigma_json = if needs_enigma {
        let (_, r) = run_remote_cmd(&sess, &format!("cat \"{}\" 2>/dev/null", enigma_file))
            .await
            .unwrap_or((1, String::new()));
        serde_json::from_str::<serde_json::Value>(&r).ok()
    } else {
        None
    };
    let hydra_json = if needs_hydra {
        let (_, r) = run_remote_cmd(&sess, &format!("cat \"{}\" 2>/dev/null", hydra_file))
            .await
            .unwrap_or((1, String::new()));
        serde_json::from_str::<serde_json::Value>(&r).ok()
    } else {
        None
    };
    let veil_json = if needs_veil {
        let (_, r) = run_remote_cmd(&sess, &format!("cat \"{}\" 2>/dev/null", veil_file))
            .await
            .unwrap_or((1, String::new()));
        serde_json::from_str::<serde_json::Value>(&r).ok()
    } else {
        None
    };
    let obscure_json = if needs_obscure {
        let (_, r) = run_remote_cmd(&sess, &format!("cat \"{}\" 2>/dev/null", obscure_file))
            .await
            .unwrap_or((1, String::new()));
        serde_json::from_str::<serde_json::Value>(&r).ok()
    } else {
        None
    };
    let (_, multi_raw) = run_remote_cmd(&sess, &format!("cat \"{}\" 2>/dev/null || true", multi_file))
        .await
        .unwrap_or((1, String::new()));

    let mut rem_state = RemovalState {
        awg_json,
        awg_dirty: false,
        awg_empty: false,
        awg2_json,
        awg2_dirty: false,
        awg2_empty: false,
        wg_json,
        wg_dirty: false,
        wg_empty: false,
        enigma_json,
        enigma_dirty: false,
        enigma_empty: false,
        hydra_json,
        hydra_dirty: false,
        hydra_empty: false,
        veil_json,
        veil_dirty: false,
        veil_empty: false,
        obscure_json,
        obscure_dirty: false,
        obscure_empty: false,
    };
    remove_profile_in_memory(&mut cfg, &mut rem_state, profile);

    let mut awg_update_script = String::new();
    if rem_state.awg_dirty {
        if rem_state.awg_empty {
            awg_update_script.push_str(&format!("rm -f \"{}\"\n", awg_file));
        } else if let Some(ref j) = rem_state.awg_json {
            let s = serde_json::to_string_pretty(j).unwrap_or_default();
            awg_update_script.push_str(&format!(
                "cat << 'EOF_AWG' > \"{awg_file}\"\n{s}\nEOF_AWG\nchmod 600 \"{awg_file}\"\n"
            ));
        }
    }
    if rem_state.awg2_dirty {
        if rem_state.awg2_empty {
            awg_update_script.push_str(&format!("rm -f \"{}\"\n", awg2_file));
        } else if let Some(ref j) = rem_state.awg2_json {
            let s = serde_json::to_string_pretty(j).unwrap_or_default();
            awg_update_script.push_str(&format!(
                "cat << 'EOF_AWG2' > \"{awg2_file}\"\n{s}\nEOF_AWG2\nchmod 600 \"{awg2_file}\"\n"
            ));
        }
    }
    if rem_state.wg_dirty {
        if rem_state.wg_empty {
            awg_update_script.push_str(&format!("rm -f \"{}\"\n", wg_file));
        } else if let Some(ref j) = rem_state.wg_json {
            let s = serde_json::to_string_pretty(j).unwrap_or_default();
            awg_update_script.push_str(&format!(
                "cat << 'EOF_WG' > \"{wg_file}\"\n{s}\nEOF_WG\nchmod 600 \"{wg_file}\"\n"
            ));
        }
    }
    if rem_state.enigma_dirty {
        if rem_state.enigma_empty {
            awg_update_script.push_str(&format!(
                "systemctl stop \"neuroveil-enigma-{cid}\" >/dev/null 2>&1 || true\n\
                 systemctl disable \"neuroveil-enigma-{cid}\" >/dev/null 2>&1 || true\n\
                 if [ -f \"{cdir}/enigma.pid\" ]; then kill \"$(cat \"{cdir}/enigma.pid\" 2>/dev/null)\" >/dev/null 2>&1 || true; fi\n\
                 rm -f \"/etc/systemd/system/neuroveil-enigma-{cid}.service\" \"{enigma_file}\" \"{cdir}/enigma.nvkey\" \"{cdir}/enigma.pid\"\n\
                 systemctl daemon-reload >/dev/null 2>&1 || true\n",
                cid = target.id,
                cdir = target.cdir,
                enigma_file = enigma_file
            ));
        } else if let Some(ref j) = rem_state.enigma_json {
            let s = serde_json::to_string_pretty(j).unwrap_or_default();
            awg_update_script.push_str(&format!(
                "cat << 'EOF_ENIGMA' > \"{enigma_file}\"\n{s}\nEOF_ENIGMA\nchmod 600 \"{enigma_file}\"\n"
            ));
        }
    }
    if rem_state.hydra_dirty {
        if rem_state.hydra_empty {
            awg_update_script.push_str(&format!(
                "systemctl stop \"neuroveil-hydra-{cid}\" >/dev/null 2>&1 || true\n\
                 systemctl disable \"neuroveil-hydra-{cid}\" >/dev/null 2>&1 || true\n\
                 if [ -f \"{cdir}/hydra.pid\" ]; then kill \"$(cat \"{cdir}/hydra.pid\" 2>/dev/null)\" >/dev/null 2>&1 || true; fi\n\
                 rm -f \"/etc/systemd/system/neuroveil-hydra-{cid}.service\" \"{hydra_file}\" \"{cdir}/hydra.nvkey\" \"{cdir}/hydra.pid\"\n\
                 systemctl daemon-reload >/dev/null 2>&1 || true\n",
                cid = target.id,
                cdir = target.cdir,
                hydra_file = hydra_file
            ));
        } else if let Some(ref j) = rem_state.hydra_json {
            let s = serde_json::to_string_pretty(j).unwrap_or_default();
            awg_update_script.push_str(&format!(
                "cat << 'EOF_HYDRA' > \"{hydra_file}\"\n{s}\nEOF_HYDRA\nchmod 600 \"{hydra_file}\"\n"
            ));
        }
    }
    if rem_state.veil_dirty {
        if rem_state.veil_empty {
            let is_shared_dual = rem_state
                .veil_json
                .as_ref()
                .and_then(|j| j.get("shared_dual").and_then(|v| v.as_bool()))
                .unwrap_or(false);
            if is_shared_dual {
                awg_update_script.push_str(&format!(
                    "rm -f \"{veil_file}\"\n\
                     if [ ! -f \"{obscure_file}\" ]; then\n\
                       systemctl stop \"neuroveil-veil-{cid}\" >/dev/null 2>&1 || true\n\
                       systemctl disable \"neuroveil-veil-{cid}\" >/dev/null 2>&1 || true\n\
                       if [ -f \"{cdir}/veil.pid\" ]; then kill \"$(cat \"{cdir}/veil.pid\" 2>/dev/null)\" >/dev/null 2>&1 || true; fi\n\
                       rm -f \"/etc/systemd/system/neuroveil-veil-{cid}.service\" \"{cdir}/veil.pid\"\n\
                       systemctl daemon-reload >/dev/null 2>&1 || true\n\
                     fi\n",
                    cid = target.id,
                    cdir = target.cdir,
                    veil_file = veil_file,
                    obscure_file = obscure_file
                ));
            } else {
                awg_update_script.push_str(&format!(
                    "systemctl stop \"neuroveil-veil-{cid}\" >/dev/null 2>&1 || true\n\
                     systemctl disable \"neuroveil-veil-{cid}\" >/dev/null 2>&1 || true\n\
                     if [ -f \"{cdir}/veil.pid\" ]; then kill \"$(cat \"{cdir}/veil.pid\" 2>/dev/null)\" >/dev/null 2>&1 || true; fi\n\
                     rm -f \"/etc/systemd/system/neuroveil-veil-{cid}.service\" \"{veil_file}\" \"{cdir}/veil.pid\"\n\
                     systemctl daemon-reload >/dev/null 2>&1 || true\n",
                    cid = target.id,
                    cdir = target.cdir,
                    veil_file = veil_file
                ));
            }
        } else if let Some(ref j) = rem_state.veil_json {
            let s = serde_json::to_string_pretty(j).unwrap_or_default();
            awg_update_script.push_str(&format!(
                "cat << 'EOF_VEIL' > \"{veil_file}\"\n{s}\nEOF_VEIL\nchmod 600 \"{veil_file}\"\n"
            ));
        }
    }
    if rem_state.obscure_dirty {
        if rem_state.obscure_empty {
            let is_shared_dual = rem_state
                .obscure_json
                .as_ref()
                .and_then(|j| j.get("shared_dual").and_then(|v| v.as_bool()))
                .unwrap_or(false);
            if is_shared_dual {
                awg_update_script.push_str(&format!(
                    "rm -f \"{obscure_file}\"\n\
                     if [ ! -f \"{veil_file}\" ]; then\n\
                       systemctl stop \"neuroveil-veil-{cid}\" >/dev/null 2>&1 || true\n\
                       systemctl disable \"neuroveil-veil-{cid}\" >/dev/null 2>&1 || true\n\
                       if [ -f \"{cdir}/veil.pid\" ]; then kill \"$(cat \"{cdir}/veil.pid\" 2>/dev/null)\" >/dev/null 2>&1 || true; fi\n\
                       rm -f \"/etc/systemd/system/neuroveil-veil-{cid}.service\" \"{cdir}/veil.pid\"\n\
                       systemctl daemon-reload >/dev/null 2>&1 || true\n\
                     fi\n",
                    cid = target.id,
                    cdir = target.cdir,
                    veil_file = veil_file,
                    obscure_file = obscure_file
                ));
            } else {
                awg_update_script.push_str(&format!(
                    "systemctl stop \"neuroveil-obscure-{cid}\" >/dev/null 2>&1 || true\n\
                     systemctl disable \"neuroveil-obscure-{cid}\" >/dev/null 2>&1 || true\n\
                     if [ -f \"{cdir}/obscure.pid\" ]; then kill \"$(cat \"{cdir}/obscure.pid\" 2>/dev/null)\" >/dev/null 2>&1 || true; fi\n\
                     rm -f \"/etc/systemd/system/neuroveil-obscure-{cid}.service\" \"{obscure_file}\" \"{cdir}/obscure.pid\"\n\
                     systemctl daemon-reload >/dev/null 2>&1 || true\n",
                    cid = target.id,
                    cdir = target.cdir,
                    obscure_file = obscure_file
                ));
            }
        } else if let Some(ref j) = rem_state.obscure_json {
            let s = serde_json::to_string_pretty(j).unwrap_or_default();
            awg_update_script.push_str(&format!(
                "cat << 'EOF_OBSCURE' > \"{obscure_file}\"\n{s}\nEOF_OBSCURE\nchmod 600 \"{obscure_file}\"\n"
            ));
        }
    }
    let multi_script = build_multi_prune_script(&multi_file, &multi_raw, None, &[profile]);
    awg_update_script.push_str(&multi_script);

    let has_inbounds = cfg["inbounds"]
        .as_array()
        .map(|a| !a.is_empty())
        .unwrap_or(false);
    let has_endpoints = cfg["endpoints"]
        .as_array()
        .map(|a| !a.is_empty())
        .unwrap_or(false);

    if !has_endpoints {
        if let Some(obj) = cfg.as_object_mut() {
            obj.remove("endpoints");
        }
    }

    let new_cfg_str = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
    let service_action = build_container_restart_cmd(&target, has_inbounds || has_endpoints);

    let update_cmd = format!(
        r#"set -e
cat << 'EOF_CFG' > "{cdir}/config.json"
{new_cfg_str}
EOF_CFG
{awg_update_script}
{service_action}
"#,
        cdir = target.cdir,
        new_cfg_str = new_cfg_str,
        awg_update_script = awg_update_script,
        service_action = service_action
    );

    let (upd_code, upd_out) = run_remote_cmd(&sess, &update_cmd).await?;
    let _ = sess
        .disconnect(russh::Disconnect::ByApplication, "done", "en")
        .await;
    if upd_code != 0 {
        return Err(format!(
            "Ошибка обновления контейнера {} при удалении конфигурации: {}",
            target.id, upd_out
        ));
    }

    emit_log(
        app,
        &format!(
            "Конфигурация «{}» успешно удалена с сервера {} (контейнер {})!",
            profile.name, creds.host, target.id
        ),
    );
    Ok(())
}

pub async fn delete_vps_multi_group(
    app: &AppHandle,
    creds: &VpsCredentials,
    profiles: &[VpnProfile],
    group_id: Option<&str>,
    group_name: &str,
) -> Result<(), String> {
    if profiles.is_empty() {
        return Ok(());
    }
    emit_log(
        app,
        &format!(
            "Удаление мультипротокольной группы «{}» ({} ключей) с сервера {}...",
            group_name,
            profiles.len(),
            creds.host
        ),
    );
    let sess = connect_ssh(app, creds).await?;

    let first = &profiles[0];
    let target = match resolve_container_target(
        &sess,
        first.container_id.as_deref(),
        if first.port > 0 { Some(first.port) } else { None },
    )
    .await
    {
        Ok(t) => t,
        Err(_) => {
            let _ = sess.disconnect(russh::Disconnect::ByApplication, "done", "en").await;
            return Ok(());
        }
    };

    let (code, raw_cfg) = run_remote_cmd(&sess, &format!("cat \"{}/config.json\" 2>/dev/null", target.cdir)).await?;
    if code != 0 || raw_cfg.trim().is_empty() {
        let _ = sess
            .disconnect(russh::Disconnect::ByApplication, "done", "en")
            .await;
        return Ok(());
    }

    let mut cfg: serde_json::Value = serde_json::from_str(&raw_cfg)
        .map_err(|e| format!("Ошибка разбора серверного config.json: {}", e))?;

    let awg_file = format!("{}/awg.json", target.cdir);
    let awg2_file = format!("{}/awg2.json", target.cdir);
    let wg_file = format!("{}/wg.json", target.cdir);
    let enigma_file = format!("{}/enigma.json", target.cdir);
    let hydra_file = format!("{}/hydra.json", target.cdir);
    let veil_file = format!("{}/veil.json", target.cdir);
    let obscure_file = format!("{}/obscure.json", target.cdir);
    let multi_file = format!("{}/multi_protocols.json", target.cdir);

    let needs_awg = profiles.iter().any(|p| {
        p.protocol == "amneziawg" || p.protocol == "awg_quic" || p.protocol == "awg_vless"
    });
    let needs_awg2 = profiles.iter().any(|p| p.protocol == "awg2");
    let needs_wg = profiles.iter().any(|p| p.protocol == "wireguard");
    let needs_enigma = profiles.iter().any(|p| p.protocol == "enigma");
    let needs_hydra = profiles.iter().any(|p| is_hydra_protocol(&p.protocol));
    let needs_veil = profiles.iter().any(|p| is_veil_protocol(&p.protocol));
    let needs_obscure = profiles.iter().any(|p| is_obscure_protocol(&p.protocol));

    let awg_json = if needs_awg {
        let (_, r) = run_remote_cmd(&sess, &format!("cat \"{}\" 2>/dev/null", awg_file))
            .await
            .unwrap_or((1, String::new()));
        serde_json::from_str::<serde_json::Value>(&r).ok()
    } else {
        None
    };
    let awg2_json = if needs_awg2 {
        let (_, r) = run_remote_cmd(&sess, &format!("cat \"{}\" 2>/dev/null", awg2_file))
            .await
            .unwrap_or((1, String::new()));
        serde_json::from_str::<serde_json::Value>(&r).ok()
    } else {
        None
    };
    let wg_json = if needs_wg {
        let (_, r) = run_remote_cmd(&sess, &format!("cat \"{}\" 2>/dev/null", wg_file))
            .await
            .unwrap_or((1, String::new()));
        serde_json::from_str::<serde_json::Value>(&r).ok()
    } else {
        None
    };
    let enigma_json = if needs_enigma {
        let (_, r) = run_remote_cmd(&sess, &format!("cat \"{}\" 2>/dev/null", enigma_file))
            .await
            .unwrap_or((1, String::new()));
        serde_json::from_str::<serde_json::Value>(&r).ok()
    } else {
        None
    };
    let hydra_json = if needs_hydra {
        let (_, r) = run_remote_cmd(&sess, &format!("cat \"{}\" 2>/dev/null", hydra_file))
            .await
            .unwrap_or((1, String::new()));
        serde_json::from_str::<serde_json::Value>(&r).ok()
    } else {
        None
    };
    let veil_json = if needs_veil {
        let (_, r) = run_remote_cmd(&sess, &format!("cat \"{}\" 2>/dev/null", veil_file))
            .await
            .unwrap_or((1, String::new()));
        serde_json::from_str::<serde_json::Value>(&r).ok()
    } else {
        None
    };
    let obscure_json = if needs_obscure {
        let (_, r) = run_remote_cmd(&sess, &format!("cat \"{}\" 2>/dev/null", obscure_file))
            .await
            .unwrap_or((1, String::new()));
        serde_json::from_str::<serde_json::Value>(&r).ok()
    } else {
        None
    };
    let (_, multi_raw) = run_remote_cmd(&sess, &format!("cat \"{}\" 2>/dev/null || true", multi_file))
        .await
        .unwrap_or((1, String::new()));

    let mut rem_state = RemovalState {
        awg_json,
        awg_dirty: false,
        awg_empty: false,
        awg2_json,
        awg2_dirty: false,
        awg2_empty: false,
        wg_json,
        wg_dirty: false,
        wg_empty: false,
        enigma_json,
        enigma_dirty: false,
        enigma_empty: false,
        hydra_json,
        hydra_dirty: false,
        hydra_empty: false,
        veil_json,
        veil_dirty: false,
        veil_empty: false,
        obscure_json,
        obscure_dirty: false,
        obscure_empty: false,
    };

    for prof in profiles {
        remove_profile_in_memory(&mut cfg, &mut rem_state, prof);
    }

    let mut extra_script = String::new();
    if rem_state.awg_dirty {
        if rem_state.awg_empty {
            extra_script.push_str(&format!("rm -f \"{}\"\n", awg_file));
        } else if let Some(ref j) = rem_state.awg_json {
            let s = serde_json::to_string_pretty(j).unwrap_or_default();
            extra_script.push_str(&format!(
                "cat << 'EOF_AWG' > \"{awg_file}\"\n{s}\nEOF_AWG\nchmod 600 \"{awg_file}\"\n"
            ));
        }
    }
    if rem_state.awg2_dirty {
        if rem_state.awg2_empty {
            extra_script.push_str(&format!("rm -f \"{}\"\n", awg2_file));
        } else if let Some(ref j) = rem_state.awg2_json {
            let s = serde_json::to_string_pretty(j).unwrap_or_default();
            extra_script.push_str(&format!(
                "cat << 'EOF_AWG2' > \"{awg2_file}\"\n{s}\nEOF_AWG2\nchmod 600 \"{awg2_file}\"\n"
            ));
        }
    }
    if rem_state.wg_dirty {
        if rem_state.wg_empty {
            extra_script.push_str(&format!("rm -f \"{}\"\n", wg_file));
        } else if let Some(ref j) = rem_state.wg_json {
            let s = serde_json::to_string_pretty(j).unwrap_or_default();
            extra_script.push_str(&format!(
                "cat << 'EOF_WG' > \"{wg_file}\"\n{s}\nEOF_WG\nchmod 600 \"{wg_file}\"\n"
            ));
        }
    }
    if rem_state.enigma_dirty {
        if rem_state.enigma_empty {
            extra_script.push_str(&format!(
                "systemctl stop \"neuroveil-enigma-{cid}\" >/dev/null 2>&1 || true\n\
                 systemctl disable \"neuroveil-enigma-{cid}\" >/dev/null 2>&1 || true\n\
                 if [ -f \"{cdir}/enigma.pid\" ]; then kill \"$(cat \"{cdir}/enigma.pid\" 2>/dev/null)\" >/dev/null 2>&1 || true; fi\n\
                 rm -f \"/etc/systemd/system/neuroveil-enigma-{cid}.service\" \"{enigma_file}\" \"{cdir}/enigma.nvkey\" \"{cdir}/enigma.pid\"\n\
                 systemctl daemon-reload >/dev/null 2>&1 || true\n",
                cid = target.id,
                cdir = target.cdir,
                enigma_file = enigma_file
            ));
        } else if let Some(ref j) = rem_state.enigma_json {
            let s = serde_json::to_string_pretty(j).unwrap_or_default();
            extra_script.push_str(&format!(
                "cat << 'EOF_ENIGMA' > \"{enigma_file}\"\n{s}\nEOF_ENIGMA\nchmod 600 \"{enigma_file}\"\n"
            ));
        }
    }
    if rem_state.hydra_dirty {
        if rem_state.hydra_empty {
            extra_script.push_str(&format!(
                "systemctl stop \"neuroveil-hydra-{cid}\" >/dev/null 2>&1 || true\n\
                 systemctl disable \"neuroveil-hydra-{cid}\" >/dev/null 2>&1 || true\n\
                 if [ -f \"{cdir}/hydra.pid\" ]; then kill \"$(cat \"{cdir}/hydra.pid\" 2>/dev/null)\" >/dev/null 2>&1 || true; fi\n\
                 rm -f \"/etc/systemd/system/neuroveil-hydra-{cid}.service\" \"{hydra_file}\" \"{cdir}/hydra.nvkey\" \"{cdir}/hydra.pid\"\n\
                 systemctl daemon-reload >/dev/null 2>&1 || true\n",
                cid = target.id,
                cdir = target.cdir,
                hydra_file = hydra_file
            ));
        } else if let Some(ref j) = rem_state.hydra_json {
            let s = serde_json::to_string_pretty(j).unwrap_or_default();
            extra_script.push_str(&format!(
                "cat << 'EOF_HYDRA' > \"{hydra_file}\"\n{s}\nEOF_HYDRA\nchmod 600 \"{hydra_file}\"\n"
            ));
        }
    }
    if rem_state.veil_dirty {
        if rem_state.veil_empty {
            let is_shared_dual = rem_state
                .veil_json
                .as_ref()
                .and_then(|j| j.get("shared_dual").and_then(|v| v.as_bool()))
                .unwrap_or(false);
            if is_shared_dual {
                extra_script.push_str(&format!(
                    "rm -f \"{veil_file}\"\n\
                     if [ ! -f \"{obscure_file}\" ]; then\n\
                       systemctl stop \"neuroveil-veil-{cid}\" >/dev/null 2>&1 || true\n\
                       systemctl disable \"neuroveil-veil-{cid}\" >/dev/null 2>&1 || true\n\
                       if [ -f \"{cdir}/veil.pid\" ]; then kill \"$(cat \"{cdir}/veil.pid\" 2>/dev/null)\" >/dev/null 2>&1 || true; fi\n\
                       rm -f \"/etc/systemd/system/neuroveil-veil-{cid}.service\" \"{cdir}/veil.pid\"\n\
                       systemctl daemon-reload >/dev/null 2>&1 || true\n\
                     fi\n",
                    cid = target.id,
                    cdir = target.cdir,
                    veil_file = veil_file,
                    obscure_file = obscure_file
                ));
            } else {
                extra_script.push_str(&format!(
                    "systemctl stop \"neuroveil-veil-{cid}\" >/dev/null 2>&1 || true\n\
                     systemctl disable \"neuroveil-veil-{cid}\" >/dev/null 2>&1 || true\n\
                     if [ -f \"{cdir}/veil.pid\" ]; then kill \"$(cat \"{cdir}/veil.pid\" 2>/dev/null)\" >/dev/null 2>&1 || true; fi\n\
                     rm -f \"/etc/systemd/system/neuroveil-veil-{cid}.service\" \"{veil_file}\" \"{cdir}/veil.pid\"\n\
                     systemctl daemon-reload >/dev/null 2>&1 || true\n",
                    cid = target.id,
                    cdir = target.cdir,
                    veil_file = veil_file
                ));
            }
        } else if let Some(ref j) = rem_state.veil_json {
            let s = serde_json::to_string_pretty(j).unwrap_or_default();
            extra_script.push_str(&format!(
                "cat << 'EOF_VEIL' > \"{veil_file}\"\n{s}\nEOF_VEIL\nchmod 600 \"{veil_file}\"\n"
            ));
        }
    }
    if rem_state.obscure_dirty {
        if rem_state.obscure_empty {
            let is_shared_dual = rem_state
                .obscure_json
                .as_ref()
                .and_then(|j| j.get("shared_dual").and_then(|v| v.as_bool()))
                .unwrap_or(false);
            if is_shared_dual {
                extra_script.push_str(&format!(
                    "rm -f \"{obscure_file}\"\n\
                     if [ ! -f \"{veil_file}\" ]; then\n\
                       systemctl stop \"neuroveil-veil-{cid}\" >/dev/null 2>&1 || true\n\
                       systemctl disable \"neuroveil-veil-{cid}\" >/dev/null 2>&1 || true\n\
                       if [ -f \"{cdir}/veil.pid\" ]; then kill \"$(cat \"{cdir}/veil.pid\" 2>/dev/null)\" >/dev/null 2>&1 || true; fi\n\
                       rm -f \"/etc/systemd/system/neuroveil-veil-{cid}.service\" \"{cdir}/veil.pid\"\n\
                       systemctl daemon-reload >/dev/null 2>&1 || true\n\
                     fi\n",
                    cid = target.id,
                    cdir = target.cdir,
                    veil_file = veil_file,
                    obscure_file = obscure_file
                ));
            } else {
                extra_script.push_str(&format!(
                    "systemctl stop \"neuroveil-obscure-{cid}\" >/dev/null 2>&1 || true\n\
                     systemctl disable \"neuroveil-obscure-{cid}\" >/dev/null 2>&1 || true\n\
                     if [ -f \"{cdir}/obscure.pid\" ]; then kill \"$(cat \"{cdir}/obscure.pid\" 2>/dev/null)\" >/dev/null 2>&1 || true; fi\n\
                     rm -f \"/etc/systemd/system/neuroveil-obscure-{cid}.service\" \"{obscure_file}\" \"{cdir}/obscure.pid\"\n\
                     systemctl daemon-reload >/dev/null 2>&1 || true\n",
                    cid = target.id,
                    cdir = target.cdir,
                    obscure_file = obscure_file
                ));
            }
        } else if let Some(ref j) = rem_state.obscure_json {
            let s = serde_json::to_string_pretty(j).unwrap_or_default();
            extra_script.push_str(&format!(
                "cat << 'EOF_OBSCURE' > \"{obscure_file}\"\n{s}\nEOF_OBSCURE\nchmod 600 \"{obscure_file}\"\n"
            ));
        }
    }

    let prof_refs: Vec<&VpnProfile> = profiles.iter().collect();
    let multi_script = build_multi_prune_script(&multi_file, &multi_raw, group_id, &prof_refs);
    extra_script.push_str(&multi_script);

    let has_inbounds = cfg["inbounds"]
        .as_array()
        .map(|a| !a.is_empty())
        .unwrap_or(false);
    let has_endpoints = cfg["endpoints"]
        .as_array()
        .map(|a| !a.is_empty())
        .unwrap_or(false);

    if !has_endpoints {
        if let Some(obj) = cfg.as_object_mut() {
            obj.remove("endpoints");
        }
    }

    let new_cfg_str = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
    let service_action = build_container_restart_cmd(&target, has_inbounds || has_endpoints);

    let update_cmd = format!(
        r#"set -e
cat << 'EOF_CFG' > "{cdir}/config.json"
{new_cfg_str}
EOF_CFG
{extra_script}
{service_action}
"#,
        cdir = target.cdir,
        new_cfg_str = new_cfg_str,
        extra_script = extra_script,
        service_action = service_action
    );

    let (upd_code, upd_out) = run_remote_cmd(&sess, &update_cmd).await?;
    let _ = sess
        .disconnect(russh::Disconnect::ByApplication, "done", "en")
        .await;
    if upd_code != 0 {
        return Err(format!(
            "Ошибка обновления контейнера {} при удалении группы: {}",
            target.id, upd_out
        ));
    }

    emit_log(
        app,
        &format!(
            "Мультипротокольная группа «{}» удалена с сервера {} (контейнер {})!",
            group_name, creds.host, target.id
        ),
    );
    Ok(())
}

fn rand_u32_from_uuid() -> u32 {
    let b = *Uuid::new_v4().as_bytes();
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

fn is_exit_wg_family(protocol: &str) -> bool {
    matches!(
        protocol.trim().to_lowercase().as_str(),
        "amneziawg" | "awg" | "awg2" | "wireguard" | "wg" | "awg_vless"
    )
}

/// Deploys an isolated sing-box Bridge Gateway on Server 1 (Entry VPS) that accepts a standard
/// single-protocol client connection (WireGuard / AmneziaWG 1.0 / AmneziaWG 3.1 / VLESS Reality /
/// Shadowsocks / Hysteria 2) from a Router, Phone, TV, or PC and transparently routes 100% of
/// its traffic into `exit_profile` (Server 2 — Exit VPS).
pub async fn deploy_bridge_client_gateway(
    app: &AppHandle,
    req: &CreateBridgeClientRequest,
    exit_profile: &VpnProfile,
) -> Result<BridgeClientConfig, String> {
    let emit_gw = |msg: &str| {
        let _ = app.emit("bridge-gateway-log", msg.to_string());
    };

    let entry_host = strip_ip_brackets(&req.entry_host);
    let entry_port = if req.entry_ssh_port == 0 {
        22
    } else {
        req.entry_ssh_port
    };
    let entry_user = if req.entry_username.trim().is_empty() {
        "root".to_string()
    } else {
        req.entry_username.trim().to_string()
    };
    let proto = req.protocol.trim().to_lowercase();

    if entry_host.is_empty() || req.entry_password.trim().is_empty() {
        return Err("Укажите IP-адрес и SSH-пароль Входного моста (Сервер 1).".to_string());
    }
    if exit_profile.protocol == "enigma"
        || is_hydra_protocol(&exit_profile.protocol)
        || is_veil_family_protocol(&exit_profile.protocol)
    {
        return Err("Протокол Enigma / Hydra / Veil / Obscure не может быть Выходным сервером для шлюза моста.".to_string());
    }
    if !matches!(
        proto.as_str(),
        "wireguard" | "amneziawg_router" | "amneziawg" | "vless" | "shadowsocks" | "hysteria2"
    ) {
        return Err(format!("Неподдерживаемый протокол шлюза моста: {}", proto));
    }

    let device_name = if req.name.trim().is_empty() {
        match proto.as_str() {
            "wireguard" => "Роутер (WireGuard)".to_string(),
            "amneziawg_router" => "Роутер (AmneziaWG 1.0)".to_string(),
            "amneziawg" => "Устройство (AmneziaWG 3.1)".to_string(),
            "vless" => "Устройство (VLESS Reality)".to_string(),
            "shadowsocks" => "Роутер (Shadowsocks)".to_string(),
            "hysteria2" => "Устройство (Hysteria 2)".to_string(),
            _ => "Устройство через мост".to_string(),
        }
    } else {
        req.name.trim().to_string()
    };

    emit_gw(&format!(
        "1/5 Подключение по SSH к Входному мосту {}...",
        format_host_port(&entry_host, entry_port)
    ));
    let sess = connect_ssh_endpoint(
        app,
        &entry_host,
        entry_port,
        &entry_user,
        &req.entry_password,
        "",
    )
    .await?;

    let gw_short = Uuid::new_v4().simple().to_string()[..8].to_string();
    let gw_id = format!("bgw-{}", gw_short);
    let service_name = format!("neuroveil-{}", gw_id);
    let gw_dir = format!("/opt/neuroveil/bridge-gateways/{}", gw_id);

    // Ensure sing-box is installed & detect Docker/systemd + architecture
    emit_gw("2/5 Проверка ядра sing-box и свободных портов на Входном мосте...");
    let (_, arch_raw) = run_remote_cmd(&sess, "uname -m").await?;
    let sb_arch = match arch_raw.trim() {
        "aarch64" | "arm64" => "arm64",
        "armv7l" => "armv7",
        _ => "amd64",
    };

    let prep_cmd = format!(
        r#"
set -e
mkdir -p "{gdir}"
if [ ! -x /usr/local/bin/sing-box ]; then
    SB_TAG=$(curl -fsSL https://api.github.com/repos/Leadaxe/sing-box-lx/releases/latest 2>/dev/null | grep '"tag_name"' | head -n 1 | cut -d '"' -f 4 || true)
    if [ -n "$SB_TAG" ]; then
        SB_VER="${{SB_TAG#v}}"
        URL="https://github.com/Leadaxe/sing-box-lx/releases/download/${{SB_TAG}}/sing-box-${{SB_VER}}-linux-{arch}.tar.gz"
    else
        SB_VER_UP=$(curl -fsSL https://api.github.com/repos/SagerNet/sing-box/releases/latest | grep '"tag_name"' | head -n 1 | cut -d '"' -f 4 | sed 's/^v//')
        URL="https://github.com/SagerNet/sing-box/releases/download/v${{SB_VER_UP}}/sing-box-${{SB_VER_UP}}-linux-{arch}.tar.gz"
    fi
    rm -rf /tmp/sb-bgw-install && mkdir -p /tmp/sb-bgw-install
    curl -fsSL "$URL" -o /tmp/sb-bgw-install/sb.tar.gz
    tar -xzf /tmp/sb-bgw-install/sb.tar.gz -C /tmp/sb-bgw-install
    mv -f /tmp/sb-bgw-install/sing-box-*/sing-box /usr/local/bin/sing-box.tmp
    chmod +x /usr/local/bin/sing-box.tmp
    mv -f /usr/local/bin/sing-box.tmp /usr/local/bin/sing-box
    rm -rf /tmp/sb-bgw-install
fi
DOCKER_OK=0
if command -v docker >/dev/null 2>&1 && docker info >/dev/null 2>&1; then
    if docker image inspect debian:bookworm-slim >/dev/null 2>&1; then
        DOCKER_OK=1
    fi
fi
echo "DOCKER_OK=$DOCKER_OK"
echo "===PORTS==="
ss -tulnH 2>/dev/null | awk '{{print $5}}' | rev | cut -d: -f1 | rev | sort -un || true
grep -hoE '"(listen_port|external_port|wg_port)"\s*:\s*[0-9]+' /etc/sing-box/config.json /opt/neuroveil/containers/*/config.json /opt/neuroveil/bridge-gateways/*/config.json 2>/dev/null | grep -oE '[0-9]+' || true
echo "===SUBNETS99==="
grep -hoE '10\.99\.[0-9]+' /opt/neuroveil/bridge-gateways/*/config.json 2>/dev/null | sort -u || true
"#,
        gdir = gw_dir,
        arch = sb_arch
    );

    let (prep_code, prep_out) = run_remote_cmd(&sess, &prep_cmd).await?;
    if prep_code != 0 {
        let _ = sess
            .disconnect(russh::Disconnect::ByApplication, "prep failed", "en")
            .await;
        return Err(format!(
            "Ошибка подготовки Входного моста ({}): {}",
            entry_host, prep_out
        ));
    }

    let use_docker = prep_out.lines().any(|l| l.trim() == "DOCKER_OK=1");
    let mut used_ports: HashSet<u16> = HashSet::new();
    let mut used_octets: HashSet<u8> = HashSet::new();
    let mut sec = "";
    for line in prep_out.lines() {
        let t = line.trim();
        if t == "===PORTS===" {
            sec = "ports";
            continue;
        }
        if t == "===SUBNETS99===" {
            sec = "subnets";
            continue;
        }
        if sec == "ports" {
            if let Ok(p) = t.parse::<u16>() {
                if p > 0 {
                    used_ports.insert(p);
                }
            }
        } else if sec == "subnets" {
            if let Some(oct) = t.strip_prefix("10.99.").and_then(|s| s.parse::<u8>().ok()) {
                used_octets.insert(oct);
            }
        }
    }

    // Choose listen port
    let listen_port: u16 = if req.custom_port > 0 {
        if used_ports.contains(&req.custom_port) {
            let _ = sess
                .disconnect(russh::Disconnect::ByApplication, "port busy", "en")
                .await;
            return Err(format!(
                "Порт {} уже занят на Входном мосте {}. Укажите другой порт или оставьте 0 для автоподбора.",
                req.custom_port, entry_host
            ));
        }
        req.custom_port
    } else {
        let candidates: Vec<u16> = match proto.as_str() {
            "wireguard" => (51830..=52999).collect(),
            "amneziawg_router" => (52100..=53999).collect(),
            "amneziawg" => (53100..=54999).collect(),
            "vless" => {
                let mut v = vec![8443, 9443, 2053, 2083, 2087, 2096];
                v.extend(10443..=19999);
                v
            }
            "shadowsocks" => {
                let mut v = vec![8388, 9388, 10388];
                v.extend(18388..=28388);
                v
            }
            "hysteria2" => {
                let mut v = vec![18443, 19443, 24443];
                v.extend(25000..=35000);
                v
            }
            _ => (20000..=30000).collect(),
        };
        candidates
            .into_iter()
            .find(|p| !used_ports.contains(p))
            .ok_or_else(|| "Не удалось найти свободный порт на Входном мосте.".to_string())?
    };

    let subnet_octet: u8 = (1u8..=250u8)
        .find(|o| !used_octets.contains(o))
        .unwrap_or(1);

    let is_wg_client = matches!(proto.as_str(), "wireguard" | "amneziawg_router" | "amneziawg");
    let exit_is_wg = is_exit_wg_family(&exit_profile.protocol);
    let wg_mtu: u16 = if exit_is_wg { 1220 } else { 1280 };
    let nested_exit_mtu: Option<u16> = if is_wg_client && exit_is_wg {
        Some(1220)
    } else if exit_is_wg {
        Some(1280)
    } else {
        None
    };

    // Build Exit outbound/endpoint ("bridge-exit") pointing from Server 1 -> Server 2
    let (mut endpoints, mut outbounds) = build_bridge_exit_nodes(exit_profile, nested_exit_mtu);
    outbounds.push(json!({
        "type": "direct",
        "tag": "direct"
    }));

    let mut inbounds: Vec<serde_json::Value> = Vec::new();
    let mut route_rules: Vec<serde_json::Value> = Vec::new();
    let mut fw_rules = String::new();
    let mut extra_pre_cmd = String::new();

    let cfg_cert_path = if use_docker {
        "/etc/sing-box/cert.pem".to_string()
    } else {
        format!("{}/cert.pem", gw_dir)
    };
    let cfg_key_path = if use_docker {
        "/etc/sing-box/key.pem".to_string()
    } else {
        format!("{}/key.pem", gw_dir)
    };

    emit_gw(&format!(
        "3/5 Генерация ключей для {} на порту {} (выход: {} → {})...",
        proto.to_uppercase(),
        listen_port,
        exit_profile.name,
        exit_profile.server
    ));

    let config_format: String;
    let config_text: String;
    let uri: String;

    match proto.as_str() {
        "wireguard" => {
            let (s_priv, s_pub) = generate_wg_keypair_remote(&sess).await?;
            let (c_priv, c_pub) = generate_wg_keypair_remote(&sess).await?;
            let (_, psk_raw) = run_remote_cmd(&sess, "openssl rand -base64 32").await?;
            let psk = psk_raw.trim().lines().last().unwrap_or("").trim().to_string();

            let srv_ip = format!("10.99.{}.1/24", subnet_octet);
            let cli_ip = format!("10.99.{}.2/32", subnet_octet);
            let cidr = format!("10.99.{}.0/24", subnet_octet);

            let mut peer = json!({
                "public_key": c_pub,
                "allowed_ips": [cli_ip]
            });
            if !psk.is_empty() {
                peer["pre_shared_key"] = json!(psk);
            }

            endpoints.push(json!({
                "type": "wireguard",
                "tag": "gw-in",
                "listen_port": listen_port,
                "address": [srv_ip],
                "private_key": s_priv,
                "mtu": wg_mtu,
                "peers": [peer]
            }));

            route_rules.push(json!({
                "inbound": ["gw-in"],
                "outbound": "bridge-exit"
            }));
            route_rules.push(json!({
                "source_ip_cidr": [cidr],
                "outbound": "bridge-exit"
            }));

            fw_rules.push_str(&format!(
                "if command -v ufw >/dev/null 2>&1; then ufw allow {p}/udp >/dev/null 2>&1 || true; fi\n\
                 if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={p}/udp >/dev/null 2>&1 || true; fi\n\
                 iptables -t nat -C PREROUTING -p udp --dport {p} -j RETURN 2>/dev/null || iptables -t nat -I PREROUTING 1 -p udp --dport {p} -j RETURN >/dev/null 2>&1 || true\n\
                 iptables -C INPUT -p udp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT 1 -p udp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
                 iptables -C OUTPUT -p udp --sport {p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT 1 -p udp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n",
                p = listen_port
            ));

            let mut conf = String::new();
            conf.push_str("[Interface]\n");
            conf.push_str(&format!("PrivateKey = {}\n", c_priv));
            conf.push_str(&format!("Address = {}\n", cli_ip));
            conf.push_str("DNS = 1.1.1.1, 1.0.0.1\n");
            conf.push_str(&format!("MTU = {}\n", wg_mtu));
            conf.push_str("\n[Peer]\n");
            conf.push_str(&format!("PublicKey = {}\n", s_pub));
            if !psk.is_empty() {
                conf.push_str(&format!("PresharedKey = {}\n", psk));
            }
            conf.push_str("AllowedIPs = 0.0.0.0/0, ::/0\n");
            conf.push_str(&format!("Endpoint = {}\n", format_host_port(&entry_host, listen_port)));
            conf.push_str("PersistentKeepalive = 25\n");

            config_format = "conf".to_string();
            config_text = conf.clone();
            uri = conf;
        }
        "amneziawg_router" => {
            let (s_priv, s_pub) = generate_wg_keypair_remote(&sess).await?;
            let (c_priv, c_pub) = generate_wg_keypair_remote(&sess).await?;
            let (_, psk_raw) = run_remote_cmd(&sess, "openssl rand -base64 32").await?;
            let psk = psk_raw.trim().lines().last().unwrap_or("").trim().to_string();

            let srv_ip = format!("10.99.{}.1/24", subnet_octet);
            let cli_ip = format!("10.99.{}.2/32", subnet_octet);
            let cidr = format!("10.99.{}.0/24", subnet_octet);

            let jc = 4 + (rand_u32_from_uuid() % 3);
            let jmin = 40u32;
            let jmax = 70u32;
            let s1 = 15 + (rand_u32_from_uuid() % 65);
            let mut s2 = 15 + (rand_u32_from_uuid() % 65);
            if s1 + 56 == s2 {
                s2 = (s2 + 7) % 100 + 15;
            }
            let h1 = 100_000 + (rand_u32_from_uuid() % 1_900_000_000);
            let h2 = (100_000 + (rand_u32_from_uuid() % 1_900_000_000)) ^ 0x1111;
            let h3 = (100_000 + (rand_u32_from_uuid() % 1_900_000_000)) ^ 0x2222;
            let h4 = (100_000 + (rand_u32_from_uuid() % 1_900_000_000)) ^ 0x3333;

            let mut peer = json!({
                "public_key": c_pub,
                "allowed_ips": [cli_ip]
            });
            if !psk.is_empty() {
                peer["pre_shared_key"] = json!(psk);
            }

            endpoints.push(json!({
                "type": "wireguard",
                "tag": "gw-in",
                "listen_port": listen_port,
                "address": [srv_ip],
                "private_key": s_priv,
                "mtu": wg_mtu,
                "jc": jc,
                "jmin": jmin,
                "jmax": jmax,
                "s1": s1,
                "s2": s2,
                "h1": h1,
                "h2": h2,
                "h3": h3,
                "h4": h4,
                "peers": [peer]
            }));

            route_rules.push(json!({
                "inbound": ["gw-in"],
                "outbound": "bridge-exit"
            }));
            route_rules.push(json!({
                "source_ip_cidr": [cidr],
                "outbound": "bridge-exit"
            }));

            fw_rules.push_str(&format!(
                "if command -v ufw >/dev/null 2>&1; then ufw allow {p}/udp >/dev/null 2>&1 || true; fi\n\
                 if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={p}/udp >/dev/null 2>&1 || true; fi\n\
                 iptables -t nat -C PREROUTING -p udp --dport {p} -j RETURN 2>/dev/null || iptables -t nat -I PREROUTING 1 -p udp --dport {p} -j RETURN >/dev/null 2>&1 || true\n\
                 iptables -C INPUT -p udp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT 1 -p udp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
                 iptables -C OUTPUT -p udp --sport {p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT 1 -p udp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n",
                p = listen_port
            ));

            let mut conf = String::new();
            conf.push_str("[Interface]\n");
            conf.push_str(&format!("PrivateKey = {}\n", c_priv));
            conf.push_str(&format!("Address = {}\n", cli_ip));
            conf.push_str("DNS = 1.1.1.1, 1.0.0.1\n");
            conf.push_str(&format!("MTU = {}\n", wg_mtu));
            conf.push_str(&format!("Jc = {}\n", jc));
            conf.push_str(&format!("Jmin = {}\n", jmin));
            conf.push_str(&format!("Jmax = {}\n", jmax));
            conf.push_str(&format!("S1 = {}\n", s1));
            conf.push_str(&format!("S2 = {}\n", s2));
            conf.push_str(&format!("H1 = {}\n", h1));
            conf.push_str(&format!("H2 = {}\n", h2));
            conf.push_str(&format!("H3 = {}\n", h3));
            conf.push_str(&format!("H4 = {}\n", h4));
            conf.push_str("\n[Peer]\n");
            conf.push_str(&format!("PublicKey = {}\n", s_pub));
            if !psk.is_empty() {
                conf.push_str(&format!("PresharedKey = {}\n", psk));
            }
            conf.push_str("AllowedIPs = 0.0.0.0/0, ::/0\n");
            conf.push_str(&format!("Endpoint = {}\n", format_host_port(&entry_host, listen_port)));
            conf.push_str("PersistentKeepalive = 25\n");

            config_format = "conf".to_string();
            config_text = conf.clone();
            uri = conf;
        }
        "amneziawg" => {
            let (s_priv, s_pub) = generate_wg_keypair_remote(&sess).await?;
            let (c_priv, c_pub) = generate_wg_keypair_remote(&sess).await?;
            let (_, psk_raw) = run_remote_cmd(&sess, "openssl rand -base64 32").await?;
            let psk = psk_raw.trim().lines().last().unwrap_or("").trim().to_string();
            let (_, hpk_raw) = run_remote_cmd(&sess, "openssl rand -base64 32").await?;
            let hpk = hpk_raw.trim().lines().last().unwrap_or("").trim().to_string();

            let srv_ip = format!("10.99.{}.1/24", subnet_octet);
            let cli_ip = format!("10.99.{}.2/32", subnet_octet);
            let cidr = format!("10.99.{}.0/24", subnet_octet);

            let jc = 4 + (rand_u32_from_uuid() % 3);
            let jmin = 40u32;
            let jmax = 70u32;
            let s1 = 15 + (rand_u32_from_uuid() % 65);
            let mut s2 = 15 + (rand_u32_from_uuid() % 65);
            if s1 + 56 == s2 {
                s2 = (s2 + 7) % 100 + 15;
            }
            let s3 = 12 + (rand_u32_from_uuid() % 30);
            let s4 = 12 + (rand_u32_from_uuid() % 30);
            let h1 = 100_000 + (rand_u32_from_uuid() % 1_900_000_000);
            let h2 = (100_000 + (rand_u32_from_uuid() % 1_900_000_000)) ^ 0x1111;
            let h3 = (100_000 + (rand_u32_from_uuid() % 1_900_000_000)) ^ 0x2222;
            let h4 = (100_000 + (rand_u32_from_uuid() % 1_900_000_000)) ^ 0x3333;

            let mut peer = json!({
                "public_key": c_pub,
                "allowed_ips": [cli_ip]
            });
            if !psk.is_empty() {
                peer["pre_shared_key"] = json!(psk);
            }

            endpoints.push(json!({
                "type": "wireguard",
                "tag": "gw-in",
                "listen_port": listen_port,
                "address": [srv_ip],
                "private_key": s_priv,
                "mtu": wg_mtu,
                "header_protection_key": hpk,
                "random_trailers": true,
                "disable_cookies": true,
                "rekey_after_time": "100-120",
                "rekey_timeout": "3-7",
                "reject_after_time": "150-180",
                "keepalive_timeout": "5-15",
                "max_handshake_attempts": "15-20",
                "jc": jc,
                "jmin": jmin,
                "jmax": jmax,
                "s1": s1,
                "s2": s2,
                "s3": s3,
                "s4": s4,
                "h1": h1,
                "h2": h2,
                "h3": h3,
                "h4": h4,
                "peers": [peer]
            }));

            route_rules.push(json!({
                "inbound": ["gw-in"],
                "outbound": "bridge-exit"
            }));
            route_rules.push(json!({
                "source_ip_cidr": [cidr],
                "outbound": "bridge-exit"
            }));

            fw_rules.push_str(&format!(
                "if command -v ufw >/dev/null 2>&1; then ufw allow {p}/udp >/dev/null 2>&1 || true; fi\n\
                 if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={p}/udp >/dev/null 2>&1 || true; fi\n\
                 iptables -t nat -C PREROUTING -p udp --dport {p} -j RETURN 2>/dev/null || iptables -t nat -I PREROUTING 1 -p udp --dport {p} -j RETURN >/dev/null 2>&1 || true\n\
                 iptables -C INPUT -p udp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT 1 -p udp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
                 iptables -C OUTPUT -p udp --sport {p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT 1 -p udp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n",
                p = listen_port
            ));

            let temp_prof = VpnProfile {
                id: gw_id.clone(),
                name: device_name.clone(),
                protocol: "amneziawg".to_string(),
                server: entry_host.clone(),
                port: listen_port,
                awg_version: Some("3.1".to_string()),
                awg_private_key: Some(c_priv),
                awg_public_key: Some(s_pub),
                awg_preshared_key: if psk.is_empty() { None } else { Some(psk) },
                awg_local_address: Some(cli_ip),
                awg_jc: Some(jc as u16),
                awg_jmin: Some(jmin as u16),
                awg_jmax: Some(jmax as u16),
                awg_s1: Some(s1 as u16),
                awg_s2: Some(s2 as u16),
                awg_s3: Some(s3 as u16),
                awg_s4: Some(s4 as u16),
                awg_h1: Some(h1.to_string()),
                awg_h2: Some(h2.to_string()),
                awg_h3: Some(h3.to_string()),
                awg_h4: Some(h4.to_string()),
                awg_header_protection_key: Some(hpk),
                awg_random_trailers: Some(true),
                awg_disable_cookies: Some(true),
                awg_persistent_keepalive: Some("25".to_string()),
                ..Default::default()
            };

            let conf = build_awg_conf(&temp_prof);
            let awg_uri = build_profile_uri(&temp_prof);
            config_format = "conf".to_string();
            config_text = conf;
            uri = awg_uri;
        }
        "vless" => {
            let (r_priv, r_pub, r_sid) = generate_reality_keypair_remote(&sess).await?;
            let client_uuid = Uuid::new_v4().to_string();
            let sni = if req.reality_sni.trim().is_empty() {
                "www.microsoft.com".to_string()
            } else {
                req.reality_sni.trim().to_string()
            };

            inbounds.push(json!({
                "type": "vless",
                "tag": "gw-in",
                "listen": "::",
                "listen_port": listen_port,
                "users": [
                    {
                        "name": device_name,
                        "uuid": client_uuid,
                        "flow": "xtls-rprx-vision"
                    }
                ],
                "tls": {
                    "enabled": true,
                    "server_name": sni,
                    "reality": {
                        "enabled": true,
                        "handshake": {
                            "server": sni,
                            "server_port": 443
                        },
                        "private_key": r_priv,
                        "short_id": [r_sid]
                    }
                }
            }));

            route_rules.push(json!({
                "inbound": ["gw-in"],
                "outbound": "bridge-exit"
            }));

            fw_rules.push_str(&format!(
                "if command -v ufw >/dev/null 2>&1; then ufw allow {p}/tcp >/dev/null 2>&1 || true; fi\n\
                 if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={p}/tcp >/dev/null 2>&1 || true; fi\n\
                 iptables -C INPUT -p tcp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT 1 -p tcp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
                 iptables -C OUTPUT -p tcp --sport {p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT 1 -p tcp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n",
                p = listen_port
            ));

            let built_uri = format!(
                "vless://{}@{}?encryption=none&flow=xtls-rprx-vision&security=reality&sni={}&fp=chrome&pbk={}&sid={}&type=tcp#{}",
                urlencoding::encode(&client_uuid),
                format_host_port(&entry_host, listen_port),
                urlencoding::encode(&sni),
                urlencoding::encode(&r_pub),
                urlencoding::encode(&r_sid),
                urlencoding::encode(&device_name),
            );
            config_format = "uri".to_string();
            config_text = built_uri.clone();
            uri = built_uri;
        }
        "shadowsocks" => {
            use base64::Engine;
            let ss_method = "aes-256-gcm";
            let ss_pass = Uuid::new_v4().simple().to_string()[..24].to_string();

            inbounds.push(json!({
                "type": "shadowsocks",
                "tag": "gw-in",
                "listen": "::",
                "listen_port": listen_port,
                "method": ss_method,
                "password": ss_pass
            }));

            route_rules.push(json!({
                "inbound": ["gw-in"],
                "outbound": "bridge-exit"
            }));

            fw_rules.push_str(&format!(
                "if command -v ufw >/dev/null 2>&1; then ufw allow {p}/tcp >/dev/null 2>&1 || true; ufw allow {p}/udp >/dev/null 2>&1 || true; fi\n\
                 if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={p}/tcp >/dev/null 2>&1 || true; firewall-cmd --permanent --add-port={p}/udp >/dev/null 2>&1 || true; fi\n\
                 iptables -t nat -C PREROUTING -p udp --dport {p} -j RETURN 2>/dev/null || iptables -t nat -I PREROUTING 1 -p udp --dport {p} -j RETURN >/dev/null 2>&1 || true\n\
                 iptables -C INPUT -p tcp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT 1 -p tcp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
                 iptables -C INPUT -p udp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT 1 -p udp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
                 iptables -C OUTPUT -p tcp --sport {p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT 1 -p tcp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
                 iptables -C OUTPUT -p udp --sport {p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT 1 -p udp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n",
                p = listen_port
            ));

            let userinfo = base64::engine::general_purpose::URL_SAFE_NO_PAD
                .encode(format!("{}:{}", ss_method, ss_pass));
            let built_uri = format!(
                "ss://{}@{}#{}",
                userinfo,
                format_host_port(&entry_host, listen_port),
                urlencoding::encode(&device_name),
            );
            config_format = "uri".to_string();
            config_text = built_uri.clone();
            uri = built_uri;
        }
        "hysteria2" => {
            let hy2_pass = Uuid::new_v4().simple().to_string()[..24].to_string();
            let sni = if req.reality_sni.trim().is_empty() {
                "www.bing.com".to_string()
            } else {
                req.reality_sni.trim().to_string()
            };

            extra_pre_cmd.push_str(&format!(
                r#"
openssl ecparam -genkey -name prime256v1 -out "{gdir}/key.pem" >/dev/null 2>&1
openssl req -new -x509 -key "{gdir}/key.pem" -out "{gdir}/cert.pem" -subj "/CN={sni}" -days 3650 >/dev/null 2>&1
chmod 600 "{gdir}/key.pem"
"#,
                gdir = gw_dir,
                sni = sni
            ));

            inbounds.push(json!({
                "type": "hysteria2",
                "tag": "gw-in",
                "listen": "::",
                "listen_port": listen_port,
                "users": [
                    {
                        "name": device_name,
                        "password": hy2_pass
                    }
                ],
                "masquerade": format!("https://{}", sni),
                "tls": {
                    "enabled": true,
                    "server_name": sni,
                    "alpn": ["h3"],
                    "certificate_path": cfg_cert_path,
                    "key_path": cfg_key_path
                }
            }));

            route_rules.push(json!({
                "inbound": ["gw-in"],
                "outbound": "bridge-exit"
            }));

            fw_rules.push_str(&format!(
                "if command -v ufw >/dev/null 2>&1; then ufw allow {p}/udp >/dev/null 2>&1 || true; fi\n\
                 if command -v firewall-cmd >/dev/null 2>&1; then firewall-cmd --permanent --add-port={p}/udp >/dev/null 2>&1 || true; fi\n\
                 iptables -t nat -C PREROUTING -p udp --dport {p} -j RETURN 2>/dev/null || iptables -t nat -I PREROUTING 1 -p udp --dport {p} -j RETURN >/dev/null 2>&1 || true\n\
                 iptables -C INPUT -p udp --dport {p} -j ACCEPT 2>/dev/null || iptables -I INPUT 1 -p udp --dport {p} -j ACCEPT >/dev/null 2>&1 || true\n\
                 iptables -C OUTPUT -p udp --sport {p} -j ACCEPT 2>/dev/null || iptables -I OUTPUT 1 -p udp --sport {p} -j ACCEPT >/dev/null 2>&1 || true\n",
                p = listen_port
            ));

            let built_uri = format!(
                "hysteria2://{}@{}/?sni={}&insecure=1#{}",
                urlencoding::encode(&hy2_pass),
                format_host_port(&entry_host, listen_port),
                urlencoding::encode(&sni),
                urlencoding::encode(&device_name),
            );
            config_format = "uri".to_string();
            config_text = built_uri.clone();
            uri = built_uri;
        }
        _ => unreachable!(),
    }

    let mut gw_config = json!({
        "log": {
            "level": "info",
            "timestamp": true
        },
        "dns": {
            "servers": [
                {
                    "type": "udp",
                    "tag": "dns-direct",
                    "server": "1.1.1.1"
                }
            ],
            "final": "dns-direct",
            "strategy": "ipv4_only"
        },
        "inbounds": inbounds,
        "outbounds": outbounds,
        "route": {
            "rules": route_rules,
            "final": "bridge-exit",
            "default_domain_resolver": "dns-direct"
        }
    });
    if !endpoints.is_empty() {
        gw_config["endpoints"] = json!(endpoints);
    }

    let gw_config_str = serde_json::to_string_pretty(&gw_config).map_err(|e| e.to_string())?;
    let runtime_name = if use_docker { "docker" } else { "systemd" };
    let created_at = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();

    let meta_json = json!({
        "id": gw_id,
        "name": device_name,
        "protocol": proto,
        "listen_port": listen_port,
        "exit_server": exit_profile.server,
        "exit_protocol": exit_profile.protocol,
        "runtime": runtime_name,
        "service_name": service_name,
        "created_at": created_at
    });
    let meta_str = serde_json::to_string_pretty(&meta_json).unwrap_or_default();

    let start_cmd = if use_docker {
        format!(
            r#"
docker rm -f "{svc}" >/dev/null 2>&1 || true
TUN_FLAG=""
if [ -e /dev/net/tun ]; then TUN_FLAG="--device=/dev/net/tun"; fi
docker run -d \
  --name "{svc}" \
  --restart=always \
  --network=host \
  --cap-add=NET_ADMIN \
  $TUN_FLAG \
  -e ENABLE_DEPRECATED_LEGACY_DOMAIN_STRATEGY_OPTIONS=true \
  -v /usr/local/bin/sing-box:/usr/local/bin/sing-box:ro \
  -v "{gdir}":/etc/sing-box \
  debian:bookworm-slim \
  /usr/local/bin/sing-box run -c /etc/sing-box/config.json
sleep 1
STATE=$(docker inspect -f '{{{{.State.Running}}}}' "{svc}" 2>/dev/null || echo false)
if [ "$STATE" != "true" ]; then
    echo "ERR_START_FAILED"
    docker logs --tail 25 "{svc}" 2>&1 || true
    exit 1
fi
"#,
            svc = service_name,
            gdir = gw_dir
        )
    } else {
        format!(
            r#"
cat << 'EOF_BGW_SVC' > "/etc/systemd/system/{svc}.service"
[Unit]
Description=NeuroVeil Bridge Gateway {gid} ({dname})
After=network.target nss-lookup.target

[Service]
Type=simple
Environment=ENABLE_DEPRECATED_LEGACY_DOMAIN_STRATEGY_OPTIONS=true
ExecStart=/usr/local/bin/sing-box run -c {gdir}/config.json
Restart=on-failure
RestartSec=3
OOMScoreAdjust=-800
LimitNOFILE=1048576

[Install]
WantedBy=multi-user.target
EOF_BGW_SVC
systemctl daemon-reload >/dev/null 2>&1 || true
systemctl enable "{svc}" >/dev/null 2>&1 || true
systemctl restart "{svc}"
sleep 1
if ! systemctl is-active --quiet "{svc}"; then
    echo "ERR_START_FAILED"
    journalctl -u "{svc}" -n 25 --no-pager 2>&1 || true
    exit 1
fi
"#,
            svc = service_name,
            gid = gw_id,
            dname = sanitize_systemd_label(&device_name),
            gdir = gw_dir
        )
    };

    // For config check: if use_docker, test with host paths or inside docker run --rm check
    let check_cmd = if use_docker {
        format!(
            r#"docker run --rm -e ENABLE_DEPRECATED_LEGACY_DOMAIN_STRATEGY_OPTIONS=true -v /usr/local/bin/sing-box:/usr/local/bin/sing-box:ro -v "{gdir}":/etc/sing-box debian:bookworm-slim /usr/local/bin/sing-box check -c /etc/sing-box/config.json"#,
            gdir = gw_dir
        )
    } else {
        format!(
            r#"ENABLE_DEPRECATED_LEGACY_DOMAIN_STRATEGY_OPTIONS=true /usr/local/bin/sing-box check -c "{gdir}/config.json""#,
            gdir = gw_dir
        )
    };

    emit_gw("4/5 Загрузка конфигурации шлюза моста и проверка sing-box check...");
    let deploy_script = format!(
        r#"
set -e
mkdir -p "{gdir}"
{extra_pre}
cat << 'EOF_BGW_CFG' > "{gdir}/config.json"
{cfg_str}
EOF_BGW_CFG
cat << 'EOF_BGW_META' > "{gdir}/meta.json"
{meta_str}
EOF_BGW_META
{check_cmd}
{fw_rules}
{start_cmd}
echo "BGW_OK"
"#,
        gdir = gw_dir,
        extra_pre = extra_pre_cmd,
        cfg_str = gw_config_str,
        meta_str = meta_str,
        check_cmd = check_cmd,
        fw_rules = fw_rules,
        start_cmd = start_cmd
    );

    let (dep_code, dep_out) = run_remote_cmd(&sess, &deploy_script).await?;
    let _ = sess
        .disconnect(russh::Disconnect::ByApplication, "done", "en")
        .await;

    if dep_code != 0 || !dep_out.contains("BGW_OK") {
        return Err(format!(
            "Ошибка запуска шлюза моста на {}: {}",
            entry_host, dep_out
        ));
    }

    emit_gw(&format!(
        "5/5 Готово! Шлюз «{}» запущен на {}:{} → {} ({})",
        device_name,
        entry_host,
        listen_port,
        exit_profile.server,
        exit_profile.protocol.to_uppercase()
    ));

    Ok(BridgeClientConfig {
        id: gw_id,
        name: device_name,
        protocol: proto,
        entry_host,
        entry_ssh_port: entry_port,
        entry_username: entry_user,
        listen_port,
        exit_profile_id: exit_profile.id.clone(),
        exit_profile_name: exit_profile.name.clone(),
        exit_server: exit_profile.server.clone(),
        exit_protocol: exit_profile.protocol.clone(),
        config_format,
        config_text,
        uri,
        service_name,
        runtime: runtime_name.to_string(),
        created_at,
    })
}

/// Stops and removes a Bridge Gateway container/service from Entry VPS via SSH.
pub async fn remove_bridge_client_gateway(
    app: &AppHandle,
    cfg: &BridgeClientConfig,
    password: &str,
) -> Result<String, String> {
    let sess = connect_ssh_endpoint(
        app,
        &cfg.entry_host,
        if cfg.entry_ssh_port == 0 {
            22
        } else {
            cfg.entry_ssh_port
        },
        if cfg.entry_username.trim().is_empty() {
            "root"
        } else {
            &cfg.entry_username
        },
        password,
        "",
    )
    .await?;

    let safe_gw_id = validate_safe_id(&cfg.id, "шлюза")?;
    let safe_svc = validate_safe_id(cfg.service_name.trim(), "сервиса шлюза")?;
    let gw_dir = format!("/opt/neuroveil/bridge-gateways/{}", safe_gw_id);
    let svc = safe_svc.as_str();
    let rm_cmd = format!(
        r#"
if command -v docker >/dev/null 2>&1; then
    docker rm -f "{svc}" >/dev/null 2>&1 || true
fi
if [ -f "/etc/systemd/system/{svc}.service" ]; then
    systemctl disable --now "{svc}" >/dev/null 2>&1 || true
    rm -f "/etc/systemd/system/{svc}.service"
    systemctl daemon-reload >/dev/null 2>&1 || true
fi
rm -rf "{gdir}"
echo "BGW_REMOVED"
"#,
        svc = svc,
        gdir = gw_dir
    );

    let (code, out) = run_remote_cmd(&sess, &rm_cmd).await?;
    let _ = sess
        .disconnect(russh::Disconnect::ByApplication, "removed", "en")
        .await;

    if code != 0 && !out.contains("BGW_REMOVED") {
        return Err(format!("Ошибка удаления шлюза с {}: {}", cfg.entry_host, out));
    }

    Ok(format!(
        "Шлюз «{}» остановлен и удалён с Входного моста {}",
        cfg.name, cfg.entry_host
    ))
}

fn shell_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}

pub async fn exec_vps_console_command(
    app: &AppHandle,
    creds: &VpsCredentials,
    command: &str,
    cwd: Option<&str>,
) -> Result<VpsConsoleExecResult, String> {
    let cmd_trimmed = command.trim();
    if cmd_trimmed.is_empty() {
        return Err("Введите команду для выполнения на сервере".to_string());
    }

    let sess = connect_ssh(app, creds).await?;

    let marker = format!("__NV_CONSOLE_{}__", Uuid::new_v4().simple());
    let cd_prefix = match cwd.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        Some(dir) => format!("cd {} 2>/dev/null || true\n", shell_single_quote(dir)),
        None => String::new(),
    };

    // Execute command in current shell so `cd` changes persist to `pwd`
    let wrapped = format!(
        "{cd_prefix}{cmd}\n__NV_RC=$?\nprintf '\\n{marker}:%s:%s\\n' \"$__NV_RC\" \"$(pwd 2>/dev/null || echo /)\"\n",
        cd_prefix = cd_prefix,
        cmd = cmd_trimmed,
        marker = marker
    );

    let run_res = tokio::time::timeout(
        Duration::from_secs(45),
        run_remote_cmd(&sess, &wrapped),
    )
    .await;
    let _ = sess
        .disconnect(russh::Disconnect::ByApplication, "console done", "en")
        .await;

    let (raw_code, raw_out) = match run_res {
        Ok(Ok(pair)) => pair,
        Ok(Err(e)) => return Err(e),
        Err(_) => {
            return Err(
                "Команда превысила таймаут 45 сек. Для интерактивных программ (htop, nano, top) используйте системный терминал или неинтерактивные флаги (например: top -bn1, journalctl --no-pager)."
                    .to_string(),
            );
        }
    };

    let mut exit_code = raw_code as i32;
    let mut new_cwd = cwd.unwrap_or("~").trim().to_string();
    let mut stdout_lines: Vec<&str> = Vec::new();
    let prefix = format!("{}:", marker);

    for line in raw_out.lines() {
        if let Some(rest) = line.trim().strip_prefix(&prefix) {
            if let Some((rc_str, pwd_str)) = rest.split_once(':') {
                if let Ok(rc) = rc_str.trim().parse::<i32>() {
                    exit_code = rc;
                }
                if !pwd_str.trim().is_empty() {
                    new_cwd = pwd_str.trim().to_string();
                }
            }
        } else {
            stdout_lines.push(line);
        }
    }

    // Trim trailing empty line added by the marker's leading newline
    while stdout_lines.last().map(|l| l.is_empty()).unwrap_or(false) {
        stdout_lines.pop();
    }

    Ok(VpsConsoleExecResult {
        stdout: stdout_lines.join("\n"),
        exit_code,
        cwd: new_cwd,
    })
}

pub async fn run_admin_ssh_script(
    app: &AppHandle,
    creds: &VpsCredentials,
    script: &str,
) -> Result<(u32, String), String> {
    let sess = connect_ssh(app, creds).await?;
    let res = run_remote_cmd(&sess, script).await;
    let _ = sess
        .disconnect(russh::Disconnect::ByApplication, "admin script done", "en")
        .await;
    res
}


