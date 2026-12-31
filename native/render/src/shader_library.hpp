#pragma once

#include "hyprlithic_render.h"

#include <GLES3/gl32.h>
#include <string>
#include <unordered_map>
#include <vector>

namespace hyprlithic::render {

class ShaderLibrary {
public:
    ShaderLibrary() = default;
    ~ShaderLibrary();

    ShaderLibrary(const ShaderLibrary&) = delete;
    ShaderLibrary& operator=(const ShaderLibrary&) = delete;

    bool init(const std::string& shader_dir, std::string& err);
    void destroy() noexcept;

    [[nodiscard]] bool glass_ready() const noexcept {
        return program_for_id(HYPRLITHIC_SHADER_LIQUID_LENS) != 0 &&
               program_for_id(HYPRLITHIC_SHADER_FROSTED_EDGE) != 0 &&
               program_for_id(HYPRLITHIC_SHADER_AREA_DOWNSAMPLE) != 0 &&
               fullscreen_vao_ != 0 && unit_quad_vao_ != 0;
    }

    [[nodiscard]] bool all_ready() const noexcept {
        return glass_ready() && blit_prog_ != 0 &&
               scene_rect_prog_ != 0 && scene_sdf_prog_ != 0 && scene_tex_prog_ != 0 &&
               failed_shaders_.empty();
    }

    [[nodiscard]] const std::vector<std::string>& failed_shaders() const noexcept {
        return failed_shaders_;
    }

    [[nodiscard]] GLuint blit_prog() const noexcept { return blit_prog_; }
    [[nodiscard]] GLuint scene_rect_prog() const noexcept { return scene_rect_prog_; }
    [[nodiscard]] GLuint scene_sdf_prog() const noexcept { return scene_sdf_prog_; }
    [[nodiscard]] GLuint scene_tex_prog() const noexcept { return scene_tex_prog_; }
    [[nodiscard]] GLuint fullscreen_vao() const noexcept { return fullscreen_vao_; }
    [[nodiscard]] GLuint unit_quad_vao() const noexcept { return unit_quad_vao_; }
    [[nodiscard]] GLuint program_for_id(int32_t shader_id) const noexcept;
    [[nodiscard]] const std::string& shader_dir() const noexcept { return shader_dir_; }

    /** Binds shader program uniforms for any HyprlithicShaderId (glass, transitions, visualizers). */
    void upload_shader_uniforms(GLuint prog,
                                const HyprlithicShaderParams& params,
                                float width,
                                float height,
                                GLuint tex0_gl,
                                GLuint tex1_gl) const;

    static void upload_glass_uniforms(GLuint prog,
                                      const HyprlithicGlassParams& params,
                                      GLuint backdrop_tex);

    /** Verify compositor *.glsl shaders compile cleanly with a compatible vertex shader. */
    bool verify_compositor_shaders(std::string& err) const;

private:
    bool load_named_program(int32_t id, const std::string& vert_src, const std::string& rel_frag,
                            std::string& err);
    void init_quads();

    std::string shader_dir_;
    GLuint blit_prog_ = 0;
    GLuint scene_rect_prog_ = 0;
    GLuint scene_sdf_prog_ = 0;
    GLuint scene_tex_prog_ = 0;
    std::unordered_map<int32_t, GLuint> programs_;
    std::vector<std::string> failed_shaders_;
    GLuint fullscreen_vao_ = 0;
    GLuint fullscreen_vbo_ = 0;
    GLuint unit_quad_vao_ = 0;
    GLuint unit_quad_vbo_ = 0;
};

} // namespace hyprlithic::render
