#ifndef HYPRLITHIC_RENDER_H
#define HYPRLITHIC_RENDER_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct HyprlithicRenderer HyprlithicRenderer;
typedef struct HyprlithicLayerWindow HyprlithicLayerWindow;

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
    float flares[2];
    float hangs[2];
    float edge;         /* 0=top, 1=bottom, 2=left, 3=right */
} HyprlithicGlassParams;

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

typedef struct HyprlithicRect {
    int x;
    int y;
    int w;
    int h;
} HyprlithicRect;

/** Headless EGL 1.5 + GLES 3.2 renderer (tests/offscreen). */
HyprlithicRenderer* hyprlithic_renderer_create_headless(const char* shader_dir);
void hyprlithic_renderer_destroy(HyprlithicRenderer* renderer);
int hyprlithic_renderer_shaders_ready(const HyprlithicRenderer* renderer);
const char* hyprlithic_renderer_gl_version(const HyprlithicRenderer* renderer);
const char* hyprlithic_renderer_last_error(const HyprlithicRenderer* renderer);
int hyprlithic_renderer_draw_glass_offscreen(
    HyprlithicRenderer* renderer,
    const HyprlithicGlassParams* params,
    int use_frosted_edge
);
int hyprlithic_renderer_measure_text(
    const char* text,
    const char* font_desc,
    int* out_width,
    int* out_height
);

/** Live Wayland wlr-layer-shell surface backed by EGL 1.5 + GLES 3.2 + wlr-screencopy Liquid Glass. */
HyprlithicLayerWindow* hyprlithic_layer_create(const HyprlithicLayerConfig* cfg);
void hyprlithic_layer_destroy(HyprlithicLayerWindow* win);
int hyprlithic_layer_poll(HyprlithicLayerWindow* win, HyprlithicInputEvent* out_event, int timeout_ms);
int hyprlithic_layer_resize(HyprlithicLayerWindow* win, uint32_t width, uint32_t height);
int hyprlithic_layer_recapture_backdrop(HyprlithicLayerWindow* win, int32_t output_x, int32_t output_y);

/** Registers custom TTF font files (MaterialSymbolsRounded, GoogleSansFlex) into fontconfig. */
int hyprlithic_register_font_file(const char* font_path);

/** Renders true Liquid Glass (real wlr-screencopy backdrop warped via liquidLens.frag)
 *  + Material 3 Expressive Cairo/Pango overlay onto the live Wayland surface. */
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
