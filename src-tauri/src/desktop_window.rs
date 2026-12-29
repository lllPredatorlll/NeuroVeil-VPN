//! Desktop frameless window management, scaling, Acrylic backdrop & popup windows.

use super::*;

#[tauri::command]
pub(crate) fn app_start_dragging(window: tauri::WebviewWindow) {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let _ = window.start_dragging();
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = window;
}

#[tauri::command]
pub(crate) fn app_minimize(window: tauri::WebviewWindow) {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let _ = window.minimize();
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = window;
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn compute_screen_scale_factor(window: &tauri::WebviewWindow) -> (f64, f64, f64) {
    // Prefer the primary monitor so dragging the window onto a secondary or portrait monitor
    // keeps a consistent scale factor and never mismatches window size vs WebView2 zoom.
    let mon = window
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| window.current_monitor().ok().flatten());
    if let Some(m) = mon {
        let sf = m.scale_factor().max(0.5);
        let sw = m.size().width as f64 / sf;
        let sh = m.size().height as f64 / sf;
        let long_side = sw.max(sh);
        let short_side = sw.min(sh);
        let ratio = (long_side / 1920.0).min(short_side / 1080.0);
        let k = (0.5 + 0.5 * ratio).clamp(0.84, 1.32);
        return (k, sw, sh);
    }
    (1.0, 1920.0, 1080.0)
}

#[cfg(target_os = "windows")]
pub(crate) static MAIN_ORIG_WNDPROC: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

#[cfg(target_os = "windows")]
unsafe extern "system" fn non_resizable_main_wndproc(
    hwnd: isize,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    #[link(name = "user32")]
    extern "system" {
        fn CallWindowProcW(
            lp_prev_wnd_func: isize,
            hwnd: isize,
            msg: u32,
            w_param: usize,
            l_param: isize,
        ) -> isize;
    }

    const WM_NCHITTEST: u32 = 0x0084;
    const WM_NCLBUTTONDBLCLK: u32 = 0x00A3;
    const WM_SYSCOMMAND: u32 = 0x0112;
    const HTCLIENT: isize = 1;
    const SC_SIZE: usize = 0xF000;
    const SC_MAXIMIZE: usize = 0xF030;

    if msg == WM_NCLBUTTONDBLCLK {
        return 0;
    }
    if msg == WM_SYSCOMMAND {
        let cmd = wparam & 0xFFF0;
        if cmd == SC_SIZE || cmd == SC_MAXIMIZE {
            return 0;
        }
    }

    let orig = MAIN_ORIG_WNDPROC.load(std::sync::atomic::Ordering::SeqCst);
    if orig == 0 {
        #[link(name = "user32")]
        extern "system" {
            fn DefWindowProcW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
        }
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let res = CallWindowProcW(orig, hwnd, msg, wparam, lparam);
    if msg == WM_NCHITTEST && (10..=18).contains(&res) {
        return HTCLIENT;
    }
    res
}

#[cfg(target_os = "windows")]
pub(crate) fn install_non_resizable_frameless_hook(window: &tauri::WebviewWindow) {
    if MAIN_ORIG_WNDPROC.load(std::sync::atomic::Ordering::SeqCst) != 0 {
        return;
    }
    if let Ok(hwnd) = window.hwnd() {
        #[link(name = "user32")]
        extern "system" {
            fn SetWindowLongPtrW(hwnd: isize, n_index: i32, dw_new_long: isize) -> isize;
        }
        const GWLP_WNDPROC: i32 = -4;
        unsafe {
            let h = hwnd.0 as isize;
            let prev = SetWindowLongPtrW(
                h,
                GWLP_WNDPROC,
                non_resizable_main_wndproc as *const () as isize,
            );
            if prev != 0 {
                MAIN_ORIG_WNDPROC.store(prev, std::sync::atomic::Ordering::SeqCst);
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
#[allow(dead_code)]
pub(crate) fn install_non_resizable_frameless_hook(_window: &tauri::WebviewWindow) {}

#[cfg(target_os = "windows")]
pub(crate) fn apply_frameless_dark_border(window: &tauri::WebviewWindow) {
    if let Ok(hwnd) = window.hwnd() {
        #[link(name = "dwmapi")]
        extern "system" {
            fn DwmSetWindowAttribute(
                hwnd: isize,
                dw_attribute: u32,
                pv_attribute: *const std::ffi::c_void,
                cb_attribute: u32,
            ) -> i32;
        }
        unsafe {
            let h = hwnd.0 as isize;
            // DWMWA_USE_IMMERSIVE_DARK_MODE = 20
            let dark_mode: i32 = 1;
            let _ = DwmSetWindowAttribute(
                h,
                20,
                &dark_mode as *const i32 as *const std::ffi::c_void,
                std::mem::size_of::<i32>() as u32,
            );
            // DWMWA_WINDOW_CORNER_PREFERENCE = 33, DWMWCP_ROUND = 2
            let round_corners: u32 = 2;
            let _ = DwmSetWindowAttribute(
                h,
                33,
                &round_corners as *const u32 as *const std::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            );
            // DWMWA_BORDER_COLOR = 34, DWMWA_COLOR_NONE = 0xFFFFFFFE
            let no_border: u32 = 0xFFFF_FFFE;
            let _ = DwmSetWindowAttribute(
                h,
                34,
                &no_border as *const u32 as *const std::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            );
        }
    }
}

#[cfg(not(target_os = "windows"))]
#[allow(dead_code)]
pub(crate) fn apply_frameless_dark_border(_window: &tauri::WebviewWindow) {}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) static MAIN_SIDEBAR_EXPANDED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) static MAIN_SIDEBAR_ANIM_GEN: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) static MAIN_WINDOW_READY: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) static MAIN_WINDOW_POS_SAVE_GEN: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) const MAIN_BASE_WIDTH_COLLAPSED: f64 = 460.0;
// Keep expanded width strictly below Tailwind's `sm:` breakpoint (640px)
// so buttons, grids and forms inside `<main>` never change layout when expanding the sidebar.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) const MAIN_BASE_WIDTH_EXPANDED: f64 = 580.0;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) const MAIN_BASE_HEIGHT: f64 = 748.0;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn compute_main_window_scale(window: &tauri::WebviewWindow, user_scale: f64) -> (f64, f64, f64) {
    let (base_k, sw, sh) = compute_screen_scale_factor(window);
    let max_k_w = (sw * 0.90) / MAIN_BASE_WIDTH_COLLAPSED;
    let max_k_h = (sh * 0.92) / MAIN_BASE_HEIGHT;
    let clamped_user = if user_scale.is_finite() {
        user_scale.clamp(0.65, 1.25)
    } else {
        1.0
    };
    let k = (base_k * clamped_user)
        .min(max_k_w)
        .min(max_k_h)
        .clamp(0.55, 1.35);
    (k, sw, sh)
}

// Packed theme backdrop state:
// bit 31 (0x8000_0000) = initialized via set_window_bg_color,
// bit 24 (0x0100_0000) = acrylic enabled,
// bits 0..23           = RGB background color.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
static MAIN_THEME_BG_PACKED: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0x0009_0D16);

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn current_theme_bg() -> (bool, tauri::window::Color) {
    let packed = MAIN_THEME_BG_PACKED.load(std::sync::atomic::Ordering::SeqCst);
    let acrylic = (packed & 0x0100_0000) != 0;
    let color = if acrylic {
        tauri::window::Color(0, 0, 0, 0)
    } else {
        tauri::window::Color(
            ((packed >> 16) & 0xFF) as u8,
            ((packed >> 8) & 0xFF) as u8,
            (packed & 0xFF) as u8,
            255,
        )
    };
    (acrylic, color)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
static POPUP_REVEAL_GEN_SEQ: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(1);

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn popup_reveal_map() -> &'static std::sync::Mutex<std::collections::HashMap<String, (u64, bool)>> {
    static MAP: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, (u64, bool)>>,
    > = std::sync::OnceLock::new();
    MAP.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn clear_popup_reveal_state(label: &str) {
    if let Ok(mut map) = popup_reveal_map().lock() {
        map.remove(label);
    }
}

#[cfg(target_os = "windows")]
unsafe fn set_window_composition_acrylic(hwnd: isize, enabled: bool, gradient_abgr: u32) {
    #[repr(C)]
    struct AccentPolicy {
        accent_state: i32,
        accent_flags: i32,
        gradient_color: u32,
        animation_id: i32,
    }
    #[repr(C)]
    struct WindowCompositionAttribData {
        attrib: i32,
        pv_data: *mut std::ffi::c_void,
        cb_data: usize,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleA(lp_module_name: *const u8) -> isize;
        fn GetProcAddress(h_module: isize, lp_proc_name: *const u8) -> isize;
    }

    const WCA_ACCENT_POLICY: i32 = 19;
    const ACCENT_DISABLED: i32 = 0;
    const ACCENT_ENABLE_ACRYLICBLURBEHIND: i32 = 4;

    let h_user32 = GetModuleHandleA(c"user32.dll".as_ptr() as *const u8);
    if h_user32 == 0 {
        return;
    }
    let proc = GetProcAddress(h_user32, c"SetWindowCompositionAttribute".as_ptr() as *const u8);
    if proc == 0 {
        return;
    }
    type SetWcaFn = unsafe extern "system" fn(isize, *mut WindowCompositionAttribData) -> i32;
    let set_wca: SetWcaFn = std::mem::transmute(proc);

    let mut policy = if enabled {
        AccentPolicy {
            accent_state: ACCENT_ENABLE_ACRYLICBLURBEHIND,
            accent_flags: 0,
            gradient_color: gradient_abgr,
            animation_id: 0,
        }
    } else {
        AccentPolicy {
            accent_state: ACCENT_DISABLED,
            accent_flags: 0,
            gradient_color: 0,
            animation_id: 0,
        }
    };
    let mut data = WindowCompositionAttribData {
        attrib: WCA_ACCENT_POLICY,
        pv_data: &mut policy as *mut AccentPolicy as *mut std::ffi::c_void,
        cb_data: std::mem::size_of::<AccentPolicy>(),
    };
    let _ = set_wca(hwnd, &mut data);
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn apply_acrylic_backdrop(window: &tauri::WebviewWindow, enabled: bool) {
    #[cfg(target_os = "windows")]
    {
        if let Ok(hwnd) = window.hwnd() {
            #[repr(C)]
            struct DwmMargins {
                cx_left_width: i32,
                cx_right_width: i32,
                cy_top_height: i32,
                cy_bottom_height: i32,
            }
            #[link(name = "dwmapi")]
            extern "system" {
                fn DwmSetWindowAttribute(
                    hwnd: isize,
                    dw_attribute: u32,
                    pv_attribute: *const std::ffi::c_void,
                    cb_attribute: u32,
                ) -> i32;
                fn DwmExtendFrameIntoClientArea(
                    hwnd: isize,
                    p_mar_inset: *const DwmMargins,
                ) -> i32;
            }
            unsafe {
                let h = hwnd.0 as isize;
                // Keep DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_NONE (1) and drive Acrylic exclusively via
                // SetWindowCompositionAttribute so Windows never destroys/recreates the backdrop on
                // focus changes (zero flicker) and CSS handles the smooth active <-> inactive cross-fade.
                let backdrop: i32 = 1;
                let _ = DwmSetWindowAttribute(
                    h,
                    38,
                    &backdrop as *const i32 as *const std::ffi::c_void,
                    std::mem::size_of::<i32>() as u32,
                );
                if enabled {
                    // Extend glass across the full client area (-1) so Tauri's default 1px top shadow
                    // margin never shows up as a thin black line at the top edge under Acrylic.
                    let full_glass = DwmMargins {
                        cx_left_width: -1,
                        cx_right_width: -1,
                        cy_top_height: -1,
                        cy_bottom_height: -1,
                    };
                    let _ = DwmExtendFrameIntoClientArea(h, &full_glass);
                    // Light pure-black DWM tint (alpha 0x0A ≈ 4%); all active/inactive shading &
                    // 180ms transition are GPU-composited cleanly in CSS without flickering.
                    set_window_composition_acrylic(h, true, 0x0A_00_00_00);
                } else {
                    set_window_composition_acrylic(h, false, 0);
                    let default_shadow = DwmMargins {
                        cx_left_width: 0,
                        cx_right_width: 0,
                        cy_top_height: 1,
                        cy_bottom_height: 0,
                    };
                    let _ = DwmExtendFrameIntoClientArea(h, &default_shadow);
                }
                // Preserve Windows 11 rounded corners
                let round_corners: u32 = 2;
                let _ = DwmSetWindowAttribute(
                    h,
                    33,
                    &round_corners as *const u32 as *const std::ffi::c_void,
                    std::mem::size_of::<u32>() as u32,
                );
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (window, enabled);
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn apply_scaled_main_window_size(window: &tauri::WebviewWindow, user_scale: f64) {
    let _ = window.set_maximizable(false);
    let (acrylic, bg_color) = current_theme_bg();
    let _ = window.set_background_color(Some(bg_color));
    let (k, sw, _sh) = compute_main_window_scale(window, user_scale);
    let expanded = MAIN_SIDEBAR_EXPANDED.load(std::sync::atomic::Ordering::SeqCst);
    let base_w = if expanded {
        MAIN_BASE_WIDTH_EXPANDED
    } else {
        MAIN_BASE_WIDTH_COLLAPSED
    };
    let target_w = (base_w * k).min(sw * 0.98).round();
    let target_h = (MAIN_BASE_HEIGHT * k).round();
    let fixed_size = tauri::Size::Logical(tauri::LogicalSize {
        width: target_w,
        height: target_h,
    });
    let _ = window.set_min_size(None::<tauri::Size>);
    let _ = window.set_max_size(None::<tauri::Size>);
    let _ = window.set_size(fixed_size);
    let _ = window.set_min_size(Some(fixed_size));
    let _ = window.set_max_size(Some(fixed_size));
    let _ = window.set_zoom(k);
    install_non_resizable_frameless_hook(window);
    apply_frameless_dark_border(window);
    apply_acrylic_backdrop(window, acrylic);
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn capture_main_window_position(window: &tauri::WebviewWindow, rt: &mut RuntimeState) {
    if !window.is_visible().unwrap_or(false) || window.is_minimized().unwrap_or(false) {
        return;
    }
    if let Ok(pos) = window.outer_position() {
        // Ignore Windows minimized sentinel coordinates (-32000, -32000)
        if pos.x > -30000 && pos.y > -30000 {
            rt.persistent.window_x = Some(pos.x);
            rt.persistent.window_y = Some(pos.y);
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn restore_main_window_state(
    window: &tauri::WebviewWindow,
    saved_window_scale: f64,
    saved_sidebar_expanded: bool,
    saved_x: Option<i32>,
    saved_y: Option<i32>,
) {
    MAIN_SIDEBAR_EXPANDED.store(saved_sidebar_expanded, std::sync::atomic::Ordering::SeqCst);

    if let (Some(sx), Some(sy)) = (saved_x, saved_y) {
        if sx > -30000 && sy > -30000 {
            let matched_monitor = window.available_monitors().ok().and_then(|monitors| {
                monitors.into_iter().find(|mon| {
                    let mp = mon.position();
                    let ms = mon.size();
                    let mon_left = mp.x;
                    let mon_top = mp.y;
                    let mon_right = mp.x + ms.width as i32;
                    let mon_bottom = mp.y + ms.height as i32;
                    // At least part of the window header must fall inside a connected monitor
                    sx >= mon_left - 400
                        && sx <= mon_right - 80
                        && sy >= mon_top - 40
                        && sy <= mon_bottom - 60
                })
            });

            if let Some(mon) = matched_monitor {
                // Move to target monitor first so DPI/scale computation uses the right display
                let _ = window.set_position(tauri::Position::Physical(tauri::PhysicalPosition {
                    x: sx,
                    y: sy,
                }));
                apply_scaled_main_window_size(window, saved_window_scale);

                // Clamp final position cleanly within monitor bounds so window never clips off-screen
                let mp = mon.position();
                let ms = mon.size();
                let mon_left = mp.x;
                let mon_top = mp.y;
                let mon_right = mp.x + ms.width as i32;
                let mon_bottom = mp.y + ms.height as i32;
                let (ow, oh) = window
                    .outer_size()
                    .map(|s| (s.width as i32, s.height as i32))
                    .unwrap_or((460, 748));
                let clamped_x = sx.clamp(mon_left, (mon_right - ow).max(mon_left));
                let clamped_y = sy.clamp(mon_top, (mon_bottom - oh).max(mon_top));
                if clamped_x != sx || clamped_y != sy {
                    let _ = window.set_position(tauri::Position::Physical(
                        tauri::PhysicalPosition {
                            x: clamped_x,
                            y: clamped_y,
                        },
                    ));
                }
                return;
            }
        }
    }

    apply_scaled_main_window_size(window, saved_window_scale);
    let _ = window.center();
}

#[tauri::command]
pub(crate) fn set_window_bg_color(
    app: tauri::AppHandle,
    r: u8,
    g: u8,
    b: u8,
    acrylic: Option<bool>,
) -> Result<(), String> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let use_acrylic = acrylic.unwrap_or(false);
        let rgb = ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
        let sig = 0x8000_0000u32 | (if use_acrylic { 0x0100_0000u32 } else { 0 }) | rgb;
        if MAIN_THEME_BG_PACKED.swap(sig, std::sync::atomic::Ordering::SeqCst) == sig {
            return Ok(());
        }
        let bg = if use_acrylic {
            tauri::window::Color(0, 0, 0, 0)
        } else {
            tauri::window::Color(r, g, b, 255)
        };
        for (_, window) in app.webview_windows() {
            apply_acrylic_backdrop(&window, use_acrylic);
            let _ = window.set_background_color(Some(bg));
        }
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (app, r, g, b, acrylic);
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn show_popup_window_ready(window: tauri::WebviewWindow) {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let label = window.label();
        if label == "main" {
            return;
        }
        let should_reveal = popup_reveal_map()
            .lock()
            .ok()
            .and_then(|mut map| {
                let entry = map.get_mut(label)?;
                if entry.1 {
                    Some(false)
                } else {
                    entry.1 = true;
                    Some(true)
                }
            })
            .unwrap_or(false);
        if !should_reveal {
            return;
        }
        if !window.is_visible().unwrap_or(false) {
            let _ = window.show();
            apply_frameless_dark_border(&window);
        }
        let _ = window.set_focus();
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = window;
}

#[tauri::command]
pub(crate) async fn set_sidebar_expanded(
    app: tauri::AppHandle,
    expanded: bool,
    state: State<'_, SharedState>,
) -> Result<bool, String> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        MAIN_SIDEBAR_EXPANDED.store(expanded, std::sync::atomic::Ordering::SeqCst);
        let my_gen = MAIN_SIDEBAR_ANIM_GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        let user_scale = if let Ok(mut rt) = state.lock() {
            rt.persistent.sidebar_expanded = expanded;
            save_persistent_state(&rt.persistent);
            rt.persistent.window_scale
        } else {
            1.0
        };

        let Some(window) = app.get_webview_window("main") else {
            return Ok(expanded);
        };

        let (k, sw, _sh) = compute_main_window_scale(&window, user_scale);
        let _ = window.set_zoom(k);
        let target_base_w = if expanded {
            MAIN_BASE_WIDTH_EXPANDED
        } else {
            MAIN_BASE_WIDTH_COLLAPSED
        };
        let target_w_logical = (target_base_w * k).min(sw * 0.98).round();
        let target_h_logical = (MAIN_BASE_HEIGHT * k).round();

        let sf = window.scale_factor().unwrap_or(1.0);
        let start_inner = window
            .inner_size()
            .unwrap_or(tauri::PhysicalSize {
                width: (MAIN_BASE_WIDTH_COLLAPSED * k * sf).round() as u32,
                height: (target_h_logical * sf).round() as u32,
            });
        let start_w_logical = start_inner.width as f64 / sf;

        // Expand RIGHT keeping left edge fixed (avoids DWM left-edge texture shift & white tear).
        // Shift left once before expanding only if the expanded window would go off the right edge.
        if expanded {
            if let (Ok(pos), Ok(outer), Ok(Some(mon))) = (
                window.outer_position(),
                window.outer_size(),
                window.current_monitor(),
            ) {
                let inset_w = (outer.width as i32 - start_inner.width as i32).max(0);
                let target_outer_w = (target_w_logical * sf).round() as i32 + inset_w;
                let mon_right = mon.position().x + mon.size().width as i32;
                let mon_left = mon.position().x;
                if pos.x + target_outer_w > mon_right {
                    let clamped_x = (mon_right - target_outer_w).max(mon_left);
                    let _ = window.set_position(tauri::Position::Physical(
                        tauri::PhysicalPosition {
                            x: clamped_x,
                            y: pos.y,
                        },
                    ));
                }
            }
        }

        let _ = window.set_min_size(None::<tauri::Size>);
        let _ = window.set_max_size(None::<tauri::Size>);

        let duration = std::time::Duration::from_millis(280);
        let start_time = std::time::Instant::now();
        let frame_step = std::time::Duration::from_millis(14);
        let mut last_w = start_w_logical.round() as i32;

        while (start_w_logical - target_w_logical).abs() > 0.5 {
            if MAIN_SIDEBAR_ANIM_GEN.load(std::sync::atomic::Ordering::SeqCst) != my_gen {
                return Ok(MAIN_SIDEBAR_EXPANDED.load(std::sync::atomic::Ordering::SeqCst));
            }
            let raw_t = (start_time.elapsed().as_secs_f64() / duration.as_secs_f64()).clamp(0.0, 1.0);
            // Smooth cubic ease-out
            let eased = 1.0 - (1.0 - raw_t).powi(3);
            let cur_w = (start_w_logical + (target_w_logical - start_w_logical) * eased).round();
            if cur_w as i32 != last_w {
                last_w = cur_w as i32;
                let _ = window.set_size(tauri::Size::Logical(tauri::LogicalSize {
                    width: cur_w,
                    height: target_h_logical,
                }));
            }
            if raw_t >= 1.0 {
                break;
            }
            tokio::time::sleep(frame_step).await;
        }

        if MAIN_SIDEBAR_ANIM_GEN.load(std::sync::atomic::Ordering::SeqCst) != my_gen {
            return Ok(MAIN_SIDEBAR_EXPANDED.load(std::sync::atomic::Ordering::SeqCst));
        }

        let final_size = tauri::Size::Logical(tauri::LogicalSize {
            width: target_w_logical,
            height: target_h_logical,
        });
        let _ = window.set_size(final_size);
        let _ = window.set_min_size(Some(final_size));
        let _ = window.set_max_size(Some(final_size));
        let _ = window.set_zoom(k);
        if let Ok(mut rt) = state.lock() {
            capture_main_window_position(&window, &mut rt);
            rt.persistent.sidebar_expanded = expanded;
            save_persistent_state(&rt.persistent);
        }
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = app;
        let _ = state;
    }
    Ok(expanded)
}

#[tauri::command]
pub(crate) fn set_window_scale(
    app: tauri::AppHandle,
    scale: f64,
    state: State<'_, SharedState>,
) -> Result<f64, String> {
    let clamped = if scale.is_finite() {
        (scale.clamp(0.65, 1.25) * 100.0).round() / 100.0
    } else {
        1.0
    };
    {
        let mut rt = state.lock().map_err(|_| "Lock error".to_string())?;
        rt.persistent.window_scale = clamped;
        save_persistent_state(&rt.persistent);
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        if let Some(window) = app.get_webview_window("main") {
            apply_scaled_main_window_size(&window, clamped);
        }
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = app;
    Ok(clamped)
}

#[tauri::command]
pub(crate) fn app_toggle_maximize(window: tauri::WebviewWindow, _state: State<'_, SharedState>) {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        if window.label() == "main" {
            return;
        }
        if let Ok(is_max) = window.is_maximized() {
            if is_max {
                let _ = window.unmaximize();
            } else {
                let _ = window.maximize();
            }
        }
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = window;
}

#[tauri::command]
pub(crate) fn app_close(window: tauri::WebviewWindow, app: tauri::AppHandle, state: State<'_, SharedState>) {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (window, app, state);
        return;
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        if window.label() != "main" {
            if window.label() == "popup_qr" {
                if let Ok(mut rt) = state.lock() {
                    if rt.pending_qr_gen == rt.pending_qr_window_gen {
                        rt.pending_qr_profile = None;
                    }
                }
            }
            clear_popup_reveal_state(window.label());
            let _ = window.close();
            return;
        }
        let should_hide = {
            if let Ok(mut rt) = state.lock() {
                if let Some(main_win) = app.get_webview_window("main") {
                    capture_main_window_position(&main_win, &mut rt);
                }
                save_persistent_state(&rt.persistent);
                rt.persistent.close_to_tray
            } else {
                true
            }
        };
        if should_hide {
            let _ = window.hide();
        } else {
            let mut rt = state.lock().unwrap_or_else(|e| e.into_inner());
            stop_singbox_internal(&mut rt);
            drop(rt);
            app.exit(0);
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn simple_url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                out.push_str(&format!("%{:02X}", b));
            }
        }
    }
    out
}

#[tauri::command]
pub(crate) fn emit_window_event(
    app: tauri::AppHandle,
    event: String,
    payload: Option<serde_json::Value>,
) {
    use tauri::Emitter;
    const ALLOWED_EVENTS: &[&str] = &[
        "ui-prefs-updated",
        "process-picked",
        "confirm-clean-vps",
    ];
    if ALLOWED_EVENTS.contains(&event.as_str()) {
        let _ = app.emit(&event, payload.unwrap_or(serde_json::Value::Null));
    }
}

#[tauri::command]
pub(crate) async fn open_popup_window(
    app: tauri::AppHandle,
    mode: String,
    profile_id: Option<String>,
    submode: Option<String>,
    state: State<'_, SharedState>,
) -> Result<(), String> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (app, mode, profile_id, submode, state);
        return Ok(());
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        use tauri::Emitter;
        let user_scale = state
            .lock()
            .map(|rt| rt.persistent.window_scale)
            .unwrap_or(1.0)
            .clamp(0.65, 1.25);
        let (title, width, height, min_w, min_h) = match mode.as_str() {
            "file" => ("NeuroVeil VPN — Добавить из файла", 480.0, 390.0, 400.0, 320.0),
            "key" => ("NeuroVeil VPN — Вставить ключ", 500.0, 430.0, 400.0, 340.0),
            "vps" => ("NeuroVeil VPN — Добавить VPS (Автодеплой по SSH)", 740.0, 660.0, 520.0, 460.0),
            "vps_admin" => ("NeuroVeil VPN — Авторизация на VPS", 470.0, 560.0, 420.0, 440.0),
            "logs" => ("NeuroVeil VPN — Журнал ядра sing-box", 720.0, 520.0, 460.0, 340.0),
            "qr" => ("NeuroVeil VPN — QR-код и подключение смартфона", 540.0, 640.0, 420.0, 480.0),
            "edit" => ("NeuroVeil VPN — Редактирование конфигурации", 660.0, 650.0, 460.0, 440.0),
            "routing_rules" => (
                "NeuroVeil VPN — Расширенная настройка маршрутизации",
                980.0,
                700.0,
                760.0,
                520.0,
            ),
            "processes" => ("NeuroVeil VPN — Выбор из запущенных процессов", 640.0, 540.0, 460.0, 380.0),
            "save_preset" => ("NeuroVeil VPN — Новая предустановка маршрутов", 480.0, 430.0, 380.0, 340.0),
            "confirm_clean" => ("NeuroVeil VPN — Подтвердите очистку сервера", 440.0, 235.0, 360.0, 200.0),
            "speedtest" => ("NeuroVeil VPN — Тест соединения, скорость и аналитика", 760.0, 670.0, 560.0, 500.0),
            "premium_buy" => ("NeuroVeil VPN — Оформление подписки Premium", 520.0, 620.0, 440.0, 480.0),
            other => return Err(format!("Неизвестный режим окна: {}", other)),
        };

        let label = format!("popup_{}", mode);
        let qr_gen_for_open = if mode == "qr" {
            state
                .lock()
                .map(|mut rt| {
                    rt.pending_qr_window_gen = rt.pending_qr_gen;
                    rt.pending_qr_gen
                })
                .unwrap_or(0)
        } else {
            0
        };
        if let Some(existing) = app.get_webview_window(&label) {
            let _ = app.emit_to(
                &label,
                "popup-params",
                serde_json::json!({
                    "mode": mode,
                    "profileId": profile_id,
                    "submode": submode,
                }),
            );
            let already_revealed = popup_reveal_map()
                .lock()
                .ok()
                .and_then(|m| m.get(&label).map(|e| e.1))
                .unwrap_or(true);
            if already_revealed {
                if let Ok(true) = existing.is_minimized() {
                    let _ = existing.unminimize();
                }
                if !existing.is_visible().unwrap_or(false) && mode != "vps_admin" {
                    let _ = existing.show();
                }
                if existing.is_visible().unwrap_or(false) {
                    let _ = existing.set_focus();
                }
            }
            return Ok(());
        }

        let mut query = format!("index.html?popup={}", simple_url_encode(&mode));
        if let Some(ref pid) = profile_id {
            if !pid.trim().is_empty() {
                query.push_str(&format!("&profileId={}", simple_url_encode(pid)));
            }
        }
        if let Some(ref sub) = submode {
            if !sub.trim().is_empty() {
                query.push_str(&format!("&submode={}", simple_url_encode(sub)));
            }
        }

        // Compute final scaled popup dimensions BEFORE creating the window so it never flashes
        // at unscaled size or jumps position on screen.
        let (k, sw, sh) = app
            .get_webview_window("main")
            .map(|m| compute_screen_scale_factor(&m))
            .unwrap_or((1.0, 1920.0, 1080.0));
        let max_k_w = (sw * 0.92) / width;
        let max_k_h = (sh * 0.86) / height;
        let popup_k = (k * user_scale).min(max_k_w).min(max_k_h).clamp(0.58, 1.35);
        let scaled_w = (width * popup_k).round();
        let scaled_h = (height * popup_k).round();
        let scaled_min_w = (min_w * popup_k).round();
        let scaled_min_h = (min_h * popup_k).round();

        let my_gen = POPUP_REVEAL_GEN_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if let Ok(mut map) = popup_reveal_map().lock() {
            map.insert(label.clone(), (my_gen, false));
        }

        let keep_on_top = !matches!(mode.as_str(), "vps" | "vps_admin" | "routing_rules");
        let url = tauri::WebviewUrl::App(query.into());
        let win = match tauri::WebviewWindowBuilder::new(&app, &label, url)
            .title(title)
            .inner_size(scaled_w, scaled_h)
            .min_inner_size(scaled_min_w, scaled_min_h)
            .resizable(true)
            .decorations(false)
            .transparent(true)
            .visible(false)
            .always_on_top(keep_on_top)
            .center()
            .focused(false)
            .build()
        {
            Ok(w) => w,
            Err(e) => {
                clear_popup_reveal_state(&label);
                if mode == "qr" {
                    if let Ok(mut rt) = state.lock() {
                        if rt.pending_qr_gen == qr_gen_for_open {
                            rt.pending_qr_profile = None;
                        }
                    }
                }
                return Err(format!("Не удалось открыть окно: {}", e));
            }
        };

        let (use_acrylic, bg) = current_theme_bg();
        apply_acrylic_backdrop(&win, use_acrylic);
        let _ = win.set_background_color(Some(bg));
        let _ = win.set_zoom(popup_k);
        apply_frameless_dark_border(&win);

        // React calls `show_popup_window_ready` right after the lazy popup mounts & paints.
        // Keep a generation-checked 450ms safety fallback so a slow WebView2 boot never leaves
        // the window hidden, while never interfering with `set_vps_admin_window_mode` or reopens.
        let app_fallback = app.clone();
        let label_fallback = label.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(450)).await;
            let should_reveal = popup_reveal_map()
                .lock()
                .ok()
                .map(|mut m| match m.get_mut(&label_fallback) {
                    Some(entry) if entry.0 == my_gen && !entry.1 => {
                        entry.1 = true;
                        true
                    }
                    _ => false,
                })
                .unwrap_or(false);
            if !should_reveal {
                return;
            }
            if let Some(w) = app_fallback.get_webview_window(&label_fallback) {
                if !w.is_visible().unwrap_or(true) {
                    let _ = w.show();
                    apply_frameless_dark_border(&w);
                    let _ = w.set_focus();
                }
            }
        });
        Ok(())
    }
}

#[tauri::command]
pub(crate) async fn set_vps_admin_window_mode(
    app: tauri::AppHandle,
    authenticated: bool,
    visible: Option<bool>,
    state: State<'_, SharedState>,
) -> Result<(), String> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (app, authenticated, visible, state);
        return Ok(());
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let Some(win) = app.get_webview_window("popup_vps_admin") else {
            return Ok(());
        };
        // Mark `popup_vps_admin` as managed so the 450ms initial-open fallback never reveals it mid-transition.
        if let Ok(mut map) = popup_reveal_map().lock() {
            if let Some(entry) = map.get_mut("popup_vps_admin") {
                entry.1 = true;
            }
        }

        if visible == Some(true) {
            let _ = win.show();
            apply_frameless_dark_border(&win);
            let _ = win.set_focus();
            return Ok(());
        }

        let user_scale = state
            .lock()
            .map(|rt| rt.persistent.window_scale)
            .unwrap_or(1.0)
            .clamp(0.65, 1.25);

        let (title, width, height, min_w, min_h) = if authenticated {
            ("NeuroVeil VPN — Управление VPS", 820.0, 680.0, 560.0, 480.0)
        } else {
            ("NeuroVeil VPN — Авторизация на VPS", 470.0, 560.0, 420.0, 440.0)
        };

        let _ = win.hide();
        if let Ok(true) = win.is_maximized() {
            let _ = win.unmaximize();
        }
        let _ = win.set_title(title);

        let (k, sw, sh) = compute_screen_scale_factor(&win);
        let max_k_w = (sw * 0.92) / width;
        let max_k_h = (sh * 0.86) / height;
        let popup_k = (k * user_scale).min(max_k_w).min(max_k_h).clamp(0.58, 1.35);

        let _ = win.set_min_size(Some(tauri::Size::Logical(tauri::LogicalSize {
            width: (min_w * popup_k).round(),
            height: (min_h * popup_k).round(),
        })));
        let _ = win.set_size(tauri::Size::Logical(tauri::LogicalSize {
            width: (width * popup_k).round(),
            height: (height * popup_k).round(),
        }));
        let _ = win.set_zoom(popup_k);
        let _ = win.center();

        if visible.is_none() {
            let _ = win.show();
            apply_frameless_dark_border(&win);
            let _ = win.set_focus();
        }
        Ok(())
    }
}

