//! Bridges `bar::DrawNode` trees and all 8 `wave1-bg-sys` surface controllers into
//! `hyprlithic_ui::Scene` -> `RenderBatchOwned` -> ABI v1 `CSceneBatch`.

#![allow(dead_code)]

use crate::background::collage::{CollageEngine, CollageInsets};
use crate::background::transitions::TransitionShader;
use crate::background::widgets::visualizer::VisualizerMode;
use crate::background::BackgroundState;
use crate::bar::config_theme::BarTheme;
use crate::bar::types::{
    CornerFilletQuadrant, DrawNode, Edge as BarEdge, GlassTier as BarGlassTier,
    MaterialShapeKind, Rgba as BarRgba, TextAlign as BarTextAlign,
};
use crate::bar::BarFrame;
use crate::frame::{FrameSide, FrameStripDescriptor};
use crate::lock::{LockState, PASSWORD_SHAPES};
use crate::notifications::{
    NotificationPopupState, ACTION_BUTTON_HEIGHT_PX, ACTION_BUTTON_RADIUS_PX, APP_ICON_SIZE_PX,
    CARD_RADIUS_PX, GROUP_SPACING_PX, POPUP_MARGIN_PX, POPUP_WIDTH_PX, Urgency,
};
use crate::osd::{
    OsdState, OSD_ICON_PILL_PX, OSD_OUTER_WIDTH, OSD_ROW_PADDING_PX, OSD_ROW_SPACING_PX,
    OSD_VALUE_PILL_PX,
};
use crate::polkit::{PolkitState, DIALOG_WIDTH_PX};
use crate::screen_corners::CornerWindowDescriptor;
use crate::session::{SessionState, BUTTON_ICON_SIZE_PX};
use hyprlithic_ui::{
    CShaderParams, Color, ConcaveFillets, CornerRadii, Edge as UiEdge, GlassParams as UiGlassParams,
    GlassTier as UiGlassTier, ImageFit, M3ShapeId, MAX_VIS_BANDS, NodeId, Point, Primitive, Rect,
    RenderBatchOwned, SCENE_FLAG_SOLID_BG, SceneBuilder, ShaderId, TextAlign as UiTextAlign,
    Transform2D, VerticalAlign, ZLayer, scene_to_render_batch,
};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

/// Maps texture path/key strings to live GL texture handles registered with `Context`/`Renderer`.
pub type TextureLookup<'a> = &'a HashMap<String, u32>;

/// Converts `bar::Rgba` to ABI v1 `Color`.
#[inline]
pub fn to_color(c: BarRgba) -> Color {
    Color::rgba(c.r, c.g, c.b, c.a)
}

#[inline]
pub fn to_color_arr(c: [f32; 4]) -> Color {
    Color::rgba(c[0], c[1], c[2], c[3])
}

#[inline]
pub fn to_ui_edge(e: BarEdge) -> UiEdge {
    match e {
        BarEdge::Top => UiEdge::Top,
        BarEdge::Bottom => UiEdge::Bottom,
        BarEdge::Left => UiEdge::Left,
        BarEdge::Right => UiEdge::Right,
    }
}

#[inline]
pub fn to_ui_glass_tier(t: BarGlassTier, preview_tier_override: Option<UiGlassTier>) -> UiGlassTier {
    if let Some(ov) = preview_tier_override {
        return ov;
    }
    match t {
        BarGlassTier::Tier1ExtBackgroundEffect => UiGlassTier::ExtBackgroundEffect,
        BarGlassTier::Tier2LiquidLensScreencopy => UiGlassTier::LiquidLensFallback,
        BarGlassTier::Tier3Solid => UiGlassTier::Solid,
    }
}

pub fn to_m3_shape_id(s: MaterialShapeKind) -> M3ShapeId {
    match s {
        MaterialShapeKind::Circle => M3ShapeId::Circle,
        MaterialShapeKind::Square => M3ShapeId::Square,
        MaterialShapeKind::Slanted => M3ShapeId::Slanted,
        MaterialShapeKind::Arch => M3ShapeId::Arch,
        MaterialShapeKind::Fan => M3ShapeId::Fan,
        MaterialShapeKind::Arrow => M3ShapeId::Arrow,
        MaterialShapeKind::SemiCircle => M3ShapeId::SemiCircle,
        MaterialShapeKind::Oval => M3ShapeId::Oval,
        MaterialShapeKind::Pill => M3ShapeId::Pill,
        MaterialShapeKind::Triangle => M3ShapeId::Triangle,
        MaterialShapeKind::Diamond => M3ShapeId::Diamond,
        MaterialShapeKind::ClamShell => M3ShapeId::ClamShell,
        MaterialShapeKind::Pentagon => M3ShapeId::Pentagon,
        MaterialShapeKind::Gem => M3ShapeId::Gem,
        MaterialShapeKind::Sunny => M3ShapeId::Sunny,
        MaterialShapeKind::VerySunny => M3ShapeId::VerySunny,
        MaterialShapeKind::Cookie4Sided => M3ShapeId::Cookie4Sided,
        MaterialShapeKind::Cookie6Sided => M3ShapeId::Cookie6Sided,
        MaterialShapeKind::Cookie7Sided => M3ShapeId::Cookie7Sided,
        MaterialShapeKind::Cookie9Sided => M3ShapeId::Cookie9Sided,
        MaterialShapeKind::Cookie12Sided => M3ShapeId::Cookie12Sided,
        MaterialShapeKind::Ghostish => M3ShapeId::Ghostish,
        MaterialShapeKind::Clover4Leaf => M3ShapeId::Clover4Leaf,
        MaterialShapeKind::Clover8Leaf => M3ShapeId::Clover8Leaf,
        MaterialShapeKind::Burst => M3ShapeId::Burst,
        MaterialShapeKind::SoftBurst => M3ShapeId::SoftBurst,
        MaterialShapeKind::Boom => M3ShapeId::Boom,
        MaterialShapeKind::SoftBoom => M3ShapeId::SoftBoom,
        MaterialShapeKind::Flower => M3ShapeId::Flower,
        MaterialShapeKind::Puffy => M3ShapeId::Puffy,
        MaterialShapeKind::PuffyDiamond => M3ShapeId::PuffyDiamond,
        MaterialShapeKind::PixelCircle => M3ShapeId::PixelCircle,
        MaterialShapeKind::PixelTriangle => M3ShapeId::PixelTriangle,
        MaterialShapeKind::Bun => M3ShapeId::Bun,
        MaterialShapeKind::Heart => M3ShapeId::Heart,
    }
}

pub fn m3_shape_from_name(name: &str) -> M3ShapeId {
    match name {
        "Square" => M3ShapeId::Square,
        "Slanted" => M3ShapeId::Slanted,
        "Arch" => M3ShapeId::Arch,
        "Fan" => M3ShapeId::Fan,
        "Arrow" => M3ShapeId::Arrow,
        "SemiCircle" => M3ShapeId::SemiCircle,
        "Oval" => M3ShapeId::Oval,
        "Pill" => M3ShapeId::Pill,
        "Triangle" => M3ShapeId::Triangle,
        "Diamond" => M3ShapeId::Diamond,
        "ClamShell" => M3ShapeId::ClamShell,
        "Pentagon" => M3ShapeId::Pentagon,
        "Gem" => M3ShapeId::Gem,
        "Sunny" => M3ShapeId::Sunny,
        "VerySunny" => M3ShapeId::VerySunny,
        "Cookie4Sided" => M3ShapeId::Cookie4Sided,
        "Cookie6Sided" => M3ShapeId::Cookie6Sided,
        "Cookie7Sided" => M3ShapeId::Cookie7Sided,
        "Cookie9Sided" => M3ShapeId::Cookie9Sided,
        "Cookie12Sided" => M3ShapeId::Cookie12Sided,
        "Ghostish" => M3ShapeId::Ghostish,
        "Clover4Leaf" => M3ShapeId::Clover4Leaf,
        "Clover8Leaf" => M3ShapeId::Clover8Leaf,
        "Burst" => M3ShapeId::Burst,
        "SoftBurst" => M3ShapeId::SoftBurst,
        "Boom" => M3ShapeId::Boom,
        "SoftBoom" => M3ShapeId::SoftBoom,
        "Flower" => M3ShapeId::Flower,
        "Puffy" => M3ShapeId::Puffy,
        "PuffyDiamond" => M3ShapeId::PuffyDiamond,
        "PixelCircle" => M3ShapeId::PixelCircle,
        "PixelTriangle" => M3ShapeId::PixelTriangle,
        "Bun" => M3ShapeId::Bun,
        "Heart" => M3ShapeId::Heart,
        _ => M3ShapeId::Circle,
    }
}

/// Converts a slice of `bar::DrawNode` primitives into a `SceneBuilder`.
/// Tracks nested clip rects, opacity multipliers, and records pending `letter_spacing` patches.
struct DrawNodeEmitter<'a> {
    sb: SceneBuilder,
    next_id: u64,
    textures: TextureLookup<'a>,
    tier_override: Option<UiGlassTier>,
    glass_namespace: &'static str,
    letter_spacings: Vec<(usize, f32)>,
    text_node_count: usize,
    offset_x: f32,
    offset_y: f32,
    icon_font: String,
    main_font: String,
}

impl<'a> DrawNodeEmitter<'a> {
    fn new(
        width: f32,
        height: f32,
        textures: TextureLookup<'a>,
        tier_override: Option<UiGlassTier>,
        glass_namespace: &'static str,
        theme: &BarTheme,
    ) -> Self {
        Self {
            sb: SceneBuilder::new(Rect::new(0.0, 0.0, width, height)),
            next_id: 1,
            textures,
            tier_override,
            glass_namespace,
            letter_spacings: Vec::new(),
            text_node_count: 0,
            offset_x: 0.0,
            offset_y: 0.0,
            icon_font: theme.font_icon_material.clone(),
            main_font: theme.font_main.clone(),
        }
    }

    fn alloc_id(&mut self) -> NodeId {
        let id = NodeId(self.next_id);
        self.next_id += 1;
        id
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::new(x + self.offset_x, y + self.offset_y, w, h)
    }

    fn emit_nodes(&mut self, nodes: &[DrawNode], z: ZLayer) {
        let mut clip_depth = 0usize;
        let mut op_depth = 0usize;
        for node in nodes {
            match node {
                DrawNode::PushClip { rect, radii } => {
                    self.sb.push_clip(
                        self.rect(rect.x, rect.y, rect.w, rect.h),
                        CornerRadii::new(radii.tl, radii.tr, radii.br, radii.bl),
                    );
                    clip_depth += 1;
                }
                DrawNode::PopClip => {
                    if clip_depth > 0 {
                        self.sb.pop_clip();
                        clip_depth -= 1;
                    }
                }
                DrawNode::PushOpacity { opacity } => {
                    self.sb.push_opacity(*opacity);
                    op_depth += 1;
                }
                DrawNode::PopOpacity => {
                    if op_depth > 0 {
                        self.sb.pop_opacity();
                        op_depth -= 1;
                    }
                }
                DrawNode::GlassRect { rect, params } => {
                    let r = self.rect(rect.x, rect.y, rect.w, rect.h);
                    let ui_tier = to_ui_glass_tier(params.tier, self.tier_override);
                    let ui_edge = to_ui_edge(params.fillets.edge);
                    let ui_params = UiGlassParams {
                        radii: params.radii.to_array(),
                        wash: params.wash.to_array(),
                        opacity: params.opacity,
                        width: r.w,
                        height: r.h,
                        rim_width: params.rim_width,
                        pull: params.pull,
                        split: params.split,
                        haze: params.haze,
                        vividness: params.vividness,
                        sheen: params.sheen,
                        flares: [params.fillets.flare_left, params.fillets.flare_right],
                        hangs: [params.fillets.hang_left, params.fillets.hang_right],
                        edge: ui_edge.as_shader_float(),
                    };
                    let id = self.alloc_id();
                    self.sb.set_layer(z);
                    self.sb.push_glass(
                        Some(id),
                        r,
                        ui_params,
                        ui_tier,
                        false,
                        true,
                        self.glass_namespace,
                    );
                }
                DrawNode::RoundedRect {
                    rect,
                    radii,
                    fill,
                    border_width,
                    border_color,
                } => {
                    let id = self.alloc_id();
                    self.sb.set_layer(z);
                    self.sb.push_node(Some(id),
                        self.rect(rect.x, rect.y, rect.w, rect.h),
                        Primitive::SolidRect {
                            radii: CornerRadii::new(radii.tl, radii.tr, radii.br, radii.bl),
                            color: to_color(*fill),
                            border_width: *border_width,
                            border_color: to_color(*border_color),
                            fillets: ConcaveFillets::default(),
                        },
                        None,
                    );
                }
                DrawNode::ShadowRect {
                    rect,
                    radii,
                    blur,
                    offset_y,
                    spread,
                    color,
                } => {
                    let id = self.alloc_id();
                    self.sb.set_layer(z);
                    self.sb.push_node(Some(id),
                        self.rect(rect.x, rect.y, rect.w, rect.h),
                        Primitive::Shadow {
                            radii: CornerRadii::new(radii.tl, radii.tr, radii.br, radii.bl),
                            blur: *blur,
                            spread: *spread,
                            offset: Point::new(0.0, *offset_y),
                            color: to_color(*color),
                        },
                        None,
                    );
                }
                DrawNode::ConcaveFillet {
                    rect,
                    quadrant,
                    color,
                    ..
                } => {
                    let (flip_h, flip_v) = match quadrant {
                        CornerFilletQuadrant::TopLeft => (false, false),
                        CornerFilletQuadrant::TopRight => (true, false),
                        CornerFilletQuadrant::BottomLeft => (false, true),
                        CornerFilletQuadrant::BottomRight => (true, true),
                    };
                    let id = self.alloc_id();
                    self.sb.set_layer(z);
                    self.sb.push_node(Some(id),
                        self.rect(rect.x, rect.y, rect.w, rect.h),
                        Primitive::PathFillet {
                            radius: rect.w.min(rect.h).max(1.0),
                            flip_h,
                            flip_v,
                            color: to_color(*color),
                        },
                        None,
                    );
                }
                DrawNode::MaterialShape {
                    rect,
                    shape,
                    fill,
                    border_width,
                    border_color,
                } => {
                    let id = self.alloc_id();
                    self.sb.set_layer(z);
                    self.sb.push_node(Some(id),
                        self.rect(rect.x, rect.y, rect.w, rect.h),
                        Primitive::M3Shape {
                            shape: to_m3_shape_id(*shape),
                            prev_shape: None,
                            morph_progress: 0.0,
                            fill: to_color(*fill),
                            border_width: *border_width,
                            border_color: to_color(*border_color),
                        },
                        None,
                    );
                }
                DrawNode::Text { rect, text, style } => {
                    if text.is_empty() {
                        continue;
                    }
                    let width_axis = style
                        .variable_axes
                        .iter()
                        .find(|(k, _)| *k == "wdth")
                        .map(|(_, v)| *v)
                        .unwrap_or(100.0);
                    let align = match style.align {
                        BarTextAlign::Left => UiTextAlign::Start,
                        BarTextAlign::Center => UiTextAlign::Center,
                        BarTextAlign::Right => UiTextAlign::End,
                    };
                    let family = if style.family.is_empty() {
                        self.main_font.clone()
                    } else {
                        style.family.clone()
                    };
                    let id = self.alloc_id();
                    if style.letter_spacing.abs() > 0.01 {
                        self.letter_spacings.push((self.text_node_count, style.letter_spacing));
                    }
                    self.text_node_count += 1;
                    self.sb.set_layer(z);
                    self.sb.push_node(Some(id),
                        self.rect(rect.x, rect.y, rect.w, rect.h),
                        Primitive::Text {
                            text: text.clone(),
                            font_family: family,
                            font_size: style.size_px.max(6.0),
                            weight: style.weight.max(100),
                            width_axis,
                            fill_axis: None,
                            opsz_axis: None,
                            color: to_color(style.color),
                            align,
                            valign: VerticalAlign::Center,
                            max_lines: style.max_lines.max(1) as u32,
                            ellipsis: style.elide_right,
                            tabular_nums: style.tabular_nums,
                        },
                        None,
                    );
                }
                DrawNode::Icon { rect, spec } => {
                    if spec.glyph.is_empty() {
                        continue;
                    }
                    let r = self.rect(rect.x, rect.y, rect.w, rect.h);
                    let rotated = spec.rotation_deg.abs() > 0.05;
                    if rotated {
                        let rad = spec.rotation_deg.to_radians();
                        let cx = r.x + r.w * 0.5;
                        let cy = r.y + r.h * 0.5;
                        let tf = Transform2D::translate(cx, cy)
                            .then(Transform2D::rotate_rad(rad))
                            .then(Transform2D::translate(-cx, -cy));
                        self.sb.push_transform(tf);
                    }
                    let id = self.alloc_id();
                    self.text_node_count += 1;
                    self.sb.set_layer(z);
                    self.sb.push_node(Some(id),
                        r,
                        Primitive::Text {
                            text: spec.glyph.clone(),
                            font_family: self.icon_font.clone(),
                            font_size: spec.size_px.max(8.0),
                            weight: 400,
                            width_axis: 100.0,
                            fill_axis: Some(spec.fill),
                            opsz_axis: Some(spec.size_px.clamp(20.0, 48.0)),
                            color: to_color(spec.color),
                            align: UiTextAlign::Center,
                            valign: VerticalAlign::Center,
                            max_lines: 1,
                            ellipsis: false,
                            tabular_nums: false,
                        },
                        None,
                    );
                    if rotated {
                        self.sb.pop_transform();
                    }
                }
                DrawNode::Image {
                    rect,
                    source,
                    radii,
                    monochrome: _,
                    tint,
                } => {
                    let tex_id = crate::bar::parse_texture_id_source(source).or_else(|| self.textures.get(source).copied()).unwrap_or(0);
                    let r = self.rect(rect.x, rect.y, rect.w, rect.h);
                    let id = self.alloc_id();
                    if tex_id != 0 {
                        self.sb.set_layer(z);
                    self.sb.push_node(Some(id),
                            r,
                            Primitive::Image {
                                texture_id: tex_id as u64,
                                tint: tint.map(to_color),
                                radii: CornerRadii::new(radii.tl, radii.tr, radii.br, radii.bl),
                                fit: ImageFit::Cover,
                            },
                            None,
                        );
                    } else {
                        // Graceful subtle placeholder disc when image texture isn't cached yet.
                        let fill = tint.map(to_color).unwrap_or(Color::rgba(1.0, 1.0, 1.0, 0.14));
                        self.sb.set_layer(z);
                    self.sb.push_node(Some(id),
                            r,
                            Primitive::SolidRect {
                                radii: CornerRadii::new(radii.tl, radii.tr, radii.br, radii.bl),
                                color: fill,
                                border_width: 0.0,
                                border_color: Color::TRANSPARENT,
                                fillets: ConcaveFillets::default(),
                            },
                            None,
                        );
                    }
                }
                DrawNode::ProgressBar {
                    rect,
                    value,
                    fill,
                    track,
                    radius,
                } => {
                    let r = self.rect(rect.x, rect.y, rect.w, rect.h);
                    let id_t = self.alloc_id();
                    self.sb.set_layer(z);
                    self.sb.push_node(Some(id_t),
                        r,
                        Primitive::SolidRect {
                            radii: CornerRadii::uniform(*radius),
                            color: to_color(*track),
                            border_width: 0.0,
                            border_color: Color::TRANSPARENT,
                            fillets: ConcaveFillets::default(),
                        },
                        None,
                    );
                    let fw = (r.w * value.clamp(0.0, 1.0)).max(0.0);
                    if fw > 0.5 {
                        let id_f = self.alloc_id();
                        self.sb.set_layer(z);
                    self.sb.push_node(Some(id_f),
                            Rect::new(r.x, r.y, fw, r.h),
                            Primitive::SolidRect {
                                radii: CornerRadii::uniform(*radius),
                                color: to_color(*fill),
                                border_width: 0.0,
                                border_color: Color::TRANSPARENT,
                                fillets: ConcaveFillets::default(),
                            },
                            None,
                        );
                    }
                }
                DrawNode::ProgressRing {
                    center,
                    diameter,
                    line_width,
                    value,
                    fill,
                    track,
                    filled_sector,
                } => {
                    let r = self.rect(
                        center.x - diameter * 0.5,
                        center.y - diameter * 0.5,
                        *diameter,
                        *diameter,
                    );
                    let lw = line_width.max(1.0);
                    // Track ring first (since scene_rect.frag uMode==3 draws one arc per cmd).
                    if track.a > 0.001 {
                        let id_t = self.alloc_id();
                        self.sb.set_layer(z);
                    self.sb.push_node(Some(id_t),
                            r,
                            Primitive::ProgressRing {
                                progress: 1.0,
                                track_width: lw,
                                track_color: to_color(*track),
                                fill_color: to_color(*track),
                                start_angle_rad: 0.0,
                                rounded_caps: false,
                                filled_mode: *filled_sector,
                            },
                            None,
                        );
                    }
                    let v = value.clamp(0.0, 1.0);
                    if v > 0.002 && fill.a > 0.001 {
                        let id_f = self.alloc_id();
                        self.sb.set_layer(z);
                    self.sb.push_node(Some(id_f),
                            r,
                            Primitive::ProgressRing {
                                progress: v,
                                track_width: lw,
                                track_color: Color::TRANSPARENT,
                                fill_color: to_color(*fill),
                                start_angle_rad: -PI * 0.5,
                                rounded_caps: true,
                                filled_mode: *filled_sector,
                            },
                            None,
                        );
                    }
                }
                DrawNode::Waveform {
                    rect,
                    points,
                    color,
                    ..
                } => {
                    if points.is_empty() {
                        continue;
                    }
                    let r = self.rect(rect.x, rect.y, rect.w, rect.h);
                    let count = points.len().min(32);
                    let step = r.w / count.max(1) as f32;
                    let bw = (step * 0.62).clamp(1.5, 4.0);
                    for i in 0..count {
                        let v = points[i].clamp(0.08, 1.0);
                        let bh = (r.h * v).max(2.0);
                        let x = r.x + i as f32 * step + (step - bw) * 0.5;
                        let y = r.y + (r.h - bh) * 0.5;
                        let id = self.alloc_id();
                        self.sb.set_layer(z);
                    self.sb.push_node(Some(id),
                            Rect::new(x, y, bw, bh),
                            Primitive::SolidRect {
                                radii: CornerRadii::uniform(bw * 0.5),
                                color: to_color(*color),
                                border_width: 0.0,
                                border_color: Color::TRANSPARENT,
                                fillets: ConcaveFillets::default(),
                            },
                            None,
                        );
                    }
                }
                DrawNode::VisualizerBars {
                    rect,
                    levels,
                    dot_size,
                    dot_spacing,
                    color,
                    opacity,
                    mirrored,
                } => {
                    let r = self.rect(rect.x, rect.y, rect.w, rect.h);
                    let n = levels.len();
                    if n == 0 {
                        continue;
                    }
                    let step = (dot_size + dot_spacing).max(2.0);
                    let total_w = n as f32 * step - dot_spacing;
                    let start_x = r.x + (r.w - total_w) * 0.5;
                    let col = to_color(color.with_alpha(color.a * opacity));
                    for (i, &raw) in levels.iter().enumerate() {
                        let idx = if *mirrored { n - 1 - i } else { i };
                        let lvl = raw.clamp(0.0, 1.0);
                        let bh = (dot_size + lvl * (r.h - dot_size).max(0.0)).max(*dot_size);
                        let x = start_x + idx as f32 * step;
                        let y = r.y + (r.h - bh) * 0.5;
                        let id = self.alloc_id();
                        self.sb.set_layer(z);
                    self.sb.push_node(Some(id),
                            Rect::new(x, y, *dot_size, bh),
                            Primitive::SolidRect {
                                radii: CornerRadii::uniform(*dot_size * 0.5),
                                color: col,
                                border_width: 0.0,
                                border_color: Color::TRANSPARENT,
                                fillets: ConcaveFillets::default(),
                            },
                            None,
                        );
                    }
                }
            }
        }
        while op_depth > 0 {
            self.sb.pop_opacity();
            op_depth -= 1;
        }
        while clip_depth > 0 {
            self.sb.pop_clip();
            clip_depth -= 1;
        }
    }

    fn finish(self, scale: f32, animating: bool, input_regions: Option<Vec<Rect>>) -> RenderBatchOwned {
        let scene = self.sb.build();
        let mut batch = scene_to_render_batch(&scene, scale, animating, &[]);
        for (style_idx, ls) in self.letter_spacings {
            if let Some(st) = batch.text_styles.get_mut(style_idx) {
                st.letter_spacing = ls;
            }
        }
        if let Some(regions) = input_regions {
            batch.input_regions = regions
                .into_iter()
                .filter(|r| !r.is_empty())
                .map(|r| r.to_int_rect_outward())
                .collect();
            batch.input_region_full = false;
            if batch.input_regions.is_empty() {
                batch.flags |= hyprlithic_ui::SCENE_FLAG_EMPTY_INPUT_MASK;
            } else {
                batch.flags &= !hyprlithic_ui::SCENE_FLAG_EMPTY_INPUT_MASK;
            }
        }
        batch
    }
}


/// Filters out nested `GlassRect`s contained strictly inside one of Split Hug's 3 outer tab rects
/// so `ext-background-effect-v1` and `liquidLens` execute exactly once per tab (3 tight regions).
fn flatten_nested_bar_glass(nodes: &[DrawNode], tab_rects: &[crate::bar::types::Rect]) -> Vec<DrawNode> {
    if tab_rects.is_empty() {
        return nodes.to_vec();
    }
    let mut out = Vec::with_capacity(nodes.len());
    for n in nodes {
        if let DrawNode::GlassRect { rect, params } = n {
            let inside_tab = tab_rects.iter().any(|t| {
                let area_g = rect.w * rect.h;
                let area_t = t.w * t.h;
                area_g < area_t * 0.96
                    && rect.x >= t.x - 1.5
                    && rect.y >= t.y - 1.5
                    && rect.right() <= t.right() + 1.5
                    && rect.bottom() <= t.bottom() + 1.5
            });
            if inside_tab {
                out.push(DrawNode::RoundedRect {
                    rect: *rect,
                    radii: params.radii,
                    fill: crate::bar::types::Rgba::new(params.wash.r, params.wash.g, params.wash.b, 0.16),
                    border_width: 0.75,
                    border_color: crate::bar::types::Rgba::new(1.0, 1.0, 1.0, 0.10),
                });
                continue;
            }
        }
        out.push(n.clone());
    }
    out
}

/// Converts `BarFrame` bar nodes (optionally compositing popup/overlay nodes for full-frame previews).
pub fn bar_frame_to_batch(
    frame: &BarFrame,
    theme: &BarTheme,
    width: f32,
    height: f32,
    scale: f32,
    include_popup_and_overlay: bool,
    textures: TextureLookup<'_>,
    tier_override: Option<UiGlassTier>,
) -> RenderBatchOwned {
    let mut emitter = DrawNodeEmitter::new(
        width,
        height,
        textures,
        tier_override,
        "hyprlithic-bar",
        theme,
    );
    let bar_nodes = if frame.surface_spec.glass_tabs && !frame.surface_spec.blur_regions.is_empty() {
        flatten_nested_bar_glass(&frame.bar_nodes, &frame.surface_spec.blur_regions)
    } else {
        frame.bar_nodes.clone()
    };
    emitter.emit_nodes(&bar_nodes, ZLayer::Content);

    if include_popup_and_overlay {
        if let Some(pop) = &frame.popup_frame {
            emitter.emit_nodes(&pop.nodes, ZLayer::Popup);
        }
        emitter.emit_nodes(&frame.overlay_nodes, ZLayer::Overlay);
    }

    let input_regions = if include_popup_and_overlay {
        let mut ir: Vec<Rect> = frame
            .surface_spec
            .input_mask
            .iter()
            .map(|r| Rect::new(r.x, r.y, r.w, r.h))
            .collect();
        if let Some(pop) = &frame.popup_frame {
            ir.push(Rect::new(
                pop.card_rect.x,
                pop.card_rect.y,
                pop.card_rect.w,
                pop.card_rect.h,
            ));
        }
        Some(ir)
    } else {
        Some(
            frame
                .surface_spec
                .input_mask
                .iter()
                .map(|r| Rect::new(r.x, r.y, r.w, r.h))
                .collect(),
        )
    };
    let mut batch = emitter.finish(scale, frame.needs_animation_frame, input_regions);
    // Preserve exact multi-rect tight blur mask rects for Split Hug cornerStyle: 6!
    if !frame.surface_spec.blur_regions.is_empty() && !batch.glass_regions.is_empty() {
        let mut tight = Vec::new();
        for br in &frame.surface_spec.blur_regions {
            tight.push(Rect::new(br.x, br.y, br.w, br.h).to_int_rect_outward());
        }
        // Only apply multi-rect mask when the glass region count aligns or exceeds 0.
        if tight.len() == batch.glass_regions.len() {
            batch.glass_mask_rects = tight;
            for (i, gr) in batch.glass_regions.iter_mut().enumerate() {
                gr.mask_rect_offset = i as u32;
                gr.mask_rect_count = 1;
            }
        }
    }
    batch
}

/// Converts just an active `PopupSurfaceFrame` into a standalone popup surface batch.
pub fn popup_frame_to_batch(
    frame: &BarFrame,
    theme: &BarTheme,
    scale: f32,
    textures: TextureLookup<'_>,
    tier_override: Option<UiGlassTier>,
) -> Option<RenderBatchOwned> {
    let pop = frame.popup_frame.as_ref()?;
    let pad = 24.0;
    let min_x = pop.card_rect.x - pad;
    let min_y = pop.card_rect.y - pad;
    let w = pop.card_rect.w + pad * 2.0;
    let h = pop.card_rect.h + pad * 2.0;
    let mut emitter = DrawNodeEmitter::new(
        w,
        h,
        textures,
        tier_override,
        "hyprlithic-popup",
        theme,
    );
    emitter.offset_x = -min_x;
    emitter.offset_y = -min_y;
    emitter.emit_nodes(&pop.nodes, ZLayer::Popup);
    let local_card = Rect::new(pad, pad, pop.card_rect.w, pop.card_rect.h);
    Some(emitter.finish(scale, frame.needs_animation_frame, Some(vec![local_card])))
}

/// Builds a `ScreenFrame` strip batch (`quickshell:screenframe`).
pub fn screen_frame_strip_to_batch(desc: &FrameStripDescriptor, scale: f32) -> RenderBatchOwned {
    let w = desc.width.max(1) as f32;
    let h = desc.height.max(1) as f32;
    let mut sb = SceneBuilder::new(Rect::new(0.0, 0.0, w, h));
    if desc.visible {
        sb.set_layer(ZLayer::Content);
    sb.push_node(Some(NodeId(1)),
            Rect::new(0.0, 0.0, w, h),
            Primitive::SolidRect {
                radii: CornerRadii::ZERO,
                color: to_color_arr(desc.color_rgba),
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
                fillets: ConcaveFillets::default(),
            },
            None,
        );
    }
    let scene = sb.build();
    let mut batch = scene_to_render_batch(&scene, scale, false, &[]);
    if desc.needs_input {
        batch.input_regions = vec![Rect::new(0.0, 0.0, w, h).to_int_rect_outward()];
        batch.input_region_full = false;
        batch.flags &= !hyprlithic_ui::SCENE_FLAG_EMPTY_INPUT_MASK;
    }
    let _ = FrameSide::Top;
    batch
}

/// Builds a `ScreenCorners` concave mask window batch (`quickshell:screenCorners`).
pub fn screen_corner_to_batch(desc: &CornerWindowDescriptor, scale: f32) -> RenderBatchOwned {
    let w = desc.surface_width.max(1) as f32;
    let h = desc.surface_height.max(1) as f32;
    let mut sb = SceneBuilder::new(Rect::new(0.0, 0.0, w, h));
    if desc.visible && desc.show_fake_rounding {
        let r = desc.outer_radius_px.max(1) as f32;
        let flip_h = !desc.corner.is_left();
        let flip_v = !desc.corner.is_top();
        sb.set_layer(ZLayer::Overlay);
    sb.push_node(Some(NodeId(1)),
            Rect::new(
                desc.visual_offset.0 as f32,
                desc.visual_offset.1 as f32,
                r,
                r,
            ),
            Primitive::PathFillet {
                radius: r,
                flip_h,
                flip_v,
                color: to_color_arr(desc.mask_color_rgba),
            },
            None,
        );
    }
    if desc.debug_visualize {
        sb.set_layer(ZLayer::Debug);
    sb.push_node(Some(NodeId(2)),
            Rect::new(
                0.0,
                0.0,
                desc.input_region_width as f32,
                desc.input_region_height as f32,
            ),
            Primitive::SolidRect {
                radii: CornerRadii::ZERO,
                color: Color::rgba(1.0, 0.2, 0.2, 0.45),
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
                fillets: ConcaveFillets::default(),
            },
            None,
        );
    }
    let scene = sb.build();
    let mut batch = scene_to_render_batch(&scene, scale, false, &[]);
    if desc.input_enabled {
        batch.input_regions = vec![
            Rect::new(
                0.0,
                0.0,
                desc.input_region_width as f32,
                desc.input_region_height as f32,
            )
            .to_int_rect_outward(),
        ];
        batch.input_region_full = false;
        batch.flags &= !hyprlithic_ui::SCENE_FLAG_EMPTY_INPUT_MASK;
    }
    batch
}

fn push_text(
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
    tabular: bool,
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
            tabular_nums: tabular,
        },
        None,
    );
}

fn push_text_wrapped(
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
    max_lines: u32,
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
            max_lines: max_lines.max(1),
            ellipsis: true,
            tabular_nums: false,
        },
        None,
    );
}

fn push_icon(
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

fn glass_params_for(
    theme: &BarTheme,
    rect: Rect,
    radii: [f32; 4],
    tier: UiGlassTier,
    wash_alpha: f32,
) -> (UiGlassParams, UiGlassTier) {
    let base = theme.col_layer1_base;
    let params = UiGlassParams {
        radii,
        wash: [base.r, base.g, base.b, wash_alpha],
        opacity: 1.0,
        width: rect.w,
        height: rect.h,
        rim_width: 18.0,
        pull: 30.0,
        split: 0.08,
        haze: 2.2,
        vividness: 1.32,
        sheen: 0.72,
        flares: [0.0, 0.0],
        hangs: [0.0, 0.0],
        edge: 0.0,
    };
    (params, tier)
}

fn push_glass_card(
    sb: &mut SceneBuilder,
    id: u64,
    z: ZLayer,
    rect: Rect,
    radii: f32,
    theme: &BarTheme,
    tier: UiGlassTier,
    wash_alpha: f32,
    namespace: &str,
) {
    let (params, t) = glass_params_for(theme, rect, [radii; 4], tier, wash_alpha);
    let cr = CornerRadii::uniform(radii);
    sb.set_layer(z);
    sb.push_node(
        Some(NodeId(id + 90_000)),
        Rect::new(rect.x, rect.y + 4.0, rect.w, rect.h),
        Primitive::Shadow {
            radii: cr,
            blur: 18.0,
            spread: 0.0,
            offset: Point::new(0.0, 6.0),
            color: Color::rgba(0.0, 0.0, 0.0, 0.36),
        },
        None,
    );
    sb.set_layer(z);
    sb.push_glass(
        Some(NodeId(id)),
        rect,
        params,
        t,
        false,
        true,
        namespace,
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

/// Renders `NotificationPopupState` grouped notification stack (`hyprlithic-popup`).
pub fn notifications_to_batch(
    state: &NotificationPopupState,
    theme: &BarTheme,
    surface_w: f32,
    surface_h: f32,
    scale: f32,
    tier: UiGlassTier,
) -> RenderBatchOwned {
    let mut sb = SceneBuilder::new(Rect::new(0.0, 0.0, surface_w, surface_h));
    let mut id = 1u64;
    let groups = state.popup_groups();
    let card_w = (POPUP_WIDTH_PX as f32).min(surface_w - 2.0 * POPUP_MARGIN_PX as f32);
    let x = surface_w - card_w - POPUP_MARGIN_PX as f32;
    let mut y = if state.position.is_bottom() {
        surface_h - POPUP_MARGIN_PX as f32
    } else {
        POPUP_MARGIN_PX as f32 + 52.0
    };
    let mut input_regions = Vec::new();
    let fg = to_color(theme.col_on_layer1);
    let fg_var = to_color(theme.col_subtext);
    let main_font = &theme.font_main;
    let icon_font = &theme.font_icon_material;

    for grp in groups.iter().take(6) {
        let Some(head) = grp.items.first() else {
            continue;
        };
        let has_actions = !head.actions.is_empty();
        let h = if grp.expanded {
            142.0 + if has_actions { ACTION_BUTTON_HEIGHT_PX as f32 + 14.0 } else { 0.0 }
        } else {
            110.0 + if has_actions { ACTION_BUTTON_HEIGHT_PX as f32 + 14.0 } else { 0.0 }
        };
        let card_y = if state.position.is_bottom() { y - h } else { y };
        let card = Rect::new(x, card_y, card_w, h);
        if card_y < 0.0 {
            break;
        }
        input_regions.push(card);
        push_glass_card(&mut sb, id, ZLayer::Popup, card, CARD_RADIUS_PX, theme, tier, 0.56, "hyprlithic-popup");
        id += 1;

        let shape_name = grp.max_urgency.icon_shape(head.id);
        let badge_col = match grp.max_urgency {
            Urgency::Critical => to_color(theme.col_primary_container),
            Urgency::Low | Urgency::Normal => to_color(theme.col_secondary_container),
        };
        let badge_fg = match grp.max_urgency {
            Urgency::Critical => to_color(theme.col_on_primary_container),
            Urgency::Low | Urgency::Normal => to_color(theme.col_on_secondary_container),
        };
        let icon_rect = Rect::new(card.x + 14.0, card.y + 14.0, APP_ICON_SIZE_PX as f32, APP_ICON_SIZE_PX as f32);
        sb.set_layer(ZLayer::Popup);
    sb.push_node(Some(NodeId(id)),
            icon_rect,
            Primitive::M3Shape {
                shape: m3_shape_from_name(shape_name),
                prev_shape: None,
                morph_progress: 0.0,
                fill: badge_col,
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
            None,
        );
        id += 1;
        push_icon(
            &mut sb,
            id,
            ZLayer::Popup,
            icon_rect,
            grp.max_urgency.fallback_symbol(),
            icon_font,
            20.0,
            1.0,
            badge_fg,
        );
        id += 1;

        let tx = icon_rect.right() + 12.0;
        let tw = (card.right() - 16.0 - tx).max(60.0);
        let meta = if grp.items.len() > 1 {
            format!("{}  ·  +{} more", grp.app_name, grp.items.len() - 1)
        } else {
            grp.app_name.clone()
        };
        push_text(&mut sb, id, ZLayer::Popup, Rect::new(tx, card.y + 10.0, tw, 18.0), meta, main_font, 11.5, 500, fg_var, UiTextAlign::Start, true, false);
        id += 1;
        push_text(&mut sb, id, ZLayer::Popup, Rect::new(tx, card.y + 28.0, tw, 22.0), &head.summary, main_font, 14.0, 600, fg, UiTextAlign::Start, true, false);
        id += 1;
        push_text_wrapped(&mut sb, id, ZLayer::Popup, Rect::new(tx, card.y + 50.0, tw, 36.0), &head.body, main_font, 12.0, 450, fg_var, UiTextAlign::Start, 2);
        id += 1;

        if has_actions {
            let ay = card.bottom() - ACTION_BUTTON_HEIGHT_PX as f32 - 12.0;
            let n = head.actions.len().min(3);
            let gap = 8.0;
            let bw = (card_w - 28.0 - gap * (n.saturating_sub(1) as f32)) / n as f32;
            for (ai, act) in head.actions.iter().take(n).enumerate() {
                let br = Rect::new(card.x + 14.0 + ai as f32 * (bw + gap), ay, bw, ACTION_BUTTON_HEIGHT_PX as f32);
                sb.set_layer(ZLayer::Popup);
    sb.push_node(Some(NodeId(id)),
                    br,
                    Primitive::SolidRect {
                        radii: CornerRadii::uniform(ACTION_BUTTON_RADIUS_PX),
                        color: to_color(theme.col_primary_container.with_alpha(0.75)),
                        border_width: 0.0,
                        border_color: Color::TRANSPARENT,
                        fillets: ConcaveFillets::default(),
                    },
                    None,
                );
                id += 1;
                push_text(
                    &mut sb,
                    id,
                    ZLayer::Popup,
                    br,
                    &act.label,
                    main_font,
                    12.5,
                    550,
                    to_color(theme.col_on_primary_container),
                    UiTextAlign::Center,
                    true,
                    false,
                );
                id += 1;
            }
        }

        if let Some(p) = head.progress {
            let pr = Rect::new(tx, card.y + 92.0, tw, 4.0);
            sb.set_layer(ZLayer::Popup);
    sb.push_node(Some(NodeId(id)),
                pr,
                Primitive::SolidRect {
                    radii: CornerRadii::uniform(2.0),
                    color: Color::rgba(1.0, 1.0, 1.0, 0.16),
                    border_width: 0.0,
                    border_color: Color::TRANSPARENT,
                    fillets: ConcaveFillets::default(),
                },
                None,
            );
            id += 1;
            sb.set_layer(ZLayer::Popup);
    sb.push_node(Some(NodeId(id)),
                Rect::new(pr.x, pr.y, pr.w * p.clamp(0.0, 1.0), pr.h),
                Primitive::SolidRect {
                    radii: CornerRadii::uniform(2.0),
                    color: to_color(theme.col_primary),
                    border_width: 0.0,
                    border_color: Color::TRANSPARENT,
                    fillets: ConcaveFillets::default(),
                },
                None,
            );
            id += 1;
        }

        y = if state.position.is_bottom() {
            card_y - GROUP_SPACING_PX as f32 - 8.0
        } else {
            card_y + h + GROUP_SPACING_PX as f32 + 8.0
        };
    }

    let scene = sb.build();
    let mut batch = scene_to_render_batch(&scene, scale, false, &[]);
    for st in &mut batch.text_styles {
        if st.ellipsize != 0 && st.pixel_size <= 12.2 {
            st.wrap = 1;
        }
    }
    batch.input_regions = input_regions.into_iter().map(|r| r.to_int_rect_outward()).collect();
    batch.input_region_full = false;
    batch
}

/// Renders `OsdState` floating pill (`hyprlithic-osd`, 300px wide + optional protection banner).
pub fn osd_to_batch(
    state: &OsdState,
    theme: &BarTheme,
    surface_w: f32,
    surface_h: f32,
    scale: f32,
    tier: UiGlassTier,
) -> RenderBatchOwned {
    let mut sb = SceneBuilder::new(Rect::new(0.0, 0.0, surface_w, surface_h));
    let vm = state.view_model();
    let pill_w = (OSD_OUTER_WIDTH as f32).min(surface_w - 20.0);
    let pill_h = (OSD_ICON_PILL_PX + OSD_ROW_PADDING_PX * 2) as f32;
    let px = (surface_w - pill_w) * 0.5;
    let py = if vm.anchor_top {
        vm.edge_margin_px as f32 + 12.0
    } else {
        surface_h - pill_h - vm.edge_margin_px as f32 - 12.0
    };
    let pill = Rect::new(px, py, pill_w, pill_h);
    push_glass_card(&mut sb, 1, ZLayer::Overlay, pill, pill_h * 0.5, theme, tier, 0.55, "hyprlithic-osd");

    let icon_d = OSD_ICON_PILL_PX as f32;
    let icon_rect = Rect::new(px + OSD_ROW_PADDING_PX as f32, py + OSD_ROW_PADDING_PX as f32, icon_d, icon_d);
    sb.set_layer(ZLayer::Overlay);
    sb.push_node(Some(NodeId(2)),
        icon_rect,
        Primitive::SolidRect {
            radii: CornerRadii::uniform(icon_d * 0.5),
            color: to_color(theme.col_primary_container),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
            fillets: ConcaveFillets::default(),
        },
        None,
    );
    push_icon(
        &mut sb,
        3,
        ZLayer::Overlay,
        icon_rect,
        vm.icon,
        &theme.font_icon_material,
        22.0,
        1.0,
        to_color(theme.col_on_primary_container),
    );

    let val_w = OSD_VALUE_PILL_PX as f32;
    let bar_x = icon_rect.right() + OSD_ROW_SPACING_PX as f32;
    let bar_w = (pill.right() - OSD_ROW_PADDING_PX as f32 - val_w - OSD_ROW_SPACING_PX as f32 - bar_x).max(40.0);
    let track_rect = Rect::new(bar_x, py + pill_h * 0.5 - 6.0, bar_w, 12.0);
    sb.set_layer(ZLayer::Overlay);
    sb.push_node(Some(NodeId(4)),
        track_rect,
        Primitive::SolidRect {
            radii: CornerRadii::uniform(6.0),
            color: to_color(theme.col_surface_container_highest.with_alpha(0.7)),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
            fillets: ConcaveFillets::default(),
        },
        None,
    );
    let fill_w = (bar_w * vm.normalized()).max(10.0);
    sb.set_layer(ZLayer::Overlay);
    sb.push_node(Some(NodeId(5)),
        Rect::new(track_rect.x, track_rect.y, fill_w, track_rect.h),
        Primitive::SolidRect {
            radii: CornerRadii::uniform(6.0),
            color: to_color(theme.col_primary),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
            fillets: ConcaveFillets::default(),
        },
        None,
    );
    let val_rect = Rect::new(pill.right() - OSD_ROW_PADDING_PX as f32 - val_w, py + OSD_ROW_PADDING_PX as f32, val_w, icon_d);
    push_text(
        &mut sb,
        6,
        ZLayer::Overlay,
        val_rect,
        &vm.readout_text,
        &theme.font_numbers,
        14.0,
        600,
        to_color(theme.col_on_layer1),
        UiTextAlign::Center,
        false,
        true,
    );

    if vm.has_protection_banner() {
        let banner = Rect::new(px, py + pill_h + 10.0, pill_w, 34.0);
        sb.set_layer(ZLayer::Overlay);
    sb.push_node(Some(NodeId(7)),
            banner,
            Primitive::SolidRect {
                radii: CornerRadii::uniform(17.0),
                color: to_color(theme.col_error_container),
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
                fillets: ConcaveFillets::default(),
            },
            None,
        );
        push_text(
            &mut sb,
            8,
            ZLayer::Overlay,
            banner.inset(12.0, 0.0, 12.0, 0.0),
            &vm.protection_message,
            &theme.font_main,
            12.0,
            550,
            to_color(theme.col_on_error_container),
            UiTextAlign::Center,
            true,
            false,
        );
    }

    let scene = sb.build();
    let mut batch = scene_to_render_batch(&scene, scale, false, &[]);
    batch.input_regions = vec![pill.to_int_rect_outward()];
    batch.input_region_full = false;
    batch
}

/// Renders `SessionState` full-screen 4x2 glass action grid (`hyprlithic-session`).
pub fn session_to_batch(
    state: &SessionState,
    theme: &BarTheme,
    surface_w: f32,
    surface_h: f32,
    scale: f32,
    tier: UiGlassTier,
) -> RenderBatchOwned {
    let mut sb = SceneBuilder::new(Rect::new(0.0, 0.0, surface_w, surface_h));
    sb.set_layer(ZLayer::Background);
    sb.push_node(Some(NodeId(1)),
        Rect::new(0.0, 0.0, surface_w, surface_h),
        Primitive::SolidRect {
            radii: CornerRadii::ZERO,
            color: Color::rgba(0.04, 0.04, 0.07, 0.58),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
            fillets: ConcaveFillets::default(),
        },
        None,
    );

    let buttons = state.layout_buttons(surface_w, surface_h);
    let mut id = 10u64;
    for btn in &buttons {
        let r = Rect::new(btn.x, btn.y, btn.w, btn.h);
        if btn.focused {
            sb.set_layer(ZLayer::Content);
    sb.push_node(Some(NodeId(id)),
                r,
                Primitive::SolidRect {
                    radii: CornerRadii::uniform(btn.radius),
                    color: to_color(theme.col_primary),
                    border_width: 0.0,
                    border_color: Color::TRANSPARENT,
                    fillets: ConcaveFillets::default(),
                },
                None,
            );
            id += 1;
        } else {
            push_glass_card(&mut sb, id, ZLayer::Content, r, btn.radius, theme, tier, 0.45, "hyprlithic-session");
            id += 1;
        }
        let icon_col = if btn.focused {
            to_color(theme.col_on_primary)
        } else {
            to_color(theme.col_on_layer1)
        };
        push_icon(
            &mut sb,
            id,
            ZLayer::Content,
            Rect::new(r.x, r.y + 18.0, r.w, 52.0),
            btn.action.icon(),
            &theme.font_icon_material,
            BUTTON_ICON_SIZE_PX as f32,
            if btn.focused { 1.0 } else { 0.0 },
            icon_col,
        );
        id += 1;
        push_text(
            &mut sb,
            id,
            ZLayer::Content,
            Rect::new(r.x + 6.0, r.y + 76.0, r.w - 12.0, 28.0),
            btn.action.label(),
            &theme.font_main,
            11.5,
            550,
            icon_col,
            UiTextAlign::Center,
            true,
            false,
        );
        id += 1;
    }

    push_text(
        &mut sb,
        id,
        ZLayer::Content,
        Rect::new(0.0, buttons[0].y - 54.0, surface_w, 34.0),
        "Session",
        &theme.font_expressive,
        24.0,
        600,
        to_color(theme.col_on_layer1),
        UiTextAlign::Center,
        false,
        false,
    );
    id += 1;

    let mut wy = buttons.last().map(|b| b.y + b.h + 24.0).unwrap_or(surface_h * 0.72);
    for msg in state.warnings.messages() {
        let wr = Rect::new((surface_w - 340.0) * 0.5, wy, 340.0, 32.0);
        sb.set_layer(ZLayer::Content);
    sb.push_node(Some(NodeId(id)),
            wr,
            Primitive::SolidRect {
                radii: CornerRadii::uniform(16.0),
                color: to_color(theme.col_error_container),
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
                fillets: ConcaveFillets::default(),
            },
            None,
        );
        id += 1;
        push_text(
            &mut sb,
            id,
            ZLayer::Content,
            wr,
            msg,
            &theme.font_main,
            12.0,
            550,
            to_color(theme.col_on_error_container),
            UiTextAlign::Center,
            true,
            false,
        );
        id += 1;
        wy += 40.0;
    }

    let scene = sb.build();
    let mut batch = scene_to_render_batch(&scene, scale, false, &[]);
    batch.input_region_full = true;
    batch.flags &= !hyprlithic_ui::SCENE_FLAG_EMPTY_INPUT_MASK;
    batch
}

/// Renders `LockState` (`ext-session-lock-v1`, centered clock + 3 bottom glass islands).
pub fn lock_to_batch(
    state: &LockState,
    theme: &BarTheme,
    time_text: &str,
    surface_w: f32,
    surface_h: f32,
    scale: f32,
    tier: UiGlassTier,
    textures: TextureLookup<'_>,
) -> RenderBatchOwned {
    let mut sb = SceneBuilder::new(Rect::new(0.0, 0.0, surface_w, surface_h));
    // Soft translucent vignette over lock wallpaper/backdrop.
    sb.set_layer(ZLayer::Background);
    sb.push_node(Some(NodeId(1)),
        Rect::new(0.0, 0.0, surface_w, surface_h),
        Primitive::SolidRect {
            radii: CornerRadii::ZERO,
            color: Color::rgba(0.03, 0.04, 0.08, 0.42),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
            fillets: ConcaveFillets::default(),
        },
        None,
    );

    let fg = Color::rgba(1.0, 1.0, 1.0, 0.96);
    let fg_dim = Color::rgba(0.86, 0.88, 0.94, 0.82);
    push_text(
        &mut sb,
        2,
        ZLayer::Content,
        Rect::new(0.0, surface_h * 0.16, surface_w, 120.0),
        time_text,
        &theme.font_expressive,
        104.0,
        650,
        fg,
        UiTextAlign::Center,
        false,
        true,
    );
    push_text(
        &mut sb,
        3,
        ZLayer::Content,
        Rect::new(0.0, surface_h * 0.16 + 114.0, surface_w, 34.0),
        &state.date_text,
        &theme.font_main,
        20.0,
        500,
        fg_dim,
        UiTextAlign::Center,
        false,
        false,
    );

    // 3 bottom-center floating glass islands.
    let island_h = 68.0;
    let island_y = surface_h - island_h - 28.0;
    let main_w = 390.0f32.min(surface_w * 0.45);
    let side_w = 240.0f32.min(surface_w * 0.24);
    let gap = 14.0;
    let main_x = (surface_w - main_w) * 0.5;
    let left_rect = Rect::new(main_x - gap - side_w, island_y, side_w, island_h);
    let main_rect = Rect::new(main_x, island_y, main_w, island_h);
    let right_rect = Rect::new(main_rect.right() + gap, island_y, side_w, island_h);

    if state.cfg.show_toolbars {
        push_glass_card(&mut sb, 10, ZLayer::Overlay, left_rect, 34.0, theme, tier, 0.46, "hyprlithic-lock");
        let art = Rect::new(left_rect.x + 12.0, left_rect.y + 12.0, 44.0, 44.0);
        if let Some(&tex_id) = textures.get(&state.media.art_path)
            && tex_id != 0
        {
            sb.set_layer(ZLayer::Overlay);
    sb.push_node(Some(NodeId(11)),
                art,
                Primitive::Image {
                    texture_id: tex_id as u64,
                    tint: None,
                    radii: CornerRadii::uniform(12.0),
                    fit: ImageFit::Cover,
                },
                None,
            );
        } else {
            sb.set_layer(ZLayer::Overlay);
    sb.push_node(Some(NodeId(11)),
                art,
                Primitive::M3Shape {
                    shape: M3ShapeId::Cookie7Sided,
                    prev_shape: None,
                    morph_progress: 0.0,
                    fill: to_color(theme.col_primary_container),
                    border_width: 0.0,
                    border_color: Color::TRANSPARENT,
                },
                None,
            );
            push_icon(
                &mut sb,
                12,
                ZLayer::Overlay,
                art,
                "music_note",
                &theme.font_icon_material,
                22.0,
                1.0,
                to_color(theme.col_on_primary_container),
            );
        }
        push_text(
            &mut sb,
            13,
            ZLayer::Overlay,
            Rect::new(art.right() + 10.0, left_rect.y + 14.0, side_w - 76.0, 20.0),
            state.media.truncated_title(),
            &theme.font_main,
            13.0,
            600,
            fg,
            UiTextAlign::Start,
            true,
            false,
        );
        push_text(
            &mut sb,
            14,
            ZLayer::Overlay,
            Rect::new(art.right() + 10.0, left_rect.y + 34.0, side_w - 76.0, 18.0),
            state.media.truncated_artist(),
            &theme.font_main,
            11.5,
            450,
            fg_dim,
            UiTextAlign::Start,
            true,
            false,
        );
    }

    push_glass_card(&mut sb, 20, ZLayer::Overlay, main_rect, 34.0, theme, tier, 0.50, "hyprlithic-lock");
    let av = Rect::new(main_rect.x + 12.0, main_rect.y + 12.0, 44.0, 44.0);
    sb.set_layer(ZLayer::Overlay);
    sb.push_node(Some(NodeId(21)),
        av,
        Primitive::M3Shape {
            shape: M3ShapeId::Circle,
            prev_shape: None,
            morph_progress: 0.0,
            fill: to_color(theme.col_primary),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        },
        None,
    );
    push_icon(&mut sb, 22, ZLayer::Overlay, av, "person", &theme.font_icon_material, 22.0, 1.0, to_color(theme.col_on_primary));

    // Cycling MaterialShape password glyphs (never plaintext!).
    let pw_len = state.password_len().min(12);
    if pw_len == 0 {
        push_text(
            &mut sb,
            23,
            ZLayer::Overlay,
            Rect::new(av.right() + 14.0, main_rect.y + 14.0, main_w - 130.0, 40.0),
            format!("{}  ·  Enter password", state.username),
            &theme.font_main,
            14.0,
            500,
            fg_dim,
            UiTextAlign::Start,
            true,
            false,
        );
    } else {
        for i in 0..pw_len {
            let sname = PASSWORD_SHAPES[i % PASSWORD_SHAPES.len()];
            sb.set_layer(ZLayer::Overlay);
    sb.push_node(Some(NodeId(100 + i as u64)),
                Rect::new(av.right() + 14.0 + i as f32 * 22.0, main_rect.y + 25.0, 18.0, 18.0),
                Primitive::M3Shape {
                    shape: m3_shape_from_name(sname),
                    prev_shape: None,
                    morph_progress: 0.0,
                    fill: if i + 1 == pw_len {
                        to_color(theme.col_primary)
                    } else {
                        fg
                    },
                    border_width: 0.0,
                    border_color: Color::TRANSPARENT,
                },
                None,
            );
        }
    }
    let fp_rect = Rect::new(main_rect.right() - 52.0, main_rect.y + 16.0, 36.0, 36.0);
    push_icon(
        &mut sb,
        24,
        ZLayer::Overlay,
        fp_rect,
        "fingerprint",
        &theme.font_icon_material,
        24.0,
        1.0,
        to_color(theme.col_primary),
    );

    if state.cfg.show_toolbars {
        push_glass_card(&mut sb, 30, ZLayer::Overlay, right_rect, 34.0, theme, tier, 0.46, "hyprlithic-lock");
        let bat_label = state
            .battery_pct
            .map(|p| format!("{:.0}%", p * 100.0))
            .unwrap_or_else(|| "AC".into());
        push_icon(
            &mut sb,
            31,
            ZLayer::Overlay,
            Rect::new(right_rect.x + 14.0, right_rect.y + 20.0, 28.0, 28.0),
            if state.battery_charging { "battery_charging_full" } else { "battery_5_bar" },
            &theme.font_icon_material,
            20.0,
            1.0,
            fg,
        );
        push_text(
            &mut sb,
            32,
            ZLayer::Overlay,
            Rect::new(right_rect.x + 44.0, right_rect.y + 16.0, 56.0, 36.0),
            bat_label,
            &theme.font_numbers,
            13.5,
            600,
            fg,
            UiTextAlign::Start,
            false,
            true,
        );
        push_text(
            &mut sb,
            33,
            ZLayer::Overlay,
            Rect::new(right_rect.x + 110.0, right_rect.y + 16.0, 52.0, 36.0),
            &state.xkb_layout,
            &theme.font_main,
            13.0,
            600,
            fg_dim,
            UiTextAlign::Center,
            false,
            false,
        );
        push_icon(
            &mut sb,
            34,
            ZLayer::Overlay,
            Rect::new(right_rect.right() - 48.0, right_rect.y + 20.0, 28.0, 28.0),
            "power_settings_new",
            &theme.font_icon_material,
            20.0,
            0.0,
            to_color(theme.col_error),
        );
    }

    let scene = sb.build();
    let mut batch = scene_to_render_batch(&scene, scale, false, &[]);
    batch.input_region_full = true;
    batch.flags &= !hyprlithic_ui::SCENE_FLAG_EMPTY_INPUT_MASK;
    batch
}

/// Renders `PolkitState` centered 450px glass dialog (`hyprlithic-overlay`).
pub fn polkit_to_batch(
    state: &PolkitState,
    theme: &BarTheme,
    surface_w: f32,
    surface_h: f32,
    scale: f32,
    tier: UiGlassTier,
) -> RenderBatchOwned {
    let mut sb = SceneBuilder::new(Rect::new(0.0, 0.0, surface_w, surface_h));
    sb.set_layer(ZLayer::Background);
    sb.push_node(Some(NodeId(1)),
        Rect::new(0.0, 0.0, surface_w, surface_h),
        Primitive::SolidRect {
            radii: CornerRadii::ZERO,
            color: Color::rgba(0.03, 0.04, 0.07, 0.56),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
            fillets: ConcaveFillets::default(),
        },
        None,
    );

    let dw = (DIALOG_WIDTH_PX as f32).min(surface_w - 40.0);
    let dh = 248.0;
    let d = Rect::new((surface_w - dw) * 0.5, (surface_h - dh) * 0.5, dw, dh);
    push_glass_card(&mut sb, 2, ZLayer::Overlay, d, 28.0, theme, tier, 0.58, "hyprlithic-overlay");

    let fg = to_color(theme.col_on_layer1);
    let fg_var = to_color(theme.col_subtext);
    push_icon(
        &mut sb,
        3,
        ZLayer::Overlay,
        Rect::new(d.x + 24.0, d.y + 22.0, 30.0, 30.0),
        "security",
        &theme.font_icon_material,
        26.0,
        1.0,
        to_color(theme.col_primary),
    );
    push_text(
        &mut sb,
        4,
        ZLayer::Overlay,
        Rect::new(d.x + 62.0, d.y + 20.0, dw - 86.0, 32.0),
        "Authentication",
        &theme.font_expressive,
        19.0,
        600,
        fg,
        UiTextAlign::Start,
        false,
        false,
    );
    push_text_wrapped(
        &mut sb,
        5,
        ZLayer::Overlay,
        Rect::new(d.x + 24.0, d.y + 60.0, dw - 48.0, 44.0),
        state.display_message(),
        &theme.font_main,
        13.0,
        450,
        fg_var,
        UiTextAlign::Start,
        2,
    );
    push_text(
        &mut sb,
        6,
        ZLayer::Overlay,
        Rect::new(d.x + 24.0, d.y + 114.0, dw - 48.0, 18.0),
        state.display_prompt(),
        &theme.font_main,
        11.5,
        550,
        to_color(theme.col_primary),
        UiTextAlign::Start,
        false,
        false,
    );
    let input_rect = Rect::new(d.x + 24.0, d.y + 136.0, dw - 48.0, 42.0);
    sb.set_layer(ZLayer::Overlay);
    sb.push_node(Some(NodeId(7)),
        input_rect,
        Primitive::SolidRect {
            radii: CornerRadii::uniform(12.0),
            color: Color::rgba(0.0, 0.0, 0.0, 0.28),
            border_width: 1.5,
            border_color: if state.failed {
                to_color(theme.col_error)
            } else {
                to_color(theme.col_primary)
            },
            fillets: ConcaveFillets::default(),
        },
        None,
    );
    push_text(
        &mut sb,
        8,
        ZLayer::Overlay,
        input_rect.inset(14.0, 0.0, 14.0, 0.0),
        state.display_input(),
        &theme.font_main,
        16.0,
        500,
        fg,
        UiTextAlign::Start,
        true,
        false,
    );

    let cancel_rect = Rect::new(d.right() - 194.0, d.bottom() - 52.0, 80.0, 34.0);
    let ok_rect = Rect::new(d.right() - 104.0, d.bottom() - 52.0, 80.0, 34.0);
    sb.set_layer(ZLayer::Overlay);
    sb.push_node(Some(NodeId(9)),
        cancel_rect,
        Primitive::SolidRect {
            radii: CornerRadii::uniform(17.0),
            color: to_color(theme.col_surface_container_high),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
            fillets: ConcaveFillets::default(),
        },
        None,
    );
    push_text(&mut sb, 10, ZLayer::Overlay, cancel_rect, "Cancel", &theme.font_main, 13.0, 550, fg, UiTextAlign::Center, false, false);
    sb.set_layer(ZLayer::Overlay);
    sb.push_node(Some(NodeId(11)),
        ok_rect,
        Primitive::SolidRect {
            radii: CornerRadii::uniform(17.0),
            color: to_color(theme.col_primary),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
            fillets: ConcaveFillets::default(),
        },
        None,
    );
    push_text(
        &mut sb,
        12,
        ZLayer::Overlay,
        ok_rect,
        "OK",
        &theme.font_main,
        13.0,
        600,
        to_color(theme.col_on_primary),
        UiTextAlign::Center,
        false,
        false,
    );

    let scene = sb.build();
    let mut batch = scene_to_render_batch(&scene, scale, false, &[]);
    if let Some(st) = batch.text_styles.get_mut(2) {
        st.wrap = 1;
    }
    batch.input_region_full = true;
    batch.flags &= !hyprlithic_ui::SCENE_FLAG_EMPTY_INPUT_MASK;
    batch
}

/// Renders `BackgroundState` (wallpaper/collage/transition shader + visualizer shader + core desktop widgets).
pub fn background_to_batch(
    state: &BackgroundState,
    theme: &BarTheme,
    time_str: &str,
    date_str: &str,
    surface_w: f32,
    surface_h: f32,
    scale: f32,
    tier: UiGlassTier,
    textures: TextureLookup<'_>,
) -> RenderBatchOwned {
    let mut sb = SceneBuilder::new(Rect::new(0.0, 0.0, surface_w, surface_h));
    let mut shader_patches: Vec<(usize, CShaderParams)> = Vec::new();
    let mut shader_count = 0usize;

    // 1. Background wallpaper or collage tiles or active transition shader.
    let wp_tex = textures.get(&state.wallpaper_path).copied().unwrap_or(0);
    if state.collage.enabled {
        let tiles = state.collage.layout(surface_w, surface_h, CollageInsets { left: 0.0, right: 0.0, top: 44.0, bottom: 0.0 });
        for (idx, tile) in tiles.leaves.iter().enumerate() {
            let tr = Rect::new(tile.x, tile.y, tile.w, tile.h);
            let tid = textures.get(&tile.src).copied().unwrap_or(wp_tex);
            if tid != 0 {
                sb.set_layer(ZLayer::Background);
    sb.push_node(Some(NodeId(10 + idx as u64)),
                    tr,
                    Primitive::Image {
                        texture_id: tid as u64,
                        tint: None,
                        radii: CornerRadii::uniform(state.collage.radius),
                        fit: ImageFit::Cover,
                    },
                    None,
                );
            } else {
                sb.set_layer(ZLayer::Background);
    sb.push_node(Some(NodeId(10 + idx as u64)),
                    tr,
                    Primitive::SolidRect {
                        radii: CornerRadii::uniform(state.collage.radius),
                        color: to_color(theme.col_surface_container_low),
                        border_width: 1.0,
                        border_color: Color::rgba(1.0, 1.0, 1.0, 0.12),
                        fillets: ConcaveFillets::default(),
                    },
                    None,
                );
            }
        }
    } else if state.transition.active && wp_tex != 0 {
        let sh = TransitionShader::parse(&state.wallpaper_animation)
            .unwrap_or(TransitionShader::Magic);
        let shader_name = sh.name();
        let shader_id = sh.render_shader_id();
        let mut sp = CShaderParams {
            shader_id,
            tex0: wp_tex,
            tex1: wp_tex,
            opacity: 1.0,
            progress: state.transition.progress(),
            time: state.transition.time,
            aspect: [surface_w / surface_h.max(1.0), 1.0],
            origin: [0.5, 0.5],
            ..CShaderParams::default()
        };
        sp.color1 = to_color(theme.col_primary).rgba_array();
        shader_patches.push((shader_count, sp));
        shader_count += 1;
        sb.set_layer(ZLayer::Background);
    sb.push_node(Some(NodeId(1)),
            Rect::new(0.0, 0.0, surface_w, surface_h),
            Primitive::ShaderQuad {
                shader_name: shader_name.to_string(),
                uniforms: Vec::new(),
                texture_ids: vec![wp_tex as u64, wp_tex as u64],
                radii: CornerRadii::ZERO,
            },
            None,
        );
    } else if wp_tex != 0 {
        sb.set_layer(ZLayer::Background);
    sb.push_node(Some(NodeId(1)),
            Rect::new(0.0, 0.0, surface_w, surface_h),
            Primitive::Image {
                texture_id: wp_tex as u64,
                tint: None,
                radii: CornerRadii::ZERO,
                fit: ImageFit::Cover,
            },
            None,
        );
    } else {
        // Rich dark gradient backdrop when no wallpaper image is loaded.
        sb.set_layer(ZLayer::Background);
    sb.push_node(Some(NodeId(1)),
            Rect::new(0.0, 0.0, surface_w, surface_h),
            Primitive::GradientRect {
                radii: CornerRadii::ZERO,
                gradient: hyprlithic_ui::Gradient::Linear {
                    start: Point::new(0.0, 0.0),
                    end: Point::new(1.0, 1.0),
                    stops: vec![
                        hyprlithic_ui::GradientStop {
                            offset: 0.0,
                            color: Color::rgba(0.07, 0.08, 0.16, 1.0),
                        },
                        hyprlithic_ui::GradientStop {
                            offset: 0.55,
                            color: Color::rgba(0.11, 0.09, 0.22, 1.0),
                        },
                        hyprlithic_ui::GradientStop {
                            offset: 1.0,
                            color: Color::rgba(0.05, 0.14, 0.19, 1.0),
                        },
                    ],
                },
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
            None,
        );
    }

    // 2. Visualizer shader quad (aurora/dots/mirror/ring) along bottom band.
    let vis = &state.widgets.visualizer;
    let vis_mode = vis.mode;
    if let Some(sid) = vis_mode.render_shader_id() {
        let mut sp = CShaderParams {
            shader_id: sid,
            opacity: 0.85,
            time: vis.engine.time.max(1.2),
            bass: vis.engine.bass.max(0.25),
            fade: vis.engine.fade.max(0.85),
            band_count: vis.engine.band_count.max(32).min(MAX_VIS_BANDS) as f32,
            aspect: [surface_w / 260.0, 1.0],
            origin: [0.5, 0.5],
            color1: to_color(theme.col_primary).rgba_array(),
            color2: to_color(theme.col_secondary).rgba_array(),
            color3: to_color(theme.col_tertiary).rgba_array(),
            ..CShaderParams::default()
        };
        for i in 0..MAX_VIS_BANDS {
            sp.bands[i] = vis.engine.levels[i];
            sp.peaks[i] = vis.engine.peaks[i];
        }
        let sname = match vis_mode {
            VisualizerMode::Aurora => "aurora",
            VisualizerMode::Dots => "dots",
            VisualizerMode::Mirror => "mirror",
            VisualizerMode::Ring => "ring",
            VisualizerMode::Bars => "aurora",
        };
        let vh = if vis_mode.is_ring() { 380.0 } else { 220.0 };
        let vrect = if vis_mode.is_ring() {
            Rect::new((surface_w - 380.0) * 0.5, surface_h - 420.0, 380.0, 380.0)
        } else {
            Rect::new(0.0, surface_h - vh, surface_w, vh)
        };
        shader_patches.push((shader_count, sp));
        let _ = shader_count;
        sb.set_layer(ZLayer::Below);
    sb.push_node(Some(NodeId(40)),
            vrect,
            Primitive::ShaderQuad {
                shader_name: sname.to_string(),
                uniforms: Vec::new(),
                texture_ids: Vec::new(),
                radii: CornerRadii::ZERO,
            },
            None,
        );
    }
    let _ = (ShaderId::VisAurora, CollageEngine::default(), TAU);

    // 3. Desktop widgets (CookieClock + Weather + UserCard + Resources + Todo).
    let fg = Color::rgba(1.0, 1.0, 1.0, 0.94);
    let fg_dim = Color::rgba(0.86, 0.88, 0.94, 0.78);

    // CookieClock widget (left-top hero).
    let clock_r = Rect::new(72.0, 96.0, 268.0, 268.0);
    sb.set_layer(ZLayer::Content);
    sb.push_node(Some(NodeId(50)),
        clock_r,
        Primitive::M3Shape {
            shape: M3ShapeId::Cookie7Sided,
            prev_shape: None,
            morph_progress: 0.0,
            fill: to_color(theme.col_primary_container.with_alpha(0.76)),
            border_width: 2.0,
            border_color: Color::rgba(1.0, 1.0, 1.0, 0.16),
        },
        None,
    );
    push_text(&mut sb, 51, ZLayer::Content, Rect::new(clock_r.x + 20.0, clock_r.y + 84.0, clock_r.w - 40.0, 56.0), time_str, &theme.font_expressive, 38.0, 700, to_color(theme.col_on_primary_container), UiTextAlign::Center, false, true);
    push_text(&mut sb, 52, ZLayer::Content, Rect::new(clock_r.x + 24.0, clock_r.y + 144.0, clock_r.w - 48.0, 28.0), date_str, &theme.font_main, 13.5, 500, fg_dim, UiTextAlign::Center, false, false);

    // Weather widget card.
    let w_card = Rect::new(surface_w - 460.0, 96.0, 400.0, 120.0);
    push_glass_card(&mut sb, 60, ZLayer::Content, w_card, 24.0, theme, tier, 0.44, "hyprlithic-bg-widget");
    push_icon(&mut sb, 61, ZLayer::Content, Rect::new(w_card.x + 20.0, w_card.y + 28.0, 64.0, 64.0), "partly_cloudy_day", &theme.font_icon_material, 48.0, 1.0, to_color(theme.col_primary));
    let wt = if state.widgets.weather.temp.is_empty() { "21°C" } else { &state.widgets.weather.temp };
    let wc = if state.widgets.weather.city.is_empty() { "Local Weather" } else { &state.widgets.weather.city };
    let wd = if state.widgets.weather.description.is_empty() { "Partly Cloudy" } else { &state.widgets.weather.description };
    push_text(&mut sb, 62, ZLayer::Content, Rect::new(w_card.x + 96.0, w_card.y + 22.0, 160.0, 46.0), wt, &theme.font_expressive, 36.0, 650, fg, UiTextAlign::Start, false, true);
    push_text(&mut sb, 63, ZLayer::Content, Rect::new(w_card.x + 96.0, w_card.y + 68.0, 280.0, 26.0), format!("{wc}  ·  {wd}"), &theme.font_main, 13.5, 450, fg_dim, UiTextAlign::Start, true, false);

    // UserCard widget.
    let u_card = Rect::new(surface_w - 460.0, 232.0, 276.0, 124.0);
    push_glass_card(&mut sb, 70, ZLayer::Content, u_card, 24.0, theme, tier, 0.44, "hyprlithic-bg-widget");
    sb.set_layer(ZLayer::Content);
    sb.push_node(Some(NodeId(71)),
        Rect::new(u_card.x + 18.0, u_card.y + 26.0, 72.0, 72.0),
        Primitive::M3Shape {
            shape: M3ShapeId::Cookie9Sided,
            prev_shape: None,
            morph_progress: 0.0,
            fill: to_color(theme.col_secondary_container),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        },
        None,
    );
    push_icon(&mut sb, 72, ZLayer::Content, Rect::new(u_card.x + 18.0, u_card.y + 26.0, 72.0, 72.0), "person", &theme.font_icon_material, 32.0, 1.0, to_color(theme.col_on_secondary_container));
    let uname = if state.widgets.user_card.display_name.is_empty() {
        &state.widgets.user_card.username
    } else {
        &state.widgets.user_card.display_name
    };
    push_text(&mut sb, 73, ZLayer::Content, Rect::new(u_card.x + 104.0, u_card.y + 32.0, 156.0, 28.0), uname, &theme.font_expressive, 18.0, 600, fg, UiTextAlign::Start, true, false);
    push_text(&mut sb, 74, ZLayer::Content, Rect::new(u_card.x + 104.0, u_card.y + 62.0, 156.0, 22.0), &state.widgets.user_card.hostname, &theme.font_main, 12.5, 450, fg_dim, UiTextAlign::Start, true, false);

    // Todo card widget.
    let t_card = Rect::new(surface_w - 460.0, 372.0, 276.0, 156.0);
    push_glass_card(&mut sb, 80, ZLayer::Content, t_card, 24.0, theme, tier, 0.44, "hyprlithic-bg-widget");
    push_text(&mut sb, 81, ZLayer::Content, Rect::new(t_card.x + 18.0, t_card.y + 14.0, 200.0, 24.0), "Tasks", &theme.font_expressive, 15.0, 600, fg, UiTextAlign::Start, false, false);
    if state.widgets.todo.items.is_empty() {
        push_text(&mut sb, 82, ZLayer::Content, Rect::new(t_card.x + 18.0, t_card.y + 68.0, 240.0, 24.0), "No pending tasks", &theme.font_main, 12.5, 450, fg_dim, UiTextAlign::Center, false, false);
    } else {
        for (ti, task) in state.widgets.todo.items.iter().take(4).enumerate() {
            let ty = t_card.y + 48.0 + ti as f32 * 30.0;
            push_icon(
                &mut sb,
                82 + ti as u64 * 2,
                ZLayer::Content,
                Rect::new(t_card.x + 16.0, ty, 20.0, 20.0),
                if task.done { "check_circle" } else { "radio_button_unchecked" },
                &theme.font_icon_material,
                16.0,
                if task.done { 1.0 } else { 0.0 },
                if task.done { to_color(theme.col_primary) } else { fg_dim },
            );
            push_text(&mut sb, 83 + ti as u64 * 2, ZLayer::Content, Rect::new(t_card.x + 42.0, ty - 1.0, 218.0, 22.0), &task.content, &theme.font_main, 12.5, 450, if task.done { fg_dim } else { fg }, UiTextAlign::Start, true, false);
        }
    }

    let scene = sb.build();
    let mut batch = scene_to_render_batch(&scene, scale, state.transition.active, &[]);
    batch.flags |= SCENE_FLAG_SOLID_BG;
    batch.clear_color = Color::rgba(0.06, 0.07, 0.12, 1.0);
    for (idx, sp) in shader_patches {
        if let Some(slot) = batch.shaders.get_mut(idx) {
            *slot = sp;
        }
    }
    batch
}
