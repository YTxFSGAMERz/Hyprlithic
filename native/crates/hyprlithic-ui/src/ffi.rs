//! Clean C ABI / FFI bridge types mirroring `native/render/include/hyprlithic_render.h`.
//!
//! Pure headless definitions with zero raw OpenGL or unsafe calls. When `@render-core`
//! extends `hyprlithic_render.h`, update any added fields here so Rust and C++ share
//! identical `#[repr(C)]` memory layouts.

use std::ffi::c_char;

/// Anchored screen edge (matches `liquidLens.frag` `edge` uniform).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Edge {
    #[default]
    Top = 0,
    Bottom = 1,
    Left = 2,
    Right = 3,
}

impl Edge {
    #[inline]
    pub const fn as_shader_float(self) -> f32 {
        match self {
            Self::Top => 0.0,
            Self::Bottom => 1.0,
            Self::Left => 2.0,
            Self::Right => 3.0,
        }
    }

    #[inline]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    #[inline]
    pub const fn is_vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

/// Wayland layer-shell level matching `HyprlithicLayerConfig::layer`.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LayerLevel {
    Background = 0,
    Bottom = 1,
    #[default]
    Top = 2,
    Overlay = 3,
}

/// Bitmask for `HyprlithicLayerConfig::anchor` (`1=top, 2=bottom, 4=left, 8=right`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AnchorMask(pub u32);

impl AnchorMask {
    pub const TOP: Self = Self(1);
    pub const BOTTOM: Self = Self(2);
    pub const LEFT: Self = Self(4);
    pub const RIGHT: Self = Self(8);

    #[inline]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[inline]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }
}

/// `HyprlithicGlassParams` mirror matching `native/render/include/hyprlithic_render.h`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlassParams {
    /// Per-corner radii: TL, TR, BR, BL.
    pub radii: [f32; 4],
    /// Tint wash color: r, g, b, a (straight alpha).
    pub wash: [f32; 4],
    pub opacity: f32,
    pub width: f32,
    pub height: f32,
    pub rim_width: f32,
    pub pull: f32,
    pub split: f32,
    pub haze: f32,
    pub vividness: f32,
    pub sheen: f32,
    /// Concave outward fillet radii along the anchored edge: [left, right].
    pub flares: [f32; 2],
    /// Concave inward hang radii along the inner edge: [left, right].
    pub hangs: [f32; 2],
    /// `0=top, 1=bottom, 2=left, 3=right`.
    pub edge: f32,
}

impl Default for GlassParams {
    fn default() -> Self {
        Self {
            radii: [0.0; 4],
            wash: [0.0; 4],
            opacity: 1.0,
            width: 0.0,
            height: 0.0,
            rim_width: 18.0,
            pull: 32.0,
            split: 0.08,
            haze: 2.0,
            vividness: 1.35,
            sheen: 0.78,
            flares: [0.0; 2],
            hangs: [0.0; 2],
            edge: Edge::Top.as_shader_float(),
        }
    }
}

/// Glass rendering tier matching the native 3-tier strategy.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum GlassTier {
    /// Tier 1: compositor `ext-background-effect-v1` blur mask + shader overlay.
    #[default]
    ExtBackgroundEffect = 1,
    /// Tier 2: `wlr-screencopy-unstable-v1` backdrop warped via `liquidLens.frag`.
    LiquidLensFallback = 2,
    /// Tier 3: opaque/translucent solid surface fallback.
    Solid = 3,
}

/// `HyprlithicLayerConfig` mirror matching `native/render/include/hyprlithic_render.h`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct LayerConfig {
    pub name_space: *const c_char,
    pub shader_dir: *const c_char,
    pub width: u32,
    pub height: u32,
    pub anchor: u32,
    pub layer: u32,
    pub exclusive_zone: i32,
    pub margin_top: i32,
    pub margin_right: i32,
    pub margin_bottom: i32,
    pub margin_left: i32,
}

/// `HyprlithicInputEvent` mirror matching `native/render/include/hyprlithic_render.h`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RawInputEvent {
    /// `0=none, 1=pointer_enter, 2=pointer_leave, 3=motion, 4=button, 5=close`
    pub event_type: i32,
    pub x: f64,
    pub y: f64,
    pub button: u32,
    pub pressed: u32,
}

/// `HyprlithicThemeColors` mirror matching `native/render/include/hyprlithic_render.h`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ThemeColors {
    pub primary: [f32; 3],
    pub secondary: [f32; 3],
    pub tertiary: [f32; 3],
    pub error: [f32; 3],
    pub surface_low: [f32; 3],
    pub surface_container: [f32; 3],
    pub on_surface: [f32; 3],
    pub on_surface_variant: [f32; 3],
    pub base_wash: [f32; 3],
    pub glass_rim_width: f32,
    pub glass_pull: f32,
    pub glass_split: f32,
    pub glass_haze: f32,
    pub glass_vividness: f32,
    pub glass_sheen: f32,
    pub glass_tint_strength: f32,
}

/// `HyprlithicRect` (integer pixel rect) mirror.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct IntRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Logical/floating-point rectangle used throughout layout and scene trees.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
    };

    #[inline]
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    #[inline]
    pub fn right(self) -> f32 {
        self.x + self.w
    }

    #[inline]
    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    #[inline]
    pub fn center_x(self) -> f32 {
        self.x + self.w * 0.5
    }

    #[inline]
    pub fn center_y(self) -> f32 {
        self.y + self.h * 0.5
    }

    #[inline]
    pub fn is_empty(self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }

    #[inline]
    pub fn contains_point(self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }

    /// Intersect two rectangles, returning `None` if disjoint.
    pub fn intersect(self, other: Self) -> Option<Self> {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = self.right().min(other.right());
        let y1 = self.bottom().min(other.bottom());
        if x1 > x0 && y1 > y0 {
            Some(Self::new(x0, y0, x1 - x0, y1 - y0))
        } else {
            None
        }
    }

    /// Bounding union of two rectangles.
    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = self.right().max(other.right());
        let y1 = self.bottom().max(other.bottom());
        Self::new(x0, y0, x1 - x0, y1 - y0)
    }

    /// Shrink rectangle inward by `(left, top, right, bottom)`.
    pub fn inset(self, left: f32, top: f32, right: f32, bottom: f32) -> Self {
        let x = self.x + left;
        let y = self.y + top;
        let w = (self.w - left - right).max(0.0);
        let h = (self.h - top - bottom).max(0.0);
        Self::new(x, y, w, h)
    }

    /// Round outward to integer pixel bounds (safe for compositor blur/damage regions).
    pub fn to_int_rect_outward(self) -> IntRect {
        if self.is_empty() {
            return IntRect::default();
        }
        let x0 = self.x.floor() as i32;
        let y0 = self.y.floor() as i32;
        let x1 = self.right().ceil() as i32;
        let y1 = self.bottom().ceil() as i32;
        IntRect {
            x: x0,
            y: y0,
            w: (x1 - x0).max(0),
            h: (y1 - y0).max(0),
        }
    }

    /// Exact point-in-rounded-rect test with per-corner radii `[tl, tr, br, bl]`.
    pub fn contains_point_rounded(self, px: f32, py: f32, radii: [f32; 4]) -> bool {
        if !self.contains_point(px, py) {
            return false;
        }
        let half_max = self.w.min(self.h) * 0.5;
        let tl = radii[0].clamp(0.0, half_max);
        let tr = radii[1].clamp(0.0, half_max);
        let br = radii[2].clamp(0.0, half_max);
        let bl = radii[3].clamp(0.0, half_max);

        let lx = px - self.x;
        let ly = py - self.y;
        let check_corner = |dx: f32, dy: f32, r: f32| -> bool {
            if r <= 0.0 {
                true
            } else {
                dx * dx + dy * dy <= r * r
            }
        };

        if lx < tl && ly < tl {
            return check_corner(tl - lx, tl - ly, tl);
        }
        if lx > self.w - tr && ly < tr {
            return check_corner(lx - (self.w - tr), tr - ly, tr);
        }
        if lx > self.w - br && ly > self.h - br {
            return check_corner(lx - (self.w - br), ly - (self.h - br), br);
        }
        if lx < bl && ly > self.h - bl {
            return check_corner(bl - lx, ly - (self.h - bl), bl);
        }
        true
    }
}

/// Logical 2D point.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    #[inline]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    #[inline]
    pub fn distance(self, other: Self) -> f32 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        (dx * dx + dy * dy).sqrt()
    }
}

/// Cursor shape request matching `wp_cursor_shape_v1`.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CursorShape {
    #[default]
    Default = 0,
    Pointer = 1,
    Text = 2,
    Crosshair = 3,
    Grab = 4,
    Grabbing = 5,
    Move = 6,
    NotAllowed = 7,
    Wait = 8,
    Progress = 9,
    EwResize = 10,
    NsResize = 11,
    NeswResize = 12,
    NwseResize = 13,
    AllScroll = 14,
}

/// `HyprlithicGlassTier` ABI v1 (`AUTO=0, EXT_BG_EFFECT=1, SCREENCOPY=2, SOLID=3`).
/// Note: `GlassTier` already matches 1/2/3.

/// `HyprlithicShaderId` ABI v1 mirror.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ShaderId {
    #[default]
    LiquidLens = 0,
    FrostedEdge = 1,
    AreaDownsample = 2,
    TransCircle = 10,
    TransCirclePit = 11,
    TransCircleSelect = 12,
    TransCrt = 13,
    TransDissolve = 14,
    TransDoom = 15,
    TransGlitch = 16,
    TransMagic = 17,
    TransPeel = 18,
    TransPixelate = 19,
    TransRipple = 20,
    TransShatter = 21,
    TransStripes = 22,
    TransCrossfade = 23,
    VisAurora = 30,
    VisDots = 31,
    VisMirror = 32,
    VisRing = 33,
}

impl ShaderId {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "liquidLens" | "liquid_lens" => Some(Self::LiquidLens),
            "frostedEdge" | "frosted_edge" => Some(Self::FrostedEdge),
            "areaDownsample" | "area_downsample" => Some(Self::AreaDownsample),
            "circle" => Some(Self::TransCircle),
            "circlePit" => Some(Self::TransCirclePit),
            "circleSelect" => Some(Self::TransCircleSelect),
            "crt" => Some(Self::TransCrt),
            "dissolve" => Some(Self::TransDissolve),
            "Doom" | "doom" => Some(Self::TransDoom),
            "glitch" => Some(Self::TransGlitch),
            "magic" => Some(Self::TransMagic),
            "Peel" | "peel" => Some(Self::TransPeel),
            "pixelate" => Some(Self::TransPixelate),
            "ripple" => Some(Self::TransRipple),
            "shatter" => Some(Self::TransShatter),
            "stripes" => Some(Self::TransStripes),
            "transition" | "crossfade" => Some(Self::TransCrossfade),
            "aurora" => Some(Self::VisAurora),
            "dots" => Some(Self::VisDots),
            "mirror" => Some(Self::VisMirror),
            "ring" => Some(Self::VisRing),
            _ => None,
        }
    }
}

pub const MAX_VIS_BANDS: usize = 52;
pub const MAX_GRADIENT_STOPS: usize = 8;
pub const MAX_FONT_AXES: usize = 4;

pub const SCENE_FLAG_NONE: u32 = 0;
pub const SCENE_FLAG_FORCE_DAMAGE: u32 = 1 << 0;
pub const SCENE_FLAG_ANIMATING: u32 = 1 << 1;
pub const SCENE_FLAG_EMPTY_INPUT_MASK: u32 = 1 << 2;
pub const SCENE_FLAG_SOLID_BG: u32 = 1 << 3;

pub const TEXT_FLAG_NONE: u32 = 0;
pub const TEXT_FLAG_NO_HINTING: u32 = 1 << 0;
pub const TEXT_FLAG_COLOR_EMOJI: u32 = 1 << 1;
pub const TEXT_FLAG_TABULAR_NUMS: u32 = 1 << 2;
pub const TEXT_FLAG_MARKUP: u32 = 1 << 3;

pub const CMD_FLAG_NONE: u32 = 0;
pub const CMD_FLAG_ROUND_CAP: u32 = 1 << 0;
pub const CMD_FLAG_MASK_M3_SHAPE: u32 = 1 << 1;

/// `HyprlithicDrawCmdKind` ABI v1 mirror.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DrawCmdKind {
    #[default]
    None = 0,
    Rect = 1,
    TabFilletRect = 2,
    M3Shape = 3,
    ClipPush = 4,
    ClipPop = 5,
    TransformPush = 6,
    TransformPop = 7,
    Image = 8,
    Text = 9,
    GlassRegion = 10,
    ShaderQuad = 11,
    Shadow = 12,
    ProgressArc = 13,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CGlassRegion {
    pub bounds: Rect,
    pub params: GlassParams,
    pub tier_hint: i32,
    pub use_frosted_edge: i32,
    pub mask_rect_offset: u32,
    pub mask_rect_count: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CShaderParams {
    pub shader_id: i32,
    pub tex0: u32,
    pub tex1: u32,
    pub opacity: f32,
    pub progress: f32,
    pub time: f32,
    pub bass: f32,
    pub fade: f32,
    pub band_count: f32,
    pub has_cover: f32,
    pub aspect: [f32; 2],
    pub origin: [f32; 2],
    pub texel_step: [f32; 2],
    pub footprint: [f32; 2],
    pub color1: [f32; 4],
    pub color2: [f32; 4],
    pub color3: [f32; 4],
    pub bands: [f32; MAX_VIS_BANDS],
    pub peaks: [f32; MAX_VIS_BANDS],
    pub glass: GlassParams,
}

impl Default for CShaderParams {
    fn default() -> Self {
        Self {
            shader_id: 0,
            tex0: 0,
            tex1: 0,
            opacity: 1.0,
            progress: 0.0,
            time: 0.0,
            bass: 0.0,
            fade: 1.0,
            band_count: 0.0,
            has_cover: 0.0,
            aspect: [1.0, 1.0],
            origin: [0.5, 0.5],
            texel_step: [0.0; 2],
            footprint: [0.0; 2],
            color1: [0.0; 4],
            color2: [0.0; 4],
            color3: [0.0; 4],
            bands: [0.0; MAX_VIS_BANDS],
            peaks: [0.0; MAX_VIS_BANDS],
            glass: GlassParams::default(),
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CGradientStop {
    pub offset: f32,
    pub color: Color,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CGradient {
    pub kind: i32,
    pub start_x: f32,
    pub start_y: f32,
    pub end_x: f32,
    pub end_y: f32,
    pub radius: f32,
    pub stop_count: u32,
    pub stops: [CGradientStop; MAX_GRADIENT_STOPS],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CFontAxis {
    pub tag: [u8; 4],
    pub value: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CTextStyle {
    pub family: [u8; 64],
    pub pixel_size: f32,
    pub weight: i32,
    pub italic: i32,
    pub align: i32,
    pub valign: i32,
    pub ellipsize: i32,
    pub wrap: i32,
    pub bidi_dir: i32,
    pub line_height_mult: f32,
    pub letter_spacing: f32,
    pub color: Color,
    pub axis_count: u32,
    pub axes: [CFontAxis; MAX_FONT_AXES],
    pub flags: u32,
}

impl Default for CTextStyle {
    fn default() -> Self {
        Self {
            family: [0; 64],
            pixel_size: 14.0,
            weight: 450,
            italic: 0,
            align: 0,
            valign: 1,
            ellipsize: 0,
            wrap: 0,
            bidi_dir: 0,
            line_height_mult: 0.0,
            letter_spacing: 0.0,
            color: Color::WHITE,
            axis_count: 0,
            axes: [CFontAxis::default(); MAX_FONT_AXES],
            flags: 0,
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CDrawCmd {
    pub kind: i32,
    pub flags: u32,
    pub rect: Rect,
    pub radii: [f32; 4],
    pub superellipse_n: f32,
    pub flares: [f32; 2],
    pub hangs: [f32; 2],
    pub edge: f32,
    pub color: Color,
    pub border_color: Color,
    pub border_width: f32,
    pub opacity: f32,
    pub shape: i32,
    pub morph_target_shape: i32,
    pub morph_progress: f32,
    pub custom_sides: f32,
    pub rotation_rad: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub pivot_x: f32,
    pub pivot_y: f32,
    pub tx: f32,
    pub ty: f32,
    pub blur_radius: f32,
    pub spread: f32,
    pub arc_start_rad: f32,
    pub arc_sweep_rad: f32,
    pub uv_rect: [f32; 4],
    pub texture_handle: u32,
    pub image_fit: i32,
    pub text_offset: u32,
    pub text_len: u32,
    pub style_index: u32,
    pub gradient_index: u32,
    pub ref_index: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct CSceneBatch {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub flags: u32,
    pub clear_color: Color,
    pub scene_hash: u64,
    pub cmds: *const CDrawCmd,
    pub cmd_count: u32,
    pub text_data: *const c_char,
    pub text_len: u32,
    pub text_styles: *const CTextStyle,
    pub text_style_count: u32,
    pub gradients: *const CGradient,
    pub gradient_count: u32,
    pub glass_regions: *const CGlassRegion,
    pub glass_region_count: u32,
    pub glass_mask_rects: *const IntRect,
    pub glass_mask_rect_count: u32,
    pub shaders: *const CShaderParams,
    pub shader_count: u32,
    pub input_regions: *const IntRect,
    pub input_region_count: i32,
    pub damage_rects: *const IntRect,
    pub damage_rect_count: u32,
}

/// `HyprlithicEvent` ABI v1 mirror (all 25 Wayland/xkb/DnD/lock event types).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct CEvent {
    pub event_type: i32,
    pub surface_id: u32,
    pub output_id: u32,
    pub serial: u32,
    pub time_ms: u32,
    pub x: f64,
    pub y: f64,
    pub axis_dx: f64,
    pub axis_dy: f64,
    pub axis_discrete_x: i32,
    pub axis_discrete_y: i32,
    pub axis_value120_x: i32,
    pub axis_value120_y: i32,
    pub button: u32,
    pub touch_id: i32,
    pub key_code: u32,
    pub keysym: u32,
    pub pressed: u32,
    pub repeat: u32,
    pub modifiers: u32,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub offer_id: u64,
    pub utf8: [u8; 16],
    pub mime_types: [u8; 256],
}

/// Straight-alpha sRGB color in `[0.0, 1.0]`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const TRANSPARENT: Self = Self::rgba(0.0, 0.0, 0.0, 0.0);
    pub const BLACK: Self = Self::rgb(0.0, 0.0, 0.0);
    pub const WHITE: Self = Self::rgb(1.0, 1.0, 1.0);

    #[inline]
    pub const fn rgb(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b, a: 1.0 }
    }

    #[inline]
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// Parse `#RGB`, `#RGBA`, `#RRGGBB`, or `#RRGGBBAA` hex color strings.
    pub fn from_hex(hex: &str) -> Option<Self> {
        let s = hex.strip_prefix('#').unwrap_or(hex);
        let parse_byte = |pair: &str| u8::from_str_radix(pair, 16).ok().map(|v| v as f32 / 255.0);
        let parse_nibble = |ch: u8| {
            let s = [ch, ch];
            let pair = std::str::from_utf8(&s).ok()?;
            parse_byte(pair)
        };
        let b = s.as_bytes();
        match b.len() {
            3 => Some(Self::rgb(parse_nibble(b[0])?, parse_nibble(b[1])?, parse_nibble(b[2])?)),
            4 => Some(Self::rgba(
                parse_nibble(b[0])?,
                parse_nibble(b[1])?,
                parse_nibble(b[2])?,
                parse_nibble(b[3])?,
            )),
            6 => Some(Self::rgb(
                parse_byte(&s[0..2])?,
                parse_byte(&s[2..4])?,
                parse_byte(&s[4..6])?,
            )),
            8 => Some(Self::rgba(
                parse_byte(&s[0..2])?,
                parse_byte(&s[2..4])?,
                parse_byte(&s[4..6])?,
                parse_byte(&s[6..8])?,
            )),
            _ => None,
        }
    }

    /// Matches QML `ColorUtils.mix(c1, c2, pct)`: `pct * c1 + (1 - pct) * c2`.
    #[inline]
    pub fn mix(c1: Self, c2: Self, pct: f32) -> Self {
        let p = pct.clamp(0.0, 1.0);
        let q = 1.0 - p;
        Self {
            r: (p * c1.r + q * c2.r).clamp(0.0, 1.0),
            g: (p * c1.g + q * c2.g).clamp(0.0, 1.0),
            b: (p * c1.b + q * c2.b).clamp(0.0, 1.0),
            a: (p * c1.a + q * c2.a).clamp(0.0, 1.0),
        }
    }

    /// Matches QML `ColorUtils.transparentize(c, pct)`: `alpha = clamp01(c.a * (1 - pct))`.
    #[inline]
    pub fn transparentize(self, pct: f32) -> Self {
        Self {
            a: (self.a * (1.0 - pct)).clamp(0.0, 1.0),
            ..self
        }
    }

    /// Matches QML `ColorUtils.solveOverlayColor(base, target, overlayOpacity)`.
    #[inline]
    pub fn solve_overlay(base: Self, target: Self, overlay_opacity: f32) -> Self {
        let a = overlay_opacity.clamp(1e-4, 1.0);
        let inv = 1.0 - a;
        Self {
            r: ((target.r - base.r * inv) / a).clamp(0.0, 1.0),
            g: ((target.g - base.g * inv) / a).clamp(0.0, 1.0),
            b: ((target.b - base.b * inv) / a).clamp(0.0, 1.0),
            a,
        }
    }

    #[inline]
    pub fn with_alpha(self, alpha: f32) -> Self {
        Self {
            a: alpha.clamp(0.0, 1.0),
            ..self
        }
    }

    #[inline]
    pub fn rgb_array(self) -> [f32; 3] {
        [self.r, self.g, self.b]
    }

    #[inline]
    pub fn rgba_array(self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }

    /// ITU-R BT.709 relative luminance estimate on sRGB channels (matching `hyprlithic-theme`).
    #[inline]
    pub fn luminance_bt709(self) -> f32 {
        0.2126 * self.r + 0.7152 * self.g + 0.0722 * self.b
    }

    /// Format as lowercase `#rrggbb` (or `#rrggbbaa` when `a < 1.0`).
    pub fn to_hex(self) -> String {
        let to_u8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        if self.a < 0.999 {
            format!(
                "#{:02x}{:02x}{:02x}{:02x}",
                to_u8(self.r),
                to_u8(self.g),
                to_u8(self.b),
                to_u8(self.a)
            )
        } else {
            format!("#{:02x}{:02x}{:02x}", to_u8(self.r), to_u8(self.g), to_u8(self.b))
        }
    }

    /// Approximate equality within epsilon.
    pub fn approx_eq(self, other: Self, eps: f32) -> bool {
        (self.r - other.r).abs() <= eps
            && (self.g - other.g).abs() <= eps
            && (self.b - other.b).abs() <= eps
            && (self.a - other.a).abs() <= eps
    }
}

/// Text measure request bridged to Pango/Cairo/HarfBuzz (or mock in tests).
#[derive(Debug, Clone, PartialEq)]
pub struct TextMeasureRequest {
    pub text: String,
    pub font_family: String,
    pub font_size: f32,
    pub weight: u16,
    pub width_axis: f32,
    pub fill_axis: Option<f32>,
    pub opsz_axis: Option<f32>,
    pub max_width: Option<f32>,
    pub tabular_nums: bool,
}

impl TextMeasureRequest {
    pub fn new(text: impl Into<String>, font_family: impl Into<String>, font_size: f32) -> Self {
        Self {
            text: text.into(),
            font_family: font_family.into(),
            font_size,
            weight: 450,
            width_axis: 100.0,
            fill_axis: None,
            opsz_axis: None,
            max_width: None,
            tabular_nums: false,
        }
    }

    /// Format Pango font description string for `hyprlithic_renderer_measure_text`.
    pub fn to_pango_desc(&self) -> String {
        let mut desc = format!("{} {} {}", self.font_family, self.weight, self.font_size);
        let mut axes = Vec::new();
        if (self.width_axis - 100.0).abs() > 0.01 {
            axes.push(format!("wdth={}", self.width_axis));
        }
        if let Some(fill) = self.fill_axis {
            axes.push(format!("FILL={fill}"));
        }
        if let Some(opsz) = self.opsz_axis {
            axes.push(format!("opsz={opsz}"));
        }
        if !axes.is_empty() {
            desc.push(' ');
            desc.push_str(&format!("@{}", axes.join(",")));
        }
        desc
    }
}

/// All 35 M3 Expressive shapes matching `MaterialShape.qml`'s `enum Shape`.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum M3ShapeId {
    #[default]
    Circle = 0,
    Square = 1,
    Slanted = 2,
    Arch = 3,
    Fan = 4,
    Arrow = 5,
    SemiCircle = 6,
    Oval = 7,
    Pill = 8,
    Triangle = 9,
    Diamond = 10,
    ClamShell = 11,
    Pentagon = 12,
    Gem = 13,
    Sunny = 14,
    VerySunny = 15,
    Cookie4Sided = 16,
    Cookie6Sided = 17,
    Cookie7Sided = 18,
    Cookie9Sided = 19,
    Cookie12Sided = 20,
    Ghostish = 21,
    Clover4Leaf = 22,
    Clover8Leaf = 23,
    Burst = 24,
    SoftBurst = 25,
    Boom = 26,
    SoftBoom = 27,
    Flower = 28,
    Puffy = 29,
    PuffyDiamond = 30,
    PixelCircle = 31,
    PixelTriangle = 32,
    Bun = 33,
    Heart = 34,
}
