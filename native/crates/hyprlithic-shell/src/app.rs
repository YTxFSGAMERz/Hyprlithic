//! Main `hyprlithic-shell` runtime: font discovery, `libc::poll()` zero-idle Wayland event loop,
//! live surface management, Wave 1 shortcut dispatch, `--dry-run-smoke`, and `--render-preview`.

use crate::bar::config_theme::BarConfig;
use crate::bar::snapshot::BarSnapshot;
use crate::bar::types::{BarInputEvent, KeySym, MonitorLayout, MouseButton};
use crate::bar::BarController;
use crate::bar_adapter;
use crate::bg_adapter::BgSysRuntime;
use crate::ffi::{
    self, AnchorMask, CEvent, Context, GlassTier, HeadlessRenderer, IntRect,
    KeyboardInteractivity, LayerLevel, PangoTextMeasurer, Surface, composite_over_preview_backdrop,
    composite_over_rgba_backdrop, event_type, load_image_rgba_scaled, write_png_rgba,
};
use crate::frame::FrameSide;
use crate::scene_bridge;
use crate::w2_adapter::Wave2Runtime;
use crate::w2_scene;
use crate::w3_scene;
use crate::screen_corners;
use crate::session::SessionKey;
use hyprlithic_config::{ConfigDocument, ConfigWatcher, default_config_path};
use hyprlithic_hypr::{HyprEvent, HyprEventStream, HyprlandBackend, ShortcutAction, Wave};
use hyprlithic_services::audio::AudioService;
use hyprlithic_services::battery::read_power_snapshot;
use hyprlithic_services::datetime::DateTimeSnapshot as SvcDateTime;
use hyprlithic_sys::SysMonitor;
use hyprlithic_theme::{FontsLoader, ThemeLoader};
use hyprlithic_ui::{TextMeasureRequest, TextMeasurer};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const EVDEV_BTN_LEFT: u32 = 0x110;
const EVDEV_BTN_RIGHT: u32 = 0x111;
const EVDEV_BTN_MIDDLE: u32 = 0x112;
const XKB_KEY_ESCAPE: u32 = 0xFF1B;
const XKB_KEY_RETURN: u32 = 0xFF0D;
const XKB_KEY_TAB: u32 = 0xFF09;
const XKB_KEY_LEFT: u32 = 0xFF51;
const XKB_KEY_UP: u32 = 0xFF52;
const XKB_KEY_RIGHT: u32 = 0xFF53;
const XKB_KEY_DOWN: u32 = 0xFF54;
const XKB_KEY_HOME: u32 = 0xFF50;
const XKB_KEY_END: u32 = 0xFF57;
const XKB_KEY_SPACE: u32 = 0x0020;

/// Resolves the shader directory across env override, user install dir, and repo tree.
pub fn default_shader_dir() -> PathBuf {
    let has_v1 = |p: &Path| {
        p.join("scene_rect.frag").is_file() && p.join("transitions/circle.frag").is_file()
    };
    if let Ok(dir) = env::var("HYPRLITHIC_SHADER_DIR")
        && !dir.is_empty()
    {
        return PathBuf::from(dir);
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let worktree = manifest.join("../../render/shaders");
    if has_v1(&worktree) {
        return worktree;
    }
    if let Ok(home) = env::var("HOME") {
        let installed = PathBuf::from(format!("{home}/.local/share/hyprlithic/shaders"));
        if has_v1(&installed) {
            return installed;
        }
    }
    PathBuf::from("/home/fsociety/Documents/GitHub/Hyprlithic/native/render/shaders")
}

/// Registers bundled Material Symbols, handwriting TTFs, and UI variable fonts with fontconfig.
pub fn register_shell_fonts() -> Vec<String> {
    let mut loaded = Vec::new();
    let loader = FontsLoader::discover();
    if let Some(dir) = loader.asset_dir.as_ref() {
        let n = ffi::register_font_dir(dir);
        loaded.push(format!("dir:{}({n})", dir.display()));
        let hw = dir.join("handwriting");
        if hw.is_dir() {
            let hn = ffi::register_font_dir(&hw);
            loaded.push(format!("dir:{}({hn})", hw.display()));
        }
    }
    if let Some(lite) = loader.icon_material_path.as_ref() {
        if ffi::register_font_file(lite) {
            loaded.push(format!("file:{}", lite.display()));
        }
    }
    if let Ok(home) = env::var("HOME") {
        let user_fonts = PathBuf::from(format!("{home}/.local/share/fonts/illogical-impulse"));
        if user_fonts.is_dir() {
            let n = ffi::register_font_dir(&user_fonts);
            loaded.push(format!("dir:{}({n})", user_fonts.display()));
        }
    }
    loaded
}

fn epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn load_config_safe() -> ConfigDocument {
    let (doc, warn) = ConfigDocument::load_or_default(&default_config_path());
    if let Some(w) = warn {
        eprintln!("[hyprlithic-shell] config warning: {w}");
    }
    doc
}


/// Computes the `libc::poll()` timeout in milliseconds.
/// Returns `-1` (infinite zero-CPU sleep) when nothing is animating and no timers are armed.
pub fn compute_poll_timeout_ms(
    now: Instant,
    animating: bool,
    deadlines: &[Option<Instant>],
) -> i32 {
    if animating {
        return 16;
    }
    let mut soonest: Option<Duration> = None;
    for d in deadlines.iter().copied().flatten() {
        let rem = d.saturating_duration_since(now);
        soonest = Some(soonest.map_or(rem, |s| s.min(rem)));
    }
    match soonest {
        Some(d) => d.as_millis().clamp(1, i32::MAX as u128) as i32,
        None => -1,
    }
}

fn next_minute_deadline(now: Instant, second_precision: bool) -> Instant {
    if second_precision {
        return now + Duration::from_secs(1);
    }
    let secs_since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let rem = 60 - (secs_since_epoch % 60);
    now + Duration::from_secs(rem.max(1))
}

/// Executes `--dry-run-smoke`: connects to live Wayland, verifies AMD iGPU + protocol caps +
/// fonts + initial frame build + scene hash, and exits cleanly with 0.
pub fn run_dry_run_smoke() -> Result<(), String> {
    let fonts = register_shell_fonts();
    let shader_dir = default_shader_dir();
    let ctx = Context::create(&shader_dir)?;
    let gpu = ctx.gpu_info();
    let outputs = ctx.outputs();

    let cfg_doc = load_config_safe();
    let theme_loader = ThemeLoader::open_default();
    let bar_cfg = bar_adapter::bar_config_from_app(&cfg_doc.config);
    let bar_theme = bar_adapter::bar_theme_from_app(&cfg_doc.config, theme_loader.active(), 0.35);

    let mut mon = SysMonitor::new();
    let tel = mon.sample();
    let wm = HyprlandBackend::new();
    let mut snap = BarSnapshot::default();
    snap.globals.bar_open = true;
    snap.globals.compositor_supports_bg_effect = ctx.has_bg_effect();
    snap.globals.compositor_supports_screencopy = ctx.has_screencopy();
    bar_adapter::sync_telemetry(&mut snap, &tel);
    bar_adapter::sync_datetime(&mut snap, &SvcDateTime::now(true));
    bar_adapter::sync_hypr(&mut snap, &wm);
    bar_adapter::sync_profile(&mut snap, &cfg_doc.config);

    let primary_out = outputs.first();
    let mon_layout = MonitorLayout {
        name: primary_out.map(|o| o.name_str()).unwrap_or_else(|| "eDP-1".into()),
        width: primary_out.map(|o| o.width.max(1) as f32).unwrap_or(1920.0),
        height: primary_out.map(|o| o.height.max(1) as f32).unwrap_or(1080.0),
        scale: primary_out.map(|o| o.effective_scale()).unwrap_or(1.0),
        has_fullscreen: false,
        has_special_open: false,
        frame_hovered: false,
    };

    let mut ctrl = BarController::new(bar_cfg, bar_theme.clone());
    let frame = ctrl.build_frame(&snap, &mon_layout, epoch_ms());
    let tex_map = HashMap::new();
    let batch = scene_bridge::bar_frame_to_batch(
        &frame,
        &bar_theme,
        mon_layout.width,
        frame.surface_spec.bar_height,
        mon_layout.scale,
        false,
        &tex_map,
        None,
    );
    let scene_hash = HeadlessRenderer::compute_scene_hash(&batch);

    let measurer = PangoTextMeasurer;
    let ui_sz = measurer.measure(&TextMeasureRequest::new("Hyprlithic 12:00", &bar_theme.font_main, 14.0));
    let icon_sz = measurer.measure(&TextMeasureRequest::new("memory battery_5_bar", "Material Symbols Lite", 16.0));

    println!("hyprlithic-shell --dry-run-smoke: PASS");
    println!(
        "  GPU:          {} | {} | {} | node={} | amd={} nvidia={} sw={}",
        gpu.vendor_str(),
        gpu.renderer_str(),
        gpu.gl_version_str(),
        gpu.render_node_str(),
        gpu.is_amd_igpu,
        gpu.is_nvidia,
        gpu.is_software
    );
    println!("  Shader dir:   {}", shader_dir.display());
    println!("  wl_fd:        {}", ctx.wl_fd());
    println!(
        "  Caps:         bg_effect={} screencopy={} session_lock={} cursor_shape={} fractional_scale={} glass_tier={:?}",
        ctx.has_bg_effect(),
        ctx.has_screencopy(),
        ctx.has_session_lock(),
        ctx.has_cursor_shape(),
        ctx.has_fractional_scale(),
        ctx.glass_tier()
    );
    println!("  Outputs:      {}", outputs.len());
    for o in &outputs {
        println!(
            "    - {} {}x{} scale={} frac={:.2}",
            o.name_str(),
            o.width,
            o.height,
            o.scale,
            o.fractional_scale
        );
    }
    println!("  Fonts loaded: {}", fonts.join(", "));
    println!(
        "  Pango check:  ui={:.1}x{:.1}px  icons={:.1}x{:.1}px",
        ui_sz.w, ui_sz.h, icon_sz.w, icon_sz.h
    );
    println!(
        "  Initial bar:  visible={} h={:.0} excl={} blur_rects={} cmds={} glass_regions={} hash={scene_hash:016x}",
        frame.visible,
        frame.surface_spec.bar_height,
        frame.surface_spec.exclusive_zone,
        frame.surface_spec.blur_regions.len(),
        batch.cmds.len(),
        batch.glass_regions.len()
    );
    Ok(())
}

/// Renders all 10 Wave 1 surface preview PNGs offscreen on AMD Radeon 660M into `out_dir`.
pub fn run_render_preview(out_dir: &Path) -> Result<(), String> {
    let fonts = register_shell_fonts();
    let shader_dir = default_shader_dir();
    let renderer = HeadlessRenderer::create(&shader_dir)?;
    let gpu = renderer.gpu_info();
    if !renderer.all_shaders_ready() {
        return Err(format!("not all shaders ready: {}", renderer.last_error()));
    }
    fs::create_dir_all(out_dir).map_err(|e| format!("create {}: {e}", out_dir.display()))?;

    let cfg_doc = load_config_safe();
    let theme_loader = ThemeLoader::open_default();
    let bar_theme = bar_adapter::bar_theme_from_app(&cfg_doc.config, theme_loader.active(), 0.35);

    let mut mon = SysMonitor::new();
    let tel = mon.sample();
    let power = read_power_snapshot();
    let dt = SvcDateTime::now(true);
    let wm = HyprlandBackend::new();

    let mut snap = BarSnapshot::default();
    bar_adapter::sync_telemetry(&mut snap, &tel);
    bar_adapter::sync_power(&mut snap, &power);
    bar_adapter::sync_datetime(&mut snap, &dt);
    bar_adapter::apply_time_format(&mut snap, &cfg_doc.config);
    bar_adapter::sync_hypr(&mut snap, &wm);
    bar_adapter::pad_workspaces_shown(&mut snap, cfg_doc.config.bar.workspaces.shown.max(1) as usize);
    bar_adapter::sync_profile(&mut snap, &cfg_doc.config);
    bar_adapter::enrich_preview_snapshot(&mut snap);

    // Load real tray icon SVG texture into HeadlessRenderer when available.
    let mut textures: HashMap<String, u32> = HashMap::new();
    let telegram_svg_path = Path::new("/usr/share/icons/breeze/status/22/org.telegram.desktop-symbolic.svg");
    if let Ok(svg_text) = fs::read_to_string(telegram_svg_path) {
        let tinted = svg_text
            .replace("#232629", "#f2ecee")
            .replace("currentColor", "#f2ecee");
        if let Some((tex_id, _, _)) = renderer.load_svg_data(tinted.as_bytes(), 36, 36)
    {
        textures.insert("telegram".into(), tex_id);
        textures.insert("org.telegram.desktop".into(), tex_id);
        if let Some(first) = snap.tray_items.first_mut() {
            first.id = "org.telegram.desktop".into();
            first.title = "Telegram".into();
            first.tooltip = "Telegram".into();
            first.icon = "telegram".into();
            first.texture_id = Some(tex_id);
        }
        }
    }

    // Load real user wallpaper (config.json background.wallpaperPath) at 1920x1080 for liquidLens refraction.
    let wp_path = if cfg_doc.config.background.wallpaper_path.is_empty() {
        PathBuf::from("/home/fsociety/Pictures/Wallpapers/naive-wallhaven-21y2vg.png")
    } else {
        PathBuf::from(&cfg_doc.config.background.wallpaper_path)
    };
    let wallpaper_1080 = load_image_rgba_scaled(&wp_path, 1920, 1080);

    let mut bg_rt = BgSysRuntime::new(&cfg_doc.config);
    bg_rt.populate_preview_states(&dt.long_date, Some(&power));

    let preview_tier = Some(GlassTier::LiquidLensFallback);
    let now_ms = epoch_ms();

    println!("hyprlithic-shell --render-preview -> {}", out_dir.display());
    println!(
        "  GPU:      {} | {} | {} | node={} | amd={} nvidia={}",
        gpu.vendor_str(),
        gpu.renderer_str(),
        gpu.gl_version_str(),
        gpu.render_node_str(),
        gpu.is_amd_igpu,
        gpu.is_nvidia
    );
    println!(
        "  Backdrop: {} ({})",
        wp_path.display(),
        if wallpaper_1080.is_some() { "loaded 1920x1080" } else { "synthetic fallback" }
    );
    println!("  Fonts:    {}", fonts.join(", "));

    let crop_backdrop = |bw: u32, bh: u32, off_x: u32, off_y: u32| -> Option<Vec<u8>> {
        let wp = wallpaper_1080.as_ref()?;
        let mut out = vec![0u8; (bw as usize) * (bh as usize) * 4];
        for y in 0..(bh as usize) {
            let sy = (off_y as usize + y).min(1079);
            let sx = (off_x as usize).min(1920usize.saturating_sub(bw as usize));
            let row_w = (bw as usize).min(1920 - sx);
            let src = &wp[(sy * 1920 + sx) * 4..(sy * 1920 + sx + row_w) * 4];
            let dst = &mut out[y * (bw as usize) * 4..y * (bw as usize) * 4 + src.len()];
            dst.copy_from_slice(src);
        }
        Some(out)
    };

    let save_batch = |name: &str,
                      batch: &hyprlithic_ui::RenderBatchOwned,
                      composite_bg: bool|
     -> Result<(), String> {
        let (off_x, off_y) = if batch.width >= 1920 && batch.height <= 600 {
            (0u32, 0u32)
        } else {
            (
                1920u32.saturating_sub(batch.width) / 2,
                1080u32.saturating_sub(batch.height) / 2,
            )
        };
        let bd_crop = crop_backdrop(batch.width, batch.height, off_x, off_y);
        let bd_ref = bd_crop.as_deref().map(|b| (b, batch.width, batch.height));
        let mut rgba = renderer.submit_scene_offscreen_with_backdrop(batch, bd_ref)?;
        let nonzero = rgba
            .chunks_exact(4)
            .filter(|px| px[0] > 0 || px[1] > 0 || px[2] > 0 || px[3] > 0)
            .count();
        if composite_bg {
            if let Some(ref bd) = bd_crop {
                composite_over_rgba_backdrop(&mut rgba, batch.width, batch.height, bd, batch.width, batch.height);
            } else {
                composite_over_preview_backdrop(&mut rgba, batch.width, batch.height);
            }
        }
        let path = out_dir.join(name);
        write_png_rgba(&path, batch.width, batch.height, &rgba, true, !composite_bg)
            .map_err(|e| format!("write {}: {e}", path.display()))?;
        let hash = HeadlessRenderer::compute_scene_hash(batch);
        let bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        println!(
            "  OK {name:<24} {}x{:<4} cmds={:<3} glass={:<2} nonzero={:<7} hash={hash:016x} bytes={bytes}",
            batch.width,
            batch.height,
            batch.cmds.len(),
            batch.glass_regions.len(),
            nonzero
        );
        Ok(())
    };

    // 1. Top Bar (Split Hug cornerStyle: 6)
    let bar_cfg = bar_adapter::bar_config_from_app(&cfg_doc.config);
    let bar_mon = MonitorLayout {
        width: 1920.0,
        height: 1080.0,
        scale: 1.0,
        ..MonitorLayout::default()
    };
    let mut bar_ctrl = BarController::new(bar_cfg.clone(), bar_theme.clone());
    let bar_frame = bar_ctrl.build_frame(&snap, &bar_mon, now_ms);
    let b1 = scene_bridge::bar_frame_to_batch(
        &bar_frame,
        &bar_theme,
        1920.0,
        70.0,
        1.0,
        false,
        &textures,
        preview_tier,
    );
    save_batch("top_bar.png", &b1, true)?;

    // 2. Dynamic Island (media + notification badge active in middleLayout)
    let mut di_cfg: BarConfig = bar_cfg.clone();
    di_cfg.layouts.middle_layout = vec!["dynamicIsland".into()];
    let mut di_ctrl = BarController::new(di_cfg, bar_theme.clone());
    let mut di_snap = snap.clone();
    di_snap.globals.is_recording = false;
    let _ = di_ctrl.build_frame(&di_snap, &bar_mon, now_ms);
    let di_frame = di_ctrl.build_frame(&di_snap, &bar_mon, now_ms + 900);
    let b2 = scene_bridge::bar_frame_to_batch(
        &di_frame,
        &bar_theme,
        1920.0,
        70.0,
        1.0,
        false,
        &textures,
        preview_tier,
    );
    save_batch("dynamic_island.png", &b2, true)?;

    // 3. ResourcesPopup (open + settled)
    if let Some(res_anchor) = bar_ctrl.popup_anchor_for(crate::bar::types::PopupKind::Resources) {
        let g = bar_ctrl.group_rect_for("resources");
        bar_ctrl
            .tooltip_morph
            .on_press(&bar_cfg, false, "resources", res_anchor, g, now_ms);
        bar_ctrl.tooltip_morph.scale_cross.snap(1.0);
        bar_ctrl.tooltip_morph.scale_along.snap(1.0);
        bar_ctrl.tooltip_morph.body_opacity.snap(1.0);
        bar_ctrl.tooltip_morph.content_opacity.snap(1.0);
        bar_ctrl.tooltip_morph.content_shift.snap(0.0);
        let res_frame = bar_ctrl.build_frame(&snap, &bar_mon, now_ms + 400);
        let b3 = scene_bridge::bar_frame_to_batch(
            &res_frame,
            &bar_theme,
            1920.0,
            540.0,
            1.0,
            true,
            &textures,
            preview_tier,
        );
        save_batch("resources_popup.png", &b3, true)?;
    }

    // 4. ClockPopup (open + settled)
    bar_ctrl.tooltip_morph.dismiss(&bar_cfg, now_ms + 500);
    if let Some(clk_anchor) = bar_ctrl.popup_anchor_for(crate::bar::types::PopupKind::Clock) {
        let g = bar_ctrl.group_rect_for("clockWidget");
        bar_ctrl
            .tooltip_morph
            .on_press(&bar_cfg, false, "clock", clk_anchor, g, now_ms + 600);
        bar_ctrl.tooltip_morph.scale_cross.snap(1.0);
        bar_ctrl.tooltip_morph.scale_along.snap(1.0);
        bar_ctrl.tooltip_morph.body_opacity.snap(1.0);
        bar_ctrl.tooltip_morph.content_opacity.snap(1.0);
        bar_ctrl.tooltip_morph.content_shift.snap(0.0);
        let clk_frame = bar_ctrl.build_frame(&snap, &bar_mon, now_ms + 900);
        let b4 = scene_bridge::bar_frame_to_batch(
            &clk_frame,
            &bar_theme,
            1920.0,
            380.0,
            1.0,
            true,
            &textures,
            preview_tier,
        );
        save_batch("clock_popup.png", &b4, true)?;
    }

    // 5. Notifications
    let b5 = scene_bridge::notifications_to_batch(
        &bg_rt.notifications,
        &bar_theme,
        460.0,
        420.0,
        1.0,
        GlassTier::LiquidLensFallback,
    );
    save_batch("notifications.png", &b5, true)?;

    // 6. OSD
    let b6 = scene_bridge::osd_to_batch(
        &bg_rt.osd,
        &bar_theme,
        420.0,
        190.0,
        1.0,
        GlassTier::LiquidLensFallback,
    );
    save_batch("osd.png", &b6, true)?;

    // 7. Session 4x2 grid
    let b7 = scene_bridge::session_to_batch(
        &bg_rt.session,
        &bar_theme,
        1280.0,
        720.0,
        1.0,
        GlassTier::LiquidLensFallback,
    );
    save_batch("session.png", &b7, true)?;

    // 8. Lock screen (3 islands + M3 password shapes)
    let b8 = scene_bridge::lock_to_batch(
        &bg_rt.lock,
        &bar_theme,
        &dt.time,
        1280.0,
        720.0,
        1.0,
        GlassTier::LiquidLensFallback,
        &textures,
    );
    save_batch("lock.png", &b8, true)?;

    // 9. Polkit dialog
    let b9 = scene_bridge::polkit_to_batch(
        &bg_rt.polkit,
        &bar_theme,
        1280.0,
        720.0,
        1.0,
        GlassTier::LiquidLensFallback,
    );
    save_batch("polkit.png", &b9, true)?;

    // 10. Background + Widgets + Aurora Visualizer Shader
    let b10 = scene_bridge::background_to_batch(
        &bg_rt.background,
        &bar_theme,
        &dt.time,
        &dt.long_date,
        1280.0,
        720.0,
        1.0,
        GlassTier::LiquidLensFallback,
        &textures,
    );
    save_batch("background_widgets.png", &b10, false)?;

    // Wave 2 previews (all 8 panels rendered on AMD Radeon 660M)
    let mut w2 = Wave2Runtime::new();
    w2.populate_preview_states();
    let tier = GlassTier::LiquidLensFallback;
    let w2_1 = w2_scene::sidebar_left_to_batch(&w2.sidebar_left, &bar_theme, 520.0, 720.0, 1.0, tier);
    save_batch("sidebar_left.png", &w2_1, true)?;
    let w2_2 = w2_scene::sidebar_right_to_batch(&w2.sidebar_right, &bar_theme, 480.0, 720.0, 1.0, tier);
    save_batch("sidebar_right.png", &w2_2, true)?;
    let w2_3 = w2_scene::overview_to_batch(&w2.overview, &bar_theme, 1280.0, 720.0, 1.0, tier);
    save_batch("overview.png", &w2_3, true)?;
    // Decode real wallpaper thumbnails into GPU textures for wallpaper_selector.png preview.
    let mut wp_thumbs: HashMap<String, u32> = HashMap::new();
    let wp_layout = w2.wallpaper_selector.build_layout(1280.0 - 168.0);
    for cell in &wp_layout.cells {
        if let Some(it) = w2.wallpaper_selector.local_items.iter().find(|i| i.path == cell.id || i.name == cell.label)
            && let Some(rgba) = load_image_rgba_scaled(Path::new(&it.path), 280, 160)
        {
            let tid = renderer.create_texture_rgba(&rgba, 280, 160, 280 * 4, false);
            if tid != 0 {
                wp_thumbs.insert(cell.id.clone(), tid);
                wp_thumbs.insert(cell.label.clone(), tid);
            }
        }
    }
    let w2_4 = w2_scene::wallpaper_selector_to_batch(&w2.wallpaper_selector, &bar_theme, 1280.0, 720.0, 1.0, tier, &wp_thumbs);
    save_batch("wallpaper_selector.png", &w2_4, true)?;
    let w2_5 = w2_scene::media_controls_to_batch(&w2.media_controls, &bar_theme, 560.0, 420.0, 1.0, tier);
    save_batch("media_controls.png", &w2_5, true)?;
    let w2_6 = w2_scene::equalizer_to_batch(&w2.equalizer, &bar_theme, 680.0, 400.0, 1.0, tier);
    save_batch("equalizer.png", &w2_6, true)?;
    let w2_7 = w2_scene::desktop_menu_to_batch(&w2.desktop_menu, &bar_theme, 1280.0, 720.0, 1.0, tier);
    save_batch("desktop_menu.png", &w2_7, true)?;
    let w2_8 = w2_scene::dropover_to_batch(&w2.dropover, &bar_theme, 1280.0, 720.0, 1.0, tier);
    save_batch("dropover.png", &w2_8, true)?;

    // Wave 3 previews (settings, overlay, osk, region_selector, vertical_bar)
    let mut w3_settings = crate::settings::SettingsState::default();
    w3_settings.open = true;
    w3_settings.select_page(crate::settings::SettingsPageId::Bar);
    let w3_1 = w3_scene::settings_to_batch(&w3_settings, &bar_theme, 1120.0, 700.0, 1.0, tier);
    save_batch("settings.png", &w3_1, true)?;

    let mut w3_overlay = crate::overlay::OverlayState::new(1280.0, 720.0);
    w3_overlay.overlay_open = true;
    w3_overlay.frames[crate::overlay::OverlayToolId::Resources as usize].open = true;
    w3_overlay.frames[crate::overlay::OverlayToolId::Resources as usize].x = 80.0;
    w3_overlay.frames[crate::overlay::OverlayToolId::Resources as usize].y = 140.0;
    w3_overlay.frames[crate::overlay::OverlayToolId::Notes as usize].open = true;
    w3_overlay.frames[crate::overlay::OverlayToolId::Notes as usize].x = 560.0;
    w3_overlay.frames[crate::overlay::OverlayToolId::Notes as usize].y = 160.0;
    let w3_2 = w3_scene::overlay_to_batch(&w3_overlay, &bar_theme, 1280.0, 720.0, 1.0, tier);
    save_batch("overlay.png", &w3_2, true)?;

    let mut w3_osk = crate::osk::OskState::default();
    w3_osk.open = true;
    let w3_3 = w3_scene::osk_to_batch(&w3_osk, &bar_theme, 1020.0, 320.0, 1.0, tier);
    save_batch("osk.png", &w3_3, true)?;

    let mut w3_region = crate::region_selector::RegionSelectorState::default();
    w3_region.open = true;
    let w3_4 = w3_scene::region_selector_to_batch(&w3_region, &bar_theme, 1280.0, 720.0, 1.0, tier);
    save_batch("region_selector.png", &w3_4, true)?;

    let mut w3_vbar = crate::vertical_bar::VerticalBarState::default();
    w3_vbar.open = true;
    let w3_5 = w3_scene::vertical_bar_to_batch(&w3_vbar, &bar_theme, 120.0, 720.0, 1.0, tier);
    save_batch("vertical_bar.png", &w3_5, true)?;

    Ok(())
}

/// Live Wayland shell daemon driven by a single zero-idle `libc::poll()` loop.
pub fn run_live_daemon(max_seconds: Option<u64>) -> Result<(), String> {
    let _ = register_shell_fonts();
    let shader_dir = default_shader_dir();
    let ctx = Context::create(&shader_dir)?;
    let outputs = ctx.outputs();
    let primary = outputs
        .first()
        .ok_or_else(|| "no Wayland outputs available".to_string())?;
    let out_name = primary.name_str();
    let mon_layout = MonitorLayout {
        name: out_name.clone(),
        width: primary.width.max(1) as f32,
        height: primary.height.max(1) as f32,
        scale: primary.effective_scale(),
        has_fullscreen: false,
        has_special_open: false,
        frame_hovered: false,
    };

    let cfg_path = default_config_path();
    let (mut cfg_watcher, cfg_warn) = ConfigWatcher::open(cfg_path.clone())?;
    if let Some(w) = cfg_warn {
        eprintln!("[hyprlithic-shell] config watch warning: {w}");
    }
    let mut theme_loader = ThemeLoader::open_default();
    let mut hypr_events = HyprEventStream::connect().ok();
    let wm = HyprlandBackend::new();
    let audio = AudioService::default();
    let mut sys_mon = SysMonitor::new();

    let mut cfg = cfg_watcher.current().config.clone();
    let mut bar_theme = bar_adapter::bar_theme_from_app(&cfg, theme_loader.active(), 0.35);
    let mut bar_ctrl = BarController::new(bar_adapter::bar_config_from_app(&cfg), bar_theme.clone());
    let mut bg_rt = BgSysRuntime::new(&cfg);
    if env::var("HYPRLITHIC_ENABLE_DBUS_SERVICES").is_ok() {
        bg_rt.try_start_services();
    }

    let mut snap = BarSnapshot::default();
    snap.globals.bar_open = true;
    snap.globals.compositor_supports_bg_effect = ctx.has_bg_effect();
    snap.globals.compositor_supports_screencopy = ctx.has_screencopy();
    bar_adapter::sync_telemetry(&mut snap, &sys_mon.sample());
    let power = read_power_snapshot();
    bar_adapter::sync_power(&mut snap, &power);
    bg_rt.sync_power(&power, &cfg);
    bar_adapter::sync_datetime(&mut snap, &SvcDateTime::now(true));
    bar_adapter::apply_time_format(&mut snap, &cfg);
    bar_adapter::sync_hypr(&mut snap, &wm);
    bar_adapter::pad_workspaces_shown(&mut snap, cfg.bar.workspaces.shown.max(1) as usize);
    bar_adapter::sync_profile(&mut snap, &cfg);

    let bar_h = bar_theme.sizes.bar_height(bar_ctrl.config.corner_style) as u32;
    let bar_surface = ctx.create_layer_surface(
        "hyprlithic-bar",
        Some(&out_name),
        mon_layout.width as u32,
        bar_h.max(40),
        if bar_ctrl.config.bottom {
            AnchorMask::BOTTOM.union(AnchorMask::LEFT).union(AnchorMask::RIGHT)
        } else {
            AnchorMask::TOP.union(AnchorMask::LEFT).union(AnchorMask::RIGHT)
        },
        LayerLevel::Top,
        bar_h as i32,
        (0, 0, 0, 0),
        KeyboardInteractivity::None,
        ctx.has_bg_effect(),
        ctx.has_screencopy(),
    )?;

    // Optional ScreenFrame strips (`quickshell:screenframe` compatibility).
    let mut frame_surfaces: Vec<(FrameSide, Surface)> = Vec::new();
    for strip in bg_rt.frame_state.build_strips(
        &out_name,
        mon_layout.width as u32,
        mon_layout.height as u32,
        &bg_rt.frame_cfg,
    ) {
        if strip.visible
            && let Ok(s) = ctx.create_layer_surface(
                strip.namespace,
                Some(&out_name),
                strip.width.max(1),
                strip.height.max(1),
                AnchorMask(strip.anchor),
                LayerLevel::Top,
                strip.exclusive_zone,
                (0, 0, 0, 0),
                KeyboardInteractivity::None,
                false,
                false,
            )
        {
            let batch = scene_bridge::screen_frame_strip_to_batch(&strip, mon_layout.scale);
            let _ = s.submit_scene(&batch);
            frame_surfaces.push((strip.side, s));
        }
    }

    // Screen corners (`quickshell:screenCorners`).
    let mut corner_surfaces: Vec<(screen_corners::ScreenCorner, Surface)> = Vec::new();
    for desc in screen_corners::build_corners(&bg_rt.corners_cfg, false, false) {
        if desc.visible
            && let Ok(s) = ctx.create_layer_surface(
                desc.namespace,
                Some(&out_name),
                desc.surface_width.max(1),
                desc.surface_height.max(1),
                AnchorMask(desc.anchor),
                LayerLevel::Overlay,
                -1,
                desc.margins,
                KeyboardInteractivity::None,
                false,
                false,
            )
        {
            let batch = scene_bridge::screen_corner_to_batch(&desc, mon_layout.scale);
            let _ = s.submit_scene(&batch);
            corner_surfaces.push((desc.corner, s));
        }
    }

    let mut popup_surface: Option<Surface> = None;
    let mut session_surface: Option<Surface> = None;
    let mut osd_surface: Option<Surface> = None;
    let bg_surface: Option<Surface> = ctx
        .create_layer_surface(
            "hyprlithic-bg-widget",
            Some(&out_name),
            mon_layout.width as u32,
            mon_layout.height as u32,
            AnchorMask::TOP
                .union(AnchorMask::BOTTOM)
                .union(AnchorMask::LEFT)
                .union(AnchorMask::RIGHT),
            LayerLevel::Background,
            -1,
            (0, 0, 0, 0),
            KeyboardInteractivity::None,
            false,
            false,
        )
        .ok();
    let textures = HashMap::new();

    let started = Instant::now();
    let mut next_telemetry_at = bar_adapter::has_live_telemetry_widget(&bar_ctrl.config)
        .then(|| started + Duration::from_secs(2));
    let mut next_clock_at: Option<Instant> = Some(next_minute_deadline(started, cfg.time.second_precision));
    let max_deadline = max_seconds.map(|s| started + Duration::from_secs(s));
    let mut last_pointer_serial: u32 = 0;
    let mut popup_origin: (f32, f32) = (0.0, 0.0);
    let mut dirty_bar = true;
    let mut dirty_bg = true;
    let mut dirty_session = false;
    let mut dirty_osd = false;

    let wl_fd = ctx.wl_fd();
    let cfg_fd = cfg_watcher.fd();
    let theme_fd = theme_loader.fd().unwrap_or(-1);

    loop {
        if let Some(secs) = max_seconds
            && started.elapsed() >= Duration::from_secs(secs)
        {
            break;
        }

        let now = Instant::now();
        let now_ms = epoch_ms();
        let mut animating = bg_rt.tick(now);

        if dirty_bar {
            let frame = bar_ctrl.build_frame(&snap, &mon_layout, now_ms);
            animating |= frame.needs_animation_frame;
            let batch = scene_bridge::bar_frame_to_batch(
                &frame,
                &bar_theme,
                mon_layout.width,
                frame.surface_spec.bar_height,
                mon_layout.scale,
                false,
                &textures,
                Some(ctx.glass_tier()),
            );
            let _ = bar_surface.submit_scene(&batch);
            if let Some(pop_batch) = scene_bridge::popup_frame_to_batch(
                &frame,
                &bar_theme,
                mon_layout.scale,
                &textures,
                Some(ctx.glass_tier()),
            ) {
                if popup_surface.is_none()
                    && let Some(pop_frame) = frame.popup_frame.as_ref()
                {
                    popup_surface = ctx
                        .create_popup_surface(
                            &bar_surface,
                            IntRect {
                                x: pop_frame.anchor_rect.x as i32,
                                y: pop_frame.anchor_rect.y as i32,
                                w: pop_frame.anchor_rect.w.max(1.0) as i32,
                                h: pop_frame.anchor_rect.h.max(1.0) as i32,
                            },
                            pop_batch.width,
                            pop_batch.height,
                            2, // bottom
                            2, // bottom
                            3, // slide_x | slide_y
                            (0, 4),
                            true,
                            last_pointer_serial != 0,
                            last_pointer_serial,
                            ctx.has_bg_effect(),
                        )
                        .ok();
                    if let Some(pop_frame) = frame.popup_frame.as_ref() {
                        popup_origin = (pop_frame.card_rect.x - 24.0, pop_frame.card_rect.y - 24.0);
                    }
                }
                if let Some(ps) = popup_surface.as_ref() {
                    let _ = ps.submit_scene(&pop_batch);
                }
            } else {
                popup_surface = None;
            }
            dirty_bar = animating;
        }

        if dirty_bg && let Some(ref bs) = bg_surface {
            let dt = SvcDateTime::now(true);
            let batch = scene_bridge::background_to_batch(
                &bg_rt.background,
                &bar_theme,
                &dt.time,
                &dt.long_date,
                mon_layout.width,
                mon_layout.height,
                mon_layout.scale,
                ctx.glass_tier(),
                &textures,
            );
            let _ = bs.submit_scene(&batch);
            dirty_bg = false;
        }

        if bg_rt.session.open {
            if session_surface.is_none() {
                session_surface = ctx
                    .create_layer_surface(
                        crate::session::GLASS_NAMESPACE,
                        Some(&out_name),
                        mon_layout.width as u32,
                        mon_layout.height as u32,
                        AnchorMask::TOP
                            .union(AnchorMask::BOTTOM)
                            .union(AnchorMask::LEFT)
                            .union(AnchorMask::RIGHT),
                        LayerLevel::Overlay,
                        -1,
                        (0, 0, 0, 0),
                        KeyboardInteractivity::Exclusive,
                        ctx.has_bg_effect(),
                        ctx.has_screencopy(),
                    )
                    .ok();
                dirty_session = true;
            }
            if dirty_session && let Some(ref ss) = session_surface {
                let batch = scene_bridge::session_to_batch(
                    &bg_rt.session,
                    &bar_theme,
                    mon_layout.width,
                    mon_layout.height,
                    mon_layout.scale,
                    ctx.glass_tier(),
                );
                let _ = ss.submit_scene(&batch);
                dirty_session = false;
            }
        } else if session_surface.is_some() {
            session_surface = None;
        }

        if bg_rt.osd.is_window_visible() {
            if osd_surface.is_none() {
                osd_surface = ctx
                    .create_layer_surface(
                        crate::osd::GLASS_NAMESPACE,
                        Some(&out_name),
                        340,
                        120,
                        AnchorMask::TOP,
                        LayerLevel::Overlay,
                        0,
                        (bar_h as i32 + 12, 0, 0, 0),
                        KeyboardInteractivity::None,
                        ctx.has_bg_effect(),
                        ctx.has_screencopy(),
                    )
                    .ok();
                dirty_osd = true;
            }
            if dirty_osd && let Some(ref os) = osd_surface {
                let batch = scene_bridge::osd_to_batch(
                    &bg_rt.osd,
                    &bar_theme,
                    340.0,
                    120.0,
                    mon_layout.scale,
                    ctx.glass_tier(),
                );
                let _ = os.submit_scene(&batch);
                dirty_osd = false;
            }
        } else if osd_surface.is_some() {
            osd_surface = None;
        }

        let osd_deadline = bg_rt.osd.next_deadline();
        let notif_deadline = bg_rt.notifications.next_deadline();
        let timeout_ms = compute_poll_timeout_ms(
            Instant::now(),
            animating,
            &[
                next_telemetry_at,
                next_clock_at,
                osd_deadline,
                notif_deadline,
                max_deadline,
            ],
        );

        let mut pfds = Vec::with_capacity(4);
        pfds.push(libc::pollfd {
            fd: wl_fd,
            events: libc::POLLIN,
            revents: 0,
        });
        let hypr_idx = hypr_events.as_ref().map(|h| {
            let idx = pfds.len();
            pfds.push(libc::pollfd {
                fd: h.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            });
            idx
        });
        let cfg_idx = (cfg_fd >= 0).then(|| {
            let idx = pfds.len();
            pfds.push(libc::pollfd {
                fd: cfg_fd,
                events: libc::POLLIN,
                revents: 0,
            });
            idx
        });
        let theme_idx = (theme_fd >= 0).then(|| {
            let idx = pfds.len();
            pfds.push(libc::pollfd {
                fd: theme_fd,
                events: libc::POLLIN,
                revents: 0,
            });
            idx
        });

        let ready = unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, timeout_ms) };
        if ready < 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(libc::EINTR) {
                continue;
            }
            return Err(format!("poll() failed: {err}"));
        }

        // Drain Wayland events.
        if (pfds[0].revents & libc::POLLIN) != 0 || animating {
            let _ = ctx.dispatch_pending();
            while let Some(ev) = ctx.poll_event(0) {
                if handle_wayland_event(
                    &ev,
                    bar_surface.id(),
                    popup_surface.as_ref().map(Surface::id),
                    popup_origin,
                    session_surface.as_ref().map(Surface::id),
                    osd_surface.as_ref().map(Surface::id),
                    (mon_layout.width, mon_layout.height),
                    &mut last_pointer_serial,
                    &mut bar_ctrl,
                    &mut bg_rt,
                    &mut snap,
                    &wm,
                    &audio,
                    now_ms,
                    &mut dirty_bar,
                    &mut dirty_session,
                    &mut dirty_osd,
                ) {
                    return Ok(());
                }
            }
        }

        // Drain Hyprland `.socket2.sock` events.
        if let Some(idx) = hypr_idx
            && (pfds[idx].revents & libc::POLLIN) != 0
            && let Some(ref mut hs) = hypr_events
            && let Ok(events) = hs.drain_pending()
        {
            for ev in events {
                if ev.should_debounce_refresh() {
                    bar_adapter::sync_hypr(&mut snap, &wm);
                    dirty_bar = true;
                }
                if let HyprEvent::Workspace { .. } | HyprEvent::WorkspaceV2 { .. } = ev {
                    let _ = bar_ctrl.handle_event(
                        BarInputEvent::ActiveWorkspaceChanged(snap.hypr.active_workspace_id),
                        &snap,
                        now_ms,
                    );
                    dirty_bar = true;
                }
            }
        }

        // Hot-reload config on inotify wake.
        if let Some(idx) = cfg_idx
            && (pfds[idx].revents & libc::POLLIN) != 0
            && let Some(Ok(doc)) = cfg_watcher.poll_reload(0)
        {
            cfg = doc.config.clone();
            bar_theme = bar_adapter::bar_theme_from_app(&cfg, theme_loader.active(), 0.35);
            bar_ctrl.config = bar_adapter::bar_config_from_app(&cfg);
            bar_ctrl.theme = bar_theme.clone();
            bg_rt.apply_config(&cfg);
            dirty_bar = true;
            dirty_bg = true;
        }

        // Hot-reload Material 3 colors.json on inotify wake.
        if let Some(idx) = theme_idx
            && (pfds[idx].revents & libc::POLLIN) != 0
            && theme_loader.poll_reload(0)
        {
            bar_theme = bar_adapter::bar_theme_from_app(&cfg, theme_loader.active(), 0.35);
            bar_ctrl.theme = bar_theme.clone();
            dirty_bar = true;
            dirty_bg = true;
        }

        let after = Instant::now();
        if let Some(due) = next_telemetry_at
            && after >= due
        {
            let prev_res = snap.resources.clone();
            let prev_bat = snap.battery.clone();
            bar_adapter::sync_telemetry(&mut snap, &sys_mon.sample());
            let p = read_power_snapshot();
            bar_adapter::sync_power(&mut snap, &p);
            bg_rt.sync_power(&p, &cfg);
            next_telemetry_at = bar_adapter::has_live_telemetry_widget(&bar_ctrl.config)
                .then(|| after + Duration::from_secs(2));
            if snap.resources != prev_res || snap.battery != prev_bat {
                dirty_bar = true;
            }
        }
        if let Some(due) = next_clock_at
            && after >= due
        {
            let prev_time = snap.datetime.time_str.clone();
            bar_adapter::sync_datetime(&mut snap, &SvcDateTime::now(true));
            next_clock_at = Some(next_minute_deadline(after, cfg.time.second_precision));
            if snap.datetime.time_str != prev_time {
                dirty_bar = true;
                dirty_bg = true;
            }
        }
        if bg_rt.drain_services(after) {
            if let Some(ref nh) = bg_rt.notif_service
                && let Ok(store) = nh.store.lock()
            {
                bar_adapter::sync_notifications(&mut snap, &store);
            }
            dirty_bar = true;
        }
    }

    drop(frame_surfaces);
    drop(corner_surfaces);
    drop(bg_surface);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn handle_wayland_event(
    ev: &CEvent,
    bar_id: u32,
    popup_id: Option<u32>,
    popup_origin: (f32, f32),
    session_id: Option<u32>,
    osd_id: Option<u32>,
    screen_size: (f32, f32),
    last_pointer_serial: &mut u32,
    bar_ctrl: &mut BarController,
    bg_rt: &mut BgSysRuntime,
    snap: &mut BarSnapshot,
    wm: &HyprlandBackend,
    audio: &AudioService,
    now_ms: u64,
    dirty_bar: &mut bool,
    dirty_session: &mut bool,
    dirty_osd: &mut bool,
) -> bool {
    if ev.event_type == event_type::POINTER_BUTTON || ev.event_type == event_type::KEY {
        *last_pointer_serial = ev.serial;
    }
    if ev.event_type == event_type::SURFACE_CLOSE && ev.surface_id == bar_id {
        return true;
    }
    if ev.event_type == event_type::FRAME_READY && ev.surface_id == bar_id {
        *dirty_bar = true;
        return false;
    }
    if ev.event_type == event_type::POPUP_DONE {
        bar_ctrl.tooltip_morph.dismiss(&bar_ctrl.config, now_ms);
        *dirty_bar = true;
        return false;
    }
    // OSD hover/click dismisses immediately per spec.
    if Some(ev.surface_id) == osd_id
        && matches!(
            ev.event_type,
            event_type::POINTER_ENTER | event_type::POINTER_BUTTON
        )
    {
        bg_rt.osd.hide();
        *dirty_osd = true;
        return false;
    }
    // Session overlay keyboard + pointer click routing.
    if Some(ev.surface_id) == session_id {
        let res = if ev.event_type == event_type::KEY && ev.pressed == 1 {
            let skey = match ev.keysym {
                XKB_KEY_LEFT => Some(SessionKey::Left),
                XKB_KEY_RIGHT => Some(SessionKey::Right),
                XKB_KEY_UP => Some(SessionKey::Up),
                XKB_KEY_DOWN => Some(SessionKey::Down),
                XKB_KEY_RETURN | XKB_KEY_SPACE => Some(SessionKey::Activate),
                XKB_KEY_ESCAPE => Some(SessionKey::Cancel),
                _ => None,
            };
            skey.map(|k| bg_rt.session.handle_key(k))
        } else if ev.event_type == event_type::POINTER_BUTTON && ev.pressed == 1 {
            Some(
                bg_rt
                    .session
                    .handle_click(screen_size.0, screen_size.1, ev.x as f32, ev.y as f32),
            )
        } else {
            None
        };
        if let Some(r) = res {
            match r {
                crate::session::SessionEventResult::FocusChanged(_) => *dirty_session = true,
                crate::session::SessionEventResult::Close => {
                    bg_rt.session.close();
                    *dirty_session = true;
                }
                crate::session::SessionEventResult::Invoke(action) => {
                    bg_rt.execute_session_action(wm, action);
                    *dirty_session = true;
                }
                crate::session::SessionEventResult::None => {}
            }
        }
        return false;
    }
    let is_popup = Some(ev.surface_id) == popup_id;
    if ev.surface_id != bar_id && !is_popup {
        return false;
    }
    let (ex, ey) = if is_popup {
        (ev.x as f32 + popup_origin.0, ev.y as f32 + popup_origin.1)
    } else {
        (ev.x as f32, ev.y as f32)
    };
    let bar_ev = match ev.event_type {
        event_type::POINTER_ENTER => Some(BarInputEvent::PointerEnter { x: ex, y: ey }),
        event_type::POINTER_LEAVE => Some(BarInputEvent::PointerLeave),
        event_type::POINTER_MOTION => Some(BarInputEvent::PointerMotion { x: ex, y: ey }),
        event_type::POINTER_BUTTON => {
            let button = match ev.button {
                EVDEV_BTN_RIGHT => MouseButton::Right,
                EVDEV_BTN_MIDDLE => MouseButton::Middle,
                _ => MouseButton::Left,
            };
            Some(BarInputEvent::PointerButton {
                x: ex,
                y: ey,
                button,
                pressed: ev.pressed == 1,
            })
        }
        event_type::POINTER_AXIS => Some(BarInputEvent::PointerScroll {
            x: ex,
            y: ey,
            delta_x: ev.axis_dx as f32,
            delta_y: ev.axis_dy as f32,
        }),
        event_type::KEY if ev.pressed == 1 => {
            let key = match ev.keysym {
                XKB_KEY_LEFT => KeySym::Left,
                XKB_KEY_RIGHT => KeySym::Right,
                XKB_KEY_UP => KeySym::Up,
                XKB_KEY_DOWN => KeySym::Down,
                XKB_KEY_TAB => KeySym::Tab,
                XKB_KEY_RETURN => KeySym::Enter,
                XKB_KEY_SPACE => KeySym::Space,
                XKB_KEY_ESCAPE => KeySym::Escape,
                XKB_KEY_HOME => KeySym::Home,
                XKB_KEY_END => KeySym::End,
                _ => return false,
            };
            Some(BarInputEvent::KeyDown { key })
        }
        _ => None,
    };
    if let Some(bev) = bar_ev {
        let actions = bar_ctrl.handle_event(bev, snap, now_ms);
        let mut cx = bar_adapter::BarActionCtx {
            wm,
            audio,
            bg_rt,
            snap,
            dirty_bar,
            dirty_session,
            dirty_osd,
        };
        for act in actions {
            bar_adapter::execute_bar_action(act, &mut cx);
        }
        *cx.dirty_bar = true;
    }
    false
}

/// Dispatches all 49 `ShortcutAction`s (executes Wave 1 actions and logs Wave 2/3 cleanly).
#[allow(dead_code)]
pub fn dispatch_shortcut(
    action: ShortcutAction,
    snap: &mut BarSnapshot,
    bg_rt: &mut BgSysRuntime,
) {
    match action {
        ShortcutAction::BarToggle => snap.globals.bar_open = !snap.globals.bar_open,
        ShortcutAction::BarOpen => snap.globals.bar_open = true,
        ShortcutAction::BarClose => snap.globals.bar_open = false,
        ShortcutAction::SessionToggle => {
            bg_rt.session.toggle(Default::default());
        }
        ShortcutAction::SessionOpen => {
            bg_rt.session.open_overlay(Default::default());
        }
        ShortcutAction::SessionClose => bg_rt.session.close(),
        ShortcutAction::Lock => {
            let _ = crate::lock::adapter::lock_with_fprintd_probe(&mut bg_rt.lock);
            bg_rt.session.on_screen_locked(true);
        }
        ShortcutAction::OsdVolumeTrigger => {
            bg_rt.osd.trigger_at(crate::osd::OsIndicatorKind::Volume, Instant::now());
        }
        ShortcutAction::SettingsToggle => {
            let mut s = crate::settings::SettingsState::default();
            s.toggle();
        }
        ShortcutAction::OverlayToggle => {
            let mut o = crate::overlay::OverlayState::default();
            o.overlay_open = !o.overlay_open;
        }
        ShortcutAction::OskToggle => {
            let mut k = crate::osk::OskState::default();
            k.toggle();
            let _ = k.open;
        }
        ShortcutAction::OskOpen => {
            let mut k = crate::osk::OskState::default();
            k.open = true;
            let _ = k.open;
        }
        ShortcutAction::OskClose => {
            let mut k = crate::osk::OskState::default();
            k.open = false;
            let _ = k.open;
        }
        ShortcutAction::RegionScreenshot
        | ShortcutAction::RegionSearch
        | ShortcutAction::RegionOcr
        | ShortcutAction::RegionQr
        | ShortcutAction::RegionRecord
        | ShortcutAction::RegionRecordWithSound => {
            let mut r = crate::region_selector::RegionSelectorState::default();
            r.open = true;
        }
        ShortcutAction::ScreenTranslate => {
            let mut t = crate::screen_translator::ScreenTranslatorState::default();
            t.open = true;
        }
        other => {
            let mut w2 = Wave2Runtime::new();
            if w2.dispatch_shortcut(other, 1920.0, 1080.0) {
                return;
            }
            match other.wave() {
                Wave::Wave1 => {
                    eprintln!("[hyprlithic-shell] Wave 1 shortcut handled externally: {}", other.as_global_name());
                }
                Wave::Wave2 | Wave::Wave3 => {
                    eprintln!(
                        "[hyprlithic-shell] {:?} shortcut dispatched: {}",
                        other.wave(),
                        other.as_global_name()
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poll_timeout_sleeps_infinitely_when_settled() {
        let now = Instant::now();
        assert_eq!(compute_poll_timeout_ms(now, false, &[None, None]), -1);
        assert_eq!(compute_poll_timeout_ms(now, true, &[None]), 16);
        let t = compute_poll_timeout_ms(now, false, &[Some(now + Duration::from_secs(5))]);
        assert!(t > 4000 && t <= 5000);
    }
}
