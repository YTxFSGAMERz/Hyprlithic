//! Status & interactive bar widgets: `Resources`+`Resource`, `NetworkSpeed`+`NetworkSpeedSampler`,
//! `BatteryGlyph`+`BatteryIndicator`, `Bluetooth`, `SystemIcons`, `SysTray`+`SysTrayItem`, `Media`,
//! `AiUsage`, `WeatherBar`, `UpdatesCount`, and `UtilButtons`+`UtilButton`+`CircleUtilButton`.

#![allow(dead_code)]

use crate::bar::config_theme::{BarConfig, BarTheme, BatteryStyle, ResourceStyle};
use crate::bar::snapshot::BarSnapshot;
use crate::bar::tooltip_morph::PopupToolTipState;
use crate::bar::types::{
    Corners, DrawNode, HitRegion, HitTarget, IconSpec, Rect, Rgba, TextAlign, TextStyle,
    UtilButtonKind, Vec2, clamp01, estimate_text_width, format_rate, mix_color,
};

/// `/proc/net/dev` delta sampler excluding `lo`, matching `NetworkSpeed.qml`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NetworkSpeedSampler {
    pub download_bps: f64,
    pub upload_bps: f64,
    pub downloaded_bytes: f64,
    pub uploaded_bytes: f64,
    prev_rx: Option<u64>,
    prev_tx: Option<u64>,
    prev_time_ms: Option<u64>,
}

impl NetworkSpeedSampler {
    pub fn update_from_proc_net_dev(&mut self, contents: &str, now_ms: u64) {
        let mut rx_total: u64 = 0;
        let mut tx_total: u64 = 0;
        for line in contents.lines() {
            let Some((iface, rest)) = line.split_once(':') else {
                continue;
            };
            let iface = iface.trim();
            if iface.is_empty() || iface == "lo" {
                continue;
            }
            let mut fields = rest.split_whitespace();
            let Some(rx) = fields.next().and_then(|s| s.parse::<u64>().ok()) else {
                continue;
            };
            let Some(tx) = fields.nth(7).and_then(|s| s.parse::<u64>().ok()) else {
                continue;
            };
            rx_total = rx_total.saturating_add(rx);
            tx_total = tx_total.saturating_add(tx);
        }

        if let (Some(pt), Some(prx), Some(ptx)) = (self.prev_time_ms, self.prev_rx, self.prev_tx)
            && now_ms > pt
        {
            let elapsed_ms = (now_ms - pt) as f64;
            let drx = rx_total.saturating_sub(prx) as f64;
            let dtx = tx_total.saturating_sub(ptx) as f64;
            self.download_bps = drx * 1000.0 / elapsed_ms;
            self.upload_bps = dtx * 1000.0 / elapsed_ms;
            self.downloaded_bytes += drx;
            self.uploaded_bytes += dtx;
        }
        self.prev_rx = Some(rx_total);
        self.prev_tx = Some(tx_total);
        self.prev_time_ms = Some(now_ms);
    }
}

pub struct ResourceEntrySpec {
    pub icon: &'static str,
    pub label: &'static str,
    pub shown: bool,
    pub value: f32,
    pub warning_threshold: u8,
}

pub fn active_bar_resources(cfg: &BarConfig, snap: &BarSnapshot) -> Vec<ResourceEntrySpec> {
    let r = &cfg.resources;
    let s = &snap.resources;
    let items = [
        ResourceEntrySpec { icon: "memory", label: "RAM", shown: r.always_show_ram, value: s.ram_ratio(), warning_threshold: r.memory_warning_threshold },
        ResourceEntrySpec { icon: "planner_review", label: "CPU", shown: r.always_show_cpu, value: clamp01(s.cpu_usage), warning_threshold: r.cpu_warning_threshold },
        ResourceEntrySpec { icon: "thermostat", label: "TMP", shown: r.always_show_cpu_temp, value: clamp01(s.cpu_temp_c / 100.0), warning_threshold: 100 },
        ResourceEntrySpec { icon: "hard_drive", label: "DSK", shown: r.always_show_disk, value: s.disk_ratio(), warning_threshold: 100 },
        ResourceEntrySpec { icon: "swap_horiz", label: "SWP", shown: r.always_show_swap, value: s.swap_ratio(), warning_threshold: r.swap_warning_threshold },
        ResourceEntrySpec { icon: "developer_board", label: "iGP", shown: r.always_show_igpu, value: clamp01(s.igpu_usage), warning_threshold: 95 },
        ResourceEntrySpec { icon: "sports_esports", label: "dGP", shown: r.always_show_dgpu, value: clamp01(s.dgpu_usage), warning_threshold: 95 },
        ResourceEntrySpec { icon: "battery_full", label: "BAT", shown: r.always_show_battery, value: clamp01(snap.battery.percentage), warning_threshold: 100 },
        ResourceEntrySpec { icon: "cloud_download", label: "NET", shown: r.always_show_network, value: clamp01(s.net_usage_ratio), warning_threshold: 100 },
    ];
    items.into_iter().filter(|it| it.shown).collect()
}

const RESOURCE_CHIP_GAP: f32 = 4.0;
const RESOURCE_VALUE_GAP: f32 = 1.0;
const RESOURCE_PAD_X: f32 = 4.0;

pub fn resource_value_width(theme: &BarTheme) -> f32 {
    (estimate_text_width("100", theme.fonts.small, 0.0) + 8.0).max(26.0)
}

pub fn measure_resources_width(cfg: &BarConfig, theme: &BarTheme, snap: &BarSnapshot) -> f32 {
    let list = active_bar_resources(cfg, snap);
    if list.is_empty() {
        return 0.0;
    }
    let item_w = match cfg.resources.style {
        ResourceStyle::Filled | ResourceStyle::Outline => 20.0,
        ResourceStyle::Text => 30.0,
    } + if cfg.resources.show_value {
        RESOURCE_VALUE_GAP + resource_value_width(theme)
    } else {
        0.0
    };
    let left_extra = if cfg.resources.style == ResourceStyle::Text { 4.0 } else { 0.0 };
    list.len() as f32 * item_w
        + (list.len() - 1) as f32 * RESOURCE_CHIP_GAP
        + RESOURCE_PAD_X * 2.0
        + left_extra
}

#[allow(clippy::too_many_arguments)]
pub fn emit_resources(
    rect: Rect,
    cfg: &BarConfig,
    theme: &BarTheme,
    snap: &BarSnapshot,
    fg: Rgba,
    fg_overridden: bool,
    nodes: &mut Vec<DrawNode>,
    hits: &mut Vec<HitRegion>,
) {
    let list = active_bar_resources(cfg, snap);
    let left_extra = if cfg.resources.style == ResourceStyle::Text { 4.0 } else { 0.0 };
    let mut x = rect.x + RESOURCE_PAD_X + left_extra;
    let val_w = if cfg.resources.show_value {
        resource_value_width(theme)
    } else {
        0.0
    };
    for it in list {
        let warning = it.value * 100.0 >= it.warning_threshold as f32;
        let usage_color = if warning {
            theme.col_error
        } else if fg_overridden {
            fg
        } else {
            let blend = ((it.value - 0.5) / 0.3).clamp(0.0, 1.0);
            mix_color(theme.col_tertiary, theme.col_primary, blend)
        };

        match cfg.resources.style {
            ResourceStyle::Outline | ResourceStyle::Filled => {
                let c = Vec2::new(x + 10.0, rect.center_y());
                let ring_color = if warning {
                    theme.col_error
                } else if fg_overridden {
                    fg
                } else {
                    match it.label {
                        "iGP" => theme.col_tertiary,
                        "dGP" => theme.col_primary,
                        "BAT" => theme.col_success,
                        _ => theme.col_primary,
                    }
                };
                if cfg.resources.style == ResourceStyle::Filled {
                    nodes.push(DrawNode::RoundedRect {
                        rect: Rect::new(x + 0.5, rect.center_y() - 9.5, 19.0, 19.0),
                        radii: Corners::all(9.5),
                        fill: ring_color.with_alpha(0.18),
                        border_width: 0.0,
                        border_color: Rgba::TRANSPARENT,
                    });
                }
                nodes.push(DrawNode::ProgressRing {
                    center: c,
                    diameter: 20.0,
                    line_width: theme.rounding.unsharpen,
                    value: it.value,
                    fill: ring_color,
                    track: fg.with_alpha(0.22),
                    filled_sector: false,
                });
                nodes.push(DrawNode::Icon {
                    rect: Rect::new(x + 2.0, rect.center_y() - 8.0, 16.0, 16.0),
                    spec: IconSpec::new(it.icon, theme.fonts.normal, 1.0, if warning { theme.col_error } else { fg }),
                });
                x += 20.0;
            }
            ResourceStyle::Text => {
                nodes.push(DrawNode::Text {
                    rect: Rect::new(x, rect.center_y() - 9.0, 30.0, 11.0),
                    text: it.label.to_string(),
                    style: TextStyle::body(&theme.font_main, theme.fonts.smallest, fg)
                        .weight(600)
                        .letter_spacing(0.6)
                        .align(TextAlign::Center),
                });
                nodes.push(DrawNode::ProgressBar {
                    rect: Rect::new(x, rect.center_y() + 4.0, 30.0, 4.0),
                    value: it.value,
                    fill: usage_color,
                    track: fg.with_alpha(0.2),
                    radius: 2.0,
                });
                x += 30.0;
            }
        }
        if cfg.resources.show_value {
            x += RESOURCE_VALUE_GAP;
            nodes.push(DrawNode::Text {
                rect: Rect::new(x, rect.y, val_w, rect.h),
                text: format!("{}", (it.value * 100.0).round() as i32),
                style: TextStyle::body(
                    &theme.font_numbers,
                    theme.fonts.small,
                    if fg_overridden { fg } else { theme.col_on_layer1 },
                )
                .numeric()
                .align(TextAlign::Center),
            });
            x += val_w;
        }
        x += RESOURCE_CHIP_GAP;
    }

    hits.push(HitRegion { rect, target: HitTarget::ResourcesWidget, z: 4 });
}

pub fn measure_network_speed_width(theme: &BarTheme) -> f32 {
    estimate_text_width("999.9 MB/s", theme.fonts.smallest, 0.0) + 23.0
}

pub fn emit_network_speed(
    rect: Rect,
    theme: &BarTheme,
    sampler: &NetworkSpeedSampler,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
    hits: &mut Vec<HitRegion>,
) {
    for (icon, rate, accent, dy) in [
        ("arrow_upward", sampler.upload_bps, theme.col_tertiary, -6.0),
        ("arrow_downward", sampler.download_bps, theme.col_primary, 6.0),
    ] {
        let cy = rect.center_y() + dy;
        nodes.push(DrawNode::Icon {
            rect: Rect::new(rect.x + 4.0, cy - 6.0, 12.0, 12.0),
            spec: IconSpec::new(icon, theme.fonts.smaller, 0.0, accent.with_alpha(if rate > 0.0 { 1.0 } else { 0.45 })),
        });
        nodes.push(DrawNode::Text {
            rect: Rect::new(rect.x + 19.0, cy - 6.0, (rect.w - 23.0).max(0.0), 12.0),
            text: format_rate(rate, false),
            style: TextStyle::body(&theme.font_numbers, theme.fonts.smallest, fg)
                .weight(500)
                .numeric()
                .align(TextAlign::Right),
        });
    }
    hits.push(HitRegion { rect, target: HitTarget::NetworkSpeedWidget, z: 4 });
}

pub fn battery_glyph_size(style: BatteryStyle, show_pct: bool) -> f32 {
    match style {
        BatteryStyle::Bar => 38.0,
        BatteryStyle::Ring => 38.0,
        BatteryStyle::Icon => if show_pct { 46.0 } else { 30.0 },
        BatteryStyle::Number => 30.0,
        BatteryStyle::Ios => 42.0,
        BatteryStyle::Macos => if show_pct { 56.0 } else { 35.0 },
        BatteryStyle::Windows => if show_pct { 58.0 } else { 36.0 },
    }
}

/// Renders all 7 `BatteryGlyph.qml` styles (`bar`, `ring`, `icon`, `number`, `ios`, `macos`, `windows`).
/// Uses string `BorderlessMode` (fixing QML `bool` typing bug).
pub fn emit_battery_indicator(
    rect: Rect,
    cfg: &BarConfig,
    theme: &BarTheme,
    snap: &BarSnapshot,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
    hits: &mut Vec<HitRegion>,
) {
    let b = &snap.battery;
    let pct = clamp01(b.percentage);
    let pct_val = (pct * 100.0).round() as i32;
    let show_bolt = cfg.battery.show_charging && b.is_charging && pct < 1.0;
    let show_pct = cfg.battery.show_percentage;
    let num = if show_pct { pct_val.to_string() } else { String::new() };
    let accent = if b.is_low_and_not_charging() { theme.col_error } else { fg };
    let cx = rect.center_x();
    let cy = rect.center_y();

    match cfg.battery.style {
        BatteryStyle::Bar => {
            let br = Rect::new(cx - 15.0, cy - 9.0, 30.0, 18.0);
            nodes.push(DrawNode::ProgressBar { rect: br, value: pct, fill: accent, track: accent.with_alpha(0.25), radius: 5.0 });
            if show_bolt {
                nodes.push(DrawNode::Icon {
                    rect: Rect::new(br.x + 2.0, cy - 6.0, 12.0, 12.0),
                    spec: IconSpec::new("bolt", 12.0, 1.0, theme.m3.surface),
                });
            }
            if !num.is_empty() {
                nodes.push(DrawNode::Text {
                    rect: br,
                    text: num,
                    style: TextStyle::body(&theme.font_numbers, 10.0, theme.m3.surface)
                        .numeric()
                        .weight(700)
                        .align(TextAlign::Center),
                });
            }
        }
        BatteryStyle::Ring => {
            nodes.push(DrawNode::ProgressRing {
                center: Vec2::new(cx, cy),
                diameter: 28.0,
                line_width: 3.0,
                value: pct,
                fill: accent,
                track: accent.with_alpha(0.25),
                filled_sector: false,
            });
            if show_bolt || (!show_pct && b.is_charging) {
                nodes.push(DrawNode::Icon {
                    rect: Rect::new(cx - 8.0, cy - 8.0, 16.0, 16.0),
                    spec: IconSpec::new("bolt", 16.0, 1.0, accent),
                });
            } else if show_pct {
                nodes.push(DrawNode::Text {
                    rect: Rect::new(cx - 12.0, cy - 7.0, 24.0, 14.0),
                    text: num,
                    style: TextStyle::body(&theme.font_numbers, if pct_val > 99 { 9.0 } else { 11.0 }, accent)
                        .numeric()
                        .weight(600)
                        .align(TextAlign::Center),
                });
            }
        }
        BatteryStyle::Icon => {
            let level = ((pct * 7.0).floor() as i32).min(6);
            let glyph = if show_bolt {
                "battery_android_bolt".to_string()
            } else if pct >= 0.97 {
                "battery_android_full".to_string()
            } else {
                format!("battery_android_{level}")
            };
            let ix = if show_pct { cx - 18.0 } else { cx - 11.0 };
            nodes.push(DrawNode::Icon {
                rect: Rect::new(ix, cy - 11.0, 22.0, 22.0),
                spec: IconSpec::new(glyph, theme.fonts.huge, 1.0, accent),
            });
            if show_pct {
                nodes.push(DrawNode::Text {
                    rect: Rect::new(ix + 22.0, cy - 8.0, 20.0, 16.0),
                    text: num,
                    style: TextStyle::body(&theme.font_numbers, theme.fonts.smaller, accent).numeric().weight(600),
                });
            }
        }
        BatteryStyle::Number => {
            let txt = if show_pct || !show_bolt { pct_val.to_string() } else { String::new() };
            if show_bolt {
                nodes.push(DrawNode::Icon {
                    rect: Rect::new(cx - 14.0, cy - 7.0, 14.0, 14.0),
                    spec: IconSpec::new("bolt", theme.fonts.small, 1.0, accent),
                });
            }
            if !txt.is_empty() {
                nodes.push(DrawNode::Text {
                    rect: Rect::new(rect.x + if show_bolt { 10.0 } else { 0.0 }, rect.y, rect.w, rect.h),
                    text: txt,
                    style: TextStyle::body(&theme.font_numbers, theme.fonts.normal, accent)
                        .numeric()
                        .weight(600)
                        .align(TextAlign::Center),
                });
            }
        }
        BatteryStyle::Ios => {
            let body = Rect::new(cx - 17.0, cy - 8.0, 30.0, 16.0);
            nodes.push(DrawNode::RoundedRect { rect: body, radii: Corners::all(5.0), fill: fg.with_alpha(0.28), border_width: 0.0, border_color: Rgba::TRANSPARENT });
            let fw = (body.w * pct).max(body.h);
            let fill_c = if b.is_charging {
                theme.col_success
            } else if b.is_low {
                Rgba::from_hex("#E3C65A").unwrap_or(theme.col_tertiary)
            } else {
                fg
            };
            nodes.push(DrawNode::RoundedRect { rect: Rect::new(body.x, body.y, fw.min(body.w), body.h), radii: Corners::all(5.0), fill: fill_c, border_width: 0.0, border_color: Rgba::TRANSPARENT });
            nodes.push(DrawNode::RoundedRect { rect: Rect::new(body.right() + 1.0, cy - 3.0, 2.0, 6.0), radii: Corners::all(1.0), fill: fg.with_alpha(0.45), border_width: 0.0, border_color: Rgba::TRANSPARENT });
            if show_bolt {
                nodes.push(DrawNode::Icon { rect: Rect::new(body.center_x() - 6.5, cy - 6.5, 13.0, 13.0), spec: IconSpec::new("bolt", 13.0, 1.0, theme.m3.surface) });
            } else if show_pct {
                nodes.push(DrawNode::Text {
                    rect: body,
                    text: num,
                    style: TextStyle::body(&theme.font_numbers, if pct_val > 99 { 9.0 } else { 11.0 }, theme.m3.surface).numeric().weight(700).align(TextAlign::Center),
                });
            }
        }
        BatteryStyle::Macos => {
            let mut bx = cx - 13.5;
            if show_pct {
                nodes.push(DrawNode::Text {
                    rect: Rect::new(rect.x, cy - 8.0, 22.0, 16.0),
                    text: num,
                    style: TextStyle::body(&theme.font_numbers, theme.fonts.smaller, fg).numeric().align(TextAlign::Right),
                });
                bx = rect.x + 26.0;
            }
            let body = Rect::new(bx, cy - 6.0, 24.0, 12.0);
            nodes.push(DrawNode::RoundedRect { rect: body, radii: Corners::all(3.5), fill: Rgba::TRANSPARENT, border_width: 1.0, border_color: fg.with_alpha(0.6) });
            let inner_w = ((body.w - 3.0) * pct).max(3.0);
            nodes.push(DrawNode::RoundedRect { rect: Rect::new(body.x + 1.5, body.y + 1.5, inner_w, body.h - 3.0), radii: Corners::all(2.0), fill: if b.is_charging { theme.col_success } else { accent }, border_width: 0.0, border_color: Rgba::TRANSPARENT });
            nodes.push(DrawNode::RoundedRect { rect: Rect::new(body.right() + 1.0, cy - 2.5, 2.0, 5.0), radii: Corners::all(1.0), fill: fg.with_alpha(0.6), border_width: 0.0, border_color: Rgba::TRANSPARENT });
            if show_bolt {
                nodes.push(DrawNode::Icon { rect: Rect::new(body.center_x() - 5.5, cy - 5.5, 11.0, 11.0), spec: IconSpec::new("bolt", 11.0, 1.0, theme.m3.surface) });
            }
        }
        BatteryStyle::Windows => {
            let body = Rect::new(rect.x + 4.0, cy - 7.0, 25.0, 14.0);
            nodes.push(DrawNode::RoundedRect { rect: body, radii: Corners::all(2.0), fill: Rgba::TRANSPARENT, border_width: 1.5, border_color: fg });
            let inner_w = ((body.w - 4.0) * pct).max(2.0);
            nodes.push(DrawNode::RoundedRect {
                rect: Rect::new(body.x + 2.0, body.y + 2.0, inner_w, body.h - 4.0),
                radii: Corners::all(1.0),
                fill: if b.is_charging { theme.col_success } else if b.is_low { theme.col_error } else { fg },
                border_width: 0.0,
                border_color: Rgba::TRANSPARENT,
            });
            nodes.push(DrawNode::RoundedRect { rect: Rect::new(body.right(), cy - 3.0, 2.5, 6.0), radii: Corners::all(1.0), fill: fg, border_width: 0.0, border_color: Rgba::TRANSPARENT });
            let mut tx = body.right() + 6.5;
            if show_bolt {
                nodes.push(DrawNode::Icon { rect: Rect::new(tx, cy - 7.0, 14.0, 14.0), spec: IconSpec::new("bolt", theme.fonts.small, 1.0, fg) });
                tx += 16.0;
            }
            if show_pct {
                nodes.push(DrawNode::Text { rect: Rect::new(tx, cy - 8.0, 22.0, 16.0), text: num, style: TextStyle::body(&theme.font_numbers, theme.fonts.smaller, fg).numeric() });
            }
        }
    }

    hits.push(HitRegion { rect, target: HitTarget::BatteryWidget, z: 4 });
}

pub fn emit_bluetooth(
    rect: Rect,
    theme: &BarTheme,
    snap: &BarSnapshot,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
    hits: &mut Vec<HitRegion>,
) {
    let icon = if !snap.bluetooth.enabled {
        "bluetooth_disabled"
    } else if !snap.bluetooth.connected_devices.is_empty() {
        "bluetooth_connected"
    } else {
        "bluetooth"
    };
    nodes.push(DrawNode::Icon {
        rect: Rect::new(rect.center_x() - 9.5, rect.center_y() - 9.5, 19.0, 19.0),
        spec: IconSpec::new(icon, theme.fonts.larger, 0.0, fg),
    });
    hits.push(HitRegion { rect, target: HitTarget::BluetoothWidget, z: 4 });
}

pub fn measure_system_icons_width(cfg: &BarConfig, snap: &BarSnapshot) -> f32 {
    let mut w = if cfg.corner_style.is_material() { 12.0 } else { 4.0 };
    w += 22.0; // volume
    if snap.audio.source_muted { w += 22.0; }
    w += 30.0; // xkb
    w += 22.0; // network
    w += 22.0; // bluetooth
    w += snap.peripheral_low_batteries.len() as f32 * 22.0;
    w += 22.0; // notif unread
    w
}

pub fn emit_system_icons(
    rect: Rect,
    cfg: &BarConfig,
    theme: &BarTheme,
    snap: &BarSnapshot,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
    hits: &mut Vec<HitRegion>,
) {
    hits.push(HitRegion { rect, target: HitTarget::SystemIconsArea, z: 3 });
    let mut x = rect.x + if cfg.corner_style.is_material() { 6.0 } else { 2.0 };
    let cy = rect.center_y();

    let vol_icon = if snap.audio.sink_muted {
        "volume_off"
    } else if snap.audio.sink_volume <= 0.33 {
        "volume_down"
    } else {
        "volume_up"
    };
    let vol_r = Rect::new(x, cy - 10.0, 20.0, 20.0);
    nodes.push(DrawNode::Icon { rect: vol_r, spec: IconSpec::new(vol_icon, 18.0, 0.0, fg) });
    hits.push(HitRegion { rect: vol_r, target: HitTarget::SystemIconsVolume, z: 5 });
    x += 22.0;

    if snap.audio.source_muted {
        nodes.push(DrawNode::Icon { rect: Rect::new(x, cy - 10.0, 20.0, 20.0), spec: IconSpec::new("mic_off", 18.0, 0.0, fg) });
        x += 22.0;
    }

    crate::bar::widgets_core::emit_xkb_indicator(Rect::new(x, rect.y, 28.0, rect.h), theme, snap, fg, nodes);
    x += 30.0;

    nodes.push(DrawNode::Icon { rect: Rect::new(x, cy - 10.0, 20.0, 20.0), spec: IconSpec::new(&snap.network.material_symbol, 18.0, 0.0, fg) });
    x += 22.0;

    let bt_icon = if !snap.bluetooth.enabled {
        "bluetooth_disabled"
    } else if !snap.bluetooth.connected_devices.is_empty() {
        "bluetooth_connected"
    } else {
        "bluetooth"
    };
    nodes.push(DrawNode::Icon { rect: Rect::new(x, cy - 10.0, 20.0, 20.0), spec: IconSpec::new(bt_icon, 18.0, 0.0, fg) });
    x += 22.0;

    for dev in &snap.peripheral_low_batteries {
        nodes.push(DrawNode::Icon {
            rect: Rect::new(x, cy - 10.0, 20.0, 20.0),
            spec: IconSpec::new(if dev.icon.is_empty() { "battery_alert" } else { &dev.icon }, 18.0, 1.0, theme.col_error),
        });
        x += 22.0;
    }

    crate::bar::widgets_core::emit_notification_unread_count(Rect::new(x, rect.y, 22.0, rect.h), cfg, theme, snap, fg, nodes);
}

pub const TRAY_TEXTURE_SOURCE_PREFIX: &str = "tex:";

pub fn format_texture_source(texture_id: u32) -> String {
    format!("{TRAY_TEXTURE_SOURCE_PREFIX}{texture_id}")
}

pub fn parse_texture_id_source(source: &str) -> Option<u32> {
    let id = source
        .strip_prefix(TRAY_TEXTURE_SOURCE_PREFIX)?
        .parse::<u32>()
        .ok()?;
    (id != 0).then_some(id)
}

pub fn is_resolved_image_source(source: &str) -> bool {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return false;
    }
    if parse_texture_id_source(trimmed).is_some() {
        return true;
    }
    let path = trimmed.strip_prefix("file://").unwrap_or(trimmed);
    path.starts_with('/') && std::path::Path::new(path).is_file()
}

/// Returns `true` when an icon name/path identifies a monochrome symbolic icon (e.g. `*-symbolic.svg`).
pub fn is_symbolic_icon_name(source: &str) -> bool {
    let trimmed = source.trim().to_ascii_lowercase();
    let stem = trimmed
        .strip_suffix(".svgz")
        .or_else(|| trimmed.strip_suffix(".svg"))
        .or_else(|| trimmed.strip_suffix(".png"))
        .unwrap_or(&trimmed);
    stem.ends_with("-symbolic")
}

/// Whether a tray item should be tinted with foreground ink (`DrawNode::Image { tint: Some(fg) }`).
pub fn should_tint_tray_icon(
    item: &crate::bar::snapshot::TrayItemSnapshot,
    monochrome: bool,
) -> bool {
    monochrome || is_symbolic_icon_name(&item.icon)
}

pub fn emit_systray_icon(
    rect: Rect,
    item: &crate::bar::snapshot::TrayItemSnapshot,
    monochrome: bool,
    theme: &BarTheme,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
) {
    // Emit `tint: Some(fg)` on monochrome or `-symbolic` tray icons so dark SVGs (e.g. Telegram)
    // render in `col_on_layer1` on dark glass.
    let apply_tint = should_tint_tray_icon(item, monochrome);
    let tint = apply_tint.then_some(fg);
    if let Some(tid) = item.texture_id.filter(|&id| id != 0) {
        nodes.push(DrawNode::Image {
            rect,
            source: format_texture_source(tid),
            radii: Corners::ZERO,
            monochrome: apply_tint,
            tint,
        });
    } else if is_resolved_image_source(&item.icon) {
        nodes.push(DrawNode::Image {
            rect,
            source: item.icon.clone(),
            radii: Corners::ZERO,
            monochrome: apply_tint,
            tint,
        });
    } else {
        let mono_src = if !item.title.trim().is_empty() {
            item.title.trim()
        } else {
            item.id.trim()
        };
        let r = rect.w.min(rect.h) * 0.5;
        nodes.push(DrawNode::RoundedRect {
            rect,
            radii: Corners::all(r),
            fill: fg.with_alpha(0.16),
            border_width: 0.0,
            border_color: Rgba::TRANSPARENT,
        });
        if let Some(ch) = mono_src.chars().find(|c| c.is_alphanumeric()) {
            nodes.push(DrawNode::Text {
                rect,
                text: ch.to_uppercase().to_string(),
                style: TextStyle::body(&theme.font_main, theme.fonts.smallest, fg)
                    .weight(600)
                    .align(TextAlign::Center),
            });
        } else {
            nodes.push(DrawNode::Icon {
                rect: rect.inset(3.0, 3.0, 3.0, 3.0),
                spec: IconSpec::new("widgets", 14.0, 0.0, fg),
            });
        }
    }
}

pub fn measure_systray_width(snap: &BarSnapshot) -> f32 {
    if snap.tray_items.is_empty() {
        return 0.0;
    }
    let pinned_count = snap.tray_items.iter().filter(|it| it.pinned).count();
    let has_unpinned = snap.tray_items.iter().any(|it| !it.pinned);
    (pinned_count + usize::from(has_unpinned)) as f32 * 22.0 + 4.0
}

#[allow(clippy::too_many_arguments)]
pub fn emit_systray(
    rect: Rect,
    cfg: &BarConfig,
    theme: &BarTheme,
    snap: &BarSnapshot,
    hovered_id: Option<&str>,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
    hits: &mut Vec<HitRegion>,
) {
    let mut x = rect.x + 2.0;
    let cy = rect.center_y();
    let has_unpinned = snap.tray_items.iter().any(|it| !it.pinned);
    if has_unpinned {
        let ov = Rect::new(x, cy - 10.0, 20.0, 20.0);
        nodes.push(DrawNode::Icon { rect: ov, spec: IconSpec::new("keyboard_arrow_down", 18.0, 0.0, fg) });
        hits.push(HitRegion { rect: ov, target: HitTarget::SysTrayOverflowButton, z: 5 });
        x += 22.0;
    }
    for item in snap.tray_items.iter().filter(|it| it.pinned) {
        let ir = Rect::new(x, cy - 10.0, 20.0, 20.0);
        emit_systray_icon(ir, item, cfg.tray_monochrome_icons, theme, fg, nodes);
        let hov = hovered_id == Some(item.id.as_str());
        PopupToolTipState {
            text: if !item.tooltip.is_empty() { item.tooltip.clone() } else { item.title.clone() },
            hovered: hov,
            extra_visible_condition: hov,
        }
        .emit(ir, theme, nodes);
        hits.push(HitRegion { rect: ir, target: HitTarget::SysTrayItem { id: item.id.clone() }, z: 5 });
        x += 22.0;
    }
}

pub fn measure_media_width(cfg: &BarConfig, theme: &BarTheme, snap: &BarSnapshot) -> f32 {
    if !snap.media.has_media() && !cfg.media.always_visible {
        return 0.0;
    }
    let text = if cfg.media.only_title || snap.media.track_artist.is_empty() {
        snap.media.track_title.clone()
    } else {
        format!("{} - {}", snap.media.track_title, snap.media.track_artist)
    };
    let text_w = estimate_text_width(&text, theme.fonts.small, 0.0);
    let chrome = if cfg.corner_style.is_material() { 24.0 + 40.0 + 26.0 + 18.0 } else { 28.0 + 8.0 };
    (text_w + chrome).clamp(cfg.media.min_width, cfg.media.max_width)
}

pub fn emit_media(
    rect: Rect,
    cfg: &BarConfig,
    theme: &BarTheme,
    snap: &BarSnapshot,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
    hits: &mut Vec<HitRegion>,
) {
    let title = if snap.media.track_title.is_empty() { "No media" } else { &snap.media.track_title };
    let text = if cfg.media.only_title || snap.media.track_artist.is_empty() {
        title.to_string()
    } else {
        format!("{title} - {}", snap.media.track_artist)
    };
    if cfg.corner_style.is_material() {
        let art = Rect::new(rect.x + 4.0, rect.center_y() - 12.0, 24.0, 24.0);
        if !snap.media.track_art_url.is_empty() {
            nodes.push(DrawNode::Image { rect: art, source: snap.media.track_art_url.clone(), radii: Corners::all(12.0), monochrome: false, tint: None });
        } else {
            nodes.push(DrawNode::Icon { rect: art.inset(4.0, 4.0, 4.0, 4.0), spec: IconSpec::new("music_note", 16.0, 1.0, fg) });
        }
        let next_r = Rect::new(rect.right() - 30.0, rect.center_y() - 13.0, 26.0, 26.0);
        let play_r = Rect::new(next_r.x - 44.0, rect.center_y() - 11.5, 40.0, 23.0);
        nodes.push(DrawNode::RoundedRect { rect: play_r, radii: Corners::all(11.5), fill: theme.col_primary, border_width: 0.0, border_color: Rgba::TRANSPARENT });
        nodes.push(DrawNode::Icon {
            rect: Rect::new(play_r.center_x() - 8.0, play_r.center_y() - 8.0, 16.0, 16.0),
            spec: IconSpec::new(if snap.media.is_playing { "pause" } else { "play_arrow" }, 16.0, 1.0, theme.col_on_primary),
        });
        hits.push(HitRegion { rect: play_r, target: HitTarget::MediaPlayPause, z: 5 });

        nodes.push(DrawNode::RoundedRect { rect: next_r, radii: Corners::all(13.0), fill: theme.col_secondary_container, border_width: 0.0, border_color: Rgba::TRANSPARENT });
        nodes.push(DrawNode::Icon { rect: next_r.inset(5.0, 5.0, 5.0, 5.0), spec: IconSpec::new("skip_next", 16.0, 1.0, theme.col_on_secondary_container) });
        hits.push(HitRegion { rect: next_r, target: HitTarget::MediaNext, z: 5 });

        nodes.push(DrawNode::Text {
            rect: Rect::new(art.right() + 6.0, rect.y, (play_r.x - art.right() - 12.0).max(0.0), rect.h),
            text,
            style: TextStyle::body(&theme.font_main, theme.fonts.small, fg).elide(),
        });
    } else {
        nodes.push(DrawNode::ProgressRing { center: Vec2::new(rect.x + 14.0, rect.center_y()), diameter: 20.0, line_width: 2.0, value: snap.media.position_ratio, fill: fg, track: fg.with_alpha(0.25), filled_sector: true });
        nodes.push(DrawNode::Icon { rect: Rect::new(rect.x + 7.0, rect.center_y() - 7.0, 14.0, 14.0), spec: IconSpec::new("music_note", 14.0, 1.0, fg) });
        nodes.push(DrawNode::Text { rect: Rect::new(rect.x + 28.0, rect.y, (rect.w - 34.0).max(0.0), rect.h), text, style: TextStyle::body(&theme.font_main, theme.fonts.small, fg).elide() });
    }
    hits.push(HitRegion { rect, target: HitTarget::MediaWidget, z: 3 });
}

pub fn measure_ai_usage_width(theme: &BarTheme, snap: &BarSnapshot) -> f32 {
    if snap.ai_usage.providers.is_empty() {
        return 0.0;
    }
    let mut w = 12.0;
    for p in &snap.ai_usage.providers {
        let pct = if p.is_codex && !p.available { "—".to_string() } else { format!("{}%", (p.percentage * 100.0).round() as i32) };
        w += 22.0 + estimate_text_width(&pct, theme.fonts.small, 0.0) + 6.0;
    }
    w
}

pub fn emit_ai_usage(
    rect: Rect,
    theme: &BarTheme,
    snap: &BarSnapshot,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
    hits: &mut Vec<HitRegion>,
) {
    let mut x = rect.x + 6.0;
    for p in &snap.ai_usage.providers {
        nodes.push(DrawNode::Image { rect: Rect::new(x, rect.center_y() - 8.0, 16.0, 16.0), source: p.icon.clone(), radii: Corners::ZERO, monochrome: true, tint: Some(fg) });
        x += 19.0;
        let pct = if p.is_codex && !p.available { "—".to_string() } else { format!("{}%", (p.percentage * 100.0).round() as i32) };
        let tw = estimate_text_width(&pct, theme.fonts.small, 0.0) + 2.0;
        nodes.push(DrawNode::Text { rect: Rect::new(x, rect.y, tw, rect.h), text: pct, style: TextStyle::body(&theme.font_numbers, theme.fonts.small, fg).numeric() });
        x += tw + 8.0;
    }
    hits.push(HitRegion { rect, target: HitTarget::AiUsageWidget, z: 4 });
}

pub fn measure_weather_bar_width(cfg: &BarConfig, theme: &BarTheme, snap: &BarSnapshot) -> f32 {
    if !cfg.weather.enable {
        return 0.0;
    }
    let temp = if snap.weather.temp.is_empty() { "--°" } else { &snap.weather.temp };
    22.0 + estimate_text_width(temp, theme.fonts.small, 0.0) + if cfg.corner_style.is_material() { 0.0 } else { 8.0 }
}

pub fn emit_weather_bar(
    rect: Rect,
    theme: &BarTheme,
    snap: &BarSnapshot,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
    hits: &mut Vec<HitRegion>,
) {
    let icon = if snap.weather.icon_name.is_empty() { "cloud" } else { &snap.weather.icon_name };
    let temp = if snap.weather.temp.is_empty() { "--°" } else { &snap.weather.temp };
    nodes.push(DrawNode::Icon { rect: Rect::new(rect.x + 4.0, rect.center_y() - 9.0, 18.0, 18.0), spec: IconSpec::new(icon, theme.fonts.normal, 0.0, fg) });
    nodes.push(DrawNode::Text { rect: Rect::new(rect.x + 24.0, rect.y, (rect.w - 28.0).max(0.0), rect.h), text: temp.to_string(), style: TextStyle::body(&theme.font_numbers, theme.fonts.small, fg).numeric() });
    hits.push(HitRegion { rect, target: HitTarget::WeatherWidget, z: 4 });
}

pub fn emit_updates_count(
    rect: Rect,
    cfg: &BarConfig,
    theme: &BarTheme,
    snap: &BarSnapshot,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
    hits: &mut Vec<HitRegion>,
) {
    let u = &snap.updates;
    if cfg.corner_style.is_material() {
        let cr = Rect::new(rect.center_x() - 12.0, rect.center_y() - 12.0, 24.0, 24.0);
        let (bg, on_bg) = if u.error {
            (theme.col_error, theme.col_on_error)
        } else if u.count > 0 {
            (theme.col_tertiary, theme.col_on_tertiary)
        } else {
            (theme.col_primary, theme.col_on_primary)
        };
        nodes.push(DrawNode::RoundedRect { rect: cr, radii: Corners::all(12.0), fill: bg, border_width: 0.0, border_color: Rgba::TRANSPARENT });
        let label = if u.checking { "…".to_string() } else { u.count.to_string() };
        nodes.push(DrawNode::Text { rect: cr, text: label, style: TextStyle::body(&theme.font_numbers, theme.fonts.smaller, on_bg).numeric().weight(600).align(TextAlign::Center) });
    } else if u.checking {
        nodes.push(DrawNode::Icon { rect: Rect::new(rect.center_x() - 8.0, rect.center_y() - 8.0, 16.0, 16.0), spec: IconSpec::new("progress_activity", 16.0, 0.0, fg) });
    } else {
        let c = if u.error { theme.col_error } else { fg };
        nodes.push(DrawNode::Icon { rect: Rect::new(rect.x + 4.0, rect.center_y() - 8.0, 16.0, 16.0), spec: IconSpec::new("update", 16.0, 0.0, c) });
        nodes.push(DrawNode::Text { rect: Rect::new(rect.x + 22.0, rect.y, (rect.w - 24.0).max(0.0), rect.h), text: u.count.to_string(), style: TextStyle::body(&theme.font_numbers, theme.fonts.small, c).numeric() });
    }
    hits.push(HitRegion { rect, target: HitTarget::UpdatesWidget, z: 4 });
}

pub fn enabled_util_buttons(cfg: &BarConfig) -> Vec<UtilButtonKind> {
    let u = &cfg.util_buttons;
    let mut out = Vec::new();
    if u.show_screen_snip { out.push(UtilButtonKind::ScreenSnip); }
    if u.show_color_picker { out.push(UtilButtonKind::ColorPicker); }
    if u.show_screen_record { out.push(UtilButtonKind::ScreenRecord); }
    if u.show_keyboard_toggle { out.push(UtilButtonKind::KeyboardToggle); }
    if u.show_wallpaper_toggle { out.push(UtilButtonKind::WallpaperToggle); }
    if u.show_mic_toggle { out.push(UtilButtonKind::MicToggle); }
    if u.show_dark_mode_toggle { out.push(UtilButtonKind::DarkModeToggle); }
    if u.show_performance_profile_toggle { out.push(UtilButtonKind::PerformanceProfileToggle); }
    out
}

pub fn measure_util_buttons_width(
    cfg: &BarConfig,
    hovered: Option<UtilButtonKind>,
    snap: &BarSnapshot,
    di_enabled: bool,
) -> f32 {
    let btns = enabled_util_buttons(cfg);
    if btns.is_empty() {
        return 0.0;
    }
    let is_material = cfg.corner_style.is_material();
    let spacing = if is_material { 2.0 } else { 4.0 };
    let mut w = (btns.len() - 1) as f32 * spacing + if is_material { 0.0 } else { 4.0 };
    for b in btns {
        let expanded = is_material && (hovered == Some(b) || (b == UtilButtonKind::ScreenRecord && snap.globals.is_recording));
        w += if expanded { 54.0 } else { 26.0 };
        if !is_material && b == UtilButtonKind::ScreenRecord && snap.globals.is_recording && !di_enabled {
            w += 48.0;
        }
    }
    w
}

#[allow(clippy::too_many_arguments)]
pub fn emit_util_buttons(
    rect: Rect,
    cfg: &BarConfig,
    theme: &BarTheme,
    snap: &BarSnapshot,
    hovered: Option<UtilButtonKind>,
    recording_elapsed_s: u64,
    di_enabled: bool,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
    hits: &mut Vec<HitRegion>,
) {
    let is_material = cfg.corner_style.is_material();
    let spacing = if is_material { 2.0 } else { 4.0 };
    let mut x = rect.x + if is_material { 0.0 } else { 2.0 };
    let cy = rect.center_y();

    for kind in enabled_util_buttons(cfg) {
        let is_rec_btn = kind == UtilButtonKind::ScreenRecord && snap.globals.is_recording;
        let is_hov = hovered == Some(kind) || is_rec_btn;
        let bw = if is_material && is_hov { 54.0 } else { 26.0 };
        let br = Rect::new(x, cy - 13.0, bw, 26.0);
        let (icon, fill_flag) = match kind {
            UtilButtonKind::ScreenSnip => ("screenshot_region", 1.0),
            UtilButtonKind::ColorPicker => ("colorize", 1.0),
            UtilButtonKind::ScreenRecord => (if is_rec_btn { "stop_circle" } else { "screen_record" }, 1.0),
            UtilButtonKind::KeyboardToggle => ("keyboard", 0.0),
            UtilButtonKind::WallpaperToggle => ("imagesmode", 0.0),
            UtilButtonKind::MicToggle => (if snap.audio.source_muted { "mic_off" } else { "mic" }, 0.0),
            UtilButtonKind::DarkModeToggle => (if theme.m3.darkmode { "light_mode" } else { "dark_mode" }, 0.0),
            UtilButtonKind::PerformanceProfileToggle => (snap.battery.power_profile.icon(), 0.0),
        };
        let bg = if is_rec_btn {
            theme.col_primary_container
        } else if is_material && is_hov {
            theme.col_secondary_container
        } else if is_hov {
            theme.col_layer1_hover
        } else {
            Rgba::TRANSPARENT
        };
        let radius = if is_rec_btn { theme.rounding.normal.min(13.0) } else { 13.0 };
        if bg.a > 0.0 {
            nodes.push(DrawNode::RoundedRect { rect: br, radii: Corners::all(radius), fill: bg, border_width: 0.0, border_color: Rgba::TRANSPARENT });
        }
        nodes.push(DrawNode::Icon {
            rect: Rect::new(br.center_x() - 8.5, br.center_y() - 8.5, 17.0, 17.0),
            spec: IconSpec::new(icon, theme.fonts.large, fill_flag, if is_rec_btn { theme.col_primary } else { fg }),
        });
        hits.push(HitRegion { rect: br, target: HitTarget::UtilButton(kind), z: 5 });
        x += bw;
        if !is_material && is_rec_btn && !di_enabled {
            nodes.push(DrawNode::Text {
                rect: Rect::new(x + 8.0, cy - 8.0, 40.0, 16.0),
                text: crate::bar::types::format_duration_mmss(recording_elapsed_s),
                style: TextStyle::body(&theme.font_numbers, theme.fonts.small, fg).numeric().letter_spacing(-0.3),
            });
            x += 48.0;
        }
        x += spacing;
    }
}
