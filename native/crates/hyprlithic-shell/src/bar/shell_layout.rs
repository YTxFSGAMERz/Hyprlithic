//! Bar shell surface layout (`Bar.qml`), `BarContent.qml` three-section tabs & wrappers,
//! `BarGroup.qml` radii/borderless/glass rules, and `BarGroupStylePopup` state machine.

#![allow(dead_code)]

use crate::bar::config_theme::{
    BarConfig, BarTheme, BorderlessMode, CornerStyle, WidgetId, WidgetStyleOverride,
};
use crate::bar::types::{
    AnimatedScalar, CornerFilletQuadrant, Corners, DrawNode, EasingCurve, Edge, GlassFillets,
    GlassParams, GlassTier, HitRegion, HitTarget, MonitorLayout, Rect, Rgba, transparentize,
};

pub const STYLE_EDITOR_COLORS: &[&str] = &[
    "transparent",
    "layer0",
    "layer1",
    "layer2",
    "surfaceContainer",
    "primary",
    "primaryContainer",
    "secondary",
    "secondaryContainer",
    "tertiary",
    "tertiaryContainer",
    "errorContainer",
    "onError",
    "onLayer0",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarLayer {
    Top,
    Overlay,
}

/// Complete Wayland layer-shell configuration computed for one monitor's bar surface.
#[derive(Debug, Clone, PartialEq)]
pub struct BarSurfaceSpec {
    pub namespace: String,
    pub output_name: String,
    pub anchor_top: bool,
    pub anchor_bottom: bool,
    pub anchor_left: bool,
    pub anchor_right: bool,
    pub layer: BarLayer,
    pub bar_height: f32,
    pub implicit_height: f32,
    pub exclusive_zone: i32,
    pub margin_top: i32,
    pub margin_bottom: i32,
    pub margin_right: i32,
    pub margin_left: i32,
    pub slide_offset_y: f32,
    pub show_corners: bool,
    pub center_only: bool,
    pub glass_tier: GlassTier,
    pub glass_tabs: bool,
    pub glass_hug: bool,
    /// Input mask rects (with corner-open zones subtracted when sharing Overlay layer).
    pub input_mask: Vec<Rect>,
    /// Multi-rect blur region for `ext-background-effect-v1` / `wl_surface->m_blurRegion`
    /// so empty transparent gaps between Split Hug tabs are never blurred.
    pub blur_regions: Vec<Rect>,
}

/// Active `BarGroup` visual geometry produced for every widget slot.
#[derive(Debug, Clone, PartialEq)]
pub struct BarGroupStyle {
    pub widget_name: String,
    pub widget_id: Option<WidgetId>,
    pub rect: Rect,
    pub bg_rect: Rect,
    pub radii: Corners,
    pub fill: Rgba,
    pub render_glass: bool,
    pub border_width: f32,
    pub border_color: Rgba,
    pub padding: f32,
    pub content_color: Rgba,
    pub content_color_overridden: bool,
    pub right_click_free: bool,
    pub style_editable: bool,
    pub paint_background: bool,
    pub paint_material_pill: bool,
    pub is_material: bool,
    pub mirrored: bool,
    pub morph_edge: Option<Edge>,
    pub morph_start_flat: bool,
    pub morph_end_flat: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TabPlacement {
    pub pill_rect: Rect,
    pub radii: Corners,
    pub flares: (f32, f32),
    pub hangs: (f32, f32),
    pub left_outward_corner: Option<(Rect, CornerFilletQuadrant)>,
    pub right_outward_corner: Option<(Rect, CornerFilletQuadrant)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarSectionLayout {
    pub left_tab: Option<TabPlacement>,
    pub center_tab: Option<TabPlacement>,
    pub right_tab: Option<TabPlacement>,
    pub center_pill: Option<TabPlacement>,
    pub bar_bg: Option<(Rect, Corners, Rgba, f32, Rgba, GlassFillets)>,
    pub left_groups: Vec<BarGroupStyle>,
    pub middle_groups: Vec<BarGroupStyle>,
    pub right_groups: Vec<BarGroupStyle>,
    pub di_left_anchor: Option<Rect>,
    pub di_right_anchor: Option<Rect>,
    pub corner_decorators: Vec<(Rect, CornerFilletQuadrant, Rgba, bool)>,
    pub surface_spec: BarSurfaceSpec,
}

/// Auto-hide state matching `Bar.qml` (`superShow`, `140 ms` Super reveal, `65 ms` corner reveal).
#[derive(Debug, Clone, PartialEq)]
pub struct BarAutoHideState {
    pub pointer_inside: bool,
    pub super_down: bool,
    pub super_pending_since_ms: Option<u64>,
    pub super_show: bool,
    pub show_corners: bool,
    pub corner_reveal_since_ms: Option<u64>,
    pub slide_offset: AnimatedScalar,
}

impl Default for BarAutoHideState {
    fn default() -> Self {
        Self {
            pointer_inside: false,
            super_down: false,
            super_pending_since_ms: None,
            super_show: false,
            show_corners: true,
            corner_reveal_since_ms: None,
            slide_offset: AnimatedScalar::new_settled(0.0),
        }
    }
}

impl BarAutoHideState {
    pub fn on_super_changed(&mut self, down: bool, enabled: bool, now_ms: u64) {
        self.super_down = down;
        if !enabled {
            self.super_pending_since_ms = None;
            self.super_show = false;
            return;
        }
        if down {
            self.super_pending_since_ms = Some(now_ms);
        } else {
            self.super_pending_since_ms = None;
            self.super_show = false;
        }
    }

    pub fn must_show(&self, cfg: &BarConfig, frame_hovered: bool) -> bool {
        self.pointer_inside
            || self.super_show
            || (cfg.auto_hide.enable && frame_hovered)
    }

    pub fn tick(&mut self, cfg: &BarConfig, bar_height: f32, frame_hovered: bool, now_ms: u64) -> bool {
        let mut active = false;
        if let Some(start) = self.super_pending_since_ms {
            if now_ms.saturating_sub(start) >= cfg.auto_hide.show_when_pressing_super_delay_ms {
                self.super_show = true;
                self.super_pending_since_ms = None;
            } else {
                active = true;
            }
        }
        let must = self.must_show(cfg, frame_hovered);
        if cfg.auto_hide.enable {
            if must {
                if !self.show_corners {
                    let start = *self.corner_reveal_since_ms.get_or_insert(now_ms);
                    if now_ms.saturating_sub(start) >= 65 {
                        self.show_corners = true;
                        self.corner_reveal_since_ms = None;
                    } else {
                        active = true;
                    }
                }
            } else {
                self.corner_reveal_since_ms = None;
                self.show_corners = false;
            }
        } else {
            self.corner_reveal_since_ms = None;
            self.show_corners = true;
        }

        let target = if cfg.auto_hide.enable && !must {
            -bar_height
        } else {
            0.0
        };
        self.slide_offset
            .set_target(target, now_ms, 200, EasingCurve::ExpressiveEffects);
        self.slide_offset.tick(now_ms);
        active || !self.slide_offset.settled
    }
}

/// Interactive state for `BarGroupStylePopup.qml` (live preview + commit/reset).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BarGroupStyleEditorState {
    pub open: bool,
    pub mode: BorderlessMode,
    pub widget_name: String,
    pub anchor_rect: Rect,
    pub preview: WidgetStyleOverride,
    pub open_anim: AnimatedScalar,
    pub closing: bool,
}

impl BarGroupStyleEditorState {
    pub fn open_for(&mut self, mode: BorderlessMode, widget_name: String, anchor_rect: Rect, now_ms: u64) {
        self.open = true;
        self.closing = false;
        self.mode = mode;
        self.widget_name = widget_name;
        self.anchor_rect = anchor_rect;
        self.preview = WidgetStyleOverride {
            mode: mode.as_str().to_string(),
            widget: self.widget_name.clone(),
            ..WidgetStyleOverride::default()
        };
        self.open_anim.snap(0.0);
        self.open_anim
            .set_target(1.0, now_ms, 500, EasingCurve::ExpressiveFastSpatial);
    }

    pub fn close(&mut self, now_ms: u64) {
        if !self.open || self.closing {
            return;
        }
        self.closing = true;
        self.open_anim
            .set_target(0.0, now_ms, 220, EasingCurve::EmphasizedAccel);
    }

    pub fn tick(&mut self, now_ms: u64) -> bool {
        if !self.open {
            return false;
        }
        self.open_anim.tick(now_ms);
        if self.closing && self.open_anim.settled {
            self.open = false;
            self.closing = false;
            return false;
        }
        !self.open_anim.settled
    }

    pub fn preview_color(&mut self, is_border: bool, role: String) {
        let val = if role.is_empty() { None } else { Some(role) };
        if is_border {
            self.preview.border_color = val;
        } else {
            self.preview.color = val;
        }
    }

    pub fn preview_radius(&mut self, r: f32) {
        self.preview.radius = Some(r.clamp(0.0, 30.0).round());
    }

    pub fn preview_padding(&mut self, p: f32) {
        self.preview.padding = Some(p.clamp(0.0, 15.0).round());
    }

    pub fn preview_border_width(&mut self, w: f32) {
        self.preview.border_width = Some(w.clamp(0.0, 4.0).round());
    }

    pub fn take_preview(&mut self) -> WidgetStyleOverride {
        let out = self.preview.clone();
        self.preview = WidgetStyleOverride {
            mode: self.mode.as_str().to_string(),
            widget: self.widget_name.clone(),
            ..WidgetStyleOverride::default()
        };
        out
    }
}

/// Strips `"sysTray"` when no system tray items are registered (`BarContent.qml:filterLayout`).
pub fn filter_layout(layout: &[String], tray_has_items: bool) -> Vec<String> {
    layout
        .iter()
        .filter(|name| {
            let n = name.as_str();
            if n == "docktoPanel" {
                return false;
            }
            if n == "sysTray" && !tray_has_items {
                return false;
            }
            true
        })
        .cloned()
        .collect()
}

/// Alternating mirror flag for `"visualizer"` instances (`BarContent.qml:getMirroredForIndex`).
pub fn mirrored_for_index(layout: &[String], idx: usize) -> bool {
    let prev = layout
        .iter()
        .take(idx)
        .filter(|w| w.as_str() == "visualizer")
        .count();
    prev % 2 == 1
}

/// Selects best glass compositing tier: Tier 1 `ext-background-effect-v1` > Tier 2 `liquidLens` > Tier 3 solid.
pub fn select_glass_tier(
    glass_enabled: bool,
    compositor_supports_bg_effect: bool,
    compositor_supports_screencopy: bool,
) -> GlassTier {
    if !glass_enabled {
        GlassTier::Tier3Solid
    } else if compositor_supports_bg_effect {
        GlassTier::Tier1ExtBackgroundEffect
    } else if compositor_supports_screencopy {
        GlassTier::Tier2LiquidLensScreencopy
    } else {
        GlassTier::Tier3Solid
    }
}

/// Exact `Bar.qml` `exclusiveZone` computation.
pub fn compute_exclusive_zone(
    cfg: &BarConfig,
    theme: &BarTheme,
    must_show: bool,
    center_only: bool,
) -> i32 {
    if center_only && cfg.center_only_reserve_frame {
        return cfg.frame_thickness.round() as i32;
    }
    if cfg.auto_hide.enable && (!must_show || !cfg.auto_hide.push_windows) {
        return 0;
    }
    let normal = theme.sizes.base_bar_height
        + match cfg.corner_style {
            CornerStyle::Float => theme.sizes.hyprland_gaps_out,
            CornerStyle::PlainRect => -6.0,
            _ => 0.0,
        };
    let final_z = match cfg.corner_style {
        CornerStyle::MaterialHug | CornerStyle::Panel | CornerStyle::SplitHug => normal + 4.0,
        _ => normal,
    };
    final_z.max(0.0).round() as i32
}

/// Computes `side_margin` matching `BarContent.qml`.
pub fn section_side_margin(cfg: &BarConfig) -> f32 {
    if cfg.corner_style.has_tabs() {
        0.0
    } else if cfg.corner_style.use_tab_wrapper() {
        if cfg.hyprland_gaps_out > 0.0 {
            cfg.hyprland_gaps_out
        } else {
            5.0
        }
    } else if matches!(cfg.corner_style, CornerStyle::Float | CornerStyle::Panel) {
        4.0
    } else {
        8.0
    }
}

/// Computes group spacing inside left/middle/right `RowLayout` matching `BarContent.qml`.
pub fn group_spacing(cfg: &BarConfig) -> f32 {
    if cfg.corner_style.is_split_hug() {
        match cfg.borderless {
            BorderlessMode::Transparent => -7.0,
            BorderlessMode::Segmented => -1.0,
            BorderlessMode::Pills | BorderlessMode::Separated => 2.0,
        }
    } else if cfg.corner_style.is_material() {
        3.0
    } else {
        match (cfg.borderless, cfg.corner_style.is_panel()) {
            (BorderlessMode::Transparent, _) => -7.0,
            (BorderlessMode::Segmented, true) => 3.0,
            (BorderlessMode::Segmented, false) => -1.0,
            (_, true) => 4.0,
            _ => 2.0,
        }
    }
}

/// Exact `BarContent.qml:getMaterialPillColor`.
pub fn material_pill_color(theme: &BarTheme, widget: Option<WidgetId>) -> Rgba {
    match widget {
        Some(WidgetId::Media | WidgetId::SysTray) => theme.col_secondary_container,
        Some(WidgetId::Resources) => theme.col_tertiary_container,
        Some(WidgetId::SystemIcons) => theme.col_primary,
        _ => theme.col_primary_container,
    }
}

pub fn lookup_widget_style<'a>(
    cfg: &'a BarConfig,
    mode: BorderlessMode,
    widget_name: &str,
    active_preview: Option<&'a WidgetStyleOverride>,
) -> WidgetStyleOverride {
    let mut out = cfg
        .widget_styles
        .iter()
        .find(|e| e.mode == mode.as_str() && e.widget == widget_name)
        .cloned()
        .unwrap_or_else(|| WidgetStyleOverride {
            mode: mode.as_str().to_string(),
            widget: widget_name.to_string(),
            ..WidgetStyleOverride::default()
        });
    if let Some(p) = active_preview
        && p.mode == mode.as_str()
        && p.widget == widget_name
    {
        if p.color.is_some() {
            out.color = p.color.clone();
        }
        if p.border_color.is_some() {
            out.border_color = p.border_color.clone();
        }
        if p.radius.is_some() {
            out.radius = p.radius;
        }
        if p.padding.is_some() {
            out.padding = p.padding;
        }
        if p.border_width.is_some() {
            out.border_width = p.border_width;
        }
    }
    out
}

/// Computes `BarGroup` visual style (borderless radii, fill, border, padding, content color, morph state).
#[allow(clippy::too_many_arguments)]
pub fn compute_bar_group_style(
    cfg: &BarConfig,
    theme: &BarTheme,
    widget_name: &str,
    rect: Rect,
    index: usize,
    total_count: usize,
    mirrored: bool,
    wallpaper_is_light: bool,
    active_preview: Option<&WidgetStyleOverride>,
    morph: Option<(Edge, bool, bool)>,
) -> BarGroupStyle {
    let widget_id = WidgetId::parse(widget_name);
    let is_material = cfg.corner_style.is_material();
    let paint_background = widget_name != "dynamicIsland";
    let paint_material_pill = widget_id
        .map(|id| id.paints_material_pill(is_material))
        .unwrap_or(false);
    let style_editable = !is_material && paint_background && !widget_name.is_empty();
    let style = if is_material {
        WidgetStyleOverride::default()
    } else {
        lookup_widget_style(cfg, cfg.borderless, widget_name, active_preview)
    };

    let padding = style
        .padding
        .unwrap_or(if is_material && !paint_material_pill { 0.0 } else { 5.0 });
    let bg_rect = if cfg.vertical {
        rect.inset(4.0, 0.0, 4.0, 0.0)
    } else {
        rect.inset(0.0, 4.0, 0.0, 4.0)
    };

    let is_panel = cfg.corner_style.is_panel();
    let is_segmented = cfg.borderless == BorderlessMode::Segmented;
    let panel_radius = theme.rounding.unsharpenmore + 4.0;
    let full_radius = if is_panel {
        panel_radius
    } else {
        bg_rect.h * 0.5
    };
    let mid_radius = if is_panel {
        panel_radius
    } else if is_segmented {
        0.0
    } else if cfg.corner_style == CornerStyle::PlainRect {
        theme.rounding.unsharpenmore + 2.0
    } else {
        theme.rounding.unsharpenmore
    };

    let start_radius = if total_count <= 1 || index == 0 {
        full_radius
    } else {
        mid_radius
    };
    let end_radius = if total_count <= 1 || index + 1 >= total_count {
        full_radius
    } else {
        mid_radius
    };

    let (morph_edge, morph_start_flat, morph_end_flat) = match morph {
        Some((e, s, en)) => (Some(e), s, en),
        None => (None, false, false),
    };
    let flat_tl = matches!(morph_edge, Some(Edge::Top | Edge::Left)) && morph_start_flat;
    let flat_tr = (morph_edge == Some(Edge::Top) && morph_end_flat)
        || (morph_edge == Some(Edge::Right) && morph_start_flat);
    let flat_bl = (morph_edge == Some(Edge::Bottom) && morph_start_flat)
        || (morph_edge == Some(Edge::Left) && morph_end_flat);
    let flat_br = matches!(morph_edge, Some(Edge::Bottom | Edge::Right)) && morph_end_flat;

    let base_r = style.radius.unwrap_or(if is_material && paint_material_pill {
        full_radius
    } else if cfg.borderless == BorderlessMode::Separated {
        full_radius
    } else {
        start_radius
    });
    let r_tl = if flat_tl { 0.0 } else { base_r };
    let r_bl = if flat_bl {
        0.0
    } else if style.radius.is_some() || (is_material && paint_material_pill) || cfg.borderless == BorderlessMode::Separated {
        base_r
    } else if cfg.vertical {
        end_radius
    } else {
        start_radius
    };
    let r_tr = if flat_tr {
        0.0
    } else if style.radius.is_some() || (is_material && paint_material_pill) || cfg.borderless == BorderlessMode::Separated {
        base_r
    } else if cfg.vertical {
        start_radius
    } else {
        end_radius
    };
    let r_br = if flat_br {
        0.0
    } else {
        style.radius.unwrap_or(if is_material && paint_material_pill {
            full_radius
        } else if cfg.borderless == BorderlessMode::Separated {
            full_radius
        } else {
            end_radius
        })
    };

    let resolved_group_color = theme
        .resolve_color_name(&cfg.group_color)
        .unwrap_or(theme.col_layer1);
    let fill = if morph_edge.is_some() {
        theme.col_ui_popup_background
    } else if !paint_background {
        Rgba::TRANSPARENT
    } else if let Some(override_fill) = style.color.as_deref().and_then(|n| theme.resolve_color_name(n)) {
        override_fill
    } else if is_material && !paint_material_pill {
        Rgba::TRANSPARENT
    } else if is_material && paint_material_pill {
        material_pill_color(theme, widget_id)
    } else if cfg.borderless == BorderlessMode::Transparent {
        Rgba::TRANSPARENT
    } else if cfg.corner_style == CornerStyle::PlainRect || (is_segmented && !cfg.show_background) {
        theme.col_ui_background
    } else {
        resolved_group_color
    };

    let border_width = if morph_edge.is_some() {
        0.0
    } else {
        style.border_width.unwrap_or(if paint_background && is_segmented && !is_material {
            1.0
        } else {
            0.0
        })
    };
    let border_color = style
        .border_color
        .as_deref()
        .and_then(|n| theme.resolve_color_name(n))
        .unwrap_or(theme.col_layer0_border);

    let default_fg = if is_material && widget_id == Some(WidgetId::SystemIcons) {
        theme.col_on_primary
    } else {
        theme.col_on_layer1
    };
    let (content_color, content_color_overridden) = theme.bar_content_color(
        if is_material { None } else { style.color.as_deref() },
        cfg.glass.enable,
        cfg.appearance.smart_theme && cfg.appearance.theme_mode == "smart",
        wallpaper_is_light,
        default_fg,
    );

    BarGroupStyle {
        widget_name: widget_name.to_string(),
        widget_id,
        rect,
        bg_rect,
        radii: Corners::new(r_tl, r_tr, r_br, r_bl),
        fill,
        render_glass: cfg.glass.enable && fill.a > 0.0,
        border_width,
        border_color,
        padding,
        content_color,
        content_color_overridden,
        right_click_free: widget_id.map(|id| id.right_click_free()).unwrap_or(true),
        style_editable,
        paint_background,
        paint_material_pill,
        is_material,
        mirrored,
        morph_edge,
        morph_start_flat,
        morph_end_flat,
    }
}

/// Computes full 3-section bar geometry (`left`, `middle`, `right`) including `cornerStyle: 6`
/// Split Hug edge-attached tabs, concave `flares`/`hangs`, `blur_regions`, and DI flanks.
#[allow(clippy::too_many_arguments)]
pub fn compute_bar_layout(
    cfg: &BarConfig,
    theme: &BarTheme,
    monitor: &MonitorLayout,
    tray_has_items: bool,
    di_enabled: bool,
    wallpaper_is_light: bool,
    auto_hide: &BarAutoHideState,
    compositor_bg_effect: bool,
    compositor_screencopy: bool,
    left_widths: &[f32],
    middle_widths: &[f32],
    right_widths: &[f32],
    di_left_width: f32,
    di_right_width: f32,
    active_preview: Option<&WidgetStyleOverride>,
    morph_target: Option<(&str, Edge, bool, bool)>,
) -> BarSectionLayout {
    let left_names = filter_layout(&cfg.layouts.left_layout, tray_has_items);
    let middle_names = filter_layout(&cfg.layouts.middle_layout, tray_has_items);
    let right_names = filter_layout(&cfg.layouts.right_layout, tray_has_items);
    let center_only = left_names.is_empty() && right_names.is_empty();

    let bar_h = theme.sizes.bar_height(cfg.corner_style);
    let screen_r = theme.rounding.screen_rounding;
    let implicit_h = bar_h + screen_r;
    let edge = if cfg.bottom { Edge::Bottom } else { Edge::Top };
    let must_show = auto_hide.must_show(cfg, monitor.frame_hovered);
    let exclusive_zone = compute_exclusive_zone(cfg, theme, must_show, center_only);
    let layer = if monitor.has_fullscreen && monitor.has_special_open {
        BarLayer::Overlay
    } else {
        BarLayer::Top
    };

    let has_tabs = cfg.corner_style.has_tabs();
    let use_tab_wrapper = cfg.corner_style.use_tab_wrapper();
    let glass_tabs = has_tabs && cfg.glass.enable;
    let tab_flare = if glass_tabs { screen_r } else { 0.0 };
    let glass_hug = cfg.corner_style == CornerStyle::Hug && cfg.glass.enable && cfg.show_background;
    let hug_flare = if glass_hug && !center_only { screen_r } else { 0.0 };
    let pill_flare = if glass_hug && center_only { screen_r } else { 0.0 };
    let spacing = group_spacing(cfg);
    let side_margin = section_side_margin(cfg);
    let wrapper_pad = if has_tabs { 16.0 } else { 10.0 };
    let bg_inset = if cfg.corner_style == CornerStyle::Float {
        theme.sizes.hyprland_gaps_out
    } else {
        0.0
    };
    let content_x = bg_inset;
    let content_w = (monitor.width - bg_inset * 2.0).max(0.0);
    let content_y = if cfg.bottom {
        implicit_h - bar_h + auto_hide.slide_offset.current
    } else {
        auto_hide.slide_offset.current
    } + bg_inset;
    let content_h = (bar_h - bg_inset * 2.0).max(0.0);
    let bar_bg_rect = Rect::new(bg_inset, content_y - bg_inset, content_w, bar_h);
    let bar_pill_bg_color = if cfg.follow_frame_color && !cfg.frame_color.is_empty() {
        theme.get_color_from_name(&cfg.frame_color)
    } else {
        theme.col_ui_background
    };

    let row_total_w = |widths: &[f32]| -> f32 {
        if widths.is_empty() {
            return 0.0;
        }
        widths.iter().sum::<f32>() + spacing * (widths.len() - 1) as f32
    };

    let left_row_w = row_total_w(left_widths);
    let mid_row_w = row_total_w(middle_widths);
    let right_row_w = row_total_w(right_widths);

    let glass_tier = select_glass_tier(
        cfg.glass.enable,
        compositor_bg_effect,
        compositor_screencopy,
    );

    let mut blur_regions = Vec::new();
    let mut corner_decorators = Vec::new();

    let bar_bg = if !center_only && cfg.show_background && cfg.corner_style != CornerStyle::PlainRect && !use_tab_wrapper {
        let radius = if cfg.corner_style == CornerStyle::Float {
            theme.rounding.window_rounding
        } else {
            0.0
        };
        let bw = if cfg.corner_style == CornerStyle::Float {
            1.0
        } else {
            0.0
        };
        let bc = transparentize(theme.col_layer0_border, 0.8);
        let fillets = GlassFillets {
            flare_left: 0.0,
            flare_right: 0.0,
            hang_left: hug_flare,
            hang_right: hug_flare,
            edge,
        };
        if cfg.glass.enable {
            blur_regions.push(bar_bg_rect);
        }
        Some((bar_bg_rect, Corners::all(radius), bar_pill_bg_color, bw, bc, fillets))
    } else {
        None
    };

    let tab_top_r = |left_edge: bool| -> (f32, f32, f32, f32) {
        if !has_tabs {
            let r = content_h * 0.5;
            return (r, r, r, r);
        }
        match (left_edge, cfg.bottom) {
            (true, false) => (0.0, 0.0, screen_r, 0.0),
            (true, true) => (0.0, screen_r, 0.0, 0.0),
            (false, false) => (0.0, 0.0, 0.0, screen_r),
            (false, true) => (screen_r, 0.0, 0.0, 0.0),
        }
    };

    let left_tab = if use_tab_wrapper && !left_names.is_empty() {
        let pill_w = left_row_w + wrapper_pad;
        let pill_rect = Rect::new(content_x + side_margin, content_y, pill_w, content_h);
        let (tl, tr, br, bl) = tab_top_r(true);
        let right_corner = if has_tabs && !glass_tabs {
            let cy = if cfg.bottom { pill_rect.y } else { pill_rect.y };
            let q = if cfg.bottom {
                CornerFilletQuadrant::BottomLeft
            } else {
                CornerFilletQuadrant::TopLeft
            };
            Some((Rect::new(pill_rect.right(), cy, screen_r, screen_r), q))
        } else {
            None
        };
        if cfg.glass.enable {
            blur_regions.push(pill_rect);
        }
        Some(TabPlacement {
            pill_rect,
            radii: Corners::new(tl, tr, br, bl),
            flares: (0.0, tab_flare),
            hangs: (tab_flare, 0.0),
            left_outward_corner: None,
            right_outward_corner: right_corner,
        })
    } else {
        None
    };

    let center_tab = if use_tab_wrapper && !middle_names.is_empty() {
        let pill_w = mid_row_w + wrapper_pad;
        let pill_x = content_x + (content_w - pill_w) * 0.5;
        let pill_rect = Rect::new(pill_x, content_y, pill_w, content_h);
        let radii = if has_tabs {
            if cfg.bottom {
                Corners::new(screen_r, screen_r, 0.0, 0.0)
            } else {
                Corners::new(0.0, 0.0, screen_r, screen_r)
            }
        } else {
            Corners::all(content_h * 0.5)
        };
        let (lc, rc) = if has_tabs && !glass_tabs {
            let lq = if cfg.bottom {
                CornerFilletQuadrant::BottomRight
            } else {
                CornerFilletQuadrant::TopRight
            };
            let rq = if cfg.bottom {
                CornerFilletQuadrant::BottomLeft
            } else {
                CornerFilletQuadrant::TopLeft
            };
            (
                Some((Rect::new(pill_rect.x - screen_r, pill_rect.y, screen_r, screen_r), lq)),
                Some((Rect::new(pill_rect.right(), pill_rect.y, screen_r, screen_r), rq)),
            )
        } else {
            (None, None)
        };
        if cfg.glass.enable {
            blur_regions.push(pill_rect);
        }
        Some(TabPlacement {
            pill_rect,
            radii,
            flares: (tab_flare, tab_flare),
            hangs: (0.0, 0.0),
            left_outward_corner: lc,
            right_outward_corner: rc,
        })
    } else {
        None
    };

    let right_tab = if use_tab_wrapper && !right_names.is_empty() {
        let pill_w = right_row_w + wrapper_pad;
        let pill_x = content_x + content_w - side_margin - pill_w;
        let pill_rect = Rect::new(pill_x, content_y, pill_w, content_h);
        let (tl, tr, br, bl) = tab_top_r(false);
        let left_corner = if has_tabs && !glass_tabs {
            let q = if cfg.bottom {
                CornerFilletQuadrant::BottomRight
            } else {
                CornerFilletQuadrant::TopRight
            };
            Some((Rect::new(pill_rect.x - screen_r, pill_rect.y, screen_r, screen_r), q))
        } else {
            None
        };
        if cfg.glass.enable {
            blur_regions.push(pill_rect);
        }
        Some(TabPlacement {
            pill_rect,
            radii: Corners::new(tl, tr, br, bl),
            flares: (tab_flare, 0.0),
            hangs: (0.0, tab_flare),
            left_outward_corner: left_corner,
            right_outward_corner: None,
        })
    } else {
        None
    };

    let center_pill = if center_only && cfg.show_background && cfg.corner_style != CornerStyle::PlainRect && !use_tab_wrapper {
        let extra = if di_enabled {
            if cfg.corner_style == CornerStyle::Float { 8.0 } else { -4.0 }
        } else {
            10.0
        };
        let pw = (mid_row_w + extra).max(0.0);
        let ph = if di_enabled {
            bar_h
        } else {
            bar_h - if cfg.corner_style == CornerStyle::Float {
                theme.sizes.hyprland_gaps_out * 2.0
            } else {
                0.0
            }
        };
        let px = content_x + (content_w - pw) * 0.5;
        let py = content_y + (content_h - ph) * 0.5;
        let r = if cfg.corner_style == CornerStyle::Float {
            theme.rounding.window_rounding
        } else {
            0.0
        };
        let radii = if cfg.corner_style == CornerStyle::Hug && !cfg.bottom {
            Corners::new(r, r, screen_r, screen_r)
        } else if cfg.corner_style == CornerStyle::Hug && cfg.bottom {
            Corners::new(screen_r, screen_r, r, r)
        } else {
            Corners::all(r)
        };
        let pill_rect = Rect::new(px, py, pw, ph);
        if cfg.glass.enable {
            blur_regions.push(pill_rect);
        }
        Some(TabPlacement {
            pill_rect,
            radii,
            flares: (pill_flare, pill_flare),
            hangs: (0.0, 0.0),
            left_outward_corner: None,
            right_outward_corner: None,
        })
    } else {
        None
    };

    // Place groups inside each section.
    let build_section = |names: &[String], widths: &[f32], start_x: f32| -> Vec<BarGroupStyle> {
        let mut out = Vec::with_capacity(names.len());
        let mut x = start_x;
        let count = names.len();
        for (i, name) in names.iter().enumerate() {
            let w = widths.get(i).copied().unwrap_or(0.0);
            let rect = Rect::new(x, content_y, w, content_h);
            let morph = morph_target.and_then(|(target_w, e, sf, ef)| {
                if target_w == name.as_str() {
                    Some((e, sf, ef))
                } else {
                    None
                }
            });
            out.push(compute_bar_group_style(
                cfg,
                theme,
                name,
                rect,
                i,
                count,
                mirrored_for_index(names, i),
                wallpaper_is_light,
                active_preview,
                morph,
            ));
            x += w + spacing;
        }
        out
    };

    let left_start_x = left_tab
        .map(|t| t.pill_rect.x + wrapper_pad * 0.5)
        .unwrap_or(content_x + side_margin);
    let mid_start_x = center_tab
        .map(|t| t.pill_rect.x + wrapper_pad * 0.5)
        .unwrap_or(content_x + (content_w - mid_row_w) * 0.5);
    let right_start_x = right_tab
        .map(|t| t.pill_rect.x + wrapper_pad * 0.5)
        .unwrap_or(content_x + content_w - side_margin - right_row_w);

    let left_groups = build_section(&left_names, left_widths, left_start_x);
    let middle_groups = build_section(&middle_names, middle_widths, mid_start_x);
    let right_groups = build_section(&right_names, right_widths, right_start_x);

    // If glass is enabled without tab wrappers (PlainRect/separated/pills), collect individual opaque group rects.
    if cfg.glass.enable && !use_tab_wrapper && bar_bg.is_none() && center_pill.is_none() {
        for g in left_groups.iter().chain(middle_groups.iter()).chain(right_groups.iter()) {
            if g.fill.a > 0.0 {
                blur_regions.push(g.bg_rect);
            }
        }
    }

    // Dynamic Island flank widgets (fixes BarContent plural dead-key bug by using singular `left_widget`/`right_widget`).
    let abs_center_x = center_tab
        .map(|t| t.pill_rect.x)
        .unwrap_or(mid_start_x);
    let abs_center_right = center_tab
        .map(|t| t.pill_rect.right())
        .unwrap_or(mid_start_x + mid_row_w);
    let di_left_anchor = if di_enabled && cfg.dynamic_island.left_widget != "none" && di_left_width > 0.0 {
        Some(Rect::new(abs_center_x - 8.0 - di_left_width, content_y, di_left_width, content_h))
    } else {
        None
    };
    let di_right_anchor = if di_enabled && cfg.dynamic_island.right_widget != "none" && di_right_width > 0.0 {
        Some(Rect::new(abs_center_right + 8.0, content_y, di_right_width, content_h))
    } else {
        None
    };

    // Screen-edge round corner decorators when glass isn't drawing shader flares/hangs.
    let show_screen_corners = !glass_tabs
        && !glass_hug
        && auto_hide.show_corners
        && ((cfg.show_background && cfg.corner_style == CornerStyle::Hug && !center_only)
            || matches!(cfg.corner_style, CornerStyle::MaterialHug | CornerStyle::SplitHug));
    if show_screen_corners {
        let cy = if cfg.bottom { content_y - screen_r } else { content_y + content_h };
        if cfg.corner_style == CornerStyle::Hug || !left_names.is_empty() {
            let q = if cfg.bottom {
                CornerFilletQuadrant::BottomLeft
            } else {
                CornerFilletQuadrant::TopLeft
            };
            corner_decorators.push((Rect::new(0.0, cy, screen_r, screen_r), q, bar_pill_bg_color, true));
        }
        if cfg.corner_style == CornerStyle::Hug || !right_names.is_empty() {
            let q = if cfg.bottom {
                CornerFilletQuadrant::BottomRight
            } else {
                CornerFilletQuadrant::TopRight
            };
            corner_decorators.push((
                Rect::new(monitor.width - screen_r, cy, screen_r, screen_r),
                q,
                bar_pill_bg_color,
                true,
            ));
        }
    }

    // Build input mask, carving out corner-open zones if sharing Overlay layer (`Bar.qml`).
    let mut input_mask = if !blur_regions.is_empty() && cfg.corner_style.has_tabs() {
        blur_regions
            .iter()
            .map(|r| r.expand(0.0, cfg.auto_hide.hover_region_width, 0.0, cfg.auto_hide.hover_region_width))
            .collect()
    } else {
        vec![Rect::new(
            0.0,
            content_y - cfg.auto_hide.hover_region_width,
            monitor.width,
            bar_h + cfg.auto_hide.hover_region_width * 2.0,
        )]
    };

    let cut_corners = (monitor.has_fullscreen && monitor.has_special_open)
        && (cfg.bottom == cfg.corner_open_bottom);
    if cut_corners {
        let cw = cfg.corner_open_width;
        let ch = cfg.corner_open_height;
        let cy = if cfg.bottom { implicit_h - ch } else { 0.0 };
        let cut_l = Rect::new(0.0, cy, cw, ch);
        let cut_r = Rect::new(monitor.width - cw, cy, cw, ch);
        input_mask = input_mask
            .into_iter()
            .flat_map(|r| subtract_rect_horizontal(r, cut_l))
            .flat_map(|r| subtract_rect_horizontal(r, cut_r))
            .collect();
    }

    let dead_px = if cfg.dead_pixel_workaround { -1 } else { 0 };
    let surface_spec = BarSurfaceSpec {
        namespace: "hyprlithic-bar".to_string(),
        output_name: monitor.name.clone(),
        anchor_top: !cfg.bottom,
        anchor_bottom: cfg.bottom,
        anchor_left: true,
        anchor_right: true,
        layer,
        bar_height: bar_h,
        implicit_height: implicit_h,
        exclusive_zone,
        margin_top: if cfg.corner_style == CornerStyle::Material { 5 } else { 0 },
        margin_bottom: if cfg.corner_style == CornerStyle::Material { 5 } else { dead_px },
        margin_right: dead_px,
        margin_left: 0,
        slide_offset_y: auto_hide.slide_offset.current,
        show_corners: auto_hide.show_corners,
        center_only,
        glass_tier,
        glass_tabs,
        glass_hug,
        input_mask,
        blur_regions,
    };

    BarSectionLayout {
        left_tab,
        center_tab,
        right_tab,
        center_pill,
        bar_bg,
        left_groups,
        middle_groups,
        right_groups,
        di_left_anchor,
        di_right_anchor,
        corner_decorators,
        surface_spec,
    }
}

/// Expands a glass quad outward past `pill_rect` by concave `flares`/`hangs` matching
/// `BarContent.qml`'s `WindowGlass` margins so the shader's inset leaves the full tab body intact.
pub fn expand_rect_for_fillets(rect: Rect, fillets: GlassFillets) -> Rect {
    let fl = fillets.flare_left.max(0.0);
    let fr = fillets.flare_right.max(0.0);
    let hang = fillets.hang_left.max(fillets.hang_right).max(0.0);
    match fillets.edge {
        Edge::Top => rect.expand(fl, 0.0, fr, hang),
        Edge::Bottom => rect.expand(fl, hang, fr, 0.0),
        Edge::Left => rect.expand(0.0, fl, hang, fr),
        Edge::Right => rect.expand(hang, fl, 0.0, fr),
    }
}

fn subtract_rect_horizontal(base: Rect, cut: Rect) -> Vec<Rect> {
    let overlap_x = base.x.max(cut.x) < base.right().min(cut.right());
    let overlap_y = base.y.max(cut.y) < base.bottom().min(cut.bottom());
    if !overlap_x || !overlap_y {
        return vec![base];
    }
    let mut out = Vec::new();
    if cut.x > base.x {
        out.push(Rect::new(base.x, base.y, cut.x - base.x, base.h));
    }
    if cut.right() < base.right() {
        out.push(Rect::new(cut.right(), base.y, base.right() - cut.right(), base.h));
    }
    out
}

/// Emits backdrop glass/fill/corner nodes for tabs and bar background.
pub fn emit_bar_chrome(
    layout: &BarSectionLayout,
    cfg: &BarConfig,
    theme: &BarTheme,
    nodes: &mut Vec<DrawNode>,
    hits: &mut Vec<HitRegion>,
) {
    let edge = if cfg.bottom { Edge::Bottom } else { Edge::Top };
    let smart_mode = cfg.appearance.smart_theme && cfg.appearance.theme_mode == "smart";
    let tab_fill = if cfg.follow_frame_color && !cfg.frame_color.is_empty() {
        theme.get_color_from_name(&cfg.frame_color)
    } else {
        theme.col_ui_background
    };

    let emit_glass_box = |nodes: &mut Vec<DrawNode>,
                          rect: Rect,
                          radii: Corners,
                          fill: Rgba,
                          bw: f32,
                          bc: Rgba,
                          fillets: GlassFillets| {
        if cfg.glass.enable && fill.a > 0.0 {
            let wash = theme.glass_wash(&cfg.glass, smart_mode, fill);
            let glass_rect = expand_rect_for_fillets(rect, fillets);
            nodes.push(DrawNode::GlassRect {
                rect: glass_rect,
                params: GlassParams {
                    tier: layout.surface_spec.glass_tier,
                    radii,
                    wash,
                    opacity: 1.0,
                    rim_width: cfg.glass.rim_width,
                    pull: cfg.glass.pull,
                    split: cfg.glass.split,
                    haze: cfg.glass.haze,
                    vividness: cfg.glass.vividness,
                    sheen: cfg.glass.sheen,
                    fillets,
                },
            });
            if bw > 0.0 {
                nodes.push(DrawNode::RoundedRect {
                    rect,
                    radii,
                    fill: Rgba::TRANSPARENT,
                    border_width: bw,
                    border_color: bc,
                });
            }
        } else if fill.a > 0.0 || bw > 0.0 {
            nodes.push(DrawNode::RoundedRect {
                rect,
                radii,
                fill,
                border_width: bw,
                border_color: bc,
            });
        }
    };

    if let Some((rect, radii, fill, bw, bc, fillets)) = layout.bar_bg {
        emit_glass_box(nodes, rect, radii, fill, bw, bc, fillets);
    }

    for tab in [layout.left_tab, layout.center_tab, layout.right_tab, layout.center_pill]
        .into_iter()
        .flatten()
    {
        let fillets = GlassFillets {
            flare_left: tab.flares.0,
            flare_right: tab.flares.1,
            hang_left: tab.hangs.0,
            hang_right: tab.hangs.1,
            edge,
        };
        emit_glass_box(nodes, tab.pill_rect, tab.radii, tab_fill, 0.0, Rgba::TRANSPARENT, fillets);
        if let Some((r, q)) = tab.left_outward_corner {
            nodes.push(DrawNode::ConcaveFillet {
                rect: r,
                quadrant: q,
                color: tab_fill,
                glass: true,
            });
        }
        if let Some((r, q)) = tab.right_outward_corner {
            nodes.push(DrawNode::ConcaveFillet {
                rect: r,
                quadrant: q,
                color: tab_fill,
                glass: true,
            });
        }
        hits.push(HitRegion {
            rect: tab.pill_rect,
            target: HitTarget::BarBackground,
            z: 0,
        });
    }

    for &(rect, quadrant, color, glass) in &layout.corner_decorators {
        nodes.push(DrawNode::ConcaveFillet {
            rect,
            quadrant,
            color,
            glass,
        });
    }
}

/// Emits a `BarGroup` pill backdrop + style-editor hitbox.
pub fn emit_bar_group_background(
    group: &BarGroupStyle,
    cfg: &BarConfig,
    theme: &BarTheme,
    glass_tier: GlassTier,
    nodes: &mut Vec<DrawNode>,
    hits: &mut Vec<HitRegion>,
) {
    let smart_mode = cfg.appearance.smart_theme && cfg.appearance.theme_mode == "smart";
    if group.render_glass {
        let wash = theme.glass_wash(&cfg.glass, smart_mode, group.fill);
        nodes.push(DrawNode::GlassRect {
            rect: group.bg_rect,
            params: GlassParams {
                tier: glass_tier,
                radii: group.radii,
                wash,
                opacity: 1.0,
                rim_width: cfg.glass.rim_width,
                pull: cfg.glass.pull,
                split: cfg.glass.split,
                haze: cfg.glass.haze,
                vividness: cfg.glass.vividness,
                sheen: cfg.glass.sheen,
                fillets: GlassFillets::default(),
            },
        });
        if group.border_width > 0.0 {
            nodes.push(DrawNode::RoundedRect {
                rect: group.bg_rect,
                radii: group.radii,
                fill: Rgba::TRANSPARENT,
                border_width: group.border_width,
                border_color: group.border_color,
            });
        }
    } else if group.fill.a > 0.0 || group.border_width > 0.0 {
        nodes.push(DrawNode::RoundedRect {
            rect: group.bg_rect,
            radii: group.radii,
            fill: group.fill,
            border_width: group.border_width,
            border_color: group.border_color,
        });
    }

    if group.style_editable {
        hits.push(HitRegion {
            rect: group.rect,
            target: HitTarget::BarGroupStyleArea {
                widget_name: group.widget_name.clone(),
                right_click_free: group.right_click_free,
            },
            z: 1,
        });
    }
}
