//! Core geometry, color, animation, scene node, and interaction primitives for the native top bar.

#![allow(dead_code)]

use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn center_x(self) -> f32 {
        self.x + self.w * 0.5
    }

    pub fn center_y(self) -> f32 {
        self.y + self.h * 0.5
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        self.w > 0.0
            && self.h > 0.0
            && px >= self.x
            && px <= self.x + self.w
            && py >= self.y
            && py <= self.y + self.h
    }

    pub fn inset(self, left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            x: self.x + left,
            y: self.y + top,
            w: (self.w - left - right).max(0.0),
            h: (self.h - top - bottom).max(0.0),
        }
    }

    pub fn expand(self, left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            x: self.x - left,
            y: self.y - top,
            w: (self.w + left + right).max(0.0),
            h: (self.h + top + bottom).max(0.0),
        }
    }

    pub fn clamped_to_bounds(self, bw: f32, bh: f32) -> Self {
        let x = self.x.max(0.0).min(bw);
        let y = self.y.max(0.0).min(bh);
        let w = (self.x + self.w).min(bw) - x;
        let h = (self.y + self.h).min(bh) - y;
        Self {
            x,
            y,
            w: w.max(0.0),
            h: h.max(0.0),
        }
    }
}

/// Per-corner radii in CSS/QML order: TL, TR, BR, BL.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Corners {
    pub tl: f32,
    pub tr: f32,
    pub br: f32,
    pub bl: f32,
}

impl Corners {
    pub const ZERO: Self = Self {
        tl: 0.0,
        tr: 0.0,
        br: 0.0,
        bl: 0.0,
    };

    pub const fn all(r: f32) -> Self {
        Self {
            tl: r,
            tr: r,
            br: r,
            bl: r,
        }
    }

    pub const fn new(tl: f32, tr: f32, br: f32, bl: f32) -> Self {
        Self { tl, tr, br, bl }
    }

    pub const fn to_array(self) -> [f32; 4] {
        [self.tl, self.tr, self.br, self.bl]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Edge {
    #[default]
    Top = 0,
    Bottom = 1,
    Left = 2,
    Right = 3,
}

impl Edge {
    pub const fn as_shader_float(self) -> f32 {
        match self {
            Edge::Top => 0.0,
            Edge::Bottom => 1.0,
            Edge::Left => 2.0,
            Edge::Right => 3.0,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Edge::Top => "top",
            Edge::Bottom => "bottom",
            Edge::Left => "left",
            Edge::Right => "right",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const TRANSPARENT: Self = Self::new(0.0, 0.0, 0.0, 0.0);
    pub const BLACK: Self = Self::new(0.0, 0.0, 0.0, 1.0);
    pub const WHITE: Self = Self::new(1.0, 1.0, 1.0, 1.0);

    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub fn from_hex(hex: &str) -> Option<Self> {
        let h = hex.trim().trim_start_matches('#');
        match h.len() {
            6 => {
                let r = u8::from_str_radix(&h[0..2], 16).ok()?;
                let g = u8::from_str_radix(&h[2..4], 16).ok()?;
                let b = u8::from_str_radix(&h[4..6], 16).ok()?;
                Some(Self::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0))
            }
            8 => {
                let a = u8::from_str_radix(&h[0..2], 16).ok()?;
                let r = u8::from_str_radix(&h[2..4], 16).ok()?;
                let g = u8::from_str_radix(&h[4..6], 16).ok()?;
                let b = u8::from_str_radix(&h[6..8], 16).ok()?;
                Some(Self::new(
                    r as f32 / 255.0,
                    g as f32 / 255.0,
                    b as f32 / 255.0,
                    a as f32 / 255.0,
                ))
            }
            _ => None,
        }
    }

    pub fn with_alpha(self, alpha: f32) -> Self {
        Self {
            a: clamp01(alpha),
            ..self
        }
    }

    pub const fn to_array(self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }
}

pub fn clamp01(v: f32) -> f32 {
    if v.is_nan() {
        0.0
    } else {
        v.clamp(0.0, 1.0)
    }
}

/// `ColorUtils.mix(c1, c2, pct)`: `pct * c1 + (1 - pct) * c2`.
pub fn mix_color(c1: Rgba, c2: Rgba, pct: f32) -> Rgba {
    let p = clamp01(pct);
    let q = 1.0 - p;
    Rgba::new(
        c1.r * p + c2.r * q,
        c1.g * p + c2.g * q,
        c1.b * p + c2.b * q,
        c1.a * p + c2.a * q,
    )
}

/// `ColorUtils.transparentize(c, pct)`: `alpha = clamp01(c.a * (1 - pct))`.
pub fn transparentize(c: Rgba, pct: f32) -> Rgba {
    Rgba::new(c.r, c.g, c.b, clamp01(c.a * (1.0 - pct)))
}

/// `ColorUtils.solveOverlayColor(base, target, overlayOpacity)`.
pub fn solve_overlay_color(base: Rgba, target: Rgba, overlay_opacity: f32) -> Rgba {
    let a = overlay_opacity.max(0.001).min(1.0);
    Rgba::new(
        clamp01((target.r - base.r * (1.0 - a)) / a),
        clamp01((target.g - base.g * (1.0 - a)) / a),
        clamp01((target.b - base.b * (1.0 - a)) / a),
        a,
    )
}

/// `Appearance.softenForOled(c)`.
pub fn soften_for_oled(c: Rgba, oled: bool) -> Rgba {
    if oled {
        transparentize(mix_color(c, Rgba::BLACK, 0.85), 0.2)
    } else {
        c
    }
}

/// Glass compositing tier ordered from lowest overhead / best native blur to solid fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GlassTier {
    /// Tier 1: Compositor `ext-background-effect-v1` (or `hyprlithic-glass` plugin) blur region.
    Tier1ExtBackgroundEffect,
    /// Tier 2: Client-side `wlr-screencopy-unstable-v1` + `liquidLens.frag` refraction fallback.
    #[default]
    Tier2LiquidLensScreencopy,
    /// Tier 3: Solid tinted surface (glass disabled or unsupported).
    Tier3Solid,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlassFillets {
    pub flare_left: f32,
    pub flare_right: f32,
    pub hang_left: f32,
    pub hang_right: f32,
    pub edge: Edge,
}

impl Default for GlassFillets {
    fn default() -> Self {
        Self {
            flare_left: 0.0,
            flare_right: 0.0,
            hang_left: 0.0,
            hang_right: 0.0,
            edge: Edge::Top,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlassParams {
    pub tier: GlassTier,
    pub radii: Corners,
    pub wash: Rgba,
    pub opacity: f32,
    pub rim_width: f32,
    pub pull: f32,
    pub split: f32,
    pub haze: f32,
    pub vividness: f32,
    pub sheen: f32,
    pub fillets: GlassFillets,
}

impl Default for GlassParams {
    fn default() -> Self {
        Self {
            tier: GlassTier::Tier2LiquidLensScreencopy,
            radii: Corners::ZERO,
            wash: Rgba::new(0.08, 0.075, 0.075, 0.04),
            opacity: 1.0,
            rim_width: 18.0,
            pull: 32.0,
            split: 0.08,
            haze: 2.0,
            vividness: 1.35,
            sheen: 0.78,
            fillets: GlassFillets::default(),
        }
    }
}

/// All 35 Material 3 Expressive shapes matching `MaterialShape.qml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MaterialShapeKind {
    Circle,
    Square,
    Slanted,
    Arch,
    Fan,
    Arrow,
    SemiCircle,
    Oval,
    Pill,
    Triangle,
    Diamond,
    ClamShell,
    Pentagon,
    Gem,
    Sunny,
    VerySunny,
    Cookie4Sided,
    Cookie6Sided,
    Cookie7Sided,
    Cookie9Sided,
    Cookie12Sided,
    Ghostish,
    Clover4Leaf,
    Clover8Leaf,
    Burst,
    SoftBurst,
    Boom,
    SoftBoom,
    Flower,
    Puffy,
    PuffyDiamond,
    PixelCircle,
    PixelTriangle,
    Bun,
    Heart,
}

impl MaterialShapeKind {
    pub const fn cookie_for_sides(sides: u32) -> Self {
        match sides {
            0 | 1 => Self::Circle,
            4 => Self::Cookie4Sided,
            6 => Self::Cookie6Sided,
            7 => Self::Cookie7Sided,
            9 => Self::Cookie9Sided,
            12 => Self::Cookie12Sided,
            _ => Self::Cookie12Sided,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextStyle {
    pub family: String,
    pub size_px: f32,
    pub weight: u16,
    pub color: Rgba,
    pub letter_spacing: f32,
    pub tabular_nums: bool,
    pub align: TextAlign,
    pub max_lines: u8,
    pub elide_right: bool,
    /// Optional variable font axes (e.g. `("wght", 450.0)`, `("wdth", 100.0)`).
    pub variable_axes: Vec<(&'static str, f32)>,
}

impl TextStyle {
    pub fn body(family: impl Into<String>, size_px: f32, color: Rgba) -> Self {
        Self {
            family: family.into(),
            size_px,
            weight: 450,
            color,
            letter_spacing: 0.0,
            tabular_nums: false,
            align: TextAlign::Left,
            max_lines: 1,
            elide_right: false,
            variable_axes: vec![("wght", 450.0), ("wdth", 100.0)],
        }
    }

    pub fn numeric(mut self) -> Self {
        self.tabular_nums = true;
        self
    }

    pub fn weight(mut self, w: u16) -> Self {
        self.weight = w;
        self.variable_axes = vec![("wght", w as f32)];
        self
    }

    pub fn align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }

    pub fn elide(mut self) -> Self {
        self.elide_right = true;
        self
    }

    pub fn letter_spacing(mut self, ls: f32) -> Self {
        self.letter_spacing = ls;
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct IconSpec {
    pub glyph: String,
    pub size_px: f32,
    pub fill: f32,
    pub color: Rgba,
    pub rotation_deg: f32,
}

impl IconSpec {
    pub fn new(glyph: impl Into<String>, size_px: f32, fill: f32, color: Rgba) -> Self {
        let resolved_fill = if fill >= 0.5 { 1.0 } else { 0.0 };
        Self {
            glyph: glyph.into(),
            size_px,
            fill: resolved_fill,
            color,
            rotation_deg: 0.0,
        }
    }

    pub fn rotated(mut self, deg: f32) -> Self {
        self.rotation_deg = deg;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CornerFilletQuadrant {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Pure scene primitives produced by the bar and popups; maps 1:1 to `hyprlithic_render.h`.
#[derive(Debug, Clone, PartialEq)]
pub enum DrawNode {
    PushClip {
        rect: Rect,
        radii: Corners,
    },
    PopClip,
    PushOpacity {
        opacity: f32,
    },
    PopOpacity,
    GlassRect {
        rect: Rect,
        params: GlassParams,
    },
    RoundedRect {
        rect: Rect,
        radii: Corners,
        fill: Rgba,
        border_width: f32,
        border_color: Rgba,
    },
    ShadowRect {
        rect: Rect,
        radii: Corners,
        blur: f32,
        offset_y: f32,
        spread: f32,
        color: Rgba,
    },
    /// Concave quarter-circle fillet used by non-glass bar tabs and `tooltips.style: "morph"`.
    ConcaveFillet {
        rect: Rect,
        quadrant: CornerFilletQuadrant,
        color: Rgba,
        glass: bool,
    },
    MaterialShape {
        rect: Rect,
        shape: MaterialShapeKind,
        fill: Rgba,
        border_width: f32,
        border_color: Rgba,
    },
    Text {
        rect: Rect,
        text: String,
        style: TextStyle,
    },
    Icon {
        rect: Rect,
        spec: IconSpec,
    },
    Image {
        rect: Rect,
        source: String,
        radii: Corners,
        monochrome: bool,
        tint: Option<Rgba>,
    },
    ProgressBar {
        rect: Rect,
        value: f32,
        fill: Rgba,
        track: Rgba,
        radius: f32,
    },
    ProgressRing {
        center: Vec2,
        diameter: f32,
        line_width: f32,
        value: f32,
        fill: Rgba,
        track: Rgba,
        filled_sector: bool,
    },
    Waveform {
        rect: Rect,
        points: Vec<f32>,
        color: Rgba,
        smoothing: u8,
    },
    VisualizerBars {
        rect: Rect,
        levels: Vec<f32>,
        dot_size: f32,
        dot_spacing: f32,
        color: Rgba,
        opacity: f32,
        mirrored: bool,
    },
}

/// Exact M3 Expressive cubic-bezier curves from `Appearance.qml`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EasingCurve {
    Linear,
    ExpressiveFastSpatial,
    ExpressiveDefaultSpatial,
    ExpressiveSlowSpatial,
    ExpressiveEffects,
    Emphasized,
    EmphasizedAccel,
    EmphasizedDecel,
    Standard,
    StandardAccel,
    StandardDecel,
    OutQuad,
    OutCubic,
    OutBack(f32),
}

fn cubic_bezier_1d(t: f32, p0: f32, p1: f32, p2: f32, p3: f32) -> f32 {
    let u = 1.0 - t;
    u * u * u * p0 + 3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t * p3
}

fn eval_single_cubic_bezier(x: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let target = clamp01(x);
    let mut lo = 0.0f32;
    let mut hi = 1.0f32;
    for _ in 0..16 {
        let mid = 0.5 * (lo + hi);
        if cubic_bezier_1d(mid, 0.0, x1, x2, 1.0) < target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let t = 0.5 * (lo + hi);
    cubic_bezier_1d(t, 0.0, y1, y2, 1.0)
}

impl EasingCurve {
    pub fn sample(self, x: f32) -> f32 {
        let t = clamp01(x);
        match self {
            EasingCurve::Linear => t,
            EasingCurve::ExpressiveFastSpatial => eval_single_cubic_bezier(t, 0.42, 1.67, 0.21, 0.90),
            EasingCurve::ExpressiveDefaultSpatial => eval_single_cubic_bezier(t, 0.38, 1.21, 0.22, 1.00),
            EasingCurve::ExpressiveSlowSpatial => eval_single_cubic_bezier(t, 0.39, 1.29, 0.35, 0.98),
            EasingCurve::ExpressiveEffects => eval_single_cubic_bezier(t, 0.34, 0.80, 0.34, 1.00),
            EasingCurve::Emphasized => {
                let split_x = 1.0 / 6.0;
                if t <= split_x {
                    let seg = t / split_x;
                    eval_single_cubic_bezier(seg, 0.05 / split_x, 0.0, (2.0 / 15.0) / split_x, 0.06 / 0.4) * 0.4
                } else {
                    let span_x = 1.0 - split_x;
                    let seg = (t - split_x) / span_x;
                    let y = eval_single_cubic_bezier(
                        seg,
                        (5.0 / 24.0 - split_x) / span_x,
                        (0.82 - 0.4) / 0.6,
                        (0.25 - split_x) / span_x,
                        1.0,
                    );
                    0.4 + 0.6 * y
                }
            }
            EasingCurve::EmphasizedAccel => eval_single_cubic_bezier(t, 0.30, 0.00, 0.80, 0.15),
            EasingCurve::EmphasizedDecel => eval_single_cubic_bezier(t, 0.05, 0.70, 0.10, 1.00),
            EasingCurve::Standard => eval_single_cubic_bezier(t, 0.20, 0.00, 0.00, 1.00),
            EasingCurve::StandardAccel => eval_single_cubic_bezier(t, 0.30, 0.00, 1.00, 1.00),
            EasingCurve::StandardDecel => eval_single_cubic_bezier(t, 0.00, 0.00, 0.00, 1.00),
            EasingCurve::OutQuad => 1.0 - (1.0 - t) * (1.0 - t),
            EasingCurve::OutCubic => {
                let u = 1.0 - t;
                1.0 - u * u * u
            }
            EasingCurve::OutBack(s) => {
                let u = t - 1.0;
                1.0 + u * u * ((s + 1.0) * u + s)
            }
        }
    }
}

/// Settling scalar animation with zero idle wakeups once `settled` is true.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimatedScalar {
    pub from: f32,
    pub to: f32,
    pub current: f32,
    pub start_ms: u64,
    pub duration_ms: u64,
    pub curve: EasingCurve,
    pub settled: bool,
}

impl Default for AnimatedScalar {
    fn default() -> Self {
        Self::new_settled(0.0)
    }
}

impl AnimatedScalar {
    pub const fn new_settled(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            current: value,
            start_ms: 0,
            duration_ms: 0,
            curve: EasingCurve::Linear,
            settled: true,
        }
    }

    pub fn set_target(&mut self, target: f32, now_ms: u64, duration_ms: u64, curve: EasingCurve) {
        if (self.to - target).abs() < 0.01 {
            return;
        }
        self.from = self.current;
        self.to = target;
        self.start_ms = now_ms;
        self.duration_ms = duration_ms;
        self.curve = curve;
        self.settled = duration_ms == 0 || (self.from - self.to).abs() < 0.01;
        if self.settled {
            self.current = self.to;
        }
    }

    pub fn snap(&mut self, value: f32) {
        self.from = value;
        self.to = value;
        self.current = value;
        self.duration_ms = 0;
        self.settled = true;
    }

    pub fn tick(&mut self, now_ms: u64) -> f32 {
        if self.settled {
            return self.current;
        }
        let elapsed = now_ms.saturating_sub(self.start_ms);
        if elapsed >= self.duration_ms {
            self.current = self.to;
            self.settled = true;
            return self.current;
        }
        let p = elapsed as f32 / self.duration_ms as f32;
        let eased = self.curve.sample(p);
        self.current = self.from + (self.to - self.from) * eased;
        self.current
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeySym {
    Left,
    Right,
    Up,
    Down,
    Tab,
    BackTab,
    Enter,
    Space,
    Escape,
    Home,
    End,
    Char(char),
}

#[derive(Debug, Clone, PartialEq)]
pub enum BarInputEvent {
    PointerEnter { x: f32, y: f32 },
    PointerLeave,
    PointerMotion { x: f32, y: f32 },
    PointerButton {
        x: f32,
        y: f32,
        button: MouseButton,
        pressed: bool,
    },
    PointerLongPress {
        x: f32,
        y: f32,
        button: MouseButton,
    },
    PointerScroll {
        x: f32,
        y: f32,
        delta_x: f32,
        delta_y: f32,
    },
    KeyDown { key: KeySym },
    BackdropDismissClick,
    ActiveWorkspaceChanged(i32),
    SuperDownChanged(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PopupKind {
    Clock,
    Resources,
    NetworkSpeed,
    Battery,
    Bluetooth,
    AiUsage,
    Weather,
    SysTrayOverflow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UtilButtonKind {
    ScreenSnip,
    ColorPicker,
    ScreenRecord,
    KeyboardToggle,
    WallpaperToggle,
    MicToggle,
    DarkModeToggle,
    PerformanceProfileToggle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleSliderField {
    Radius,
    Padding,
    BorderWidth,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HitTarget {
    BarBackground,
    BarGroupStyleArea { widget_name: String, right_click_free: bool },
    LauncherButton,
    LeftSidebarButton,
    WorkspaceSlot { index: usize, workspace_id: i32 },
    WorkspacesArea,
    ClockWidget,
    ResourcesWidget,
    ResourcesReclaimButton,
    NetworkSpeedWidget,
    BatteryWidget,
    BluetoothWidget,
    SystemIconsArea,
    SystemIconsVolume,
    SysTrayOverflowButton,
    SysTrayItem { id: String },
    SysTrayMenuBack,
    SysTrayMenuPinToggle { id: String },
    SysTrayMenuEntry { entry_id: i32, has_submenu: bool },
    MediaWidget,
    MediaPlayPause,
    MediaPrevious,
    MediaNext,
    AiUsageWidget,
    WeatherWidget,
    UpdatesWidget,
    UtilButton(UtilButtonKind),
    LiveWallpaperWidget,
    AvatarWidget,
    AvatarOpenFolder,
    AvatarPreset { path: String },
    PowerButton,
    DynamicIslandPill,
    DynamicIslandNotifBody,
    DynamicIslandNotifUnread,
    DynamicIslandBadge { provider_id: String },
    DynamicIslandRecordingStop,
    DynamicIslandTimerToggle,
    DynamicIslandTimerStop,
    DynamicIslandMediaPrev,
    DynamicIslandMediaPlayPause,
    DynamicIslandMediaNext,
    DynamicIslandSessionAction { index: usize },
    StyleEditorColorSwatch { is_border: bool, role: String },
    StyleEditorSlider { field: StyleSliderField },
    StyleEditorReset,
    PopupDismissBackdrop,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HitRegion {
    pub rect: Rect,
    pub target: HitTarget,
    pub z: i32,
}

/// Typed actions emitted by `BarController` for the shell runtime to execute.
#[derive(Debug, Clone, PartialEq)]
pub enum BarAction {
    ToggleOverview,
    ToggleSidebarLeft,
    ToggleSidebarRight,
    ToggleSessionScreen,
    ToggleOsk,
    ToggleWallpaperSelector,
    ToggleMediaControls,
    ToggleLiveWallpaper,
    OpenWallpaperPicker,
    SwitchWorkspace(i32),
    SwitchWorkspaceRelative(i32),
    AdjustVolumeSteps(i32),
    ToggleMicMute,
    StartScreenSnip,
    StartColorPicker,
    ToggleScreenRecord,
    SetDarkMode(bool),
    CyclePowerProfile,
    OpenBluetoothDialog,
    RunSystemUpdate,
    RefreshUpdates,
    RefreshWeather,
    RunMemReclaim { force: bool, target: String },
    MediaPlayPause,
    MediaPrevious,
    MediaNext,
    FocusNotification(u32),
    SessionLock,
    SessionSuspend,
    SessionReboot,
    SessionPoweroff,
    TimerToggle(String),
    TimerReset(String),
    TrayActivate { id: String },
    TraySecondaryActivate { id: String },
    TrayMenuSelect { id: String, entry_id: i32 },
    TrayTogglePin { id: String },
    OpenAvatarFolder,
    SetAvatarPicture(String),
    SetWidgetStyle {
        mode: String,
        widget: String,
        key: String,
        value: Option<String>,
    },
    ResetWidgetStyle {
        mode: String,
        widget: String,
    },
    Notify {
        title: String,
        body: String,
    },
}

/// Coarse layout metadata per monitor passed into `BarController`.
#[derive(Debug, Clone, PartialEq)]
pub struct MonitorLayout {
    pub name: String,
    pub width: f32,
    pub height: f32,
    pub scale: f32,
    pub has_fullscreen: bool,
    pub has_special_open: bool,
    pub frame_hovered: bool,
}

impl Default for MonitorLayout {
    fn default() -> Self {
        Self {
            name: "eDP-1".to_string(),
            width: 1920.0,
            height: 1080.0,
            scale: 1.0,
            has_fullscreen: false,
            has_special_open: false,
            frame_hovered: false,
        }
    }
}

/// Simple deterministic text-width estimator when no Pango measurement callback is injected.
pub fn estimate_text_width(text: &str, font_px: f32, letter_spacing: f32) -> f32 {
    let chars = text.chars().count();
    if chars == 0 {
        return 0.0;
    }
    let avg = font_px * 0.56;
    chars as f32 * avg + (chars.saturating_sub(1) as f32) * letter_spacing
}

/// Format bytes with optional suffix (e.g. `"/s"` or `""`), matching `NetworkSpeedPopup.qml`.
pub fn format_bytes(bytes: f64, suffix: &str) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut val = bytes.max(0.0);
    if !val.is_finite() {
        val = 0.0;
    }
    let mut idx = 0usize;
    while val >= 1024.0 && idx < UNITS.len() - 1 {
        val /= 1024.0;
        idx += 1;
    }
    if idx > 0 && val < 100.0 {
        format!("{val:.1} {}{suffix}", UNITS[idx])
    } else {
        format!("{val:.0} {}{suffix}", UNITS[idx])
    }
}

/// Format rate matching `NetworkSpeed.qml`: compact uses `["B","K","M","G"]` with no space.
pub fn format_rate(bytes_per_sec: f64, compact: bool) -> String {
    let units = if compact {
        ["B", "K", "M", "G"]
    } else {
        ["B/s", "KB/s", "MB/s", "GB/s"]
    };
    let mut val = bytes_per_sec.max(0.0);
    if !val.is_finite() {
        val = 0.0;
    }
    let mut idx = 0usize;
    while val >= 1024.0 && idx < units.len() - 1 {
        val /= 1024.0;
        idx += 1;
    }
    let precision = usize::from(idx > 0 && val < 100.0);
    let sep = if compact { "" } else { " " };
    format!("{val:.precision$}{sep}{}", units[idx])
}

/// Format duration as `Xh Ym` or `Ym` matching `ResourcesPopup.qml`.
pub fn format_duration_hm(seconds: u64) -> String {
    if seconds == 0 {
        return String::new();
    }
    let h = seconds / 3600;
    let m = ((seconds % 3600) as f64 / 60.0).round() as u64;
    if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{m}m")
    }
}

/// Format duration with comma `Xh, Ym` matching `BatteryPopup.qml`.
pub fn format_duration_hm_comma(seconds: u64) -> String {
    let h = seconds / 3600;
    let m = (seconds % 3600) / 60;
    if h > 0 {
        format!("{h}h, {m}m")
    } else {
        format!("{m}m")
    }
}

/// Format elapsed seconds as `MM:SS` matching `DynamicIsland.qml` & `UtilButtons.qml`.
pub fn format_duration_mmss(seconds: u64) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

/// Format token count matching `AiUsagePopup.qml`.
pub fn format_tokens(count: u64) -> String {
    if count >= 1_000_000 {
        format!("{:.1}M", count as f64 / 1_000_000.0)
    } else if count >= 1_000 {
        format!("{}k", (count as f64 / 1_000.0).round() as u64)
    } else {
        count.to_string()
    }
}

/// Format KB as GB with 1 decimal matching `ResourcesPopup.qml`.
pub fn format_kb_as_gb(kb: u64) -> String {
    format!("{:.1} GB", kb as f64 / (1024.0 * 1024.0))
}

pub type ColorMap = HashMap<String, Rgba>;
