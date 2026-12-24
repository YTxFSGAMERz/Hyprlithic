#include "liquid_glass.hpp"
#include "egl_context.hpp"

#include <algorithm>
#include <array>
#include <vector>

namespace hyprlithic::render {

LiquidGlassPipeline::~LiquidGlassPipeline() {
    destroy();
}

void LiquidGlassPipeline::destroy() noexcept {
    if (liquid_prog_ != 0) {
        glDeleteProgram(liquid_prog_);
        liquid_prog_ = 0;
    }
    if (frosted_prog_ != 0) {
        glDeleteProgram(frosted_prog_);
        frosted_prog_ = 0;
    }
    if (downsample_prog_ != 0) {
        glDeleteProgram(downsample_prog_);
        downsample_prog_ = 0;
    }
    if (vbo_ != 0) {
        glDeleteBuffers(1, &vbo_);
        vbo_ = 0;
    }
    if (vao_ != 0) {
        glDeleteVertexArrays(1, &vao_);
        vao_ = 0;
    }
}

bool LiquidGlassPipeline::init(const std::string& shader_dir, std::string& err) {
    destroy();

    std::string vert, liquid_frag, frosted_frag, downsample_frag;
    if (!read_text_file(shader_dir + "/fullscreen.vert", vert, err) ||
        !read_text_file(shader_dir + "/liquidLens.frag", liquid_frag, err) ||
        !read_text_file(shader_dir + "/frostedEdge.frag", frosted_frag, err) ||
        !read_text_file(shader_dir + "/areaDownsample.frag", downsample_frag, err)) {
        return false;
    }

    liquid_prog_ = link_program(vert, liquid_frag, err);
    if (liquid_prog_ == 0) {
        err = "liquidLens: " + err;
        destroy();
        return false;
    }
    frosted_prog_ = link_program(vert, frosted_frag, err);
    if (frosted_prog_ == 0) {
        err = "frostedEdge: " + err;
        destroy();
        return false;
    }
    downsample_prog_ = link_program(vert, downsample_frag, err);
    if (downsample_prog_ == 0) {
        err = "areaDownsample: " + err;
        destroy();
        return false;
    }

    // Interleaved pos (x,y) + uv (u,v) fullscreen quad (two triangles).
    static constexpr std::array<float, 24> kQuad = {
        -1.0f, -1.0f, 0.0f, 0.0f,
         1.0f, -1.0f, 1.0f, 0.0f,
         1.0f,  1.0f, 1.0f, 1.0f,
        -1.0f, -1.0f, 0.0f, 0.0f,
         1.0f,  1.0f, 1.0f, 1.0f,
        -1.0f,  1.0f, 0.0f, 1.0f,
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
    return true;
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

    // Create simple gradient backdrop texture with mipmaps for LOD diffusion test.
    std::vector<unsigned char> backdrop_pixels(static_cast<size_t>(w) * static_cast<size_t>(h) * 4u);
    for (int y = 0; y < h; ++y) {
        for (int x = 0; x < w; ++x) {
            auto idx = (static_cast<size_t>(y) * static_cast<size_t>(w) + static_cast<size_t>(x)) * 4u;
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

        GLuint prog = use_frosted_edge ? frosted_prog_ : liquid_prog_;
        glUseProgram(prog);
        glUniform4fv(glGetUniformLocation(prog, "uRadii"), 1, params.radii);
        glUniform4fv(glGetUniformLocation(prog, "uWash"), 1, params.wash);
        glUniform1f(glGetUniformLocation(prog, "uOpacity"), params.opacity);
        glUniform2f(glGetUniformLocation(prog, "uSize"), params.width, params.height);
        glUniform1f(glGetUniformLocation(prog, "uRimWidth"), params.rim_width);
        glUniform1f(glGetUniformLocation(prog, "uPull"), params.pull);
        glUniform1f(glGetUniformLocation(prog, "uSplit"), params.split);
        glUniform1f(glGetUniformLocation(prog, "uHaze"), params.haze);
        glUniform1f(glGetUniformLocation(prog, "uVividness"), params.vividness);
        glUniform1f(glGetUniformLocation(prog, "uSheen"), params.sheen);
        glUniform2fv(glGetUniformLocation(prog, "uFlares"), 1, params.flares);
        glUniform2fv(glGetUniformLocation(prog, "uHangs"), 1, params.hangs);
        glUniform1f(glGetUniformLocation(prog, "uEdge"), params.edge);
        glActiveTexture(GL_TEXTURE0);
        glBindTexture(GL_TEXTURE_2D, tex_in);
        glUniform1i(glGetUniformLocation(prog, "uBackdrop"), 0);

        glBindVertexArray(vao_);
        glDrawArrays(GL_TRIANGLES, 0, 6);
        glBindVertexArray(0);
        glFinish();

        // Confirm center pixel is non-empty (shader executed cleanly).
        unsigned char center_px[4] = {0, 0, 0, 0};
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

} // namespace hyprlithic::render
