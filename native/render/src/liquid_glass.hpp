#pragma once

#include "hyprlithic_render.h"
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

    [[nodiscard]] bool ready() const noexcept {
        return liquid_prog_ != 0 && frosted_prog_ != 0 && downsample_prog_ != 0 && vao_ != 0;
    }

    bool draw_offscreen(const HyprlithicGlassParams& params, bool use_frosted_edge, std::string& err);

private:
    GLuint liquid_prog_ = 0;
    GLuint frosted_prog_ = 0;
    GLuint downsample_prog_ = 0;
    GLuint vao_ = 0;
    GLuint vbo_ = 0;
};

} // namespace hyprlithic::render
