//! `StyledPopup.qml` morphing popup engine (`tooltips.style: "morph"`, `clickToShow`, `10 px`
//! concave fillets, `30 px` group-edge snap, `radius: 28`), `BouncyPopup`, `StyledPopupValueRow`,
//! and `PopupToolTip` (fixing the Quickshell `extraVisibleCondition` trap).

#![allow(dead_code)]

use crate::bar::config_theme::{BarConfig, BarTheme, TooltipStyle};
use crate::bar::types::{
    AnimatedScalar, CornerFilletQuadrant, Corners, DrawNode, EasingCurve, Edge, GlassFillets,
    GlassParams, GlassTier, IconSpec, Rect, Rgba, TextAlign, TextStyle,
};

pub const POPUP_INNER_MARGIN: f32 = 8.0;
pub const POPUP_BOUNCE_ROOM: f32 = 24.0;
pub const MORPH_FILLET_RADIUS: f32 = 10.0;
pub const MORPH_SNAP_RANGE: f32 = 30.0; // 10 + 10 * 2
pub const MORPH_SYNC_DELAY_MS: u64 = 50;
pub const MORPH_LAYER_TIMEOUT_MS: u64 = 250;
pub const POPUP_CONTENT_DELAY_MS: u64 = 90;

/// Morph edge-attachment metadata bound back onto ancestor `BarGroup`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MorphAttachment {
    pub edge: Edge,
    pub start_flat: bool,
    pub end_flat: bool,
    pub fillets: [Option<(Rect, CornerFilletQuadrant)>; 2],
    pub snapped_card_rect: Rect,
}

/// Complete animated popup surface frame emitted for `Layer::Overlay` / `xdg_popup`.
#[derive(Debug, Clone, PartialEq)]
pub struct PopupSurfaceFrame {
    pub namespace: String,
    pub anchor_rect: Rect,
    pub card_rect: Rect,
    pub radii: Corners,
    pub border_width: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub body_opacity: f32,
    pub content_opacity: f32,
    pub content_shift_x: f32,
    pub content_shift_y: f32,
    pub morph: Option<MorphAttachment>,
    pub fg_color: Rgba,
    pub fg_variant_color: Rgba,
    pub nodes: Vec<DrawNode>,
}

/// Stateful controller for `StyledPopup.qml` open/close/morph/clickToShow semantics.
#[derive(Debug, Clone, PartialEq)]
pub struct TooltipMorphController {
    pub active_id: Option<String>,
    pub anchor_rect: Rect,
    pub group_rect: Option<Rect>,
    pub hovered_id: Option<String>,
    pub click_toggled_id: Option<String>,
    pub sync_ready_at_ms: Option<u64>,
    pub open_started_at_ms: u64,
    pub is_closing: bool,
    pub scale_cross: AnimatedScalar,
    pub scale_along: AnimatedScalar,
    pub body_opacity: AnimatedScalar,
    pub content_opacity: AnimatedScalar,
    pub content_shift: AnimatedScalar,
}

impl Default for TooltipMorphController {
    fn default() -> Self {
        Self {
            active_id: None,
            anchor_rect: Rect::default(),
            group_rect: None,
            hovered_id: None,
            click_toggled_id: None,
            sync_ready_at_ms: None,
            open_started_at_ms: 0,
            is_closing: false,
            scale_cross: AnimatedScalar::new_settled(0.4),
            scale_along: AnimatedScalar::new_settled(0.8),
            body_opacity: AnimatedScalar::new_settled(0.0),
            content_opacity: AnimatedScalar::new_settled(0.0),
            content_shift: AnimatedScalar::new_settled(-16.0),
        }
    }
}

impl TooltipMorphController {
    pub fn should_show(&self, cfg: &BarConfig, style_editor_open: bool, id: &str) -> bool {
        if !cfg.tooltips.enable || style_editor_open {
            return false;
        }
        if cfg.tooltips.click_to_show {
            self.click_toggled_id.as_deref() == Some(id)
        } else {
            self.hovered_id.as_deref() == Some(id)
        }
    }

    pub fn on_press(
        &mut self,
        cfg: &BarConfig,
        style_editor_open: bool,
        id: &str,
        anchor_rect: Rect,
        group_rect: Option<Rect>,
        now_ms: u64,
    ) {
        if !cfg.tooltips.enable || style_editor_open || !cfg.tooltips.click_to_show {
            return;
        }
        if self.click_toggled_id.as_deref() == Some(id) {
            self.dismiss(cfg, now_ms);
        } else {
            self.click_toggled_id = Some(id.to_string());
            self.begin_open(cfg, id, anchor_rect, group_rect, now_ms);
        }
    }

    pub fn on_hover(
        &mut self,
        cfg: &BarConfig,
        style_editor_open: bool,
        id: Option<&str>,
        anchor_rect: Rect,
        group_rect: Option<Rect>,
        now_ms: u64,
    ) {
        self.hovered_id = id.map(str::to_string);
        if cfg.tooltips.click_to_show || !cfg.tooltips.enable || style_editor_open {
            return;
        }
        match id {
            Some(target) => {
                if self.active_id.as_deref() != Some(target) || self.is_closing {
                    self.begin_open(cfg, target, anchor_rect, group_rect, now_ms);
                }
            }
            None => self.dismiss(cfg, now_ms),
        }
    }

    pub fn dismiss(&mut self, cfg: &BarConfig, now_ms: u64) {
        self.click_toggled_id = None;
        if self.active_id.is_none() || self.is_closing {
            return;
        }
        self.is_closing = true;
        self.sync_ready_at_ms = None;
        let is_morph = cfg.tooltips.style == TooltipStyle::Morph;
        let (target_cross, target_along) = if is_morph { (0.01, 1.0) } else { (0.4, 0.85) };
        self.scale_cross
            .set_target(target_cross, now_ms, 220, EasingCurve::EmphasizedAccel);
        self.scale_along
            .set_target(target_along, now_ms, 220, EasingCurve::EmphasizedAccel);
        self.body_opacity
            .set_target(0.0, now_ms, 200, EasingCurve::EmphasizedAccel);
        self.content_opacity
            .set_target(0.0, now_ms, 120, EasingCurve::Linear);
    }

    fn begin_open(
        &mut self,
        cfg: &BarConfig,
        id: &str,
        anchor_rect: Rect,
        group_rect: Option<Rect>,
        now_ms: u64,
    ) {
        let is_morph = cfg.tooltips.style == TooltipStyle::Morph;
        self.active_id = Some(id.to_string());
        self.anchor_rect = anchor_rect;
        self.group_rect = group_rect;
        self.is_closing = false;
        self.open_started_at_ms = now_ms;
        self.sync_ready_at_ms = if is_morph {
            Some(now_ms + MORPH_SYNC_DELAY_MS)
        } else {
            Some(now_ms)
        };
        let away = if cfg.bottom { -1.0 } else { 1.0 };
        self.scale_cross.snap(if is_morph { 0.01 } else { 0.4 });
        self.scale_along.snap(if is_morph { 1.0 } else { 0.8 });
        self.body_opacity.snap(0.0);
        self.content_opacity.snap(0.0);
        self.content_shift.snap(-16.0 * away);

        self.scale_cross
            .set_target(1.0, now_ms, 500, EasingCurve::ExpressiveFastSpatial);
        self.scale_along
            .set_target(1.0, now_ms, 500, EasingCurve::ExpressiveDefaultSpatial);
        self.body_opacity
            .set_target(1.0, now_ms, 200, EasingCurve::ExpressiveEffects);
    }

    /// Advances popup animations; returns `true` while still animating (needs another frame).
    pub fn tick(&mut self, now_ms: u64) -> bool {
        if self.active_id.is_none() {
            return false;
        }
        if !self.is_closing
            && self.content_opacity.to < 0.5
            && now_ms.saturating_sub(self.open_started_at_ms) >= POPUP_CONTENT_DELAY_MS
        {
            self.content_opacity
                .set_target(1.0, now_ms, 200, EasingCurve::ExpressiveEffects);
            self.content_shift
                .set_target(0.0, now_ms, 500, EasingCurve::ExpressiveFastSpatial);
        }

        self.scale_cross.tick(now_ms);
        self.scale_along.tick(now_ms);
        self.body_opacity.tick(now_ms);
        self.content_opacity.tick(now_ms);
        self.content_shift.tick(now_ms);

        if self.is_closing
            && self.body_opacity.settled
            && self.scale_cross.settled
            && self.scale_along.settled
            && self.content_opacity.settled
        {
            self.active_id = None;
            self.group_rect = None;
            self.is_closing = false;
            return false;
        }

        let waiting_sync = self.sync_ready_at_ms.is_some_and(|t| now_ms < t);
        let waiting_content = !self.is_closing
            && now_ms.saturating_sub(self.open_started_at_ms) < POPUP_CONTENT_DELAY_MS;
        waiting_sync
            || waiting_content
            || !self.scale_cross.settled
            || !self.scale_along.settled
            || !self.body_opacity.settled
            || !self.content_opacity.settled
            || !self.content_shift.settled
    }

    pub fn is_visible(&self) -> bool {
        self.active_id.is_some()
    }

    /// Computes exact popup card rect, flattened corners, and `10 px` concave fillets for morph mode.
    pub fn compute_surface_geometry(
        &self,
        cfg: &BarConfig,
        theme: &BarTheme,
        monitor_width: f32,
        monitor_height: f32,
        content_w: f32,
        content_h: f32,
        has_captured_window: bool,
        glass_tier: GlassTier,
    ) -> Option<PopupSurfaceFrame> {
        let _id = self.active_id.as_ref()?;
        let is_morph = cfg.tooltips.style == TooltipStyle::Morph;
        let card_w = content_w + POPUP_INNER_MARGIN * 2.0;
        let card_h = content_h + POPUP_INNER_MARGIN * 2.0;
        let base_r = theme.rounding.large + 5.0; // 28 px

        let desired_x = (self.anchor_rect.center_x() - card_w * 0.5)
            .clamp(8.0, (monitor_width - card_w - 8.0).max(8.0));
        let desired_y = if cfg.vertical {
            (self.anchor_rect.center_y() - card_h * 0.5)
                .clamp(8.0, (monitor_height - card_h - 8.0).max(8.0))
        } else if cfg.bottom {
            self.anchor_rect.y - card_h
        } else {
            self.anchor_rect.bottom()
        };

        let mut card_rect = Rect::new(desired_x, desired_y, card_w, card_h);
        let mut radii = Corners::all(base_r);
        let mut morph = None;
        let mut border_width = if is_morph { 0.0 } else { 1.0 };

        if is_morph && let Some(group) = self.group_rect {
            border_width = 0.0;
            let (edge, touch_y_or_x) = if cfg.vertical {
                if cfg.bottom {
                    (Edge::Right, group.x)
                } else {
                    (Edge::Left, group.right())
                }
            } else if cfg.bottom {
                (Edge::Bottom, group.bottom())
            } else {
                (Edge::Top, group.y)
            };
            let _ = touch_y_or_x;

            // Snap card edges horizontally (or vertically) to ancestor BarGroup within 30 px.
            if !cfg.vertical {
                let orig_right = card_rect.right();
                if (card_rect.x - group.x).abs() <= MORPH_SNAP_RANGE {
                    card_rect.x = group.x;
                }
                if (orig_right - group.right()).abs() <= MORPH_SNAP_RANGE {
                    card_rect.w = (group.right() - card_rect.x).max(card_w);
                }
                let start_flat = (card_rect.x - group.x).abs() <= 0.5;
                let end_flat = (card_rect.right() - group.right()).abs() <= 0.5;
                if cfg.bottom {
                    if start_flat {
                        radii.bl = 0.0;
                    }
                    if end_flat {
                        radii.br = 0.0;
                    }
                } else {
                    if start_flat {
                        radii.tl = 0.0;
                    }
                    if end_flat {
                        radii.tr = 0.0;
                    }
                }
                let fy = if cfg.bottom {
                    card_rect.bottom() - MORPH_FILLET_RADIUS
                } else {
                    card_rect.y
                };
                let fr = MORPH_FILLET_RADIUS;
                let f_left = start_flat.then_some((
                    Rect::new(card_rect.x - fr, fy, fr, fr),
                    if cfg.bottom {
                        CornerFilletQuadrant::BottomRight
                    } else {
                        CornerFilletQuadrant::TopRight
                    },
                ));
                let f_right = end_flat.then_some((
                    Rect::new(card_rect.right(), fy, fr, fr),
                    if cfg.bottom {
                        CornerFilletQuadrant::BottomLeft
                    } else {
                        CornerFilletQuadrant::TopLeft
                    },
                ));
                morph = Some(MorphAttachment {
                    edge,
                    start_flat,
                    end_flat,
                    fillets: [f_left, f_right],
                    snapped_card_rect: card_rect,
                });
            } else {
                let start_flat = (card_rect.y - group.y).abs() <= MORPH_SNAP_RANGE;
                let end_flat = (card_rect.bottom() - group.bottom()).abs() <= MORPH_SNAP_RANGE;
                if start_flat {
                    card_rect.y = group.y;
                }
                if end_flat {
                    card_rect.h = (group.bottom() - card_rect.y).max(card_h);
                }
                let fx = if cfg.bottom {
                    card_rect.right() - MORPH_FILLET_RADIUS
                } else {
                    card_rect.x
                };
                let fr = MORPH_FILLET_RADIUS;
                morph = Some(MorphAttachment {
                    edge,
                    start_flat,
                    end_flat,
                    fillets: [
                        start_flat.then_some((Rect::new(fx, card_rect.y - fr, fr, fr), CornerFilletQuadrant::BottomLeft)),
                        end_flat.then_some((Rect::new(fx, card_rect.bottom(), fr, fr), CornerFilletQuadrant::TopLeft)),
                    ],
                    snapped_card_rect: card_rect,
                });
            }
        }

        let (fg_color, fg_variant_color) = theme.popup_fg_colors(has_captured_window);
        let (sx, sy) = if cfg.vertical {
            (self.scale_cross.current, self.scale_along.current)
        } else {
            (self.scale_along.current, self.scale_cross.current)
        };
        let (shift_x, shift_y) = if cfg.vertical {
            (self.content_shift.current, 0.0)
        } else {
            (0.0, self.content_shift.current)
        };

        let mut nodes = Vec::new();
        if !is_morph {
            nodes.push(DrawNode::ShadowRect {
                rect: card_rect,
                radii,
                blur: 0.9 * theme.sizes.elevation_margin,
                offset_y: 1.0,
                spread: 1.0,
                color: theme.col_shadow,
            });
        }
        if cfg.glass.enable {
            let mut glass_cfg = cfg.glass.clone();
            glass_cfg.tint_strength = 0.08;
            let smart_mode = cfg.appearance.smart_theme && cfg.appearance.theme_mode == "smart";
            nodes.push(DrawNode::GlassRect {
                rect: card_rect,
                params: GlassParams {
                    tier: glass_tier,
                    radii,
                    wash: theme.glass_wash(&glass_cfg, smart_mode, theme.col_ui_popup_background),
                    opacity: self.body_opacity.current,
                    rim_width: cfg.glass.rim_width,
                    pull: cfg.glass.pull,
                    split: cfg.glass.split,
                    haze: cfg.glass.haze,
                    vividness: cfg.glass.vividness,
                    sheen: cfg.glass.sheen,
                    fillets: GlassFillets::default(),
                },
            });
        } else {
            nodes.push(DrawNode::RoundedRect {
                rect: card_rect,
                radii,
                fill: theme.col_ui_popup_background,
                border_width,
                border_color: theme.col_layer0_border,
            });
        }
        if let Some(m) = morph {
            for (fr, fq) in m.fillets.into_iter().flatten() {
                nodes.push(DrawNode::ConcaveFillet {
                    rect: fr,
                    quadrant: fq,
                    color: theme.col_ui_popup_background,
                    glass: cfg.glass.enable,
                });
            }
        }

        Some(PopupSurfaceFrame {
            namespace: if is_morph {
                "hyprlithic-popup-morph".to_string()
            } else {
                "hyprlithic-popup".to_string()
            },
            anchor_rect: self.anchor_rect,
            card_rect,
            radii,
            border_width,
            scale_x: sx,
            scale_y: sy,
            body_opacity: self.body_opacity.current,
            content_opacity: self.content_opacity.current,
            content_shift_x: shift_x,
            content_shift_y: shift_y,
            morph,
            fg_color,
            fg_variant_color,
            nodes,
        })
    }
}

/// Lightweight inline `BouncyPopup` state (`closedScale: 0.6`, 200/120 ms opacity, 500/220 ms scale).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BouncyPopupState {
    pub open: bool,
    pub scale: AnimatedScalar,
    pub opacity: AnimatedScalar,
}

impl Default for BouncyPopupState {
    fn default() -> Self {
        Self {
            open: false,
            scale: AnimatedScalar::new_settled(0.6),
            opacity: AnimatedScalar::new_settled(0.0),
        }
    }
}

impl BouncyPopupState {
    pub fn set_open(&mut self, open: bool, now_ms: u64) {
        self.open = open;
        if open {
            self.opacity
                .set_target(1.0, now_ms, 200, EasingCurve::ExpressiveEffects);
            self.scale
                .set_target(1.0, now_ms, 500, EasingCurve::ExpressiveFastSpatial);
        } else {
            self.opacity
                .set_target(0.0, now_ms, 120, EasingCurve::Linear);
            self.scale
                .set_target(0.6, now_ms, 220, EasingCurve::EmphasizedAccel);
        }
    }

    pub fn tick(&mut self, now_ms: u64) -> bool {
        self.scale.tick(now_ms);
        self.opacity.tick(now_ms);
        !self.scale.settled || !self.opacity.settled
    }
}

/// `PopupToolTip` / `StyledToolTip` visibility state.
/// Fixes the Quickshell trap where `parent.hovered === undefined` caused tooltips attached to
/// `MouseArea` (`containsMouse`) to display permanently without `extraVisibleCondition`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PopupToolTipState {
    pub text: String,
    pub hovered: bool,
    pub extra_visible_condition: bool,
}

impl PopupToolTipState {
    pub fn is_visible(&self) -> bool {
        !self.text.is_empty() && self.hovered && self.extra_visible_condition
    }

    pub fn emit(&self, anchor: Rect, theme: &BarTheme, nodes: &mut Vec<DrawNode>) {
        if !self.is_visible() {
            return;
        }
        let w = (self.text.chars().count() as f32 * 6.8 + 20.0).max(48.0);
        let h = 24.0;
        let rect = Rect::new(anchor.center_x() - w * 0.5, anchor.bottom() + 4.0, w, h);
        nodes.push(DrawNode::RoundedRect {
            rect,
            radii: Corners::all(theme.rounding.verysmall),
            fill: theme.col_tooltip,
            border_width: 0.0,
            border_color: Rgba::TRANSPARENT,
        });
        nodes.push(DrawNode::Text {
            rect: rect.inset(10.0, 2.0, 10.0, 2.0),
            text: self.text.clone(),
            style: TextStyle::body(&theme.font_main, theme.fonts.smaller, theme.col_on_tooltip)
                .align(TextAlign::Center),
        });
    }
}

/// Emits `StyledPopupValueRow.qml`: `MaterialSymbol` (`large`) + label + right-aligned value.
pub fn emit_popup_value_row(
    rect: Rect,
    icon: &str,
    label: &str,
    value: &str,
    theme: &BarTheme,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
) {
    nodes.push(DrawNode::Icon {
        rect: Rect::new(rect.x, rect.y + (rect.h - 18.0) * 0.5, 18.0, 18.0),
        spec: IconSpec::new(icon, theme.fonts.large, 0.0, fg),
    });
    let label_x = rect.x + 22.0;
    let val_w = if value.is_empty() {
        0.0
    } else {
        (rect.w * 0.48).min((value.chars().count() as f32 * 7.2) + 8.0)
    };
    let label_w = (rect.right() - label_x - val_w - if val_w > 0.0 { 6.0 } else { 0.0 }).max(0.0);
    nodes.push(DrawNode::Text {
        rect: Rect::new(label_x, rect.y, label_w, rect.h),
        text: label.to_string(),
        style: TextStyle::body(&theme.font_main, theme.fonts.smaller, fg).elide(),
    });
    if !value.is_empty() {
        nodes.push(DrawNode::Text {
            rect: Rect::new(rect.right() - val_w, rect.y, val_w, rect.h),
            text: value.to_string(),
            style: TextStyle::body(&theme.font_main, theme.fonts.smaller, theme.m3.on_surface_variant)
                .align(TextAlign::Right)
                .elide(),
        });
    }
}
