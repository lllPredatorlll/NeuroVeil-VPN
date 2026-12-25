#![cfg(target_os = "android")]

use jni::objects::{JClass, JString};
use jni::sys::jstring;
use jni::JNIEnv;
use serde::Deserialize;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, OnceLock};
use veil_proto::obscure::{
    start_obscure_client_tunnel, ObscureConfig, ObscureMode, ObscureTunnelHandle,
};
use veil_proto::veil::{start_veil_client_tunnel, VeilConfig, VeilTunnelHandle};

enum ActiveAndroidVeil {
    Veil(VeilTunnelHandle),
    Obscure(ObscureTunnelHandle),
}

struct AndroidVeilState {
    active: Option<ActiveAndroidVeil>,
    logs: Arc<Mutex<VecDeque<String>>>,
}

static VEIL_RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
static VEIL_RT_INIT_LOCK: Mutex<()> = Mutex::new(());
static VEIL_STATE: OnceLock<Mutex<AndroidVeilState>> = OnceLock::new();

fn veil_runtime() -> Result<&'static tokio::runtime::Runtime, String> {
    if let Some(rt) = VEIL_RT.get() {
        return Ok(rt);
    }
    let _init_guard = VEIL_RT_INIT_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(rt) = VEIL_RT.get() {
        return Ok(rt);
    }
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .thread_name("nv-veil-android")
        .build()
        .map_err(|e| format!("Tokio runtime init failed: {}", e))?;
    let _ = VEIL_RT.set(rt);
    VEIL_RT
        .get()
        .ok_or_else(|| "Tokio runtime unavailable".to_string())
}

fn veil_state() -> &'static Mutex<AndroidVeilState> {
    VEIL_STATE.get_or_init(|| {
        Mutex::new(AndroidVeilState {
            active: None,
            logs: Arc::new(Mutex::new(VecDeque::with_capacity(256))),
        })
    })
}

#[derive(Debug, Deserialize)]
struct AndroidVeilStartPayload {
    #[serde(default)]
    protocol: String,
    #[serde(default)]
    server: String,
    #[serde(default)]
    port: u16,
    #[serde(default)]
    sni: String,
    #[serde(default)]
    secret: String,
    #[serde(default)]
    cert_sha256: Option<String>,
    #[serde(default = "default_true")]
    padding: bool,
    #[serde(default)]
    quic_obfs: bool,
    #[serde(default = "default_true")]
    tls_fragment: bool,
    #[serde(default = "default_true")]
    auto_fallback: bool,
    #[serde(default)]
    obscure_mode: Option<String>,
    #[serde(default)]
    relay_url: Option<String>,
    #[serde(default)]
    chunk_kb: Option<usize>,
    #[serde(default)]
    pool_size: Option<usize>,
}

fn default_true() -> bool {
    true
}

fn stop_active_locked(st: &mut AndroidVeilState) {
    if let Some(prev) = st.active.take() {
        match prev {
            ActiveAndroidVeil::Veil(h) => h.stop(),
            ActiveAndroidVeil::Obscure(h) => h.stop(),
        }
    }
}

fn start_veil_impl(config_json: &str) -> Result<u16, String> {
    let payload: AndroidVeilStartPayload =
        serde_json::from_str(config_json).map_err(|e| format!("Invalid Veil JSON: {}", e))?;
    let rt = veil_runtime()?;

    let mut st = veil_state()
        .lock()
        .map_err(|_| "Veil state lock poisoned".to_string())?;
    stop_active_locked(&mut st);
    if let Ok(mut logs) = st.logs.lock() {
        logs.clear();
    }

    let proto = payload.protocol.trim().to_ascii_lowercase();
    let sni = if payload.sni.trim().is_empty() {
        "www.cloudflare.com".to_string()
    } else {
        payload.sni.trim().to_string()
    };
    let cert_sha256 = payload
        .cert_sha256
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let logs = st.logs.clone();

    let _guard = rt.enter();
    match proto.as_str() {
        "obscure" | "obscure_h2" | "obscure_split" => {
            let mode = ObscureMode::from_str_opt(payload.obscure_mode.as_deref());
            let relay_url = payload
                .relay_url
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let cfg = ObscureConfig {
                server_host: payload.server.trim().to_string(),
                server_port: if payload.port > 0 { payload.port } else { 2087 },
                sni,
                secret: payload.secret.trim().to_string(),
                cert_sha256,
                mode,
                relay_url,
                padding: payload.padding,
                tls_fragment: payload.tls_fragment,
                pool_size: payload.pool_size.unwrap_or(3).clamp(1, 8),
                split_chunk_kb: payload.chunk_kb.unwrap_or(10).clamp(4, 15),
            };
            let handle = start_obscure_client_tunnel(cfg, logs)?;
            let port = handle.local_socks_port;
            st.active = Some(ActiveAndroidVeil::Obscure(handle));
            Ok(port)
        }
        "veil" | "veil_quic" | "" => {
            let cfg = VeilConfig {
                server_host: payload.server.trim().to_string(),
                server_port: if payload.port > 0 { payload.port } else { 2083 },
                sni,
                secret: payload.secret.trim().to_string(),
                cert_sha256,
                padding: payload.padding,
                quic_obfs: payload.quic_obfs,
                tls_fragment: payload.tls_fragment,
                auto_fallback: payload.auto_fallback,
                quic_timeout_ms: 1800,
                fallback_recovery_secs: 45,
            };
            let handle = start_veil_client_tunnel(cfg, logs)?;
            let port = handle.local_socks_port;
            st.active = Some(ActiveAndroidVeil::Veil(handle));
            Ok(port)
        }
        other => Err(format!("Unsupported Veil/Obscure protocol: '{}'", other)),
    }
}

fn return_jstring(env: &mut JNIEnv, value: &str) -> jstring {
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
    env.new_string(value)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_com_neuroveil_vpn2_VeilNativeBridge_nativeStartVeil(
    mut env: JNIEnv,
    _class: JClass,
    config_json: JString,
) -> jstring {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let json_str: String = match env.get_string(&config_json) {
            Ok(s) => s.into(),
            Err(e) => {
                let err_json = serde_json::json!({
                    "ok": false,
                    "error": format!("JNI string read error: {}", e)
                })
                .to_string();
                return return_jstring(&mut env, &err_json);
            }
        };

        let resp = match start_veil_impl(&json_str) {
            Ok(port) => serde_json::json!({
                "ok": true,
                "localPort": port
            })
            .to_string(),
            Err(e) => serde_json::json!({
                "ok": false,
                "error": e
            })
            .to_string(),
        };
        return_jstring(&mut env, &resp)
    }));

    match result {
        Ok(s) => s,
        Err(_) => return_jstring(
            &mut env,
            r#"{"ok":false,"error":"Internal panic in nativeStartVeil"}"#,
        ),
    }
}

#[no_mangle]
pub extern "system" fn Java_com_neuroveil_vpn2_VeilNativeBridge_nativeStopVeil(
    _env: JNIEnv,
    _class: JClass,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let Ok(mut st) = veil_state().lock() {
            stop_active_locked(&mut st);
        }
    }));
}

#[no_mangle]
pub extern "system" fn Java_com_neuroveil_vpn2_VeilNativeBridge_nativeDrainLogs(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let drained: Vec<String> = if let Ok(st) = veil_state().lock() {
            if let Ok(mut q) = st.logs.lock() {
                q.drain(..).collect()
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };
        let json = serde_json::to_string(&drained).unwrap_or_else(|_| "[]".to_string());
        return_jstring(&mut env, &json)
    }));
    match result {
        Ok(s) => s,
        Err(_) => return_jstring(&mut env, "[]"),
    }
}

#[no_mangle]
pub extern "system" fn Java_com_neuroveil_vpn2_VeilNativeBridge_nativeGetTransportInfo(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let info = if let Ok(st) = veil_state().lock() {
            let snap = match st.active.as_ref() {
                Some(ActiveAndroidVeil::Veil(h)) => Some(h.snapshot()),
                Some(ActiveAndroidVeil::Obscure(h)) => Some(h.snapshot()),
                None => None,
            };
            match snap {
                Some(s) => match s.rtt_ms {
                    Some(ms) => format!("{} · {} ms", s.active_transport, ms),
                    None => s.active_transport,
                },
                None => String::new(),
            }
        } else {
            String::new()
        };
        return_jstring(&mut env, &info)
    }));
    match result {
        Ok(s) => s,
        Err(_) => return_jstring(&mut env, ""),
    }
}
