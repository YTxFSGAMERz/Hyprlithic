#include "liquid_glass.hpp"

#include <algorithm>
#include <vector>

namespace hyprlithic::render {

LiquidGlassPipeline::~LiquidGlassPipeline() {
    destroy();
}

void LiquidGlassPipeline::destroy() noexcept {
    shaders_.destroy();
}

bool LiquidGlassPipeline::init(const std::string& shader_dir, std::string& err) {
    return shaders_.init(shader_dir, err);
}

bool LiquidGlassPipeline::draw_offscreen(const HyprlithicGlassParams& params,
                                         bool use_frosted_edge,
                                         std::string& err) {
    if (!ready()) {
        err = "LiquidGlassPipeline is not initialized";
        return false;
    }

    const int w = std::max(1, static_cast<int>(params.width));
    const int h = std::max(1, static_cast<int>(params.height));

    std::vector<unsigned char> backdrop_pixels(static_cast<size_t>(w) * static_cast<size_t>(h) * 4u);
    for (int y = 0; y < h; ++y) {
        for (int x = 0; x < w; ++x) {
            const auto idx = (static_cast<size_t>(y) * static_cast<size_t>(w) + static_cast<size_t>(x)) * 4u;
            backdrop_pixels[idx + 0] = static_cast<unsigned char>((x * 255) / std::max(1, w - 1));
            backdrop_pixels[idx + 1] = static_cast<unsigned char>((y * 255) / std::max(1, h - 1));
            backdrop_pixels[idx + 2] = 180;
            backdrop_pixels[idx + 3] = 255;
        }
    }

    GLuint tex_in = 0, tex_out = 0, fbo = 0;
    glGenTextures(1, &tex_in);
    glBindTexture(GL_TEXTURE_2D, tex_in);
    glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8, w, h, 0, GL_RGBA, GL_UNSIGNED_BYTE, backdrop_pixels.data());
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR_MIPMAP_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    glGenerateMipmap(GL_TEXTURE_2D);

    glGenTextures(1, &tex_out);
    glBindTexture(GL_TEXTURE_2D, tex_out);
    glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8, w, h, 0, GL_RGBA, GL_UNSIGNED_BYTE, nullptr);
    glGenFramebuffers(1, &fbo);
    glBindFramebuffer(GL_FRAMEBUFFER, fbo);
    glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, tex_out, 0);

    bool ok = glCheckFramebufferStatus(GL_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE;
    if (!ok) {
        err = "offscreen framebuffer incomplete";
    } else {
        glViewport(0, 0, w, h);
        glClearColor(0.0f, 0.0f, 0.0f, 0.0f);
        glClear(GL_COLOR_BUFFER_BIT);

        const GLuint prog = shaders_.program_for_id(
            use_frosted_edge ? HYPRLITHIC_SHADER_FROSTED_EDGE : HYPRLITHIC_SHADER_LIQUID_LENS);
        ShaderLibrary::upload_glass_uniforms(prog, params, tex_in);
        glBindVertexArray(shaders_.fullscreen_vao());
        glDrawArrays(GL_TRIANGLES, 0, 6);
        glBindVertexArray(0);
        glFinish();

        unsigned char center_px[4] = { 0, 0, 0, 0 };
        glReadPixels(w / 2, h / 2, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, center_px);
        if (center_px[3] == 0) {
            err = "rendered center pixel alpha was 0";
            ok = false;
        }
    }

    glBindFramebuffer(GL_FRAMEBUFFER, 0);
    glDeleteFramebuffers(1, &fbo);
    glDeleteTextures(1, &tex_out);
    glDeleteTextures(1, &tex_in);
    return ok;
}

bool LiquidGlassPipeline::draw_shader_offscreen(const HyprlithicShaderParams& params,
                                                uint32_t width,
                                                uint32_t height,
                                                GLuint tex0_gl,
                                                GLuint tex1_gl,
                                                std::string& err) {
    const GLuint prog = shaders_.program_for_id(params.shader_id);
    if (prog == 0) {
        err = "shader program not loaded for id";
        return false;
    }
    const int w = std::max(1, static_cast<int>(width));
    const int h = std::max(1, static_cast<int>(height));

    GLuint tex_out = 0, fbo = 0;
    glGenTextures(1, &tex_out);
    glBindTexture(GL_TEXTURE_2D, tex_out);
    glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8, w, h, 0, GL_RGBA, GL_UNSIGNED_BYTE, nullptr);
    glGenFramebuffers(1, &fbo);
    glBindFramebuffer(GL_FRAMEBUFFER, fbo);
    glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, tex_out, 0);

    bool ok = glCheckFramebufferStatus(GL_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE;
    if (!ok) {
        err = "shader offscreen framebuffer incomplete";
    } else {
        glViewport(0, 0, w, h);
        glClearColor(0.0f, 0.0f, 0.0f, 0.0f);
        glClear(GL_COLOR_BUFFER_BIT);
        shaders_.upload_shader_uniforms(prog, params, static_cast<float>(w), static_cast<float>(h),
                                        tex0_gl, tex1_gl);
        glBindVertexArray(shaders_.fullscreen_vao());
        glDrawArrays(GL_TRIANGLES, 0, 6);
        glBindVertexArray(0);
        glFinish();
        const GLenum gl_err = glGetError();
        if (gl_err != GL_NO_ERROR) {
            err = "OpenGL error during shader offscreen draw";
            ok = false;
        }
    }

    glBindFramebuffer(GL_FRAMEBUFFER, 0);
    glDeleteFramebuffers(1, &fbo);
    glDeleteTextures(1, &tex_out);
    return ok;
}

} // namespace hyprlithic::render
