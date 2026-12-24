#include "egl_context.hpp"

#include <EGL/eglext.h>
#include <fstream>
#include <sstream>
#include <vector>

namespace hyprlithic::render {

EglContext::~EglContext() {
    destroy();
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
}

bool EglContext::init_headless(std::string& err) {
    destroy();

    auto get_platform = reinterpret_cast<PFNEGLGETPLATFORMDISPLAYEXTPROC>(
        eglGetProcAddress("eglGetPlatformDisplayEXT"));
    if (get_platform != nullptr) {
        display_ = get_platform(EGL_PLATFORM_SURFACELESS_MESA, EGL_DEFAULT_DISPLAY, nullptr);
    }
    if (display_ == EGL_NO_DISPLAY) {
        display_ = eglGetDisplay(EGL_DEFAULT_DISPLAY);
    }
    if (display_ == EGL_NO_DISPLAY) {
        err = "eglGetDisplay failed";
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
    EGLConfig config = nullptr;
    EGLint num_cfg = 0;
    if (!eglChooseConfig(display_, cfg_attribs, &config, 1, &num_cfg) || num_cfg == 0) {
        // Fallback: surfaceless configless context
        const EGLint surfaceless_attribs[] = {
            EGL_RENDERABLE_TYPE, EGL_OPENGL_ES3_BIT,
            EGL_NONE
        };
        if (!eglChooseConfig(display_, surfaceless_attribs, &config, 1, &num_cfg) || num_cfg == 0) {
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
    context_ = eglCreateContext(display_, config, EGL_NO_CONTEXT, ctx_attribs);
    if (context_ == EGL_NO_CONTEXT) {
        err = "eglCreateContext failed for ES 3.0";
        destroy();
        return false;
    }

    // Try making current surfaceless first; fall back to 16x16 pbuffer if required.
    if (!eglMakeCurrent(display_, EGL_NO_SURFACE, EGL_NO_SURFACE, context_)) {
        const EGLint pb_attribs[] = {
            EGL_WIDTH, 16,
            EGL_HEIGHT, 16,
            EGL_NONE
        };
        surface_ = eglCreatePbufferSurface(display_, config, pb_attribs);
        if (surface_ == EGL_NO_SURFACE || !eglMakeCurrent(display_, surface_, surface_, context_)) {
            err = "eglMakeCurrent failed for headless context";
            destroy();
            return false;
        }
    }
    return true;
}

bool EglContext::make_current(std::string& err) {
    if (!valid()) {
        err = "EGL context is not initialized";
        return false;
    }
    if (!eglMakeCurrent(display_, surface_, surface_, context_)) {
        err = "eglMakeCurrent failed";
        return false;
    }
    return true;
}

const char* EglContext::gl_version() const noexcept {
    if (!valid()) {
        return nullptr;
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
