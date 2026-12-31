#ifndef HYPRLITHIC_RENDER_H
#define HYPRLITHIC_RENDER_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* --------------------------------------------------------------------------
 * Opaque handles
 * -------------------------------------------------------------------------- */

typedef struct HyprlithicRenderer HyprlithicRenderer;
typedef struct HyprlithicLayerWindow HyprlithicLayerWindow;
typedef struct HyprlithicContext HyprlithicContext;
typedef struct HyprlithicSurface HyprlithicSurface;
typedef struct HyprlithicSessionLock HyprlithicSessionLock;

/* --------------------------------------------------------------------------
 * Core geometry & color POD types (zero-copy C ABI)
 * -------------------------------------------------------------------------- */

typedef struct HyprlithicRect {
    int32_t x;
    int32_t y;
    int32_t w;
    int32_t h;
} HyprlithicRect;

typedef struct HyprlithicRectF {
    float x;
    float y;
    float w;
    float h;
} HyprlithicRectF;

typedef struct HyprlithicColor {
    float r;
    float g;
    float b;
    float a;
} HyprlithicColor;

typedef struct HyprlithicGpuInfo {
    char vendor[128];
    char renderer[256];
    char gl_version[128];
    char render_node[64];
    int32_t is_amd_igpu;
    int32_t is_nvidia;
    int32_t is_software;
} HyprlithicGpuInfo;

/* --------------------------------------------------------------------------
 * Glass & shader enums/params
 * -------------------------------------------------------------------------- */

typedef enum HyprlithicGlassTier {
    HYPRLITHIC_GLASS_TIER_AUTO = 0,
    HYPRLITHIC_GLASS_TIER_EXT_BG_EFFECT = 1, /* ext-background-effect-v1 compositor blur */
    HYPRLITHIC_GLASS_TIER_SCREENCOPY = 2,    /* wlr-screencopy + liquidLens GLES3 refraction */
    HYPRLITHIC_GLASS_TIER_SOLID = 3          /* solid/translucent tinted fallback */
} HyprlithicGlassTier;

typedef struct HyprlithicGlassParams {
    float radii[4];     /* TL, TR, BR, BL */
    float wash[4];      /* r, g, b, a */
    float opacity;
    float width;
    float height;
    float rim_width;
    float pull;
    float split;
    float haze;
    float vividness;
    float sheen;
    float flares[2];    /* left, right concave fillet radius (cornerStyle: 6 / morph tooltip) */
    float hangs[2];     /* left, right inner hang fillet radius */
    float edge;         /* 0=top, 1=bottom, 2=left, 3=right */
} HyprlithicGlassParams;

typedef struct HyprlithicGlassRegion {
    HyprlithicRectF bounds;
    HyprlithicGlassParams params;
    int32_t tier_hint;          /* HyprlithicGlassTier */
    int32_t use_frosted_edge;   /* 0=liquidLens (default), 1=frostedEdge */
    uint32_t mask_rect_offset;  /* optional multi-rect mask slice into batch->glass_mask_rects */
    uint32_t mask_rect_count;   /* 0 => use bounds rectangle */
} HyprlithicGlassRegion;

typedef enum HyprlithicShaderId {
    HYPRLITHIC_SHADER_LIQUID_LENS = 0,
    HYPRLITHIC_SHADER_FROSTED_EDGE = 1,
    HYPRLITHIC_SHADER_AREA_DOWNSAMPLE = 2,

    HYPRLITHIC_SHADER_TRANS_CIRCLE = 10,
    HYPRLITHIC_SHADER_TRANS_CIRCLE_PIT = 11,
    HYPRLITHIC_SHADER_TRANS_CIRCLE_SELECT = 12,
    HYPRLITHIC_SHADER_TRANS_CRT = 13,
    HYPRLITHIC_SHADER_TRANS_DISSOLVE = 14,
    HYPRLITHIC_SHADER_TRANS_DOOM = 15,
    HYPRLITHIC_SHADER_TRANS_GLITCH = 16,
    HYPRLITHIC_SHADER_TRANS_MAGIC = 17,
    HYPRLITHIC_SHADER_TRANS_PEEL = 18,
    HYPRLITHIC_SHADER_TRANS_PIXELATE = 19,
    HYPRLITHIC_SHADER_TRANS_RIPPLE = 20,
    HYPRLITHIC_SHADER_TRANS_SHATTER = 21,
    HYPRLITHIC_SHADER_TRANS_STRIPES = 22,
    HYPRLITHIC_SHADER_TRANS_CROSSFADE = 23,

    HYPRLITHIC_SHADER_VIS_AURORA = 30,
    HYPRLITHIC_SHADER_VIS_DOTS = 31,
    HYPRLITHIC_SHADER_VIS_MIRROR = 32,
    HYPRLITHIC_SHADER_VIS_RING = 33
} HyprlithicShaderId;

#define HYPRLITHIC_MAX_VIS_BANDS 52

typedef struct HyprlithicShaderParams {
    int32_t shader_id;          /* HyprlithicShaderId */
    uint32_t tex0;              /* fromImage / source / cover / backdrop handle */
    uint32_t tex1;              /* toImage handle (transitions) */
    float opacity;
    float progress;             /* transition 0..1 */
    float time;                 /* seconds */
    float bass;                 /* visualizer bass pulse */
    float fade;                 /* visualizer fade 0..1 */
    float band_count;           /* <= HYPRLITHIC_MAX_VIS_BANDS */
    float has_cover;            /* 0.0 or 1.0 */
    float aspect[2];            /* aspectRatio vec2 */
    float origin[2];            /* transition origin vec2 (0.5, 0.5 default) */
    float texel_step[2];        /* areaDownsample 1/srcSize */
    float footprint[2];         /* areaDownsample srcTexels/outPx */
    float color1[4];
    float color2[4];
    float color3[4];
    float bands[HYPRLITHIC_MAX_VIS_BANDS];
    float peaks[HYPRLITHIC_MAX_VIS_BANDS];
    HyprlithicGlassParams glass; /* populated when shader_id is LIQUID_LENS or FROSTED_EDGE */
} HyprlithicShaderParams;

/* --------------------------------------------------------------------------
 * Material 3 Expressive SDF shapes (35 shapes matching ShapeUtils.qml)
 * -------------------------------------------------------------------------- */

typedef enum HyprlithicM3Shape {
    HYPRLITHIC_M3_CIRCLE = 0,
    HYPRLITHIC_M3_SQUARE = 1,
    HYPRLITHIC_M3_SLANTED = 2,
    HYPRLITHIC_M3_ARCH = 3,
    HYPRLITHIC_M3_FAN = 4,
    HYPRLITHIC_M3_ARROW = 5,
    HYPRLITHIC_M3_SEMI_CIRCLE = 6,
    HYPRLITHIC_M3_OVAL = 7,
    HYPRLITHIC_M3_PILL = 8,
    HYPRLITHIC_M3_TRIANGLE = 9,
    HYPRLITHIC_M3_DIAMOND = 10,
    HYPRLITHIC_M3_CLAM_SHELL = 11,
    HYPRLITHIC_M3_PENTAGON = 12,
    HYPRLITHIC_M3_GEM = 13,
    HYPRLITHIC_M3_SUNNY = 14,
    HYPRLITHIC_M3_VERY_SUNNY = 15,
    HYPRLITHIC_M3_COOKIE_4_SIDED = 16,
    HYPRLITHIC_M3_COOKIE_6_SIDED = 17,
    HYPRLITHIC_M3_COOKIE_7_SIDED = 18,
    HYPRLITHIC_M3_COOKIE_9_SIDED = 19,
    HYPRLITHIC_M3_COOKIE_12_SIDED = 20,
    HYPRLITHIC_M3_GHOSTISH = 21,
    HYPRLITHIC_M3_CLOVER_4_LEAF = 22,
    HYPRLITHIC_M3_CLOVER_8_LEAF = 23,
    HYPRLITHIC_M3_BURST = 24,
    HYPRLITHIC_M3_SOFT_BURST = 25,
    HYPRLITHIC_M3_BOOM = 26,
    HYPRLITHIC_M3_SOFT_BOOM = 27,
    HYPRLITHIC_M3_FLOWER = 28,
    HYPRLITHIC_M3_PUFFY = 29,
    HYPRLITHIC_M3_PUFFY_DIAMOND = 30,
    HYPRLITHIC_M3_PIXEL_CIRCLE = 31,
    HYPRLITHIC_M3_PIXEL_TRIANGLE = 32,
    HYPRLITHIC_M3_BUN = 33,
    HYPRLITHIC_M3_HEART = 34,
    HYPRLITHIC_M3_SHAPE_COUNT = 35
} HyprlithicM3Shape;

/** Analytic SDF evaluation in normalized square space [-0.5, 0.5]^2 (negative inside).
 *  custom_sides > 0 overrides preset cookie/star lobe count when shape is a Cookie variant. */
float hyprlithic_m3_shape_sdf(int32_t shape, float px, float py, float custom_sides);
float hyprlithic_m3_shape_min_boundary_radius(int32_t shape);
float hyprlithic_tab_fillet_sdf(float px, float py, float w, float h,
                                const float radii[4],
                                const float flares[2],
                                const float hangs[2],
                                float edge);

/* --------------------------------------------------------------------------
 * Gradients
 * -------------------------------------------------------------------------- */

#define HYPRLITHIC_MAX_GRADIENT_STOPS 8

typedef enum HyprlithicGradientKind {
    HYPRLITHIC_GRADIENT_NONE = 0,
    HYPRLITHIC_GRADIENT_LINEAR = 1,
    HYPRLITHIC_GRADIENT_RADIAL = 2
} HyprlithicGradientKind;

typedef struct HyprlithicGradientStop {
    float offset; /* 0..1 */
    HyprlithicColor color;
} HyprlithicGradientStop;

typedef struct HyprlithicGradient {
    int32_t kind;              /* HyprlithicGradientKind */
    float start_x;             /* normalized 0..1 in bounds (linear start / radial center) */
    float start_y;
    float end_x;               /* linear end */
    float end_y;
    float radius;              /* radial radius normalized to min(w, h) */
    uint32_t stop_count;       /* <= HYPRLITHIC_MAX_GRADIENT_STOPS */
    HyprlithicGradientStop stops[HYPRLITHIC_MAX_GRADIENT_STOPS];
} HyprlithicGradient;

/* --------------------------------------------------------------------------
 * Pango / Cairo / HarfBuzz text engine
 * -------------------------------------------------------------------------- */

#define HYPRLITHIC_MAX_FONT_AXES 4

typedef enum HyprlithicTextAlign {
    HYPRLITHIC_TEXT_ALIGN_LEFT = 0,
    HYPRLITHIC_TEXT_ALIGN_CENTER = 1,
    HYPRLITHIC_TEXT_ALIGN_RIGHT = 2
} HyprlithicTextAlign;

typedef enum HyprlithicTextVAlign {
    HYPRLITHIC_TEXT_VALIGN_TOP = 0,
    HYPRLITHIC_TEXT_VALIGN_CENTER = 1,
    HYPRLITHIC_TEXT_VALIGN_BOTTOM = 2
} HyprlithicTextVAlign;

typedef enum HyprlithicTextEllipsize {
    HYPRLITHIC_TEXT_ELLIPSIZE_NONE = 0,
    HYPRLITHIC_TEXT_ELLIPSIZE_START = 1,
    HYPRLITHIC_TEXT_ELLIPSIZE_MIDDLE = 2,
    HYPRLITHIC_TEXT_ELLIPSIZE_END = 3
} HyprlithicTextEllipsize;

typedef enum HyprlithicTextWrap {
    HYPRLITHIC_TEXT_WRAP_NONE = 0,
    HYPRLITHIC_TEXT_WRAP_WORD = 1,
    HYPRLITHIC_TEXT_WRAP_CHAR = 2,
    HYPRLITHIC_TEXT_WRAP_WORD_CHAR = 3
} HyprlithicTextWrap;

typedef enum HyprlithicBidiDir {
    HYPRLITHIC_BIDI_AUTO = 0,
    HYPRLITHIC_BIDI_LTR = 1,
    HYPRLITHIC_BIDI_RTL = 2
} HyprlithicBidiDir;

enum HyprlithicTextFlags {
    HYPRLITHIC_TEXT_FLAG_NONE = 0,
    HYPRLITHIC_TEXT_FLAG_NO_HINTING = 1 << 0,
    HYPRLITHIC_TEXT_FLAG_COLOR_EMOJI = 1 << 1,
    HYPRLITHIC_TEXT_FLAG_TABULAR_NUMS = 1 << 2,
    HYPRLITHIC_TEXT_FLAG_MARKUP = 1 << 3
};

typedef struct HyprlithicFontAxis {
    char tag[4];  /* e.g. "wght", "wdth", "FILL", "opsz" */
    float value;
} HyprlithicFontAxis;

typedef struct HyprlithicTextStyle {
    char family[64];
    float pixel_size;
    int32_t weight;             /* 100..1000 (0 => 400 default) */
    int32_t italic;
    int32_t align;              /* HyprlithicTextAlign */
    int32_t valign;             /* HyprlithicTextVAlign */
    int32_t ellipsize;          /* HyprlithicTextEllipsize */
    int32_t wrap;               /* HyprlithicTextWrap */
    int32_t bidi_dir;           /* HyprlithicBidiDir */
    float line_height_mult;     /* 0 => font default */
    float letter_spacing;       /* px */
    HyprlithicColor color;
    uint32_t axis_count;        /* <= HYPRLITHIC_MAX_FONT_AXES */
    HyprlithicFontAxis axes[HYPRLITHIC_MAX_FONT_AXES];
    uint32_t flags;             /* HyprlithicTextFlags */
} HyprlithicTextStyle;

typedef struct HyprlithicTextMetrics {
    float width;
    float height;
    float ink_x;
    float ink_y;
    float ink_w;
    float ink_h;
    float ascent;
    float descent;
    float baseline;
    uint32_t line_count;
    int32_t truncated;
} HyprlithicTextMetrics;

/* --------------------------------------------------------------------------
 * Retained-mode scene commands (zero-copy flat POD arrays)
 * -------------------------------------------------------------------------- */

typedef enum HyprlithicDrawCmdKind {
    HYPRLITHIC_CMD_NONE = 0,
    HYPRLITHIC_CMD_RECT = 1,             /* rounded rect / superellipse + optional gradient/border */
    HYPRLITHIC_CMD_TAB_FILLET_RECT = 2,  /* concave flares/hangs tab (cornerStyle: 6 / morph tooltip) */
    HYPRLITHIC_CMD_M3_SHAPE = 3,         /* M3 Expressive SDF shape (+ optional morph target/cookie sides) */
    HYPRLITHIC_CMD_CLIP_PUSH = 4,        /* rounded/superellipse/M3 clip */
    HYPRLITHIC_CMD_CLIP_POP = 5,
    HYPRLITHIC_CMD_TRANSFORM_PUSH = 6,   /* translate/scale/rotate + pivot + group opacity */
    HYPRLITHIC_CMD_TRANSFORM_POP = 7,
    HYPRLITHIC_CMD_IMAGE = 8,            /* texture handle quad w/ radii/M3 mask/fit mode */
    HYPRLITHIC_CMD_TEXT = 9,             /* Pango/Cairo/HarfBuzz text referencing batch->text_data & styles */
    HYPRLITHIC_CMD_GLASS_REGION = 10,    /* glass backdrop region index into batch->glass_regions */
    HYPRLITHIC_CMD_SHADER_QUAD = 11,     /* custom shader index into batch->shaders */
    HYPRLITHIC_CMD_SHADOW = 12,          /* StyledRectangularShadow */
    HYPRLITHIC_CMD_PROGRESS_ARC = 13     /* circular arc/ring progress indicator */
} HyprlithicDrawCmdKind;

typedef enum HyprlithicImageFit {
    HYPRLITHIC_IMAGE_FIT_STRETCH = 0,
    HYPRLITHIC_IMAGE_FIT_CONTAIN = 1,
    HYPRLITHIC_IMAGE_FIT_COVER = 2
} HyprlithicImageFit;

enum HyprlithicCmdFlags {
    HYPRLITHIC_CMD_FLAG_NONE = 0,
    HYPRLITHIC_CMD_FLAG_ROUND_CAP = 1 << 0,
    HYPRLITHIC_CMD_FLAG_MASK_M3_SHAPE = 1 << 1
};

typedef struct HyprlithicDrawCmd {
    int32_t kind;               /* HyprlithicDrawCmdKind */
    uint32_t flags;             /* HyprlithicCmdFlags */
    HyprlithicRectF rect;       /* logical bounds */
    float radii[4];             /* TL, TR, BR, BL */
    float superellipse_n;       /* 0 or 2.0 => circular corner arc; 4.0..5.0 => squircle */
    float flares[2];            /* TAB_FILLET_RECT left/right concave flares */
    float hangs[2];             /* TAB_FILLET_RECT left/right inner hangs */
    float edge;                 /* 0=top, 1=bottom, 2=left, 3=right */
    HyprlithicColor color;      /* primary fill / tint / shadow color */
    HyprlithicColor border_color;
    float border_width;         /* or stroke_width for PROGRESS_ARC */
    float opacity;              /* 0..1 */
    int32_t shape;              /* HyprlithicM3Shape (for M3_SHAPE / CLIP_PUSH / IMAGE mask) */
    int32_t morph_target_shape; /* HyprlithicM3Shape (or -1 for no morph) */
    float morph_progress;       /* 0..1 */
    float custom_sides;         /* MaterialCookie arbitrary sides (0 => preset) */
    float rotation_rad;         /* M3 shape / TRANSFORM_PUSH rotation */
    float scale_x;              /* TRANSFORM_PUSH (0 => 1.0) */
    float scale_y;              /* TRANSFORM_PUSH (0 => 1.0) */
    float pivot_x;              /* TRANSFORM_PUSH logical px */
    float pivot_y;
    float tx;                   /* TRANSFORM_PUSH translate X */
    float ty;                   /* TRANSFORM_PUSH translate Y */
    float blur_radius;          /* SHADOW blur */
    float spread;               /* SHADOW spread */
    float arc_start_rad;        /* PROGRESS_ARC start angle */
    float arc_sweep_rad;        /* PROGRESS_ARC sweep angle */
    float uv_rect[4];           /* IMAGE u0, v0, u1, v1 (all 0 => 0,0,1,1) */
    uint32_t texture_handle;    /* IMAGE texture handle */
    int32_t image_fit;          /* HyprlithicImageFit */
    uint32_t text_offset;       /* TEXT byte offset into batch->text_data */
    uint32_t text_len;          /* TEXT byte length */
    uint32_t style_index;       /* TEXT index into batch->text_styles */
    uint32_t gradient_index;    /* 1-based index into batch->gradients (0 => solid color) */
    uint32_t ref_index;         /* GLASS_REGION index or SHADER_QUAD index */
} HyprlithicDrawCmd;

enum HyprlithicSceneFlags {
    HYPRLITHIC_SCENE_FLAG_NONE = 0,
    HYPRLITHIC_SCENE_FLAG_FORCE_DAMAGE = 1 << 0,
    HYPRLITHIC_SCENE_FLAG_ANIMATING = 1 << 1,        /* requests next wl_surface.frame callback */
    HYPRLITHIC_SCENE_FLAG_EMPTY_INPUT_MASK = 1 << 2, /* pass-through all pointer/touch events */
    HYPRLITHIC_SCENE_FLAG_SOLID_BG = 1 << 3          /* clear opaque using clear_color */
};

typedef struct HyprlithicSceneBatch {
    uint32_t width;                                  /* logical surface width */
    uint32_t height;                                 /* logical surface height */
    float scale;                                     /* <=0 => use surface preferred fractional scale */
    uint32_t flags;                                  /* HyprlithicSceneFlags */
    HyprlithicColor clear_color;
    uint64_t scene_hash;                             /* 0 => renderer computes FNV-1a content hash */

    const HyprlithicDrawCmd* cmds;
    uint32_t cmd_count;

    const char* text_data;
    uint32_t text_len;
    const HyprlithicTextStyle* text_styles;
    uint32_t text_style_count;

    const HyprlithicGradient* gradients;
    uint32_t gradient_count;

    const HyprlithicGlassRegion* glass_regions;
    uint32_t glass_region_count;
    const HyprlithicRect* glass_mask_rects;
    uint32_t glass_mask_rect_count;

    const HyprlithicShaderParams* shaders;
    uint32_t shader_count;

    const HyprlithicRect* input_regions;
    int32_t input_region_count;                      /* -1 => full surface accepts input */

    const HyprlithicRect* damage_rects;
    uint32_t damage_rect_count;
} HyprlithicSceneBatch;

/* --------------------------------------------------------------------------
 * Multi-surface lifecycle, outputs, input, DnD, cursor shapes
 * -------------------------------------------------------------------------- */

typedef enum HyprlithicSurfaceKind {
    HYPRLITHIC_SURFACE_LAYER = 0,
    HYPRLITHIC_SURFACE_XDG_POPUP = 1,
    HYPRLITHIC_SURFACE_SESSION_LOCK = 2
} HyprlithicSurfaceKind;

typedef enum HyprlithicLayer {
    HYPRLITHIC_LAYER_BACKGROUND = 0,
    HYPRLITHIC_LAYER_BOTTOM = 1,
    HYPRLITHIC_LAYER_TOP = 2,
    HYPRLITHIC_LAYER_OVERLAY = 3
} HyprlithicLayer;

typedef enum HyprlithicAnchor {
    HYPRLITHIC_ANCHOR_TOP = 1 << 0,
    HYPRLITHIC_ANCHOR_BOTTOM = 1 << 1,
    HYPRLITHIC_ANCHOR_LEFT = 1 << 2,
    HYPRLITHIC_ANCHOR_RIGHT = 1 << 3
} HyprlithicAnchor;

typedef enum HyprlithicKeyboardInteractivity {
    HYPRLITHIC_KB_NONE = 0,
    HYPRLITHIC_KB_EXCLUSIVE = 1,
    HYPRLITHIC_KB_ON_DEMAND = 2
} HyprlithicKeyboardInteractivity;

typedef struct HyprlithicOutputInfo {
    uint32_t id;
    char name[64];
    char make[64];
    char model[64];
    int32_t x;
    int32_t y;
    int32_t width;
    int32_t height;
    int32_t scale;
    float fractional_scale;
    uint32_t transform;
} HyprlithicOutputInfo;

typedef struct HyprlithicLayerDesc {
    const char* name_space;
    const char* output_name;    /* NULL or "" => default/first output */
    uint32_t width;
    uint32_t height;
    uint32_t anchor;            /* HyprlithicAnchor bitmask */
    uint32_t layer;             /* HyprlithicLayer */
    int32_t exclusive_zone;
    int32_t margin_top;
    int32_t margin_right;
    int32_t margin_bottom;
    int32_t margin_left;
    uint32_t keyboard_interactivity; /* HyprlithicKeyboardInteractivity */
    int32_t enable_bg_effect;   /* 1 => bind ext-background-effect-v1 if available */
    int32_t enable_screencopy;  /* 1 => allow Tier 2 wlr-screencopy capture */
} HyprlithicLayerDesc;

typedef struct HyprlithicPopupDesc {
    HyprlithicSurface* parent;  /* parent layer or popup surface */
    HyprlithicRect anchor_rect; /* relative to parent surface */
    uint32_t width;
    uint32_t height;
    uint32_t anchor;            /* xdg_positioner_anchor value */
    uint32_t gravity;           /* xdg_positioner_gravity value */
    uint32_t constraint_adj;    /* xdg_positioner_constraint_adjustment bitmask */
    int32_t offset_x;
    int32_t offset_y;
    int32_t reactive;
    int32_t grab;
    uint32_t grab_serial;
    int32_t enable_bg_effect;
} HyprlithicPopupDesc;

typedef enum HyprlithicCursorShape {
    HYPRLITHIC_CURSOR_DEFAULT = 0,
    HYPRLITHIC_CURSOR_POINTER = 1,
    HYPRLITHIC_CURSOR_TEXT = 2,
    HYPRLITHIC_CURSOR_CROSSHAIR = 3,
    HYPRLITHIC_CURSOR_GRAB = 4,
    HYPRLITHIC_CURSOR_GRABBING = 5,
    HYPRLITHIC_CURSOR_MOVE = 6,
    HYPRLITHIC_CURSOR_NOT_ALLOWED = 7,
    HYPRLITHIC_CURSOR_WAIT = 8,
    HYPRLITHIC_CURSOR_PROGRESS = 9,
    HYPRLITHIC_CURSOR_EW_RESIZE = 10,
    HYPRLITHIC_CURSOR_NS_RESIZE = 11,
    HYPRLITHIC_CURSOR_NESW_RESIZE = 12,
    HYPRLITHIC_CURSOR_NWSE_RESIZE = 13,
    HYPRLITHIC_CURSOR_ALL_SCROLL = 14
} HyprlithicCursorShape;

enum HyprlithicModifiers {
    HYPRLITHIC_MOD_SHIFT = 1 << 0,
    HYPRLITHIC_MOD_CAPS = 1 << 1,
    HYPRLITHIC_MOD_CTRL = 1 << 2,
    HYPRLITHIC_MOD_ALT = 1 << 3,
    HYPRLITHIC_MOD_NUM = 1 << 4,
    HYPRLITHIC_MOD_SUPER = 1 << 5
};

typedef enum HyprlithicEventType {
    HYPRLITHIC_EV_NONE = 0,
    HYPRLITHIC_EV_POINTER_ENTER = 1,
    HYPRLITHIC_EV_POINTER_LEAVE = 2,
    HYPRLITHIC_EV_POINTER_MOTION = 3,
    HYPRLITHIC_EV_POINTER_BUTTON = 4,
    HYPRLITHIC_EV_POINTER_AXIS = 5,
    HYPRLITHIC_EV_TOUCH_DOWN = 6,
    HYPRLITHIC_EV_TOUCH_UP = 7,
    HYPRLITHIC_EV_TOUCH_MOTION = 8,
    HYPRLITHIC_EV_TOUCH_CANCEL = 9,
    HYPRLITHIC_EV_TOUCH_FRAME = 10,
    HYPRLITHIC_EV_KEY = 11,
    HYPRLITHIC_EV_KEY_MODIFIERS = 12,
    HYPRLITHIC_EV_SURFACE_CONFIGURE = 13,
    HYPRLITHIC_EV_SURFACE_CLOSE = 14,
    HYPRLITHIC_EV_POPUP_DONE = 15,
    HYPRLITHIC_EV_LOCK_LOCKED = 16,
    HYPRLITHIC_EV_LOCK_FINISHED = 17,
    HYPRLITHIC_EV_OUTPUT_ADDED = 18,
    HYPRLITHIC_EV_OUTPUT_REMOVED = 19,
    HYPRLITHIC_EV_OUTPUT_CHANGED = 20,
    HYPRLITHIC_EV_DND_ENTER = 21,
    HYPRLITHIC_EV_DND_MOTION = 22,
    HYPRLITHIC_EV_DND_LEAVE = 23,
    HYPRLITHIC_EV_DND_DROP = 24,
    HYPRLITHIC_EV_FRAME_READY = 25
} HyprlithicEventType;

typedef struct HyprlithicEvent {
    int32_t type;               /* HyprlithicEventType */
    uint32_t surface_id;        /* matches hyprlithic_surface_id() */
    uint32_t output_id;         /* output events */
    uint32_t serial;            /* pointer enter/button, key, dnd serial */
    uint32_t time_ms;
    double x;
    double y;
    double axis_dx;             /* horizontal scroll delta (px) */
    double axis_dy;             /* vertical scroll delta (px) */
    int32_t axis_discrete_x;    /* value120 / 120 or discrete steps */
    int32_t axis_discrete_y;
    int32_t axis_value120_x;
    int32_t axis_value120_y;
    uint32_t button;            /* linux evdev button code (BTN_LEFT=0x110, etc.) */
    int32_t touch_id;
    uint32_t key_code;          /* linux evdev keycode */
    uint32_t keysym;            /* xkb_keysym_t */
    uint32_t pressed;           /* 0=release, 1=press */
    uint32_t repeat;            /* 1 if key repeat */
    uint32_t modifiers;         /* HyprlithicModifiers bitmask */
    uint32_t width;             /* SURFACE_CONFIGURE logical width */
    uint32_t height;            /* SURFACE_CONFIGURE logical height */
    float scale;                /* SURFACE_CONFIGURE fractional scale */
    uint64_t offer_id;          /* DND events */
    char utf8[16];              /* KEY UTF-8 text */
    char mime_types[256];       /* DND_ENTER newline-separated offered MIME types */
} HyprlithicEvent;

/* --------------------------------------------------------------------------
 * Context, surfaces, session lock, textures & scene submission API
 * -------------------------------------------------------------------------- */

HyprlithicContext* hyprlithic_context_create(const char* shader_dir);
void hyprlithic_context_destroy(HyprlithicContext* ctx);
const char* hyprlithic_context_last_error(const HyprlithicContext* ctx);
int32_t hyprlithic_context_get_gpu_info(const HyprlithicContext* ctx, HyprlithicGpuInfo* out_info);
int32_t hyprlithic_context_has_bg_effect(const HyprlithicContext* ctx);
int32_t hyprlithic_context_has_screencopy(const HyprlithicContext* ctx);
int32_t hyprlithic_context_has_session_lock(const HyprlithicContext* ctx);
int32_t hyprlithic_context_has_cursor_shape(const HyprlithicContext* ctx);
int32_t hyprlithic_context_has_fractional_scale(const HyprlithicContext* ctx);
int32_t hyprlithic_context_glass_tier(const HyprlithicContext* ctx);
int32_t hyprlithic_context_get_wl_fd(const HyprlithicContext* ctx);
uint32_t hyprlithic_context_get_outputs(const HyprlithicContext* ctx,
                                        HyprlithicOutputInfo* out_outputs,
                                        uint32_t max_count);
int32_t hyprlithic_context_poll_event(HyprlithicContext* ctx,
                                      HyprlithicEvent* out_event,
                                      int32_t timeout_ms);
int32_t hyprlithic_context_dispatch_pending(HyprlithicContext* ctx);

HyprlithicSurface* hyprlithic_layer_surface_create(HyprlithicContext* ctx,
                                                   const HyprlithicLayerDesc* desc);
HyprlithicSurface* hyprlithic_popup_surface_create(HyprlithicContext* ctx,
                                                   const HyprlithicPopupDesc* desc);
void hyprlithic_surface_destroy(HyprlithicSurface* surf);
uint32_t hyprlithic_surface_id(const HyprlithicSurface* surf);
int32_t hyprlithic_surface_kind(const HyprlithicSurface* surf);
float hyprlithic_surface_scale(const HyprlithicSurface* surf);
int32_t hyprlithic_surface_resize(HyprlithicSurface* surf, uint32_t width, uint32_t height);
int32_t hyprlithic_surface_set_layer_props(HyprlithicSurface* surf, const HyprlithicLayerDesc* desc);
int32_t hyprlithic_surface_set_cursor_shape(HyprlithicSurface* surf,
                                            int32_t shape,
                                            uint32_t enter_serial);
int32_t hyprlithic_surface_submit_scene(HyprlithicSurface* surf, const HyprlithicSceneBatch* batch);
int32_t hyprlithic_surface_frame_pending(const HyprlithicSurface* surf);
int32_t hyprlithic_surface_needs_redraw(const HyprlithicSurface* surf);
void hyprlithic_surface_mark_dirty(HyprlithicSurface* surf);
void hyprlithic_surface_request_frame(HyprlithicSurface* surf);
int32_t hyprlithic_surface_recapture_backdrop(HyprlithicSurface* surf,
                                              int32_t output_x,
                                              int32_t output_y,
                                              uint32_t width,
                                              uint32_t height);

/* wl_data_device DnD operations */
int32_t hyprlithic_context_accept_dnd(HyprlithicContext* ctx, uint64_t offer_id, const char* mime_type);
int32_t hyprlithic_context_read_dnd(HyprlithicContext* ctx,
                                    uint64_t offer_id,
                                    const char* mime_type,
                                    uint8_t* out_buf,
                                    size_t buf_cap,
                                    size_t* out_len);
int32_t hyprlithic_context_finish_dnd(HyprlithicContext* ctx, uint64_t offer_id);

/* ext-session-lock-v1 */
HyprlithicSessionLock* hyprlithic_session_lock_create(HyprlithicContext* ctx);
void hyprlithic_session_lock_destroy(HyprlithicSessionLock* lock, int32_t unlock_and_destroy);
int32_t hyprlithic_session_lock_is_locked(const HyprlithicSessionLock* lock);
HyprlithicSurface* hyprlithic_session_lock_create_surface(HyprlithicSessionLock* lock,
                                                          const char* output_name);

/* Texture handles (RGBA upload, file/SVG helpers) */
uint32_t hyprlithic_texture_create_rgba(HyprlithicContext* ctx,
                                        const uint8_t* rgba,
                                        uint32_t width,
                                        uint32_t height,
                                        uint32_t stride_bytes,
                                        int32_t generate_mipmaps);
int32_t hyprlithic_texture_update_rgba(HyprlithicContext* ctx,
                                       uint32_t handle,
                                       const uint8_t* rgba,
                                       uint32_t width,
                                       uint32_t height,
                                       uint32_t stride_bytes,
                                       int32_t generate_mipmaps);
uint32_t hyprlithic_texture_load_file(HyprlithicContext* ctx,
                                      const char* path,
                                      uint32_t target_w,
                                      uint32_t target_h,
                                      uint32_t* out_w,
                                      uint32_t* out_h);
uint32_t hyprlithic_texture_load_svg_data(HyprlithicContext* ctx,
                                          const uint8_t* svg_bytes,
                                          size_t len,
                                          uint32_t target_w,
                                          uint32_t target_h,
                                          uint32_t* out_w,
                                          uint32_t* out_h);
void hyprlithic_texture_destroy(HyprlithicContext* ctx, uint32_t handle);

/* --------------------------------------------------------------------------
 * Pango / Cairo / HarfBuzz text & font API
 * -------------------------------------------------------------------------- */

int32_t hyprlithic_register_font_file(const char* font_path);
int32_t hyprlithic_register_font_dir(const char* dir_path);
int32_t hyprlithic_text_measure(const char* text,
                                size_t text_len,
                                const HyprlithicTextStyle* style,
                                float max_width,
                                float max_height,
                                HyprlithicTextMetrics* out_metrics);
int32_t hyprlithic_text_rasterize_rgba(const char* text,
                                       size_t text_len,
                                       const HyprlithicTextStyle* style,
                                       float max_width,
                                       float max_height,
                                       float scale,
                                       uint8_t* out_rgba,
                                       size_t buf_cap,
                                       uint32_t* out_w,
                                       uint32_t* out_h,
                                       HyprlithicTextMetrics* out_metrics);

/* --------------------------------------------------------------------------
 * Headless renderer & legacy Wave 0 compatibility API
 * -------------------------------------------------------------------------- */

typedef struct HyprlithicLayerConfig {
    const char* name_space;
    const char* shader_dir;
    uint32_t width;
    uint32_t height;
    uint32_t anchor;         /* bitmask: 1=top, 2=bottom, 4=left, 8=right */
    uint32_t layer;          /* 0=bg, 1=bottom, 2=top, 3=overlay */
    int32_t exclusive_zone;
    int32_t margin_top;
    int32_t margin_right;
    int32_t margin_bottom;
    int32_t margin_left;
} HyprlithicLayerConfig;

typedef struct HyprlithicInputEvent {
    int32_t type;            /* 0=none, 1=pointer_enter, 2=pointer_leave, 3=motion, 4=button, 5=close */
    double x;
    double y;
    uint32_t button;
    uint32_t pressed;
} HyprlithicInputEvent;

typedef struct HyprlithicThemeColors {
    float primary[3];
    float secondary[3];
    float tertiary[3];
    float error[3];
    float surface_low[3];
    float surface_container[3];
    float on_surface[3];
    float on_surface_variant[3];
    float base_wash[3];
    float glass_rim_width;
    float glass_pull;
    float glass_split;
    float glass_haze;
    float glass_vividness;
    float glass_sheen;
    float glass_tint_strength;
} HyprlithicThemeColors;

typedef struct HyprlithicTelemetryView {
    float cpu_ratio;
    float cpu_temp_c;
    float ram_ratio;
    float ram_used_gb;
    float ram_total_gb;
    float swap_ratio;
    float swap_used_gb;
    float swap_total_gb;
    float disk_ratio;
    float disk_used_gb;
    float disk_total_gb;
    int igpu_available;
    float igpu_ratio;
    float igpu_temp_c;
    int dgpu_available;
    int dgpu_suspended;
    float dgpu_ratio;
    char dgpu_sublabel[64];
    int bat_available;
    float bat_ratio;
    int bat_severity;        /* 0=normal, 1=warning, 2=critical (reversed <=30%) */
    char bat_sublabel[64];
    float net_ratio;
    char net_total[32];
    char net_compact[24];
    char net_sublabel[64];
    float popup_anim;        /* 0.0 (closed) .. 1.0 (fully open) */
    float reclaim_hover;     /* 0.0 .. 1.0 */
    int reclaim_busy;
    char reclaim_label[48];
    HyprlithicThemeColors theme;
} HyprlithicTelemetryView;

HyprlithicRenderer* hyprlithic_renderer_create_headless(const char* shader_dir);
void hyprlithic_renderer_destroy(HyprlithicRenderer* renderer);
int hyprlithic_renderer_shaders_ready(const HyprlithicRenderer* renderer);
int hyprlithic_renderer_all_shaders_ready(const HyprlithicRenderer* renderer);
const char* hyprlithic_renderer_gl_version(const HyprlithicRenderer* renderer);
int32_t hyprlithic_renderer_get_gpu_info(const HyprlithicRenderer* renderer, HyprlithicGpuInfo* out_info);
const char* hyprlithic_renderer_last_error(const HyprlithicRenderer* renderer);
int hyprlithic_renderer_draw_glass_offscreen(
    HyprlithicRenderer* renderer,
    const HyprlithicGlassParams* params,
    int use_frosted_edge
);
int hyprlithic_renderer_draw_shader_offscreen(
    HyprlithicRenderer* renderer,
    const HyprlithicShaderParams* params,
    uint32_t width,
    uint32_t height
);
int hyprlithic_renderer_submit_scene_offscreen(
    HyprlithicRenderer* renderer,
    const HyprlithicSceneBatch* batch,
    uint8_t* out_rgba,
    size_t out_cap
);
int hyprlithic_renderer_submit_scene_offscreen_with_backdrop(
    HyprlithicRenderer* renderer,
    const HyprlithicSceneBatch* batch,
    const uint8_t* backdrop_rgba,
    uint32_t backdrop_w,
    uint32_t backdrop_h,
    uint8_t* out_rgba,
    size_t out_cap
);
int hyprlithic_load_image_rgba_scaled(
    const char* path,
    uint32_t target_w,
    uint32_t target_h,
    uint8_t* out_rgba,
    size_t out_cap
);
uint64_t hyprlithic_renderer_compute_scene_hash(const HyprlithicSceneBatch* batch);
int hyprlithic_renderer_measure_text(
    const char* text,
    const char* font_desc,
    int* out_width,
    int* out_height
);
uint32_t hyprlithic_renderer_texture_create_rgba(
    HyprlithicRenderer* renderer,
    const uint8_t* rgba,
    uint32_t width,
    uint32_t height,
    uint32_t stride_bytes,
    int32_t generate_mipmaps
);
uint32_t hyprlithic_renderer_texture_load_svg_data(
    HyprlithicRenderer* renderer,
    const uint8_t* svg_bytes,
    size_t len,
    uint32_t target_w,
    uint32_t target_h,
    uint32_t* out_w,
    uint32_t* out_h
);
void hyprlithic_renderer_texture_destroy(HyprlithicRenderer* renderer, uint32_t handle);

HyprlithicLayerWindow* hyprlithic_layer_create(const HyprlithicLayerConfig* cfg);
void hyprlithic_layer_destroy(HyprlithicLayerWindow* win);
int hyprlithic_layer_poll(HyprlithicLayerWindow* win, HyprlithicInputEvent* out_event, int timeout_ms);
int hyprlithic_layer_resize(HyprlithicLayerWindow* win, uint32_t width, uint32_t height);
int hyprlithic_layer_recapture_backdrop(HyprlithicLayerWindow* win, int32_t output_x, int32_t output_y);
int hyprlithic_layer_render_resources_ui(
    HyprlithicLayerWindow* win,
    const HyprlithicTelemetryView* view,
    uint32_t width,
    uint32_t height,
    HyprlithicRect* out_pill_rect,
    HyprlithicRect* out_reclaim_rect
);
const char* hyprlithic_layer_last_error(const HyprlithicLayerWindow* win);

#ifdef __cplusplus
}
#endif

#endif /* HYPRLITHIC_RENDER_H */
