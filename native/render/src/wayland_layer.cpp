#include "wayland_layer.hpp"
#include "egl_context.hpp"

extern "C" {
#define namespace wl_namespace
#include "wlr-layer-shell-unstable-v1-client-protocol.h"
#include "wlr-screencopy-unstable-v1-client-protocol.h"
#undef namespace
}

#include <fcntl.h>
#include <poll.h>
#include <sys/mman.h>
#include <unistd.h>

#include <algorithm>
#include <array>
#include <cstring>

namespace hyprlithic::render {

namespace {

int create_shm_file(size_t size) {
    int fd = memfd_create("hyprlithic-sc", MFD_CLOEXEC);
    if (fd < 0) return -1;
    if (ftruncate(fd, static_cast<off_t>(size)) < 0) {
        close(fd);
        return -1;
    }
    return fd;
}

void on_global(void* data, wl_registry* reg, uint32_t name, const char* iface, uint32_t ver) {
    static_cast<WaylandLayerWindow*>(data)->handle_global(reg, name, iface, ver);
}
void on_global_remove(void*, wl_registry*, uint32_t) {}
const wl_registry_listener kRegistryListener = { .global = on_global, .global_remove = on_global_remove };

void on_layer_configure(void* data, zwlr_layer_surface_v1*, uint32_t serial, uint32_t w, uint32_t h) {
    static_cast<WaylandLayerWindow*>(data)->handle_layer_configure(serial, w, h);
}
void on_layer_closed(void* data, zwlr_layer_surface_v1*) {
    static_cast<WaylandLayerWindow*>(data)->handle_layer_closed();
}
const zwlr_layer_surface_v1_listener kLayerListener = { .configure = on_layer_configure, .closed = on_layer_closed };

void on_pointer_enter(void* data, wl_pointer*, uint32_t, wl_surface*, wl_fixed_t sx, wl_fixed_t sy) {
    HyprlithicInputEvent ev{}; ev.type = 1; ev.x = wl_fixed_to_double(sx); ev.y = wl_fixed_to_double(sy);
    static_cast<WaylandLayerWindow*>(data)->push_event(ev);
}
void on_pointer_leave(void* data, wl_pointer*, uint32_t, wl_surface*) {
    HyprlithicInputEvent ev{}; ev.type = 2;
    static_cast<WaylandLayerWindow*>(data)->push_event(ev);
}
void on_pointer_motion(void* data, wl_pointer*, uint32_t, wl_fixed_t sx, wl_fixed_t sy) {
    HyprlithicInputEvent ev{}; ev.type = 3; ev.x = wl_fixed_to_double(sx); ev.y = wl_fixed_to_double(sy);
    static_cast<WaylandLayerWindow*>(data)->push_event(ev);
}
void on_pointer_button(void* data, wl_pointer*, uint32_t, uint32_t, uint32_t btn, uint32_t state) {
    HyprlithicInputEvent ev{}; ev.type = 4; ev.button = btn; ev.pressed = (state == WL_POINTER_BUTTON_STATE_PRESSED) ? 1u : 0u;
    static_cast<WaylandLayerWindow*>(data)->push_event(ev);
}
void on_pointer_axis(void*, wl_pointer*, uint32_t, uint32_t, wl_fixed_t) {}
void on_pointer_frame(void*, wl_pointer*) {}
void on_pointer_axis_source(void*, wl_pointer*, uint32_t) {}
void on_pointer_axis_stop(void*, wl_pointer*, uint32_t, uint32_t) {}
void on_pointer_axis_discrete(void*, wl_pointer*, uint32_t, int32_t) {}
void on_pointer_axis_value120(void*, wl_pointer*, uint32_t, int32_t) {}
void on_pointer_axis_relative_direction(void*, wl_pointer*, uint32_t, uint32_t) {}
const wl_pointer_listener kPointerListener = {
    .enter = on_pointer_enter, .leave = on_pointer_leave, .motion = on_pointer_motion,
    .button = on_pointer_button, .axis = on_pointer_axis, .frame = on_pointer_frame,
    .axis_source = on_pointer_axis_source, .axis_stop = on_pointer_axis_stop,
    .axis_discrete = on_pointer_axis_discrete, .axis_value120 = on_pointer_axis_value120,
    .axis_relative_direction = on_pointer_axis_relative_direction,
};

void on_seat_capabilities(void* data, wl_seat*, uint32_t caps) {
    static_cast<WaylandLayerWindow*>(data)->handle_seat_capabilities(caps);
}
void on_seat_name(void*, wl_seat*, const char*) {}
const wl_seat_listener kSeatListener = { .capabilities = on_seat_capabilities, .name = on_seat_name };

void on_sc_buffer(void* data, zwlr_screencopy_frame_v1*, uint32_t fmt, uint32_t w, uint32_t h, uint32_t stride) {
    static_cast<WaylandLayerWindow*>(data)->sc_buffer(fmt, w, h, stride);
}
void on_sc_flags(void*, zwlr_screencopy_frame_v1*, uint32_t) {}
void on_sc_ready(void* data, zwlr_screencopy_frame_v1*, uint32_t, uint32_t, uint32_t) {
    static_cast<WaylandLayerWindow*>(data)->sc_ready();
}
void on_sc_failed(void* data, zwlr_screencopy_frame_v1*) {
    static_cast<WaylandLayerWindow*>(data)->sc_failed();
}
void on_sc_damage(void*, zwlr_screencopy_frame_v1*, uint32_t, uint32_t, uint32_t, uint32_t) {}
void on_sc_linux_dmabuf(void*, zwlr_screencopy_frame_v1*, uint32_t, uint32_t, uint32_t) {}
void on_sc_buffer_done(void*, zwlr_screencopy_frame_v1*) {}
const zwlr_screencopy_frame_v1_listener kScListener = {
    .buffer = on_sc_buffer, .flags = on_sc_flags, .ready = on_sc_ready, .failed = on_sc_failed,
    .damage = on_sc_damage, .linux_dmabuf = on_sc_linux_dmabuf, .buffer_done = on_sc_buffer_done,
};

} // namespace

WaylandLayerWindow::~WaylandLayerWindow() { destroy(); }

void WaylandLayerWindow::destroy() noexcept {
    if (sc_map_ != nullptr && sc_map_ != MAP_FAILED) {
        munmap(sc_map_, sc_map_len_);
        sc_map_ = nullptr;
    }
    if (sc_fd_ >= 0) {
        close(sc_fd_);
        sc_fd_ = -1;
    }
    if (egl_display_ != EGL_NO_DISPLAY) {
        eglMakeCurrent(egl_display_, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
        if (popup_crop_tex_ != 0) { glDeleteTextures(1, &popup_crop_tex_); popup_crop_tex_ = 0; }
        if (pill_crop_tex_ != 0) { glDeleteTextures(1, &pill_crop_tex_); pill_crop_tex_ = 0; }
        if (backdrop_tex_ != 0) { glDeleteTextures(1, &backdrop_tex_); backdrop_tex_ = 0; }
        if (ui_tex_ != 0) { glDeleteTextures(1, &ui_tex_); ui_tex_ = 0; }
        if (lens_prog_ != 0) { glDeleteProgram(lens_prog_); lens_prog_ = 0; }
        if (blit_prog_ != 0) { glDeleteProgram(blit_prog_); blit_prog_ = 0; }
        if (vbo_ != 0) { glDeleteBuffers(1, &vbo_); vbo_ = 0; }
        if (vao_ != 0) { glDeleteVertexArrays(1, &vao_); vao_ = 0; }
        if (egl_surface_ != EGL_NO_SURFACE) { eglDestroySurface(egl_display_, egl_surface_); egl_surface_ = EGL_NO_SURFACE; }
        if (egl_context_ != EGL_NO_CONTEXT) { eglDestroyContext(egl_display_, egl_context_); egl_context_ = EGL_NO_CONTEXT; }
        eglTerminate(egl_display_);
        egl_display_ = EGL_NO_DISPLAY;
    }
    if (egl_window_ != nullptr) { wl_egl_window_destroy(egl_window_); egl_window_ = nullptr; }
    if (layer_surface_ != nullptr) { zwlr_layer_surface_v1_destroy(layer_surface_); layer_surface_ = nullptr; }
    if (surface_ != nullptr) { wl_surface_destroy(surface_); surface_ = nullptr; }
    if (pointer_ != nullptr) { wl_pointer_destroy(pointer_); pointer_ = nullptr; }
    if (seat_ != nullptr) { wl_seat_destroy(seat_); seat_ = nullptr; }
    if (screencopy_mgr_ != nullptr) { zwlr_screencopy_manager_v1_destroy(screencopy_mgr_); screencopy_mgr_ = nullptr; }
    if (output_ != nullptr) { wl_output_destroy(output_); output_ = nullptr; }
    if (layer_shell_ != nullptr) { zwlr_layer_shell_v1_destroy(layer_shell_); layer_shell_ = nullptr; }
    if (compositor_ != nullptr) { wl_compositor_destroy(compositor_); compositor_ = nullptr; }
    if (registry_ != nullptr) { wl_registry_destroy(registry_); registry_ = nullptr; }
    if (display_ != nullptr) { wl_display_disconnect(display_); display_ = nullptr; }
}

void WaylandLayerWindow::handle_global(wl_registry* reg, uint32_t name, const char* iface, uint32_t ver) {
    if (std::strcmp(iface, wl_compositor_interface.name) == 0) {
        compositor_ = static_cast<wl_compositor*>(wl_registry_bind(reg, name, &wl_compositor_interface, 4));
    } else if (std::strcmp(iface, wl_shm_interface.name) == 0 && shm_ == nullptr) {
        shm_ = static_cast<wl_shm*>(wl_registry_bind(reg, name, &wl_shm_interface, 1));
    } else if (std::strcmp(iface, wl_output_interface.name) == 0 && output_ == nullptr) {
        output_ = static_cast<wl_output*>(wl_registry_bind(reg, name, &wl_output_interface, std::min(ver, 3u)));
    } else if (std::strcmp(iface, zwlr_layer_shell_v1_interface.name) == 0) {
        layer_shell_ = static_cast<zwlr_layer_shell_v1*>(
            wl_registry_bind(reg, name, &zwlr_layer_shell_v1_interface, std::min(ver, 4u)));
    } else if (std::strcmp(iface, zwlr_screencopy_manager_v1_interface.name) == 0 && screencopy_mgr_ == nullptr) {
        screencopy_mgr_ = static_cast<zwlr_screencopy_manager_v1*>(
            wl_registry_bind(reg, name, &zwlr_screencopy_manager_v1_interface, std::min(ver, 3u)));
    } else if (std::strcmp(iface, wl_seat_interface.name) == 0 && seat_ == nullptr) {
        seat_ = static_cast<wl_seat*>(wl_registry_bind(reg, name, &wl_seat_interface, std::min(ver, 7u)));
        wl_seat_add_listener(seat_, &kSeatListener, this);
    }
}

void WaylandLayerWindow::handle_seat_capabilities(uint32_t caps) {
    if ((caps & WL_SEAT_CAPABILITY_POINTER) != 0 && pointer_ == nullptr) {
        pointer_ = wl_seat_get_pointer(seat_);
        wl_pointer_add_listener(pointer_, &kPointerListener, this);
    }
}

void WaylandLayerWindow::handle_layer_configure(uint32_t serial, uint32_t width, uint32_t height) {
    zwlr_layer_surface_v1_ack_configure(layer_surface_, serial);
    if (width > 0) width_ = width;
    if (height > 0) height_ = height;
    if (egl_window_ != nullptr) {
        wl_egl_window_resize(egl_window_, static_cast<int>(width_), static_cast<int>(height_), 0, 0);
    }
}

void WaylandLayerWindow::handle_layer_closed() {
    closed_ = true;
    HyprlithicInputEvent ev{}; ev.type = 5;
    events_.push(ev);
}

void WaylandLayerWindow::push_event(const HyprlithicInputEvent& ev) {
    HyprlithicInputEvent out = ev;
    if (ev.type == 1 || ev.type == 3) { pointer_x_ = ev.x; pointer_y_ = ev.y; }
    else if (ev.type == 4) { out.x = pointer_x_; out.y = pointer_y_; }
    events_.push(out);
}

void WaylandLayerWindow::sc_buffer(uint32_t fmt, uint32_t w, uint32_t h, uint32_t stride) {
    sc_fmt_ = fmt; sc_w_ = w; sc_h_ = h; sc_stride_ = stride;
}
void WaylandLayerWindow::sc_ready() { sc_done_ = true; sc_ok_ = true; }
void WaylandLayerWindow::sc_failed() { sc_done_ = true; sc_ok_ = false; }

bool WaylandLayerWindow::recapture_backdrop(int32_t output_x, int32_t output_y) {
    if (screencopy_mgr_ == nullptr || output_ == nullptr || shm_ == nullptr) {
        return false;
    }
    sc_done_ = false; sc_ok_ = false;
    sc_w_ = 0; sc_h_ = 0; sc_stride_ = 0;

    zwlr_screencopy_frame_v1* frame = zwlr_screencopy_manager_v1_capture_output_region(
        screencopy_mgr_, 0, output_, output_x, output_y, static_cast<int32_t>(width_), static_cast<int32_t>(height_));
    zwlr_screencopy_frame_v1_add_listener(frame, &kScListener, this);
    wl_display_roundtrip(display_);

    if (sc_w_ == 0 || sc_h_ == 0 || sc_stride_ == 0) {
        zwlr_screencopy_frame_v1_destroy(frame);
        return false;
    }
    const size_t size = static_cast<size_t>(sc_stride_) * static_cast<size_t>(sc_h_);
    sc_fd_ = create_shm_file(size);
    if (sc_fd_ < 0) {
        zwlr_screencopy_frame_v1_destroy(frame);
        return false;
    }
    sc_map_ = mmap(nullptr, size, PROT_READ | PROT_WRITE, MAP_SHARED, sc_fd_, 0);
    sc_map_len_ = size;
    if (sc_map_ == MAP_FAILED) {
        close(sc_fd_); sc_fd_ = -1; sc_map_ = nullptr;
        zwlr_screencopy_frame_v1_destroy(frame);
        return false;
    }

    wl_shm_pool* pool = wl_shm_create_pool(shm_, sc_fd_, static_cast<int32_t>(size));
    wl_buffer* buf = wl_shm_pool_create_buffer(pool, 0, static_cast<int32_t>(sc_w_),
                                               static_cast<int32_t>(sc_h_), static_cast<int32_t>(sc_stride_), sc_fmt_);
    zwlr_screencopy_frame_v1_copy(frame, buf);
    while (!sc_done_ && wl_display_dispatch(display_) >= 0) {}

    bool ok = sc_ok_;
    if (ok) {
        const auto* src = static_cast<const uint8_t*>(sc_map_);
        backdrop_rgba_.resize(static_cast<size_t>(sc_w_) * static_cast<size_t>(sc_h_) * 4u);
        for (uint32_t y = 0; y < sc_h_; ++y) {
            const uint8_t* sr = src + static_cast<size_t>(y) * static_cast<size_t>(sc_stride_);
            uint8_t* dr = backdrop_rgba_.data() + static_cast<size_t>(y) * static_cast<size_t>(sc_w_) * 4u;
            for (uint32_t x = 0; x < sc_w_; ++x) {
                // ARGB8888/XRGB8888 (little-endian BGRA) -> RGBA8
                dr[x * 4 + 0] = sr[x * 4 + 2];
                dr[x * 4 + 1] = sr[x * 4 + 1];
                dr[x * 4 + 2] = sr[x * 4 + 0];
                dr[x * 4 + 3] = 255;
            }
        }
        if (egl_display_ != EGL_NO_DISPLAY && eglMakeCurrent(egl_display_, egl_surface_, egl_surface_, egl_context_)) {
            glBindTexture(GL_TEXTURE_2D, backdrop_tex_);
            glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8,
                         static_cast<GLsizei>(sc_w_), static_cast<GLsizei>(sc_h_),
                         0, GL_RGBA, GL_UNSIGNED_BYTE, backdrop_rgba_.data());
            glGenerateMipmap(GL_TEXTURE_2D);
            has_backdrop_ = true;
            pill_crop_geom_[0] = popup_crop_geom_[0] = -1;
        }
    }

    wl_buffer_destroy(buf);
    wl_shm_pool_destroy(pool);
    zwlr_screencopy_frame_v1_destroy(frame);
    munmap(sc_map_, sc_map_len_); sc_map_ = nullptr;
    close(sc_fd_); sc_fd_ = -1;
    return ok;
}

bool WaylandLayerWindow::init(const HyprlithicLayerConfig& cfg) {
    destroy();
    width_ = cfg.width > 0 ? cfg.width : 1;
    height_ = cfg.height > 0 ? cfg.height : 1;
    margin_top_ = cfg.margin_top;
    margin_right_ = cfg.margin_right;

    display_ = wl_display_connect(nullptr);
    if (display_ == nullptr) { last_error_ = "wl_display_connect failed"; return false; }
    registry_ = wl_display_get_registry(display_);
    wl_registry_add_listener(registry_, &kRegistryListener, this);
    wl_display_roundtrip(display_);
    wl_display_roundtrip(display_);

    if (compositor_ == nullptr || layer_shell_ == nullptr) {
        last_error_ = "compositor missing wl_compositor or zwlr_layer_shell_v1";
        destroy();
        return false;
    }

    // Capture the live desktop BEFORE mapping our layer surface so liquidLens.frag
    // refracts the exact real wallpaper/dots/windows behind us (never ourselves!).
    const int32_t cap_x = std::max(0, 1920 - static_cast<int32_t>(width_) - margin_right_);
    const int32_t cap_y = std::max(0, margin_top_);
    recapture_backdrop(cap_x, cap_y);

    surface_ = wl_compositor_create_surface(compositor_);
    const char* ns = (cfg.name_space != nullptr && cfg.name_space[0] != '\0') ? cfg.name_space : "hyprlithic";
    layer_surface_ = zwlr_layer_shell_v1_get_layer_surface(layer_shell_, surface_, nullptr, cfg.layer, ns);
    if (layer_surface_ == nullptr) {
        last_error_ = "get_layer_surface failed";
        destroy();
        return false;
    }

    zwlr_layer_surface_v1_set_size(layer_surface_, width_, height_);
    zwlr_layer_surface_v1_set_anchor(layer_surface_, cfg.anchor);
    zwlr_layer_surface_v1_set_exclusive_zone(layer_surface_, cfg.exclusive_zone);
    zwlr_layer_surface_v1_set_margin(layer_surface_, cfg.margin_top, cfg.margin_right, cfg.margin_bottom, cfg.margin_left);
    zwlr_layer_surface_v1_set_keyboard_interactivity(layer_surface_, ZWLR_LAYER_SURFACE_V1_KEYBOARD_INTERACTIVITY_NONE);
    zwlr_layer_surface_v1_add_listener(layer_surface_, &kLayerListener, this);
    wl_surface_commit(surface_);
    wl_display_roundtrip(display_);

    if (!init_egl(width_, height_)) { destroy(); return false; }
    std::string shader_dir = (cfg.shader_dir != nullptr) ? cfg.shader_dir : "";
    if (!init_gl_programs(shader_dir)) { destroy(); return false; }

    // Upload the pre-captured backdrop into the newly created GL context.
    if (!backdrop_rgba_.empty() && sc_w_ > 0 && sc_h_ > 0) {
        glBindTexture(GL_TEXTURE_2D, backdrop_tex_);
        glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8,
                     static_cast<GLsizei>(sc_w_), static_cast<GLsizei>(sc_h_),
                     0, GL_RGBA, GL_UNSIGNED_BYTE, backdrop_rgba_.data());
        glGenerateMipmap(GL_TEXTURE_2D);
        has_backdrop_ = true;
    }
    return true;
}

bool WaylandLayerWindow::init_egl(uint32_t width, uint32_t height) {
    EglContext::pin_amd_igpu_env();
    egl_display_ = eglGetDisplay(reinterpret_cast<EGLNativeDisplayType>(display_));
    if (egl_display_ == EGL_NO_DISPLAY || !eglInitialize(egl_display_, nullptr, nullptr)) {
        last_error_ = "EGL init failed"; return false;
    }
    if (!eglBindAPI(EGL_OPENGL_ES_API)) { last_error_ = "eglBindAPI failed"; return false; }
    const EGLint attribs[] = {
        EGL_SURFACE_TYPE, EGL_WINDOW_BIT, EGL_RENDERABLE_TYPE, EGL_OPENGL_ES3_BIT,
        EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8, EGL_ALPHA_SIZE, 8, EGL_NONE
    };
    EGLint num = 0;
    if (!eglChooseConfig(egl_display_, attribs, &egl_config_, 1, &num) || num == 0) {
        last_error_ = "eglChooseConfig failed"; return false;
    }
    const EGLint ctx_attribs[] = { EGL_CONTEXT_MAJOR_VERSION, 3, EGL_CONTEXT_MINOR_VERSION, 0, EGL_NONE };
    egl_context_ = eglCreateContext(egl_display_, egl_config_, EGL_NO_CONTEXT, ctx_attribs);
    if (egl_context_ == EGL_NO_CONTEXT) { last_error_ = "eglCreateContext failed"; return false; }
    egl_window_ = wl_egl_window_create(surface_, static_cast<int>(width), static_cast<int>(height));
    egl_surface_ = eglCreateWindowSurface(egl_display_, egl_config_, reinterpret_cast<EGLNativeWindowType>(egl_window_), nullptr);
    if (egl_surface_ == EGL_NO_SURFACE || !eglMakeCurrent(egl_display_, egl_surface_, egl_surface_, egl_context_)) {
        last_error_ = "eglCreateWindowSurface/MakeCurrent failed"; return false;
    }
    eglSwapInterval(egl_display_, 0);
    return true;
}

bool WaylandLayerWindow::init_gl_programs(const std::string& shader_dir) {
    std::string vert, blit_frag, lens_frag;
    if (!read_text_file(shader_dir + "/fullscreen.vert", vert, last_error_) ||
        !read_text_file(shader_dir + "/blit.frag", blit_frag, last_error_) ||
        !read_text_file(shader_dir + "/liquidLens.frag", lens_frag, last_error_)) {
        return false;
    }
    blit_prog_ = link_program(vert, blit_frag, last_error_);
    if (blit_prog_ == 0) return false;
    lens_prog_ = link_program(vert, lens_frag, last_error_);
    if (lens_prog_ == 0) return false;

    static constexpr std::array<float, 24> kQuad = {
        -1.0f, -1.0f, 0.0f, 1.0f,
         1.0f, -1.0f, 1.0f, 1.0f,
         1.0f,  1.0f, 1.0f, 0.0f,
        -1.0f, -1.0f, 0.0f, 1.0f,
         1.0f,  1.0f, 1.0f, 0.0f,
        -1.0f,  1.0f, 0.0f, 0.0f,
    };
    glGenVertexArrays(1, &vao_);
    glGenBuffers(1, &vbo_);
    glBindVertexArray(vao_);
    glBindBuffer(GL_ARRAY_BUFFER, vbo_);
    glBufferData(GL_ARRAY_BUFFER, sizeof(kQuad), kQuad.data(), GL_STATIC_DRAW);
    glEnableVertexAttribArray(0);
    glVertexAttribPointer(0, 2, GL_FLOAT, GL_FALSE, 4 * sizeof(float), nullptr);
    glEnableVertexAttribArray(1);
    glVertexAttribPointer(1, 2, GL_FLOAT, GL_FALSE, 4 * sizeof(float), reinterpret_cast<const void*>(2 * sizeof(float)));
    glBindVertexArray(0);

    glGenTextures(1, &ui_tex_);
    glBindTexture(GL_TEXTURE_2D, ui_tex_);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);

    glGenTextures(1, &backdrop_tex_);
    glBindTexture(GL_TEXTURE_2D, backdrop_tex_);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR_MIPMAP_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    return true;
}

void WaylandLayerWindow::draw_glass_region(const GlassRegion& r, const HyprlithicThemeColors& theme) {
    if (!has_backdrop_ || r.w <= 1.0f || r.h <= 1.0f || r.opacity <= 0.01f) return;

    const int rx = std::clamp(static_cast<int>(r.x), 0, static_cast<int>(sc_w_));
    const int ry = std::clamp(static_cast<int>(r.y), 0, static_cast<int>(sc_h_));
    const int rw = std::clamp(static_cast<int>(r.w), 1, static_cast<int>(sc_w_) - rx);
    const int rh = std::clamp(static_cast<int>(r.h), 1, static_cast<int>(sc_h_) - ry);

    // Cache cropped mipmapped backdrop texture per region (pill vs popup) so animations cost ~0 CPU!
    const bool is_pill = r.h <= 60.0f;
    GLuint& region_tex = is_pill ? pill_crop_tex_ : popup_crop_tex_;
    int (&cached_geom)[4] = is_pill ? pill_crop_geom_ : popup_crop_geom_;
    if (region_tex == 0) {
        glGenTextures(1, &region_tex);
        glBindTexture(GL_TEXTURE_2D, region_tex);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR_MIPMAP_LINEAR);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    }
    if (cached_geom[0] != rx || cached_geom[1] != ry || cached_geom[2] != rw || cached_geom[3] != rh) {
        std::vector<uint8_t> crop(static_cast<size_t>(rw) * static_cast<size_t>(rh) * 4u);
        for (int y = 0; y < rh; ++y) {
            const uint8_t* src = backdrop_rgba_.data() + (static_cast<size_t>(ry + y) * sc_w_ + static_cast<size_t>(rx)) * 4u;
            std::memcpy(crop.data() + static_cast<size_t>(y) * rw * 4u, src, static_cast<size_t>(rw) * 4u);
        }
        glBindTexture(GL_TEXTURE_2D, region_tex);
        glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8, rw, rh, 0, GL_RGBA, GL_UNSIGNED_BYTE, crop.data());
        glGenerateMipmap(GL_TEXTURE_2D);
        cached_geom[0] = rx; cached_geom[1] = ry; cached_geom[2] = rw; cached_geom[3] = rh;
    }

    // GL viewport origin is bottom-left!
    const int gl_y = static_cast<int>(height_) - (ry + rh);
    glViewport(rx, gl_y, rw, rh);

    glUseProgram(lens_prog_);
    const float radii[4] = { r.radius, r.radius, r.radius, r.radius };
    const float wash[4] = { theme.base_wash[0], theme.base_wash[1], theme.base_wash[2], theme.glass_tint_strength };
    const float zero2[2] = { 0.0f, 0.0f };
    glUniform4fv(glGetUniformLocation(lens_prog_, "uRadii"), 1, radii);
    glUniform4fv(glGetUniformLocation(lens_prog_, "uWash"), 1, wash);
    glUniform1f(glGetUniformLocation(lens_prog_, "uOpacity"), r.opacity);
    glUniform2f(glGetUniformLocation(lens_prog_, "uSize"), static_cast<float>(rw), static_cast<float>(rh));
    glUniform1f(glGetUniformLocation(lens_prog_, "uRimWidth"), theme.glass_rim_width);
    glUniform1f(glGetUniformLocation(lens_prog_, "uPull"), theme.glass_pull);
    glUniform1f(glGetUniformLocation(lens_prog_, "uSplit"), theme.glass_split);
    glUniform1f(glGetUniformLocation(lens_prog_, "uHaze"), theme.glass_haze);
    glUniform1f(glGetUniformLocation(lens_prog_, "uVividness"), theme.glass_vividness);
    glUniform1f(glGetUniformLocation(lens_prog_, "uSheen"), theme.glass_sheen);
    glUniform2fv(glGetUniformLocation(lens_prog_, "uFlares"), 1, zero2);
    glUniform2fv(glGetUniformLocation(lens_prog_, "uHangs"), 1, zero2);
    glUniform1f(glGetUniformLocation(lens_prog_, "uEdge"), 0.0f);
    glActiveTexture(GL_TEXTURE0);
    glBindTexture(GL_TEXTURE_2D, region_tex);
    glUniform1i(glGetUniformLocation(lens_prog_, "uBackdrop"), 0);

    glBindVertexArray(vao_);
    glDrawArrays(GL_TRIANGLES, 0, 6);
    glBindVertexArray(0);
}

bool WaylandLayerWindow::poll_event(HyprlithicInputEvent& out_event, int timeout_ms) {
    if (!events_.empty()) { out_event = events_.front(); events_.pop(); return true; }
    if (display_ == nullptr || closed_) return false;
    wl_display_dispatch_pending(display_);
    wl_display_flush(display_);
    if (events_.empty() && timeout_ms > 0) {
        pollfd pfd{}; pfd.fd = wl_display_get_fd(display_); pfd.events = POLLIN;
        if (::poll(&pfd, 1, timeout_ms) > 0 && (pfd.revents & POLLIN) != 0) {
            wl_display_dispatch(display_);
        }
    } else {
        wl_display_dispatch_pending(display_);
    }
    if (!events_.empty()) { out_event = events_.front(); events_.pop(); return true; }
    return false;
}

bool WaylandLayerWindow::resize(uint32_t width, uint32_t height) {
    if (layer_surface_ == nullptr || egl_window_ == nullptr) return false;
    width_ = width; height_ = height;
    zwlr_layer_surface_v1_set_size(layer_surface_, width_, height_);
    wl_egl_window_resize(egl_window_, static_cast<int>(width_), static_cast<int>(height_), 0, 0);
    wl_surface_commit(surface_);
    wl_display_flush(display_);
    return true;
}

bool WaylandLayerWindow::present_glass_and_ui(const uint8_t* rgba_pixels,
                                              uint32_t width,
                                              uint32_t height,
                                              const ResourcesLayoutResult& layout,
                                              const HyprlithicThemeColors& theme) {
    if (egl_display_ == EGL_NO_DISPLAY || rgba_pixels == nullptr) return false;
    if (!eglMakeCurrent(egl_display_, egl_surface_, egl_surface_, egl_context_)) {
        last_error_ = "eglMakeCurrent failed"; return false;
    }

    glViewport(0, 0, static_cast<GLsizei>(width_), static_cast<GLsizei>(height_));
    glClearColor(0.0f, 0.0f, 0.0f, 0.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    glEnable(GL_BLEND);
    glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);

    // 1. REAL GPU Liquid Glass pass (wlr-screencopy backdrop warped via liquidLens.frag!)
    draw_glass_region(layout.pill_glass, theme);
    if (layout.has_popup_glass) {
        draw_glass_region(layout.popup_glass, theme);
    }

    // 2. Crisp Material 3 Expressive + Material Symbols + Google Sans Flex overlay pass
    glViewport(0, 0, static_cast<GLsizei>(width_), static_cast<GLsizei>(height_));
    glActiveTexture(GL_TEXTURE0);
    glBindTexture(GL_TEXTURE_2D, ui_tex_);
    glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8,
                 static_cast<GLsizei>(width), static_cast<GLsizei>(height),
                 0, GL_RGBA, GL_UNSIGNED_BYTE, rgba_pixels);

    glUseProgram(blit_prog_);
    glUniform1i(glGetUniformLocation(blit_prog_, "uTexture"), 0);
    glUniform1f(glGetUniformLocation(blit_prog_, "uOpacity"), 1.0f);
    glBindVertexArray(vao_);
    glDrawArrays(GL_TRIANGLES, 0, 6);
    glBindVertexArray(0);

    return eglSwapBuffers(egl_display_, egl_surface_) == EGL_TRUE;
}

} // namespace hyprlithic::render
