//! Headless M3 Expressive widgets emitting retained-mode `SceneNode`s + tight `GlassRegion`s.
//!
//! Includes `MaterialShape`, `MaterialCookie`, `MaterialSymbol`, `BarGroup` + `SplitHugTabs`
//! (`cornerStyle: 6`, `borderless: "pills"`), `StyledPopup`, `RippleButton`, `Toggle`,
//! `Slider`, `ProgressRing`, and `TooltipMorph` (10 px concave fillets).

use crate::ffi::{Color, CursorShape, Edge, GlassTier, M3ShapeId, Point, Rect};
use crate::input::{MorphGeometry, RippleState, StyledTooltipState};
use crate::motion::{MotionPreset, ScalarTween};
use crate::scene::{
    ConcaveFillets, CornerRadii, HitMeta, NodeId, Primitive, SceneBuilder, ZLayer,
};
use crate::theme::{AppearanceTokens, BorderlessMode, CornerStyle, TooltipStyle};
use std::f32::consts::PI;

/// M3 `StateLayer` / `StateOverlay` opacities.
pub mod state_opacity {
    pub const HOVER: f32 = 0.08;
    pub const FOCUS: f32 = 0.10;
    pub const PRESS: f32 = 0.10;
    pub const DRAG: f32 = 0.16;
}

/// All 35 shapes from `MaterialShape.qml` with normalized polygon generation + morphing.
#[derive(Debug, Clone)]
pub struct MaterialShape {
    pub shape: M3ShapeId,
    pub prev_shape: Option<M3ShapeId>,
    pub morph: ScalarTween,
    pub fill: Color,
    pub border_width: f32,
    pub border_color: Color,
}

impl MaterialShape {
    pub fn new(shape: M3ShapeId, fill: Color) -> Self {
        Self {
            shape,
            prev_shape: None,
            morph: ScalarTween::new(1.0, MotionPreset::EXPRESSIVE_FAST_SPATIAL),
            fill,
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        }
    }

    /// Transition to a new M3 shape over 350 ms `expressiveFastSpatial` (matching `ShapeCanvas.qml`).
    pub fn set_shape(&mut self, next: M3ShapeId, reduce_motion: bool) {
        if next == self.shape {
            return;
        }
        self.prev_shape = Some(self.shape);
        self.shape = next;
        self.morph.snap(0.0);
        self.morph
            .set_target(1.0, MotionPreset::EXPRESSIVE_FAST_SPATIAL, reduce_motion);
    }

    pub fn advance(&mut self, dt_s: f32) -> bool {
        let active = self.morph.advance(dt_s);
        if !active {
            self.prev_shape = None;
        }
        active
    }

    /// Emit `Primitive::M3Shape` into `builder`.
    pub fn emit(&self, builder: &mut SceneBuilder, id: Option<NodeId>, bounds: Rect) -> NodeId {
        builder.push_node(
            id,
            bounds,
            Primitive::M3Shape {
                shape: self.shape,
                prev_shape: self.prev_shape,
                morph_progress: self.morph.value,
                fill: self.fill,
                border_width: self.border_width,
                border_color: self.border_color,
            },
            None,
        )
    }

    /// Sample normalized `[0..1, 0..1]` boundary points for hit/outline preview or fallback rendering.
    pub fn normalized_contour(shape: M3ShapeId, samples: usize) -> Vec<Point> {
        let n = samples.max(12);
        let (lobes, amp, rot): (f32, f32, f32) = match shape {
            M3ShapeId::Cookie4Sided => (4.0, 0.12, PI / 4.0),
            M3ShapeId::Cookie6Sided => (6.0, 0.11, 0.0),
            M3ShapeId::Cookie7Sided => (7.0, 0.10, 0.0),
            M3ShapeId::Cookie9Sided => (9.0, 0.09, 0.0),
            M3ShapeId::Cookie12Sided => (12.0, 0.08, PI / 6.0),
            M3ShapeId::Clover4Leaf => (4.0, 0.22, PI / 4.0),
            M3ShapeId::Clover8Leaf => (8.0, 0.14, 0.0),
            M3ShapeId::Sunny => (8.0, 0.10, 0.0),
            M3ShapeId::VerySunny => (8.0, 0.16, 0.0),
            M3ShapeId::SoftBurst => (10.0, 0.14, 0.0),
            M3ShapeId::Burst => (12.0, 0.20, 0.0),
            M3ShapeId::Boom => (16.0, 0.22, 0.0),
            M3ShapeId::SoftBoom => (16.0, 0.12, 0.0),
            M3ShapeId::Flower => (6.0, 0.18, 0.0),
            M3ShapeId::Diamond => (4.0, 0.18, 0.0),
            M3ShapeId::Pentagon => (5.0, 0.06, -PI / 2.0),
            M3ShapeId::Triangle => (3.0, 0.20, -PI / 2.0),
            M3ShapeId::ClamShell => (12.0, 0.04, 0.0),
            M3ShapeId::Gem => (6.0, 0.08, -PI / 2.0),
            _ => (0.0, 0.0, 0.0),
        };
        (0..n)
            .map(|i| {
                let theta = (i as f32 / n as f32) * 2.0 * PI;
                let r = if lobes > 0.0 {
                    0.5 - amp * (0.5 - 0.5 * (lobes * (theta + rot)).cos())
                } else {
                    0.5
                };
                match shape {
                    M3ShapeId::Oval | M3ShapeId::Pill => {
                        Point::new(0.5 + theta.cos() * 0.5, 0.5 + theta.sin() * 0.36)
                    }
                    _ => Point::new(0.5 + theta.cos() * r, 0.5 + theta.sin() * r),
                }
            })
            .collect()
    }
}

/// `MaterialCookie.qml` helper: maps `sides` to preset M3 cookie shapes or procedural star.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MaterialCookie {
    pub sides: u32,
    pub implicit_size: f32,
    pub color: Color,
}

impl Default for MaterialCookie {
    fn default() -> Self {
        Self {
            sides: 12,
            implicit_size: 100.0,
            color: Color::from_hex("#685496").unwrap_or(Color::WHITE),
        }
    }
}

impl MaterialCookie {
    /// Exact `MaterialCookie.qml` preset mapping (`0,1 -> Circle`, `4,6,7,9,12 -> Cookie*`).
    pub const fn preset_shape(&self) -> Option<M3ShapeId> {
        match self.sides {
            0 | 1 => Some(M3ShapeId::Circle),
            4 => Some(M3ShapeId::Cookie4Sided),
            6 => Some(M3ShapeId::Cookie6Sided),
            7 => Some(M3ShapeId::Cookie7Sided),
            9 => Some(M3ShapeId::Cookie9Sided),
            12 => Some(M3ShapeId::Cookie12Sided),
            _ => None,
        }
    }

    /// Exact `MaterialCookie.qml` corner rounding formula.
    #[inline]
    pub fn corner_rounding(&self) -> f32 {
        let num = if self.sides < 17 { 1.5 } else { 1.1 };
        num / (self.sides.max(1) as f32)
    }

    /// Procedural rotated-30° star contour (`inner_radius = 0.8`) for non-preset side counts.
    pub fn star_contour(&self) -> Vec<Point> {
        let s = self.sides.max(3) as usize;
        let rot = PI / 6.0; // rotate30
        let total = s * 2;
        (0..total)
            .map(|i| {
                let theta = rot + (i as f32 / total as f32) * 2.0 * PI;
                let r = if i % 2 == 0 { 0.5 } else { 0.4 }; // inner_r = 0.8 of outer 0.5
                Point::new(0.5 + theta.cos() * r, 0.5 + theta.sin() * r)
            })
            .collect()
    }

    pub fn emit(&self, builder: &mut SceneBuilder, id: Option<NodeId>, bounds: Rect) -> NodeId {
        let shape = self.preset_shape().unwrap_or(M3ShapeId::Cookie12Sided);
        builder.push_node(
            id,
            bounds,
            Primitive::M3Shape {
                shape,
                prev_shape: None,
                morph_progress: 1.0,
                fill: self.color,
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
            None,
        )
    }
}

/// `MaterialSymbol.qml` icon descriptor with exact `FILL` snapping and `opsz` axis.
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialSymbol {
    pub name: String,
    pub icon_size: f32,
    pub fill: f32,
    pub color: Color,
}

impl MaterialSymbol {
    pub fn new(name: impl Into<String>, icon_size: f32, fill: f32, color: Color) -> Self {
        Self {
            name: name.into(),
            icon_size,
            fill,
            color,
        }
    }

    #[inline]
    pub fn resolved_fill(&self) -> f32 {
        if self.fill >= 0.5 { 1.0 } else { 0.0 }
    }

    #[inline]
    pub fn resolved_weight(&self) -> u16 {
        if self.resolved_fill() > 0.5 { 600 } else { 400 }
    }

    pub fn emit(
        &self,
        builder: &mut SceneBuilder,
        tokens: &AppearanceTokens,
        id: Option<NodeId>,
        bounds: Rect,
    ) -> NodeId {
        builder.push_node(
            id,
            bounds,
            Primitive::Text {
                text: self.name.clone(),
                font_family: tokens.font.family_icon_material.clone(),
                font_size: self.icon_size,
                weight: self.resolved_weight(),
                width_axis: 100.0,
                fill_axis: Some(self.resolved_fill()),
                opsz_axis: Some(self.icon_size),
                color: self.color,
                align: crate::scene::TextAlign::Center,
                valign: crate::scene::VerticalAlign::Center,
                max_lines: 1,
                ellipsis: false,
                tabular_nums: false,
            },
            None,
        )
    }
}

/// Per-widget override entry matching `Config.options.bar.widgetStyles`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WidgetStyleOverride {
    pub mode: BorderlessMode,
    pub widget: String,
    pub color: Option<String>,
    pub border_color: Option<String>,
    pub radius: Option<f32>,
    pub padding: Option<f32>,
    pub border_width: Option<f32>,
}

/// `BarGroup.qml` geometry and style resolver.
#[derive(Debug, Clone)]
pub struct BarGroup {
    pub id: NodeId,
    pub widget_name: String,
    pub current_index: usize,
    pub total_count: usize,
    pub vertical: bool,
    pub paint_background: bool,
    pub paint_material_pill: bool,
    pub style_override: Option<WidgetStyleOverride>,
    /// Populated while a morphing `StyledPopup` touches this group.
    pub morph_edge: Option<Edge>,
    pub morph_start_flat: bool,
    pub morph_end_flat: bool,
}

impl BarGroup {
    pub fn new(id: NodeId, widget_name: impl Into<String>, index: usize, total: usize) -> Self {
        Self {
            id,
            widget_name: widget_name.into(),
            current_index: index,
            total_count: total,
            vertical: false,
            paint_background: true,
            paint_material_pill: false,
            style_override: None,
            morph_edge: None,
            morph_start_flat: false,
            morph_end_flat: false,
        }
    }

    /// Exact `BarContent.qml` group spacing inside each section row.
    pub fn section_spacing(corner_style: CornerStyle, borderless: BorderlessMode) -> f32 {
        if corner_style.is_split_hug() {
            return match borderless {
                BorderlessMode::Transparent => -7.0,
                BorderlessMode::Segmented => -1.0,
                BorderlessMode::Pills | BorderlessMode::Separated => 2.0,
            };
        }
        if corner_style.is_material() {
            return 3.0;
        }
        match (borderless, corner_style.is_panel()) {
            (BorderlessMode::Transparent, _) => -7.0,
            (BorderlessMode::Segmented, true) => 3.0,
            (BorderlessMode::Segmented, false) => -1.0,
            (_, true) => 4.0,
            _ => 2.0,
        }
    }

    /// Resolve per-corner radii respecting `borderless`, `cornerStyle`, overrides, and `morph_edge`.
    pub fn compute_radii(&self, tokens: &AppearanceTokens, box_height: f32) -> CornerRadii {
        if let Some(ov) = &self.style_override
            && let Some(r) = ov.radius
        {
            let mut radii = CornerRadii::uniform(r);
            if let Some(edge) = self.morph_edge {
                radii = radii.flatten_edge(edge, self.morph_start_flat, self.morph_end_flat);
            }
            return radii;
        }
        let is_panel = tokens.corner_style.is_panel();
        let panel_radius = tokens.rounding.unsharpenmore + 4.0; // 10 px
        let full_radius = if is_panel {
            panel_radius
        } else {
            box_height * 0.5
        };
        let mid_radius = if is_panel {
            panel_radius
        } else if tokens.borderless == BorderlessMode::Segmented {
            0.0
        } else if tokens.corner_style == CornerStyle::PlainRect {
            tokens.rounding.unsharpenmore + 2.0 // 8 px
        } else {
            tokens.rounding.unsharpenmore // 6 px
        };

        let (start_r, end_r) = match tokens.borderless {
            BorderlessMode::Separated => (full_radius, full_radius),
            BorderlessMode::Transparent => (full_radius, full_radius),
            BorderlessMode::Pills | BorderlessMode::Segmented => {
                let s = if self.total_count <= 1 || self.current_index == 0 {
                    full_radius
                } else {
                    mid_radius
                };
                let e = if self.total_count <= 1 || self.current_index + 1 >= self.total_count {
                    full_radius
                } else {
                    mid_radius
                };
                (s, e)
            }
        };

        let mut radii = if self.vertical {
            CornerRadii::new(start_r, start_r, end_r, end_r)
        } else {
            CornerRadii::new(start_r, end_r, end_r, start_r)
        };
        if let Some(edge) = self.morph_edge {
            radii = radii.flatten_edge(edge, self.morph_start_flat, self.morph_end_flat);
        }
        radii
    }

    pub fn padding(&self, tokens: &AppearanceTokens) -> f32 {
        if let Some(ov) = &self.style_override
            && let Some(p) = ov.padding
        {
            return p;
        }
        if tokens.corner_style.is_material() && !self.paint_material_pill {
            0.0
        } else {
            5.0
        }
    }

    /// Resolve `(fill, border_width, border_color, content_color, content_overridden)`.
    pub fn resolve_colors(&self, tokens: &AppearanceTokens) -> (Color, f32, Color, Color, bool) {
        let ov_color = self.style_override.as_ref().and_then(|o| o.color.as_deref());
        let (content_color, overridden) = tokens.resolve_bar_content_color(ov_color);

        if self.morph_edge.is_some() {
            return (
                tokens.colors.ui_popup_background,
                0.0,
                Color::TRANSPARENT,
                content_color,
                overridden,
            );
        }
        if !self.paint_background || tokens.borderless == BorderlessMode::Transparent {
            let fill = if tokens.borderless == BorderlessMode::Segmented {
                tokens.colors.ui_background
            } else {
                Color::TRANSPARENT
            };
            return (fill, 0.0, Color::TRANSPARENT, content_color, overridden);
        }

        let fill = if let Some(name) = ov_color {
            tokens.colors.get_by_name(name)
        } else {
            tokens.colors.layer1
        };
        let border_w = self
            .style_override
            .as_ref()
            .and_then(|o| o.border_width)
            .unwrap_or(if tokens.borderless == BorderlessMode::Segmented {
                1.0
            } else {
                0.0
            });
        let border_c = self
            .style_override
            .as_ref()
            .and_then(|o| o.border_color.as_deref())
            .map(|n| tokens.colors.get_by_name(n))
            .unwrap_or(tokens.colors.layer0_border);
        (fill, border_w, border_c, content_color, overridden)
    }

    pub fn emit(
        &self,
        builder: &mut SceneBuilder,
        tokens: &AppearanceTokens,
        bounds: Rect,
        tier: GlassTier,
    ) -> NodeId {
        let radii = self.compute_radii(tokens, bounds.h);
        let (fill, border_w, border_c, _fg, _) = self.resolve_colors(tokens);
        if tokens.glass.enable && fill.a > 0.0 && self.morph_edge.is_none() {
            let params = tokens.glass_params(
                bounds.w,
                bounds.h,
                radii.as_array(),
                fill,
                [0.0; 2],
                [0.0; 2],
                Edge::Top,
                1.0,
            );
            builder.push_glass(
                None,
                bounds,
                params,
                tier,
                false,
                true,
                "hyprlithic-bar",
            );
        }
        builder.push_node(
            Some(self.id),
            bounds,
            Primitive::SolidRect {
                radii,
                color: fill,
                border_width: border_w,
                border_color: border_c,
                fillets: ConcaveFillets::default(),
            },
            Some(HitMeta {
                id: self.id,
                radii,
                cursor: CursorShape::Default,
                focusable: false,
                consumes_pointer: false,
                accepts_wheel: false,
            }),
        )
    }
}

/// Geometry descriptor for one edge-attached tab in `cornerStyle: 6` (Split Hug).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitHugTab {
    pub rect: Rect,
    pub radii: CornerRadii,
    pub fillets: ConcaveFillets,
}

/// Exact `cornerStyle: 6` Split Hug 3-tab bar layout (`barHeight = exclusiveZone = 44`,
/// `screenRounding = 23`, horizontal tab padding `+16`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitHugTabs {
    pub bar_height: f32,
    pub exclusive_zone: f32,
    pub screen_rounding: f32,
    pub left: Option<SplitHugTab>,
    pub center: Option<SplitHugTab>,
    pub right: Option<SplitHugTab>,
}

impl SplitHugTabs {
    /// Compute the 3 edge-attached tabs for a screen of width `screen_w`.
    pub fn compute(
        tokens: &AppearanceTokens,
        screen_w: f32,
        left_row_w: f32,
        center_row_w: f32,
        right_row_w: f32,
        bar_edge: Edge,
    ) -> Self {
        let bar_h = tokens.sizes.bar_height_for(CornerStyle::SplitHug); // 44
        let excl = tokens
            .sizes
            .exclusive_zone_for(CornerStyle::SplitHug, false, false, false); // 44
        let sr = tokens.rounding.screen_rounding; // 23
        let pad_h = 16.0; // `row.implicitWidth + 16` from BarContent.qml
        let bottom = bar_edge == Edge::Bottom;

        let make_tab = |x: f32, w: f32, is_left_edge: bool, is_right_edge: bool| -> SplitHugTab {
            let inner_l = if is_left_edge { 0.0 } else { sr };
            let inner_r = if is_right_edge { 0.0 } else { sr };
            let radii = if bottom {
                CornerRadii::new(inner_l, inner_r, 0.0, 0.0)
            } else {
                CornerRadii::new(0.0, 0.0, inner_r, inner_l)
            };
            // Concave outward flares along screen edge + inner hang fillets for liquidLens.frag.
            let flares = [
                if is_left_edge { 0.0 } else { sr },
                if is_right_edge { 0.0 } else { sr },
            ];
            let hangs = [
                if is_left_edge { sr } else { 0.0 },
                if is_right_edge { sr } else { 0.0 },
            ];
            SplitHugTab {
                rect: Rect::new(x, 0.0, w, bar_h),
                radii,
                fillets: ConcaveFillets {
                    flares,
                    hangs,
                    edge: bar_edge,
                },
            }
        };

        let left = (left_row_w > 0.0).then(|| make_tab(0.0, left_row_w + pad_h, true, false));
        let center = (center_row_w > 0.0).then(|| {
            let w = center_row_w + pad_h;
            make_tab((screen_w - w) * 0.5, w, false, false)
        });
        let right = (right_row_w > 0.0).then(|| {
            let w = right_row_w + pad_h;
            make_tab((screen_w - w).max(0.0), w, false, true)
        });

        Self {
            bar_height: bar_h,
            exclusive_zone: excl,
            screen_rounding: sr,
            left,
            center,
            right,
        }
    }

    /// Emit all non-empty tabs with tight per-tab `GlassRegion`s (never blurs empty gaps!).
    pub fn emit(
        &self,
        builder: &mut SceneBuilder,
        tokens: &AppearanceTokens,
        tier: GlassTier,
    ) {
        let tabs = [self.left, self.center, self.right];
        for tab in tabs.into_iter().flatten() {
            let bg = tokens.colors.ui_background;
            if tokens.glass.enable {
                let params = tokens.glass_params(
                    tab.rect.w,
                    tab.rect.h,
                    tab.radii.as_array(),
                    bg,
                    tab.fillets.flares,
                    tab.fillets.hangs,
                    tab.fillets.edge,
                    1.0,
                );
                builder.push_glass(
                    None,
                    tab.rect,
                    params,
                    tier,
                    false,
                    true,
                    "hyprlithic-bar",
                );
            }
            builder.push_node(
                None,
                tab.rect,
                Primitive::SolidRect {
                    radii: tab.radii,
                    color: bg,
                    border_width: 0.0,
                    border_color: Color::TRANSPARENT,
                    fillets: tab.fillets,
                },
                None,
            );
        }
    }
}

/// `StyledPopup.qml` / `TooltipMorph` emitter (radius `28`, inner margin `8`,
/// 10 px concave morph fillets, light-mode captured-window contrast).
#[derive(Debug, Clone)]
pub struct StyledPopup {
    pub id: NodeId,
    pub state: StyledTooltipState,
    pub has_captured_window: bool,
    pub inner_margin: f32,
}

impl StyledPopup {
    pub fn new(id: NodeId, style: TooltipStyle, click_to_show: bool) -> Self {
        Self {
            id,
            state: StyledTooltipState::new(style, click_to_show),
            has_captured_window: false,
            inner_margin: 8.0,
        }
    }

    /// Resolve `(fg, fg_variant)` per `StyledPopup.qml` light-mode glass rule.
    pub fn text_colors(&self, tokens: &AppearanceTokens) -> (Color, Color) {
        tokens.resolve_popup_text_colors(self.has_captured_window)
    }

    /// Emit morphing or non-morphing popup card + concave 10 px fillets into `builder`.
    /// Returns computed `MorphGeometry` (when `style == Morph`) so the owning `BarGroup`
    /// can flatten its touching edge.
    pub fn emit(
        &self,
        builder: &mut SceneBuilder,
        tokens: &AppearanceTokens,
        bar_edge: Edge,
        group_rect: Rect,
        content_w: f32,
        content_h: f32,
        tier: GlassTier,
    ) -> Option<MorphGeometry> {
        if !self.state.is_visible() {
            return None;
        }
        let card_w = content_w + self.inner_margin * 2.0;
        let card_h = content_h + self.inner_margin * 2.0;
        let screen = builder.viewport();
        let is_morph = self.state.style == TooltipStyle::Morph;
        let morph = is_morph.then(|| {
            MorphGeometry::compute(
                bar_edge,
                group_rect,
                card_w,
                card_h,
                screen.w,
                screen.h,
                self.state.fillet_radius,
            )
        });

        let card_rect = morph.map(|m| m.card_rect).unwrap_or_else(|| {
            let x = (group_rect.center_x() - card_w * 0.5)
                .clamp(10.0, (screen.w - card_w - 10.0).max(10.0));
            let y = match bar_edge {
                Edge::Top => group_rect.bottom() + 4.0,
                Edge::Bottom => group_rect.y - card_h - 4.0,
                _ => group_rect.center_y() - card_h * 0.5,
            };
            Rect::new(x, y, card_w, card_h)
        });

        let r = tokens.rounding.popup_card; // 28 px
        let radii = match morph {
            Some(m) => CornerRadii::new(
                if m.flat_tl { 0.0 } else { r },
                if m.flat_tr { 0.0 } else { r },
                if m.flat_br { 0.0 } else { r },
                if m.flat_bl { 0.0 } else { r },
            ),
            None => CornerRadii::uniform(r),
        };

        let (sx, sy) = if bar_edge.is_vertical() {
            (self.state.scale_cross.value, self.state.scale_along.value)
        } else {
            (self.state.scale_along.value, self.state.scale_cross.value)
        };
        let pivot_x = card_rect.center_x();
        let pivot_y = if bar_edge == Edge::Top {
            card_rect.y
        } else if bar_edge == Edge::Bottom {
            card_rect.bottom()
        } else {
            card_rect.center_y()
        };

        let prev_layer = builder.current_layer();
        builder.set_layer(if is_morph {
            ZLayer::Tooltip
        } else {
            ZLayer::Popup
        });
        builder.push_opacity(self.state.body_opacity.value);
        builder.push_transform(crate::scene::Transform2D::scale_about(
            sx, sy, pivot_x, pivot_y,
        ));

        let bg = tokens.colors.ui_popup_background;
        if !is_morph {
            builder.push_node(
                None,
                card_rect,
                Primitive::Shadow {
                    radii,
                    blur: 0.9 * tokens.sizes.elevation_margin,
                    spread: 1.0,
                    offset: Point::new(0.0, 1.0),
                    color: tokens.colors.shadow,
                },
                None,
            );
        }

        if tokens.glass.enable {
            let params = tokens.glass_params(
                card_rect.w,
                card_rect.h,
                radii.as_array(),
                bg.with_alpha(tokens.glass.tint_strength),
                [0.0; 2],
                [0.0; 2],
                bar_edge,
                self.state.body_opacity.value,
            );
            builder.push_glass(
                None,
                card_rect,
                params,
                tier,
                true,
                false,
                if is_morph {
                    "hyprlithic-popup-morph"
                } else {
                    "hyprlithic-popup"
                },
            );
        }

        builder.push_node(
            Some(self.id),
            card_rect,
            Primitive::SolidRect {
                radii,
                color: bg,
                border_width: if is_morph { 0.0 } else { 1.0 },
                border_color: if is_morph {
                    Color::TRANSPARENT
                } else {
                    tokens.colors.layer0_border
                },
                fillets: ConcaveFillets::default(),
            },
            Some(HitMeta {
                id: self.id,
                radii,
                cursor: CursorShape::Default,
                focusable: false,
                consumes_pointer: true,
                accepts_wheel: false,
            }),
        );

        // Emit the two 10 px concave morph fillets connecting BarGroup <-> card.
        if let Some(m) = morph {
            for f in [m.start_fillet, m.end_fillet] {
                if f.r > 0.1 {
                    let f_rect = Rect::new(card_rect.x + f.x, card_rect.y + f.y, f.r, f.r);
                    builder.push_node(
                        None,
                        f_rect,
                        Primitive::PathFillet {
                            radius: f.r,
                            flip_h: f.flip_h,
                            flip_v: f.flip_v,
                            color: bg,
                        },
                        None,
                    );
                }
            }
        }

        builder.pop_transform();
        builder.pop_opacity();
        builder.set_layer(prev_layer);
        morph
    }
}

/// Alias type highlighting morphing tooltip ergonomics (`tooltips.style: "morph"`).
pub type TooltipMorph = StyledPopup;

/// `RippleButton.qml` widget (supports glass rest state, toggled state, radius morph, ripple).
#[derive(Debug, Clone)]
pub struct RippleButton {
    pub id: NodeId,
    pub label: String,
    pub button_radius: f32,
    pub button_radius_pressed: f32,
    pub toggled: bool,
    pub glass: bool,
    pub hovered: bool,
    pub pressed: bool,
    pub focused_by_keyboard: bool,
    pub ripple: Option<RippleState>,
}

impl RippleButton {
    pub fn new(id: NodeId, label: impl Into<String>, tokens: &AppearanceTokens) -> Self {
        Self {
            id,
            label: label.into(),
            button_radius: tokens.rounding.small,
            button_radius_pressed: tokens.rounding.small,
            toggled: false,
            glass: false,
            hovered: false,
            pressed: false,
            focused_by_keyboard: false,
            ripple: None,
        }
    }

    pub fn emit(
        &self,
        builder: &mut SceneBuilder,
        tokens: &AppearanceTokens,
        bounds: Rect,
        tier: GlassTier,
    ) -> NodeId {
        let glass_active = self.glass && !self.toggled && tokens.glass.enable;
        let r = if self.pressed {
            self.button_radius_pressed
        } else {
            self.button_radius
        };
        let radii = CornerRadii::uniform(r);

        let (bg, border_w, border_c, fg) = if glass_active {
            let fill = if self.hovered {
                tokens.colors.layer1_hover.transparentize(0.6)
            } else {
                Color::TRANSPARENT
            };
            (
                fill,
                1.0,
                tokens.colors.outline_variant.transparentize(0.55),
                tokens.colors.on_layer1,
            )
        } else if self.toggled {
            let fill = if self.pressed {
                tokens.colors.primary_active
            } else if self.hovered {
                tokens.colors.primary_hover
            } else {
                tokens.colors.primary
            };
            (fill, 0.0, Color::TRANSPARENT, tokens.colors.on_primary)
        } else {
            let fill = if self.pressed {
                tokens.colors.layer1_active
            } else if self.hovered {
                tokens.colors.layer1_hover
            } else {
                tokens.colors.layer1
            };
            (fill, 0.0, Color::TRANSPARENT, tokens.colors.on_layer1)
        };

        if glass_active {
            let params = tokens.glass_params(
                bounds.w,
                bounds.h,
                radii.as_array(),
                bg,
                [0.0; 2],
                [0.0; 2],
                Edge::Top,
                1.0,
            );
            builder.push_glass(None, bounds, params, tier, false, false, "hyprlithic-bar");
        }

        let node_id = builder.push_node(
            Some(self.id),
            bounds,
            Primitive::SolidRect {
                radii,
                color: bg,
                border_width: border_w,
                border_color: border_c,
                fillets: ConcaveFillets::default(),
            },
            Some(HitMeta {
                id: self.id,
                radii,
                cursor: CursorShape::Pointer,
                focusable: true,
                consumes_pointer: true,
                accepts_wheel: false,
            }),
        );

        // M3 StateLayer overlay opacity.
        let state_alpha = if self.pressed {
            state_opacity::PRESS
        } else if self.focused_by_keyboard {
            state_opacity::FOCUS
        } else if self.hovered {
            state_opacity::HOVER
        } else {
            0.0
        };
        if state_alpha > 0.0 {
            builder.push_node(
                None,
                bounds,
                Primitive::SolidRect {
                    radii,
                    color: fg.with_alpha(state_alpha),
                    border_width: 0.0,
                    border_color: Color::TRANSPARENT,
                    fillets: ConcaveFillets::default(),
                },
                None,
            );
        }

        if let Some(rip) = self.ripple
            && rip.is_active()
        {
            builder.push_clip(bounds, radii);
            builder.push_node(
                None,
                bounds,
                Primitive::Ripple {
                    origin: Point::new(bounds.x + rip.origin.x, bounds.y + rip.origin.y),
                    radius: rip.radius,
                    color: fg,
                    alpha: rip.alpha * 0.24,
                    clip_radii: radii,
                },
                None,
            );
            builder.pop_clip();
        }

        if !self.label.is_empty() {
            builder.push_node(
                None,
                bounds,
                Primitive::Text {
                    text: self.label.clone(),
                    font_family: tokens.font.family_main.clone(),
                    font_size: tokens.font.small,
                    weight: tokens.font.weight_main,
                    width_axis: tokens.font.width_main,
                    fill_axis: None,
                    opsz_axis: None,
                    color: fg,
                    align: crate::scene::TextAlign::Center,
                    valign: crate::scene::VerticalAlign::Center,
                    max_lines: 1,
                    ellipsis: true,
                    tabular_nums: false,
                },
                None,
            );
        }

        if self.focused_by_keyboard {
            let prev = builder.current_layer();
            builder.set_layer(ZLayer::FocusRing);
            builder.push_node(
                None,
                Rect::new(bounds.x - 2.0, bounds.y - 2.0, bounds.w + 4.0, bounds.h + 4.0),
                Primitive::SolidRect {
                    radii: CornerRadii::uniform(r + 2.0),
                    color: Color::TRANSPARENT,
                    border_width: 2.0,
                    border_color: tokens.colors.primary,
                    fillets: ConcaveFillets::default(),
                },
                None,
            );
            builder.set_layer(prev);
        }
        node_id
    }
}

/// M3 Expressive Toggle switch (52x32 track, thumb 16/24/28 px).
#[derive(Debug, Clone)]
pub struct Toggle {
    pub id: NodeId,
    pub checked: bool,
    pub pressed: bool,
    pub thumb_pos: ScalarTween,
    pub thumb_size: ScalarTween,
}

impl Toggle {
    pub const TRACK_W: f32 = 52.0;
    pub const TRACK_H: f32 = 32.0;

    pub fn new(id: NodeId, checked: bool) -> Self {
        let initial_pos = if checked { 1.0 } else { 0.0 };
        let initial_size = if checked { 24.0 } else { 16.0 };
        Self {
            id,
            checked,
            pressed: false,
            thumb_pos: ScalarTween::new(initial_pos, MotionPreset::EXPRESSIVE_FAST_SPATIAL),
            thumb_size: ScalarTween::new(initial_size, MotionPreset::EXPRESSIVE_FAST_SPATIAL),
        }
    }

    pub fn set_checked(&mut self, checked: bool, reduce_motion: bool) {
        self.checked = checked;
        self.thumb_pos.set_target(
            if checked { 1.0 } else { 0.0 },
            MotionPreset::EXPRESSIVE_FAST_SPATIAL,
            reduce_motion,
        );
        self.sync_thumb_size(reduce_motion);
    }

    pub fn set_pressed(&mut self, pressed: bool, reduce_motion: bool) {
        self.pressed = pressed;
        self.sync_thumb_size(reduce_motion);
    }

    fn sync_thumb_size(&mut self, reduce_motion: bool) {
        let target = if self.pressed {
            28.0
        } else if self.checked {
            24.0
        } else {
            16.0
        };
        self.thumb_size
            .set_target(target, MotionPreset::EXPRESSIVE_FAST_SPATIAL, reduce_motion);
    }

    pub fn advance(&mut self, dt_s: f32) -> bool {
        self.thumb_pos.advance(dt_s) | self.thumb_size.advance(dt_s)
    }

    pub fn emit(&self, builder: &mut SceneBuilder, tokens: &AppearanceTokens, bounds: Rect) {
        let track_r = CornerRadii::uniform(bounds.h * 0.5);
        let (track_bg, border_w, border_c, thumb_col) = if self.checked {
            (
                tokens.colors.primary,
                0.0,
                Color::TRANSPARENT,
                tokens.colors.on_primary,
            )
        } else {
            (
                tokens.colors.surface_container_highest,
                2.0,
                tokens.colors.outline,
                tokens.colors.outline,
            )
        };
        builder.push_node(
            Some(self.id),
            bounds,
            Primitive::SolidRect {
                radii: track_r,
                color: track_bg,
                border_width: border_w,
                border_color: border_c,
                fillets: ConcaveFillets::default(),
            },
            Some(HitMeta {
                id: self.id,
                radii: track_r,
                cursor: CursorShape::Pointer,
                focusable: true,
                consumes_pointer: true,
                accepts_wheel: false,
            }),
        );
        let sz = self.thumb_size.value;
        let pad_off = 16.0;
        let cx = bounds.x + pad_off + (bounds.w - pad_off * 2.0) * self.thumb_pos.value.clamp(0.0, 1.0);
        let cy = bounds.center_y();
        let thumb_rect = Rect::new(cx - sz * 0.5, cy - sz * 0.5, sz, sz);
        builder.push_node(
            None,
            thumb_rect,
            Primitive::SolidRect {
                radii: CornerRadii::uniform(sz * 0.5),
                color: thumb_col,
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
                fillets: ConcaveFillets::default(),
            },
            None,
        );
    }
}

/// M3 Expressive Slider (track gap around vertical pill handle, wheel/drag clamping).
#[derive(Debug, Clone)]
pub struct Slider {
    pub id: NodeId,
    pub value: f32,
    pub step: f32,
    pub dragging: bool,
    pub track_height: f32,
    pub gap_px: f32,
}

impl Slider {
    pub fn new(id: NodeId, value: f32) -> Self {
        Self {
            id,
            value: value.clamp(0.0, 1.0),
            step: 0.05,
            dragging: false,
            track_height: 16.0,
            gap_px: 4.0,
        }
    }

    pub fn set_from_pointer_x(&mut self, local_x: f32, width: f32) {
        if width > 0.0 {
            self.value = (local_x / width).clamp(0.0, 1.0);
        }
    }

    pub fn step_delta(&mut self, steps: f32) {
        self.value = (self.value + steps * self.step).clamp(0.0, 1.0);
    }

    pub fn emit(&self, builder: &mut SceneBuilder, tokens: &AppearanceTokens, bounds: Rect) {
        let thumb_w = if self.dragging { 3.0 } else { 4.0 };
        let thumb_h = bounds.h.max(24.0);
        let ty = bounds.center_y() - self.track_height * 0.5;
        let thumb_cx = bounds.x + bounds.w * self.value.clamp(0.0, 1.0);

        let active_w = (thumb_cx - bounds.x - self.gap_px - thumb_w * 0.5).max(0.0);
        if active_w > 0.5 {
            builder.push_node(
                None,
                Rect::new(bounds.x, ty, active_w, self.track_height),
                Primitive::SolidRect {
                    radii: CornerRadii::new(8.0, 2.0, 2.0, 8.0),
                    color: tokens.colors.primary,
                    border_width: 0.0,
                    border_color: Color::TRANSPARENT,
                    fillets: ConcaveFillets::default(),
                },
                None,
            );
        }
        let inactive_x = (thumb_cx + thumb_w * 0.5 + self.gap_px).min(bounds.right());
        let inactive_w = (bounds.right() - inactive_x).max(0.0);
        if inactive_w > 0.5 {
            builder.push_node(
                None,
                Rect::new(inactive_x, ty, inactive_w, self.track_height),
                Primitive::SolidRect {
                    radii: CornerRadii::new(2.0, 8.0, 8.0, 2.0),
                    color: tokens.colors.secondary_container,
                    border_width: 0.0,
                    border_color: Color::TRANSPARENT,
                    fillets: ConcaveFillets::default(),
                },
                None,
            );
        }
        builder.push_node(
            Some(self.id),
            Rect::new(
                thumb_cx - thumb_w * 0.5,
                bounds.center_y() - thumb_h * 0.5,
                thumb_w,
                thumb_h,
            ),
            Primitive::SolidRect {
                radii: CornerRadii::uniform(thumb_w * 0.5),
                color: tokens.colors.primary,
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
                fillets: ConcaveFillets::default(),
            },
            Some(HitMeta {
                id: self.id,
                radii: CornerRadii::uniform(0.0),
                cursor: CursorShape::EwResize,
                focusable: true,
                consumes_pointer: true,
                accepts_wheel: true,
            }),
        );
    }
}

/// Circular or filled pie-wedge progress indicator (`Resources`, `Media`, `BatteryIndicator`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProgressRing {
    pub value: f32,
    pub track_width: f32,
    pub filled_mode: bool,
    pub track_color: Color,
    pub fill_color: Color,
}

impl ProgressRing {
    pub fn outline(value: f32, track_width: f32, tokens: &AppearanceTokens) -> Self {
        Self {
            value: value.clamp(0.0, 1.0),
            track_width,
            filled_mode: false,
            track_color: tokens.colors.secondary_container,
            fill_color: tokens.colors.primary,
        }
    }

    pub fn filled(value: f32, tokens: &AppearanceTokens) -> Self {
        Self {
            value: value.clamp(0.0, 1.0),
            track_width: 0.0,
            filled_mode: true,
            track_color: tokens.colors.secondary_container,
            fill_color: tokens.colors.primary,
        }
    }

    pub fn emit(&self, builder: &mut SceneBuilder, id: Option<NodeId>, bounds: Rect) -> NodeId {
        builder.push_node(
            id,
            bounds,
            Primitive::ProgressRing {
                progress: self.value.clamp(0.0, 1.0),
                track_width: self.track_width,
                track_color: self.track_color,
                fill_color: self.fill_color,
                start_angle_rad: -PI * 0.5,
                rounded_caps: !self.filled_mode,
                filled_mode: self.filled_mode,
            },
            None,
        )
    }
}
