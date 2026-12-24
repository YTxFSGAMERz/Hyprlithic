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

/** Creates a headless surfaceless EGL 1.5 + GLES 3.2 renderer (for tests/offscreen). */
HyprlithicRenderer* hyprlithic_renderer_create_headless(const char* shader_dir);

/** Destroys the renderer and releases all GPU resources. */
void hyprlithic_renderer_destroy(HyprlithicRenderer* renderer);

/** Returns 1 if all Liquid Glass GLES 3.00 shaders compiled & linked cleanly, else 0. */
int hyprlithic_renderer_shaders_ready(const HyprlithicRenderer* renderer);

/** Returns the GLES renderer string or NULL. */
const char* hyprlithic_renderer_gl_version(const HyprlithicRenderer* renderer);

/** Returns last error string (empty string if none). */
const char* hyprlithic_renderer_last_error(const HyprlithicRenderer* renderer);

/** Renders one Liquid Glass lens card into an offscreen FBO. */
int hyprlithic_renderer_draw_glass_offscreen(
    HyprlithicRenderer* renderer,
    const HyprlithicGlassParams* params,
    int use_frosted_edge
);

/** Rasterizes UTF-8 text via Pango+Cairo and reports pixel dimensions. */
int hyprlithic_renderer_measure_text(
    const char* text,
    const char* font_desc,
    int* out_width,
    int* out_height
);

/** Opens a live Wayland wlr-layer-shell surface backed by EGL 1.5 + GLES 3.2. */
HyprlithicLayerWindow* hyprlithic_layer_create(const HyprlithicLayerConfig* cfg);

/** Destroys a Wayland layer surface and cleans up EGL/Wayland handles. */
void hyprlithic_layer_destroy(HyprlithicLayerWindow* win);

/** Dispatches pending Wayland events and pops one queued input event (returns 1 if event filled). */
int hyprlithic_layer_poll(HyprlithicLayerWindow* win, HyprlithicInputEvent* out_event, int timeout_ms);

/** Resizes the layer surface (e.g., to open/close popup area). */
int hyprlithic_layer_resize(HyprlithicLayerWindow* win, uint32_t width, uint32_t height);

/** Presents an ARGB32 Cairo pixel buffer (width*height*4 premultiplied BGRA) composited with Liquid Glass. */
int hyprlithic_layer_present_rgba(
    HyprlithicLayerWindow* win,
    const uint8_t* rgba_pixels,
    uint32_t width,
    uint32_t height,
    const HyprlithicGlassParams* glass_params
);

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
    int popup_open;
    int reclaim_hover;
    int reclaim_busy;
    char reclaim_label[48];
} HyprlithicTelemetryView;

/** Renders the native Liquid Glass Top Bar pill + optional 2x4 Resources Popup to a live Wayland surface. */
int hyprlithic_layer_render_resources_ui(
    HyprlithicLayerWindow* win,
    const HyprlithicTelemetryView* view,
    uint32_t width,
    uint32_t height,
    int* out_reclaim_x,
    int* out_reclaim_y,
    int* out_reclaim_w,
    int* out_reclaim_h
);

/** Returns last error string for a layer window. */
const char* hyprlithic_layer_last_error(const HyprlithicLayerWindow* win);

#ifdef __cplusplus
}
#endif

#endif /* HYPRLITHIC_RENDER_H */
