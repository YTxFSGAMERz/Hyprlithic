#pragma once

#include "hyprlithic_render.h"
#include "shader_library.hpp"
#include "text_engine.hpp"
#include "texture_store.hpp"

#include <GLES3/gl32.h>
#include <cstdint>
#include <vector>

namespace hyprlithic::render {

struct BackdropSource {
    bool valid = false;
    uint32_t width = 0;
    uint32_t height = 0;
    const uint8_t* rgba = nullptr;
};

class SceneRenderer {
public:
    SceneRenderer() = default;
    ~SceneRenderer();

    void destroy() noexcept;

    SceneRenderer(const SceneRenderer&) = delete;
    SceneRenderer& operator=(const SceneRenderer&) = delete;

    static uint64_t compute_batch_hash(const HyprlithicSceneBatch& batch);

    /** Executes a retained-mode hybrid GLES3 + Pango/Cairo/HarfBuzz scene batch into the
     *  currently bound framebuffer (viewport 0..phys_w, 0..phys_h). */
    bool render_batch(const HyprlithicSceneBatch& batch,
                      const ShaderLibrary& shaders,
                      const TextureStore& textures,
                      TextTextureCache& text_cache,
                      const BackdropSource& backdrop,
                      bool has_bg_effect_compositor,
                      uint32_t phys_w,
                      uint32_t phys_h,
                      float scale,
                      std::string& err);

private:
    struct Mat3 {
        // Column-major 3x3 for glUniformMatrix3fv(..., GL_FALSE, ...)
        float m[9];
        static Mat3 identity();
        static Mat3 multiply(const Mat3& a, const Mat3& b);
        static Mat3 transform(float tx, float ty, float px, float py,
                              float sx, float sy, float rot_rad);
        void apply(float x, float y, float& ox, float& oy) const;
    };

    struct ScissorBox {
        int32_t x;
        int32_t y;
        int32_t w;
        int32_t h;
    };

    std::vector<uint8_t> glass_crop_scratch_;
    GLuint glass_temp_tex_ = 0;
};

} // namespace hyprlithic::render
