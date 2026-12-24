#include "wayland_layer.hpp"
#include "egl_context.hpp"
extern "C" {
#define namespace wl_namespace
#include "wlr-layer-shell-unstable-v1-client-protocol.h"
#undef namespace
}

#include <poll.h>
#include <array>
#include <cstring>

namespace hyprlithic::render {

namespace {

void on_global(void* data, wl_registry* reg, uint32_t name, const char* iface, uint32_t ver) {
    static_cast<WaylandLayerWindow*>(data)->handle_global(reg, name, iface, ver);
}

void on_global_remove(void*, wl_registry*, uint32_t) {}

const wl_registry_listener kRegistryListener = {
    .global = on_global,
    .global_remove = on_global_remove,
};

void on_layer_configure(void* data, zwlr_layer_surface_v1*, uint32_t serial, uint32_t w, uint32_t h) {
    static_cast<WaylandLayerWindow*>(data)->handle_layer_configure(serial, w, h);
}

void on_layer_closed(void* data, zwlr_layer_surface_v1*) {
    static_cast<WaylandLayerWindow*>(data)->handle_layer_closed();
}

const zwlr_layer_surface_v1_listener kLayerListener = {
    .configure = on_layer_configure,
    .closed = on_layer_closed,
};

void on_pointer_enter(void* data, wl_pointer*, uint32_t, wl_surface*, wl_fixed_t sx, wl_fixed_t sy) {
    HyprlithicInputEvent ev{};
    ev.type = 1;
    ev.x = wl_fixed_to_double(sx);
    ev.y = wl_fixed_to_double(sy);
    static_cast<WaylandLayerWindow*>(data)->push_event(ev);
}

void on_pointer_leave(void* data, wl_pointer*, uint32_t, wl_surface*) {
    HyprlithicInputEvent ev{};
    ev.type = 2;
    static_cast<WaylandLayerWindow*>(data)->push_event(ev);
}

void on_pointer_motion(void* data, wl_pointer*, uint32_t, wl_fixed_t sx, wl_fixed_t sy) {
    HyprlithicInputEvent ev{};
    ev.type = 3;
    ev.x = wl_fixed_to_double(sx);
    ev.y = wl_fixed_to_double(sy);
    static_cast<WaylandLayerWindow*>(data)->push_event(ev);
}

void on_pointer_button(void* data, wl_pointer*, uint32_t, uint32_t, uint32_t btn, uint32_t state) {
    HyprlithicInputEvent ev{};
    ev.type = 4;
    ev.button = btn;
    ev.pressed = (state == WL_POINTER_BUTTON_STATE_PRESSED) ? 1u : 0u;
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
    .enter = on_pointer_enter,
    .leave = on_pointer_leave,
    .motion = on_pointer_motion,
    .button = on_pointer_button,
    .axis = on_pointer_axis,
    .frame = on_pointer_frame,
    .axis_source = on_pointer_axis_source,
    .axis_stop = on_pointer_axis_stop,
    .axis_discrete = on_pointer_axis_discrete,
    .axis_value120 = on_pointer_axis_value120,
    .axis_relative_direction = on_pointer_axis_relative_direction,
};

void on_seat_capabilities(void* data, wl_seat*, uint32_t caps) {
    static_cast<WaylandLayerWindow*>(data)->handle_seat_capabilities(caps);
}

void on_seat_name(void*, wl_seat*, const char*) {}

const wl_seat_listener kSeatListener = {
    .capabilities = on_seat_capabilities,
    .name = on_seat_name,
};

} // namespace

WaylandLayerWindow::~WaylandLayerWindow() {
    destroy();
}

void WaylandLayerWindow::destroy() noexcept {
    if (egl_display_ != EGL_NO_DISPLAY) {
        eglMakeCurrent(egl_display_, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
        if (ui_tex_ != 0) {
            glDeleteTextures(1, &ui_tex_);
            ui_tex_ = 0;
        }
        if (blit_prog_ != 0) {
            glDeleteProgram(blit_prog_);
            blit_prog_ = 0;
        }
        if (vbo_ != 0) {
            glDeleteBuffers(1, &vbo_);
            vbo_ = 0;
        }
        if (vao_ != 0) {
            glDeleteVertexArrays(1, &vao_);
            vao_ = 0;
        }
        if (egl_surface_ != EGL_NO_SURFACE) {
            eglDestroySurface(egl_display_, egl_surface_);
            egl_surface_ = EGL_NO_SURFACE;
        }
        if (egl_context_ != EGL_NO_CONTEXT) {
            eglDestroyContext(egl_display_, egl_context_);
            egl_context_ = EGL_NO_CONTEXT;
        }
        eglTerminate(egl_display_);
        egl_display_ = EGL_NO_DISPLAY;
    }
    if (egl_window_ != nullptr) {
        wl_egl_window_destroy(egl_window_);
        egl_window_ = nullptr;
    }
    if (layer_surface_ != nullptr) {
        zwlr_layer_surface_v1_destroy(layer_surface_);
        layer_surface_ = nullptr;
    }
    if (surface_ != nullptr) {
        wl_surface_destroy(surface_);
        surface_ = nullptr;
    }
    if (pointer_ != nullptr) {
        wl_pointer_destroy(pointer_);
        pointer_ = nullptr;
    }
    if (seat_ != nullptr) {
        wl_seat_destroy(seat_);
        seat_ = nullptr;
    }
    if (layer_shell_ != nullptr) {
        zwlr_layer_shell_v1_destroy(layer_shell_);
        layer_shell_ = nullptr;
    }
    if (compositor_ != nullptr) {
        wl_compositor_destroy(compositor_);
        compositor_ = nullptr;
    }
    if (registry_ != nullptr) {
        wl_registry_destroy(registry_);
        registry_ = nullptr;
    }
    if (display_ != nullptr) {
        wl_display_disconnect(display_);
        display_ = nullptr;
    }
}

void WaylandLayerWindow::handle_global(wl_registry* reg, uint32_t name, const char* iface, uint32_t ver) {
    if (std::strcmp(iface, wl_compositor_interface.name) == 0) {
        compositor_ = static_cast<wl_compositor*>(wl_registry_bind(reg, name, &wl_compositor_interface, 4));
    } else if (std::strcmp(iface, zwlr_layer_shell_v1_interface.name) == 0) {
        uint32_t bind_ver = ver < 4 ? ver : 4;
        layer_shell_ = static_cast<zwlr_layer_shell_v1*>(
            wl_registry_bind(reg, name, &zwlr_layer_shell_v1_interface, bind_ver));
    } else if (std::strcmp(iface, wl_seat_interface.name) == 0 && seat_ == nullptr) {
        uint32_t bind_ver = ver < 7 ? ver : 7;
        seat_ = static_cast<wl_seat*>(wl_registry_bind(reg, name, &wl_seat_interface, bind_ver));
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
    configured_ = true;
}

void WaylandLayerWindow::handle_layer_closed() {
    closed_ = true;
    HyprlithicInputEvent ev{};
    ev.type = 5;
    events_.push(ev);
}

void WaylandLayerWindow::push_event(const HyprlithicInputEvent& ev) {
    HyprlithicInputEvent out = ev;
    if (ev.type == 1 || ev.type == 3) {
        pointer_x_ = ev.x;
        pointer_y_ = ev.y;
    } else if (ev.type == 4) {
        out.x = pointer_x_;
        out.y = pointer_y_;
    }
    events_.push(out);
}

bool WaylandLayerWindow::init(const HyprlithicLayerConfig& cfg) {
    destroy();
    width_ = cfg.width > 0 ? cfg.width : 1;
    height_ = cfg.height > 0 ? cfg.height : 1;

    display_ = wl_display_connect(nullptr);
    if (display_ == nullptr) {
        last_error_ = "wl_display_connect failed";
        return false;
    }
    registry_ = wl_display_get_registry(display_);
    wl_registry_add_listener(registry_, &kRegistryListener, this);
    wl_display_roundtrip(display_);
    wl_display_roundtrip(display_);

    if (compositor_ == nullptr || layer_shell_ == nullptr) {
        last_error_ = "compositor missing wl_compositor or zwlr_layer_shell_v1";
        destroy();
        return false;
    }

    surface_ = wl_compositor_create_surface(compositor_);
    const char* ns = (cfg.name_space != nullptr && cfg.name_space[0] != '\0') ? cfg.name_space : "hyprlithic";
    layer_surface_ = zwlr_layer_shell_v1_get_layer_surface(
        layer_shell_, surface_, nullptr, cfg.layer, ns);
    if (layer_surface_ == nullptr) {
        last_error_ = "zwlr_layer_shell_v1_get_layer_surface failed";
        destroy();
        return false;
    }

    zwlr_layer_surface_v1_set_size(layer_surface_, width_, height_);
    zwlr_layer_surface_v1_set_anchor(layer_surface_, cfg.anchor);
    zwlr_layer_surface_v1_set_exclusive_zone(layer_surface_, cfg.exclusive_zone);
    zwlr_layer_surface_v1_set_margin(
        layer_surface_, cfg.margin_top, cfg.margin_right, cfg.margin_bottom, cfg.margin_left);
    zwlr_layer_surface_v1_set_keyboard_interactivity(layer_surface_, ZWLR_LAYER_SURFACE_V1_KEYBOARD_INTERACTIVITY_NONE);
    zwlr_layer_surface_v1_add_listener(layer_surface_, &kLayerListener, this);
    wl_surface_commit(surface_);
    wl_display_roundtrip(display_);

    if (!init_egl(width_, height_)) {
        destroy();
        return false;
    }
    std::string shader_dir = (cfg.shader_dir != nullptr) ? cfg.shader_dir : "";
    if (!init_gl_blit(shader_dir)) {
        destroy();
        return false;
    }
    return true;
}

bool WaylandLayerWindow::init_egl(uint32_t width, uint32_t height) {
    egl_display_ = eglGetDisplay(reinterpret_cast<EGLNativeDisplayType>(display_));
    if (egl_display_ == EGL_NO_DISPLAY || !eglInitialize(egl_display_, nullptr, nullptr)) {
        last_error_ = "EGL initialization failed on Wayland display";
        return false;
    }
    if (!eglBindAPI(EGL_OPENGL_ES_API)) {
        last_error_ = "eglBindAPI failed";
        return false;
    }

    const EGLint attribs[] = {
        EGL_SURFACE_TYPE, EGL_WINDOW_BIT,
        EGL_RENDERABLE_TYPE, EGL_OPENGL_ES3_BIT,
        EGL_RED_SIZE, 8,
        EGL_GREEN_SIZE, 8,
        EGL_BLUE_SIZE, 8,
        EGL_ALPHA_SIZE, 8,
        EGL_NONE
    };
    EGLint num = 0;
    if (!eglChooseConfig(egl_display_, attribs, &egl_config_, 1, &num) || num == 0) {
        last_error_ = "eglChooseConfig failed for Wayland RGBA8 window";
        return false;
    }
    const EGLint ctx_attribs[] = {
        EGL_CONTEXT_MAJOR_VERSION, 3,
        EGL_CONTEXT_MINOR_VERSION, 0,
        EGL_NONE
    };
    egl_context_ = eglCreateContext(egl_display_, egl_config_, EGL_NO_CONTEXT, ctx_attribs);
    if (egl_context_ == EGL_NO_CONTEXT) {
        last_error_ = "eglCreateContext failed";
        return false;
    }

    egl_window_ = wl_egl_window_create(surface_, static_cast<int>(width), static_cast<int>(height));
    egl_surface_ = eglCreateWindowSurface(
        egl_display_, egl_config_, reinterpret_cast<EGLNativeWindowType>(egl_window_), nullptr);
    if (egl_surface_ == EGL_NO_SURFACE || !eglMakeCurrent(egl_display_, egl_surface_, egl_surface_, egl_context_)) {
        last_error_ = "eglCreateWindowSurface/MakeCurrent failed";
        return false;
    }
    eglSwapInterval(egl_display_, 1);
    return true;
}

bool WaylandLayerWindow::init_gl_blit(const std::string& shader_dir) {
    std::string vert, frag;
    if (!read_text_file(shader_dir + "/fullscreen.vert", vert, last_error_) ||
        !read_text_file(shader_dir + "/blit.frag", frag, last_error_)) {
        return false;
    }
    blit_prog_ = link_program(vert, frag, last_error_);
    if (blit_prog_ == 0) {
        return false;
    }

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
    glVertexAttribPointer(1, 2, GL_FLOAT, GL_FALSE, 4 * sizeof(float),
                          reinterpret_cast<const void*>(2 * sizeof(float)));
    glBindVertexArray(0);

    glGenTextures(1, &ui_tex_);
    glBindTexture(GL_TEXTURE_2D, ui_tex_);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    return true;
}

bool WaylandLayerWindow::poll_event(HyprlithicInputEvent& out_event, int timeout_ms) {
    if (!events_.empty()) {
        out_event = events_.front();
        events_.pop();
        return true;
    }
    if (display_ == nullptr || closed_) {
        return false;
    }
    wl_display_dispatch_pending(display_);
    wl_display_flush(display_);

    if (events_.empty() && timeout_ms > 0) {
        pollfd pfd{};
        pfd.fd = wl_display_get_fd(display_);
        pfd.events = POLLIN;
        if (::poll(&pfd, 1, timeout_ms) > 0 && (pfd.revents & POLLIN) != 0) {
            wl_display_dispatch(display_);
        }
    } else {
        wl_display_dispatch_pending(display_);
    }

    if (!events_.empty()) {
        out_event = events_.front();
        events_.pop();
        return true;
    }
    return false;
}

bool WaylandLayerWindow::resize(uint32_t width, uint32_t height) {
    if (layer_surface_ == nullptr || egl_window_ == nullptr) {
        return false;
    }
    width_ = width;
    height_ = height;
    zwlr_layer_surface_v1_set_size(layer_surface_, width_, height_);
    wl_egl_window_resize(egl_window_, static_cast<int>(width_), static_cast<int>(height_), 0, 0);
    wl_surface_commit(surface_);
    wl_display_flush(display_);
    return true;
}

bool WaylandLayerWindow::present_rgba(const uint8_t* rgba_pixels,
                                      uint32_t width,
                                      uint32_t height,
                                      const HyprlithicGlassParams*) {
    if (egl_display_ == EGL_NO_DISPLAY || rgba_pixels == nullptr) {
        return false;
    }
    if (!eglMakeCurrent(egl_display_, egl_surface_, egl_surface_, egl_context_)) {
        last_error_ = "eglMakeCurrent failed in present_rgba";
        return false;
    }
    glViewport(0, 0, static_cast<GLsizei>(width_), static_cast<GLsizei>(height_));
    glClearColor(0.0f, 0.0f, 0.0f, 0.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    glEnable(GL_BLEND);
    glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);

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
