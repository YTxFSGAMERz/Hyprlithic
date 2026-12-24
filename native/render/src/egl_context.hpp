#pragma once

#include <EGL/egl.h>
#include <GLES3/gl32.h>
#include <string>

namespace hyprlithic::render {

class EglContext {
public:
    EglContext() = default;
    ~EglContext();

    EglContext(const EglContext&) = delete;
    EglContext& operator=(const EglContext&) = delete;

    bool init_headless(std::string& err);
    bool make_current(std::string& err);
    void destroy() noexcept;

    [[nodiscard]] bool valid() const noexcept { return context_ != EGL_NO_CONTEXT; }
    [[nodiscard]] EGLDisplay display() const noexcept { return display_; }
    [[nodiscard]] EGLContext context() const noexcept { return context_; }
    [[nodiscard]] const char* gl_version() const noexcept;

private:
    EGLDisplay display_ = EGL_NO_DISPLAY;
    EGLContext context_ = EGL_NO_CONTEXT;
    EGLSurface surface_ = EGL_NO_SURFACE;
    bool owns_display_ = false;
};

GLuint compile_shader(GLenum type, const std::string& source, std::string& err);
GLuint link_program(const std::string& vert_src, const std::string& frag_src, std::string& err);
bool read_text_file(const std::string& path, std::string& out, std::string& err);

} // namespace hyprlithic::render
