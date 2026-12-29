use hyprlithic_ipc::{Severity, TelemetrySnapshot, send_command};
use hyprlithic_sys::SysMonitor;
use hyprlithic_sys::reclaim::{ReclaimMode, run_reclaim};
use std::env;
use std::ffi::{CStr, CString};
use std::fs;
use std::os::raw::{c_char, c_int};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[repr(C)]
pub struct HyprlithicRenderer {
    _private: [u8; 0],
}

#[repr(C)]
pub struct HyprlithicLayerWindow {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct HyprlithicGlassParams {
    pub radii: [f32; 4],
    pub wash: [f32; 4],
    pub opacity: f32,
    pub width: f32,
    pub height: f32,
    pub rim_width: f32,
    pub pull: f32,
    pub split: f32,
    pub haze: f32,
    pub vividness: f32,
    pub sheen: f32,
    pub flares: [f32; 2],
    pub hangs: [f32; 2],
    pub edge: f32,
}

#[repr(C)]
pub struct HyprlithicLayerConfig {
    pub name_space: *const c_char,
    pub shader_dir: *const c_char,
    pub width: u32,
    pub height: u32,
    pub anchor: u32,
    pub layer: u32,
    pub exclusive_zone: i32,
    pub margin_top: i32,
    pub margin_right: i32,
    pub margin_bottom: i32,
    pub margin_left: i32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct HyprlithicInputEvent {
    pub r#type: i32,
    pub x: f64,
    pub y: f64,
    pub button: u32,
    pub pressed: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct HyprlithicRect {
    pub x: c_int,
    pub y: c_int,
    pub w: c_int,
    pub h: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct HyprlithicThemeColors {
    pub primary: [f32; 3],
    pub secondary: [f32; 3],
    pub tertiary: [f32; 3],
    pub error: [f32; 3],
    pub surface_low: [f32; 3],
    pub surface_container: [f32; 3],
    pub on_surface: [f32; 3],
    pub on_surface_variant: [f32; 3],
    pub base_wash: [f32; 3],
    pub glass_rim_width: f32,
    pub glass_pull: f32,
    pub glass_split: f32,
    pub glass_haze: f32,
    pub glass_vividness: f32,
    pub glass_sheen: f32,
    pub glass_tint_strength: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct HyprlithicTelemetryView {
    pub cpu_ratio: f32,
    pub cpu_temp_c: f32,
    pub ram_ratio: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub swap_ratio: f32,
    pub swap_used_gb: f32,
    pub swap_total_gb: f32,
    pub disk_ratio: f32,
    pub disk_used_gb: f32,
    pub disk_total_gb: f32,
    pub igpu_available: c_int,
    pub igpu_ratio: f32,
    pub igpu_temp_c: f32,
    pub dgpu_available: c_int,
    pub dgpu_suspended: c_int,
    pub dgpu_ratio: f32,
    pub dgpu_sublabel: [c_char; 64],
    pub bat_available: c_int,
    pub bat_ratio: f32,
    pub bat_severity: c_int,
    pub bat_sublabel: [c_char; 64],
    pub net_ratio: f32,
    pub net_total: [c_char; 32],
    pub net_compact: [c_char; 24],
    pub net_sublabel: [c_char; 64],
    pub popup_anim: f32,
    pub reclaim_hover: f32,
    pub reclaim_busy: c_int,
    pub reclaim_label: [c_char; 48],
    pub theme: HyprlithicThemeColors,
}

unsafe extern "C" {
    fn hyprlithic_renderer_create_headless(shader_dir: *const c_char) -> *mut HyprlithicRenderer;
    fn hyprlithic_renderer_destroy(renderer: *mut HyprlithicRenderer);
    fn hyprlithic_renderer_shaders_ready(renderer: *const HyprlithicRenderer) -> c_int;
    fn hyprlithic_renderer_gl_version(renderer: *const HyprlithicRenderer) -> *const c_char;
    fn hyprlithic_renderer_last_error(renderer: *const HyprlithicRenderer) -> *const c_char;
    fn hyprlithic_renderer_draw_glass_offscreen(
        renderer: *mut HyprlithicRenderer,
        params: *const HyprlithicGlassParams,
        use_frosted_edge: c_int,
    ) -> c_int;
    fn hyprlithic_renderer_measure_text(
        text: *const c_char,
        font_desc: *const c_char,
        out_width: *mut c_int,
        out_height: *mut c_int,
    ) -> c_int;

    fn hyprlithic_register_font_file(font_path: *const c_char) -> c_int;
    fn hyprlithic_layer_create(cfg: *const HyprlithicLayerConfig) -> *mut HyprlithicLayerWindow;
    fn hyprlithic_layer_destroy(win: *mut HyprlithicLayerWindow);
    fn hyprlithic_layer_poll(
        win: *mut HyprlithicLayerWindow,
        out_event: *mut HyprlithicInputEvent,
        timeout_ms: c_int,
    ) -> c_int;
    fn hyprlithic_layer_render_resources_ui(
        win: *mut HyprlithicLayerWindow,
        view: *const HyprlithicTelemetryView,
        width: u32,
        height: u32,
        out_pill_rect: *mut HyprlithicRect,
        out_reclaim_rect: *mut HyprlithicRect,
    ) -> c_int;
}

const MODULES: &[(&str, u8, &str)] = &[
    ("bar", 1, "live-liquid-glass"),
    ("verticalBar", 1, "planned-wave1"),
    ("screenCorners", 1, "planned-wave1"),
    ("frame", 1, "planned-wave1"),
    ("notificationPopup", 1, "planned-wave1"),
    ("onScreenDisplay", 1, "planned-wave1"),
    ("desktopMenu", 2, "planned-wave2"),
    ("background", 2, "planned-wave2"),
    ("dock", 2, "planned-wave2"),
    ("mediaControls", 2, "planned-wave2"),
    ("overview", 3, "planned-wave3"),
    ("wallpaperSelector", 3, "planned-wave3"),
    ("sidebarLeft", 3, "planned-wave3"),
    ("sidebarRight", 3, "planned-wave3"),
    ("dropover", 3, "planned-wave3"),
    ("overlay", 3, "planned-wave3"),
    ("settings", 4, "planned-wave4"),
    ("lock", 4, "planned-wave4"),
    ("polkit", 4, "planned-wave4"),
    ("sessionScreen", 4, "planned-wave4"),
    ("regionSelector", 4, "planned-wave4"),
    ("screenTranslator", 4, "planned-wave4"),
    ("equalizer", 4, "planned-wave4"),
    ("onScreenKeyboard", 4, "planned-wave4"),
];

fn copy_cstr<const N: usize>(dst: &mut [c_char; N], src: &str) {
    let bytes = src.as_bytes();
    let len = bytes.len().min(N - 1);
    for (i, b) in bytes.iter().take(len).enumerate() {
        dst[i] = *b as c_char;
    }
    dst[len] = 0;
}

fn parse_hex_rgb(hex: &str) -> Option<[f32; 3]> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0])
}

fn json_string_val<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let start = json.find(&needle)? + needle.len();
    let rest = json[start..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn json_number_val(json: &str, key: &str) -> Option<f32> {
    let needle = format!("\"{key}\"");
    let start = json.find(&needle)? + needle.len();
    let rest = json[start..].trim_start().strip_prefix(':')?.trim_start();
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .unwrap_or(rest.len());
    rest[..end].parse::<f32>().ok()
}

fn load_live_theme() -> HyprlithicThemeColors {
    let mut t = HyprlithicThemeColors {
        primary: [0.54, 0.78, 0.96],
        secondary: [0.68, 0.78, 0.90],
        tertiary: [0.96, 0.78, 0.42],
        error: [1.0, 0.70, 0.67],
        surface_low: [0.10, 0.12, 0.16],
        surface_container: [0.14, 0.16, 0.22],
        on_surface: [1.0, 1.0, 1.0],
        on_surface_variant: [0.85, 0.87, 0.92],
        base_wash: [0.05, 0.07, 0.11],
        glass_rim_width: 18.0,
        glass_pull: 32.0,
        glass_split: 0.08,
        glass_haze: 2.0,
        glass_vividness: 1.35,
        glass_sheen: 0.78,
        glass_tint_strength: 0.06,
    };

    let home = env::var("HOME").unwrap_or_default();
    let colors_path = format!("{home}/.local/state/quickshell/user/generated/colors.json");
    if let Ok(raw) = fs::read_to_string(&colors_path) {
        if let Some(c) = json_string_val(&raw, "primary").and_then(parse_hex_rgb) {
            t.primary = c;
        }
        if let Some(c) = json_string_val(&raw, "secondary").and_then(parse_hex_rgb) {
            t.secondary = c;
        }
        if let Some(c) = json_string_val(&raw, "tertiary").and_then(parse_hex_rgb) {
            t.tertiary = c;
        }
        if let Some(c) = json_string_val(&raw, "error").and_then(parse_hex_rgb) {
            t.error = c;
        }
        if let Some(c) = json_string_val(&raw, "surface_container_low").and_then(parse_hex_rgb) {
            t.surface_low = c;
        }
        if let Some(c) = json_string_val(&raw, "surface_container").and_then(parse_hex_rgb) {
            t.surface_container = c;
        }
        if let Some(c) = json_string_val(&raw, "on_surface").and_then(parse_hex_rgb) {
            t.on_surface = c;
        }
        if let Some(c) = json_string_val(&raw, "on_surface_variant").and_then(parse_hex_rgb) {
            t.on_surface_variant = c;
        }
        if let Some(c) = json_string_val(&raw, "background").and_then(parse_hex_rgb) {
            t.base_wash = [c[0] * 0.22, c[1] * 0.22, c[2] * 0.22];
        }
    }

    let cfg_path = format!("{home}/.config/hyprlithic/config.json");
    if let Ok(raw) = fs::read_to_string(&cfg_path)
        && let Some(pos) = raw.find("\"glass\"")
    {
        let slice = &raw[pos..raw.len().min(pos + 600)];
        if let Some(v) = json_number_val(slice, "rimWidth") {
            t.glass_rim_width = v;
        }
        if let Some(v) = json_number_val(slice, "pull") {
            t.glass_pull = v;
        }
        if let Some(v) = json_number_val(slice, "split") {
            t.glass_split = v;
        }
        if let Some(v) = json_number_val(slice, "haze") {
            t.glass_haze = v;
        }
        if let Some(v) = json_number_val(slice, "vividness") {
            t.glass_vividness = v;
        }
        if let Some(v) = json_number_val(slice, "sheen") {
            t.glass_sheen = v;
        }
        if let Some(v) = json_number_val(slice, "tintStrength") {
            t.glass_tint_strength = v.min(0.18);
        }
    }
    t
}

fn register_bundled_fonts() {
    let home = env::var("HOME").unwrap_or_default();
    let candidates = [
        format!("{home}/.config/quickshell/hyprlithic/assets/fonts/MaterialSymbolsRounded.ttf"),
        format!("{home}/.config/quickshell/hyprlithic/assets/fonts/MaterialSymbolsLite.ttf"),
        format!("{home}/.local/share/fonts/illogical-impulse/GoogleSansFlex.ttf"),
        format!("{home}/.local/share/fonts/illogical-impulse/Rubik.ttf"),
    ];
    for p in candidates {
        if PathBuf::from(&p).is_file()
            && let Ok(cs) = CString::new(p)
        {
            unsafe {
                hyprlithic_register_font_file(cs.as_ptr());
            }
        }
    }
}

fn default_shader_dir() -> PathBuf {
    if let Ok(dir) = env::var("HYPRLITHIC_SHADER_DIR") {
        return PathBuf::from(dir);
    }
    let home = env::var("HOME").unwrap_or_default();
    let installed = PathBuf::from(format!("{home}/.local/share/hyprlithic/shaders"));
    if installed.is_dir() {
        return installed;
    }
    PathBuf::from("/home/fsociety/Documents/GitHub/Hyprlithic/native/render/shaders")
}

struct AnimRatios {
    cpu: f32,
    ram: f32,
    swap: f32,
    disk: f32,
    igpu: f32,
    dgpu: f32,
    bat: f32,
    net: f32,
}

fn lerp(cur: f32, target: f32, k: f32) -> f32 {
    let next = cur + (target - cur) * k;
    if (next - target).abs() < 0.001 {
        target
    } else {
        next
    }
}

fn build_view(
    s: &TelemetrySnapshot,
    anim: &AnimRatios,
    popup_anim: f32,
    reclaim_hover: f32,
    reclaim_msg: &str,
    theme: HyprlithicThemeColors,
) -> HyprlithicTelemetryView {
    let mut v = HyprlithicTelemetryView {
        cpu_ratio: anim.cpu,
        cpu_temp_c: s.cpu.temp_c as f32,
        ram_ratio: anim.ram,
        ram_used_gb: (s.memory.used_kb as f64 / (1024.0 * 1024.0)) as f32,
        ram_total_gb: (s.memory.total_kb as f64 / (1024.0 * 1024.0)) as f32,
        swap_ratio: anim.swap,
        swap_used_gb: (s.memory.swap_used_kb as f64 / (1024.0 * 1024.0)) as f32,
        swap_total_gb: (s.memory.swap_total_kb as f64 / (1024.0 * 1024.0)) as f32,
        disk_ratio: anim.disk,
        disk_used_gb: (s.disk.used_kb as f64 / (1024.0 * 1024.0)) as f32,
        disk_total_gb: (s.disk.total_kb as f64 / (1024.0 * 1024.0)) as f32,
        igpu_available: i32::from(s.igpu.available),
        igpu_ratio: anim.igpu,
        igpu_temp_c: s.igpu.temp_c as f32,
        dgpu_available: i32::from(s.dgpu.available),
        dgpu_suspended: i32::from(s.dgpu.suspended),
        dgpu_ratio: anim.dgpu,
        dgpu_sublabel: [0; 64],
        bat_available: i32::from(s.battery.available),
        bat_ratio: anim.bat,
        bat_severity: match s.battery.severity {
            Severity::Normal => 0,
            Severity::Warning => 1,
            Severity::Critical => 2,
        },
        bat_sublabel: [0; 64],
        net_ratio: anim.net,
        net_total: [0; 32],
        net_compact: [0; 24],
        net_sublabel: [0; 64],
        popup_anim,
        reclaim_hover,
        reclaim_busy: 0,
        reclaim_label: [0; 48],
        theme,
    };
    copy_cstr(&mut v.dgpu_sublabel, &s.dgpu.sublabel);
    copy_cstr(&mut v.bat_sublabel, &s.battery.sublabel);
    copy_cstr(&mut v.net_total, &s.network.total_formatted);
    copy_cstr(&mut v.net_compact, &s.network.total_compact);
    copy_cstr(
        &mut v.net_sublabel,
        &format!("↓ {} · ↑ {}", s.network.down_formatted, s.network.up_formatted),
    );
    copy_cstr(&mut v.reclaim_label, reclaim_msg);
    v
}

fn run_live_bar(preview_mode: bool, max_seconds: Option<u64>) -> Result<(), String> {
    register_bundled_fonts();

    let width: u32 = 540;
    let height: u32 = 500;
    let ns = CString::new(if preview_mode {
        "hyprlithic:native-preview"
    } else {
        "hyprlithic:native-bar"
    })
    .unwrap();
    let shader_dir = default_shader_dir();
    let c_shaders =
        CString::new(shader_dir.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;

    let cfg = HyprlithicLayerConfig {
        name_space: ns.as_ptr(),
        shader_dir: c_shaders.as_ptr(),
        width,
        height,
        anchor: 1 | 8,
        layer: if preview_mode { 3 } else { 2 },
        exclusive_zone: if preview_mode { 0 } else { 44 },
        margin_top: if preview_mode { 56 } else { 6 },
        margin_right: 12,
        margin_bottom: 0,
        margin_left: 0,
    };

    let win = unsafe { hyprlithic_layer_create(&cfg) };
    if win.is_null() {
        return Err("failed to create Wayland wlr-layer-shell surface".to_string());
    }

    let mut mon = SysMonitor::new();
    let mut snap = mon.sample();
    let mut theme = load_live_theme();
    let mut anim = AnimRatios {
        cpu: snap.cpu.usage_ratio as f32,
        ram: snap.memory.used_ratio as f32,
        swap: snap.memory.swap_used_ratio as f32,
        disk: snap.disk.used_ratio as f32,
        igpu: snap.igpu.usage_ratio as f32,
        dgpu: snap.dgpu.usage_ratio as f32,
        bat: snap.battery.percentage as f32,
        net: snap.network.usage_ratio as f32,
    };

    let mut popup_open = preview_mode;
    let mut popup_anim: f32 = if preview_mode { 0.0 } else { 0.0 }; // animate IN on launch!
    let mut reclaim_hovered = false;
    let mut reclaim_hover_anim: f32 = 0.0;
    let mut reclaim_msg = "Free RAM → Swap".to_string();
    let mut pill_rect = HyprlithicRect::default();
    let mut btn_rect = HyprlithicRect::default();

    let mut last_frame = Instant::now();
    let mut last_sample = Instant::now();
    let mut last_theme = Instant::now();
    let started = Instant::now();
    let mut dirty = true;

    loop {
        if let Some(secs) = max_seconds
            && started.elapsed() >= Duration::from_secs(secs)
        {
            break;
        }

        let dt = last_frame.elapsed().as_secs_f32().clamp(0.001, 0.05);
        last_frame = Instant::now();

        let target_pop = if popup_open { 1.0 } else { 0.0 };
        let target_hov = if reclaim_hovered { 1.0 } else { 0.0 };
        let k_fast = (dt * 12.0).min(1.0);
        let k_bar = (dt * 7.0).min(1.0);

        let prev_pop = popup_anim;
        let prev_hov = reclaim_hover_anim;
        popup_anim = lerp(popup_anim, target_pop, k_fast);
        reclaim_hover_anim = lerp(reclaim_hover_anim, target_hov, k_fast);

        let animating = (popup_anim - prev_pop).abs() > 0.0005
            || (reclaim_hover_anim - prev_hov).abs() > 0.0005
            || (anim.cpu - snap.cpu.usage_ratio as f32).abs() > 0.002
            || (anim.ram - snap.memory.used_ratio as f32).abs() > 0.002
            || (anim.swap - snap.memory.swap_used_ratio as f32).abs() > 0.002
            || (anim.igpu - snap.igpu.usage_ratio as f32).abs() > 0.002
            || (anim.dgpu - snap.dgpu.usage_ratio as f32).abs() > 0.002
            || (anim.net - snap.network.usage_ratio as f32).abs() > 0.002;

        anim.cpu = lerp(anim.cpu, snap.cpu.usage_ratio as f32, k_bar);
        anim.ram = lerp(anim.ram, snap.memory.used_ratio as f32, k_bar);
        anim.swap = lerp(anim.swap, snap.memory.swap_used_ratio as f32, k_bar);
        anim.disk = lerp(anim.disk, snap.disk.used_ratio as f32, k_bar);
        anim.igpu = lerp(anim.igpu, snap.igpu.usage_ratio as f32, k_bar);
        anim.dgpu = lerp(anim.dgpu, snap.dgpu.usage_ratio as f32, k_bar);
        anim.bat = lerp(anim.bat, snap.battery.percentage as f32, k_bar);
        anim.net = lerp(anim.net, snap.network.usage_ratio as f32, k_bar);

        if dirty || animating {
            let view = build_view(&snap, &anim, popup_anim, reclaim_hover_anim, &reclaim_msg, theme);
            let ok = unsafe {
                hyprlithic_layer_render_resources_ui(
                    win, &view, width, height, &mut pill_rect, &mut btn_rect,
                )
            } == 1;
            if !ok {
                unsafe { hyprlithic_layer_destroy(win) };
                return Err("render_resources_ui failed".to_string());
            }
            dirty = false;
        }

        let wait_ms = if animating { 16 } else { 80 };
        let mut ev = HyprlithicInputEvent::default();
        if unsafe { hyprlithic_layer_poll(win, &mut ev, wait_ms) } == 1 {
            match ev.r#type {
                5 => break,
                2 => {
                    reclaim_hovered = false;
                }
                3 => {
                    reclaim_hovered = popup_open
                        && ev.x >= btn_rect.x as f64
                        && ev.x <= (btn_rect.x + btn_rect.w) as f64
                        && ev.y >= btn_rect.y as f64
                        && ev.y <= (btn_rect.y + btn_rect.h) as f64;
                }
                4 if ev.pressed == 1 => {
                    if ev.y >= pill_rect.y as f64
                        && ev.y <= (pill_rect.y + pill_rect.h) as f64
                    {
                        popup_open = !popup_open;
                    } else if popup_open
                        && ev.x >= btn_rect.x as f64
                        && ev.x <= (btn_rect.x + btn_rect.w) as f64
                        && ev.y >= btn_rect.y as f64
                        && ev.y <= (btn_rect.y + btn_rect.h) as f64
                    {
                        let out = run_reclaim(ReclaimMode::Force, "2G");
                        reclaim_msg = if out.triggered {
                            "Reclaim requested (2G)".to_string()
                        } else {
                            "Skipped (high swap)".to_string()
                        };
                        dirty = true;
                    }
                }
                _ => {}
            }
        }

        if last_sample.elapsed() >= Duration::from_millis(1200) {
            snap = mon.sample();
            last_sample = Instant::now();
            dirty = true;
        }
        if last_theme.elapsed() >= Duration::from_secs(3) {
            theme = load_live_theme();
            last_theme = Instant::now();
            dirty = true;
        }
    }

    unsafe { hyprlithic_layer_destroy(win) };
    Ok(())
}

fn run_self_test() -> Result<(), String> {
    register_bundled_fonts();
    let shader_dir = default_shader_dir();
    let c_shader_dir =
        CString::new(shader_dir.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
    let renderer = unsafe { hyprlithic_renderer_create_headless(c_shader_dir.as_ptr()) };
    if renderer.is_null() {
        return Err("create_headless returned null".to_string());
    }
    let gl_ver = unsafe {
        let p = hyprlithic_renderer_gl_version(renderer);
        if p.is_null() { "(null)".to_string() } else { CStr::from_ptr(p).to_string_lossy().to_string() }
    };
    let ready = unsafe { hyprlithic_renderer_shaders_ready(renderer) } == 1;
    if !ready {
        let err = unsafe { CStr::from_ptr(hyprlithic_renderer_last_error(renderer)).to_string_lossy().to_string() };
        unsafe { hyprlithic_renderer_destroy(renderer) };
        return Err(format!("shaders failed: {err}"));
    }
    let theme = load_live_theme();
    let params = HyprlithicGlassParams {
        radii: [18.0; 4],
        wash: [theme.base_wash[0], theme.base_wash[1], theme.base_wash[2], theme.glass_tint_strength],
        opacity: 1.0,
        width: 320.0,
        height: 44.0,
        rim_width: theme.glass_rim_width,
        pull: theme.glass_pull,
        split: theme.glass_split,
        haze: theme.glass_haze,
        vividness: theme.glass_vividness,
        sheen: theme.glass_sheen,
        flares: [0.0, 0.0],
        hangs: [0.0, 0.0],
        edge: 0.0,
    };
    let ok = unsafe { hyprlithic_renderer_draw_glass_offscreen(renderer, &params, 0) } == 1;
    unsafe { hyprlithic_renderer_destroy(renderer) };
    if !ok {
        return Err("draw_glass_offscreen failed".to_string());
    }
    let sample = CString::new("memory swap_horiz planner_review").unwrap();
    let font = CString::new("Material Symbols Rounded 12").unwrap();
    let (mut tw, mut th) = (0, 0);
    let _ = unsafe { hyprlithic_renderer_measure_text(sample.as_ptr(), font.as_ptr(), &mut tw, &mut th) };
    println!("hyprlithic-shell self-test: PASS");
    println!("  GL backend:   {gl_ver}");
    println!("  Glass params: rim={} pull={} split={} haze={} viv={} sheen={}",
        theme.glass_rim_width, theme.glass_pull, theme.glass_split,
        theme.glass_haze, theme.glass_vividness, theme.glass_sheen);
    println!("  Icon glyphs:  {tw}x{th} px (Material Symbols Rounded)");
    println!("  Daemon link:  {}", if send_command("ping").is_ok() { "connected" } else { "fallback" });
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().collect();
    match args.get(1).map(|s| s.as_str()).unwrap_or("help") {
        "--preview-bar" => {
            let secs = args.get(2).and_then(|s| s.parse().ok());
            if let Err(e) = run_live_bar(true, secs) {
                eprintln!("preview-bar failed: {e}");
                std::process::exit(1);
            }
        }
        "--live-bar" => {
            let secs = args.get(2).and_then(|s| s.parse().ok());
            if let Err(e) = run_live_bar(false, secs) {
                eprintln!("live-bar failed: {e}");
                std::process::exit(1);
            }
        }
        "--self-test" => {
            if let Err(e) = run_self_test() {
                eprintln!("self-test FAILED: {e}");
                std::process::exit(1);
            }
        }
        "--list-modules" => {
            for (name, wave, status) in MODULES {
                println!("{name:<20} wave={wave}  status={status}");
            }
        }
        _ => {
            println!("Usage: hyprlithic-shell [--preview-bar [secs] | --live-bar [secs] | --self-test | --list-modules]");
        }
    }
}
