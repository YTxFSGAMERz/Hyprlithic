//! Safe Rust wrappers around `native/render/include/hyprlithic_render.h` (ABI v1).
//!
//! Re-exports verified `#[repr(C)]` POD types from `hyprlithic_ui::ffi` and wraps opaque
//! Wayland/EGL/GLES3/Pango/Cairo/HarfBuzz handles plus a pure-Rust PNG encoder for
//! `--render-preview`.

#![allow(dead_code)]

pub use hyprlithic_ui::ffi::{
    AnchorMask, CEvent, CSceneBatch, CShaderParams, CTextStyle, CursorShape, Edge, GlassTier,
    IntRect, LayerLevel, M3ShapeId, TextMeasureRequest,
};
use hyprlithic_ui::layout::{Size, TextMeasurer};
use hyprlithic_ui::RenderBatchOwned;
use std::ffi::{CStr, CString};
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::raw::{c_char, c_int};
use std::os::unix::io::RawFd;
use std::path::Path;
use std::ptr::NonNull;
use std::sync::Arc;

#[repr(C)]
pub struct HyprlithicContext {
    _private: [u8; 0],
}

#[repr(C)]
pub struct HyprlithicSurface {
    _private: [u8; 0],
}

#[repr(C)]
pub struct HyprlithicSessionLock {
    _private: [u8; 0],
}

#[repr(C)]
pub struct HyprlithicRenderer {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GpuInfo {
    pub vendor: [c_char; 128],
    pub renderer: [c_char; 256],
    pub gl_version: [c_char; 128],
    pub render_node: [c_char; 64],
    pub is_amd_igpu: i32,
    pub is_nvidia: i32,
    pub is_software: i32,
}

impl Default for GpuInfo {
    fn default() -> Self {
        Self {
            vendor: [0; 128],
            renderer: [0; 256],
            gl_version: [0; 128],
            render_node: [0; 64],
            is_amd_igpu: 0,
            is_nvidia: 0,
            is_software: 0,
        }
    }
}

impl GpuInfo {
    pub fn vendor_str(&self) -> String {
        cchar_buf_to_string(&self.vendor)
    }
    pub fn renderer_str(&self) -> String {
        cchar_buf_to_string(&self.renderer)
    }
    pub fn gl_version_str(&self) -> String {
        cchar_buf_to_string(&self.gl_version)
    }
    pub fn render_node_str(&self) -> String {
        cchar_buf_to_string(&self.render_node)
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct OutputInfo {
    pub id: u32,
    pub name: [c_char; 64],
    pub make: [c_char; 64],
    pub model: [c_char; 64],
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub scale: i32,
    pub fractional_scale: f32,
    pub transform: u32,
}

impl Default for OutputInfo {
    fn default() -> Self {
        Self {
            id: 0,
            name: [0; 64],
            make: [0; 64],
            model: [0; 64],
            x: 0,
            y: 0,
            width: 0,
            height: 0,
            scale: 1,
            fractional_scale: 1.0,
            transform: 0,
        }
    }
}

impl OutputInfo {
    pub fn name_str(&self) -> String {
        cchar_buf_to_string(&self.name)
    }
    pub fn effective_scale(&self) -> f32 {
        if self.fractional_scale > 0.1 {
            self.fractional_scale
        } else {
            (self.scale.max(1)) as f32
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct LayerDesc {
    pub name_space: *const c_char,
    pub output_name: *const c_char,
    pub width: u32,
    pub height: u32,
    pub anchor: u32,
    pub layer: u32,
    pub exclusive_zone: i32,
    pub margin_top: i32,
    pub margin_right: i32,
    pub margin_bottom: i32,
    pub margin_left: i32,
    pub keyboard_interactivity: u32,
    pub enable_bg_effect: i32,
    pub enable_screencopy: i32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct PopupDesc {
    pub parent: *mut HyprlithicSurface,
    pub anchor_rect: IntRect,
    pub width: u32,
    pub height: u32,
    pub anchor: u32,
    pub gravity: u32,
    pub constraint_adj: u32,
    pub offset_x: i32,
    pub offset_y: i32,
    pub reactive: i32,
    pub grab: i32,
    pub grab_serial: u32,
    pub enable_bg_effect: i32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct TextMetrics {
    pub width: f32,
    pub height: f32,
    pub ink_x: f32,
    pub ink_y: f32,
    pub ink_w: f32,
    pub ink_h: f32,
    pub ascent: f32,
    pub descent: f32,
    pub baseline: f32,
    pub line_count: u32,
    pub truncated: i32,
}

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardInteractivity {
    None = 0,
    Exclusive = 1,
    OnDemand = 2,
}

#[allow(dead_code)]
pub mod event_type {
    pub const NONE: i32 = 0;
    pub const POINTER_ENTER: i32 = 1;
    pub const POINTER_LEAVE: i32 = 2;
    pub const POINTER_MOTION: i32 = 3;
    pub const POINTER_BUTTON: i32 = 4;
    pub const POINTER_AXIS: i32 = 5;
    pub const TOUCH_DOWN: i32 = 6;
    pub const TOUCH_UP: i32 = 7;
    pub const TOUCH_MOTION: i32 = 8;
    pub const TOUCH_CANCEL: i32 = 9;
    pub const TOUCH_FRAME: i32 = 10;
    pub const KEY: i32 = 11;
    pub const KEY_MODIFIERS: i32 = 12;
    pub const SURFACE_CONFIGURE: i32 = 13;
    pub const SURFACE_CLOSE: i32 = 14;
    pub const POPUP_DONE: i32 = 15;
    pub const LOCK_LOCKED: i32 = 16;
    pub const LOCK_FINISHED: i32 = 17;
    pub const OUTPUT_ADDED: i32 = 18;
    pub const OUTPUT_REMOVED: i32 = 19;
    pub const OUTPUT_CHANGED: i32 = 20;
    pub const DND_ENTER: i32 = 21;
    pub const DND_MOTION: i32 = 22;
    pub const DND_LEAVE: i32 = 23;
    pub const DND_DROP: i32 = 24;
    pub const FRAME_READY: i32 = 25;
}

unsafe extern "C" {
    fn hyprlithic_m3_shape_sdf(shape: i32, px: f32, py: f32, custom_sides: f32) -> f32;
    fn hyprlithic_m3_shape_min_boundary_radius(shape: i32) -> f32;
    fn hyprlithic_tab_fillet_sdf(
        px: f32,
        py: f32,
        w: f32,
        h: f32,
        radii: *const f32,
        flares: *const f32,
        hangs: *const f32,
        edge: f32,
    ) -> f32;

    fn hyprlithic_context_create(shader_dir: *const c_char) -> *mut HyprlithicContext;
    fn hyprlithic_context_destroy(ctx: *mut HyprlithicContext);
    fn hyprlithic_context_last_error(ctx: *const HyprlithicContext) -> *const c_char;
    fn hyprlithic_context_get_gpu_info(
        ctx: *const HyprlithicContext,
        out_info: *mut GpuInfo,
    ) -> i32;
    fn hyprlithic_context_has_bg_effect(ctx: *const HyprlithicContext) -> i32;
    fn hyprlithic_context_has_screencopy(ctx: *const HyprlithicContext) -> i32;
    fn hyprlithic_context_has_session_lock(ctx: *const HyprlithicContext) -> i32;
    fn hyprlithic_context_has_cursor_shape(ctx: *const HyprlithicContext) -> i32;
    fn hyprlithic_context_has_fractional_scale(ctx: *const HyprlithicContext) -> i32;
    fn hyprlithic_context_glass_tier(ctx: *const HyprlithicContext) -> i32;
    fn hyprlithic_context_get_wl_fd(ctx: *const HyprlithicContext) -> i32;
    fn hyprlithic_context_get_outputs(
        ctx: *const HyprlithicContext,
        out_outputs: *mut OutputInfo,
        max_count: u32,
    ) -> u32;
    fn hyprlithic_context_poll_event(
        ctx: *mut HyprlithicContext,
        out_event: *mut CEvent,
        timeout_ms: i32,
    ) -> i32;
    fn hyprlithic_context_dispatch_pending(ctx: *mut HyprlithicContext) -> i32;

    fn hyprlithic_layer_surface_create(
        ctx: *mut HyprlithicContext,
        desc: *const LayerDesc,
    ) -> *mut HyprlithicSurface;
    fn hyprlithic_popup_surface_create(
        ctx: *mut HyprlithicContext,
        desc: *const PopupDesc,
    ) -> *mut HyprlithicSurface;
    fn hyprlithic_surface_destroy(surf: *mut HyprlithicSurface);
    fn hyprlithic_surface_id(surf: *const HyprlithicSurface) -> u32;
    fn hyprlithic_surface_kind(surf: *const HyprlithicSurface) -> i32;
    fn hyprlithic_surface_scale(surf: *const HyprlithicSurface) -> f32;
    fn hyprlithic_surface_resize(surf: *mut HyprlithicSurface, width: u32, height: u32) -> i32;
    fn hyprlithic_surface_set_layer_props(
        surf: *mut HyprlithicSurface,
        desc: *const LayerDesc,
    ) -> i32;
    fn hyprlithic_surface_set_cursor_shape(
        surf: *mut HyprlithicSurface,
        shape: i32,
        enter_serial: u32,
    ) -> i32;
    fn hyprlithic_surface_submit_scene(
        surf: *mut HyprlithicSurface,
        batch: *const CSceneBatch,
    ) -> i32;
    fn hyprlithic_surface_frame_pending(surf: *const HyprlithicSurface) -> i32;
    fn hyprlithic_surface_needs_redraw(surf: *const HyprlithicSurface) -> i32;
    fn hyprlithic_surface_mark_dirty(surf: *mut HyprlithicSurface);
    fn hyprlithic_surface_request_frame(surf: *mut HyprlithicSurface);
    fn hyprlithic_surface_recapture_backdrop(
        surf: *mut HyprlithicSurface,
        output_x: i32,
        output_y: i32,
        width: u32,
        height: u32,
    ) -> i32;

    fn hyprlithic_context_accept_dnd(
        ctx: *mut HyprlithicContext,
        offer_id: u64,
        mime_type: *const c_char,
    ) -> i32;
    fn hyprlithic_context_read_dnd(
        ctx: *mut HyprlithicContext,
        offer_id: u64,
        mime_type: *const c_char,
        out_buf: *mut u8,
        buf_cap: usize,
        out_len: *mut usize,
    ) -> i32;
    fn hyprlithic_context_finish_dnd(ctx: *mut HyprlithicContext, offer_id: u64) -> i32;

    fn hyprlithic_session_lock_create(ctx: *mut HyprlithicContext) -> *mut HyprlithicSessionLock;
    fn hyprlithic_session_lock_destroy(lock: *mut HyprlithicSessionLock, unlock_and_destroy: i32);
    fn hyprlithic_session_lock_is_locked(lock: *const HyprlithicSessionLock) -> i32;
    fn hyprlithic_session_lock_create_surface(
        lock: *mut HyprlithicSessionLock,
        output_name: *const c_char,
    ) -> *mut HyprlithicSurface;

    fn hyprlithic_texture_create_rgba(
        ctx: *mut HyprlithicContext,
        rgba: *const u8,
        width: u32,
        height: u32,
        stride_bytes: u32,
        generate_mipmaps: i32,
    ) -> u32;
    fn hyprlithic_texture_update_rgba(
        ctx: *mut HyprlithicContext,
        handle: u32,
        rgba: *const u8,
        width: u32,
        height: u32,
        stride_bytes: u32,
        generate_mipmaps: i32,
    ) -> i32;
    fn hyprlithic_texture_load_file(
        ctx: *mut HyprlithicContext,
        path: *const c_char,
        target_w: u32,
        target_h: u32,
        out_w: *mut u32,
        out_h: *mut u32,
    ) -> u32;
    fn hyprlithic_texture_load_svg_data(
        ctx: *mut HyprlithicContext,
        svg_bytes: *const u8,
        len: usize,
        target_w: u32,
        target_h: u32,
        out_w: *mut u32,
        out_h: *mut u32,
    ) -> u32;
    fn hyprlithic_texture_destroy(ctx: *mut HyprlithicContext, handle: u32);

    fn hyprlithic_register_font_file(font_path: *const c_char) -> i32;
    fn hyprlithic_register_font_dir(dir_path: *const c_char) -> i32;
    fn hyprlithic_text_measure(
        text: *const c_char,
        text_len: usize,
        style: *const CTextStyle,
        max_width: f32,
        max_height: f32,
        out_metrics: *mut TextMetrics,
    ) -> i32;
    fn hyprlithic_text_rasterize_rgba(
        text: *const c_char,
        text_len: usize,
        style: *const CTextStyle,
        max_width: f32,
        max_height: f32,
        scale: f32,
        out_rgba: *mut u8,
        buf_cap: usize,
        out_w: *mut u32,
        out_h: *mut u32,
        out_metrics: *mut TextMetrics,
    ) -> i32;

    fn hyprlithic_renderer_create_headless(shader_dir: *const c_char) -> *mut HyprlithicRenderer;
    fn hyprlithic_renderer_destroy(renderer: *mut HyprlithicRenderer);
    fn hyprlithic_renderer_shaders_ready(renderer: *const HyprlithicRenderer) -> c_int;
    fn hyprlithic_renderer_all_shaders_ready(renderer: *const HyprlithicRenderer) -> c_int;
    fn hyprlithic_renderer_gl_version(renderer: *const HyprlithicRenderer) -> *const c_char;
    fn hyprlithic_renderer_get_gpu_info(
        renderer: *const HyprlithicRenderer,
        out_info: *mut GpuInfo,
    ) -> i32;
    fn hyprlithic_renderer_last_error(renderer: *const HyprlithicRenderer) -> *const c_char;
    fn hyprlithic_renderer_draw_shader_offscreen(
        renderer: *mut HyprlithicRenderer,
        params: *const CShaderParams,
        width: u32,
        height: u32,
    ) -> c_int;
    fn hyprlithic_renderer_submit_scene_offscreen(
        renderer: *mut HyprlithicRenderer,
        batch: *const CSceneBatch,
        out_rgba: *mut u8,
        out_cap: usize,
    ) -> c_int;
    fn hyprlithic_renderer_submit_scene_offscreen_with_backdrop(
        renderer: *mut HyprlithicRenderer,
        batch: *const CSceneBatch,
        backdrop_rgba: *const u8,
        backdrop_w: u32,
        backdrop_h: u32,
        out_rgba: *mut u8,
        out_cap: usize,
    ) -> c_int;
    fn hyprlithic_load_image_rgba_scaled(
        path: *const c_char,
        target_w: u32,
        target_h: u32,
        out_rgba: *mut u8,
        out_cap: usize,
    ) -> c_int;
    fn hyprlithic_renderer_compute_scene_hash(batch: *const CSceneBatch) -> u64;
    fn hyprlithic_renderer_texture_create_rgba(
        renderer: *mut HyprlithicRenderer,
        rgba: *const u8,
        width: u32,
        height: u32,
        stride_bytes: u32,
        generate_mipmaps: i32,
    ) -> u32;
    fn hyprlithic_renderer_texture_load_svg_data(
        renderer: *mut HyprlithicRenderer,
        svg_bytes: *const u8,
        len: usize,
        target_w: u32,
        target_h: u32,
        out_w: *mut u32,
        out_h: *mut u32,
    ) -> u32;
    fn hyprlithic_renderer_texture_destroy(renderer: *mut HyprlithicRenderer, handle: u32);
}

fn cchar_buf_to_string(buf: &[c_char]) -> String {
    let bytes: Vec<u8> = buf
        .iter()
        .take_while(|&&c| c != 0)
        .map(|&c| c as u8)
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

pub fn m3_shape_sdf(shape: M3ShapeId, px: f32, py: f32, custom_sides: f32) -> f32 {
    unsafe { hyprlithic_m3_shape_sdf(shape as i32, px, py, custom_sides) }
}

pub fn m3_shape_min_boundary_radius(shape: M3ShapeId) -> f32 {
    unsafe { hyprlithic_m3_shape_min_boundary_radius(shape as i32) }
}

pub fn tab_fillet_sdf(
    px: f32,
    py: f32,
    w: f32,
    h: f32,
    radii: [f32; 4],
    flares: [f32; 2],
    hangs: [f32; 2],
    edge: Edge,
) -> f32 {
    unsafe {
        hyprlithic_tab_fillet_sdf(
            px,
            py,
            w,
            h,
            radii.as_ptr(),
            flares.as_ptr(),
            hangs.as_ptr(),
            edge.as_shader_float(),
        )
    }
}

pub fn register_font_file(path: &Path) -> bool {
    let Ok(cs) = CString::new(path.to_string_lossy().as_bytes()) else {
        return false;
    };
    unsafe { hyprlithic_register_font_file(cs.as_ptr()) == 1 }
}

pub fn register_font_dir(dir: &Path) -> i32 {
    let Ok(cs) = CString::new(dir.to_string_lossy().as_bytes()) else {
        return 0;
    };
    unsafe { hyprlithic_register_font_dir(cs.as_ptr()) }
}

pub fn text_measure(
    text: &str,
    style: &CTextStyle,
    max_width: f32,
    max_height: f32,
) -> Option<TextMetrics> {
    let mut metrics = TextMetrics::default();
    let ok = unsafe {
        hyprlithic_text_measure(
            text.as_ptr() as *const c_char,
            text.len(),
            style,
            max_width,
            max_height,
            &mut metrics,
        )
    };
    (ok == 1).then_some(metrics)
}

pub fn text_rasterize_rgba(
    text: &str,
    style: &CTextStyle,
    max_width: f32,
    max_height: f32,
    scale: f32,
    out_rgba: &mut [u8],
) -> Option<(u32, u32, TextMetrics)> {
    let mut w = 0u32;
    let mut h = 0u32;
    let mut metrics = TextMetrics::default();
    let ok = unsafe {
        hyprlithic_text_rasterize_rgba(
            text.as_ptr() as *const c_char,
            text.len(),
            style,
            max_width,
            max_height,
            scale,
            out_rgba.as_mut_ptr(),
            out_rgba.len(),
            &mut w,
            &mut h,
            &mut metrics,
        )
    };
    (ok == 1).then_some((w, h, metrics))
}

/// Safe `hyprlithic_ui::TextMeasurer` backed by `hyprlithic_text_measure` (Pango/Cairo/HarfBuzz).
#[derive(Debug, Default, Clone, Copy)]
pub struct PangoTextMeasurer;

impl TextMeasurer for PangoTextMeasurer {
    fn measure(&self, req: &TextMeasureRequest) -> Size {
        let mut family = [0u8; 64];
        let bytes = req.font_family.as_bytes();
        let n = bytes.len().min(63);
        family[..n].copy_from_slice(&bytes[..n]);
        let mut axes = [hyprlithic_ui::ffi::CFontAxis::default(); hyprlithic_ui::MAX_FONT_AXES];
        let mut axis_count = 0u32;
        if (req.width_axis - 100.0).abs() > 0.01 {
            axes[axis_count as usize] = hyprlithic_ui::ffi::CFontAxis { tag: *b"wdth", value: req.width_axis };
            axis_count += 1;
        }
        if let Some(fill) = req.fill_axis {
            axes[axis_count as usize] = hyprlithic_ui::ffi::CFontAxis { tag: *b"FILL", value: fill };
            axis_count += 1;
        }
        if let Some(opsz) = req.opsz_axis {
            axes[axis_count as usize] = hyprlithic_ui::ffi::CFontAxis { tag: *b"opsz", value: opsz };
            axis_count += 1;
        }
        let style = CTextStyle {
            family,
            pixel_size: req.font_size,
            weight: req.weight as i32,
            wrap: if req.max_width.is_some() { 1 } else { 0 },
            axis_count,
            axes,
            flags: if req.tabular_nums { hyprlithic_ui::TEXT_FLAG_TABULAR_NUMS } else { 0 },
            ..CTextStyle::default()
        };
        if let Some(m) = text_measure(&req.text, &style, req.max_width.unwrap_or(0.0), 0.0) {
            Size::new(m.width, m.height)
        } else {
            Size::new(req.text.chars().count() as f32 * req.font_size * 0.56, req.font_size * 1.25)
        }
    }
}

struct ContextInner(NonNull<HyprlithicContext>);

impl Drop for ContextInner {
    fn drop(&mut self) {
        unsafe { hyprlithic_context_destroy(self.0.as_ptr()) };
    }
}

pub struct Context {
    inner: Arc<ContextInner>,
}

impl Context {
    #[inline]
    fn as_ptr(&self) -> *mut HyprlithicContext {
        self.inner.0.as_ptr()
    }

    pub fn create(shader_dir: &Path) -> Result<Self, String> {
        let cs = CString::new(shader_dir.to_string_lossy().as_bytes())
            .map_err(|e| format!("invalid shader_dir: {e}"))?;
        let raw = unsafe { hyprlithic_context_create(cs.as_ptr()) };
        NonNull::new(raw)
            .map(|ptr| Self { inner: Arc::new(ContextInner(ptr)) })
            .ok_or_else(|| "hyprlithic_context_create failed (Wayland/EGL unavailable)".to_string())
    }

    pub fn last_error(&self) -> String {
        unsafe {
            let p = hyprlithic_context_last_error(self.as_ptr());
            if p.is_null() {
                String::new()
            } else {
                CStr::from_ptr(p).to_string_lossy().into_owned()
            }
        }
    }

    pub fn gpu_info(&self) -> GpuInfo {
        let mut info = GpuInfo::default();
        unsafe {
            hyprlithic_context_get_gpu_info(self.as_ptr(), &mut info);
        }
        info
    }

    pub fn has_bg_effect(&self) -> bool {
        unsafe { hyprlithic_context_has_bg_effect(self.as_ptr()) == 1 }
    }

    pub fn has_screencopy(&self) -> bool {
        unsafe { hyprlithic_context_has_screencopy(self.as_ptr()) == 1 }
    }

    pub fn has_session_lock(&self) -> bool {
        unsafe { hyprlithic_context_has_session_lock(self.as_ptr()) == 1 }
    }

    pub fn has_cursor_shape(&self) -> bool {
        unsafe { hyprlithic_context_has_cursor_shape(self.as_ptr()) == 1 }
    }

    pub fn has_fractional_scale(&self) -> bool {
        unsafe { hyprlithic_context_has_fractional_scale(self.as_ptr()) == 1 }
    }

    pub fn glass_tier(&self) -> GlassTier {
        match unsafe { hyprlithic_context_glass_tier(self.as_ptr()) } {
            1 => GlassTier::ExtBackgroundEffect,
            2 => GlassTier::LiquidLensFallback,
            _ => GlassTier::Solid,
        }
    }

    pub fn wl_fd(&self) -> RawFd {
        unsafe { hyprlithic_context_get_wl_fd(self.as_ptr()) }
    }

    pub fn outputs(&self) -> Vec<OutputInfo> {
        let mut buf = [OutputInfo::default(); 16];
        let count = unsafe {
            hyprlithic_context_get_outputs(
                self.as_ptr(),
                buf.as_mut_ptr(),
                buf.len() as u32,
            )
        } as usize;
        buf[..count.min(buf.len())].to_vec()
    }

    pub fn poll_event(&self, timeout_ms: i32) -> Option<CEvent> {
        let mut ev: CEvent = unsafe { std::mem::zeroed() };
        let got = unsafe {
            hyprlithic_context_poll_event(self.as_ptr(), &mut ev, timeout_ms)
        };
        (got == 1).then_some(ev)
    }

    pub fn dispatch_pending(&self) -> bool {
        unsafe { hyprlithic_context_dispatch_pending(self.as_ptr()) == 1 }
    }

    pub fn accept_dnd(&self, offer_id: u64, mime: &str) -> bool {
        let Ok(cs) = CString::new(mime) else {
            return false;
        };
        unsafe { hyprlithic_context_accept_dnd(self.as_ptr(), offer_id, cs.as_ptr()) == 1 }
    }

    pub fn read_dnd(&self, offer_id: u64, mime: &str) -> Option<Vec<u8>> {
        let cs = CString::new(mime).ok()?;
        let mut buf = vec![0u8; 65536];
        let mut out_len = 0usize;
        let ok = unsafe {
            hyprlithic_context_read_dnd(
                self.as_ptr(),
                offer_id,
                cs.as_ptr(),
                buf.as_mut_ptr(),
                buf.len(),
                &mut out_len,
            )
        };
        if ok == 1 {
            buf.truncate(out_len.min(buf.len()));
            Some(buf)
        } else {
            None
        }
    }

    pub fn finish_dnd(&self, offer_id: u64) -> bool {
        unsafe { hyprlithic_context_finish_dnd(self.as_ptr(), offer_id) == 1 }
    }

    pub fn create_layer_surface(
        &self,
        namespace: &str,
        output_name: Option<&str>,
        width: u32,
        height: u32,
        anchor: AnchorMask,
        layer: LayerLevel,
        exclusive_zone: i32,
        margins: (i32, i32, i32, i32),
        kb: KeyboardInteractivity,
        enable_bg_effect: bool,
        enable_screencopy: bool,
    ) -> Result<Surface, String> {
        let c_ns = CString::new(namespace).map_err(|e| e.to_string())?;
        let c_out = output_name
            .filter(|s| !s.is_empty())
            .map(CString::new)
            .transpose()
            .map_err(|e| e.to_string())?;
        let desc = LayerDesc {
            name_space: c_ns.as_ptr(),
            output_name: c_out.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            width,
            height,
            anchor: anchor.0,
            layer: layer as u32,
            exclusive_zone,
            margin_top: margins.0,
            margin_right: margins.1,
            margin_bottom: margins.2,
            margin_left: margins.3,
            keyboard_interactivity: kb as u32,
            enable_bg_effect: i32::from(enable_bg_effect),
            enable_screencopy: i32::from(enable_screencopy),
        };
        let raw = unsafe { hyprlithic_layer_surface_create(self.as_ptr(), &desc) };
        NonNull::new(raw)
            .map(|ptr| Surface { ptr, _ctx: Arc::clone(&self.inner) })
            .ok_or_else(|| format!("create_layer_surface({namespace}) failed: {}", self.last_error()))
    }

    pub fn create_popup_surface(
        &self,
        parent: &Surface,
        anchor_rect: IntRect,
        width: u32,
        height: u32,
        anchor: u32,
        gravity: u32,
        constraint_adj: u32,
        offset: (i32, i32),
        reactive: bool,
        grab: bool,
        grab_serial: u32,
        enable_bg_effect: bool,
    ) -> Result<Surface, String> {
        let desc = PopupDesc {
            parent: parent.ptr.as_ptr(),
            anchor_rect,
            width,
            height,
            anchor,
            gravity,
            constraint_adj,
            offset_x: offset.0,
            offset_y: offset.1,
            reactive: i32::from(reactive),
            grab: i32::from(grab),
            grab_serial,
            enable_bg_effect: i32::from(enable_bg_effect),
        };
        let raw = unsafe { hyprlithic_popup_surface_create(self.as_ptr(), &desc) };
        NonNull::new(raw)
            .map(|ptr| Surface { ptr, _ctx: Arc::clone(&self.inner) })
            .ok_or_else(|| format!("create_popup_surface failed: {}", self.last_error()))
    }

    pub fn create_session_lock(&self) -> Result<SessionLock, String> {
        let raw = unsafe { hyprlithic_session_lock_create(self.as_ptr()) };
        NonNull::new(raw)
            .map(|ptr| SessionLock { ptr, _ctx: Arc::clone(&self.inner) })
            .ok_or_else(|| format!("create_session_lock failed: {}", self.last_error()))
    }

    pub fn load_texture_file(&self, path: &Path, target_w: u32, target_h: u32) -> Option<(u32, u32, u32)> {
        let cs = CString::new(path.to_string_lossy().as_bytes()).ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        let handle = unsafe {
            hyprlithic_texture_load_file(
                self.as_ptr(),
                cs.as_ptr(),
                target_w,
                target_h,
                &mut w,
                &mut h,
            )
        };
        (handle != 0).then_some((handle, w, h))
    }

    pub fn create_texture_rgba(&self, rgba: &[u8], width: u32, height: u32, stride_bytes: u32, mipmaps: bool) -> u32 {
        unsafe {
            hyprlithic_texture_create_rgba(
                self.as_ptr(),
                rgba.as_ptr(),
                width,
                height,
                stride_bytes,
                i32::from(mipmaps),
            )
        }
    }

    pub fn update_texture_rgba(&self, handle: u32, rgba: &[u8], width: u32, height: u32, stride_bytes: u32, mipmaps: bool) -> bool {
        unsafe {
            hyprlithic_texture_update_rgba(
                self.as_ptr(),
                handle,
                rgba.as_ptr(),
                width,
                height,
                stride_bytes,
                i32::from(mipmaps),
            ) == 1
        }
    }

    pub fn load_svg_data(&self, svg: &[u8], target_w: u32, target_h: u32) -> Option<(u32, u32, u32)> {
        let (mut w, mut h) = (0u32, 0u32);
        let handle = unsafe {
            hyprlithic_texture_load_svg_data(
                self.as_ptr(),
                svg.as_ptr(),
                svg.len(),
                target_w,
                target_h,
                &mut w,
                &mut h,
            )
        };
        (handle != 0).then_some((handle, w, h))
    }

    pub fn destroy_texture(&self, handle: u32) {
        if handle != 0 {
            unsafe { hyprlithic_texture_destroy(self.as_ptr(), handle) };
        }
    }
}

pub struct Surface {
    ptr: NonNull<HyprlithicSurface>,
    _ctx: Arc<ContextInner>,
}

impl Surface {
    pub fn id(&self) -> u32 {
        unsafe { hyprlithic_surface_id(self.ptr.as_ptr()) }
    }

    pub fn kind(&self) -> i32 {
        unsafe { hyprlithic_surface_kind(self.ptr.as_ptr()) }
    }

    pub fn scale(&self) -> f32 {
        unsafe { hyprlithic_surface_scale(self.ptr.as_ptr()) }
    }

    pub fn resize(&self, width: u32, height: u32) -> bool {
        unsafe { hyprlithic_surface_resize(self.ptr.as_ptr(), width, height) == 1 }
    }

    pub fn set_layer_props(
        &self,
        namespace: &str,
        output_name: Option<&str>,
        width: u32,
        height: u32,
        anchor: AnchorMask,
        layer: LayerLevel,
        exclusive_zone: i32,
        margins: (i32, i32, i32, i32),
        kb: KeyboardInteractivity,
        enable_bg_effect: bool,
        enable_screencopy: bool,
    ) -> bool {
        let Ok(c_ns) = CString::new(namespace) else {
            return false;
        };
        let c_out = output_name.filter(|s| !s.is_empty()).and_then(|s| CString::new(s).ok());
        let desc = LayerDesc {
            name_space: c_ns.as_ptr(),
            output_name: c_out.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            width,
            height,
            anchor: anchor.0,
            layer: layer as u32,
            exclusive_zone,
            margin_top: margins.0,
            margin_right: margins.1,
            margin_bottom: margins.2,
            margin_left: margins.3,
            keyboard_interactivity: kb as u32,
            enable_bg_effect: i32::from(enable_bg_effect),
            enable_screencopy: i32::from(enable_screencopy),
        };
        unsafe { hyprlithic_surface_set_layer_props(self.ptr.as_ptr(), &desc) == 1 }
    }

    pub fn set_cursor_shape(&self, shape: CursorShape, enter_serial: u32) -> bool {
        unsafe { hyprlithic_surface_set_cursor_shape(self.ptr.as_ptr(), shape as i32, enter_serial) == 1 }
    }

    pub fn submit_scene(&self, batch: &RenderBatchOwned) -> bool {
        let ffi_batch = batch.as_ffi_batch();
        unsafe { hyprlithic_surface_submit_scene(self.ptr.as_ptr(), &ffi_batch) == 1 }
    }

    pub fn frame_pending(&self) -> bool {
        unsafe { hyprlithic_surface_frame_pending(self.ptr.as_ptr()) == 1 }
    }

    pub fn needs_redraw(&self) -> bool {
        unsafe { hyprlithic_surface_needs_redraw(self.ptr.as_ptr()) == 1 }
    }

    pub fn mark_dirty(&self) {
        unsafe { hyprlithic_surface_mark_dirty(self.ptr.as_ptr()) };
    }

    pub fn request_frame(&self) {
        unsafe { hyprlithic_surface_request_frame(self.ptr.as_ptr()) };
    }

    pub fn recapture_backdrop(&self, output_x: i32, output_y: i32, width: u32, height: u32) -> bool {
        unsafe {
            hyprlithic_surface_recapture_backdrop(
                self.ptr.as_ptr(),
                output_x,
                output_y,
                width,
                height,
            ) == 1
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe { hyprlithic_surface_destroy(self.ptr.as_ptr()) };
    }
}

pub struct SessionLock {
    ptr: NonNull<HyprlithicSessionLock>,
    _ctx: Arc<ContextInner>,
}

impl SessionLock {
    pub fn is_locked(&self) -> bool {
        unsafe { hyprlithic_session_lock_is_locked(self.ptr.as_ptr()) == 1 }
    }

    pub fn create_surface(&self, output_name: Option<&str>) -> Option<Surface> {
        let c_out = output_name.filter(|s| !s.is_empty()).and_then(|s| CString::new(s).ok());
        let raw = unsafe {
            hyprlithic_session_lock_create_surface(
                self.ptr.as_ptr(),
                c_out.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            )
        };
        NonNull::new(raw).map(|ptr| Surface { ptr, _ctx: Arc::clone(&self._ctx) })
    }
}

impl Drop for SessionLock {
    fn drop(&mut self) {
        unsafe { hyprlithic_session_lock_destroy(self.ptr.as_ptr(), 1) };
    }
}

pub struct HeadlessRenderer {
    ptr: NonNull<HyprlithicRenderer>,
}

impl HeadlessRenderer {
    pub fn create(shader_dir: &Path) -> Result<Self, String> {
        let cs = CString::new(shader_dir.to_string_lossy().as_bytes())
            .map_err(|e| format!("invalid shader_dir: {e}"))?;
        let raw = unsafe { hyprlithic_renderer_create_headless(cs.as_ptr()) };
        NonNull::new(raw)
            .map(|ptr| Self { ptr })
            .ok_or_else(|| "hyprlithic_renderer_create_headless failed".to_string())
    }

    pub fn last_error(&self) -> String {
        unsafe {
            let p = hyprlithic_renderer_last_error(self.ptr.as_ptr());
            if p.is_null() {
                String::new()
            } else {
                CStr::from_ptr(p).to_string_lossy().into_owned()
            }
        }
    }

    pub fn shaders_ready(&self) -> bool {
        unsafe { hyprlithic_renderer_shaders_ready(self.ptr.as_ptr()) == 1 }
    }

    pub fn all_shaders_ready(&self) -> bool {
        unsafe { hyprlithic_renderer_all_shaders_ready(self.ptr.as_ptr()) == 1 }
    }

    pub fn gl_version(&self) -> String {
        unsafe {
            let p = hyprlithic_renderer_gl_version(self.ptr.as_ptr());
            if p.is_null() {
                String::new()
            } else {
                CStr::from_ptr(p).to_string_lossy().into_owned()
            }
        }
    }

    pub fn gpu_info(&self) -> GpuInfo {
        let mut info = GpuInfo::default();
        unsafe {
            hyprlithic_renderer_get_gpu_info(self.ptr.as_ptr(), &mut info);
        }
        info
    }

    pub fn draw_shader_offscreen(&self, params: &CShaderParams, width: u32, height: u32) -> bool {
        unsafe { hyprlithic_renderer_draw_shader_offscreen(self.ptr.as_ptr(), params, width, height) == 1 }
    }

    pub fn submit_scene_offscreen_with_backdrop(
        &self,
        batch: &RenderBatchOwned,
        backdrop: Option<(&[u8], u32, u32)>,
    ) -> Result<Vec<u8>, String> {
        let scale = if batch.scale > 0.01 { batch.scale } else { 1.0 };
        let pw = ((batch.width as f32 * scale) as u32).max(1);
        let ph = ((batch.height as f32 * scale) as u32).max(1);
        let mut rgba = vec![0u8; (pw as usize) * (ph as usize) * 4];
        let ffi_batch = batch.as_ffi_batch();
        let ok = match backdrop {
            Some((buf, bw, bh)) if bw > 0 && bh > 0 && buf.len() >= (bw as usize) * (bh as usize) * 4 => unsafe {
                hyprlithic_renderer_submit_scene_offscreen_with_backdrop(
                    self.ptr.as_ptr(),
                    &ffi_batch,
                    buf.as_ptr(),
                    bw,
                    bh,
                    rgba.as_mut_ptr(),
                    rgba.len(),
                )
            },
            _ => unsafe {
                hyprlithic_renderer_submit_scene_offscreen(
                    self.ptr.as_ptr(),
                    &ffi_batch,
                    rgba.as_mut_ptr(),
                    rgba.len(),
                )
            },
        };
        if ok == 1 {
            Ok(rgba)
        } else {
            Err(format!("submit_scene_offscreen failed: {}", self.last_error()))
        }
    }

    pub fn compute_scene_hash(batch: &RenderBatchOwned) -> u64 {
        let ffi_batch = batch.as_ffi_batch();
        unsafe { hyprlithic_renderer_compute_scene_hash(&ffi_batch) }
    }

    pub fn create_texture_rgba(&self, rgba: &[u8], width: u32, height: u32, stride_bytes: u32, mipmaps: bool) -> u32 {
        unsafe {
            hyprlithic_renderer_texture_create_rgba(
                self.ptr.as_ptr(),
                rgba.as_ptr(),
                width,
                height,
                stride_bytes,
                i32::from(mipmaps),
            )
        }
    }

    pub fn load_svg_data(&self, svg: &[u8], target_w: u32, target_h: u32) -> Option<(u32, u32, u32)> {
        let (mut w, mut h) = (0u32, 0u32);
        let handle = unsafe {
            hyprlithic_renderer_texture_load_svg_data(
                self.ptr.as_ptr(),
                svg.as_ptr(),
                svg.len(),
                target_w,
                target_h,
                &mut w,
                &mut h,
            )
        };
        (handle != 0).then_some((handle, w, h))
    }

    pub fn destroy_texture(&self, handle: u32) {
        if handle != 0 {
            unsafe { hyprlithic_renderer_texture_destroy(self.ptr.as_ptr(), handle) };
        }
    }
}

impl Drop for HeadlessRenderer {
    fn drop(&mut self) {
        unsafe { hyprlithic_renderer_destroy(self.ptr.as_ptr()) };
    }
}

/// Pure-Rust lossless RFC 2083 PNG writer (zlib stored blocks, zero external dependencies).
/// Flips vertically when `flip_y` is true (OpenGL `glReadPixels` is bottom-up) and optionally
/// un-premultiplies RGB for viewers when `unpremultiply` is true.
pub fn write_png_rgba(
    path: &Path,
    width: u32,
    height: u32,
    rgba: &[u8],
    flip_y: bool,
    unpremultiply: bool,
) -> io::Result<()> {
    let row_bytes = (width as usize)
        .checked_mul(4)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "png width overflow"))?;
    let expected = row_bytes
        .checked_mul(height as usize)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "png dimensions overflow"))?;
    if rgba.len() < expected {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "rgba buffer too short"));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let raw_cap = row_bytes
        .checked_add(1)
        .and_then(|r| r.checked_mul(height as usize))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "png scanline overflow"))?;
    let mut raw = Vec::with_capacity(raw_cap);
    for y in 0..(height as usize) {
        let src_y = if flip_y { (height as usize) - 1 - y } else { y };
        let row = &rgba[src_y * row_bytes..(src_y + 1) * row_bytes];
        raw.push(0u8); // filter type: None
        if unpremultiply {
            for px in row.chunks_exact(4) {
                let a = px[3] as u32;
                if a == 0 {
                    raw.extend_from_slice(&[0, 0, 0, 0]);
                } else if a == 255 {
                    raw.extend_from_slice(px);
                } else {
                    raw.push(((px[0] as u32 * 255 + a / 2) / a).min(255) as u8);
                    raw.push(((px[1] as u32 * 255 + a / 2) / a).min(255) as u8);
                    raw.push(((px[2] as u32 * 255 + a / 2) / a).min(255) as u8);
                    raw.push(px[3]);
                }
            }
        } else {
            raw.extend_from_slice(row);
        }
    }

    let mut zlib = Vec::with_capacity(raw.len() + (raw.len() / 65535 + 1) * 5 + 6);
    zlib.extend_from_slice(&[0x78, 0x01]); // zlib header: CMF=8/32K, FLG=01
    let mut offset = 0usize;
    while offset < raw.len() {
        let chunk_len = (raw.len() - offset).min(65535);
        let is_last = offset + chunk_len == raw.len();
        zlib.push(u8::from(is_last)); // BFINAL + BTYPE=00 (stored)
        zlib.extend_from_slice(&(chunk_len as u16).to_le_bytes());
        zlib.extend_from_slice(&(!(chunk_len as u16)).to_le_bytes());
        zlib.extend_from_slice(&raw[offset..offset + chunk_len]);
        offset += chunk_len;
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut f = File::create(path)?;
    f.write_all(&[137, 80, 78, 71, 13, 10, 26, 10])?;

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 6; // color type RGBA
    ihdr[10] = 0; // compression deflate
    ihdr[11] = 0; // filter adaptive
    ihdr[12] = 0; // interlace none
    write_png_chunk(&mut f, *b"IHDR", &ihdr)?;
    write_png_chunk(&mut f, *b"IDAT", &zlib)?;
    write_png_chunk(&mut f, *b"IEND", &[])?;
    Ok(())
}

fn write_png_chunk(w: &mut impl Write, kind: [u8; 4], data: &[u8]) -> io::Result<()> {
    w.write_all(&(data.len() as u32).to_be_bytes())?;
    w.write_all(&kind)?;
    w.write_all(data)?;
    let crc = crc32_chunk(kind, data);
    w.write_all(&crc.to_be_bytes())?;
    Ok(())
}

fn crc32_chunk(kind: [u8; 4], data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in kind.iter().chain(data.iter()) {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if (crc & 1) != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    const MOD_ADLER: u32 = 65_521;
    let mut a = 1u32;
    let mut b = 0u32;
    for &byte in data {
        a = (a + byte as u32) % MOD_ADLER;
        b = (b + a) % MOD_ADLER;
    }
    (b << 16) | a
}

/// Composite a premultiplied RGBA foreground buffer over an opaque backdrop gradient RGB so
/// translucent glass previews remain vividly readable without relying on viewer chessboards.
/// Loads and aspect-fill crops/scales an image file into a top-down RGBA8 buffer using gdk-pixbuf.
pub fn load_image_rgba_scaled(path: &Path, target_w: u32, target_h: u32) -> Option<Vec<u8>> {
    let cs = CString::new(path.to_string_lossy().as_bytes()).ok()?;
    let needed = (target_w as usize).checked_mul(target_h as usize)?.checked_mul(4)?;
    let mut buf = vec![0u8; needed];
    let ok = unsafe {
        hyprlithic_load_image_rgba_scaled(cs.as_ptr(), target_w, target_h, buf.as_mut_ptr(), buf.len())
    };
    (ok == 1).then_some(buf)
}

/// Composites a premultiplied bottom-up OpenGL RGBA buffer over a top-down RGBA backdrop.
pub fn composite_over_rgba_backdrop(
    rgba_bottom_up: &mut [u8],
    width: u32,
    height: u32,
    backdrop_top_down: &[u8],
    bd_w: u32,
    bd_h: u32,
) {
    let pw = width.max(1) as usize;
    let ph = height.max(1) as usize;
    let bw = bd_w.max(1) as usize;
    let bh = bd_h.max(1) as usize;
    if backdrop_top_down.len() < bw * bh * 4 || rgba_bottom_up.len() < pw * ph * 4 {
        composite_over_preview_backdrop(rgba_bottom_up, width, height);
        return;
    }
    for y in 0..ph {
        let src_y = (ph - 1 - y).min(bh - 1);
        for x in 0..pw {
            let idx = (y * pw + x) * 4;
            let bidx = (src_y * bw + x.min(bw - 1)) * 4;
            let fa = rgba_bottom_up[idx + 3] as f32 / 255.0;
            let inv = 1.0 - fa;
            rgba_bottom_up[idx] = (rgba_bottom_up[idx] as f32 + backdrop_top_down[bidx] as f32 * inv).clamp(0.0, 255.0) as u8;
            rgba_bottom_up[idx + 1] = (rgba_bottom_up[idx + 1] as f32 + backdrop_top_down[bidx + 1] as f32 * inv).clamp(0.0, 255.0) as u8;
            rgba_bottom_up[idx + 2] = (rgba_bottom_up[idx + 2] as f32 + backdrop_top_down[bidx + 2] as f32 * inv).clamp(0.0, 255.0) as u8;
            rgba_bottom_up[idx + 3] = 255;
        }
    }
}

pub fn composite_over_preview_backdrop(rgba_bottom_up: &mut [u8], width: u32, height: u32) {
    let pw = width.max(1) as usize;
    let ph = height.max(1) as usize;
    for y in 0..ph {
        for x in 0..pw {
            let idx = (y * pw + x) * 4;
            let fx = x as f32 / (pw.saturating_sub(1).max(1)) as f32;
            let fy = y as f32 / (ph.saturating_sub(1).max(1)) as f32;
            // Subtle nocturnal violet/indigo/teal desktop gradient (matches Hyprlithic look).
            let br = (20.0 + fx * 38.0 + (1.0 - fy) * 18.0).clamp(0.0, 255.0);
            let bg = (24.0 + fy * 34.0 + (1.0 - fx) * 12.0).clamp(0.0, 255.0);
            let bb = (44.0 + fx * 48.0 + fy * 30.0).clamp(0.0, 255.0);
            let fa = rgba_bottom_up[idx + 3] as f32 / 255.0;
            let inv = 1.0 - fa;
            rgba_bottom_up[idx] = (rgba_bottom_up[idx] as f32 + br * inv).clamp(0.0, 255.0) as u8;
            rgba_bottom_up[idx + 1] = (rgba_bottom_up[idx + 1] as f32 + bg * inv).clamp(0.0, 255.0) as u8;
            rgba_bottom_up[idx + 2] = (rgba_bottom_up[idx + 2] as f32 + bb * inv).clamp(0.0, 255.0) as u8;
            rgba_bottom_up[idx + 3] = 255;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_png_rgba_rejects_overflow_and_short_buffers() {
        let p = std::env::temp_dir().join("hyprlithic-overflow-never.png");
        assert!(write_png_rgba(&p, u32::MAX, u32::MAX, &[], false, false).is_err());
        assert!(write_png_rgba(&p, 4, 4, &[0u8; 8], false, false).is_err());
    }
}
