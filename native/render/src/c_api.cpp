#include "hyprlithic_render.h"
#include "bar_renderer.hpp"
#include "egl_context.hpp"
#include "liquid_glass.hpp"
#include "wayland_layer.hpp"

#include <cairo/cairo.h>
#include <fontconfig/fontconfig.h>
#include <pango/pangocairo.h>
#include <memory>
#include <string>

struct HyprlithicRenderer {
    hyprlithic::render::EglContext egl;
    hyprlithic::render::LiquidGlassPipeline glass;
    std::string last_error;
};

struct HyprlithicLayerWindow {
    hyprlithic::render::WaylandLayerWindow win;
};

extern "C" {

HyprlithicRenderer* hyprlithic_renderer_create_headless(const char* shader_dir) {
    try {
        auto renderer = std::make_unique<HyprlithicRenderer>();
        if (!renderer->egl.init_headless(renderer->last_error)) {
            return renderer.release();
        }
        if (shader_dir != nullptr) {
            renderer->glass.init(shader_dir, renderer->last_error);
        }
        return renderer.release();
    } catch (const std::exception&) {
        return nullptr;
    } catch (...) {
        return nullptr;
    }
}

void hyprlithic_renderer_destroy(HyprlithicRenderer* renderer) {
    delete renderer;
}

int hyprlithic_renderer_shaders_ready(const HyprlithicRenderer* renderer) {
    if (renderer == nullptr) {
        return 0;
    }
    return renderer->glass.ready() ? 1 : 0;
}

const char* hyprlithic_renderer_gl_version(const HyprlithicRenderer* renderer) {
    if (renderer == nullptr) {
        return nullptr;
    }
    return renderer->egl.gl_version();
}

const char* hyprlithic_renderer_last_error(const HyprlithicRenderer* renderer) {
    if (renderer == nullptr) {
        return "null renderer";
    }
    return renderer->last_error.c_str();
}

int hyprlithic_renderer_draw_glass_offscreen(
    HyprlithicRenderer* renderer,
    const HyprlithicGlassParams* params,
    int use_frosted_edge
) {
    if (renderer == nullptr || params == nullptr) {
        return 0;
    }
    try {
        if (!renderer->egl.make_current(renderer->last_error)) {
            return 0;
        }
        return renderer->glass.draw_offscreen(*params, use_frosted_edge != 0, renderer->last_error) ? 1 : 0;
    } catch (const std::exception& ex) {
        renderer->last_error = ex.what();
        return 0;
    } catch (...) {
        renderer->last_error = "unknown C++ exception";
        return 0;
    }
}

int hyprlithic_renderer_measure_text(
    const char* text,
    const char* font_desc,
    int* out_width,
    int* out_height
) {
    if (text == nullptr || out_width == nullptr || out_height == nullptr) {
        return 0;
    }
    cairo_surface_t* surface = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, 1, 1);
    if (cairo_surface_status(surface) != CAIRO_STATUS_SUCCESS) {
        cairo_surface_destroy(surface);
        return 0;
    }
    cairo_t* cr = cairo_create(surface);
    PangoLayout* layout = pango_cairo_create_layout(cr);
    if (font_desc != nullptr && font_desc[0] != '\0') {
        PangoFontDescription* desc = pango_font_description_from_string(font_desc);
        pango_layout_set_font_description(layout, desc);
        pango_font_description_free(desc);
    }
    pango_layout_set_text(layout, text, -1);
    int w = 0, h = 0;
    pango_layout_get_pixel_size(layout, &w, &h);
    *out_width = w;
    *out_height = h;

    g_object_unref(layout);
    cairo_destroy(cr);
    cairo_surface_destroy(surface);
    return 1;
}

HyprlithicLayerWindow* hyprlithic_layer_create(const HyprlithicLayerConfig* cfg) {
    if (cfg == nullptr) {
        return nullptr;
    }
    try {
        auto w = std::make_unique<HyprlithicLayerWindow>();
        if (!w->win.init(*cfg)) {
            return nullptr;
        }
        return w.release();
    } catch (...) {
        return nullptr;
    }
}

void hyprlithic_layer_destroy(HyprlithicLayerWindow* win) {
    delete win;
}

int hyprlithic_layer_poll(HyprlithicLayerWindow* win, HyprlithicInputEvent* out_event, int timeout_ms) {
    if (win == nullptr || out_event == nullptr) {
        return 0;
    }
    return win->win.poll_event(*out_event, timeout_ms) ? 1 : 0;
}

int hyprlithic_layer_resize(HyprlithicLayerWindow* win, uint32_t width, uint32_t height) {
    if (win == nullptr) {
        return 0;
    }
    return win->win.resize(width, height) ? 1 : 0;
}

int hyprlithic_layer_recapture_backdrop(HyprlithicLayerWindow* win, int32_t output_x, int32_t output_y) {
    if (win == nullptr) {
        return 0;
    }
    return win->win.recapture_backdrop(output_x, output_y) ? 1 : 0;
}

int hyprlithic_register_font_file(const char* font_path) {
    if (font_path == nullptr || font_path[0] == '\0') {
        return 0;
    }
    FcConfig* cfg = FcConfigGetCurrent();
    if (cfg == nullptr) {
        return 0;
    }
    return FcConfigAppFontAddFile(cfg, reinterpret_cast<const FcChar8*>(font_path)) == FcTrue ? 1 : 0;
}

int hyprlithic_layer_render_resources_ui(
    HyprlithicLayerWindow* win,
    const HyprlithicTelemetryView* view,
    uint32_t width,
    uint32_t height,
    HyprlithicRect* out_pill_rect,
    HyprlithicRect* out_reclaim_rect
) {
    if (win == nullptr || view == nullptr) {
        return 0;
    }
    try {
        std::vector<uint8_t> rgba;
        hyprlithic::render::ResourcesLayoutResult layout{};
        if (!hyprlithic::render::render_resources_ui_rgba(*view, width, height, rgba, layout)) {
            return 0;
        }
        if (out_pill_rect) *out_pill_rect = layout.pill_rect;
        if (out_reclaim_rect) *out_reclaim_rect = layout.reclaim_btn;
        return win->win.present_glass_and_ui(rgba.data(), width, height, layout, view->theme) ? 1 : 0;
    } catch (...) {
        return 0;
    }
}

const char* hyprlithic_layer_last_error(const HyprlithicLayerWindow* win) {
    if (win == nullptr) {
        return "null layer window";
    }
    return win->win.last_error().c_str();
}

} // extern "C"
