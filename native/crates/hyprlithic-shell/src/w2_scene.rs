//! Converts all 8 Wave 2 shell module layouts into `hyprlithic_ui::Scene` -> ABI v1 `RenderBatchOwned`.

#![allow(dead_code)]

use crate::bar::config_theme::BarTheme;
use crate::desktop_menu::{DesktopMenuEntry, DesktopMenuState};
use crate::dropover::DropShelfState;
use crate::equalizer::EqualizerState;
use crate::media_controls::MediaControlsState;
use crate::overview::OverviewState;
use crate::scene_bridge::to_color;
use crate::sidebar_left::{DrawNode as SlDrawNode, SidebarLeftState, TextAlign as SlAlign};
use crate::sidebar_right::SidebarRightState;
use crate::wallpaper_selector::WallpaperSelectorState;
use hyprlithic_ui::{
    Color, ConcaveFillets, CornerRadii, GlassParams as UiGlassParams, GlassTier as UiGlassTier,
    ImageFit, NodeId, Point, Primitive, Rect, RenderBatchOwned, SceneBuilder,
    TextAlign as UiTextAlign, VerticalAlign, ZLayer, scene_to_render_batch,
};
use std::collections::HashMap;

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

fn push_rect(sb: &mut SceneBuilder, id: u64, z: ZLayer, rect: Rect, r: f32, color: Color, border: Option<(f32, Color)>) {
    sb.set_layer(z);
    sb.push_node(
        Some(NodeId(id)),
        rect,
        Primitive::SolidRect {
            radii: CornerRadii::uniform(r),
            color,
            border_width: border.map_or(0.0, |(w, _)| w),
            border_color: border.map_or(Color::TRANSPARENT, |(_, c)| c),
            fillets: ConcaveFillets::default(),
        },
        None,
    );
}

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

fn push_ico(sb: &mut SceneBuilder, id: u64, z: ZLayer, rect: Rect, glyph: &str, family: &str, size: f32, fill: f32, color: Color) {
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

/// 1. Sidebar Left (`build_view` -> `RenderBatchOwned`).
pub fn sidebar_left_to_batch(
    state: &SidebarLeftState,
    theme: &BarTheme,
    surface_w: f32,
    surface_h: f32,
    scale: f32,
    tier: UiGlassTier,
) -> RenderBatchOwned {
    let view = state.build_view(surface_w, surface_h);
    let mut sb = SceneBuilder::new(Rect::new(0.0, 0.0, surface_w, surface_h));
    let b = Rect::new(view.bounds.x, view.bounds.y, view.bounds.w, view.bounds.h);
    glass_card(&mut sb, 1, ZLayer::Overlay, b, 24.0, theme, tier, 0.68, "hyprlithic-sidebar");

    for (idx, node) in view.nodes.iter().enumerate() {
        let id = 10 + idx as u64;
        match node {
            SlDrawNode::RoundedRect { rect, corners, fill, border } => {
                sb.set_layer(ZLayer::Overlay);
                sb.push_node(
                    Some(NodeId(id)),
                    Rect::new(rect.x, rect.y, rect.w, rect.h),
                    Primitive::SolidRect {
                        radii: CornerRadii::new(corners.tl, corners.tr, corners.br, corners.bl),
                        color: Color::rgba(fill.r, fill.g, fill.b, fill.a),
                        border_width: border.map_or(0.0, |(w, _)| w),
                        border_color: border.map_or(Color::TRANSPARENT, |(_, c)| Color::rgba(c.r, c.g, c.b, c.a)),
                        fillets: ConcaveFillets::default(),
                    },
                    None,
                );
            }
            SlDrawNode::Text { rect, text, size_px, color, align, bold, monospace } => {
                let fam = if *monospace { "JetBrains Mono NF" } else { &theme.font_main };
                let al = match align {
                    SlAlign::Left => UiTextAlign::Start,
                    SlAlign::Center => UiTextAlign::Center,
                    SlAlign::Right => UiTextAlign::End,
                };
                push_txt(
                    &mut sb,
                    id,
                    ZLayer::Overlay,
                    Rect::new(rect.x, rect.y, rect.w, rect.h),
                    text,
                    fam,
                    *size_px,
                    if *bold { 600 } else { 450 },
                    Color::rgba(color.r, color.g, color.b, color.a),
                    al,
                    true,
                );
            }
            SlDrawNode::Icon { rect, name, size_px, color, filled } => {
                push_ico(
                    &mut sb,
                    id,
                    ZLayer::Overlay,
                    Rect::new(rect.x, rect.y, rect.w, rect.h),
                    name,
                    &theme.font_icon_material,
                    *size_px,
                    if *filled { 1.0 } else { 0.0 },
                    Color::rgba(color.r, color.g, color.b, color.a),
                );
            }
            SlDrawNode::Image { rect, corners, .. } => {
                sb.set_layer(ZLayer::Overlay);
                sb.push_node(
                    Some(NodeId(id)),
                    Rect::new(rect.x, rect.y, rect.w, rect.h),
                    Primitive::SolidRect {
                        radii: CornerRadii::new(corners.tl, corners.tr, corners.br, corners.bl),
                        color: to_color(theme.col_primary_container),
                        border_width: 0.0,
                        border_color: Color::TRANSPARENT,
                        fillets: ConcaveFillets::default(),
                    },
                    None,
                );
            }
            SlDrawNode::ProgressSpinner { center_x, center_y, radius, color } => {
                sb.set_layer(ZLayer::Overlay);
                sb.push_node(
                    Some(NodeId(id)),
                    Rect::new(center_x - radius, center_y - radius, radius * 2.0, radius * 2.0),
                    Primitive::ProgressRing {
                        progress: 0.65,
                        track_width: 2.5,
                        track_color: Color::TRANSPARENT,
                        fill_color: Color::rgba(color.r, color.g, color.b, color.a),
                        start_angle_rad: 0.0,
                        rounded_caps: true,
                        filled_mode: false,
                    },
                    None,
                );
            }
        }
    }
    scene_to_render_batch(&sb.build(), scale, false, &[])
}

/// 2. Sidebar Right (`build_layout` -> Quick Header, Toggles Grid, Active Sections).
pub fn sidebar_right_to_batch(
    state: &SidebarRightState,
    theme: &BarTheme,
    surface_w: f32,
    surface_h: f32,
    scale: f32,
    tier: UiGlassTier,
) -> RenderBatchOwned {
    let layout = state.build_layout(surface_w, surface_h);
    let mut sb = SceneBuilder::new(Rect::new(0.0, 0.0, surface_w, surface_h));
    let pr = Rect::new(layout.panel_rect.x, layout.panel_rect.y, layout.panel_rect.width, layout.panel_rect.height);
    glass_card(&mut sb, 1, ZLayer::Overlay, pr, 24.0, theme, tier, 0.66, "hyprlithic-sidebar");

    let fg = to_color(theme.col_on_layer1);
    let fg_dim = to_color(theme.col_subtext);
    let mut id = 10u64;

    // Header bar
    let hr = Rect::new(layout.header_rect.x, layout.header_rect.y, layout.header_rect.width, layout.header_rect.height);
    push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(hr.x + 8.0, hr.y, 160.0, hr.height_safe()), state.header.uptime_badge(), &theme.font_main, 13.0, 600, fg, UiTextAlign::Start, false);
    id += 1;
    if let Some(bat) = state.header.battery_badge() {
        push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(hr.right() - 120.0, hr.y, 64.0, hr.h), bat, &theme.font_numbers, 12.5, 600, to_color(theme.col_primary), UiTextAlign::End, false);
        id += 1;
    }
    push_ico(&mut sb, id, ZLayer::Overlay, Rect::new(hr.right() - 42.0, hr.y + 4.0, 32.0, 32.0), "power_settings_new", &theme.font_icon_material, 20.0, 0.0, fg);
    id += 1;

    // Quick toggles rows (pill/squircle M3 Expressive)
    let mut ty = layout.tab_bar_rect.y + layout.tab_bar_rect.height + 14.0;
    let gap = 8.0;
    let grid_w = pr.w - 32.0;
    for row in &layout.toggle_rows {
        let total_span: f32 = row.iter().map(|t| t.span.max(1) as f32).sum::<f32>().max(1.0);
        let avail_w = grid_w - gap * (row.len().saturating_sub(1) as f32);
        let mut tx = pr.x + 16.0;
        for t in row {
            let tw = avail_w * (t.span.max(1) as f32 / total_span);
            let r = Rect::new(tx, ty, tw, 44.0);
            let bg = if t.active { to_color(theme.col_primary) } else { to_color(theme.col_surface_container_high.with_alpha(0.75)) };
            let ic = if t.active { to_color(theme.col_on_primary) } else { fg };
            push_rect(&mut sb, id, ZLayer::Overlay, r, t.corner_radius.min(22.0), bg, None);
            id += 1;
            push_ico(&mut sb, id, ZLayer::Overlay, Rect::new(r.x + 6.0, r.y, 32.0, r.h), t.icon, &theme.font_icon_material, 18.0, if t.active { 1.0 } else { 0.0 }, ic);
            id += 1;
            if r.w > 96.0 {
                push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(r.x + 40.0, r.y, r.w - 48.0, r.h), t.label, &theme.font_main, 11.5, 550, ic, UiTextAlign::Start, true);
                id += 1;
            }
            tx += tw + gap;
        }
        ty += 52.0;
    }

    // Active section cards (real Sliders + grouped Notifications preview)
    let pri = to_color(theme.col_primary);
    for item in &layout.items {
        let ir = Rect::new(item.rect.x, item.rect.y, item.rect.width, item.rect.height);
        if ir.y < ty {
            continue;
        }
        push_rect(&mut sb, id, ZLayer::Overlay, ir, item.corner_radius, to_color(theme.col_surface_container.with_alpha(0.58)), Some((1.0, Color::rgba(1.0, 1.0, 1.0, 0.09))));
        id += 1;
        match item.section {
            crate::sidebar_right::SidebarSectionKey::Sliders => {
                let sliders: [(&str, f32, &str); 3] = [
                    ("volume_up", 0.72, "72%"),
                    ("brightness_6", 0.84, "84%"),
                    ("nightlight", 0.42, "4200K"),
                ];
                let row_h = ((ir.h - 16.0) / sliders.len() as f32).clamp(24.0, 34.0);
                for (si, (icon, ratio, label)) in sliders.iter().enumerate() {
                    let ry = ir.y + 8.0 + si as f32 * row_h;
                    push_ico(&mut sb, id, ZLayer::Overlay, Rect::new(ir.x + 10.0, ry, 24.0, row_h), icon, &theme.font_icon_material, 17.0, 1.0, pri);
                    id += 1;
                    let track_x = ir.x + 42.0;
                    let track_w = (ir.w - 104.0).max(40.0);
                    let track_y = ry + (row_h - 6.0) * 0.5;
                    push_rect(&mut sb, id, ZLayer::Overlay, Rect::new(track_x, track_y, track_w, 6.0), 3.0, Color::rgba(1.0, 1.0, 1.0, 0.16), None);
                    id += 1;
                    let fill_w = (track_w * ratio).max(6.0);
                    push_rect(&mut sb, id, ZLayer::Overlay, Rect::new(track_x, track_y, fill_w, 6.0), 3.0, pri, None);
                    id += 1;
                    push_rect(&mut sb, id, ZLayer::Overlay, Rect::new(track_x + fill_w - 7.0, ry + (row_h - 14.0) * 0.5, 14.0, 14.0), 7.0, Color::WHITE, Some((2.0, pri)));
                    id += 1;
                    push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(track_x + track_w + 8.0, ry, 46.0, row_h), *label, &theme.font_numbers, 11.0, 600, fg_dim, UiTextAlign::End, false);
                    id += 1;
                }
            }
            crate::sidebar_right::SidebarSectionKey::Notifications => {
                push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(ir.x + 14.0, ir.y + 8.0, ir.w - 28.0, 20.0), "Notifications", &theme.font_expressive, 13.0, 600, fg, UiTextAlign::Start, true);
                id += 1;
                let samples = [
                    ("chat", "Telegram", "2 unread · Build looks crisp!", "2m"),
                    ("notifications", "Hyprlithic", "AMD Radeon 660M · 0 idle ticks", "now"),
                ];
                let mut ny = ir.y + 32.0;
                for (icon, app, body, age) in samples {
                    if ny + 32.0 > ir.bottom() - 6.0 {
                        break;
                    }
                    let nr = Rect::new(ir.x + 10.0, ny, ir.w - 20.0, 32.0);
                    push_rect(&mut sb, id, ZLayer::Overlay, nr, 10.0, Color::rgba(1.0, 1.0, 1.0, 0.06), None);
                    id += 1;
                    push_ico(&mut sb, id, ZLayer::Overlay, Rect::new(nr.x + 6.0, nr.y, 24.0, nr.h), icon, &theme.font_icon_material, 15.0, 1.0, pri);
                    id += 1;
                    push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(nr.x + 34.0, nr.y + 2.0, nr.w - 80.0, 15.0), app, &theme.font_main, 11.0, 600, fg, UiTextAlign::Start, true);
                    id += 1;
                    push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(nr.right() - 42.0, nr.y + 2.0, 34.0, 15.0), age, &theme.font_main, 10.0, 450, fg_dim, UiTextAlign::End, false);
                    id += 1;
                    push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(nr.x + 34.0, nr.y + 15.0, nr.w - 44.0, 14.0), body, &theme.font_main, 10.5, 450, fg_dim, UiTextAlign::Start, true);
                    id += 1;
                    ny += 36.0;
                }
            }
            _ => {
                push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(ir.x + 14.0, ir.y + 10.0, ir.w - 28.0, 22.0), format!("{:?}", item.section), &theme.font_expressive, 13.5, 600, fg, UiTextAlign::Start, true);
                id += 1;
            }
        }
    }

    scene_to_render_batch(&sb.build(), scale, false, &[])
}

trait RectH {
    fn height_safe(self) -> f32;
}
impl RectH for Rect {
    fn height_safe(self) -> f32 {
        self.h
    }
}

/// 3. Overview & Unified Launcher.
pub fn overview_to_batch(
    state: &OverviewState,
    theme: &BarTheme,
    surface_w: f32,
    surface_h: f32,
    scale: f32,
    tier: UiGlassTier,
) -> RenderBatchOwned {
    let layout = state.build_layout();
    let mut sb = SceneBuilder::new(Rect::new(0.0, 0.0, surface_w, surface_h));
    push_rect(&mut sb, 1, ZLayer::Background, Rect::new(0.0, 0.0, surface_w, surface_h), 0.0, Color::rgba(0.02, 0.03, 0.06, 0.52), None);

    let fg = to_color(theme.col_on_layer1);
    let fg_dim = to_color(theme.col_subtext);
    let mut id = 10u64;

    // Search bar pill
    let sr = Rect::new((surface_w - 540.0) * 0.5, 36.0, 540.0, 48.0);
    glass_card(&mut sb, id, ZLayer::Overlay, sr, 24.0, theme, tier, 0.65, "hyprlithic-overview");
    id += 1;
    push_ico(&mut sb, id, ZLayer::Overlay, Rect::new(sr.x + 12.0, sr.y, 32.0, sr.h), "search", &theme.font_icon_material, 20.0, 0.0, to_color(theme.col_primary));
    id += 1;
    let q = if layout.search_query.is_empty() { "Search apps, windows, clipboard, emojis…" } else { &layout.search_query };
    push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(sr.x + 48.0, sr.y, sr.w - 64.0, sr.h), q, &theme.font_main, 14.5, 500, if layout.search_query.is_empty() { fg_dim } else { fg }, UiTextAlign::Start, true);
    id += 1;

    // Scale board nicely into viewport center
    let bw = layout.board_rect.w.max(1.0);
    let bh = layout.board_rect.h.max(1.0);
    let fit = ((surface_w - 96.0) / bw).min((surface_h - 160.0) / bh).min(1.0);
    let ox = (surface_w - bw * fit) * 0.5;
    let oy = 112.0;

    let grid_r = Rect::new(ox, oy, bw * fit, bh * fit);
    glass_card(&mut sb, id, ZLayer::Overlay, grid_r, 26.0, theme, tier, 0.52, "hyprlithic-overview");
    id += 1;

    for cell in &layout.workspaces {
        let cr = Rect::new(ox + cell.rect.x * fit, oy + cell.rect.y * fit, cell.rect.w * fit, cell.rect.h * fit);
        let border = if cell.is_active {
            Some((2.0, to_color(theme.col_primary)))
        } else {
            Some((1.0, Color::rgba(1.0, 1.0, 1.0, 0.10)))
        };
        push_rect(&mut sb, id, ZLayer::Overlay, cr, 14.0, to_color(theme.col_surface_container_low.with_alpha(0.65)), border);
        id += 1;
        push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(cr.x + 8.0, cr.y + 6.0, 28.0, 18.0), cell.workspace_id.to_string(), &theme.font_numbers, 11.5, 600, if cell.is_active { to_color(theme.col_primary) } else { fg_dim }, UiTextAlign::Start, false);
        id += 1;
    }

    for wc in &layout.windows {
        let wr = Rect::new(ox + wc.rect.x * fit, oy + wc.rect.y * fit, wc.rect.w * fit, wc.rect.h * fit);
        push_rect(&mut sb, id, ZLayer::Overlay, wr, 10.0, to_color(theme.col_primary_container.with_alpha(0.88)), Some((1.0, Color::rgba(1.0, 1.0, 1.0, 0.18))));
        id += 1;
        push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(wr.x + 6.0, wr.y + 4.0, (wr.w - 12.0).max(16.0), 18.0), &wc.class, &theme.font_main, 11.0, 600, to_color(theme.col_on_primary_container), UiTextAlign::Center, true);
        id += 1;
    }

    scene_to_render_batch(&sb.build(), scale, false, &[])
}

/// 4. Wallpaper Selector grid.
pub fn wallpaper_selector_to_batch(
    state: &WallpaperSelectorState,
    theme: &BarTheme,
    surface_w: f32,
    surface_h: f32,
    scale: f32,
    tier: UiGlassTier,
    thumb_textures: &HashMap<String, u32>,
) -> RenderBatchOwned {
    let layout = state.build_layout(surface_w - 168.0);
    let mut sb = SceneBuilder::new(Rect::new(0.0, 0.0, surface_w, surface_h));
    let panel = Rect::new(60.0, 48.0, surface_w - 120.0, surface_h - 96.0);
    glass_card(&mut sb, 1, ZLayer::Overlay, panel, 28.0, theme, tier, 0.62, "hyprlithic-overlay");

    let fg = to_color(theme.col_on_layer1);
    let fg_dim = to_color(theme.col_subtext);
    let mut id = 10u64;

    push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(panel.x + 24.0, panel.y + 18.0, 320.0, 30.0), "Wallpaper Selector", &theme.font_expressive, 20.0, 650, fg, UiTextAlign::Start, false);
    id += 1;
    push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(panel.right() - 280.0, panel.y + 22.0, 256.0, 22.0), format!("Page {}/{}  ·  {} items", layout.page + 1, layout.total_pages.max(1), layout.total_items), &theme.font_main, 12.0, 500, fg_dim, UiTextAlign::End, false);
    id += 1;

    let palette_swatches = [
        Color::rgba(0.75, 0.42, 0.14, 0.90),
        Color::rgba(0.18, 0.28, 0.56, 0.90),
        Color::rgba(0.16, 0.42, 0.36, 0.90),
        Color::rgba(0.46, 0.22, 0.48, 0.90),
        Color::rgba(0.24, 0.38, 0.52, 0.90),
        Color::rgba(0.58, 0.28, 0.22, 0.90),
    ];
    for (i, cell) in layout.cells.iter().enumerate() {
        let cr = Rect::new(panel.x + 24.0 + cell.x, panel.y + 68.0 + cell.y, cell.w, cell.h);
        if cr.bottom() > panel.bottom() - 16.0 {
            continue;
        }
        let border = if cell.selected {
            Some((2.5, to_color(theme.col_primary)))
        } else {
            Some((1.0, Color::rgba(1.0, 1.0, 1.0, 0.12)))
        };
        let tex = thumb_textures
            .get(&cell.id)
            .or_else(|| thumb_textures.get(&cell.label))
            .copied()
            .unwrap_or(0);
        if tex != 0 {
            sb.set_layer(ZLayer::Overlay);
            sb.push_node(
                Some(NodeId(id)),
                cr,
                Primitive::Image {
                    texture_id: tex as u64,
                    tint: None,
                    radii: CornerRadii::uniform(16.0),
                    fit: ImageFit::Cover,
                },
                None,
            );
            id += 1;
            if let Some(b) = border {
                push_rect(&mut sb, id, ZLayer::Overlay, cr, 16.0, Color::TRANSPARENT, Some(b));
                id += 1;
            }
        } else {
            push_rect(&mut sb, id, ZLayer::Overlay, cr, 16.0, palette_swatches[i % palette_swatches.len()], border);
            id += 1;
        }
        let strip = Rect::new(cr.x, cr.bottom() - 28.0, cr.w, 28.0);
        push_rect(&mut sb, id, ZLayer::Overlay, strip, 10.0, Color::rgba(0.0, 0.0, 0.0, 0.48), None);
        id += 1;
        push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(strip.x + 10.0, strip.y, strip.w - 20.0, strip.h), &cell.label, &theme.font_main, 12.0, 550, Color::WHITE, UiTextAlign::Start, true);
        id += 1;
    }

    scene_to_render_batch(&sb.build(), scale, false, &[])
}

/// 5. Media Controls floating card + synced LRC lyrics.
pub fn media_controls_to_batch(
    state: &MediaControlsState,
    theme: &BarTheme,
    surface_w: f32,
    surface_h: f32,
    scale: f32,
    tier: UiGlassTier,
) -> RenderBatchOwned {
    let mut sb = SceneBuilder::new(Rect::new(0.0, 0.0, surface_w, surface_h));
    let card = Rect::new((surface_w - 440.0) * 0.5, (surface_h - 320.0) * 0.5, 440.0, 320.0);
    glass_card(&mut sb, 1, ZLayer::Overlay, card, 28.0, theme, tier, 0.62, "hyprlithic-popup");

    let fg = to_color(theme.col_on_layer1);
    let fg_dim = to_color(theme.col_subtext);
    let mut id = 10u64;

    if let Some(p) = state.active_player() {
        let art = Rect::new(card.x + 22.0, card.y + 22.0, 96.0, 96.0);
        push_rect(&mut sb, id, ZLayer::Overlay, art, 18.0, to_color(theme.col_primary_container), None);
        id += 1;
        push_ico(&mut sb, id, ZLayer::Overlay, art, "music_note", &theme.font_icon_material, 42.0, 1.0, to_color(theme.col_on_primary_container));
        id += 1;

        push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(art.right() + 18.0, card.y + 28.0, 280.0, 26.0), &p.title, &theme.font_expressive, 19.0, 650, fg, UiTextAlign::Start, true);
        id += 1;
        push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(art.right() + 18.0, card.y + 56.0, 280.0, 20.0), format!("{}  ·  {}", p.artist, p.album), &theme.font_main, 12.5, 450, fg_dim, UiTextAlign::Start, true);
        id += 1;

        for (ci, glyph) in ["skip_previous", if p.is_playing { "pause" } else { "play_arrow" }, "skip_next", "graphic_eq"].iter().enumerate() {
            let cx = art.right() + 18.0 + ci as f32 * 48.0;
            let cr = Rect::new(cx, card.y + 84.0, 38.0, 38.0);
            let bg = if ci == 1 { to_color(theme.col_primary) } else { to_color(theme.col_surface_container_high.with_alpha(0.75)) };
            let ic = if ci == 1 { to_color(theme.col_on_primary) } else { fg };
            push_rect(&mut sb, id, ZLayer::Overlay, cr, 19.0, bg, None);
            id += 1;
            push_ico(&mut sb, id, ZLayer::Overlay, cr, glyph, &theme.font_icon_material, 20.0, 1.0, ic);
            id += 1;
        }

        let frac = p.progress();
        let tr = Rect::new(card.x + 22.0, card.y + 140.0, card.w - 44.0, 6.0);
        push_rect(&mut sb, id, ZLayer::Overlay, tr, 3.0, Color::rgba(1.0, 1.0, 1.0, 0.16), None);
        id += 1;
        push_rect(&mut sb, id, ZLayer::Overlay, Rect::new(tr.x, tr.y, tr.w * frac, tr.h), 3.0, to_color(theme.col_primary), None);
        id += 1;

        let active_idx = state.lyrics.active_index(p.position_secs);
        for (li, line) in state.lyrics.lines.iter().take(4).enumerate() {
            let is_cur = active_idx == Some(li);
            push_txt(
                &mut sb,
                id,
                ZLayer::Overlay,
                Rect::new(card.x + 22.0, card.y + 166.0 + li as f32 * 32.0, card.w - 44.0, 26.0),
                &line.text,
                &theme.font_main,
                if is_cur { 15.0 } else { 13.0 },
                if is_cur { 650 } else { 450 },
                if is_cur { to_color(theme.col_primary) } else { fg_dim },
                UiTextAlign::Center,
                true,
            );
            id += 1;
        }
    }

    scene_to_render_batch(&sb.build(), scale, false, &[])
}

/// 6. Equalizer 10-band ISO panel.
pub fn equalizer_to_batch(
    state: &EqualizerState,
    theme: &BarTheme,
    surface_w: f32,
    surface_h: f32,
    scale: f32,
    tier: UiGlassTier,
) -> RenderBatchOwned {
    let layout = state.build_layout();
    let mut sb = SceneBuilder::new(Rect::new(0.0, 0.0, surface_w, surface_h));
    let cw = layout.width.min(surface_w - 48.0).max(320.0);
    let ch = layout.height.min(surface_h - 48.0).max(240.0);
    let sx_scale = cw / layout.width.max(1.0);
    let card = Rect::new((surface_w - cw) * 0.5, (surface_h - ch) * 0.5, cw, ch);
    glass_card(&mut sb, 1, ZLayer::Overlay, card, 26.0, theme, tier, 0.62, "hyprlithic-popup");

    let fg = to_color(theme.col_on_layer1);
    let fg_dim = to_color(theme.col_subtext);
    let mut id = 10u64;

    push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(card.x + 24.0, card.y + 18.0, 220.0, 28.0), "Equalizer", &theme.font_expressive, 19.0, 650, fg, UiTextAlign::Start, false);
    id += 1;
    let badge = Rect::new(card.right() - 150.0, card.y + 18.0, 126.0, 28.0);
    push_rect(&mut sb, id, ZLayer::Overlay, badge, 14.0, to_color(theme.col_primary_container), None);
    id += 1;
    push_txt(&mut sb, id, ZLayer::Overlay, badge, &layout.preset_name, &theme.font_main, 12.0, 600, to_color(theme.col_on_primary_container), UiTextAlign::Center, true);
    id += 1;

    let sy = card.y + 68.0;
    let sh = (card.h - 118.0).max(120.0);
    for b in &layout.bands {
        let sx = card.x + (b.x + b.w * 0.5) * sx_scale;
        push_rect(&mut sb, id, ZLayer::Overlay, Rect::new(sx - 3.0, sy, 6.0, sh), 3.0, Color::rgba(1.0, 1.0, 1.0, 0.16), None);
        id += 1;
        let fill_h = sh * b.normalized.clamp(0.0, 1.0);
        push_rect(&mut sb, id, ZLayer::Overlay, Rect::new(sx - 3.0, sy + sh - fill_h, 6.0, fill_h), 3.0, to_color(theme.col_primary), None);
        id += 1;
        push_rect(&mut sb, id, ZLayer::Overlay, Rect::new(sx - 9.0, sy + sh - fill_h - 6.0, 18.0, 12.0), 6.0, Color::WHITE, None);
        id += 1;
        push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(sx - 24.0, sy + sh + 10.0, 48.0, 18.0), b.label, &theme.font_numbers, 10.5, 500, fg_dim, UiTextAlign::Center, false);
        id += 1;
    }

    scene_to_render_batch(&sb.build(), scale, false, &[])
}

/// 7. Desktop Menu (+ submenu).
pub fn desktop_menu_to_batch(
    state: &DesktopMenuState,
    theme: &BarTheme,
    surface_w: f32,
    surface_h: f32,
    scale: f32,
    tier: UiGlassTier,
) -> RenderBatchOwned {
    let layout = state.build_layout(surface_w, surface_h);
    let mut sb = SceneBuilder::new(Rect::new(0.0, 0.0, surface_w, surface_h));
    let mr = Rect::new(layout.x, layout.y, layout.width, layout.height);
    glass_card(&mut sb, 1, ZLayer::Overlay, mr, 20.0, theme, tier, 0.66, "hyprlithic-popup");

    let fg = to_color(theme.col_on_layer1);
    let mut id = 10u64;
    let mut y = mr.y + 8.0;
    for entry in &layout.entries {
        match entry {
            DesktopMenuEntry::Divider => {
                push_rect(&mut sb, id, ZLayer::Overlay, Rect::new(mr.x + 14.0, y + 4.0, mr.w - 28.0, 1.0), 0.0, Color::rgba(1.0, 1.0, 1.0, 0.12), None);
                id += 1;
                y += 9.0;
            }
            DesktopMenuEntry::Item { icon, label, has_submenu, .. } => {
                push_ico(&mut sb, id, ZLayer::Overlay, Rect::new(mr.x + 12.0, y + 2.0, 26.0, 26.0), icon, &theme.font_icon_material, 18.0, 0.0, to_color(theme.col_primary));
                id += 1;
                push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(mr.x + 44.0, y, mr.w - 72.0, 30.0), label, &theme.font_main, 12.5, 500, fg, UiTextAlign::Start, true);
                id += 1;
                if *has_submenu {
                    push_ico(&mut sb, id, ZLayer::Overlay, Rect::new(mr.right() - 28.0, y + 2.0, 22.0, 26.0), "chevron_right", &theme.font_icon_material, 18.0, 0.0, fg);
                    id += 1;
                }
                y += 32.0;
            }
        }
    }

    if let Some((sx, sy, sw, sh)) = layout.submenu_rect {
        let sr = Rect::new(sx, sy, sw, sh);
        glass_card(&mut sb, 200, ZLayer::Overlay, sr, 18.0, theme, tier, 0.66, "hyprlithic-popup");
        for (wi, witem) in state.widgets.iter().take(10).enumerate() {
            let wy = sr.y + 8.0 + wi as f32 * 28.0;
            push_ico(&mut sb, 210 + wi as u64 * 2, ZLayer::Overlay, Rect::new(sr.x + 12.0, wy + 2.0, 22.0, 22.0), if witem.enabled { "check_box" } else { "check_box_outline_blank" }, &theme.font_icon_material, 16.0, if witem.enabled { 1.0 } else { 0.0 }, to_color(theme.col_primary));
            push_txt(&mut sb, 211 + wi as u64 * 2, ZLayer::Overlay, Rect::new(sr.x + 40.0, wy, sr.w - 52.0, 26.0), &witem.label, &theme.font_main, 12.0, 500, fg, UiTextAlign::Start, true);
        }
    }

    scene_to_render_batch(&sb.build(), scale, false, &[])
}

/// 8. Dropover floating drag-and-drop shelf.
pub fn dropover_to_batch(
    state: &DropShelfState,
    theme: &BarTheme,
    surface_w: f32,
    surface_h: f32,
    scale: f32,
    tier: UiGlassTier,
) -> RenderBatchOwned {
    let est_h = 96.0 + state.items.len() as f32 * 52.0;
    let layout = state.build_layout(surface_w, surface_h, est_h);
    let mut sb = SceneBuilder::new(Rect::new(0.0, 0.0, surface_w, surface_h));
    let sr = Rect::new(layout.x, layout.y, layout.width, est_h);
    glass_card(&mut sb, 1, ZLayer::Overlay, sr, 24.0, theme, tier, 0.64, "hyprlithic-overlay");

    let fg = to_color(theme.col_on_layer1);
    let fg_dim = to_color(theme.col_subtext);
    let mut id = 10u64;

    push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(sr.x + 20.0, sr.y + 16.0, 220.0, 26.0), format!("Drop Shelf ({})", state.items.len()), &theme.font_expressive, 16.5, 650, fg, UiTextAlign::Start, false);
    id += 1;
    for (i, item) in state.items.iter().enumerate() {
        let ir = Rect::new(sr.x + 16.0, sr.y + 52.0 + i as f32 * 52.0, sr.w - 32.0, 44.0);
        push_rect(&mut sb, id, ZLayer::Overlay, ir, 12.0, to_color(theme.col_surface_container_high.with_alpha(0.65)), None);
        id += 1;
        push_ico(&mut sb, id, ZLayer::Overlay, Rect::new(ir.x + 10.0, ir.y + 9.0, 26.0, 26.0), if item.is_image { "image" } else { "description" }, &theme.font_icon_material, 18.0, 0.0, to_color(theme.col_primary));
        id += 1;
        push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(ir.x + 42.0, ir.y + 6.0, ir.w - 86.0, 18.0), &item.file_name, &theme.font_main, 12.5, 550, fg, UiTextAlign::Start, true);
        id += 1;
        push_txt(&mut sb, id, ZLayer::Overlay, Rect::new(ir.x + 42.0, ir.y + 23.0, ir.w - 86.0, 16.0), &item.path, &theme.font_main, 10.5, 450, fg_dim, UiTextAlign::Start, true);
        id += 1;
        if item.pinned {
            push_ico(&mut sb, id, ZLayer::Overlay, Rect::new(ir.right() - 32.0, ir.y + 11.0, 22.0, 22.0), "push_pin", &theme.font_icon_material, 16.0, 1.0, to_color(theme.col_primary));
            id += 1;
        }
    }

    scene_to_render_batch(&sb.build(), scale, false, &[])
}
