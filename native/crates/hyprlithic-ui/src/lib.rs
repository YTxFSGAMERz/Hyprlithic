//! Pure headless retained-mode UI engine for Hyprlithic native Wayland shell.
//!
//! Zero raw OpenGL and zero external crate dependencies; bridges cleanly to `render-core`
//! via `#[repr(C)]` POD types in [`ffi`].

pub mod batch;
pub mod ffi;
pub mod input;
pub mod layout;
pub mod motion;
pub mod scene;
pub mod theme;
pub mod widgets;

pub use batch::{RenderBatchOwned, scene_to_render_batch};
pub use ffi::{
    AnchorMask, CDrawCmd, CEvent, CFontAxis, CGlassRegion, CGradient, CGradientStop, CSceneBatch,
    CShaderParams, CTextStyle, CMD_FLAG_MASK_M3_SHAPE, CMD_FLAG_NONE, CMD_FLAG_ROUND_CAP, Color,
    CursorShape, DrawCmdKind, Edge, GlassParams, GlassTier, IntRect, LayerConfig, LayerLevel,
    M3ShapeId, MAX_FONT_AXES, MAX_GRADIENT_STOPS, MAX_VIS_BANDS, Point, RawInputEvent, Rect,
    SCENE_FLAG_ANIMATING, SCENE_FLAG_EMPTY_INPUT_MASK, SCENE_FLAG_FORCE_DAMAGE, SCENE_FLAG_NONE,
    SCENE_FLAG_SOLID_BG, ShaderId, TEXT_FLAG_COLOR_EMOJI, TEXT_FLAG_MARKUP, TEXT_FLAG_NO_HINTING,
    TEXT_FLAG_NONE, TEXT_FLAG_TABULAR_NUMS, TextMeasureRequest, ThemeColors,
};
pub use input::{
    FilletSpec, FocusManager, HitResult, InputEvent, InteractionTracker, Modifiers, MorphGeometry,
    PointerButton, RippleState, ScrollInertia, StyledTooltipState, TextInputState, UiAction,
    hit_test, keysym,
};
pub use layout::{
    AlignItems, Anchor, CallbackTextMeasurer, Constraints, Dim, Edges, FlexDirection, FlexStyle,
    FlexWrap, GridStyle, JustifyContent, LayoutKind, LayoutNode, LayoutStyle, LayoutTree,
    MockTextMeasurer, ScrollViewport, Size, TextMeasurer, compute_layout, measure_node,
};
pub use motion::{
    BezierSegment, ColorTween, CubicBezier, EasingCurve, MotionPreset, ScalarTween, SettleTracker,
    Spring, SpringParams,
};
pub use scene::{
    BlendMode, ClipRect, ConcaveFillets, CornerRadii, GlassRegion, Gradient, GradientStop, HitMeta,
    ImageFit, NodeId, Primitive, Scene, SceneBuilder, SceneNode, TextAlign, Transform2D,
    VerticalAlign, ZLayer,
};
pub use theme::{
    AppearanceRounding, AppearanceSizes, AppearanceTokens, BorderlessMode, CornerStyle,
    DerivedColors, FontTokens, GlassConfig, M3Colors, ThemeMode, TooltipStyle, TransparencyConfig,
    UiBackground, auto_background_transparency,
};
pub use widgets::{
    BarGroup, MaterialCookie, MaterialShape, MaterialSymbol, ProgressRing, RippleButton, Slider,
    SplitHugTab, SplitHugTabs, StyledPopup, Toggle, TooltipMorph, WidgetStyleOverride,
    state_opacity,
};
