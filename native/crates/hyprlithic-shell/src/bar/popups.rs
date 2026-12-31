//! All Wave 1 bar popups (zero stubs):
//! - `ClockWidgetPopup` (`340 px`, 7-day strip, `Clover4Leaf` pending todos, uptime)
//! - `ResourcesPopup` (2x4 `150x96` `ResourceCard` grid + `"Free RAM → Swap"` button)
//! - `NetworkSpeedPopup` (`300 px`, connection header, 2 `SpeedCard`s, `GroupedList` IP/MAC/gateway)
//! - `BatteryPopup` (`ClamShell` icon, status/ETA, 2 `160 px` `ResourceCard`s: Health/cycles, Charge rate/Draw)
//! - `BluetoothPopup` (`280 px`, empty state or per-device `ClamShell` cards w/ `%`)
//! - `AiUsagePopup` (Claude Code & Codex, `260 px` `StyledProgressBar`, tokens, sessions, weekly)
//! - `WeatherPopup` + `WeatherCard` (`340 px`, hero `64 px` temp + `92 px` `Sunny` + `SunChip`s + 2x3 grid)
//! - `AvatarPopup` (standalone `372 px`, `radius: 24`, hero `Cookie9Sided`, folder btn, 4-col grid max 3 rows)
//! - `SysTrayOverflowPopup` (`ceil(sqrt(N))`-col grid)
//! - `SysTrayMenu` + `SysTrayMenuEntry` (`radius: 18`, `StackView` submenu stack, Back + Pin/Unpin `36 px`)
//! - `BarGroupStylePopup` (`340 px`, `radius: 23`, 14 swatches, Radius/Padding/BorderWidth sliders, Reset)

#![allow(dead_code)]

use crate::bar::config_theme::{BarConfig, BarTheme};
use crate::bar::shell_layout::{BarGroupStyleEditorState, STYLE_EDITOR_COLORS};
use crate::bar::snapshot::{BarSnapshot, TrayItemSnapshot, TrayMenuNode, TrayToggleType};
use crate::bar::tooltip_morph::emit_popup_value_row;
use crate::bar::types::{
    Corners, DrawNode, HitRegion, HitTarget, IconSpec, MaterialShapeKind, Rect, Rgba,
    StyleSliderField, TextAlign, TextStyle, clamp01, format_bytes, format_duration_hm,
    format_duration_hm_comma, format_kb_as_gb, format_tokens,
};

pub fn cpu_sublabel(snap: &BarSnapshot) -> String {
    let r = &snap.resources;
    let ghz = if r.cpu_ghz > 0.0 { format!("{:.1} GHz", r.cpu_ghz) } else { String::new() };
    let temp = if r.cpu_temp_c > 0.0 { format!("{}°C", r.cpu_temp_c.round() as i32) } else { String::new() };
    match (ghz.is_empty(), temp.is_empty()) {
        (false, false) => format!("{ghz} · {temp}"),
        (false, true) => ghz,
        (true, false) => temp,
        (true, true) => "--".to_string(),
    }
}

pub fn igpu_sublabel(snap: &BarSnapshot) -> String {
    let r = &snap.resources;
    if !r.igpu_available {
        return "Unavailable".to_string();
    }
    let vram = if r.igpu_mem_total_mb > 0.0 {
        if r.igpu_mem_total_mb < 1024.0 {
            format!("{} / {} MB", r.igpu_mem_used_mb.round() as i32, r.igpu_mem_total_mb.round() as i32)
        } else {
            format!("{:.1} / {:.1} GB", r.igpu_mem_used_mb / 1024.0, r.igpu_mem_total_mb / 1024.0)
        }
    } else {
        String::new()
    };
    let temp = if r.igpu_temp_c > 0.0 { format!("{}°C", r.igpu_temp_c.round() as i32) } else { String::new() };
    match (vram.is_empty(), temp.is_empty()) {
        (false, false) => format!("{vram} · {temp}"),
        (false, true) => vram,
        (true, false) => temp,
        (true, true) => "AMD".to_string(),
    }
}

pub fn dgpu_sublabel(snap: &BarSnapshot) -> String {
    let r = &snap.resources;
    if !r.dgpu_available {
        return "Unavailable".to_string();
    }
    if r.dgpu_suspended {
        return "Sleeping".to_string();
    }
    let vram = if r.dgpu_mem_total_mb > 0.0 {
        format!("{:.1} / {:.1} GB", r.dgpu_mem_used_mb / 1024.0, r.dgpu_mem_total_mb / 1024.0)
    } else {
        String::new()
    };
    let temp = if r.dgpu_temp_c > 0.0 { format!("{}°C", r.dgpu_temp_c.round() as i32) } else { String::new() };
    match (vram.is_empty(), temp.is_empty()) {
        (false, false) => format!("{vram} · {temp}"),
        (false, true) => vram,
        (true, false) => temp,
        (true, true) => "--".to_string(),
    }
}

/// Fixed battery sublabel: uses `is_full` / `is_full_and_charging` instead of undefined `isFullyCharged`.
pub fn resources_battery_sublabel(snap: &BarSnapshot) -> String {
    let b = &snap.battery;
    if !b.available {
        return "No battery".to_string();
    }
    let watts = b.energy_rate_w.abs();
    let has_watts = watts > 0.05;
    if b.is_charging {
        let t = format_duration_hm(b.time_to_full_s);
        let time_part = if t.is_empty() { "Charging".to_string() } else { format!("Full in {t}") };
        return if has_watts { format!("{time_part} · +{watts:.1}W in") } else { time_part };
    }
    if b.is_full || b.is_full_and_charging {
        return if b.is_plugged_in { "Full · Plugged in".to_string() } else { "Full".to_string() };
    }
    if b.is_plugged_in {
        return if has_watts { format!("Plugged in · +{watts:.1}W in") } else { "Plugged in".to_string() };
    }
    let t = format_duration_hm(b.time_to_empty_s);
    let time_part = if t.is_empty() { "Discharging".to_string() } else { format!("{t} left") };
    if has_watts { format!("{time_part} · {watts:.1}W out") } else { time_part }
}

#[allow(clippy::too_many_arguments)]
fn emit_resource_card(
    rect: Rect,
    label: &str,
    icon: &str,
    shape: MaterialShapeKind,
    value: f32,
    value_text_override: Option<&str>,
    sublabel: &str,
    sublabel_color: Rgba,
    invert_thresholds: bool,
    neutral_color: bool,
    theme: &BarTheme,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
) {
    nodes.push(DrawNode::RoundedRect { rect, radii: Corners::all(theme.rounding.small), fill: theme.col_surface_container_low, border_width: 0.0, border_color: Rgba::TRANSPARENT });
    let sr = Rect::new(rect.x + 10.0, rect.y + 10.0, 28.0, 28.0);
    nodes.push(DrawNode::MaterialShape { rect: sr, shape, fill: theme.col_primary_container, border_width: 0.0, border_color: Rgba::TRANSPARENT });
    nodes.push(DrawNode::Icon { rect: sr.inset(6.0, 6.0, 6.0, 6.0), spec: IconSpec::new(icon, 16.0, 1.0, theme.col_primary) });

    let val_c = if neutral_color {
        fg
    } else if invert_thresholds {
        if value <= 0.15 { theme.col_error } else if value <= 0.30 { theme.col_tertiary } else { theme.col_primary }
    } else if value > 0.90 {
        theme.col_error
    } else if value > 0.70 {
        theme.col_tertiary
    } else {
        theme.col_primary
    };
    let val_txt = value_text_override
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{}%", (clamp01(value) * 100.0).round() as i32));
    nodes.push(DrawNode::Text {
        rect: Rect::new(sr.right() + 8.0, rect.y + 8.0, rect.right() - sr.right() - 18.0, 18.0),
        text: val_txt,
        style: TextStyle::body(&theme.font_numbers, theme.fonts.large, val_c).weight(700).numeric().align(TextAlign::Right),
    });
    nodes.push(DrawNode::Text {
        rect: Rect::new(sr.right() + 8.0, rect.y + 26.0, rect.right() - sr.right() - 18.0, 14.0),
        text: label.to_string(),
        style: TextStyle::body(&theme.font_main, theme.fonts.smaller, theme.m3.on_surface_variant).align(TextAlign::Right),
    });
    nodes.push(DrawNode::ProgressBar { rect: Rect::new(rect.x + 10.0, rect.y + 52.0, rect.w - 20.0, 6.0), value: clamp01(value), fill: val_c, track: theme.col_surface_container_highest, radius: 3.0 });
    nodes.push(DrawNode::Text { rect: Rect::new(rect.x + 10.0, rect.y + 66.0, rect.w - 20.0, 18.0), text: sublabel.to_string(), style: TextStyle::body(&theme.font_main, theme.fonts.smallest, sublabel_color).elide() });
}

pub fn emit_resources_popup(
    origin: Rect,
    theme: &BarTheme,
    snap: &BarSnapshot,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
    hits: &mut Vec<HitRegion>,
) {
    let r = &snap.resources;
    let b = &snap.battery;
    let cw = 150.0;
    let ch = 96.0;
    let gap = 5.0;
    let cpu_sc = if r.cpu_temp_c > 80.0 { theme.col_error } else if r.cpu_temp_c > 60.0 { theme.col_tertiary } else { fg };
    let igpu_sc = if r.igpu_temp_c > 85.0 { theme.col_error } else if r.igpu_temp_c > 70.0 { theme.col_tertiary } else { fg };
    let dgpu_sc = if !r.dgpu_suspended && r.dgpu_temp_c > 85.0 { theme.col_error } else if !r.dgpu_suspended && r.dgpu_temp_c > 70.0 { theme.col_tertiary } else { fg };
    let cell = |col: usize, row: usize| Rect::new(origin.x + col as f32 * (cw + gap), origin.y + row as f32 * (ch + gap), cw, ch);

    emit_resource_card(cell(0, 0), "RAM", "memory", MaterialShapeKind::Clover4Leaf, r.ram_ratio(), None, &format!("{} / {}", format_kb_as_gb(r.ram_used_kb), format_kb_as_gb(r.ram_total_kb)), fg, false, false, theme, fg, nodes);
    emit_resource_card(cell(1, 0), "Swap", "swap_horiz", MaterialShapeKind::Bun, r.swap_ratio(), None, &format!("{} / {}", format_kb_as_gb(r.swap_used_kb), format_kb_as_gb(r.swap_total_kb)), fg, false, false, theme, fg, nodes);
    emit_resource_card(cell(0, 1), "CPU", "planner_review", MaterialShapeKind::Gem, r.cpu_usage, None, &cpu_sublabel(snap), cpu_sc, false, false, theme, fg, nodes);
    emit_resource_card(cell(1, 1), "Disk", "hard_drive", MaterialShapeKind::Circle, r.disk_ratio(), None, &format!("{} / {}", format_kb_as_gb(r.disk_used_kb), format_kb_as_gb(r.disk_total_kb)), fg, false, false, theme, fg, nodes);
    emit_resource_card(cell(0, 2), "iGPU", "developer_board", MaterialShapeKind::Pill, r.igpu_usage, if r.igpu_available { None } else { Some("--") }, &igpu_sublabel(snap), igpu_sc, false, false, theme, fg, nodes);
    emit_resource_card(cell(1, 2), "dGPU", "videogame_asset", MaterialShapeKind::Cookie4Sided, r.dgpu_usage, if !r.dgpu_available { Some("--") } else if r.dgpu_suspended { Some("zzz") } else { None }, &dgpu_sublabel(snap), dgpu_sc, false, false, theme, fg, nodes);
    let bat_icon = if b.is_charging { "battery_charging_full" } else if b.percentage <= 0.30 { "battery_alert" } else { "battery_full" };
    emit_resource_card(cell(0, 3), "Battery", bat_icon, MaterialShapeKind::Square, if b.available { b.percentage } else { 0.0 }, if b.available { None } else { Some("--") }, &resources_battery_sublabel(snap), fg, b.available, false, theme, fg, nodes);
    emit_resource_card(cell(1, 3), "Network", "speed", MaterialShapeKind::Slanted, r.net_usage_ratio, Some(&format_bytes(r.net_total_bps, "/s")), &format!("↓ {} · ↑ {}", format_bytes(r.net_down_bps, "/s"), format_bytes(r.net_up_bps, "/s")), fg, false, true, theme, fg, nodes);

    let btn_r = Rect::new(origin.x, origin.y + 4.0 * (ch + gap) + 6.0, cw * 2.0 + gap, 32.0);
    let btn_enabled = !r.reclaim_running && r.swap_total_kb > 0;
    nodes.push(DrawNode::RoundedRect { rect: btn_r, radii: Corners::all(16.0), fill: if btn_enabled { theme.col_secondary_container } else { theme.col_surface_container_highest }, border_width: 0.0, border_color: Rgba::TRANSPARENT });
    nodes.push(DrawNode::Text {
        rect: btn_r,
        text: if r.reclaim_running { "Shifting to swap..." } else { "Free RAM → Swap" }.to_string(),
        style: TextStyle::body(&theme.font_main, theme.fonts.small, theme.col_on_secondary_container).weight(500).align(TextAlign::Center),
    });
    if btn_enabled {
        hits.push(HitRegion { rect: btn_r, target: HitTarget::ResourcesReclaimButton, z: 20 });
    }
}

pub fn emit_clock_popup(
    origin: Rect,
    theme: &BarTheme,
    snap: &BarSnapshot,
    fg: Rgba,
    fg_variant: Rgba,
    nodes: &mut Vec<DrawNode>,
) {
    let w = 340.0;
    let top_y = origin.y + 6.0;
    nodes.push(DrawNode::Text { rect: Rect::new(origin.x + 2.0, top_y, w - 4.0, 26.0), text: format!("{} {}", snap.datetime.month_name, snap.datetime.year), style: TextStyle::body(&theme.font_main, theme.fonts.huge, fg).weight(700) });

    let strip_y = top_y + 34.0;
    let day_gap = 4.0;
    let day_w = (w - day_gap * 6.0) / 7.0;
    for (i, d) in snap.datetime.week_days.iter().take(7).enumerate() {
        let dr = Rect::new(origin.x + i as f32 * (day_w + day_gap), strip_y, day_w, 56.0);
        nodes.push(DrawNode::RoundedRect { rect: dr, radii: Corners::all(theme.rounding.normal), fill: if d.is_today { theme.col_primary_container } else { theme.col_surface_container_high }, border_width: 0.0, border_color: Rgba::TRANSPARENT });
        nodes.push(DrawNode::Text { rect: Rect::new(dr.x, dr.y + 10.0, dr.w, 14.0), text: d.weekday_short.clone(), style: TextStyle::body(&theme.font_main, theme.fonts.smaller, if d.is_today { theme.col_primary } else { theme.m3.on_surface_variant }).weight(if d.is_today { 700 } else { 400 }).align(TextAlign::Center) });
        nodes.push(DrawNode::Text { rect: Rect::new(dr.x, dr.y + 28.0, dr.w, 18.0), text: d.day_num.to_string(), style: TextStyle::body(&theme.font_numbers, if d.is_today { theme.fonts.normal } else { theme.fonts.small }, if d.is_today { theme.col_primary } else { theme.col_on_layer1 }).numeric().weight(if d.is_today { 700 } else { 400 }).align(TextAlign::Center) });
    }

    let undone: Vec<_> = snap.todos.iter().filter(|t| !t.done).collect();
    let todo_y = strip_y + 64.0;
    let badge = Rect::new(origin.x, todo_y + 12.0, 36.0, 36.0);
    nodes.push(DrawNode::MaterialShape { rect: badge, shape: MaterialShapeKind::Clover4Leaf, fill: theme.col_primary_container, border_width: 0.0, border_color: Rgba::TRANSPARENT });
    nodes.push(DrawNode::Icon { rect: badge.inset(9.0, 9.0, 9.0, 9.0), spec: IconSpec::new("checklist", theme.fonts.large, 0.0, theme.col_primary) });
    nodes.push(DrawNode::Text { rect: Rect::new(origin.x, badge.bottom() + 2.0, 36.0, 24.0), text: undone.len().to_string(), style: TextStyle::body(&theme.font_numbers, theme.fonts.huge, theme.col_primary).weight(700).numeric().align(TextAlign::Center) });

    let list_x = origin.x + 42.0;
    let list_w = w - 42.0;
    if undone.is_empty() {
        let er = Rect::new(list_x, todo_y, list_w, 64.0);
        nodes.push(DrawNode::RoundedRect { rect: er, radii: Corners::all(theme.rounding.normal), fill: theme.col_surface_container_high, border_width: 0.0, border_color: Rgba::TRANSPARENT });
        nodes.push(DrawNode::Text { rect: er, text: "No pending tasks".into(), style: TextStyle::body(&theme.font_main, theme.fonts.smaller, fg).align(TextAlign::Center) });
    } else {
        let shown = undone.len().min(3);
        let big = theme.rounding.normal;
        let small = theme.rounding.unsharpenmore;
        for i in 0..shown {
            let todo = undone[undone.len() - 1 - i];
            let tr = Rect::new(list_x, todo_y + i as f32 * 34.0, list_w, 32.0);
            let is_first = i == 0;
            let is_last = i + 1 == shown;
            nodes.push(DrawNode::RoundedRect {
                rect: tr,
                radii: Corners::new(if is_first { big } else { small }, if is_first { big } else { small }, if is_last { big } else { small }, if is_last { big } else { small }),
                fill: theme.col_surface_container_high,
                border_width: 0.0,
                border_color: Rgba::TRANSPARENT,
            });
            nodes.push(DrawNode::Text { rect: tr.inset(10.0, 0.0, 10.0, 0.0), text: format!("• {}", todo.content), style: TextStyle::body(&theme.font_main, theme.fonts.smaller, fg).elide() });
        }
    }

    nodes.push(DrawNode::Text {
        rect: Rect::new(origin.x, todo_y + 110.0, w, 16.0),
        text: format!("System Uptime • {}", snap.datetime.uptime),
        style: TextStyle::body(&theme.font_main, theme.fonts.smaller, fg_variant).align(TextAlign::Center),
    });
}

#[allow(clippy::too_many_arguments)]
pub fn emit_network_speed_popup(
    origin: Rect,
    theme: &BarTheme,
    snap: &BarSnapshot,
    down_bps: f64,
    up_bps: f64,
    down_total: f64,
    up_total: f64,
    nodes: &mut Vec<DrawNode>,
) {
    let w = 300.0;
    let n = &snap.network;
    let conn_name = if n.ethernet {
        if n.network_name.is_empty() { "Ethernet" } else { &n.network_name }
    } else if n.wifi_status == "connected" {
        if n.network_name.is_empty() { "Wi-Fi" } else { &n.network_name }
    } else {
        "Not connected"
    };
    let conn_detail = if n.ethernet {
        "Ethernet · Connected".to_string()
    } else if n.wifi_status == "connected" {
        if n.network_strength > 0 { format!("Wi-Fi · {}%", n.network_strength) } else { "Wi-Fi".to_string() }
    } else {
        match n.wifi_status.as_str() {
            "connecting" => "Connecting".to_string(),
            "limited" => "Limited connection".to_string(),
            "disabled" => "Wi-Fi disabled".to_string(),
            _ => "Disconnected".to_string(),
        }
    };

    let ic = Rect::new(origin.x + 3.0, origin.y, 36.0, 36.0);
    nodes.push(DrawNode::MaterialShape { rect: ic, shape: MaterialShapeKind::Circle, fill: theme.col_primary_container, border_width: 0.0, border_color: Rgba::TRANSPARENT });
    nodes.push(DrawNode::Icon { rect: ic.inset(9.0, 9.0, 9.0, 9.0), spec: IconSpec::new(&n.material_symbol, theme.fonts.large, 0.0, theme.col_primary) });
    nodes.push(DrawNode::Text { rect: Rect::new(ic.right() + 7.0, origin.y + 1.0, w - 48.0, 18.0), text: conn_name.to_string(), style: TextStyle::body(&theme.font_main, theme.fonts.normal, theme.m3.on_surface_variant).weight(500).elide() });
    nodes.push(DrawNode::Text { rect: Rect::new(ic.right() + 7.0, origin.y + 19.0, w - 48.0, 14.0), text: conn_detail, style: TextStyle::body(&theme.font_main, theme.fonts.smaller, theme.m3.on_surface_variant.with_alpha(0.6)) });

    let cy = origin.y + 42.0;
    for (idx, (label, icon, rate, total, accent)) in [
        ("Upload", "arrow_upward", up_bps, up_total, theme.col_tertiary),
        ("Download", "arrow_downward", down_bps, down_total, theme.col_primary),
    ]
    .into_iter()
    .enumerate()
    {
        let cr = Rect::new(origin.x + idx as f32 * 151.0, cy, 145.0, 72.0);
        nodes.push(DrawNode::RoundedRect { rect: cr, radii: Corners::all(theme.rounding.small), fill: theme.col_surface_container_low, border_width: 0.0, border_color: Rgba::TRANSPARENT });
        nodes.push(DrawNode::Icon { rect: Rect::new(cr.x + 10.0, cr.y + 10.0, 16.0, 16.0), spec: IconSpec::new(icon, theme.fonts.normal, 0.0, accent) });
        nodes.push(DrawNode::Text { rect: Rect::new(cr.x + 30.0, cr.y + 10.0, cr.w - 40.0, 16.0), text: label.to_string(), style: TextStyle::body(&theme.font_main, theme.fonts.smaller, theme.m3.on_surface_variant).weight(500) });
        nodes.push(DrawNode::Text { rect: Rect::new(cr.x + 10.0, cr.y + 28.0, cr.w - 20.0, 22.0), text: format_bytes(rate, "/s"), style: TextStyle::body(&theme.font_numbers, theme.fonts.large, theme.m3.on_surface_variant).weight(600).numeric() });
        nodes.push(DrawNode::Text { rect: Rect::new(cr.x + 10.0, cr.y + 50.0, cr.w - 20.0, 14.0), text: format!("{} this session", format_bytes(total, "")), style: TextStyle::body(&theme.font_main, theme.fonts.smallest, theme.m3.on_surface_variant.with_alpha(0.6)) });
    }

    let visible: Vec<_> = [
        ("settings_ethernet", "Interface", n.interface_name.as_str()),
        ("lan", "Local IP", n.ip_address.as_str()),
        ("public", "Public IP", n.public_ip_address.as_str()),
        ("router", "Gateway", n.gateway.as_str()),
        ("fingerprint", "MAC address", n.mac_address.as_str()),
    ]
    .into_iter()
    .filter(|(_, _, v)| !v.is_empty())
    .collect();
    if !visible.is_empty() {
        let ly = cy + 78.0;
        let lh = visible.len() as f32 * 24.0 + 8.0;
        nodes.push(DrawNode::RoundedRect { rect: Rect::new(origin.x, ly, w, lh), radii: Corners::all(theme.rounding.small), fill: theme.col_surface_container_low, border_width: 0.0, border_color: Rgba::TRANSPARENT });
        for (i, (icon, label, val)) in visible.into_iter().enumerate() {
            emit_popup_value_row(Rect::new(origin.x + 8.0, ly + 4.0 + i as f32 * 24.0, w - 16.0, 22.0), icon, label, val, theme, theme.m3.on_surface_variant, nodes);
        }
    }
}

pub fn emit_battery_popup(origin: Rect, theme: &BarTheme, snap: &BarSnapshot, nodes: &mut Vec<DrawNode>) {
    let b = &snap.battery;
    let w = 326.0;
    let ic = Rect::new(origin.x + 3.0, origin.y, 36.0, 36.0);
    nodes.push(DrawNode::MaterialShape { rect: ic, shape: MaterialShapeKind::ClamShell, fill: theme.col_primary_container, border_width: 0.0, border_color: Rgba::TRANSPARENT });
    nodes.push(DrawNode::Icon { rect: ic.inset(9.0, 9.0, 9.0, 9.0), spec: IconSpec::new("battery_android_full", theme.fonts.large, 1.0, theme.col_primary) });
    let show_time = !(b.charge_state == 4 || (if b.is_charging { b.time_to_full_s } else { b.time_to_empty_s }) == 0 || b.energy_rate_w <= 0.01);
    let status = if b.charge_state == 4 || b.is_full {
        "Fully charged".to_string()
    } else if b.is_charging {
        if show_time { format!("Charging · {}", format_duration_hm_comma(b.time_to_full_s)) } else { "Charging".to_string() }
    } else if show_time {
        format!("Time to empty · {}", format_duration_hm_comma(b.time_to_empty_s))
    } else {
        "Time to empty".to_string()
    };
    nodes.push(DrawNode::Text { rect: Rect::new(ic.right() + 7.0, origin.y, w - 110.0, 18.0), text: "Battery".into(), style: TextStyle::body(&theme.font_main, theme.fonts.normal, theme.m3.on_surface_variant).weight(500) });
    nodes.push(DrawNode::Text { rect: Rect::new(ic.right() + 7.0, origin.y + 18.0, w - 110.0, 16.0), text: status, style: TextStyle::body(&theme.font_main, theme.fonts.smaller, theme.m3.on_surface_variant.with_alpha(0.6)) });
    nodes.push(DrawNode::Text { rect: Rect::new(origin.x + w - 68.0, origin.y, 60.0, 34.0), text: format!("{}", (b.percentage * 100.0).round() as i32), style: TextStyle::body(&theme.font_numbers, theme.fonts.huge, theme.col_primary).weight(700).numeric().align(TextAlign::Right) });

    let cy = origin.y + 46.0;
    let health_known = b.health_pct > 0.0;
    emit_resource_card(Rect::new(origin.x, cy, 160.0, 96.0), "Health", "heart_check", MaterialShapeKind::Clover4Leaf, if health_known { b.health_pct / 100.0 } else { 0.0 }, if health_known { None } else { Some("—") }, &if b.charge_cycles > 0 { format!("{} cycles", b.charge_cycles) } else { "N/A".to_string() }, theme.m3.on_surface_variant, false, false, theme, theme.m3.on_surface_variant, nodes);
    emit_resource_card(Rect::new(origin.x + 166.0, cy, 160.0, 96.0), if b.is_charging { "Charge rate" } else { "Draw" }, "bolt", MaterialShapeKind::Pentagon, (b.energy_rate_w / 60.0).min(1.0), Some(&if b.charge_state == 4 { "0 W".to_string() } else { format!("{:.1} W", b.energy_rate_w) }), if b.charge_state == 4 { "Full" } else if b.is_charging { "Plugged in" } else { "On battery" }, theme.m3.on_surface_variant, false, false, theme, theme.m3.on_surface_variant, nodes);
}

pub fn emit_bluetooth_popup(origin: Rect, theme: &BarTheme, snap: &BarSnapshot, nodes: &mut Vec<DrawNode>) {
    let w = 280.0;
    if snap.bluetooth.connected_devices.is_empty() {
        let er = Rect::new(origin.x, origin.y, w, 44.0);
        nodes.push(DrawNode::RoundedRect { rect: er, radii: Corners::all(theme.rounding.normal), fill: theme.col_layer1_base, border_width: 0.0, border_color: Rgba::TRANSPARENT });
        nodes.push(DrawNode::Text { rect: er, text: if snap.bluetooth.enabled { "No connected devices" } else { "Bluetooth is off" }.into(), style: TextStyle::body(&theme.font_main, theme.fonts.small, theme.m3.on_surface_variant).align(TextAlign::Center) });
        return;
    }

    let mut y = origin.y;
    for dev in &snap.bluetooth.connected_devices {
        let card = Rect::new(origin.x, y, w, 112.0);
        nodes.push(DrawNode::RoundedRect { rect: card, radii: Corners::all(theme.rounding.normal), fill: theme.col_surface_container_low, border_width: 0.0, border_color: Rgba::TRANSPARENT });
        nodes.push(DrawNode::Text { rect: Rect::new(card.x + 16.0, card.y + 14.0, card.w - 32.0, 20.0), text: if dev.name.is_empty() { "Unknown device" } else { &dev.name }.into(), style: TextStyle::body(&theme.font_main, theme.fonts.normal, theme.m3.on_surface).weight(500).elide() });
        nodes.push(DrawNode::Text { rect: Rect::new(card.x + 16.0, card.y + 34.0, card.w - 32.0, 16.0), text: format!("{} · Connected", if dev.icon.is_empty() { "Bluetooth device" } else { &dev.icon }), style: TextStyle::body(&theme.font_main, theme.fonts.smaller, theme.m3.on_surface_variant.with_alpha(0.7)).elide() });
        let badge = Rect::new(card.x + 16.0, card.y + 54.0, 46.0, 46.0);
        nodes.push(DrawNode::MaterialShape { rect: badge, shape: MaterialShapeKind::ClamShell, fill: theme.col_primary_container, border_width: 0.0, border_color: Rgba::TRANSPARENT });
        nodes.push(DrawNode::Icon { rect: badge.inset(12.0, 12.0, 12.0, 12.0), spec: IconSpec::new(if dev.icon.is_empty() { "bluetooth" } else { &dev.icon }, theme.fonts.large, 1.0, theme.col_primary) });
        if let Some(bat) = dev.battery {
            nodes.push(DrawNode::Text { rect: Rect::new(badge.right() + 8.0, card.y + 52.0, card.right() - badge.right() - 24.0, 48.0), text: format!("{}%", (bat * 100.0).round() as i32), style: TextStyle::body(&theme.font_numbers, theme.fonts.hugeass * 2.0, theme.col_primary).weight(600).numeric().align(TextAlign::Right) });
        }
        y += 120.0;
    }
}

pub fn format_ai_reset(resets_at_epoch_s: i64, now_epoch_s: i64) -> String {
    if resets_at_epoch_s <= 0 {
        return "No usage in this window".to_string();
    }
    let seconds = (resets_at_epoch_s - now_epoch_s).max(0) as u64;
    let h = seconds / 3600;
    let m = (seconds % 3600) / 60;
    if h > 0 { format!("Resets in {h}h {m}m") } else { format!("Resets in {m}m") }
}

pub fn emit_ai_usage_popup(origin: Rect, theme: &BarTheme, snap: &BarSnapshot, nodes: &mut Vec<DrawNode>) {
    let w = 276.0;
    let mut y = origin.y;
    for p in &snap.ai_usage.providers {
        let ic = Rect::new(origin.x + 3.0, y, 36.0, 36.0);
        nodes.push(DrawNode::RoundedRect { rect: ic, radii: Corners::all(18.0), fill: theme.col_primary_container, border_width: 0.0, border_color: Rgba::TRANSPARENT });
        nodes.push(DrawNode::Image { rect: ic.inset(8.0, 8.0, 8.0, 8.0), source: p.icon.clone(), radii: Corners::ZERO, monochrome: true, tint: Some(theme.col_primary) });
        nodes.push(DrawNode::Text { rect: Rect::new(ic.right() + 7.0, y, 140.0, 18.0), text: p.name.clone(), style: TextStyle::body(&theme.font_main, theme.fonts.normal, theme.m3.on_surface_variant).weight(500) });
        let sub = if p.is_codex && !p.available { "No usage data yet".to_string() } else { format_ai_reset(p.resets_at_epoch_s, snap.datetime.epoch_s) };
        nodes.push(DrawNode::Text { rect: Rect::new(ic.right() + 7.0, y + 18.0, 160.0, 14.0), text: sub, style: TextStyle::body(&theme.font_main, theme.fonts.smaller, theme.m3.on_surface_variant.with_alpha(0.6)) });
        let pct_txt = if p.is_codex && !p.available { "—".to_string() } else { format!("{}%", (p.percentage * 100.0).round() as i32) };
        nodes.push(DrawNode::Text { rect: Rect::new(origin.x + w - 70.0, y, 62.0, 32.0), text: pct_txt, style: TextStyle::body(&theme.font_numbers, theme.fonts.huge, theme.col_primary).weight(700).numeric().align(TextAlign::Right) });
        y += 46.0;
        nodes.push(DrawNode::ProgressBar { rect: Rect::new(origin.x, y, 260.0, 6.0), value: clamp01(p.percentage), fill: theme.col_primary, track: theme.col_surface_container_highest, radius: 3.0 });
        y += 14.0;
        if !p.is_codex {
            emit_popup_value_row(Rect::new(origin.x + 8.0, y, w - 16.0, 20.0), "token", "Tokens (estimate)", &format!("{} / {}", format_tokens(p.tokens), format_tokens(p.token_limit)), theme, theme.m3.on_surface_variant, nodes);
            y += 24.0;
            if p.sessions.is_empty() {
                emit_popup_value_row(Rect::new(origin.x + 8.0, y, w - 16.0, 20.0), "bedtime", "No active sessions", "", theme, theme.m3.on_surface_variant, nodes);
                y += 24.0;
            } else {
                for s in &p.sessions {
                    emit_popup_value_row(Rect::new(origin.x + 8.0, y, w - 16.0, 20.0), if s.busy { "progress_activity" } else { "terminal" }, &s.name, if s.busy { "Working" } else { "Idle" }, theme, theme.m3.on_surface_variant, nodes);
                    y += 24.0;
                }
            }
        } else if p.weekly_resets_at_epoch_s > 0 {
            emit_popup_value_row(Rect::new(origin.x + 8.0, y, w - 16.0, 20.0), "date_range", "Weekly usage", &format!("{}%", (p.weekly_percentage * 100.0).round() as i32), theme, theme.m3.on_surface_variant, nodes);
            y += 24.0;
        }
        y += 10.0;
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_weather_card(
    rect: Rect,
    title: &str,
    symbol: &str,
    value: &str,
    shape: MaterialShapeKind,
    shape_color: Rgba,
    symbol_color: Rgba,
    theme: &BarTheme,
    nodes: &mut Vec<DrawNode>,
) {
    nodes.push(DrawNode::RoundedRect { rect, radii: Corners::all(theme.rounding.small), fill: theme.col_surface_container_low, border_width: 0.0, border_color: Rgba::TRANSPARENT });
    let sr = Rect::new(rect.x + 12.0, rect.center_y() - 18.0, 36.0, 36.0);
    nodes.push(DrawNode::MaterialShape { rect: sr, shape, fill: shape_color, border_width: 0.0, border_color: Rgba::TRANSPARENT });
    nodes.push(DrawNode::Icon { rect: sr.inset(9.0, 9.0, 9.0, 9.0), spec: IconSpec::new(symbol, theme.fonts.large, 1.0, symbol_color) });
    nodes.push(DrawNode::Text { rect: Rect::new(sr.right() + 10.0, rect.y + 12.0, rect.right() - sr.right() - 22.0, 14.0), text: title.to_string(), style: TextStyle::body(&theme.font_main, theme.fonts.smaller, theme.m3.on_surface_variant.with_alpha(0.75)) });
    nodes.push(DrawNode::Text { rect: Rect::new(sr.right() + 10.0, rect.y + 28.0, rect.right() - sr.right() - 22.0, 20.0), text: if value.is_empty() { "--" } else { value }.to_string(), style: TextStyle::body(&theme.font_numbers, theme.fonts.normal, theme.m3.on_surface).weight(600).numeric().elide() });
}

pub fn emit_weather_popup(origin: Rect, theme: &BarTheme, snap: &BarSnapshot, nodes: &mut Vec<DrawNode>) {
    let w = 340.0;
    let d = &snap.weather;
    let hero = Rect::new(origin.x, origin.y, w, 178.0);
    nodes.push(DrawNode::RoundedRect { rect: hero, radii: Corners::new(theme.rounding.large, theme.rounding.large, theme.rounding.small, theme.rounding.small), fill: theme.col_primary_container, border_width: 0.0, border_color: Rgba::TRANSPARENT });
    nodes.push(DrawNode::Icon { rect: Rect::new(hero.x + 16.0, hero.y + 16.0, 16.0, 16.0), spec: IconSpec::new("location_on", theme.fonts.normal, 1.0, theme.col_on_primary_container) });
    nodes.push(DrawNode::Text { rect: Rect::new(hero.x + 36.0, hero.y + 15.0, 180.0, 18.0), text: d.city.clone(), style: TextStyle::body(&theme.font_main, theme.fonts.normal, theme.col_on_primary_container).weight(600).elide() });
    nodes.push(DrawNode::Text { rect: Rect::new(hero.x + 16.0, hero.y + 38.0, 200.0, 68.0), text: if d.temp.is_empty() { "--°" } else { &d.temp }.into(), style: TextStyle::body(&theme.font_expressive, 64.0, theme.col_on_primary_container).weight(500) });
    let desc = if let Some(first) = d.description.chars().next() { format!("{}{}", first.to_uppercase(), &d.description[first.len_utf8()..]) } else { String::new() };
    nodes.push(DrawNode::Text { rect: Rect::new(hero.x + 16.0, hero.y + 108.0, 200.0, 18.0), text: desc, style: TextStyle::body(&theme.font_main, theme.fonts.small, theme.col_on_primary_container).weight(500).elide() });
    if !d.temp_feels_like.is_empty() {
        nodes.push(DrawNode::Text { rect: Rect::new(hero.x + 16.0, hero.y + 126.0, 200.0, 14.0), text: format!("Feels like {}", d.temp_feels_like), style: TextStyle::body(&theme.font_main, theme.fonts.smaller, theme.col_on_primary_container.with_alpha(0.75)) });
    }
    let sun_badge = Rect::new(hero.right() - 108.0, hero.y + 16.0, 92.0, 92.0);
    nodes.push(DrawNode::MaterialShape { rect: sun_badge, shape: MaterialShapeKind::Sunny, fill: theme.col_primary, border_width: 0.0, border_color: Rgba::TRANSPARENT });
    nodes.push(DrawNode::Icon { rect: sun_badge.inset(24.0, 24.0, 24.0, 24.0), spec: IconSpec::new(if d.icon_name.is_empty() { "cloud" } else { &d.icon_name }, 44.0, 1.0, theme.col_on_primary) });

    let mut cx = hero.x + 16.0;
    for (icon, label) in [
        ("wb_twilight", if d.sunrise.is_empty() { "--" } else { &d.sunrise }),
        ("bedtime", if d.sunset.is_empty() { "--" } else { &d.sunset }),
    ] {
        let chip_w = (label.chars().count() as f32 * 7.2 + 40.0).max(74.0);
        let cr = Rect::new(cx, hero.bottom() - 36.0, chip_w, 26.0);
        nodes.push(DrawNode::RoundedRect { rect: cr, radii: Corners::all(13.0), fill: theme.col_primary, border_width: 0.0, border_color: Rgba::TRANSPARENT });
        nodes.push(DrawNode::Icon { rect: Rect::new(cr.x + 10.0, cr.center_y() - 8.0, 16.0, 16.0), spec: IconSpec::new(icon, theme.fonts.normal, 1.0, theme.col_on_primary) });
        nodes.push(DrawNode::Text { rect: Rect::new(cr.x + 31.0, cr.y, cr.w - 41.0, cr.h), text: label.to_string(), style: TextStyle::body(&theme.font_main, theme.fonts.smaller, theme.col_on_primary).weight(500) });
        cx += chip_w + 6.0;
    }

    let gy = hero.bottom() + 4.0;
    let cw = (w - 4.0) * 0.5;
    let ch = 60.0;
    for (idx, (t, sym, val, sh, sc, ic)) in [
        ("Rain?", "rainy", d.rain_chance.as_str(), MaterialShapeKind::Pentagon, theme.col_secondary_container, theme.col_on_secondary_container),
        ("Wind", "air", d.wind.as_str(), MaterialShapeKind::Clover4Leaf, theme.col_tertiary_container, theme.col_on_tertiary_container),
        ("Precipitation", "rainy_light", d.precipitation.as_str(), MaterialShapeKind::Cookie6Sided, theme.col_primary_container, theme.col_on_primary_container),
        ("Humidity", "humidity_low", d.humidity.as_str(), MaterialShapeKind::Puffy, theme.col_secondary_container, theme.col_on_secondary_container),
        ("Visibility", "visibility", d.visibility.as_str(), MaterialShapeKind::Gem, theme.col_tertiary_container, theme.col_on_tertiary_container),
        ("Pressure", "readiness_score", d.pressure.as_str(), MaterialShapeKind::Cookie4Sided, theme.col_primary_container, theme.col_on_primary_container),
    ]
    .into_iter()
    .enumerate()
    {
        emit_weather_card(Rect::new(origin.x + (idx % 2) as f32 * (cw + 4.0), gy + (idx / 2) as f32 * (ch + 4.0), cw, ch), t, sym, val, sh, sc, ic, theme, nodes);
    }
}

/// Standalone `AvatarPopup` (`cardWidth: 372`, `radius: 24`, hero `Cookie9Sided`, 4-col grid max 3 rows).
pub fn emit_avatar_popup(
    anchor: Rect,
    monitor_w: f32,
    theme: &BarTheme,
    snap: &BarSnapshot,
    nodes: &mut Vec<DrawNode>,
    hits: &mut Vec<HitRegion>,
) {
    let cw = 372.0;
    let rows = (snap.profile.avatar_presets.len().min(12) + 3) / 4;
    let ch = 128.0 + if rows > 0 { rows as f32 * 84.0 + 16.0 } else { 0.0 };
    let x = (anchor.center_x() - cw * 0.5).clamp(8.0, (monitor_w - cw - 8.0).max(8.0));
    let card = Rect::new(x, anchor.bottom() + 8.0, cw, ch);
    nodes.push(DrawNode::RoundedRect { rect: card, radii: Corners::all(24.0), fill: theme.col_ui_popup_background, border_width: 1.0, border_color: theme.col_layer0_border });
    let hero_av = Rect::new(card.x + 20.0, card.y + 20.0, 84.0, 84.0);
    nodes.push(DrawNode::MaterialShape { rect: hero_av, shape: MaterialShapeKind::Cookie9Sided, fill: theme.col_primary_container, border_width: 0.0, border_color: Rgba::TRANSPARENT });
    nodes.push(DrawNode::Image { rect: hero_av.inset(6.0, 6.0, 6.0, 6.0), source: crate::bar::dynamic_island::DynamicIslandState::resolved_avatar_source(snap), radii: Corners::all(36.0), monochrome: false, tint: None });
    nodes.push(DrawNode::Text { rect: Rect::new(hero_av.right() + 14.0, card.y + 28.0, 180.0, 24.0), text: snap.profile.display_name.clone(), style: TextStyle::body(&theme.font_main, theme.fonts.larger, theme.col_on_layer1).weight(700) });
    nodes.push(DrawNode::Text { rect: Rect::new(hero_av.right() + 14.0, card.y + 54.0, 180.0, 18.0), text: snap.profile.description_text.clone(), style: TextStyle::body(&theme.font_main, theme.fonts.smaller, theme.m3.on_surface_variant) });
    nodes.push(DrawNode::Text { rect: Rect::new(hero_av.right() + 14.0, card.y + 74.0, 180.0, 16.0), text: format!("Up {}", snap.datetime.uptime), style: TextStyle::body(&theme.font_main, theme.fonts.smaller, theme.m3.on_surface_variant.with_alpha(0.7)) });
    let folder_btn = Rect::new(card.right() - 48.0, card.y + 24.0, 32.0, 32.0);
    nodes.push(DrawNode::RoundedRect { rect: folder_btn, radii: Corners::all(16.0), fill: theme.col_secondary_container, border_width: 0.0, border_color: Rgba::TRANSPARENT });
    nodes.push(DrawNode::Icon { rect: folder_btn.inset(7.0, 7.0, 7.0, 7.0), spec: IconSpec::new("folder_open", 18.0, 0.0, theme.col_on_secondary_container) });
    hits.push(HitRegion { rect: folder_btn, target: HitTarget::AvatarOpenFolder, z: 22 });

    let gx = card.x + 20.0;
    let gy = card.y + 124.0;
    for (i, path) in snap.profile.avatar_presets.iter().take(12).enumerate() {
        let pr = Rect::new(gx + (i % 4) as f32 * 84.0, gy + (i / 4) as f32 * 84.0, 76.0, 76.0);
        nodes.push(DrawNode::Image { rect: pr, source: path.clone(), radii: Corners::all(16.0), monochrome: false, tint: None });
        hits.push(HitRegion { rect: pr, target: HitTarget::AvatarPreset { path: path.clone() }, z: 22 });
    }
}

/// `SysTray` overflow popup (`ceil(sqrt(N))`-col grid of unpinned items).
pub fn emit_systray_overflow_popup(
    origin: Rect,
    cfg: &BarConfig,
    _theme: &BarTheme,
    snap: &BarSnapshot,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
    hits: &mut Vec<HitRegion>,
) {
    let unpinned: Vec<&TrayItemSnapshot> = snap.tray_items.iter().filter(|it| !it.pinned).collect();
    if unpinned.is_empty() {
        return;
    }
    let cols = (unpinned.len() as f32).sqrt().ceil().max(1.0) as usize;
    let cell = 34.0;
    for (i, item) in unpinned.iter().enumerate() {
        let cr = Rect::new(origin.x + (i % cols) as f32 * cell, origin.y + (i / cols) as f32 * cell, 30.0, 30.0);
        crate::bar::widgets_status::emit_systray_icon(cr.inset(5.0, 5.0, 5.0, 5.0), item, cfg.tray_monochrome_icons, _theme, fg, nodes);
        hits.push(HitRegion { rect: cr, target: HitTarget::SysTrayItem { id: item.id.clone() }, z: 22 });
    }
}

/// Submenu stack state for `SysTrayMenu.qml`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SysTrayMenuState {
    pub item_id: Option<String>,
    pub anchor_rect: Rect,
    pub path_stack: Vec<i32>,
}

impl SysTrayMenuState {
    pub fn open(&mut self, item_id: String, anchor_rect: Rect) {
        self.item_id = Some(item_id);
        self.anchor_rect = anchor_rect;
        self.path_stack.clear();
    }

    pub fn push_submenu(&mut self, entry_id: i32) {
        self.path_stack.push(entry_id);
    }

    pub fn pop_submenu(&mut self) -> bool {
        self.path_stack.pop().is_some()
    }

    pub fn close(&mut self) {
        self.item_id = None;
        self.path_stack.clear();
    }

    pub fn current_entries<'a>(&self, item: &'a TrayItemSnapshot) -> &'a [TrayMenuNode] {
        let mut nodes = item.menu.as_slice();
        for &id in &self.path_stack {
            if let Some(child) = nodes.iter().find(|n| n.id == id) {
                nodes = child.children.as_slice();
            } else {
                return &[];
            }
        }
        nodes
    }

    pub fn emit(&self, theme: &BarTheme, item: &TrayItemSnapshot, nodes: &mut Vec<DrawNode>, hits: &mut Vec<HitRegion>) {
        let entries = self.current_entries(item);
        let w = 220.0;
        let show_back = !self.path_stack.is_empty();
        let header_h = if show_back { 36.0 } else { 0.0 };
        let body_h: f32 = entries.iter().map(|e| if e.is_separator { 9.0 } else { 36.0 }).sum();
        let card = Rect::new(self.anchor_rect.x, self.anchor_rect.bottom() + 4.0, w, header_h + body_h + 44.0);
        nodes.push(DrawNode::RoundedRect { rect: card, radii: Corners::all(18.0), fill: theme.col_ui_popup_background, border_width: 1.0, border_color: theme.col_layer0_border });

        let mut y = card.y + 4.0;
        if show_back {
            let br = Rect::new(card.x + 4.0, y, w - 8.0, 36.0);
            nodes.push(DrawNode::Icon { rect: Rect::new(br.x + 10.0, br.center_y() - 9.0, 18.0, 18.0), spec: IconSpec::new("arrow_back", 18.0, 0.0, theme.col_on_layer1) });
            nodes.push(DrawNode::Text { rect: Rect::new(br.x + 34.0, br.y, br.w - 40.0, br.h), text: "Back".into(), style: TextStyle::body(&theme.font_main, theme.fonts.small, theme.col_on_layer1) });
            hits.push(HitRegion { rect: br, target: HitTarget::SysTrayMenuBack, z: 25 });
            y += 36.0;
        }

        for e in entries {
            if e.is_separator {
                nodes.push(DrawNode::RoundedRect { rect: Rect::new(card.x + 12.0, y + 4.0, w - 24.0, 1.0), radii: Corners::ZERO, fill: theme.col_layer0_border, border_width: 0.0, border_color: Rgba::TRANSPARENT });
                y += 9.0;
                continue;
            }
            let er = Rect::new(card.x + 4.0, y, w - 8.0, 36.0);
            let fg = if e.enabled { theme.col_on_layer1 } else { theme.col_on_layer1_inactive };
            let mut lx = er.x + 10.0;
            if let Some(tt) = e.toggle_type {
                let g = match (tt, e.checked) {
                    (TrayToggleType::Checkmark, true) => "check_box",
                    (TrayToggleType::Checkmark, false) => "check_box_outline_blank",
                    (TrayToggleType::Radio, true) => "radio_button_checked",
                    (TrayToggleType::Radio, false) => "radio_button_unchecked",
                };
                nodes.push(DrawNode::Icon { rect: Rect::new(lx, er.center_y() - 9.0, 18.0, 18.0), spec: IconSpec::new(g, 18.0, if e.checked { 1.0 } else { 0.0 }, fg) });
                lx += 24.0;
            } else if !e.icon.is_empty() {
                nodes.push(DrawNode::Image { rect: Rect::new(lx, er.center_y() - 9.0, 18.0, 18.0), source: e.icon.clone(), radii: Corners::ZERO, monochrome: false, tint: None });
                lx += 24.0;
            }
            let has_sub = !e.children.is_empty();
            nodes.push(DrawNode::Text { rect: Rect::new(lx, er.y, er.right() - lx - if has_sub { 26.0 } else { 8.0 }, er.h), text: e.label.clone(), style: TextStyle::body(&theme.font_main, theme.fonts.small, fg).elide() });
            if has_sub {
                nodes.push(DrawNode::Icon { rect: Rect::new(er.right() - 24.0, er.center_y() - 9.0, 18.0, 18.0), spec: IconSpec::new("chevron_right", 18.0, 0.0, fg) });
            }
            if e.enabled {
                hits.push(HitRegion { rect: er, target: HitTarget::SysTrayMenuEntry { entry_id: e.id, has_submenu: has_sub }, z: 25 });
            }
            y += 36.0;
        }

        let pin_r = Rect::new(card.x + 4.0, y, w - 8.0, 36.0);
        nodes.push(DrawNode::Icon { rect: Rect::new(pin_r.x + 10.0, pin_r.center_y() - 9.0, 18.0, 18.0), spec: IconSpec::new("keep", 18.0, if item.pinned { 1.0 } else { 0.0 }, theme.col_on_layer1) });
        nodes.push(DrawNode::Text { rect: Rect::new(pin_r.x + 34.0, pin_r.y, pin_r.w - 40.0, pin_r.h), text: if item.pinned { "Unpin from bar" } else { "Pin to bar" }.into(), style: TextStyle::body(&theme.font_main, theme.fonts.small, theme.col_on_layer1) });
        hits.push(HitRegion { rect: pin_r, target: HitTarget::SysTrayMenuPinToggle { id: item.id.clone() }, z: 25 });
    }
}

/// `BarGroupStylePopup.qml` (`340 px`, `radius: 23`, 14 swatches, 3 sliders, Reset).
pub fn emit_style_editor_popup(
    state: &BarGroupStyleEditorState,
    cfg: &BarConfig,
    theme: &BarTheme,
    monitor_w: f32,
    nodes: &mut Vec<DrawNode>,
    hits: &mut Vec<HitRegion>,
) {
    if !state.open {
        return;
    }
    let w = 340.0;
    let h = 368.0;
    let x = (state.anchor_rect.center_x() - w * 0.5).clamp(8.0, (monitor_w - w - 8.0).max(8.0));
    let y = if cfg.bottom { state.anchor_rect.y - h - 8.0 } else { state.anchor_rect.bottom() + 8.0 };
    let card = Rect::new(x, y, w, h);
    let bg = if cfg.appearance.ui_background == "oled" { Rgba::BLACK } else { theme.m3.surface_container };
    nodes.push(DrawNode::RoundedRect { rect: card, radii: Corners::all(theme.rounding.large), fill: bg, border_width: 0.0, border_color: Rgba::TRANSPARENT });
    let pal = Rect::new(card.x + 16.0, card.y + 16.0, 40.0, 40.0);
    nodes.push(DrawNode::RoundedRect { rect: pal, radii: Corners::all(20.0), fill: theme.col_secondary_container, border_width: 0.0, border_color: Rgba::TRANSPARENT });
    nodes.push(DrawNode::Icon { rect: pal.inset(10.0, 10.0, 10.0, 10.0), spec: IconSpec::new("palette", theme.fonts.larger, 0.0, theme.col_on_secondary_container) });
    nodes.push(DrawNode::Text { rect: Rect::new(pal.right() + 12.0, card.y + 18.0, w - 90.0, 20.0), text: humanize_widget_name(&state.widget_name), style: TextStyle::body(&theme.font_main, theme.fonts.large, theme.m3.on_surface) });
    nodes.push(DrawNode::Text { rect: Rect::new(pal.right() + 12.0, card.y + 38.0, w - 90.0, 16.0), text: format!("Style for {} mode", state.mode.as_str()), style: TextStyle::body(&theme.font_main, theme.fonts.smaller, theme.col_subtext) });

    for (label, is_border, sy) in [("Background", false, card.y + 72.0), ("Border", true, card.y + 126.0)] {
        nodes.push(DrawNode::Text { rect: Rect::new(card.x + 16.0, sy, w - 32.0, 16.0), text: label.into(), style: TextStyle::body(&theme.font_main, theme.fonts.smaller, theme.col_subtext) });
        for (i, role) in STYLE_EDITOR_COLORS.iter().enumerate() {
            let sr = Rect::new(card.x + 16.0 + i as f32 * 22.0, sy + 20.0, 20.0, 20.0);
            let fill = theme.resolve_color_name(role).unwrap_or(Rgba::TRANSPARENT);
            nodes.push(DrawNode::RoundedRect { rect: sr, radii: Corners::all(10.0), fill, border_width: 1.0, border_color: theme.col_layer0_border });
            hits.push(HitRegion { rect: sr, target: HitTarget::StyleEditorColorSwatch { is_border, role: (*role).to_string() }, z: 25 });
        }
    }

    for (label, field, min_v, max_v, val, sy) in [
        ("Radius", StyleSliderField::Radius, 0.0, 30.0, state.preview.radius.unwrap_or(6.0), card.y + 188.0),
        ("Padding", StyleSliderField::Padding, 0.0, 15.0, state.preview.padding.unwrap_or(5.0), card.y + 230.0),
        ("Border width", StyleSliderField::BorderWidth, 0.0, 4.0, state.preview.border_width.unwrap_or(0.0), card.y + 272.0),
    ] {
        nodes.push(DrawNode::Text { rect: Rect::new(card.x + 16.0, sy, 90.0, 20.0), text: label.into(), style: TextStyle::body(&theme.font_main, theme.fonts.smaller, theme.m3.on_surface) });
        let track = Rect::new(card.x + 112.0, sy + 7.0, 196.0, 6.0);
        nodes.push(DrawNode::ProgressBar { rect: track, value: ((val - min_v) / (max_v - min_v)).clamp(0.0, 1.0), fill: theme.col_primary, track: theme.col_surface_container_highest, radius: 3.0 });
        hits.push(HitRegion { rect: track.expand(4.0, 8.0, 4.0, 8.0), target: HitTarget::StyleEditorSlider { field }, z: 25 });
    }

    let reset_r = Rect::new(card.right() - 88.0, card.bottom() - 48.0, 72.0, 32.0);
    nodes.push(DrawNode::RoundedRect { rect: reset_r, radii: Corners::all(16.0), fill: theme.col_secondary_container, border_width: 0.0, border_color: Rgba::TRANSPARENT });
    nodes.push(DrawNode::Text { rect: reset_r, text: "Reset".into(), style: TextStyle::body(&theme.font_main, theme.fonts.small, theme.col_on_secondary_container).align(TextAlign::Center) });
    hits.push(HitRegion { rect: reset_r, target: HitTarget::StyleEditorReset, z: 25 });
}

pub fn humanize_widget_name(name: &str) -> String {
    let mut out = String::new();
    for (i, ch) in name.chars().enumerate() {
        if i == 0 {
            out.extend(ch.to_uppercase());
        } else if ch.is_ascii_uppercase() {
            out.push(' ');
            out.push(ch);
        } else {
            out.push(ch);
        }
    }
    out
}
