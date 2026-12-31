//! Zero-copy ABI v1 serializer converting a headless [`Scene`] into an owned
//! [`RenderBatchOwned`] whose [`RenderBatchOwned::as_ffi_batch`] pointer borrows
//! flat `#[repr(C)]` arrays matching `native/render/include/hyprlithic_render.h`.

use crate::ffi::{
    CDrawCmd, CFontAxis, CGlassRegion, CGradient, CGradientStop, CSceneBatch, CShaderParams,
    CTextStyle, Color, DrawCmdKind, GlassTier, IntRect, MAX_FONT_AXES, MAX_GRADIENT_STOPS,
    MAX_VIS_BANDS, Rect, SCENE_FLAG_ANIMATING, SCENE_FLAG_EMPTY_INPUT_MASK, SCENE_FLAG_NONE,
    ShaderId, TEXT_FLAG_NO_HINTING, TEXT_FLAG_TABULAR_NUMS,
};
use crate::scene::{Gradient, Primitive, Scene, TextAlign, Transform2D, VerticalAlign};
use std::f32::consts::TAU;
use std::ffi::c_char;

/// Owned backing storage for a `CSceneBatch` (`HyprlithicSceneBatch`).
#[derive(Debug, Clone, Default)]
pub struct RenderBatchOwned {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub flags: u32,
    pub clear_color: Color,
    pub scene_hash: u64,
    pub cmds: Vec<CDrawCmd>,
    pub text_data: Vec<u8>,
    pub text_styles: Vec<CTextStyle>,
    pub gradients: Vec<CGradient>,
    pub glass_regions: Vec<CGlassRegion>,
    pub glass_mask_rects: Vec<IntRect>,
    pub shaders: Vec<CShaderParams>,
    pub input_regions: Vec<IntRect>,
    pub input_region_full: bool,
    pub damage_rects: Vec<IntRect>,
}

impl RenderBatchOwned {
    /// Borrow all flat arrays as a `#[repr(C)]` `CSceneBatch` (`HyprlithicSceneBatch`).
    /// Safe as long as `self` is not mutated while the returned struct is live.
    pub fn as_ffi_batch(&self) -> CSceneBatch {
        fn opt_ptr<T>(len: usize, ptr: *const T) -> *const T { if len == 0 { std::ptr::null() } else { ptr } }
        CSceneBatch {
            width: self.width,
            height: self.height,
            scale: self.scale,
            flags: self.flags,
            clear_color: self.clear_color,
            scene_hash: self.scene_hash,
            cmds: opt_ptr(self.cmds.len(), self.cmds.as_ptr()),
            cmd_count: self.cmds.len() as u32,
            text_data: opt_ptr(self.text_data.len(), self.text_data.as_ptr() as *const c_char),
            text_len: self.text_data.len() as u32,
            text_styles: opt_ptr(self.text_styles.len(), self.text_styles.as_ptr()),
            text_style_count: self.text_styles.len() as u32,
            gradients: opt_ptr(self.gradients.len(), self.gradients.as_ptr()),
            gradient_count: self.gradients.len() as u32,
            glass_regions: opt_ptr(self.glass_regions.len(), self.glass_regions.as_ptr()),
            glass_region_count: self.glass_regions.len() as u32,
            glass_mask_rects: opt_ptr(self.glass_mask_rects.len(), self.glass_mask_rects.as_ptr()),
            glass_mask_rect_count: self.glass_mask_rects.len() as u32,
            shaders: opt_ptr(self.shaders.len(), self.shaders.as_ptr()),
            shader_count: self.shaders.len() as u32,
            input_regions: opt_ptr(self.input_regions.len(), self.input_regions.as_ptr()),
            input_region_count: if self.input_region_full {
                -1
            } else {
                self.input_regions.len() as i32
            },
            damage_rects: opt_ptr(self.damage_rects.len(), self.damage_rects.as_ptr()),
            damage_rect_count: self.damage_rects.len() as u32,
        }
    }
}

fn copy_family_name(name: &str) -> [u8; 64] {
    let mut buf = [0u8; 64];
    let bytes = name.as_bytes();
    let n = bytes.len().min(63);
    buf[..n].copy_from_slice(&bytes[..n]);
    buf
}

fn push_axis(axes: &mut [CFontAxis; MAX_FONT_AXES], count: &mut u32, tag: [u8; 4], value: f32) {
    let idx = *count as usize;
    if idx < MAX_FONT_AXES {
        axes[idx] = CFontAxis { tag, value };
        *count += 1;
    }
}

fn is_identity(t: Transform2D) -> bool {
    (t.a - 1.0).abs() < 1e-5
        && t.b.abs() < 1e-5
        && t.c.abs() < 1e-5
        && (t.d - 1.0).abs() < 1e-5
        && t.tx.abs() < 1e-4
        && t.ty.abs() < 1e-4
}

/// Convert a headless `Scene` into a flat ABI v1 `RenderBatchOwned`.
///
/// Tight `glass_mask_rects` are emitted for every glass region so `ext-background-effect-v1`
/// never blurs empty space around `cornerStyle: 6` Split Hug tabs.
pub fn scene_to_render_batch(
    scene: &Scene,
    scale: f32,
    animating: bool,
    damage: &[Rect],
) -> RenderBatchOwned {
    let mut flags = SCENE_FLAG_NONE;
    if animating {
        flags |= SCENE_FLAG_ANIMATING;
    }

    let mut out = RenderBatchOwned {
        width: scene.viewport.w.ceil().max(0.0) as u32,
        height: scene.viewport.h.ceil().max(0.0) as u32,
        scale,
        flags,
        clear_color: Color::TRANSPARENT,
        scene_hash: 0,
        input_region_full: false,
        ..Default::default()
    };

    for r in damage {
        if !r.is_empty() {
            out.damage_rects.push(r.to_int_rect_outward());
        }
    }

    // Collect interactive hit rects for Wayland input region masking.
    for node in &scene.nodes {
        if let Some(hit) = node.hit
            && hit.consumes_pointer
            && node.visible
            && let Some(vb) = node.visible_bounds()
        {
            out.input_regions.push(vb.to_int_rect_outward());
        }
    }
    if out.input_regions.is_empty() {
        out.flags |= SCENE_FLAG_EMPTY_INPUT_MASK;
    }

    // Populate flat glass region slice with exact mask rect per tab/card.
    for region in &scene.glass_regions {
        let mask_offset = out.glass_mask_rects.len() as u32;
        out.glass_mask_rects.push(region.rect.to_int_rect_outward());
        out.glass_regions.push(CGlassRegion {
            bounds: region.rect,
            params: crate::ffi::GlassParams {
                radii: region.radii.as_array(),
                flares: region.fillets.flares,
                hangs: region.fillets.hangs,
                edge: region.fillets.edge.as_shader_float(),
                width: region.rect.w,
                height: region.rect.h,
                ..Default::default()
            },
            tier_hint: region.tier as i32,
            use_frosted_edge: 0,
            mask_rect_offset: mask_offset,
            mask_rect_count: 1,
        });
    }

    let mut glass_cursor = 0u32;
    for node in &scene.nodes {
        if !node.visible || node.opacity <= 0.0005 {
            continue;
        }
        let pushed_tf = !is_identity(node.transform);
        if pushed_tf {
            let sx = (node.transform.a * node.transform.a + node.transform.b * node.transform.b).sqrt();
            let sy = (node.transform.c * node.transform.c + node.transform.d * node.transform.d).sqrt();
            let rot = node.transform.b.atan2(node.transform.a);
            out.cmds.push(CDrawCmd {
                kind: DrawCmdKind::TransformPush as i32,
                scale_x: sx,
                scale_y: sy,
                rotation_rad: rot,
                tx: node.transform.tx,
                ty: node.transform.ty,
                opacity: node.opacity,
                ..Default::default()
            });
        }
        if let Some(clip) = node.clip {
            out.cmds.push(CDrawCmd {
                kind: DrawCmdKind::ClipPush as i32,
                rect: clip.rect,
                radii: clip.radii.as_array(),
                shape: -1,
                morph_target_shape: -1,
                ..Default::default()
            });
        }

        match &node.primitive {
            Primitive::SolidRect {
                radii,
                color,
                border_width,
                border_color,
                fillets,
            } => {
                let has_fillets = fillets.flares[0] > 0.0
                    || fillets.flares[1] > 0.0
                    || fillets.hangs[0] > 0.0
                    || fillets.hangs[1] > 0.0;
                out.cmds.push(CDrawCmd {
                    kind: if has_fillets {
                        DrawCmdKind::TabFilletRect as i32
                    } else {
                        DrawCmdKind::Rect as i32
                    },
                    rect: node.bounds,
                    radii: radii.as_array(),
                    flares: fillets.flares,
                    hangs: fillets.hangs,
                    edge: fillets.edge.as_shader_float(),
                    color: *color,
                    border_color: *border_color,
                    border_width: *border_width,
                    opacity: node.opacity,
                    morph_target_shape: -1,
                    ..Default::default()
                });
            }
            Primitive::GradientRect {
                radii,
                gradient,
                border_width,
                border_color,
            } => {
                let cg = convert_gradient(gradient);
                out.gradients.push(cg);
                let gidx = out.gradients.len() as u32; // 1-based per hyprlithic_render.h
                out.cmds.push(CDrawCmd {
                    kind: DrawCmdKind::Rect as i32,
                    rect: node.bounds,
                    radii: radii.as_array(),
                    border_color: *border_color,
                    border_width: *border_width,
                    opacity: node.opacity,
                    gradient_index: gidx,
                    morph_target_shape: -1,
                    ..Default::default()
                });
            }
            Primitive::M3Shape {
                shape,
                prev_shape,
                morph_progress,
                fill,
                border_width,
                border_color,
            } => {
                out.cmds.push(CDrawCmd {
                    kind: DrawCmdKind::M3Shape as i32,
                    rect: node.bounds,
                    color: *fill,
                    border_color: *border_color,
                    border_width: *border_width,
                    opacity: node.opacity,
                    shape: *shape as i32,
                    morph_target_shape: prev_shape.map(|p| p as i32).unwrap_or(-1),
                    morph_progress: *morph_progress,
                    ..Default::default()
                });
            }
            Primitive::Text {
                text,
                font_family,
                font_size,
                weight,
                width_axis,
                fill_axis,
                opsz_axis,
                color,
                align,
                valign,
                ellipsis,
                tabular_nums,
                ..
            } => {
                let offset = out.text_data.len() as u32;
                out.text_data.extend_from_slice(text.as_bytes());
                let mut axes = [CFontAxis::default(); MAX_FONT_AXES];
                let mut axis_count = 0u32;
                if (*width_axis - 100.0).abs() > 0.01 {
                    push_axis(&mut axes, &mut axis_count, *b"wdth", *width_axis);
                }
                if let Some(fill) = fill_axis {
                    push_axis(&mut axes, &mut axis_count, *b"FILL", *fill);
                }
                if let Some(opsz) = opsz_axis {
                    push_axis(&mut axes, &mut axis_count, *b"opsz", *opsz);
                }
                let mut tflags = 0u32;
                if *tabular_nums {
                    tflags |= TEXT_FLAG_TABULAR_NUMS;
                }
                if fill_axis.is_some() {
                    tflags |= TEXT_FLAG_NO_HINTING;
                }
                let style_idx = out.text_styles.len() as u32;
                out.text_styles.push(CTextStyle {
                    family: copy_family_name(font_family),
                    pixel_size: *font_size,
                    weight: *weight as i32,
                    italic: 0,
                    align: match align {
                        TextAlign::Start => 0,
                        TextAlign::Center => 1,
                        TextAlign::End => 2,
                    },
                    valign: match valign {
                        VerticalAlign::Top => 0,
                        VerticalAlign::Center => 1,
                        VerticalAlign::Bottom => 2,
                    },
                    ellipsize: if *ellipsis { 3 } else { 0 },
                    wrap: 0,
                    bidi_dir: 0,
                    line_height_mult: 0.0,
                    letter_spacing: 0.0,
                    color: *color,
                    axis_count,
                    axes,
                    flags: tflags,
                });
                out.cmds.push(CDrawCmd {
                    kind: DrawCmdKind::Text as i32,
                    rect: node.bounds,
                    opacity: node.opacity,
                    text_offset: offset,
                    text_len: text.len() as u32,
                    style_index: style_idx,
                    morph_target_shape: -1,
                    ..Default::default()
                });
            }
            Primitive::Image {
                texture_id,
                tint,
                radii,
                fit,
            } => {
                out.cmds.push(CDrawCmd {
                    kind: DrawCmdKind::Image as i32,
                    rect: node.bounds,
                    radii: radii.as_array(),
                    color: tint.unwrap_or(Color::WHITE),
                    opacity: node.opacity,
                    texture_handle: *texture_id as u32,
                    image_fit: *fit as i32,
                    morph_target_shape: -1,
                    ..Default::default()
                });
            }
            Primitive::Shadow {
                radii,
                blur,
                spread,
                offset,
                color,
            } => {
                let srect = Rect::new(
                    node.bounds.x + offset.x,
                    node.bounds.y + offset.y,
                    node.bounds.w,
                    node.bounds.h,
                );
                out.cmds.push(CDrawCmd {
                    kind: DrawCmdKind::Shadow as i32,
                    rect: srect,
                    radii: radii.as_array(),
                    color: *color,
                    blur_radius: *blur,
                    spread: *spread,
                    opacity: node.opacity,
                    morph_target_shape: -1,
                    ..Default::default()
                });
            }
            Primitive::GlassSurface { params, tier, .. } => {
                if (glass_cursor as usize) < out.glass_regions.len() {
                    let gr = &mut out.glass_regions[glass_cursor as usize];
                    gr.params = *params;
                    gr.tier_hint = *tier as i32;
                } else {
                    let mask_offset = out.glass_mask_rects.len() as u32;
                    out.glass_mask_rects.push(node.bounds.to_int_rect_outward());
                    out.glass_regions.push(CGlassRegion {
                        bounds: node.bounds,
                        params: *params,
                        tier_hint: *tier as i32,
                        use_frosted_edge: 0,
                        mask_rect_offset: mask_offset,
                        mask_rect_count: 1,
                    });
                }
                let ref_idx = glass_cursor;
                glass_cursor += 1;
                out.cmds.push(CDrawCmd {
                    kind: DrawCmdKind::GlassRegion as i32,
                    rect: node.bounds,
                    radii: params.radii,
                    opacity: node.opacity * params.opacity,
                    ref_index: ref_idx,
                    morph_target_shape: -1,
                    ..Default::default()
                });
                let _ = GlassTier::Solid;
            }
            Primitive::ShaderQuad {
                shader_name,
                uniforms,
                texture_ids,
                radii,
            } => {
                let mut sp = CShaderParams {
                    shader_id: ShaderId::from_name(shader_name).unwrap_or(ShaderId::LiquidLens)
                        as i32,
                    tex0: texture_ids.first().copied().unwrap_or(0) as u32,
                    tex1: texture_ids.get(1).copied().unwrap_or(0) as u32,
                    opacity: node.opacity,
                    ..Default::default()
                };
                for (i, v) in uniforms.iter().take(MAX_VIS_BANDS).enumerate() {
                    sp.bands[i] = *v;
                }
                let sidx = out.shaders.len() as u32;
                out.shaders.push(sp);
                out.cmds.push(CDrawCmd {
                    kind: DrawCmdKind::ShaderQuad as i32,
                    rect: node.bounds,
                    radii: radii.as_array(),
                    opacity: node.opacity,
                    ref_index: sidx,
                    morph_target_shape: -1,
                    ..Default::default()
                });
            }
            Primitive::PathFillet {
                radius,
                flip_h,
                flip_v,
                color,
            } => {
                // Encode concave fillet corner as a TabFilletRect hint for render-core.
                let flare_l = if !flip_h { *radius } else { 0.0 };
                let flare_r = if *flip_h { *radius } else { 0.0 };
                let edge = if *flip_v { 0.0 } else { 1.0 };
                out.cmds.push(CDrawCmd {
                    kind: DrawCmdKind::TabFilletRect as i32,
                    rect: node.bounds,
                    flares: [flare_l, flare_r],
                    edge,
                    color: *color,
                    opacity: node.opacity,
                    morph_target_shape: -1,
                    ..Default::default()
                });
            }
            Primitive::ProgressRing {
                progress,
                track_width,
                track_color,
                fill_color,
                start_angle_rad,
                rounded_caps,
                ..
            } => {
                out.cmds.push(CDrawCmd {
                    kind: DrawCmdKind::ProgressArc as i32,
                    flags: if *rounded_caps {
                        crate::ffi::CMD_FLAG_ROUND_CAP
                    } else {
                        0
                    },
                    rect: node.bounds,
                    color: *fill_color,
                    border_color: *track_color,
                    border_width: *track_width,
                    opacity: node.opacity,
                    arc_start_rad: *start_angle_rad,
                    arc_sweep_rad: progress.clamp(0.0, 1.0) * TAU,
                    morph_target_shape: -1,
                    ..Default::default()
                });
            }
            Primitive::Ripple {
                origin,
                radius,
                color,
                alpha,
                clip_radii,
            } => {
                let d = *radius * 2.0;
                out.cmds.push(CDrawCmd {
                    kind: DrawCmdKind::ClipPush as i32,
                    rect: node.bounds,
                    radii: clip_radii.as_array(),
                    shape: -1,
                    morph_target_shape: -1,
                    ..Default::default()
                });
                out.cmds.push(CDrawCmd {
                    kind: DrawCmdKind::Rect as i32,
                    rect: Rect::new(origin.x - *radius, origin.y - *radius, d, d),
                    radii: [*radius; 4],
                    color: color.with_alpha(*alpha),
                    opacity: node.opacity,
                    morph_target_shape: -1,
                    ..Default::default()
                });
                out.cmds.push(CDrawCmd {
                    kind: DrawCmdKind::ClipPop as i32,
                    morph_target_shape: -1,
                    ..Default::default()
                });
            }
        }

        if node.clip.is_some() {
            out.cmds.push(CDrawCmd {
                kind: DrawCmdKind::ClipPop as i32,
                morph_target_shape: -1,
                ..Default::default()
            });
        }
        if pushed_tf {
            out.cmds.push(CDrawCmd {
                kind: DrawCmdKind::TransformPop as i32,
                morph_target_shape: -1,
                ..Default::default()
            });
        }
    }

    out
}

fn convert_gradient(g: &Gradient) -> CGradient {
    let mut cg = CGradient::default();
    let stops = match g {
        Gradient::Linear { start, end, stops } => {
            cg.kind = 1;
            cg.start_x = start.x;
            cg.start_y = start.y;
            cg.end_x = end.x;
            cg.end_y = end.y;
            stops
        }
        Gradient::Radial {
            center,
            radius,
            stops,
        } => {
            cg.kind = 2;
            cg.start_x = center.x;
            cg.start_y = center.y;
            cg.radius = *radius;
            stops
        }
    };
    let n = stops.len().min(MAX_GRADIENT_STOPS);
    cg.stop_count = n as u32;
    for (i, st) in stops.iter().take(n).enumerate() {
        cg.stops[i] = CGradientStop {
            offset: st.offset,
            color: st.color,
        };
    }
    cg
}
