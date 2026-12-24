#pragma once

#include "hyprlithic_render.h"
#include "liquid_glass.hpp"

#include <EGL/egl.h>
#include <GLES3/gl32.h>
#include <wayland-client.h>
#include <wayland-egl.h>
#include <queue>
#include <string>

struct zwlr_layer_shell_v1;
struct zwlr_layer_surface_v1;

namespace hyprlithic::render {

class WaylandLayerWindow {
public:
    WaylandLayerWindow() = default;
    ~WaylandLayerWindow();

    WaylandLayerWindow(const WaylandLayerWindow&) = delete;
    WaylandLayerWindow& operator=(const WaylandLayerWindow&) = delete;

    bool init(const HyprlithicLayerConfig& cfg);
    void destroy() noexcept;

    bool poll_event(HyprlithicInputEvent& out_event, int timeout_ms);
    bool resize(uint32_t width, uint32_t height);
    bool present_rgba(const uint8_t* rgba_pixels,
                      uint32_t width,
                      uint32_t height,
                      const HyprlithicGlassParams* glass_params);

    [[nodiscard]] const std::string& last_error() const noexcept { return last_error_; }

    // Called from Wayland C listeners
    void handle_global(wl_registry* reg, uint32_t name, const char* interface, uint32_t version);
    void handle_layer_configure(uint32_t serial, uint32_t width, uint32_t height);
    void handle_layer_closed();
    void handle_seat_capabilities(uint32_t caps);
    void push_event(const HyprlithicInputEvent& ev);

private:
    bool init_egl(uint32_t width, uint32_t height);
    bool init_gl_blit(const std::string& shader_dir);

    wl_display* display_ = nullptr;
    wl_registry* registry_ = nullptr;
    wl_compositor* compositor_ = nullptr;
    wl_seat* seat_ = nullptr;
    wl_pointer* pointer_ = nullptr;
    wl_surface* surface_ = nullptr;
    wl_egl_window* egl_window_ = nullptr;
    zwlr_layer_shell_v1* layer_shell_ = nullptr;
    zwlr_layer_surface_v1* layer_surface_ = nullptr;

    EGLDisplay egl_display_ = EGL_NO_DISPLAY;
    EGLConfig egl_config_ = nullptr;
    EGLContext egl_context_ = EGL_NO_CONTEXT;
    EGLSurface egl_surface_ = EGL_NO_SURFACE;

    GLuint blit_prog_ = 0;
    GLuint ui_tex_ = 0;
    GLuint vao_ = 0;
    GLuint vbo_ = 0;

    uint32_t width_ = 0;
    uint32_t height_ = 0;
    bool configured_ = false;
    bool closed_ = false;

    double pointer_x_ = 0.0;
    double pointer_y_ = 0.0;

    std::queue<HyprlithicInputEvent> events_;
    std::string last_error_;
};

} // namespace hyprlithic::render
