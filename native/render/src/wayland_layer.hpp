#pragma once

#include "bar_renderer.hpp"
#include "hyprlithic_render.h"

#include <EGL/egl.h>
#include <GLES3/gl32.h>
#include <wayland-client.h>
#include <wayland-egl.h>
#include <queue>
#include <string>
#include <vector>

struct zwlr_layer_shell_v1;
struct zwlr_layer_surface_v1;
struct zwlr_screencopy_manager_v1;
struct zwlr_screencopy_frame_v1;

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
    bool recapture_backdrop(int32_t output_x, int32_t output_y);
    bool present_glass_and_ui(const uint8_t* rgba_pixels,
                              uint32_t width,
                              uint32_t height,
                              const ResourcesLayoutResult& layout,
                              const HyprlithicThemeColors& theme);

    [[nodiscard]] const std::string& last_error() const noexcept { return last_error_; }

    // Wayland C listeners
    void handle_global(wl_registry* reg, uint32_t name, const char* interface, uint32_t version);
    void handle_layer_configure(uint32_t serial, uint32_t width, uint32_t height);
    void handle_layer_closed();
    void handle_seat_capabilities(uint32_t caps);
    void push_event(const HyprlithicInputEvent& ev);

    // Screencopy state
    void sc_buffer(uint32_t format, uint32_t width, uint32_t height, uint32_t stride);
    void sc_ready();
    void sc_failed();

private:
    bool init_egl(uint32_t width, uint32_t height);
    bool init_gl_programs(const std::string& shader_dir);
    void draw_glass_region(const GlassRegion& r, const HyprlithicThemeColors& theme);

    wl_display* display_ = nullptr;
    wl_registry* registry_ = nullptr;
    wl_compositor* compositor_ = nullptr;
    wl_shm* shm_ = nullptr;
    wl_output* output_ = nullptr;
    wl_seat* seat_ = nullptr;
    wl_pointer* pointer_ = nullptr;
    wl_surface* surface_ = nullptr;
    wl_egl_window* egl_window_ = nullptr;
    zwlr_layer_shell_v1* layer_shell_ = nullptr;
    zwlr_layer_surface_v1* layer_surface_ = nullptr;
    zwlr_screencopy_manager_v1* screencopy_mgr_ = nullptr;

    EGLDisplay egl_display_ = EGL_NO_DISPLAY;
    EGLConfig egl_config_ = nullptr;
    EGLContext egl_context_ = EGL_NO_CONTEXT;
    EGLSurface egl_surface_ = EGL_NO_SURFACE;

    GLuint blit_prog_ = 0;
    GLuint lens_prog_ = 0;
    GLuint ui_tex_ = 0;
    GLuint backdrop_tex_ = 0;
    GLuint pill_crop_tex_ = 0;
    GLuint popup_crop_tex_ = 0;
    int pill_crop_geom_[4] = { -1, -1, -1, -1 };
    int popup_crop_geom_[4] = { -1, -1, -1, -1 };
    GLuint vao_ = 0;
    GLuint vbo_ = 0;

    bool has_backdrop_ = false;
    uint32_t width_ = 0;
    uint32_t height_ = 0;
    int32_t margin_top_ = 0;
    int32_t margin_right_ = 0;
    bool closed_ = false;

    double pointer_x_ = 0.0;
    double pointer_y_ = 0.0;

    // Temporary screencopy capture buffer
    bool sc_done_ = false;
    bool sc_ok_ = false;
    uint32_t sc_fmt_ = 0;
    uint32_t sc_w_ = 0;
    uint32_t sc_h_ = 0;
    uint32_t sc_stride_ = 0;
    int sc_fd_ = -1;
    void* sc_map_ = nullptr;
    size_t sc_map_len_ = 0;
    std::vector<uint8_t> backdrop_rgba_;

    std::queue<HyprlithicInputEvent> events_;
    std::string last_error_;
};

} // namespace hyprlithic::render
