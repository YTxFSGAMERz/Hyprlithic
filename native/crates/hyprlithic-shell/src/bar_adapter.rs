//! Adapter bridging real live config, theme, Hyprland, system telemetry, and services into
//! `bar::BarController` and executing emitted `bar::BarAction`s.

#![allow(dead_code)]

use crate::bar::config_theme::{
    AppearanceConfig as BarAppearanceConfig, BarAiUsageConfig, BarAutoHideConfig,
    BarBatteryConfig, BarConfig, BarDividerConfig, BarDynamicIslandConfig, BarLayoutsConfig,
    BarMediaConfig, BarResourcesConfig, BarTheme, BarTooltipsConfig, BarUtilButtonsConfig,
    BarWeatherConfig, BarWorkspacesConfig, BatteryStyle, BorderlessMode, CornerStyle,
    DividerStyle, GlassConfig as BarGlassConfig, M3Palette, ResourceStyle, TooltipStyle,
    VisualizerStyle, WidgetStyleOverride, WorkspaceIndicatorStyle, WorkspaceStyle,
};
use crate::bar::snapshot::{
    AiProviderUsage, AiSessionInfo, BarSnapshot, BatterySnapshot, NotificationItem,
    PeripheralBatteryDevice, PowerProfile, TrayItemSnapshot, TrayMenuNode, TrayToggleType,
    WorkspaceEntry,
};
use crate::bar::types::{BarAction, Rgba as BarRgba};
use hyprlithic_config::Config;
use hyprlithic_hypr::{HyprlandBackend, WmBackend};
use hyprlithic_ipc::TelemetrySnapshot;
use hyprlithic_services::audio::AudioService;
use hyprlithic_services::battery::PowerSnapshot;
use hyprlithic_services::datetime::DateTimeSnapshot as SvcDateTime;
use hyprlithic_services::live_wallpaper::LiveWallpaperState;
use hyprlithic_services::notifications::NotificationStore;
use hyprlithic_services::tray::{DBusMenuItem, DBusMenuToggleState, DBusMenuToggleType, TrayStore};
use hyprlithic_services::updates::UpdatesState;
use hyprlithic_services::weather::WeatherData;
use hyprlithic_sys::reclaim::{ReclaimMode, run_reclaim};
use hyprlithic_theme::{M3Colors, Rgba as ThemeRgba};
use std::env;
use std::process::{Command, Stdio};

#[inline]
fn to_bar_rgba(c: ThemeRgba) -> BarRgba {
    BarRgba::new(c.r as f32, c.g as f32, c.b as f32, c.a as f32)
}

/// Converts `hyprlithic_theme::M3Colors` into `bar::M3Palette`.
pub fn m3_palette_from_theme(m: &M3Colors) -> M3Palette {
    M3Palette {
        darkmode: m.darkmode,
        background: to_bar_rgba(m.m3background),
        on_background: to_bar_rgba(m.m3on_background),
        surface: to_bar_rgba(m.m3surface),
        surface_container_low: to_bar_rgba(m.m3surface_container_low),
        surface_container: to_bar_rgba(m.m3surface_container),
        surface_container_high: to_bar_rgba(m.m3surface_container_high),
        surface_container_highest: to_bar_rgba(m.m3surface_container_highest),
        on_surface: to_bar_rgba(m.m3on_surface),
        on_surface_variant: to_bar_rgba(m.m3on_surface_variant),
        inverse_surface: to_bar_rgba(m.m3inverse_surface),
        inverse_on_surface: to_bar_rgba(m.m3inverse_on_surface),
        outline: to_bar_rgba(m.m3outline),
        outline_variant: to_bar_rgba(m.m3outline_variant),
        shadow: to_bar_rgba(m.m3shadow),
        scrim: to_bar_rgba(m.m3scrim),
        primary: to_bar_rgba(m.m3primary),
        on_primary: to_bar_rgba(m.m3on_primary),
        primary_container: to_bar_rgba(m.m3primary_container),
        on_primary_container: to_bar_rgba(m.m3on_primary_container),
        secondary: to_bar_rgba(m.m3secondary),
        on_secondary: to_bar_rgba(m.m3on_secondary),
        secondary_container: to_bar_rgba(m.m3secondary_container),
        on_secondary_container: to_bar_rgba(m.m3on_secondary_container),
        tertiary: to_bar_rgba(m.m3tertiary),
        on_tertiary: to_bar_rgba(m.m3on_tertiary),
        tertiary_container: to_bar_rgba(m.m3tertiary_container),
        on_tertiary_container: to_bar_rgba(m.m3on_tertiary_container),
        error: to_bar_rgba(m.m3error),
        on_error: to_bar_rgba(m.m3on_error),
        error_container: to_bar_rgba(m.m3error_container),
        on_error_container: to_bar_rgba(m.m3on_error_container),
        success: to_bar_rgba(m.m3success),
        on_success: to_bar_rgba(m.m3on_success),
    }
}

/// Converts `hyprlithic_config::Config` into `bar::BarConfig`.
pub fn bar_config_from_app(cfg: &Config) -> BarConfig {
    let b = &cfg.bar;
    let a = &cfg.appearance;
    let g = &cfg.background.widgets.glass;

    let battery_style = match b.battery.style.trim().to_ascii_lowercase().as_str() {
        "ring" => BatteryStyle::Ring,
        "icon" => BatteryStyle::Icon,
        "number" => BatteryStyle::Number,
        "ios" => BatteryStyle::Ios,
        "macos" => BatteryStyle::Macos,
        "windows" => BatteryStyle::Windows,
        _ => BatteryStyle::Bar,
    };
    let divider_style = match b.divider.style.trim().to_ascii_lowercase().as_str() {
        "dot" => DividerStyle::Dot,
        "space" => DividerStyle::Space,
        _ => DividerStyle::Rect,
    };
    let vis_style = match b.dynamic_island.visualizer_style.trim().to_ascii_lowercase().as_str() {
        "wave" => VisualizerStyle::Wave,
        "none" => VisualizerStyle::None,
        _ => VisualizerStyle::Dots,
    };
    let res_style = match b.resources.style.trim().to_ascii_lowercase().as_str() {
        "outline" => ResourceStyle::Outline,
        "text" => ResourceStyle::Text,
        _ => ResourceStyle::Filled,
    };
    let tooltip_style = if b.tooltips.style.eq_ignore_ascii_case("default") {
        TooltipStyle::Default
    } else {
        TooltipStyle::Morph
    };
    let ws_style = match b.workspaces.style.trim().to_ascii_lowercase().as_str() {
        "gnome" => WorkspaceStyle::Gnome,
        "dots" => WorkspaceStyle::Dots,
        "ticks" => WorkspaceStyle::Ticks,
        _ => WorkspaceStyle::Default,
    };
    let ws_ind = if b.workspaces.indicator_style.eq_ignore_ascii_case("icon") {
        WorkspaceIndicatorStyle::Icon
    } else {
        WorkspaceIndicatorStyle::Dot
    };

    BarConfig {
        ai_usage: BarAiUsageConfig {
            claude_enabled: b.ai_usage.claude_enabled,
            codex_enabled: b.ai_usage.codex_enabled,
            token_limit: b.ai_usage.token_limit,
            update_interval_s: b.ai_usage.update_interval,
        },
        auto_hide: BarAutoHideConfig {
            enable: b.auto_hide.enable,
            hover_region_width: b.auto_hide.hover_region_width as f32,
            push_windows: b.auto_hide.push_windows,
            show_when_pressing_super_enable: b.auto_hide.show_when_pressing_super.enable,
            show_when_pressing_super_delay_ms: b.auto_hide.show_when_pressing_super.delay,
        },
        battery: BarBatteryConfig {
            show_charging: b.battery.show_charging,
            show_percentage: b.battery.show_percentage,
            style: battery_style,
        },
        borderless: BorderlessMode::from_str_lossy(&b.borderless),
        bottom: b.bottom,
        center_only_reserve_frame: b.center_only_reserve_frame,
        corner_style: CornerStyle::from_u8(b.corner_style.clamp(0, 6) as u8),
        divider: BarDividerConfig {
            spacing: b.divider.spacing as f32,
            style: divider_style,
        },
        dynamic_island: BarDynamicIslandConfig {
            left_widget: b.dynamic_island.left_widget.clone(),
            right_widget: b.dynamic_island.right_widget.clone(),
            show_media_controls: b.dynamic_island.show_media_controls,
            visualizer_style: vis_style,
        },
        float_style_shadow: b.float_style_shadow,
        follow_frame_color: b.follow_frame_color,
        frame_color: b.frame_color.clone(),
        frame_thickness: b.frame_thickness as f32,
        group_color: b.group_color.clone(),
        notifications_show_unread_count: b.indicators.notifications_show_unread_count,
        layouts: BarLayoutsConfig {
            left_layout: b.layouts.left_layout.clone(),
            middle_layout: b.layouts.middle_layout.clone(),
            right_layout: b.layouts.right_layout.clone(),
        },
        media: BarMediaConfig {
            always_visible: b.media.always_visible,
            max_width: b.media.max_width as f32,
            min_width: b.media.min_width as f32,
            only_title: b.media.only_title,
            preferred_player: b.media.preferred_player.clone(),
            show_lyrics: b.media.show_lyrics,
        },
        resources: BarResourcesConfig {
            always_show_battery: b.resources.always_show_battery,
            always_show_cpu: b.resources.always_show_cpu,
            always_show_cpu_temp: b.resources.always_show_cpu_temp,
            always_show_dgpu: b.resources.always_show_dgpu,
            always_show_disk: b.resources.always_show_disk,
            always_show_igpu: b.resources.always_show_igpu,
            always_show_network: b.resources.always_show_network,
            always_show_ram: b.resources.always_show_ram,
            always_show_swap: b.resources.always_show_swap,
            cpu_warning_threshold: b.resources.cpu_warning_threshold.min(100) as u8,
            memory_warning_threshold: b.resources.memory_warning_threshold.min(100) as u8,
            show_value: b.resources.show_value,
            style: res_style,
            swap_warning_threshold: b.resources.swap_warning_threshold.min(100) as u8,
        },
        screen_list: b.screen_list.clone(),
        show_background: b.show_background,
        show_frame: b.show_frame,
        tooltips: BarTooltipsConfig {
            click_to_show: b.tooltips.click_to_show,
            enable: b.tooltips.enable,
            style: tooltip_style,
        },
        top_left_icon: b.top_left_icon.clone(),
        util_buttons: BarUtilButtonsConfig {
            is_recording: b.util_buttons.is_recording,
            show_color_picker: b.util_buttons.show_color_picker,
            show_dark_mode_toggle: b.util_buttons.show_dark_mode_toggle,
            show_keyboard_toggle: b.util_buttons.show_keyboard_toggle,
            show_mic_toggle: b.util_buttons.show_mic_toggle,
            show_performance_profile_toggle: b.util_buttons.show_performance_profile_toggle,
            show_screen_record: b.util_buttons.show_screen_record,
            show_screen_snip: b.util_buttons.show_screen_snip,
            show_wallpaper_toggle: b.util_buttons.show_wallpaper_toggle,
        },
        verbose: b.verbose,
        vertical: b.vertical,
        weather: BarWeatherConfig {
            city: b.weather.city.clone(),
            enable: b.weather.enable,
            enable_gps: b.weather.enable_gps,
            fetch_interval_min: b.weather.fetch_interval as u32,
            use_uscs: b.weather.use_uscs,
        },
        widget_styles: b
            .widget_styles
            .iter()
            .map(|w| WidgetStyleOverride {
                mode: w.mode.clone(),
                widget: w.widget.clone(),
                color: w.color.clone(),
                border_color: w.border_color.clone(),
                radius: w.radius.map(|v| v as f32),
                padding: w.padding.map(|v| v as f32),
                border_width: w.border_width.map(|v| v as f32),
            })
            .collect(),
        workspaces: BarWorkspacesConfig {
            always_show_numbers: b.workspaces.always_show_numbers,
            indicator_style: ws_ind,
            monochrome_icons: b.workspaces.monochrome_icons,
            number_map: b.workspaces.number_map.clone(),
            show_app_icons: b.workspaces.show_app_icons,
            show_number_delay_ms: b.workspaces.show_number_delay,
            shown: b.workspaces.shown.max(1) as usize,
            style: ws_style,
            use_nerd_font: b.workspaces.use_nerd_font,
        },
        glass: BarGlassConfig {
            enable: g.enable,
            tint: g.tint.clone(),
            tint_strength: g.tint_strength as f32,
            rim_width: g.rim_width as f32,
            pull: g.pull as f32,
            split: g.split as f32,
            haze: g.haze as f32,
            vividness: g.vividness as f32,
            sheen: g.sheen as f32,
        },
        appearance: BarAppearanceConfig {
            extra_background_tint: a.extra_background_tint,
            smart_theme: a.smart_theme,
            theme_mode: a.theme_mode.clone(),
            ui_background: a.ui_background.clone(),
            transparency_enable: a.transparency.enable,
            transparency_automatic: a.transparency.automatic,
            background_transparency: a.transparency.background_transparency as f32,
            content_transparency: a.transparency.content_transparency as f32,
            font_main: a.fonts.main.clone(),
            font_numbers: a.fonts.numbers.clone(),
            font_title: a.fonts.title.clone(),
            font_expressive: a.fonts.expressive.clone(),
            font_icon_nerd: a.fonts.icon_nerd.clone(),
            font_monospace: a.fonts.monospace.clone(),
            font_reading: a.fonts.reading.clone(),
            font_icon_material: "Material Symbols Lite".to_string(),
        },
        time_show_date: cfg.time.show_date,
        tray_monochrome_icons: cfg.tray.monochrome_icons,
        hyprland_gaps_out: 5.0,
        dead_pixel_workaround: false,
        corner_open_bottom: cfg.sidebar_corner_open.bottom,
        corner_open_width: cfg.sidebar_corner_open.corner_region_width as f32,
        corner_open_height: cfg.sidebar_corner_open.corner_region_height as f32,
        distro_icon: "google-gemini-symbolic".into(),
    }
}

pub fn bar_theme_from_app(cfg: &Config, m3: &M3Colors, vibrancy: f32) -> BarTheme {
    let bc = bar_config_from_app(cfg);
    BarTheme::derive(m3_palette_from_theme(m3), &bc.appearance, &bc.glass, vibrancy)
}

/// Syncs live telemetry from `hyprlithic-sys` into `BarSnapshot`.
pub fn sync_telemetry(snap: &mut BarSnapshot, t: &TelemetrySnapshot) {
    snap.resources.ram_used_kb = t.memory.used_kb;
    snap.resources.ram_total_kb = t.memory.total_kb;
    snap.resources.swap_used_kb = t.memory.swap_used_kb;
    snap.resources.swap_total_kb = t.memory.swap_total_kb;
    snap.resources.disk_used_kb = t.disk.used_kb;
    snap.resources.disk_total_kb = t.disk.total_kb;
    snap.resources.cpu_usage = t.cpu.usage_ratio as f32;
    snap.resources.cpu_temp_c = t.cpu.temp_c as f32;
    snap.resources.cpu_ghz = t.cpu.cur_ghz as f32;
    snap.resources.igpu_available = t.igpu.available;
    snap.resources.igpu_usage = t.igpu.usage_ratio as f32;
    snap.resources.igpu_temp_c = t.igpu.temp_c as f32;
    snap.resources.igpu_mem_used_mb = t.igpu.mem_used_mib as f32;
    snap.resources.igpu_mem_total_mb = t.igpu.mem_total_mib as f32;
    snap.resources.dgpu_available = t.dgpu.available;
    snap.resources.dgpu_suspended = t.dgpu.suspended;
    snap.resources.dgpu_usage = t.dgpu.usage_ratio as f32;
    snap.resources.dgpu_temp_c = t.dgpu.temp_c as f32;
    snap.resources.dgpu_mem_used_mb = t.dgpu.mem_used_mib as f32;
    snap.resources.dgpu_mem_total_mb = t.dgpu.mem_total_mib as f32;
    snap.resources.net_usage_ratio = t.network.usage_ratio as f32;
    snap.resources.net_down_bps = t.network.down_bps;
    snap.resources.net_up_bps = t.network.up_bps;
    snap.resources.net_total_bps = t.network.total_bps;

    // Fallback battery values from TelemetrySnapshot when UPower isn't polled yet.
    if !snap.battery.available && t.battery.available {
        snap.battery.available = true;
        snap.battery.percentage = t.battery.percentage as f32;
        snap.battery.is_charging = t.battery.charging;
        snap.battery.is_plugged_in = t.battery.plugged_in;
        snap.battery.is_full = t.battery.fully_charged;
        snap.battery.is_full_and_charging = t.battery.fully_charged && t.battery.charging;
        snap.battery.energy_rate_w = t.battery.energy_rate_w as f32;
        snap.battery.time_to_full_s = t.battery.time_to_full_s;
        snap.battery.time_to_empty_s = t.battery.time_to_empty_s;
        snap.battery.is_low = t.battery.percentage <= 0.20;
        snap.battery.is_critical = t.battery.percentage <= 0.05;
    }
}

/// Syncs `PowerSnapshot` from `hyprlithic-services::battery`.
pub fn sync_power(snap: &mut BarSnapshot, p: &PowerSnapshot) {
    let b = &p.battery;
    snap.battery = BatterySnapshot {
        available: b.available,
        percentage: b.percentage as f32,
        charge_state: b.charge_state as u8,
        is_charging: b.is_charging,
        is_plugged_in: b.is_plugged_in,
        is_full: b.is_full,
        is_full_and_charging: b.is_full_and_charging,
        is_low: b.is_low,
        is_critical: b.is_critical,
        energy_rate_w: b.energy_rate_w as f32,
        health_pct: b.health_percent as f32,
        charge_cycles: b.charge_cycles.max(0) as u32,
        time_to_full_s: b.time_to_full_s.max(0) as u64,
        time_to_empty_s: b.time_to_empty_s.max(0) as u64,
        power_profile: PowerProfile::Balanced,
        has_performance_profile: true,
    };
    snap.peripheral_low_batteries = p
        .low_peripherals(20)
        .into_iter()
        .map(|d| PeripheralBatteryDevice {
            name: d.model.clone(),
            icon: match d.kind {
                hyprlithic_services::battery::PeripheralKind::Mouse => "mouse",
                hyprlithic_services::battery::PeripheralKind::Keyboard => "keyboard",
                hyprlithic_services::battery::PeripheralKind::Headset => "headset",
                hyprlithic_services::battery::PeripheralKind::Headphones => "headphones",
                hyprlithic_services::battery::PeripheralKind::GamingInput => "sports_esports",
                hyprlithic_services::battery::PeripheralKind::Touchpad => "touchpad_mouse",
                hyprlithic_services::battery::PeripheralKind::Tablet => "tablet",
                hyprlithic_services::battery::PeripheralKind::Phone => "smartphone",
            }.to_string(),
            percentage: (d.percentage_u8 as f32) / 100.0,
            is_low: true,
        })
        .collect();
}

/// Syncs `HyprlandBackend` workspaces, active window, and XKB layout into `BarSnapshot`.
pub fn sync_hypr(snap: &mut BarSnapshot, wm: &HyprlandBackend) {
    if let Ok(ws_list) = wm.workspaces() {
        let mut entries: Vec<WorkspaceEntry> = ws_list
            .into_iter()
            .filter(|w| w.id > 0)
            .map(|w| WorkspaceEntry {
                id: w.id,
                occupied: w.windows > 0,
                urgent: false,
                is_special: false,
                window_icons: Vec::new(),
            })
            .collect();
        entries.sort_by_key(|e| e.id);
        if !entries.is_empty() {
            snap.hypr.workspaces = entries;
        }
    }
    if let Ok(aw) = wm.active_workspace() {
        snap.hypr.active_workspace_id = aw.id;
    }
    if let Ok(Some(win)) = wm.active_window() {
        snap.hypr.active_window_app_id = win.class;
        snap.hypr.active_window_title = win.title;
    }
    if let Ok(Some(kb)) = wm.active_xkb_layout() {
        snap.hypr.active_xkb_layout = kb.layout_code;
    }
}

/// Ensures `snap.hypr.workspaces` always contains slots `1..=shown` (matching QML `bar.workspaces.shown`).
pub fn pad_workspaces_shown(snap: &mut BarSnapshot, shown: usize) {
    let target = shown.max(1) as i32;
    for id in 1..=target {
        if !snap.hypr.workspaces.iter().any(|w| w.id == id) {
            snap.hypr.workspaces.push(WorkspaceEntry {
                id,
                occupied: false,
                urgent: false,
                is_special: false,
                window_icons: Vec::new(),
            });
        }
    }
    snap.hypr.workspaces.sort_by_key(|w| w.id);
}

/// Applies Qt-style `time.dateFormat` (e.g. `ddd, dd/MM`) and `time.format` (e.g. `h:mm AP`).
pub fn apply_time_format(snap: &mut BarSnapshot, cfg: &Config) {
    let now_s = if snap.datetime.epoch_s > 0 {
        snap.datetime.epoch_s
    } else {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    };
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        libc::localtime_r(&now_s, &mut tm);
    }
    if !cfg.time.date_format.is_empty() {
        let formatted = format_qt_datetime(&cfg.time.date_format, &tm);
        if !formatted.is_empty() {
            snap.datetime.long_date = formatted;
        }
    }
    if !cfg.time.format.is_empty() {
        let formatted = format_qt_datetime(&cfg.time.format, &tm);
        if !formatted.is_empty() {
            snap.datetime.time_str = formatted;
        }
    }
}

fn format_qt_datetime(pattern: &str, tm: &libc::tm) -> String {
    const DAYS_SHORT: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const DAYS_LONG: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    const MONTHS_SHORT: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    const MONTHS_LONG: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let wday = (tm.tm_wday as usize).min(6);
    let mon = (tm.tm_mon as usize).min(11);
    let day = tm.tm_mday;
    let year = tm.tm_year + 1900;
    let hour24 = tm.tm_hour;
    let hour12 = match hour24 % 12 { 0 => 12, h => h };
    let is_pm = hour24 >= 12;
    let is_12h = pattern.contains("AP") || pattern.contains("ap");
    let display_hour = if is_12h { hour12 } else { hour24 };

    let mut out = String::with_capacity(pattern.len() + 8);
    let chars: Vec<char> = pattern.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let rest: String = chars[i..].iter().collect();
        if rest.starts_with("dddd") { out.push_str(DAYS_LONG[wday]); i += 4; }
        else if rest.starts_with("ddd") { out.push_str(DAYS_SHORT[wday]); i += 3; }
        else if rest.starts_with("dd") { out.push_str(&format!("{day:02}")); i += 2; }
        else if rest.starts_with('d') { out.push_str(&format!("{day}")); i += 1; }
        else if rest.starts_with("MMMM") { out.push_str(MONTHS_LONG[mon]); i += 4; }
        else if rest.starts_with("MMM") { out.push_str(MONTHS_SHORT[mon]); i += 3; }
        else if rest.starts_with("MM") { out.push_str(&format!("{:02}", mon + 1)); i += 2; }
        else if rest.starts_with("yyyy") { out.push_str(&format!("{year:04}")); i += 4; }
        else if rest.starts_with("yy") { out.push_str(&format!("{:02}", year % 100)); i += 2; }
        else if rest.starts_with("HH") { out.push_str(&format!("{hour24:02}")); i += 2; }
        else if rest.starts_with("hh") { out.push_str(&format!("{display_hour:02}")); i += 2; }
        else if rest.starts_with('h') || rest.starts_with('H') { out.push_str(&format!("{display_hour}")); i += 1; }
        else if rest.starts_with("mm") { out.push_str(&format!("{:02}", tm.tm_min)); i += 2; }
        else if rest.starts_with("ss") { out.push_str(&format!("{:02}", tm.tm_sec)); i += 2; }
        else if rest.starts_with("AP") { out.push_str(if is_pm { "PM" } else { "AM" }); i += 2; }
        else if rest.starts_with("ap") { out.push_str(if is_pm { "pm" } else { "am" }); i += 2; }
        else { out.push(chars[i]); i += 1; }
    }
    out
}

pub fn sync_datetime(snap: &mut BarSnapshot, dt: &SvcDateTime) {
    snap.datetime.time_str = dt.time.clone();
    snap.datetime.short_date = dt.short_date.clone();
    snap.datetime.long_date = dt.long_date.clone();
    snap.datetime.uptime = dt.uptime.clone();
    let now_s = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    snap.datetime.epoch_s = now_s;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        libc::localtime_r(&now_s, &mut tm);
    }
    const MONTHS: [&str; 12] = [
        "January", "February", "March", "April", "May", "June",
        "July", "August", "September", "October", "November", "December",
    ];
    const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    snap.datetime.month_name = MONTHS[(tm.tm_mon as usize).min(11)].to_string();
    snap.datetime.year = tm.tm_year + 1900;
    let days_from_mon = ((tm.tm_wday + 6) % 7) as i64;
    let mut week = Vec::with_capacity(7);
    for i in 0..7i64 {
        let ts = now_s + (i - days_from_mon) * 86_400;
        let mut dtm: libc::tm = unsafe { std::mem::zeroed() };
        unsafe {
            libc::localtime_r(&ts, &mut dtm);
        }
        week.push(crate::bar::snapshot::CalendarDay {
            weekday_short: WEEKDAYS[i as usize].to_string(),
            day_num: dtm.tm_mday.max(1) as u8,
            is_today: i == days_from_mon,
        });
    }
    snap.datetime.week_days = week;
}

pub fn sync_notifications(snap: &mut BarSnapshot, store: &NotificationStore) {
    snap.notifications.unread = store.unread_count();
    snap.notifications.popups = store
        .popup_list()
        .into_iter()
        .map(|r| NotificationItem {
            id: r.id,
            app_icon: r.app_icon.clone(),
            summary: r.summary.clone(),
            body: r.body.clone(),
        })
        .collect();
}

#[allow(dead_code)]
fn map_menu_item(it: &DBusMenuItem) -> TrayMenuNode {
    TrayMenuNode {
        id: it.id,
        label: it.label.clone(),
        icon: it.icon_name.clone(),
        enabled: it.enabled,
        is_separator: it.is_separator,
        toggle_type: match it.toggle_type {
            DBusMenuToggleType::Checkmark => Some(TrayToggleType::Checkmark),
            DBusMenuToggleType::Radio => Some(TrayToggleType::Radio),
            DBusMenuToggleType::None => None,
        },
        checked: it.toggle_state == DBusMenuToggleState::Checked,
        children: it.children.iter().map(map_menu_item).collect(),
    }
}

pub fn sync_tray(snap: &mut BarSnapshot, store: &TrayStore) {
    let mut items = Vec::new();
    for it in store.pinned_items() {
        items.push(TrayItemSnapshot {
            id: it.id.clone(),
            title: it.title.clone(),
            tooltip: it.tooltip.title.clone(),
            icon: it.icon_name.clone(),
            pinned: true,
            menu: Vec::new(),
            icon_rgba: None,
            texture_id: None,
        });
    }
    for it in store.unpinned_items() {
        items.push(TrayItemSnapshot {
            id: it.id.clone(),
            title: it.title.clone(),
            tooltip: it.tooltip.title.clone(),
            icon: it.icon_name.clone(),
            pinned: false,
            menu: Vec::new(),
            icon_rgba: None,
            texture_id: None,
        });
    }
    snap.tray_items = items;
}

pub fn sync_weather(snap: &mut BarSnapshot, w: &WeatherData) {
    snap.weather.city = w.city.clone();
    snap.weather.temp = w.temp.clone();
    snap.weather.temp_feels_like = w.temp_feels_like.clone();
    snap.weather.description = w.description.clone();
    snap.weather.sunrise = w.sunrise.clone();
    snap.weather.sunset = w.sunset.clone();
    snap.weather.wind = w.wind.clone();
    snap.weather.precipitation = w.precip.clone();
    snap.weather.humidity = w.humidity.clone();
    snap.weather.visibility = w.visib.clone();
    snap.weather.pressure = w.press.clone();
}

pub fn sync_updates(snap: &mut BarSnapshot, u: &UpdatesState) {
    snap.updates.count = u.count as usize;
    snap.updates.checking = u.checking;
    snap.updates.error = u.last_error.is_some();
}

pub fn sync_live_wallpaper(snap: &mut BarSnapshot, l: &LiveWallpaperState) {
    snap.live_wallpaper.active = l.available;
    snap.live_wallpaper.paused = l.paused;
}

pub fn sync_profile(snap: &mut BarSnapshot, cfg: &Config) {
    let home = env::var("HOME").unwrap_or_else(|_| "/home/user".into());
    let user = env::var("USER").unwrap_or_else(|_| "user".into());
    snap.profile.home_dir = home;
    snap.profile.user_name = user.clone();
    snap.profile.display_name = if cfg.profile.display_name.is_empty() {
        user
    } else {
        cfg.profile.display_name.clone()
    };
    snap.profile.description_text = cfg.profile.description_text.clone();
    snap.profile.avatar_picture = cfg.profile.avatar_picture.clone();
}

/// Mutable runtime references passed when dispatching Wave 1 `BarAction`s.
pub struct BarActionCtx<'a> {
    pub wm: &'a HyprlandBackend,
    pub audio: &'a AudioService,
    pub bg_rt: &'a mut crate::bg_adapter::BgSysRuntime,
    pub snap: &'a mut BarSnapshot,
    pub dirty_bar: &'a mut bool,
    pub dirty_session: &'a mut bool,
    pub dirty_osd: &'a mut bool,
}

fn spawn_detached(prog: &str, args: &[&str]) {
    let _ = Command::new(prog)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

/// Executes a `BarAction` emitted by `BarController` using real backends (no shell interpolation).
/// Only Wave 2/3 panel opens remain cleanly deferred logs.
pub fn execute_bar_action(action: BarAction, cx: &mut BarActionCtx<'_>) {
    match action {
        BarAction::SwitchWorkspace(id) => {
            let _ = cx.wm.switch_workspace(id);
            sync_hypr(cx.snap, cx.wm);
            *cx.dirty_bar = true;
        }
        BarAction::SwitchWorkspaceRelative(delta) => {
            let target = if delta >= 0 {
                format!("r+{delta}")
            } else {
                format!("r{delta}")
            };
            let _ = cx.wm.query(&format!("dispatch workspace {target}"));
            sync_hypr(cx.snap, cx.wm);
            *cx.dirty_bar = true;
        }
        BarAction::AdjustVolumeSteps(steps) => {
            let now = std::time::Instant::now();
            for _ in 0..steps.unsigned_abs() {
                if steps > 0 {
                    if let Ok((v, warn)) = cx.audio.increment_volume() {
                        cx.snap.audio.sink_volume = v as f32;
                        if let Some(msg) = warn {
                            cx.bg_rt.osd.trigger_volume_protection(msg, v as f32, now);
                        } else {
                            cx.bg_rt.osd.set_volume(v as f32, cx.snap.audio.sink_muted, now);
                        }
                    }
                } else if let Ok((v, _)) = cx.audio.decrement_volume() {
                    cx.snap.audio.sink_volume = v as f32;
                    cx.bg_rt.osd.set_volume(v as f32, cx.snap.audio.sink_muted, now);
                }
            }
            *cx.dirty_osd = true;
            *cx.dirty_bar = true;
        }
        BarAction::ToggleMicMute => {
            if cx.audio.toggle_mic_mute().is_ok() {
                if let Ok((_, muted)) = cx.audio.get_default_source_volume() {
                    cx.snap.audio.source_muted = muted;
                } else {
                    cx.snap.audio.source_muted = !cx.snap.audio.source_muted;
                }
                *cx.dirty_bar = true;
            }
        }
        BarAction::RunMemReclaim { force, target } => {
            let mode = if force {
                ReclaimMode::Force
            } else {
                ReclaimMode::Auto
            };
            let _ = run_reclaim(mode, &target);
            *cx.dirty_bar = true;
        }
        BarAction::StartScreenSnip => spawn_detached("hyprshot", &["-m", "region"]),
        BarAction::StartColorPicker => spawn_detached("hyprpicker", &["-a"]),
        BarAction::ToggleSessionScreen => {
            cx.bg_rt.session.toggle(Default::default());
            *cx.dirty_session = true;
        }
        BarAction::SessionLock => {
            cx.bg_rt.execute_session_action(cx.wm, crate::session::SessionAction::Lock);
            *cx.dirty_session = true;
        }
        BarAction::SessionSuspend => {
            cx.bg_rt.execute_session_action(cx.wm, crate::session::SessionAction::Sleep);
            *cx.dirty_session = true;
        }
        BarAction::SessionReboot => {
            cx.bg_rt.execute_session_action(cx.wm, crate::session::SessionAction::Reboot);
            *cx.dirty_session = true;
        }
        BarAction::SessionPoweroff => {
            cx.bg_rt.execute_session_action(cx.wm, crate::session::SessionAction::Shutdown);
            *cx.dirty_session = true;
        }
        BarAction::ToggleLiveWallpaper => {
            let next = !cx.snap.live_wallpaper.paused;
            let _ = hyprlithic_services::live_wallpaper::set_all_paused(next);
            cx.snap.live_wallpaper.paused = next;
            *cx.dirty_bar = true;
        }
        BarAction::SetDarkMode(dark) => {
            let scheme = if dark { "prefer-dark" } else { "prefer-light" };
            spawn_detached("gsettings", &["set", "org.gnome.desktop.interface", "color-scheme", scheme]);
        }
        BarAction::CyclePowerProfile => {
            let next = cx.snap.battery.power_profile.next(cx.snap.battery.has_performance_profile);
            let name = match next {
                PowerProfile::PowerSaver => "power-saver",
                PowerProfile::Balanced => "balanced",
                PowerProfile::Performance => "performance",
            };
            spawn_detached("powerprofilesctl", &["set", name]);
            cx.snap.battery.power_profile = next;
            *cx.dirty_bar = true;
        }
        BarAction::MediaPlayPause => spawn_detached("playerctl", &["play-pause"]),
        BarAction::MediaPrevious => spawn_detached("playerctl", &["previous"]),
        BarAction::MediaNext => spawn_detached("playerctl", &["next"]),
        BarAction::FocusNotification(id) => {
            cx.bg_rt.notifications.discard_ids(&[id]);
            if let Some(ref nh) = cx.bg_rt.notif_service
                && let Ok(mut store) = nh.store.lock()
            {
                let _ = store.timeout_notification(id);
                sync_notifications(cx.snap, &store);
            }
            *cx.dirty_bar = true;
        }
        BarAction::TimerToggle(kind) => {
            match kind.as_str() {
                "pomodoro" => cx.snap.timers.pomodoro_running = !cx.snap.timers.pomodoro_running,
                "countdown" => cx.snap.timers.countdown_running = !cx.snap.timers.countdown_running,
                "stopwatch" => cx.snap.timers.stopwatch_running = !cx.snap.timers.stopwatch_running,
                _ => {}
            }
            *cx.dirty_bar = true;
        }
        BarAction::TimerReset(kind) => {
            match kind.as_str() {
                "pomodoro" => {
                    cx.snap.timers.pomodoro_running = false;
                    cx.snap.timers.pomodoro_seconds_left = 0;
                }
                "countdown" => {
                    cx.snap.timers.countdown_running = false;
                    cx.snap.timers.countdown_seconds_left = 0;
                }
                "stopwatch" => {
                    cx.snap.timers.stopwatch_running = false;
                    cx.snap.timers.stopwatch_centiseconds = 0;
                }
                _ => {}
            }
            *cx.dirty_bar = true;
        }
        BarAction::Notify { title, body } => {
            let now = std::time::Instant::now();
            cx.bg_rt.notifications.push(
                crate::notifications::NotificationItem {
                    id: 0,
                    app_name: "Hyprlithic".into(),
                    app_icon: "info".into(),
                    summary: title,
                    body,
                    urgency: crate::notifications::Urgency::Normal,
                    actions: Vec::new(),
                    expire_timeout_ms: -1,
                    transient: true,
                    progress: None,
                    timestamp_ms: cx.snap.datetime.epoch_s.max(0) as u64,
                    popup: true,
                    read: false,
                    copy_feedback_until: None,
                    deadline: None,
                },
                0,
                now,
            );
            *cx.dirty_bar = true;
        }
        deferred => {
            eprintln!("[hyprlithic-shell] deferred Wave 2/3 action: {deferred:?}");
        }
    }
}

/// Populates a live-telemetry-backed snapshot enriched with preview items only when empty,
/// so `--render-preview` PNGs clearly demonstrate every Wave 1 widget state without faking live metrics.
pub fn enrich_preview_snapshot(snap: &mut BarSnapshot) {
    snap.globals.bar_open = true;
    snap.globals.compositor_supports_bg_effect = false;
    snap.globals.compositor_supports_screencopy = true;
    snap.globals.wallpaper_is_light = false;
    if snap.hypr.active_window_title.is_empty() {
        snap.hypr.active_window_app_id = "kitty".into();
        snap.hypr.active_window_title = "Hyprlithic — Native Wayland Shell".into();
    }
    if snap.tray_items.is_empty() {
        snap.tray_items.push(TrayItemSnapshot {
            id: "discord".into(),
            title: "Discord".into(),
            tooltip: "Discord".into(),
            icon: "discord".into(),
            pinned: true,
            menu: Vec::new(),
            icon_rgba: None,
            texture_id: None,
        });
        snap.tray_items.push(TrayItemSnapshot {
            id: "steam".into(),
            title: "Steam".into(),
            tooltip: "Steam".into(),
            icon: "steam".into(),
            pinned: true,
            menu: Vec::new(),
            icon_rgba: None,
            texture_id: None,
        });
    }
    if snap.notifications.popups.is_empty() {
        snap.notifications.unread = 2;
        snap.notifications.popups.push(NotificationItem {
            id: 1,
            app_icon: "chat".into(),
            summary: "Render Engine Ready".into(),
            body: "AMD Radeon 660M · 0 idle CPU wakeups".into(),
        });
    }
    if !snap.media.has_player {
        snap.media.has_player = true;
        snap.media.is_playing = true;
        snap.media.track_title = "Midnight City".into();
        snap.media.track_artist = "M83".into();
        snap.media.position_ratio = 0.42;
        snap.media.can_go_next = true;
        snap.media.can_go_previous = true;
    }
    if snap.weather.temp.is_empty() {
        snap.weather.city = "San Francisco".into();
        snap.weather.temp = "21°C".into();
        snap.weather.temp_feels_like = "20°C".into();
        snap.weather.description = "Clear Sky".into();
        snap.weather.humidity = "54%".into();
        snap.weather.wind = "11 km/h".into();
        snap.weather.visibility = "10 km".into();
        snap.weather.sunrise = "07:14".into();
        snap.weather.sunset = "17:02".into();
    }
    if snap.ai_usage.providers.is_empty() {
        snap.ai_usage.providers.push(AiProviderUsage {
            name: "Claude".into(),
            icon: "spark".into(),
            is_codex: false,
            available: true,
            percentage: 0.34,
            tokens: 340_000,
            token_limit: 1_000_000,
            resets_at_epoch_s: snap.datetime.epoch_s + 3600 * 3,
            weekly_percentage: 0.21,
            weekly_resets_at_epoch_s: snap.datetime.epoch_s + 86400 * 4,
            sessions: vec![AiSessionInfo {
                name: "hyprlithic-shell".into(),
                busy: true,
            }],
        });
    }
    if snap.visualizer_levels.is_empty() {
        snap.visualizer_levels = (0..20)
            .map(|i| ((i as f32 * 0.45).sin().abs() * 0.78 + 0.12).clamp(0.1, 0.95))
            .collect();
    }
    if snap.datetime.month_name.is_empty() {
        snap.datetime.month_name = "December".into();
        snap.datetime.year = 2026;
    }
}

/// Returns `true` when the active bar layout displays live telemetry widgets needing periodic polling.
pub fn has_live_telemetry_widget(cfg: &BarConfig) -> bool {
    let all = cfg
        .layouts
        .left_layout
        .iter()
        .chain(cfg.layouts.middle_layout.iter())
        .chain(cfg.layouts.right_layout.iter());
    for name in all {
        if matches!(
            name.as_str(),
            "resources" | "networkSpeed" | "batteryIndicator" | "systemIcons"
        ) {
            return true;
        }
    }
    false
}
