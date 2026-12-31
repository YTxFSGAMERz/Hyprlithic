//! Converts all 6 Wave 3 shell modules (`settings`, `overlay`, `region_selector`,
//! `screen_translator`, `osk`, `vertical_bar`) into `hyprlithic_ui::Scene` -> ABI v1 `RenderBatchOwned`.

#![allow(dead_code)]

use crate::bar::config_theme::BarTheme;
use crate::osk::{KeyKind, OskState};
use crate::overlay::OverlayState;
use crate::region_selector::{RegionRect, RegionSelectorState, SnipAction};
use crate::scene_bridge::to_color;
use crate::screen_translator::ScreenTranslatorState;
use crate::settings::{DrawNode as SetDrawNode, SettingsState};
use crate::vertical_bar::{VerticalBarEdge, VerticalBarState};
use hyprlithic_ui::{
    Color, ConcaveFillets, CornerRadii, GlassParams as UiGlassParams, GlassTier as UiGlassTier,
    NodeId, Point, Primitive, Rect, RenderBatchOwned, SceneBuilder, TextAlign as UiTextAlign,
    VerticalAlign, ZLayer, scene_to_render_batch,
};

fn glass_card(
    sb: &mut SceneBuilder,
    id: u64,
    z: ZLayer,
    rect: Rect,
    radius: f32,
    theme: &BarTheme,
    tier: UiGlassTier,
    wash_alpha: f32,
    ns: &str,
) {
    let base = theme.col_layer1_base;
    let cr = CornerRadii::uniform(radius);
    sb.set_layer(z);
    sb.push_node(
        Some(NodeId(id + 90_000)),
        Rect::new(rect.x, rect.y + 4.0, rect.w, rect.h),
        Primitive::Shadow {
            radii: cr,
            blur: 20.0,
            spread: 0.0,
            offset: Point::new(0.0, 8.0),
            color: Color::rgba(0.0, 0.0, 0.0, 0.38),
        },
        None,
    );
    sb.push_glass(
        Some(NodeId(id)),
        rect,
        UiGlassParams {
            radii: [radius; 4],
            wash: [base.r, base.g, base.b, wash_alpha],
            opacity: 1.0,
            width: rect.w,
            height: rect.h,
            rim_width: 18.0,
            pull: 30.0,
            split: 0.08,
            haze: 2.2,
            vividness: 1.28,
            sheen: 0.68,
            flares: [0.0, 0.0],
            hangs: [0.0, 0.0],
            edge: 0.0,
        },
        tier,
        false,
        true,
        ns,
    );
    sb.push_node(
        Some(NodeId(id + 80_000)),
        rect,
        Primitive::SolidRect {
            radii: cr,
            color: Color::TRANSPARENT,
            border_width: 1.0,
            border_color: Color::rgba(1.0, 1.0, 1.0, 0.14),
            fillets: ConcaveFillets::default(),
        },
        None,
    );
}

fn push_rect(
    sb: &mut SceneBuilder,
    id: u64,
    z: ZLayer,
    rect: Rect,
    radius: f32,
    fill: Color,
    border: Option<(f32, Color)>,
) {
    sb.set_layer(z);
    sb.push_node(
        Some(NodeId(id)),
        rect,
        Primitive::SolidRect {
            radii: CornerRadii::uniform(radius),
            color: fill,
            border_width: border.map_or(0.0, |(w, _)| w),
            border_color: border.map_or(Color::TRANSPARENT, |(_, c)| c),
            fillets: ConcaveFillets::default(),
        },
        None,
    );
}

#[allow(clippy::too_many_arguments)]
fn push_txt(
    sb: &mut SceneBuilder,
    id: u64,
    z: ZLayer,
    rect: Rect,
    text: impl Into<String>,
    family: &str,
    size: f32,
    weight: u16,
    color: Color,
    align: UiTextAlign,
    ellipsis: bool,
) {
    let s = text.into();
    if s.is_empty() {
        return;
    }
    sb.set_layer(z);
    sb.push_node(
        Some(NodeId(id)),
        rect,
        Primitive::Text {
            text: s,
            font_family: family.to_string(),
            font_size: size,
            weight,
            width_axis: 100.0,
            fill_axis: None,
            opsz_axis: None,
            color,
            align,
            valign: VerticalAlign::Center,
            max_lines: 1,
            ellipsis,
            tabular_nums: false,
        },
        None,
    );
}

#[allow(clippy::too_many_arguments)]
fn push_ico(
    sb: &mut SceneBuilder,
    id: u64,
    z: ZLayer,
    rect: Rect,
    glyph: &str,
    family: &str,
    size: f32,
    fill: f32,
    color: Color,
) {
    sb.set_layer(z);
    sb.push_node(
        Some(NodeId(id)),
        rect,
        Primitive::Text {
            text: glyph.to_string(),
            font_family: family.to_string(),
            font_size: size,
            weight: 400,
            width_axis: 100.0,
            fill_axis: Some(fill),
            opsz_axis: Some(size.clamp(20.0, 48.0)),
            color,
            align: UiTextAlign::Center,
            valign: VerticalAlign::Center,
            max_lines: 1,
            ellipsis: false,
            tabular_nums: false,
        },
        None,
    );
}

/// 1. Settings window (sidebar nav + search bar + active page controls).
pub fn settings_to_batch(
    state: &SettingsState,
    theme: &BarTheme,
    surface_w: f32,
    surface_h: f32,
    scale: f32,
    tier: UiGlassTier,
) -> RenderBatchOwned {
    let view = state.build_view(surface_w, surface_h);
    let mut sb = SceneBuilder::new(Rect::new(0.0, 0.0, surface_w, surface_h));
    let panel = Rect::new(36.0, 28.0, surface_w - 72.0, surface_h - 56.0);
    glass_card(&mut sb, 1, ZLayer::Overlay, panel, 28.0, theme, tier, 0.66, "hyprlithic-settings");

    let fg = to_color(theme.col_on_layer1);
    let fg_dim = to_color(theme.col_subtext);
    let pri = to_color(theme.col_primary);
    let mut id = 10u64;

    // Sidebar rail
    let nav_w = 216.0;
    let nav_r = Rect::new(panel.x + 12.0, panel.y + 12.0, nav_w, panel.h - 24.0);
    push_rect(&mut sb, id, ZLayer::Overlay, nav_r, 20.0, to_color(theme.col_surface_container_low.with_alpha(0.62)), Some((1.0, Color::rgba(1.0, 1.0, 1.0, 0.08))));
    id += 1;
    push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(nav_r.x + 16.0, nav_r.y + 12.0, nav_w - 32.0, 28.0), "Settings", &theme.font_expressive, 18.0, 700, fg, UiTextAlign::Start, false);
    id += 1;

    let mut ny = nav_r.y + 52.0;
    for item in &view.nav_items {
        if ny + 40.0 > nav_r.bottom() - 8.0 {
            break;
        }
        let active = item.id == view.current_page;
        let ir = Rect::new(nav_r.x + 10.0, ny, nav_w - 20.0, 38.0);
        if active {
            push_rect(&mut sb, id, ZLayer::Overlay, ir, 19.0, pri, None);
            id += 1;
        }
        let ic = if active { to_color(theme.col_on_primary) } else { fg_dim };
        let tc = if active { to_color(theme.col_on_primary) } else { fg };
        push_ico(&mut sb, id, ZLayer::Overlay, Rect::new(ir.x + 10.0, ir.y, 24.0, ir.h), item.icon, &theme.font_icon_material, 18.0, if active { 1.0 } else { 0.0 }, ic);
        id += 1;
        push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(ir.x + 42.0, ir.y, ir.w - 50.0, ir.h), item.label, &theme.font_main, 12.5, if active { 650 } else { 500 }, tc, UiTextAlign::Start, true);
        id += 1;
        ny += 42.0;
    }

    // Content column
    let cx = nav_r.right() + 20.0;
    let cw = (panel.right() - 20.0 - cx).max(200.0);
    let search_r = Rect::new(cx, panel.y + 18.0, cw, 40.0);
    push_rect(&mut sb, id, ZLayer::Overlay, search_r, 20.0, Color::rgba(1.0, 1.0, 1.0, 0.08), Some((1.0, Color::rgba(1.0, 1.0, 1.0, 0.14))));
    id += 1;
    push_ico(&mut sb, id, ZLayer::Overlay, Rect::new(search_r.x + 10.0, search_r.y, 28.0, search_r.h), "search", &theme.font_icon_material, 18.0, 0.0, fg_dim);
    id += 1;
    let q = if view.search_query.is_empty() { "Search settings (bar, glass, wallpaper, hyprland…)" } else { &view.search_query };
    push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(search_r.x + 42.0, search_r.y, search_r.w - 54.0, search_r.h), q, &theme.font_main, 12.5, 450, fg_dim, UiTextAlign::Start, true);
    id += 1;

    let mut cy = search_r.bottom() + 18.0;
    for node in &view.content {
        if cy + 36.0 > panel.bottom() - 18.0 {
            break;
        }
        match node {
            SetDrawNode::Section { title, icon } => {
                cy += 6.0;
                push_ico(&mut sb, id, ZLayer::Overlay, Rect::new(cx, cy, 24.0, 24.0), icon, &theme.font_icon_material, 17.0, 1.0, pri);
                id += 1;
                push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(cx + 30.0, cy, cw - 30.0, 24.0), title, &theme.font_expressive, 14.0, 650, fg, UiTextAlign::Start, true);
                id += 1;
                cy += 30.0;
            }
            SetDrawNode::Toggle { label, value, .. } => {
                let rr = Rect::new(cx, cy, cw, 38.0);
                push_rect(&mut sb, id, ZLayer::Overlay, rr, 12.0, Color::rgba(1.0, 1.0, 1.0, 0.05), None);
                id += 1;
                push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(rr.x + 14.0, rr.y, rr.w - 78.0, rr.h), label, &theme.font_main, 12.5, 500, fg, UiTextAlign::Start, true);
                id += 1;
                let sw = Rect::new(rr.right() - 56.0, rr.y + 8.0, 42.0, 22.0);
                push_rect(&mut sb, id, ZLayer::Overlay, sw, 11.0, if *value { pri } else { Color::rgba(1.0, 1.0, 1.0, 0.18) }, None);
                id += 1;
                let kx = if *value { sw.right() - 19.0 } else { sw.x + 3.0 };
                push_rect(&mut sb, id, ZLayer::Overlay, Rect::new(kx, sw.y + 3.0, 16.0, 16.0), 8.0, if *value { to_color(theme.col_on_primary) } else { fg }, None);
                id += 1;
                cy += 44.0;
            }
            SetDrawNode::Slider { label, value, min, max, .. } => {
                let rr = Rect::new(cx, cy, cw, 40.0);
                push_rect(&mut sb, id, ZLayer::Overlay, rr, 12.0, Color::rgba(1.0, 1.0, 1.0, 0.05), None);
                id += 1;
                push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(rr.x + 14.0, rr.y, 180.0, rr.h), label, &theme.font_main, 12.5, 500, fg, UiTextAlign::Start, true);
                id += 1;
                let ratio = ((value - min) / (max - min).max(0.001)).clamp(0.0, 1.0);
                let tx = rr.x + 210.0;
                let tw = (rr.right() - 70.0 - tx).max(80.0);
                let ty = rr.y + 17.0;
                push_rect(&mut sb, id, ZLayer::Overlay, Rect::new(tx, ty, tw, 6.0), 3.0, Color::rgba(1.0, 1.0, 1.0, 0.16), None);
                id += 1;
                push_rect(&mut sb, id, ZLayer::Overlay, Rect::new(tx, ty, (tw * ratio).max(6.0), 6.0), 3.0, pri, None);
                id += 1;
                push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(rr.right() - 62.0, rr.y, 48.0, rr.h), format!("{value:.2}"), &theme.font_numbers, 11.5, 600, fg_dim, UiTextAlign::End, false);
                id += 1;
                cy += 46.0;
            }
            SetDrawNode::Select { label, selected, .. } => {
                let rr = Rect::new(cx, cy, cw, 38.0);
                push_rect(&mut sb, id, ZLayer::Overlay, rr, 12.0, Color::rgba(1.0, 1.0, 1.0, 0.05), None);
                id += 1;
                push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(rr.x + 14.0, rr.y, 200.0, rr.h), label, &theme.font_main, 12.5, 500, fg, UiTextAlign::Start, true);
                id += 1;
                let pill = Rect::new(rr.right() - 140.0, rr.y + 6.0, 126.0, 26.0);
                push_rect(&mut sb, id, ZLayer::Overlay, pill, 13.0, Color::rgba(1.0, 1.0, 1.0, 0.12), None);
                id += 1;
                push_txt(&mut sb, id, ZLayer::Overlay, pill, selected, &theme.font_main, 11.5, 550, fg, UiTextAlign::Center, true);
                id += 1;
                cy += 44.0;
            }
            SetDrawNode::SpinBox { label, value, .. } => {
                let rr = Rect::new(cx, cy, cw, 38.0);
                push_rect(&mut sb, id, ZLayer::Overlay, rr, 12.0, Color::rgba(1.0, 1.0, 1.0, 0.05), None);
                id += 1;
                push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(rr.x + 14.0, rr.y, 220.0, rr.h), label, &theme.font_main, 12.5, 500, fg, UiTextAlign::Start, true);
                id += 1;
                push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(rr.right() - 80.0, rr.y, 64.0, rr.h), value.to_string(), &theme.font_numbers, 12.5, 650, pri, UiTextAlign::End, false);
                id += 1;
                cy += 44.0;
            }
            SetDrawNode::Text { label, value } => {
                push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(cx + 10.0, cy, cw * 0.45, 24.0), label, &theme.font_main, 12.0, 500, fg_dim, UiTextAlign::Start, true);
                id += 1;
                push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(cx + cw * 0.48, cy, cw * 0.50, 24.0), value, &theme.font_main, 12.0, 550, fg, UiTextAlign::End, true);
                id += 1;
                cy += 28.0;
            }
            SetDrawNode::Button { label, icon, .. } => {
                let br = Rect::new(cx, cy, 200.0, 34.0);
                push_rect(&mut sb, id, ZLayer::Overlay, br, 17.0, pri.with_alpha(0.22), Some((1.0, pri.with_alpha(0.55))));
                id += 1;
                push_ico(&mut sb, id, ZLayer::Overlay, Rect::new(br.x + 10.0, br.y, 22.0, br.h), icon, &theme.font_icon_material, 16.0, 1.0, pri);
                id += 1;
                push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(br.x + 36.0, br.y, br.w - 46.0, br.h), label, &theme.font_main, 12.0, 600, fg, UiTextAlign::Start, true);
                id += 1;
                cy += 42.0;
            }
            SetDrawNode::WidgetChip { name, .. } => {
                let br = Rect::new(cx, cy, 180.0, 30.0);
                push_rect(&mut sb, id, ZLayer::Overlay, br, 15.0, Color::rgba(1.0, 1.0, 1.0, 0.08), None);
                id += 1;
                push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(br.x + 12.0, br.y, br.w - 24.0, br.h), name, &theme.font_main, 11.5, 550, fg, UiTextAlign::Start, true);
                id += 1;
                cy += 34.0;
            }
            SetDrawNode::ProgressStep { current, total, label } => {
                push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(cx, cy, cw, 24.0), format!("Step {current}/{total} · {label}"), &theme.font_main, 12.0, 600, pri, UiTextAlign::Start, true);
                id += 1;
                cy += 28.0;
            }
        }
    }

    scene_to_render_batch(&sb.build(), scale, false, &[])
}

/// 2. Floating Overlay (`overlayToggle`) with active tool frames.
pub fn overlay_to_batch(
    state: &OverlayState,
    theme: &BarTheme,
    surface_w: f32,
    surface_h: f32,
    scale: f32,
    tier: UiGlassTier,
) -> RenderBatchOwned {
    let layout = state.layout();
    let mut sb = SceneBuilder::new(Rect::new(0.0, 0.0, surface_w, surface_h));
    let fg = to_color(theme.col_on_layer1);
    let fg_dim = to_color(theme.col_subtext);
    let pri = to_color(theme.col_primary);
    let mut id = 10u64;

    let sx = surface_w / state.screen_width.max(1.0);
    let sy = surface_h / state.screen_height.max(1.0);

    // Top control pill showing all 7 overlay tools
    let dock = Rect::new((surface_w - 580.0) * 0.5, 22.0, 580.0, 44.0);
    glass_card(&mut sb, id, ZLayer::Overlay, dock, 22.0, theme, tier, 0.65, "hyprlithic-overlay");
    id += 1;
    let tools = [
        ("point_scan", "Crosshair"),
        ("animation", "FPS"),
        ("imagesmode", "Image"),
        ("note_stack", "Notes"),
        ("screen_record", "Record"),
        ("browse_activity", "Stats"),
        ("volume_up", "Mixer"),
    ];
    let slot_w = (dock.w - 20.0) / tools.len() as f32;
    for (i, (icon, label)) in tools.iter().enumerate() {
        let tx = dock.x + 10.0 + i as f32 * slot_w;
        push_ico(&mut sb, id, ZLayer::Overlay, Rect::new(tx, dock.y + 4.0, 24.0, dock.h - 8.0), icon, &theme.font_icon_material, 16.0, 1.0, pri);
        id += 1;
        push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(tx + 24.0, dock.y, slot_w - 26.0, dock.h), *label, &theme.font_main, 11.0, 550, fg, UiTextAlign::Start, true);
        id += 1;
    }

    for w in &layout.widgets {
        let wr = Rect::new(
            (w.x * sx).clamp(16.0, surface_w - 180.0),
            (w.y * sy).clamp(80.0, surface_h - 120.0),
            (w.width * sx).clamp(160.0, surface_w * 0.42),
            (w.height * sy).clamp(110.0, surface_h * 0.45),
        );
        glass_card(&mut sb, id, ZLayer::Overlay, wr, 20.0, theme, tier, 0.62, "hyprlithic-overlay");
        id += 1;
        push_ico(&mut sb, id, ZLayer::Overlay, Rect::new(wr.x + 12.0, wr.y + 8.0, 24.0, 26.0), w.symbol, &theme.font_icon_material, 18.0, 1.0, pri);
        id += 1;
        push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(wr.x + 40.0, wr.y + 8.0, wr.w - 80.0, 26.0), w.title, &theme.font_expressive, 13.5, 650, fg, UiTextAlign::Start, true);
        id += 1;
        push_ico(&mut sb, id, ZLayer::Overlay, Rect::new(wr.right() - 34.0, wr.y + 8.0, 24.0, 26.0), "keep", &theme.font_icon_material, 15.0, if w.pinned { 1.0 } else { 0.0 }, if w.pinned { pri } else { fg_dim });
        id += 1;
        push_rect(&mut sb, id, ZLayer::Overlay, Rect::new(wr.x + 14.0, wr.y + 42.0, wr.w - 28.0, wr.h - 56.0), 12.0, Color::rgba(1.0, 1.0, 1.0, 0.05), None);
        id += 1;
        push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(wr.x + 24.0, wr.y + 52.0, wr.w - 48.0, 22.0), format!("{} · opacity {:.0}%", if w.pinned { "Pinned" } else { "Floating" }, w.opacity * 100.0), &theme.font_main, 11.5, 500, fg_dim, UiTextAlign::Start, true);
        id += 1;
    }

    scene_to_render_batch(&sb.build(), scale, false, &[])
}

/// 3. On-Screen Keyboard (`oskToggle`).
pub fn osk_to_batch(
    state: &OskState,
    theme: &BarTheme,
    surface_w: f32,
    surface_h: f32,
    scale: f32,
    tier: UiGlassTier,
) -> RenderBatchOwned {
    let layout = state.layout();
    let mut sb = SceneBuilder::new(Rect::new(0.0, 0.0, surface_w, surface_h));
    let panel = Rect::new(24.0, 16.0, surface_w - 48.0, surface_h - 32.0);
    glass_card(&mut sb, 1, ZLayer::Overlay, panel, 24.0, theme, tier, 0.68, "hyprlithic-osk");

    let fg = to_color(theme.col_on_layer1);
    let pri = to_color(theme.col_primary);
    let mut id = 10u64;

    let pad_x = 16.0;
    let pad_y = 14.0;
    let gap = 6.0;
    let avail_h = panel.h - pad_y * 2.0 - gap * (layout.rows.len().saturating_sub(1) as f32);
    let row_h = (avail_h / layout.rows.len().max(1) as f32).clamp(28.0, 48.0);
    let mut ry = panel.y + pad_y;

    for row in &layout.rows {
        let total_w: f32 = row.iter().map(|k| k.width.max(24.0)).sum::<f32>().max(1.0);
        let avail_w = panel.w - pad_x * 2.0 - gap * (row.len().saturating_sub(1) as f32);
        let mut rx = panel.x + pad_x;
        for k in row {
            let kw = avail_w * (k.width.max(24.0) / total_w);
            let kr = Rect::new(rx, ry, kw, row_h);
            if k.kind != KeyKind::Spacer {
                let bg = if k.active || k.pressed {
                    pri
                } else if matches!(k.kind, KeyKind::Modifier | KeyKind::LayerSwitch(_)) {
                    to_color(theme.col_surface_container_high.with_alpha(0.82))
                } else {
                    to_color(theme.col_surface_container.with_alpha(0.72))
                };
                let tc = if k.active || k.pressed { to_color(theme.col_on_primary) } else { fg };
                push_rect(&mut sb, id, ZLayer::Overlay, kr, 10.0, bg, Some((1.0, Color::rgba(1.0, 1.0, 1.0, 0.12))));
                id += 1;
                push_txt(&mut sb, id, ZLayer::Overlay, kr, k.label, &theme.font_main, if k.label.len() > 2 { 11.5 } else { 14.0 }, 550, tc, UiTextAlign::Center, false);
                id += 1;
            }
            rx += kw + gap;
        }
        ry += row_h + gap;
    }

    scene_to_render_batch(&sb.build(), scale, false, &[])
}

/// 4. Region Selector (`regionScreenshot` / `regionOcr` / `regionSearch` / `regionRecord`).
pub fn region_selector_to_batch(
    state: &RegionSelectorState,
    theme: &BarTheme,
    surface_w: f32,
    surface_h: f32,
    scale: f32,
    tier: UiGlassTier,
) -> RenderBatchOwned {
    let layout = state.layout();
    let mut sb = SceneBuilder::new(Rect::new(0.0, 0.0, surface_w, surface_h));
    let fg = to_color(theme.col_on_layer1);
    let pri = to_color(theme.col_primary);
    let mut id = 10u64;

    let sel = layout.selection.unwrap_or(RegionRect {
        x: surface_w * 0.24,
        y: surface_h * 0.20,
        width: surface_w * 0.52,
        height: surface_h * 0.50,
    });
    // Dim outside 4 strips leaving clear cutout for selected region
    let dim = Color::rgba(0.0, 0.0, 0.0, 0.48);
    push_rect(&mut sb, id, ZLayer::Background, Rect::new(0.0, 0.0, surface_w, sel.y.max(0.0)), 0.0, dim, None); id += 1;
    push_rect(&mut sb, id, ZLayer::Background, Rect::new(0.0, sel.y + sel.height, surface_w, (surface_h - (sel.y + sel.height)).max(0.0)), 0.0, dim, None); id += 1;
    push_rect(&mut sb, id, ZLayer::Background, Rect::new(0.0, sel.y, sel.x.max(0.0), sel.height), 0.0, dim, None); id += 1;
    push_rect(&mut sb, id, ZLayer::Background, Rect::new(sel.x + sel.width, sel.y, (surface_w - (sel.x + sel.width)).max(0.0), sel.height), 0.0, dim, None); id += 1;

    // Selection frame border + corner handles
    let sr = Rect::new(sel.x, sel.y, sel.width, sel.height);
    push_rect(&mut sb, id, ZLayer::Overlay, sr, 4.0, Color::TRANSPARENT, Some((2.5, pri)));
    id += 1;
    let badge = Rect::new(sr.x, (sr.y - 32.0).max(8.0), 170.0, 26.0);
    glass_card(&mut sb, id, ZLayer::Overlay, badge, 13.0, theme, tier, 0.72, "hyprlithic-overlay");
    id += 1;
    push_txt(&mut sb, id, ZLayer::Overlay, badge, format!("{}×{}", sel.width.round() as u32, sel.height.round() as u32), &theme.font_numbers, 12.0, 650, fg, UiTextAlign::Center, false);
    id += 1;

    // Bottom floating action pill bar
    let bar = Rect::new((surface_w - 460.0) * 0.5, (sr.bottom() + 16.0).min(surface_h - 68.0), 460.0, 48.0);
    glass_card(&mut sb, id, ZLayer::Overlay, bar, 24.0, theme, tier, 0.68, "hyprlithic-overlay");
    id += 1;
    let actions = [
        (SnipAction::Copy, "content_copy", "Copy"),
        (SnipAction::Search, "image_search", "Lens"),
        (SnipAction::CharRecognition, "text_fields", "OCR"),
        (SnipAction::Record, "videocam", "Record"),
    ];
    let aw = (bar.w - 20.0) / actions.len() as f32;
    for (i, (act, icon, label)) in actions.iter().enumerate() {
        let active = layout.action == *act;
        let ar = Rect::new(bar.x + 10.0 + i as f32 * aw, bar.y + 6.0, aw - 4.0, bar.h - 12.0);
        if active {
            push_rect(&mut sb, id, ZLayer::Overlay, ar, 18.0, pri, None);
            id += 1;
        }
        let c = if active { to_color(theme.col_on_primary) } else { fg };
        push_ico(&mut sb, id, ZLayer::Overlay, Rect::new(ar.x + 8.0, ar.y, 24.0, ar.h), icon, &theme.font_icon_material, 17.0, 1.0, c);
        id += 1;
        push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(ar.x + 34.0, ar.y, ar.w - 40.0, ar.h), *label, &theme.font_main, 12.0, 600, c, UiTextAlign::Start, false);
        id += 1;
    }

    scene_to_render_batch(&sb.build(), scale, false, &[])
}

/// 5. Screen Translator popup card (`screenTranslate`).
pub fn screen_translator_to_batch(
    state: &ScreenTranslatorState,
    theme: &BarTheme,
    surface_w: f32,
    surface_h: f32,
    scale: f32,
    tier: UiGlassTier,
) -> RenderBatchOwned {
    let layout = state.layout();
    let mut sb = SceneBuilder::new(Rect::new(0.0, 0.0, surface_w, surface_h));
    let card = Rect::new((surface_w - 480.0) * 0.5, (surface_h - 240.0) * 0.5, 480.0, 240.0);
    glass_card(&mut sb, 1, ZLayer::Overlay, card, 24.0, theme, tier, 0.70, "hyprlithic-overlay");
    let fg = to_color(theme.col_on_layer1);
    let fg_dim = to_color(theme.col_subtext);
    push_txt(&mut sb, 10, ZLayer::Overlay, Rect::new(card.x + 20.0, card.y + 14.0, card.w - 40.0, 28.0), format!("{}  →  {}", layout.source_lang, layout.target_lang), &theme.font_expressive, 15.0, 650, fg, UiTextAlign::Start, true);
    push_txt(&mut sb, 11, ZLayer::Overlay, Rect::new(card.x + 20.0, card.y + 60.0, card.w - 40.0, 60.0), if layout.source_text.is_empty() { "Select a screen region to recognize & translate" } else { &layout.source_text }, &theme.font_main, 12.5, 450, fg_dim, UiTextAlign::Start, true);
    push_txt(&mut sb, 12, ZLayer::Overlay, Rect::new(card.x + 20.0, card.y + 140.0, card.w - 40.0, 60.0), &layout.translated_text, &theme.font_main, 13.5, 600, fg, UiTextAlign::Start, true);
    scene_to_render_batch(&sb.build(), scale, false, &[])
}

/// 6. Vertical edge bar (`vertical_bar`).
pub fn vertical_bar_to_batch(
    state: &VerticalBarState,
    theme: &BarTheme,
    surface_w: f32,
    surface_h: f32,
    scale: f32,
    tier: UiGlassTier,
) -> RenderBatchOwned {
    let layout = state.layout(surface_h);
    let mut sb = SceneBuilder::new(Rect::new(0.0, 0.0, surface_w, surface_h));
    let bar_w = layout.width.clamp(42.0, 56.0);
    let bx = match layout.edge {
        VerticalBarEdge::Left => 8.0,
        VerticalBarEdge::Right => surface_w - bar_w - 8.0,
    };
    let bar_r = Rect::new(bx, 12.0, bar_w, surface_h - 24.0);
    glass_card(&mut sb, 1, ZLayer::Overlay, bar_r, 24.0, theme, tier, 0.68, "hyprlithic-bar");

    let fg = to_color(theme.col_on_layer1);
    let fg_dim = to_color(theme.col_subtext);
    let pri = to_color(theme.col_primary);
    let mut id = 10u64;

    // Top search / launcher icon
    push_ico(&mut sb, id, ZLayer::Overlay, Rect::new(bar_r.x, bar_r.y + 14.0, bar_r.w, 30.0), "search", &theme.font_icon_material, 19.0, 0.0, fg);
    id += 1;

    // Workspace pills stacked vertically
    let mut wy = bar_r.y + 58.0;
    for ws in &layout.workspaces {
        let pill = Rect::new(bar_r.x + (bar_r.w - 26.0) * 0.5, wy, 26.0, ws.height.max(22) as f32);
        let fill = if ws.active {
            pri
        } else if ws.occupied {
            Color::rgba(1.0, 1.0, 1.0, 0.14)
        } else {
            Color::TRANSPARENT
        };
        push_rect(&mut sb, id, ZLayer::Overlay, pill, 13.0, fill, None);
        id += 1;
        push_txt(&mut sb, id, ZLayer::Overlay, pill, ws.id.to_string(), &theme.font_numbers, 11.5, if ws.active { 700 } else { 500 }, if ws.active { to_color(theme.col_on_primary) } else if ws.occupied { fg } else { fg_dim }, UiTextAlign::Center, false);
        id += 1;
        wy += pill.h + 6.0;
    }

    // Center stacked clock (hour / minute / short date)
    let cy = bar_r.center_y() - 36.0;
    push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(bar_r.x, cy, bar_r.w, 22.0), &layout.clock.hour, &theme.font_numbers, 16.0, 700, fg, UiTextAlign::Center, false);
    id += 1;
    push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(bar_r.x, cy + 20.0, bar_r.w, 22.0), &layout.clock.minute, &theme.font_numbers, 16.0, 700, pri, UiTextAlign::Center, false);
    id += 1;
    if layout.clock.show_date {
        push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(bar_r.x, cy + 44.0, bar_r.w, 16.0), &layout.clock.date_short, &theme.font_main, 9.5, 500, fg_dim, UiTextAlign::Center, false);
        id += 1;
    }

    // Bottom resource chips + power button
    let mut ry = bar_r.bottom() - 50.0;
    if layout.has_power_button {
        push_ico(&mut sb, id, ZLayer::Overlay, Rect::new(bar_r.x, ry, bar_r.w, 34.0), "power_settings_new", &theme.font_icon_material, 19.0, 0.0, fg);
        id += 1;
    }
    for chip in layout.resources.iter().rev().take(4) {
        ry -= 38.0;
        let cr = Rect::new(bar_r.x + (bar_r.w - 30.0) * 0.5, ry, 30.0, 30.0);
        push_rect(&mut sb, id, ZLayer::Overlay, cr, 15.0, Color::rgba(1.0, 1.0, 1.0, 0.08), Some((1.5, pri.with_alpha(0.70))));
        id += 1;
        push_txt(&mut sb, id, ZLayer::Overlay, cr, format!("{}", chip.percent.round() as i32), &theme.font_numbers, 10.0, 650, fg, UiTextAlign::Center, false);
        id += 1;
    }

    scene_to_render_batch(&sb.build(), scale, false, &[])
}
