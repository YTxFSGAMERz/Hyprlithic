use hyprlithic_ipc::{Severity, TelemetrySnapshot, send_command};
use hyprlithic_sys::SysMonitor;
use hyprlithic_sys::reclaim::{ReclaimMode, run_reclaim};
use std::env;
use std::ffi::{CStr, CString};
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
    pub popup_open: c_int,
    pub reclaim_hover: c_int,
    pub reclaim_busy: c_int,
    pub reclaim_label: [c_char; 48],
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
        out_reclaim_x: *mut c_int,
        out_reclaim_y: *mut c_int,
        out_reclaim_w: *mut c_int,
        out_reclaim_h: *mut c_int,
    ) -> c_int;
}

const MODULES: &[(&str, u8, &str)] = &[
    ("bar", 1, "live-preview-ready"),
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

fn build_view(
    s: &TelemetrySnapshot,
    popup_open: bool,
    reclaim_hover: bool,
    reclaim_msg: &str,
) -> HyprlithicTelemetryView {
    let mut v = HyprlithicTelemetryView {
        cpu_ratio: s.cpu.usage_ratio as f32,
        cpu_temp_c: s.cpu.temp_c as f32,
        ram_ratio: s.memory.used_ratio as f32,
        ram_used_gb: (s.memory.used_kb as f64 / (1024.0 * 1024.0)) as f32,
        ram_total_gb: (s.memory.total_kb as f64 / (1024.0 * 1024.0)) as f32,
        swap_ratio: s.memory.swap_used_ratio as f32,
        swap_used_gb: (s.memory.swap_used_kb as f64 / (1024.0 * 1024.0)) as f32,
        swap_total_gb: (s.memory.swap_total_kb as f64 / (1024.0 * 1024.0)) as f32,
        disk_ratio: s.disk.used_ratio as f32,
        disk_used_gb: (s.disk.used_kb as f64 / (1024.0 * 1024.0)) as f32,
        disk_total_gb: (s.disk.total_kb as f64 / (1024.0 * 1024.0)) as f32,
        igpu_available: i32::from(s.igpu.available),
        igpu_ratio: s.igpu.usage_ratio as f32,
        igpu_temp_c: s.igpu.temp_c as f32,
        dgpu_available: i32::from(s.dgpu.available),
        dgpu_suspended: i32::from(s.dgpu.suspended),
        dgpu_ratio: s.dgpu.usage_ratio as f32,
        dgpu_sublabel: [0; 64],
        bat_available: i32::from(s.battery.available),
        bat_ratio: s.battery.percentage as f32,
        bat_severity: match s.battery.severity {
            Severity::Normal => 0,
            Severity::Warning => 1,
            Severity::Critical => 2,
        },
        bat_sublabel: [0; 64],
        net_ratio: s.network.usage_ratio as f32,
        net_total: [0; 32],
        net_compact: [0; 24],
        net_sublabel: [0; 64],
        popup_open: i32::from(popup_open),
        reclaim_hover: i32::from(reclaim_hover),
        reclaim_busy: 0,
        reclaim_label: [0; 48],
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
    let width: u32 = 512;
    let height: u32 = 492;
    let ns = CString::new(if preview_mode {
        "hyprlithic:native-preview"
    } else {
        "hyprlithic:native-bar"
    })
    .unwrap();
    let shader_dir = default_shader_dir();
    let c_shaders =
        CString::new(shader_dir.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;

    // Anchor: TOP (1) | RIGHT (8) = 9, Layer: OVERLAY (3) for preview, TOP (2) for live
    let cfg = HyprlithicLayerConfig {
        name_space: ns.as_ptr(),
        shader_dir: c_shaders.as_ptr(),
        width,
        height,
        anchor: 1 | 8,
        layer: if preview_mode { 3 } else { 2 },
        exclusive_zone: if preview_mode { 0 } else { 42 },
        margin_top: if preview_mode { 54 } else { 6 },
        margin_right: 12,
        margin_bottom: 0,
        margin_left: 0,
    };

    let win = unsafe { hyprlithic_layer_create(&cfg) };
    if win.is_null() {
        return Err("failed to create Wayland wlr-layer-shell surface (check WAYLAND_DISPLAY)".to_string());
    }

    let mut mon = SysMonitor::new();
    let mut snap = mon.sample();
    let mut popup_open = preview_mode;
    let mut reclaim_hover = false;
    let mut reclaim_msg = "⇄ Free RAM → Swap".to_string();
    let mut btn = (0i32, 0i32, 0i32, 0i32);
    let mut dirty = true;
    let mut last_sample = Instant::now();
    let started = Instant::now();

    loop {
        if let Some(secs) = max_seconds
            && started.elapsed() >= Duration::from_secs(secs)
        {
            break;
        }

        if dirty {
            let view = build_view(&snap, popup_open, reclaim_hover, &reclaim_msg);
            let ok = unsafe {
                hyprlithic_layer_render_resources_ui(
                    win, &view, width, height, &mut btn.0, &mut btn.1, &mut btn.2, &mut btn.3,
                )
            } == 1;
            if !ok {
                unsafe { hyprlithic_layer_destroy(win) };
                return Err("render_resources_ui failed".to_string());
            }
            dirty = false;
        }

        let mut ev = HyprlithicInputEvent::default();
        if unsafe { hyprlithic_layer_poll(win, &mut ev, 100) } == 1 {
            match ev.r#type {
                5 => break, // compositor closed layer
                2 => {
                    if reclaim_hover {
                        reclaim_hover = false;
                        dirty = true;
                    }
                }
                3 => {
                    let over_btn = popup_open
                        && ev.x >= btn.0 as f64
                        && ev.x <= (btn.0 + btn.2) as f64
                        && ev.y >= btn.1 as f64
                        && ev.y <= (btn.1 + btn.3) as f64;
                    if over_btn != reclaim_hover {
                        reclaim_hover = over_btn;
                        dirty = true;
                    }
                }
                4 if ev.pressed == 1 => {
                    if ev.y <= 42.0 {
                        popup_open = !popup_open;
                        dirty = true;
                    } else if popup_open
                        && ev.x >= btn.0 as f64
                        && ev.x <= (btn.0 + btn.2) as f64
                        && ev.y >= btn.1 as f64
                        && ev.y <= (btn.1 + btn.3) as f64
                    {
                        let out = run_reclaim(ReclaimMode::Force, "2G");
                        reclaim_msg = if out.triggered {
                            "✓ Reclaim requested (2G)".to_string()
                        } else {
                            "Skipped (see swap usage)".to_string()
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
    }

    unsafe { hyprlithic_layer_destroy(win) };
    Ok(())
}

fn run_self_test() -> Result<(), String> {
    let shader_dir = default_shader_dir();
    let c_shader_dir =
        CString::new(shader_dir.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
    let renderer = unsafe { hyprlithic_renderer_create_headless(c_shader_dir.as_ptr()) };
    if renderer.is_null() {
        return Err("hyprlithic_renderer_create_headless returned null".to_string());
    }

    let gl_ver = unsafe {
        let p = hyprlithic_renderer_gl_version(renderer);
        if p.is_null() {
            "(null)".to_string()
        } else {
            CStr::from_ptr(p).to_string_lossy().to_string()
        }
    };
    let ready = unsafe { hyprlithic_renderer_shaders_ready(renderer) } == 1;
    if !ready {
        let err = unsafe {
            CStr::from_ptr(hyprlithic_renderer_last_error(renderer))
                .to_string_lossy()
                .to_string()
        };
        unsafe { hyprlithic_renderer_destroy(renderer) };
        return Err(format!("Liquid Glass shaders failed: {err}"));
    }

    let params = HyprlithicGlassParams {
        radii: [16.0; 4],
        wash: [0.08, 0.14, 0.18, 0.45],
        opacity: 1.0,
        width: 320.0,
        height: 44.0,
        rim_width: 14.0,
        pull: 12.0,
        split: 0.04,
        haze: 4.0,
        vividness: 1.2,
        sheen: 0.85,
        flares: [0.0, 0.0],
        hangs: [0.0, 0.0],
        edge: 0.0,
    };
    let draw_ok = unsafe { hyprlithic_renderer_draw_glass_offscreen(renderer, &params, 0) } == 1;
    unsafe { hyprlithic_renderer_destroy(renderer) };
    if !draw_ok {
        return Err("Liquid Glass offscreen draw returned false".to_string());
    }

    let sample = CString::new("RAM 32% · CPU 6% · iGPU 0% · dGPU zzz · BAT 100% · NET 217 Kb").unwrap();
    let font = CString::new("Sans Bold 11").unwrap();
    let (mut tw, mut th) = (0, 0);
    let text_ok = unsafe {
        hyprlithic_renderer_measure_text(sample.as_ptr(), font.as_ptr(), &mut tw, &mut th)
    } == 1;
    if !text_ok || tw <= 0 || th <= 0 {
        return Err("Pango text measurement failed".to_string());
    }

    let mut mon = SysMonitor::new();
    let snap = mon.sample();
    let daemon_state = if send_command("ping").is_ok() {
        "connected"
    } else {
        "standalone-fallback"
    };

    println!("hyprlithic-shell self-test: PASS");
    println!("  GL backend:   {gl_ver}");
    println!("  Shaders:      liquidLens + frostedEdge + areaDownsample (GLES 3.00)");
    println!("  Top-bar text: {tw}x{th} px (Pango + Cairo)");
    println!("  Daemon link:  {daemon_state}");
    println!(
        "  Telemetry:    RAM {:.0}% · CPU {:.0}% · Battery {:.0}% ({}) · Net {}",
        snap.memory.used_ratio * 100.0,
        snap.cpu.usage_ratio * 100.0,
        snap.battery.percentage * 100.0,
        snap.battery.sublabel,
        snap.network.total_compact
    );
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
        "--self-test" | "self-test" => {
            if let Err(e) = run_self_test() {
                eprintln!("hyprlithic-shell self-test FAILED: {e}");
                std::process::exit(1);
            }
        }
        "--list-modules" | "list-modules" => {
            for (name, wave, status) in MODULES {
                println!("{name:<20} wave={wave}  status={status}");
            }
        }
        _ => {
            println!(
                "hyprlithic-shell — Native Rust + C++23 Liquid Glass Desktop Shell\n\n\
                 Options:\n  \
                   --preview-bar [secs]  Open live side-by-side preview of Top Bar + 2x4 Popup\n  \
                   --live-bar [secs]     Open native Top Bar + interactive 2x4 Popup on Wayland\n  \
                   --self-test           Verify Rust<->C++23 FFI, GLES 3.2 shaders, Pango, telemetry\n  \
                   --list-modules        List all 24 Hyprlithic modules and migration status"
            );
        }
    }
}
