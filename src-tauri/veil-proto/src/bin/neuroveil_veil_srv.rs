use std::net::SocketAddr;
use veil_proto::veil_core::generate_veil_secret;
use veil_proto::veil_server::{start_veil_server, VeilServerConfig, VeilServerMode};

fn parse_arg(args: &[String], flag: &str) -> Option<String> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].clone())
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();

    if has_flag(&args, "--gen-secret") {
        match generate_veil_secret() {
            Ok(s) => {
                println!("{}", s);
                return;
            }
            Err(e) => {
                eprintln!("Error generating secret: {}", e);
                std::process::exit(1);
            }
        }
    }

    if has_flag(&args, "-h") || has_flag(&args, "--help") {
        println!(
            "NeuroVeil Veil & Obscure Server v1.0\n\
             Usage:\n\
               neuroveil-veil-srv --listen 0.0.0.0:443 --secret <BASE64URL> [OPTIONS]\n\n\
             Options:\n\
               --listen <IP:PORT>      Bind address for TCP + UDP (default: 0.0.0.0:443)\n\
               --secret <SECRET>       32-byte base64url master secret (or env VEIL_SECRET)\n\
               --mode <dual|veil|obscure>  Protocol mode (default: dual)\n\
               --sni <HOSTNAME>        Certificate CN / SNI (default: edge.neuroveil.local)\n\
               --cert <PATH>           TLS certificate PEM file (optional; auto self-signed if omitted)\n\
               --key <PATH>            TLS private key PEM file (optional)\n\
               --no-quic               Disable UDP QUIC listener (TCP Stealth/Obscure only)\n\
               --block-ru              Block .ru / .su / .рф destinations server-side\n\
               --allow-private         Allow connecting to private/loopback target IPs (disabled by default)\n\
               --no-padding            Disable Anti-TLS-in-TLS Smart Padding\n\
               --gen-secret            Generate a new 32-byte base64url master secret and exit\n"
        );
        return;
    }

    let listen_str = parse_arg(&args, "--listen")
        .or_else(|| std::env::var("VEIL_LISTEN").ok())
        .unwrap_or_else(|| "0.0.0.0:443".to_string());
    let listen_addr: SocketAddr = match listen_str.parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("Invalid --listen '{}': {}", listen_str, e);
            std::process::exit(1);
        }
    };

    let secret = parse_arg(&args, "--secret")
        .or_else(|| std::env::var("VEIL_SECRET").ok())
        .unwrap_or_default();
    if secret.trim().is_empty() {
        eprintln!("Missing required --secret (or VEIL_SECRET env var). Run with --gen-secret to generate one.");
        std::process::exit(1);
    }

    let mode_str = parse_arg(&args, "--mode")
        .or_else(|| std::env::var("VEIL_MODE").ok())
        .unwrap_or_else(|| "dual".to_string());
    let mode = VeilServerMode::from_str_opt(&mode_str);

    let sni = parse_arg(&args, "--sni")
        .or_else(|| std::env::var("VEIL_SNI").ok())
        .unwrap_or_else(|| "edge.neuroveil.local".to_string());
    let cert_pem_path = parse_arg(&args, "--cert").or_else(|| std::env::var("VEIL_CERT").ok());
    let key_pem_path = parse_arg(&args, "--key").or_else(|| std::env::var("VEIL_KEY").ok());
    let enable_udp_quic = !has_flag(&args, "--no-quic") && mode != VeilServerMode::ObscureOnly;
    let block_ru = has_flag(&args, "--block-ru")
        || std::env::var("VEIL_BLOCK_RU")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
    let allow_private_targets = has_flag(&args, "--allow-private");
    let padding = !has_flag(&args, "--no-padding");

    let cfg = VeilServerConfig {
        listen_addr,
        secret,
        sni: sni.clone(),
        cert_pem_path,
        key_pem_path,
        mode,
        enable_udp_quic,
        block_ru,
        padding,
        allow_private_targets,
    };

    match start_veil_server(cfg).await {
        Ok(running) => {
            println!(
                "[neuroveil-veil-srv] Listening TCP={} UDP={:?} mode={:?} sni={} block_ru={} padding={}",
                running.tcp_addr, running.udp_addr, mode, sni, block_ru, padding
            );
            println!("[neuroveil-veil-srv] CERT_SHA256={}", running.cert_sha256);
            wait_for_shutdown_signal().await;
            println!("[neuroveil-veil-srv] Shutting down...");
            running.stop();
            tokio::time::sleep(std::time::Duration::from_millis(350)).await;
        }
        Err(e) => {
            eprintln!("[neuroveil-veil-srv] Startup failed: {}", e);
            std::process::exit(1);
        }
    }
}

async fn wait_for_shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        if let Ok(mut sigterm) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = sigterm.recv() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}
