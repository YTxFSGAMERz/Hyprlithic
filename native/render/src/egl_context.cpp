#include "egl_context.hpp"

#include <EGL/eglext.h>
#include <dirent.h>
#include <unistd.h>

#include <algorithm>
#include <cctype>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <sstream>
#include <vector>

#ifndef EGL_PLATFORM_DEVICE_EXT
#define EGL_PLATFORM_DEVICE_EXT 0x313F
#endif
#ifndef EGL_DRM_RENDER_NODE_FILE_EXT
#define EGL_DRM_RENDER_NODE_FILE_EXT 0x3377
#endif
#ifndef EGL_DRM_DEVICE_FILE_EXT
#define EGL_DRM_DEVICE_FILE_EXT 0x3233
#endif
#ifndef EGL_PLATFORM_WAYLAND_KHR
#define EGL_PLATFORM_WAYLAND_KHR 0x31D8
#endif
#ifndef EGL_PLATFORM_WAYLAND_EXT
#define EGL_PLATFORM_WAYLAND_EXT 0x31D8
#endif

namespace hyprlithic::render {

namespace {

std::string to_lower_copy(std::string s) {
    for (char& ch : s) {
        ch = static_cast<char>(std::tolower(static_cast<unsigned char>(ch)));
    }
    return s;
}

std::string read_sysfs_trimmed(const std::string& path) {
    std::ifstream in(path);
    if (!in) {
        return {};
    }
    std::string val;
    std::getline(in, val);
    while (!val.empty() && std::isspace(static_cast<unsigned char>(val.back()))) {
        val.pop_back();
    }
    return val;
}

template <size_t N>
void copy_cstr(char (&dst)[N], const char* src) {
    if (src == nullptr) {
        dst[0] = '\0';
        return;
    }
    const size_t len = std::min(N - 1, std::strlen(src));
    std::memcpy(dst, src, len);
    dst[len] = '\0';
}

EGLDisplay acquire_wayland_egl_display(wl_display* wl_disp) {
    const char* client_exts = eglQueryString(EGL_NO_DISPLAY, EGL_EXTENSIONS);
    if (client_exts != nullptr &&
        std::strstr(client_exts, "EGL_EXT_platform_wayland") != nullptr) {
        auto get_platform = reinterpret_cast<PFNEGLGETPLATFORMDISPLAYEXTPROC>(
            eglGetProcAddress("eglGetPlatformDisplayEXT"));
        if (get_platform != nullptr) {
            EGLDisplay disp = get_platform(EGL_PLATFORM_WAYLAND_EXT, wl_disp, nullptr);
            if (disp != EGL_NO_DISPLAY) {
                return disp;
            }
        }
    }
    if (client_exts != nullptr &&
        std::strstr(client_exts, "EGL_KHR_platform_wayland") != nullptr) {
        auto get_platform = reinterpret_cast<PFNEGLGETPLATFORMDISPLAYPROC>(
            eglGetProcAddress("eglGetPlatformDisplay"));
        if (get_platform != nullptr) {
            EGLDisplay disp = get_platform(EGL_PLATFORM_WAYLAND_KHR, wl_disp, nullptr);
            if (disp != EGL_NO_DISPLAY) {
                return disp;
            }
        }
    }
    return eglGetDisplay(reinterpret_cast<EGLNativeDisplayType>(wl_disp));
}

EGLDisplay acquire_headless_amd_display(const std::string& amd_node) {
    const char* client_exts = eglQueryString(EGL_NO_DISPLAY, EGL_EXTENSIONS);
    if (!amd_node.empty() && client_exts != nullptr &&
        std::strstr(client_exts, "EGL_EXT_device_enumeration") != nullptr &&
        std::strstr(client_exts, "EGL_EXT_platform_device") != nullptr) {
        auto query_devices = reinterpret_cast<PFNEGLQUERYDEVICESEXTPROC>(
            eglGetProcAddress("eglQueryDevicesEXT"));
        auto query_dev_str = reinterpret_cast<PFNEGLQUERYDEVICESTRINGEXTPROC>(
            eglGetProcAddress("eglQueryDeviceStringEXT"));
        auto get_platform = reinterpret_cast<PFNEGLGETPLATFORMDISPLAYEXTPROC>(
            eglGetProcAddress("eglGetPlatformDisplayEXT"));
        if (query_devices != nullptr && query_dev_str != nullptr && get_platform != nullptr) {
            EGLint count = 0;
            if (query_devices(0, nullptr, &count) && count > 0) {
                std::vector<EGLDeviceEXT> devices(static_cast<size_t>(count));
                EGLint returned = 0;
                if (query_devices(count, devices.data(), &returned)) {
                    for (EGLint i = 0; i < returned; ++i) {
                        const char* rnode = query_dev_str(devices[static_cast<size_t>(i)],
                                                          EGL_DRM_RENDER_NODE_FILE_EXT);
                        if (rnode != nullptr && amd_node == rnode) {
                            EGLDisplay disp = get_platform(EGL_PLATFORM_DEVICE_EXT,
                                                           devices[static_cast<size_t>(i)],
                                                           nullptr);
                            if (disp != EGL_NO_DISPLAY) {
                                return disp;
                            }
                        }
                    }
                }
            }
        }
    }

    auto get_platform = reinterpret_cast<PFNEGLGETPLATFORMDISPLAYEXTPROC>(
        eglGetProcAddress("eglGetPlatformDisplayEXT"));
    if (get_platform != nullptr) {
        EGLDisplay disp = get_platform(EGL_PLATFORM_SURFACELESS_MESA, EGL_DEFAULT_DISPLAY, nullptr);
        if (disp != EGL_NO_DISPLAY) {
            return disp;
        }
    }
    return eglGetDisplay(EGL_DEFAULT_DISPLAY);
}

} // namespace

EglContext::~EglContext() {
    destroy();
}

std::string EglContext::find_amd_render_node() {
    DIR* dir = opendir("/sys/class/drm");
    if (dir == nullptr) {
        return {};
    }
    std::vector<std::string> candidates;
    while (struct dirent* ent = readdir(dir)) {
        if (std::strncmp(ent->d_name, "renderD", 7) == 0) {
            candidates.emplace_back(ent->d_name);
        }
    }
    closedir(dir);
    std::sort(candidates.begin(), candidates.end());
    for (const auto& name : candidates) {
        const std::string vendor = to_lower_copy(
            read_sysfs_trimmed("/sys/class/drm/" + name + "/device/vendor"));
        if (vendor == "0x1002") {
            return "/dev/dri/" + name;
        }
    }
    return {};
}

void EglContext::pin_amd_igpu_env() {
    constexpr const char* kMesaVendor = "/usr/share/glvnd/egl_vendor.d/50_mesa.json";
    if (access(kMesaVendor, R_OK) == 0) {
        // Override unconditionally if unset OR if vendor list didn't restrict away NVIDIA.
        const char* cur = std::getenv("__EGL_VENDOR_LIBRARY_FILENAMES");
        const std::string cur_lower = to_lower_copy(cur != nullptr ? cur : "");
        if (cur_lower.empty() || cur_lower.find("nvidia") != std::string::npos) {
            setenv("__EGL_VENDOR_LIBRARY_FILENAMES", kMesaVendor, 1);
        }
    }
    // Clear any inherited DRI_PRIME override without setting "0" (Mesa 26.2 warns "Invalid value (0) for DRI_PRIME").
    unsetenv("DRI_PRIME");
}

void EglContext::destroy() noexcept {
    if (display_ != EGL_NO_DISPLAY) {
        eglMakeCurrent(display_, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
        if (surface_ != EGL_NO_SURFACE) {
            eglDestroySurface(display_, surface_);
            surface_ = EGL_NO_SURFACE;
        }
        if (context_ != EGL_NO_CONTEXT) {
            eglDestroyContext(display_, context_);
            context_ = EGL_NO_CONTEXT;
        }
        if (owns_display_) {
            eglTerminate(display_);
            owns_display_ = false;
        }
        display_ = EGL_NO_DISPLAY;
    }
    config_ = nullptr;
    gpu_info_ = {};
}

void EglContext::populate_gpu_info() {
    gpu_info_ = {};
    copy_cstr(gpu_info_.render_node, render_node_.c_str());
    const char* vendor = reinterpret_cast<const char*>(glGetString(GL_VENDOR));
    const char* renderer = reinterpret_cast<const char*>(glGetString(GL_RENDERER));
    const char* ver = reinterpret_cast<const char*>(glGetString(GL_VERSION));
    copy_cstr(gpu_info_.vendor, vendor);
    copy_cstr(gpu_info_.renderer, renderer);
    copy_cstr(gpu_info_.gl_version, ver);

    const std::string lv = to_lower_copy(vendor != nullptr ? vendor : "");
    const std::string lr = to_lower_copy(renderer != nullptr ? renderer : "");
    gpu_info_.is_nvidia = (lv.find("nvidia") != std::string::npos ||
                           lr.find("nvidia") != std::string::npos ||
                           lr.find("geforce") != std::string::npos)
                              ? 1
                              : 0;
    gpu_info_.is_software = (lr.find("llvmpipe") != std::string::npos ||
                             lr.find("softpipe") != std::string::npos ||
                             lr.find("swrast") != std::string::npos)
                                ? 1
                                : 0;
    gpu_info_.is_amd_igpu = (lv.find("amd") != std::string::npos ||
                             lr.find("amd") != std::string::npos ||
                             lr.find("radeon") != std::string::npos ||
                             lr.find("rembrandt") != std::string::npos ||
                             lr.find("phoenix") != std::string::npos ||
                             lr.find("hawk") != std::string::npos)
                                ? 1
                                : 0;
}

bool EglContext::init_headless(std::string& err) {
    destroy();
    pin_amd_igpu_env();
    render_node_ = find_amd_render_node();

    display_ = acquire_headless_amd_display(render_node_);
    if (display_ == EGL_NO_DISPLAY) {
        err = "eglGetDisplay failed for headless AMD/Mesa context";
        return false;
    }
    owns_display_ = true;

    EGLint major = 0;
    EGLint minor = 0;
    if (!eglInitialize(display_, &major, &minor)) {
        err = "eglInitialize failed";
        destroy();
        return false;
    }
    if (!eglBindAPI(EGL_OPENGL_ES_API)) {
        err = "eglBindAPI(EGL_OPENGL_ES_API) failed";
        destroy();
        return false;
    }

    const EGLint cfg_attribs[] = {
        EGL_SURFACE_TYPE, EGL_PBUFFER_BIT,
        EGL_RENDERABLE_TYPE, EGL_OPENGL_ES3_BIT,
        EGL_RED_SIZE, 8,
        EGL_GREEN_SIZE, 8,
        EGL_BLUE_SIZE, 8,
        EGL_ALPHA_SIZE, 8,
        EGL_NONE
    };
    EGLint num_cfg = 0;
    if (!eglChooseConfig(display_, cfg_attribs, &config_, 1, &num_cfg) || num_cfg == 0) {
        const EGLint surfaceless_attribs[] = {
            EGL_RENDERABLE_TYPE, EGL_OPENGL_ES3_BIT,
            EGL_NONE
        };
        if (!eglChooseConfig(display_, surfaceless_attribs, &config_, 1, &num_cfg) || num_cfg == 0) {
            err = "eglChooseConfig failed for OpenGL ES 3";
            destroy();
            return false;
        }
    }

    const EGLint ctx_attribs[] = {
        EGL_CONTEXT_MAJOR_VERSION, 3,
        EGL_CONTEXT_MINOR_VERSION, 0,
        EGL_NONE
    };
    context_ = eglCreateContext(display_, config_, EGL_NO_CONTEXT, ctx_attribs);
    if (context_ == EGL_NO_CONTEXT) {
        err = "eglCreateContext failed for ES 3.0";
        destroy();
        return false;
    }

    if (!eglMakeCurrent(display_, EGL_NO_SURFACE, EGL_NO_SURFACE, context_)) {
        const EGLint pb_attribs[] = {
            EGL_WIDTH, 16,
            EGL_HEIGHT, 16,
            EGL_NONE
        };
        surface_ = eglCreatePbufferSurface(display_, config_, pb_attribs);
        if (surface_ == EGL_NO_SURFACE || !eglMakeCurrent(display_, surface_, surface_, context_)) {
            err = "eglMakeCurrent failed for headless context";
            destroy();
            return false;
        }
    }

    populate_gpu_info();
    return true;
}

bool EglContext::init_wayland(wl_display* wl_disp, std::string& err) {
    destroy();
    if (wl_disp == nullptr) {
        err = "wl_display is null";
        return false;
    }
    pin_amd_igpu_env();
    render_node_ = find_amd_render_node();

    display_ = acquire_wayland_egl_display(wl_disp);
    if (display_ == EGL_NO_DISPLAY) {
        err = "EGL_PLATFORM_WAYLAND display acquisition failed";
        return false;
    }
    owns_display_ = true;

    EGLint major = 0;
    EGLint minor = 0;
    if (!eglInitialize(display_, &major, &minor)) {
        err = "eglInitialize failed on Wayland display";
        destroy();
        return false;
    }
    if (!eglBindAPI(EGL_OPENGL_ES_API)) {
        err = "eglBindAPI(EGL_OPENGL_ES_API) failed";
        destroy();
        return false;
    }

    const EGLint cfg_attribs[] = {
        EGL_SURFACE_TYPE, EGL_WINDOW_BIT,
        EGL_RENDERABLE_TYPE, EGL_OPENGL_ES3_BIT,
        EGL_RED_SIZE, 8,
        EGL_GREEN_SIZE, 8,
        EGL_BLUE_SIZE, 8,
        EGL_ALPHA_SIZE, 8,
        EGL_NONE
    };
    EGLint num_cfg = 0;
    if (!eglChooseConfig(display_, cfg_attribs, &config_, 1, &num_cfg) || num_cfg == 0) {
        err = "eglChooseConfig failed for Wayland ES3 RGBA8";
        destroy();
        return false;
    }

    const EGLint ctx_attribs[] = {
        EGL_CONTEXT_MAJOR_VERSION, 3,
        EGL_CONTEXT_MINOR_VERSION, 0,
        EGL_NONE
    };
    context_ = eglCreateContext(display_, config_, EGL_NO_CONTEXT, ctx_attribs);
    if (context_ == EGL_NO_CONTEXT) {
        err = "eglCreateContext failed for Wayland ES3";
        destroy();
        return false;
    }

    if (eglMakeCurrent(display_, EGL_NO_SURFACE, EGL_NO_SURFACE, context_)) {
        populate_gpu_info();
    }
    // Always non-blocking swap interval 0; cadence gated by wl_surface.frame callbacks.
    eglSwapInterval(display_, 0);
    return true;
}

EGLSurface EglContext::create_window_surface(wl_egl_window* win, std::string& err) const {
    if (!valid() || win == nullptr) {
        err = "invalid EGL context or wl_egl_window";
        return EGL_NO_SURFACE;
    }
    EGLSurface surf = eglCreateWindowSurface(
        display_, config_, reinterpret_cast<EGLNativeWindowType>(win), nullptr);
    if (surf == EGL_NO_SURFACE) {
        err = "eglCreateWindowSurface failed";
    }
    return surf;
}

void EglContext::destroy_surface(EGLSurface surf) noexcept {
    if (display_ != EGL_NO_DISPLAY && surf != EGL_NO_SURFACE) {
        if (eglGetCurrentSurface(EGL_DRAW) == surf) {
            eglMakeCurrent(display_, EGL_NO_SURFACE, EGL_NO_SURFACE, context_);
        }
        eglDestroySurface(display_, surf);
    }
}

bool EglContext::make_current(EGLSurface surf, std::string& err) const {
    if (!valid()) {
        err = "EGL context is not initialized";
        return false;
    }
    if (!eglMakeCurrent(display_, surf, surf, context_)) {
        err = "eglMakeCurrent failed";
        return false;
    }
    if (surf != EGL_NO_SURFACE) {
        eglSwapInterval(display_, 0);
    }
    return true;
}

bool EglContext::swap_buffers(EGLSurface surf) const {
    if (!valid() || surf == EGL_NO_SURFACE) {
        return false;
    }
    eglSwapInterval(display_, 0);
    return eglSwapBuffers(display_, surf) == EGL_TRUE;
}

const char* EglContext::gl_version() const noexcept {
    if (!valid()) {
        return nullptr;
    }
    if (gpu_info_.gl_version[0] != '\0') {
        return gpu_info_.gl_version;
    }
    return reinterpret_cast<const char*>(glGetString(GL_VERSION));
}

bool read_text_file(const std::string& path, std::string& out, std::string& err) {
    std::ifstream in(path, std::ios::in | std::ios::binary);
    if (!in) {
        err = "failed to open shader file: " + path;
        return false;
    }
    std::ostringstream ss;
    ss << in.rdbuf();
    out = ss.str();
    return true;
}

GLuint compile_shader(GLenum type, const std::string& source, std::string& err) {
    GLuint shader = glCreateShader(type);
    if (shader == 0) {
        err = "glCreateShader returned 0";
        return 0;
    }
    const char* ptr = source.c_str();
    auto len = static_cast<GLint>(source.size());
    glShaderSource(shader, 1, &ptr, &len);
    glCompileShader(shader);

    GLint ok = 0;
    glGetShaderiv(shader, GL_COMPILE_STATUS, &ok);
    if (ok == GL_FALSE) {
        GLint log_len = 0;
        glGetShaderiv(shader, GL_INFO_LOG_LENGTH, &log_len);
        std::vector<char> log(static_cast<size_t>(std::max(log_len, 1)), '\0');
        glGetShaderInfoLog(shader, static_cast<GLsizei>(log.size()), nullptr, log.data());
        err = std::string("shader compile error: ") + log.data();
        glDeleteShader(shader);
        return 0;
    }
    return shader;
}

GLuint link_program(const std::string& vert_src, const std::string& frag_src, std::string& err) {
    GLuint vs = compile_shader(GL_VERTEX_SHADER, vert_src, err);
    if (vs == 0) {
        return 0;
    }
    GLuint fs = compile_shader(GL_FRAGMENT_SHADER, frag_src, err);
    if (fs == 0) {
        glDeleteShader(vs);
        return 0;
    }

    GLuint prog = glCreateProgram();
    if (prog == 0) {
        glDeleteShader(vs);
        glDeleteShader(fs);
        err = "glCreateProgram returned 0";
        return 0;
    }

    glAttachShader(prog, vs);
    glAttachShader(prog, fs);
    glLinkProgram(prog);
    glDeleteShader(vs);
    glDeleteShader(fs);

    GLint ok = 0;
    glGetProgramiv(prog, GL_LINK_STATUS, &ok);
    if (ok == GL_FALSE) {
        GLint log_len = 0;
        glGetProgramiv(prog, GL_INFO_LOG_LENGTH, &log_len);
        std::vector<char> log(static_cast<size_t>(std::max(log_len, 1)), '\0');
        glGetProgramInfoLog(prog, static_cast<GLsizei>(log.size()), nullptr, log.data());
        err = std::string("program link error: ") + log.data();
        glDeleteProgram(prog);
        return 0;
    }
    return prog;
}

} // namespace hyprlithic::render
