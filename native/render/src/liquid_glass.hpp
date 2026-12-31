#pragma once

#include "hyprlithic_render.h"
#include "shader_library.hpp"

#include <GLES3/gl32.h>
#include <string>

namespace hyprlithic::render {

class LiquidGlassPipeline {
public:
    LiquidGlassPipeline() = default;
    ~LiquidGlassPipeline();

    LiquidGlassPipeline(const LiquidGlassPipeline&) = delete;
    LiquidGlassPipeline& operator=(const LiquidGlassPipeline&) = delete;

    bool init(const std::string& shader_dir, std::string& err);
    void destroy() noexcept;

    [[nodiscard]] bool ready() const noexcept { return shaders_.glass_ready(); }
    [[nodiscard]] bool all_ready() const noexcept { return shaders_.all_ready(); }
    [[nodiscard]] const ShaderLibrary& shaders() const noexcept { return shaders_; }

    bool draw_offscreen(const HyprlithicGlassParams& params, bool use_frosted_edge, std::string& err);
    bool draw_shader_offscreen(const HyprlithicShaderParams& params,
                               uint32_t width,
                               uint32_t height,
                               GLuint tex0_gl,
                               GLuint tex1_gl,
                               std::string& err);

private:
    ShaderLibrary shaders_;
};

} // namespace hyprlithic::render
