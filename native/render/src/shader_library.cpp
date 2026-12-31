#include "shader_library.hpp"
#include "egl_context.hpp"

#include <algorithm>
#include <array>

namespace hyprlithic::render {

namespace {

struct ShaderEntry {
    int32_t id;
    const char* rel_path;
};

constexpr std::array<ShaderEntry, 21> kShaderTable = {{
    { HYPRLITHIC_SHADER_LIQUID_LENS,         "liquidLens.frag" },
    { HYPRLITHIC_SHADER_FROSTED_EDGE,        "frostedEdge.frag" },
    { HYPRLITHIC_SHADER_AREA_DOWNSAMPLE,     "areaDownsample.frag" },

    { HYPRLITHIC_SHADER_TRANS_CIRCLE,        "transitions/circle.frag" },
    { HYPRLITHIC_SHADER_TRANS_CIRCLE_PIT,    "transitions/circlePit.frag" },
    { HYPRLITHIC_SHADER_TRANS_CIRCLE_SELECT, "transitions/circleSelect.frag" },
    { HYPRLITHIC_SHADER_TRANS_CRT,           "transitions/crt.frag" },
    { HYPRLITHIC_SHADER_TRANS_DISSOLVE,      "transitions/dissolve.frag" },
    { HYPRLITHIC_SHADER_TRANS_DOOM,          "transitions/Doom.frag" },
    { HYPRLITHIC_SHADER_TRANS_GLITCH,        "transitions/glitch.frag" },
    { HYPRLITHIC_SHADER_TRANS_MAGIC,         "transitions/magic.frag" },
    { HYPRLITHIC_SHADER_TRANS_PEEL,          "transitions/Peel.frag" },
    { HYPRLITHIC_SHADER_TRANS_PIXELATE,      "transitions/pixelate.frag" },
    { HYPRLITHIC_SHADER_TRANS_RIPPLE,        "transitions/ripple.frag" },
    { HYPRLITHIC_SHADER_TRANS_SHATTER,       "transitions/shatter.frag" },
    { HYPRLITHIC_SHADER_TRANS_STRIPES,       "transitions/stripes.frag" },
    { HYPRLITHIC_SHADER_TRANS_CROSSFADE,     "transitions/transition.frag" },

    { HYPRLITHIC_SHADER_VIS_AURORA,          "visualizer/aurora.frag" },
    { HYPRLITHIC_SHADER_VIS_DOTS,            "visualizer/dots.frag" },
    { HYPRLITHIC_SHADER_VIS_MIRROR,          "visualizer/mirror.frag" },
    { HYPRLITHIC_SHADER_VIS_RING,            "visualizer/ring.frag" },
}};

void set_uniform_1f(GLuint prog, const char* name, float v) {
    const GLint loc = glGetUniformLocation(prog, name);
    if (loc >= 0) glUniform1f(loc, v);
}

void set_uniform_2f(GLuint prog, const char* name, float x, float y) {
    const GLint loc = glGetUniformLocation(prog, name);
    if (loc >= 0) glUniform2f(loc, x, y);
}

void set_uniform_4fv(GLuint prog, const char* name, const float* v, GLsizei count = 1) {
    const GLint loc = glGetUniformLocation(prog, name);
    if (loc >= 0) glUniform4fv(loc, count, v);
}

void set_uniform_1i(GLuint prog, const char* name, GLint v) {
    const GLint loc = glGetUniformLocation(prog, name);
    if (loc >= 0) glUniform1i(loc, v);
}

} // namespace

ShaderLibrary::~ShaderLibrary() {
    destroy();
}

void ShaderLibrary::destroy() noexcept {
    if (blit_prog_ != 0) { glDeleteProgram(blit_prog_); blit_prog_ = 0; }
    if (scene_rect_prog_ != 0) { glDeleteProgram(scene_rect_prog_); scene_rect_prog_ = 0; }
    if (scene_sdf_prog_ != 0) { glDeleteProgram(scene_sdf_prog_); scene_sdf_prog_ = 0; }
    if (scene_tex_prog_ != 0) { glDeleteProgram(scene_tex_prog_); scene_tex_prog_ = 0; }
    for (auto& kv : programs_) {
        if (kv.second != 0) {
            glDeleteProgram(kv.second);
        }
    }
    programs_.clear();
    failed_shaders_.clear();
    if (fullscreen_vbo_ != 0) { glDeleteBuffers(1, &fullscreen_vbo_); fullscreen_vbo_ = 0; }
    if (fullscreen_vao_ != 0) { glDeleteVertexArrays(1, &fullscreen_vao_); fullscreen_vao_ = 0; }
    if (unit_quad_vbo_ != 0) { glDeleteBuffers(1, &unit_quad_vbo_); unit_quad_vbo_ = 0; }
    if (unit_quad_vao_ != 0) { glDeleteVertexArrays(1, &unit_quad_vao_); unit_quad_vao_ = 0; }
}

void ShaderLibrary::init_quads() {
    // Top-down UV convention (0,0 top-left, 1,1 bottom-right) matching Qt qt_TexCoord0,
    // scene_quad.vert, and wayland_layer.cpp so liquidLens/frostedEdge/transitions/visualizers
    // orient flares, radii, lighting, and top-row-first textures identically.
    static constexpr std::array<float, 24> kFullscreenQuad = {
        -1.0f, -1.0f, 0.0f, 1.0f,
         1.0f, -1.0f, 1.0f, 1.0f,
         1.0f,  1.0f, 1.0f, 0.0f,
        -1.0f, -1.0f, 0.0f, 1.0f,
         1.0f,  1.0f, 1.0f, 0.0f,
        -1.0f,  1.0f, 0.0f, 0.0f,
    };
    glGenVertexArrays(1, &fullscreen_vao_);
    glGenBuffers(1, &fullscreen_vbo_);
    glBindVertexArray(fullscreen_vao_);
    glBindBuffer(GL_ARRAY_BUFFER, fullscreen_vbo_);
    glBufferData(GL_ARRAY_BUFFER, sizeof(kFullscreenQuad), kFullscreenQuad.data(), GL_STATIC_DRAW);
    glEnableVertexAttribArray(0);
    glVertexAttribPointer(0, 2, GL_FLOAT, GL_FALSE, 4 * sizeof(float), nullptr);
    glEnableVertexAttribArray(1);
    glVertexAttribPointer(1, 2, GL_FLOAT, GL_FALSE, 4 * sizeof(float),
                          reinterpret_cast<const void*>(2 * sizeof(float)));

    static constexpr std::array<float, 12> kUnitQuad = {
        0.0f, 0.0f,
        1.0f, 0.0f,
        1.0f, 1.0f,
        0.0f, 0.0f,
        1.0f, 1.0f,
        0.0f, 1.0f,
    };
    glGenVertexArrays(1, &unit_quad_vao_);
    glGenBuffers(1, &unit_quad_vbo_);
    glBindVertexArray(unit_quad_vao_);
    glBindBuffer(GL_ARRAY_BUFFER, unit_quad_vbo_);
    glBufferData(GL_ARRAY_BUFFER, sizeof(kUnitQuad), kUnitQuad.data(), GL_STATIC_DRAW);
    glEnableVertexAttribArray(0);
    glVertexAttribPointer(0, 2, GL_FLOAT, GL_FALSE, 2 * sizeof(float), nullptr);
    glBindVertexArray(0);
}

bool ShaderLibrary::load_named_program(int32_t id,
                                       const std::string& vert_src,
                                       const std::string& rel_frag,
                                       std::string& err) {
    std::string frag_src;
    std::string local_err;
    if (!read_text_file(shader_dir_ + "/" + rel_frag, frag_src, local_err)) {
        failed_shaders_.push_back(rel_frag + ": " + local_err);
        if (err.empty()) err = failed_shaders_.back();
        return false;
    }
    GLuint prog = link_program(vert_src, frag_src, local_err);
    if (prog == 0) {
        failed_shaders_.push_back(rel_frag + ": " + local_err);
        if (err.empty()) err = failed_shaders_.back();
        return false;
    }
    programs_[id] = prog;
    return true;
}

bool ShaderLibrary::init(const std::string& shader_dir, std::string& err) {
    destroy();
    shader_dir_ = shader_dir;
    err.clear();

    std::string full_vert;
    if (!read_text_file(shader_dir_ + "/fullscreen.vert", full_vert, err)) {
        return false;
    }

    std::string local_err;
    std::string blit_frag;
    if (!read_text_file(shader_dir_ + "/blit.frag", blit_frag, local_err)) {
        failed_shaders_.push_back("blit.frag: " + local_err);
        err = failed_shaders_.back();
    } else {
        blit_prog_ = link_program(full_vert, blit_frag, local_err);
        if (blit_prog_ == 0) {
            failed_shaders_.push_back("blit.frag: " + local_err);
            err = failed_shaders_.back();
        }
    }

    for (const auto& entry : kShaderTable) {
        load_named_program(entry.id, full_vert, entry.rel_path, err);
    }

    std::string scene_vert;
    if (read_text_file(shader_dir_ + "/scene_quad.vert", scene_vert, local_err)) {
        auto load_scene = [&](const char* rel, GLuint& out_prog) {
            std::string fsrc;
            std::string serr;
            if (!read_text_file(shader_dir_ + "/" + rel, fsrc, serr)) {
                failed_shaders_.push_back(std::string(rel) + ": " + serr);
                if (err.empty()) err = failed_shaders_.back();
                return;
            }
            out_prog = link_program(scene_vert, fsrc, serr);
            if (out_prog == 0) {
                failed_shaders_.push_back(std::string(rel) + ": " + serr);
                if (err.empty()) err = failed_shaders_.back();
            }
        };
        load_scene("scene_rect.frag", scene_rect_prog_);
        load_scene("scene_sdf.frag", scene_sdf_prog_);
        load_scene("scene_tex.frag", scene_tex_prog_);
    } else {
        failed_shaders_.push_back("scene_quad.vert: " + local_err);
        if (err.empty()) err = failed_shaders_.back();
    }

    init_quads();
    return glass_ready();
}

GLuint ShaderLibrary::program_for_id(int32_t shader_id) const noexcept {
    auto it = programs_.find(shader_id);
    return it == programs_.end() ? 0u : it->second;
}

void ShaderLibrary::upload_glass_uniforms(GLuint prog,
                                          const HyprlithicGlassParams& params,
                                          GLuint backdrop_tex) {
    glUseProgram(prog);
    set_uniform_4fv(prog, "uRadii", params.radii);
    set_uniform_4fv(prog, "uWash", params.wash);
    set_uniform_1f(prog, "uOpacity", params.opacity);
    set_uniform_2f(prog, "uSize", params.width, params.height);
    set_uniform_1f(prog, "uRimWidth", params.rim_width);
    set_uniform_1f(prog, "uPull", params.pull);
    set_uniform_1f(prog, "uSplit", params.split);
    set_uniform_1f(prog, "uHaze", params.haze);
    set_uniform_1f(prog, "uVividness", params.vividness);
    set_uniform_1f(prog, "uSheen", params.sheen);
    const GLint loc_flares = glGetUniformLocation(prog, "uFlares");
    if (loc_flares >= 0) glUniform2fv(loc_flares, 1, params.flares);
    const GLint loc_hangs = glGetUniformLocation(prog, "uHangs");
    if (loc_hangs >= 0) glUniform2fv(loc_hangs, 1, params.hangs);
    set_uniform_1f(prog, "uEdge", params.edge);
    glActiveTexture(GL_TEXTURE0);
    glBindTexture(GL_TEXTURE_2D, backdrop_tex);
    set_uniform_1i(prog, "uBackdrop", 0);
}

void ShaderLibrary::upload_shader_uniforms(GLuint prog,
                                           const HyprlithicShaderParams& params,
                                           float width,
                                           float height,
                                           GLuint tex0_gl,
                                           GLuint tex1_gl) const {
    if (params.shader_id == HYPRLITHIC_SHADER_LIQUID_LENS ||
        params.shader_id == HYPRLITHIC_SHADER_FROSTED_EDGE) {
        upload_glass_uniforms(prog, params.glass, tex0_gl);
        return;
    }

    glUseProgram(prog);
    set_uniform_1f(prog, "uOpacity", params.opacity);
    set_uniform_1f(prog, "uProgress", params.progress);
    set_uniform_1f(prog, "uTime", params.time);
    set_uniform_1f(prog, "uBass", params.bass);
    set_uniform_1f(prog, "uFade", params.fade);
    set_uniform_2f(prog, "uResolution", width, height);
    set_uniform_1f(prog, "uBandCount", params.band_count);
    set_uniform_1f(prog, "uHasCover", params.has_cover);

    const float ax = params.aspect[0] > 0.0f ? params.aspect[0] : (width / std::max(height, 1.0f));
    const float ay = params.aspect[1] > 0.0f ? params.aspect[1] : 1.0f;
    set_uniform_2f(prog, "uAspectRatio", ax, ay);
    set_uniform_1f(prog, "uAspectX", ax);
    set_uniform_1f(prog, "uAspectY", ay);
    set_uniform_2f(prog, "uOrigin", params.origin[0], params.origin[1]);
    set_uniform_2f(prog, "uTexelStep", params.texel_step[0], params.texel_step[1]);
    set_uniform_2f(prog, "uFootprint", params.footprint[0], params.footprint[1]);

    set_uniform_4fv(prog, "uColor1", params.color1);
    set_uniform_4fv(prog, "uColor2", params.color2);
    set_uniform_4fv(prog, "uColor3", params.color3);
    set_uniform_4fv(prog, "uBands", params.bands, 13);
    set_uniform_4fv(prog, "uPeaks", params.peaks, 13);

    glActiveTexture(GL_TEXTURE0);
    glBindTexture(GL_TEXTURE_2D, tex0_gl);
    set_uniform_1i(prog, "uFromImage", 0);
    set_uniform_1i(prog, "uSource", 0);
    set_uniform_1i(prog, "uCover", 0);

    glActiveTexture(GL_TEXTURE1);
    glBindTexture(GL_TEXTURE_2D, tex1_gl);
    set_uniform_1i(prog, "uToImage", 1);
    glActiveTexture(GL_TEXTURE0);
}

bool ShaderLibrary::verify_compositor_shaders(std::string& err) const {
    static constexpr const char* kCompVert = R"GLSL(#version 300 es
precision highp float;
layout(location = 0) in vec2 aPos;
layout(location = 1) in vec2 aTexCoord;
out vec2 v_texcoord;
void main() {
    v_texcoord = aTexCoord;
    gl_Position = vec4(aPos, 0.0, 1.0);
}
)GLSL";

    static constexpr const char* kFiles[] = {
        "compositor/anti-flashbang.glsl",
        "compositor/anti-flashbang-weak.glsl",
    };
    for (const char* rel : kFiles) {
        std::string fsrc;
        if (!read_text_file(shader_dir_ + "/" + rel, fsrc, err)) {
            err = std::string(rel) + ": " + err;
            return false;
        }
        GLuint prog = link_program(kCompVert, fsrc, err);
        if (prog == 0) {
            err = std::string(rel) + ": " + err;
            return false;
        }
        glDeleteProgram(prog);
    }
    return true;
}

} // namespace hyprlithic::render
