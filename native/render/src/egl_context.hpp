#pragma once

#include "hyprlithic_render.h"

#include <EGL/egl.h>
#include <GLES3/gl32.h>
#include <string>

struct wl_display;
struct wl_egl_window;

namespace hyprlithic::render {

class EglContext {
public:
    EglContext() = default;
    ~EglContext();

    EglContext(const EglContext&) = delete;
    EglContext& operator=(const EglContext&) = delete;

    /** Pin libglvnd to Mesa & locate the AMD iGPU render node (vendor 0x1002) via sysfs
     *  without opening any NVIDIA device (prevents waking RTX 3050 from D3cold). */
    static std::string find_amd_render_node();
    static void pin_amd_igpu_env();

    bool init_headless(std::string& err);
    bool init_wayland(wl_display* wl_disp, std::string& err);

    EGLSurface create_window_surface(wl_egl_window* win, std::string& err) const;
    void destroy_surface(EGLSurface surf) noexcept;
    bool make_current(EGLSurface surf, std::string& err) const;
    bool make_current(std::string& err) const { return make_current(surface_, err); }
    bool swap_buffers(EGLSurface surf) const;

    void destroy() noexcept;

    [[nodiscard]] bool valid() const noexcept { return context_ != EGL_NO_CONTEXT; }
    [[nodiscard]] EGLDisplay display() const noexcept { return display_; }
    [[nodiscard]] EGLContext context() const noexcept { return context_; }
    [[nodiscard]] EGLConfig config() const noexcept { return config_; }
    [[nodiscard]] EGLSurface default_surface() const noexcept { return surface_; }
    [[nodiscard]] const char* gl_version() const noexcept;
    [[nodiscard]] const HyprlithicGpuInfo& gpu_info() const noexcept { return gpu_info_; }

private:
    void populate_gpu_info();

    EGLDisplay display_ = EGL_NO_DISPLAY;
    EGLConfig config_ = nullptr;
    EGLContext context_ = EGL_NO_CONTEXT;
    EGLSurface surface_ = EGL_NO_SURFACE;
    bool owns_display_ = false;
    HyprlithicGpuInfo gpu_info_{};
    std::string render_node_;
};

GLuint compile_shader(GLenum type, const std::string& source, std::string& err);
GLuint link_program(const std::string& vert_src, const std::string& frag_src, std::string& err);
bool read_text_file(const std::string& path, std::string& out, std::string& err);

} // namespace hyprlithic::render
