#include "glass_optics_core.hpp"

#include <GLES3/gl32.h>
#include <EGL/egl.h>

#include <hyprland/src/Compositor.hpp>
#include <hyprland/src/desktop/view/LayerSurface.hpp>
#include <hyprland/src/desktop/view/WLSurface.hpp>
#include <hyprland/src/event/EventBus.hpp>
#include <hyprland/src/helpers/Color.hpp>
#include <hyprland/src/helpers/time/Time.hpp>
#include <hyprland/src/output/Monitor.hpp>
#include <hyprland/src/plugins/HookSystem.hpp>
#include <hyprland/src/plugins/PluginAPI.hpp>
#include <hyprland/src/render/Context.hpp>
#include <hyprland/src/render/GLRenderer.hpp>
#include <hyprland/src/render/OpenGL.hpp>
#include <hyprland/src/render/Renderer.hpp>
#include <hyprland/src/render/gl/GLFramebuffer.hpp>
#include <hyprland/src/render/pass/PassElement.hpp>

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <functional>
#include <memory>
#include <numbers>
#include <string>
#include <unordered_map>
#include <vector>

namespace {

using hyprlithic::glass::DamageGate;
using hyprlithic::glass::DualKawasePlan;
using hyprlithic::glass::GlassConfig;
using hyprlithic::glass::GlassPreset;
using hyprlithic::glass::OpticsModel;
using hyprlithic::glass::RectI;
using hyprlithic::glass::RegionCluster;
using hyprlithic::glass::kDefaultMaxVramBytes;
using hyprlithic::glass::kDefaultScreenRoundingPx;

inline constexpr float kDegToRad = std::numbers::pi_v<float> / 180.0F;
inline constexpr std::size_t kBytesPerPixelRgba8 = 4U;

struct SurfaceRegionKey {
    uint64_t surface_id = 0;
    uint32_t region_index = 0;

    bool operator==(const SurfaceRegionKey&) const noexcept = default;
};

struct SurfaceRegionKeyHash {
    std::size_t operator()(const SurfaceRegionKey& k) const noexcept {
        std::size_t h = std::hash<uint64_t>{}(k.surface_id);
        h ^= std::hash<uint32_t>{}(k.region_index) + 0x9e3779b97f4a7c15ULL + (h << 6U) + (h >> 2U);
        return h;
    }
};

struct GLRenderTarget {
    GLuint fbo = 0;
    GLuint tex = 0;
    int32_t width = 0;
    int32_t height = 0;

    [[nodiscard]] std::size_t bytes() const noexcept {
        if (fbo == 0 || tex == 0 || width <= 0 || height <= 0) {
            return 0;
        }
        return static_cast<std::size_t>(width) * static_cast<std::size_t>(height) * kBytesPerPixelRgba8;
    }

    void destroy(std::vector<GLuint>* deferred_fbos = nullptr,
                 std::vector<GLuint>* deferred_texs = nullptr) noexcept {
        if (fbo != 0) {
            if (deferred_fbos) {
                deferred_fbos->push_back(fbo);
            } else {
                glDeleteFramebuffers(1, &fbo);
            }
            fbo = 0;
        }
        if (tex != 0) {
            if (deferred_texs) {
                deferred_texs->push_back(tex);
            } else {
                glDeleteTextures(1, &tex);
            }
            tex = 0;
        }
        width = 0;
        height = 0;
    }

    bool ensure(int32_t w, int32_t h) noexcept {
        if (w <= 0 || h <= 0) {
            return false;
        }
        if (fbo != 0 && tex != 0 && width == w && height == h) {
            return true;
        }
        destroy();

        glGenTextures(1, &tex);
        glBindTexture(GL_TEXTURE_2D, tex);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
        glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8, w, h, 0, GL_RGBA, GL_UNSIGNED_BYTE, nullptr);

        glGenFramebuffers(1, &fbo);
        glBindFramebuffer(GL_FRAMEBUFFER, fbo);
        glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, tex, 0);
        const GLenum status = glCheckFramebufferStatus(GL_FRAMEBUFFER);
        glBindTexture(GL_TEXTURE_2D, 0);
        if (status != GL_FRAMEBUFFER_COMPLETE) {
            destroy();
            return false;
        }
        width = w;
        height = h;
        return true;
    }
};

struct ShaderProgram {
    GLuint program = 0;

    void destroy() noexcept {
        if (program != 0) {
            glDeleteProgram(program);
            program = 0;
        }
    }

    bool compile(const std::string& vert_src, const std::string& frag_src) noexcept {
        destroy();
        auto compile_stage = [](GLenum type, const std::string& src) -> GLuint {
            const GLuint shader = glCreateShader(type);
            if (shader == 0) {
                return 0;
            }
            const char* cstr = src.c_str();
            glShaderSource(shader, 1, &cstr, nullptr);
            glCompileShader(shader);
            GLint ok = GL_FALSE;
            glGetShaderiv(shader, GL_COMPILE_STATUS, &ok);
            if (ok != GL_TRUE) {
                glDeleteShader(shader);
                return 0;
            }
            return shader;
        };

        const GLuint vs = compile_stage(GL_VERTEX_SHADER, vert_src);
        const GLuint fs = compile_stage(GL_FRAGMENT_SHADER, frag_src);
        if (vs == 0 || fs == 0) {
            if (vs != 0) glDeleteShader(vs);
            if (fs != 0) glDeleteShader(fs);
            return false;
        }

        const GLuint prog = glCreateProgram();
        glAttachShader(prog, vs);
        glAttachShader(prog, fs);
        glLinkProgram(prog);
        glDeleteShader(vs);
        glDeleteShader(fs);

        GLint linked = GL_FALSE;
        glGetProgramiv(prog, GL_LINK_STATUS, &linked);
        if (linked != GL_TRUE) {
            glDeleteProgram(prog);
            return false;
        }
        program = prog;
        return true;
    }
};

struct CopyUniforms {
    GLint tex = -1;
    GLint capture_rect = -1;
    GLint src_size = -1;
};

struct DownsampleUniforms {
    GLint tex = -1;
    GLint halfpixel = -1;
    GLint radius = -1;
    GLint src_uv_bounds = -1;
};

struct UpsampleUniforms {
    GLint tex = -1;
    GLint halfpixel = -1;
    GLint radius = -1;
};

struct DockGlassUniforms {
    GLint quad_rect = -1;
    GLint fb_size = -1;
    GLint blur_tex = -1;
    GLint source_tex = -1;
    GLint glass_rect = -1;
    GLint capture_rect = -1;
    GLint shape_params = -1;
    GLint ior_params = -1;
    GLint style_params = -1;
    GLint dark_luma_curve = -1;
    GLint highlight_params = -1;
    GLint tint_params = -1;
};

struct LiquidLensUniforms {
    GLint quad_rect = -1;
    GLint fb_size = -1;
    GLint blur_tex = -1;
    GLint source_tex = -1;
    GLint env_tex = -1;
    GLint glass_rect = -1;
    GLint capture_rect = -1;
    GLint radii = -1;
    GLint wash = -1;
    GLint lens_params = -1;
    GLint finish_params = -1;
    GLint flares_hangs = -1;
    GLint dark_luma_curve = -1;
    GLint light_dir = -1;
};

struct RegionCache {
    DamageGate gate{};
    GLRenderTarget full_res_source{};
    std::vector<GLRenderTarget> levels;

    [[nodiscard]] std::size_t allocated_bytes() const noexcept {
        std::size_t total = full_res_source.bytes();
        for (const auto& lvl : levels) {
            total += lvl.bytes();
        }
        return total;
    }

    void release_targets(std::vector<GLuint>* deferred_fbos = nullptr,
                         std::vector<GLuint>* deferred_texs = nullptr) noexcept {
        full_res_source.destroy(deferred_fbos, deferred_texs);
        for (auto& lvl : levels) {
            lvl.destroy(deferred_fbos, deferred_texs);
        }
        levels.clear();
        gate.invalidate();
    }

    bool ensure_plan(const DualKawasePlan& plan) noexcept {
        if (!plan.valid()) {
            return false;
        }
        if (plan.has_full_res_source) {
            if (!full_res_source.ensure(plan.full_res_source.width, plan.full_res_source.height)) {
                return false;
            }
        } else {
            full_res_source.destroy();
        }

        if (levels.size() > plan.levels.size()) {
            for (std::size_t i = plan.levels.size(); i < levels.size(); ++i) {
                levels[i].destroy();
            }
            levels.resize(plan.levels.size());
        } else if (levels.size() < plan.levels.size()) {
            levels.resize(plan.levels.size());
        }

        for (std::size_t i = 0; i < plan.levels.size(); ++i) {
            if (!levels[i].ensure(plan.levels[i].width, plan.levels[i].height)) {
                return false;
            }
        }
        return true;
    }
};

struct MonitorGlassCache {
    std::unordered_map<SurfaceRegionKey, RegionCache, SurfaceRegionKeyHash> regions;

    [[nodiscard]] std::size_t total_allocated_bytes() const noexcept {
        std::size_t total = 0;
        for (const auto& [_, region] : regions) {
            total += region.allocated_bytes();
        }
        return total;
    }

    // Frees optional 1:1 full_res_source copies from other regions (largest first)
    // while keeping their Dual Kawase pyramids intact so aggregate VRAM stays <= 1 MiB.
    void evict_optional_full_res(const SurfaceRegionKey& exclude) noexcept {
        std::vector<std::pair<std::size_t, RegionCache*>> candidates;
        for (auto& [key, region] : regions) {
            if (!(key == exclude) && region.full_res_source.bytes() > 0U) {
                candidates.emplace_back(region.full_res_source.bytes(), &region);
            }
        }
        std::sort(candidates.begin(), candidates.end(), [](const auto& a, const auto& b) {
            return a.first > b.first;
        });
        for (auto& [_, region] : candidates) {
            region->full_res_source.destroy();
        }
    }

    void release_all(std::vector<GLuint>* deferred_fbos = nullptr,
                     std::vector<GLuint>* deferred_texs = nullptr) noexcept {
        for (auto& [_, region] : regions) {
            region.release_targets(deferred_fbos, deferred_texs);
        }
        regions.clear();
    }

    void release_surface(uint64_t surface_id,
                         std::vector<GLuint>* deferred_fbos = nullptr,
                         std::vector<GLuint>* deferred_texs = nullptr) noexcept {
        for (auto it = regions.begin(); it != regions.end();) {
            if (it->first.surface_id == surface_id) {
                it->second.release_targets(deferred_fbos, deferred_texs);
                it = regions.erase(it);
            } else {
                ++it;
            }
        }
    }

    void trim_surface_regions(uint64_t surface_id,
                              uint32_t max_region_count,
                              std::vector<GLuint>* deferred_fbos = nullptr,
                              std::vector<GLuint>* deferred_texs = nullptr) noexcept {
        for (auto it = regions.begin(); it != regions.end();) {
            if (it->first.surface_id == surface_id && it->first.region_index >= max_region_count) {
                it->second.release_targets(deferred_fbos, deferred_texs);
                it = regions.erase(it);
            } else {
                ++it;
            }
        }
    }
};

struct SavedGLState {
    GLint program = 0;
    GLint vao = 0;
    GLint array_buffer = 0;
    GLint active_texture = GL_TEXTURE0;
    GLint tex0 = 0;
    GLint tex1 = 0;
    GLint tex2 = 0;
    GLint scissor_box[4]{0, 0, 0, 0};
    GLboolean scissor_enabled = GL_FALSE;
    GLboolean blend_enabled = GL_FALSE;
    GLint blend_src_rgb = GL_ONE;
    GLint blend_dst_rgb = GL_ZERO;
    GLint blend_src_alpha = GL_ONE;
    GLint blend_dst_alpha = GL_ZERO;
    GLboolean color_mask[4]{GL_TRUE, GL_TRUE, GL_TRUE, GL_TRUE};

    void capture() noexcept {
        glGetIntegerv(GL_CURRENT_PROGRAM, &program);
        glGetIntegerv(GL_VERTEX_ARRAY_BINDING, &vao);
        glGetIntegerv(GL_ARRAY_BUFFER_BINDING, &array_buffer);
        glGetIntegerv(GL_ACTIVE_TEXTURE, &active_texture);
        glActiveTexture(GL_TEXTURE0);
        glGetIntegerv(GL_TEXTURE_BINDING_2D, &tex0);
        glActiveTexture(GL_TEXTURE1);
        glGetIntegerv(GL_TEXTURE_BINDING_2D, &tex1);
        glActiveTexture(GL_TEXTURE2);
        glGetIntegerv(GL_TEXTURE_BINDING_2D, &tex2);
        glActiveTexture(static_cast<GLenum>(active_texture));
        glGetIntegerv(GL_SCISSOR_BOX, scissor_box);
        scissor_enabled = glIsEnabled(GL_SCISSOR_TEST);
        blend_enabled = glIsEnabled(GL_BLEND);
        glGetIntegerv(GL_BLEND_SRC_RGB, &blend_src_rgb);
        glGetIntegerv(GL_BLEND_DST_RGB, &blend_dst_rgb);
        glGetIntegerv(GL_BLEND_SRC_ALPHA, &blend_src_alpha);
        glGetIntegerv(GL_BLEND_DST_ALPHA, &blend_dst_alpha);
        glGetBooleanv(GL_COLOR_WRITEMASK, color_mask);
    }

    void restore() const noexcept {
        glColorMask(color_mask[0], color_mask[1], color_mask[2], color_mask[3]);
        glBlendFuncSeparate(static_cast<GLenum>(blend_src_rgb),
                            static_cast<GLenum>(blend_dst_rgb),
                            static_cast<GLenum>(blend_src_alpha),
                            static_cast<GLenum>(blend_dst_alpha));
        if (blend_enabled) {
            glEnable(GL_BLEND);
        } else {
            glDisable(GL_BLEND);
        }
        glScissor(scissor_box[0], scissor_box[1], scissor_box[2], scissor_box[3]);
        if (scissor_enabled) {
            glEnable(GL_SCISSOR_TEST);
        } else {
            glDisable(GL_SCISSOR_TEST);
        }
        glActiveTexture(GL_TEXTURE2);
        glBindTexture(GL_TEXTURE_2D, static_cast<GLuint>(tex2));
        glActiveTexture(GL_TEXTURE1);
        glBindTexture(GL_TEXTURE_2D, static_cast<GLuint>(tex1));
        glActiveTexture(GL_TEXTURE0);
        glBindTexture(GL_TEXTURE_2D, static_cast<GLuint>(tex0));
        glActiveTexture(static_cast<GLenum>(active_texture));
        glBindBuffer(GL_ARRAY_BUFFER, static_cast<GLuint>(array_buffer));
        glBindVertexArray(static_cast<GLuint>(vao));
        glUseProgram(static_cast<GLuint>(program));
    }
};

class GlassPipeline {
  public:
    bool ensure_gl_resources() noexcept {
        if (initialized_) {
            return true;
        }
        if (failed_) {
            return false;
        }

        const std::string full_vs = hyprlithic::glass::build_fullscreen_vertex_shader(false);
        const std::string quad_vs = hyprlithic::glass::build_quad_vertex_shader(false);
        const std::string copy_fs = hyprlithic::glass::build_copy_fragment_shader(false);
        const std::string down_fs = hyprlithic::glass::build_kawase_downsample_shader(false);
        const std::string up_fs = hyprlithic::glass::build_kawase_upsample_shader(false);
        const std::string dock_fs = hyprlithic::glass::build_glass_fragment_shader(GlassConfig{}, false);
        const std::string liquid_fs = hyprlithic::glass::build_liquid_lens_fragment_shader(false);

        if (!copy_prog_.compile(full_vs, copy_fs) ||
            !down_prog_.compile(full_vs, down_fs) ||
            !up_prog_.compile(full_vs, up_fs) ||
            !dock_glass_prog_.compile(quad_vs, dock_fs) ||
            !liquid_glass_prog_.compile(quad_vs, liquid_fs)) {
            destroy_gl_resources();
            failed_ = true;
            return false;
        }

        copy_u_.tex = glGetUniformLocation(copy_prog_.program, "u_tex");
        copy_u_.capture_rect = glGetUniformLocation(copy_prog_.program, "u_capture_rect");
        copy_u_.src_size = glGetUniformLocation(copy_prog_.program, "u_src_size");

        down_u_.tex = glGetUniformLocation(down_prog_.program, "u_tex");
        down_u_.halfpixel = glGetUniformLocation(down_prog_.program, "u_halfpixel");
        down_u_.radius = glGetUniformLocation(down_prog_.program, "u_radius");
        down_u_.src_uv_bounds = glGetUniformLocation(down_prog_.program, "u_src_uv_bounds");

        up_u_.tex = glGetUniformLocation(up_prog_.program, "u_tex");
        up_u_.halfpixel = glGetUniformLocation(up_prog_.program, "u_halfpixel");
        up_u_.radius = glGetUniformLocation(up_prog_.program, "u_radius");

        dock_u_.quad_rect = glGetUniformLocation(dock_glass_prog_.program, "u_quad_rect");
        dock_u_.fb_size = glGetUniformLocation(dock_glass_prog_.program, "u_fb_size");
        dock_u_.blur_tex = glGetUniformLocation(dock_glass_prog_.program, "u_blur_tex");
        dock_u_.source_tex = glGetUniformLocation(dock_glass_prog_.program, "u_source_tex");
        dock_u_.glass_rect = glGetUniformLocation(dock_glass_prog_.program, "u_glass_rect");
        dock_u_.capture_rect = glGetUniformLocation(dock_glass_prog_.program, "u_capture_rect");
        dock_u_.shape_params = glGetUniformLocation(dock_glass_prog_.program, "u_shape_params");
        dock_u_.ior_params = glGetUniformLocation(dock_glass_prog_.program, "u_ior_params");
        dock_u_.style_params = glGetUniformLocation(dock_glass_prog_.program, "u_style_params");
        dock_u_.dark_luma_curve = glGetUniformLocation(dock_glass_prog_.program, "u_dark_luma_curve");
        dock_u_.highlight_params = glGetUniformLocation(dock_glass_prog_.program, "u_highlight_params");
        dock_u_.tint_params = glGetUniformLocation(dock_glass_prog_.program, "u_tint_params");

        liquid_u_.quad_rect = glGetUniformLocation(liquid_glass_prog_.program, "u_quad_rect");
        liquid_u_.fb_size = glGetUniformLocation(liquid_glass_prog_.program, "u_fb_size");
        liquid_u_.blur_tex = glGetUniformLocation(liquid_glass_prog_.program, "u_blur_tex");
        liquid_u_.source_tex = glGetUniformLocation(liquid_glass_prog_.program, "u_source_tex");
        liquid_u_.env_tex = glGetUniformLocation(liquid_glass_prog_.program, "u_env_tex");
        liquid_u_.glass_rect = glGetUniformLocation(liquid_glass_prog_.program, "u_glass_rect");
        liquid_u_.capture_rect = glGetUniformLocation(liquid_glass_prog_.program, "u_capture_rect");
        liquid_u_.radii = glGetUniformLocation(liquid_glass_prog_.program, "u_radii");
        liquid_u_.wash = glGetUniformLocation(liquid_glass_prog_.program, "u_wash");
        liquid_u_.lens_params = glGetUniformLocation(liquid_glass_prog_.program, "u_lens_params");
        liquid_u_.finish_params = glGetUniformLocation(liquid_glass_prog_.program, "u_finish_params");
        liquid_u_.flares_hangs = glGetUniformLocation(liquid_glass_prog_.program, "u_flares_hangs");
        liquid_u_.dark_luma_curve = glGetUniformLocation(liquid_glass_prog_.program, "u_dark_luma_curve");
        liquid_u_.light_dir = glGetUniformLocation(liquid_glass_prog_.program, "u_light_dir");

        glGenVertexArrays(1, &empty_vao_);
        initialized_ = true;
        return true;
    }

    void flush_deferred_deletes() noexcept {
        if (!deferred_fbos_.empty()) {
            glDeleteFramebuffers(static_cast<GLsizei>(deferred_fbos_.size()), deferred_fbos_.data());
            deferred_fbos_.clear();
        }
        if (!deferred_texs_.empty()) {
            glDeleteTextures(static_cast<GLsizei>(deferred_texs_.size()), deferred_texs_.data());
            deferred_texs_.clear();
        }
    }

    void release_monitor(MONITORID id) noexcept {
        auto it = caches_.find(id);
        if (it == caches_.end()) {
            return;
        }
        const bool has_ctx = (eglGetCurrentContext() != EGL_NO_CONTEXT);
        it->second.release_all(has_ctx ? nullptr : &deferred_fbos_,
                               has_ctx ? nullptr : &deferred_texs_);
        caches_.erase(it);
    }

    void release_surface(uint64_t surface_id) noexcept {
        const bool has_ctx = (eglGetCurrentContext() != EGL_NO_CONTEXT);
        for (auto& [_, mon_cache] : caches_) {
            mon_cache.release_surface(surface_id,
                                      has_ctx ? nullptr : &deferred_fbos_,
                                      has_ctx ? nullptr : &deferred_texs_);
        }
    }

    void trim_surface_regions(MONITORID id, uint64_t surface_id, uint32_t max_region_count) noexcept {
        auto it = caches_.find(id);
        if (it == caches_.end()) {
            return;
        }
        const bool has_ctx = (eglGetCurrentContext() != EGL_NO_CONTEXT);
        it->second.trim_surface_regions(surface_id,
                                        max_region_count,
                                        has_ctx ? nullptr : &deferred_fbos_,
                                        has_ctx ? nullptr : &deferred_texs_);
    }

    void destroy_gl_resources() noexcept {
        for (auto& [_, mon_cache] : caches_) {
            mon_cache.release_all();
        }
        caches_.clear();
        flush_deferred_deletes();
        if (empty_vao_ != 0) {
            glDeleteVertexArrays(1, &empty_vao_);
            empty_vao_ = 0;
        }
        copy_prog_.destroy();
        down_prog_.destroy();
        up_prog_.destroy();
        dock_glass_prog_.destroy();
        liquid_glass_prog_.destroy();
        initialized_ = false;
    }

    void render(Render::IHyprRenderer* renderer,
                Render::CRenderContext& ctx,
                MONITORID monitor_id,
                const SurfaceRegionKey& region_key,
                const GlassConfig& cfg,
                const RegionCluster& cluster) {
        if (!renderer || renderer->type() != Render::IHyprRenderer::RT_GL) {
            return;
        }
        auto gl = renderer->glBackend();
        if (!gl) {
            return;
        }
        auto fb = ctx.m_data.currentFB;
        if (!fb || !fb->isAllocated()) {
            return;
        }
        auto src_tex_obj = fb->getTexture();
        if (!src_tex_obj || src_tex_obj->m_texID == 0) {
            return;
        }
        auto* gl_fb = dynamic_cast<Render::GL::CGLFramebuffer*>(fb.get());
        if (!gl_fb) {
            return;
        }
        const GLuint src_fb_id = gl_fb->getFBID();
        const GLuint src_tex_id = src_tex_obj->m_texID;
        const int32_t fb_w = static_cast<int32_t>(std::lround(fb->m_size.x));
        const int32_t fb_h = static_cast<int32_t>(std::lround(fb->m_size.y));
        if (src_fb_id == 0 || fb_w <= 0 || fb_h <= 0) {
            return;
        }

        flush_deferred_deletes();

        // Convert compositor damage region (framebuffer pixel coords) into RectI list.
        std::vector<RectI> damage_rects;
        ctx.m_data.damage.forEachRect([&](const pixman_box32_t& b) {
            damage_rects.push_back(RectI{
                .x = b.x1,
                .y = b.y1,
                .w = b.x2 - b.x1,
                .h = b.y2 - b.y1,
            });
        });

        auto& mon_cache = caches_[monitor_id];
        auto& cache = mon_cache.regions[region_key];
        const uint64_t effective_hash = cfg.config_hash() ^ cluster.mask_hash;
        auto decision = cache.gate.evaluate(
            cluster.bbox,
            damage_rects,
            cfg.refraction_margin,
            effective_hash,
            static_cast<uint64_t>(monitor_id),
            fb_w,
            fb_h);

        // Zero GPU work when desktop is static or damage is strictly outside refraction margin.
        if (!decision.resample_blur && !decision.composite_glass) {
            return;
        }

        if (!ensure_gl_resources()) {
            return;
        }

        const std::size_t current_bytes = cache.allocated_bytes();
        const std::size_t total_bytes = mon_cache.total_allocated_bytes();
        const std::size_t other_bytes = (total_bytes > current_bytes) ? (total_bytes - current_bytes) : 0U;
        std::size_t remaining_budget =
            (other_bytes < kDefaultMaxVramBytes) ? (kDefaultMaxVramBytes - other_bytes) : 0U;

        DualKawasePlan plan = DualKawasePlan::build(
            decision.glass_bbox,
            cfg.refraction_margin,
            cfg.blur_passes,
            fb_w,
            fb_h,
            kBytesPerPixelRgba8,
            remaining_budget);

        // If other regions' optional 1:1 source copies consumed the 1 MiB monitor budget,
        // drop those optional copies (preserving their pyramids) and retry cleanly.
        if (!plan.valid()) {
            mon_cache.evict_optional_full_res(region_key);
            const std::size_t updated_total = mon_cache.total_allocated_bytes();
            const std::size_t updated_other = (updated_total > current_bytes) ? (updated_total - current_bytes) : 0U;
            remaining_budget =
                (updated_other < kDefaultMaxVramBytes) ? (kDefaultMaxVramBytes - updated_other) : 0U;
            plan = DualKawasePlan::build(
                decision.glass_bbox,
                cfg.refraction_margin,
                cfg.blur_passes,
                fb_w,
                fb_h,
                kBytesPerPixelRgba8,
                remaining_budget);
        }
        if (!plan.valid()) {
            return;
        }

        // If the pyramid was never created or was released, force a resample pass.
        if (!decision.resample_blur && (cache.levels.empty() || cache.levels[0].tex == 0)) {
            decision.resample_blur = true;
            decision.composite_glass = true;
        }

        Render::GL::CFramebufferBindingGuard fb_guard(gl);
        SavedGLState saved{};
        saved.capture();

        glColorMask(GL_TRUE, GL_TRUE, GL_TRUE, GL_TRUE);
        glBindVertexArray(empty_vao_);
        glDisable(GL_SCISSOR_TEST);
        glDisable(GL_BLEND);

        bool resampled_ok = true;
        if (decision.resample_blur) {
            if (!cache.ensure_plan(plan)) {
                saved.restore();
                return;
            }

            const RectI& cap = plan.capture_bbox;

            // Optional 1:1 clipped source copy (only when aggregate monitor VRAM stays <= 1 MiB).
            GLuint down_src_tex = src_tex_id;
            float u0 = static_cast<float>(cap.x) / static_cast<float>(fb_w);
            float v0 = static_cast<float>(cap.y) / static_cast<float>(fb_h);
            float u1 = static_cast<float>(cap.right()) / static_cast<float>(fb_w);
            float v1 = static_cast<float>(cap.bottom()) / static_cast<float>(fb_h);
            int32_t src_w = fb_w;
            int32_t src_h = fb_h;

            if (plan.has_full_res_source && cache.full_res_source.fbo != 0) {
                gl->bindFramebuffer(GL_FRAMEBUFFER, cache.full_res_source.fbo);
                gl->setViewport(0, 0, cache.full_res_source.width, cache.full_res_source.height);
                glUseProgram(copy_prog_.program);
                glActiveTexture(GL_TEXTURE0);
                glBindTexture(GL_TEXTURE_2D, src_tex_id);
                glUniform1i(copy_u_.tex, 0);
                glUniform4f(copy_u_.capture_rect,
                            static_cast<float>(cap.x),
                            static_cast<float>(cap.y),
                            static_cast<float>(cap.w),
                            static_cast<float>(cap.h));
                glUniform2f(copy_u_.src_size, static_cast<float>(fb_w), static_cast<float>(fb_h));
                glDrawArrays(GL_TRIANGLES, 0, 3);

                down_src_tex = cache.full_res_source.tex;
                u0 = 0.0F;
                v0 = 0.0F;
                u1 = 1.0F;
                v1 = 1.0F;
                src_w = cache.full_res_source.width;
                src_h = cache.full_res_source.height;
            }

            // Dual Kawase downsample pyramid strictly within (glass_bbox + margin).
            glUseProgram(down_prog_.program);
            glActiveTexture(GL_TEXTURE0);
            glUniform1i(down_u_.tex, 0);
            glUniform1f(down_u_.radius, cfg.blur_radius);

            for (std::size_t i = 0; i < cache.levels.size(); ++i) {
                const auto& dst = cache.levels[i];
                gl->bindFramebuffer(GL_FRAMEBUFFER, dst.fbo);
                gl->setViewport(0, 0, dst.width, dst.height);
                glBindTexture(GL_TEXTURE_2D, down_src_tex);
                glUniform2f(down_u_.halfpixel,
                            0.5F / static_cast<float>(std::max<int32_t>(1, src_w)),
                            0.5F / static_cast<float>(std::max<int32_t>(1, src_h)));
                glUniform4f(down_u_.src_uv_bounds, u0, v0, u1, v1);
                glDrawArrays(GL_TRIANGLES, 0, 3);

                down_src_tex = dst.tex;
                u0 = 0.0F;
                v0 = 0.0F;
                u1 = 1.0F;
                v1 = 1.0F;
                src_w = dst.width;
                src_h = dst.height;
            }

            // Dual Kawase upsample back to level 0.
            if (cache.levels.size() > 1U) {
                glUseProgram(up_prog_.program);
                glActiveTexture(GL_TEXTURE0);
                glUniform1i(up_u_.tex, 0);
                glUniform1f(up_u_.radius, cfg.blur_radius);

                for (std::size_t idx = cache.levels.size() - 1U; idx > 0U; --idx) {
                    const auto& src = cache.levels[idx];
                    const auto& dst = cache.levels[idx - 1U];
                    gl->bindFramebuffer(GL_FRAMEBUFFER, dst.fbo);
                    gl->setViewport(0, 0, dst.width, dst.height);
                    glBindTexture(GL_TEXTURE_2D, src.tex);
                    glUniform2f(up_u_.halfpixel,
                                0.5F / static_cast<float>(std::max<int32_t>(1, src.width)),
                                0.5F / static_cast<float>(std::max<int32_t>(1, src.height)));
                    glDrawArrays(GL_TRIANGLES, 0, 3);
                }
            }

            cache.gate.commit(decision.glass_bbox,
                              cfg.refraction_margin,
                              effective_hash,
                              static_cast<uint64_t>(monitor_id));
        } else if (cache.levels.empty() || cache.levels[0].tex == 0) {
            resampled_ok = false;
        }

        if (resampled_ok && decision.composite_glass) {
            gl->bindFramebuffer(GL_FRAMEBUFFER, src_fb_id);
            gl->setViewport(0, 0, fb_w, fb_h);
            glEnable(GL_SCISSOR_TEST);

            glEnable(GL_BLEND);
            glBlendFuncSeparate(GL_ONE, GL_ONE_MINUS_SRC_ALPHA, GL_ONE, GL_ONE_MINUS_SRC_ALPHA);

            const GLuint blur_tex = cache.levels[0].tex;
            const GLuint sharp_tex =
                (cache.full_res_source.tex != 0) ? cache.full_res_source.tex : blur_tex;
            const GLuint env_tex = cache.levels.back().tex;

            const auto& g = decision.glass_bbox;
            const auto& c = plan.capture_bbox;

            if (cfg.optics_model == OpticsModel::TahoeDock) {
                glUseProgram(dock_glass_prog_.program);
                glActiveTexture(GL_TEXTURE0);
                glBindTexture(GL_TEXTURE_2D, blur_tex);
                glUniform1i(dock_u_.blur_tex, 0);

                glActiveTexture(GL_TEXTURE1);
                glBindTexture(GL_TEXTURE_2D, sharp_tex);
                glUniform1i(dock_u_.source_tex, 1);

                glUniform4f(dock_u_.quad_rect,
                            static_cast<float>(g.x),
                            static_cast<float>(g.y),
                            static_cast<float>(g.w),
                            static_cast<float>(g.h));
                glUniform2f(dock_u_.fb_size, static_cast<float>(fb_w), static_cast<float>(fb_h));
                glUniform4f(dock_u_.glass_rect,
                            static_cast<float>(g.x),
                            static_cast<float>(g.y),
                            static_cast<float>(g.w),
                            static_cast<float>(g.h));
                glUniform4f(dock_u_.capture_rect,
                            static_cast<float>(c.x),
                            static_cast<float>(c.y),
                            static_cast<float>(c.w),
                            static_cast<float>(c.h));
                const float dynamic_radius = std::min(static_cast<float>(g.h) * (16.8F / 66.0F),
                                                      std::min(static_cast<float>(g.w), static_cast<float>(g.h)) * 0.5F);
                glUniform4f(dock_u_.shape_params,
                            dynamic_radius,
                            cfg.corner_power,
                            cfg.bevel_width,
                            cfg.slab_thickness);
                glUniform4f(dock_u_.ior_params,
                            cfg.ior_r,
                            cfg.ior_g,
                            cfg.ior_b,
                            static_cast<float>(static_cast<uint8_t>(cfg.material)));
                glUniform4f(dock_u_.style_params,
                            cfg.dark_mode ? 1.0F : 0.0F,
                            cfg.increase_contrast ? 1.0F : 0.0F,
                            cfg.clear_dim_floor_enabled ? 1.0F : 0.0F,
                            cfg.clear_dim_floor);
                glUniform3f(dock_u_.dark_luma_curve,
                            cfg.dark_luma_a,
                            cfg.dark_luma_b,
                            cfg.dark_luma_c);
                glUniform4f(dock_u_.highlight_params,
                            cfg.highlight_angle_pos_deg * kDegToRad,
                            cfg.highlight_angle_neg_deg * kDegToRad,
                            cfg.highlight_intensity,
                            cfg.vibrant_saturation);
                glUniform4f(dock_u_.tint_params,
                            cfg.tint_rgb[0],
                            cfg.tint_rgb[1],
                            cfg.tint_rgb[2],
                            cfg.tint_strength);
            } else {
                glUseProgram(liquid_glass_prog_.program);
                glActiveTexture(GL_TEXTURE0);
                glBindTexture(GL_TEXTURE_2D, blur_tex);
                glUniform1i(liquid_u_.blur_tex, 0);

                glActiveTexture(GL_TEXTURE1);
                glBindTexture(GL_TEXTURE_2D, sharp_tex);
                glUniform1i(liquid_u_.source_tex, 1);

                glActiveTexture(GL_TEXTURE2);
                glBindTexture(GL_TEXTURE_2D, env_tex);
                glUniform1i(liquid_u_.env_tex, 2);

                glUniform4f(liquid_u_.quad_rect,
                            static_cast<float>(g.x),
                            static_cast<float>(g.y),
                            static_cast<float>(g.w),
                            static_cast<float>(g.h));
                glUniform2f(liquid_u_.fb_size, static_cast<float>(fb_w), static_cast<float>(fb_h));
                glUniform4f(liquid_u_.glass_rect,
                            static_cast<float>(g.x),
                            static_cast<float>(g.y),
                            static_cast<float>(g.w),
                            static_cast<float>(g.h));
                glUniform4f(liquid_u_.capture_rect,
                            static_cast<float>(c.x),
                            static_cast<float>(c.y),
                            static_cast<float>(c.w),
                            static_cast<float>(c.h));
                const auto& tab = cluster.tab;
                glUniform4f(liquid_u_.radii,
                            tab.radii[0],
                            tab.radii[1],
                            tab.radii[2],
                            tab.radii[3]);
                glUniform4f(liquid_u_.wash,
                            cfg.wash_rgb[0],
                            cfg.wash_rgb[1],
                            cfg.wash_rgb[2],
                            cfg.wash_alpha);
                glUniform4f(liquid_u_.lens_params,
                            cfg.liquid_rim_width,
                            cfg.liquid_pull,
                            cfg.liquid_split,
                            cfg.liquid_haze);
                glUniform4f(liquid_u_.finish_params,
                            cfg.liquid_vividness,
                            cfg.liquid_sheen,
                            cfg.dark_mode ? 1.0F : 0.0F,
                            static_cast<float>(tab.edge));
                glUniform4f(liquid_u_.flares_hangs,
                            tab.flare_left,
                            tab.flare_right,
                            tab.hang_left,
                            tab.hang_right);
                glUniform3f(liquid_u_.dark_luma_curve,
                            cfg.dark_luma_a,
                            cfg.dark_luma_b,
                            cfg.dark_luma_c);
                glUniform2f(liquid_u_.light_dir,
                            cfg.light_dir_x,
                            cfg.light_dir_y);
            }

            // Hardware-clip to every exact wl_surface->m_blurRegion sub-rect so multi-rect
            // concave bar tabs never shade or blur empty transparent space.
            if (cluster.rects.size() <= 1U) {
                glScissor(g.x, g.y, g.w, g.h);
                glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
            } else {
                for (const RectI& mr : cluster.rects) {
                    const RectI sc = mr.intersection(g);
                    if (!sc.empty()) {
                        glScissor(sc.x, sc.y, sc.w, sc.h);
                        glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
                    }
                }
            }
        }

        saved.restore();
    }

  private:
    bool initialized_ = false;
    bool failed_ = false;
    GLuint empty_vao_ = 0;

    ShaderProgram copy_prog_{};
    ShaderProgram down_prog_{};
    ShaderProgram up_prog_{};
    ShaderProgram dock_glass_prog_{};
    ShaderProgram liquid_glass_prog_{};

    CopyUniforms copy_u_{};
    DownsampleUniforms down_u_{};
    UpsampleUniforms up_u_{};
    DockGlassUniforms dock_u_{};
    LiquidLensUniforms liquid_u_{};

    std::unordered_map<MONITORID, MonitorGlassCache> caches_;
    std::vector<GLuint> deferred_fbos_;
    std::vector<GLuint> deferred_texs_;
};

// Global plugin state (single-threaded on compositor render loop).
HANDLE g_pluginHandle = nullptr;
Render::IHyprRenderer* g_renderer = nullptr;
CFunctionHook* g_renderLayerHook = nullptr;
CHyprSignalListener g_monitorRemovedListener;
CHyprSignalListener g_layerClosedListener;
GlassPipeline g_pipeline;

class CHyprlithicGlassPassElement final : public IPassElement {
  public:
    CHyprlithicGlassPassElement(Render::IHyprRenderer* renderer,
                                MONITORID monitor_id,
                                SurfaceRegionKey region_key,
                                GlassConfig cfg,
                                RegionCluster cluster,
                                CBox logical_bounds)
        : renderer_(renderer),
          monitor_id_(monitor_id),
          region_key_(region_key),
          cfg_(std::move(cfg)),
          cluster_(std::move(cluster)),
          logical_bounds_(logical_bounds) {}

    std::vector<UP<IPassElement>> draw(Render::CRenderContext& ctx) override {
        g_pipeline.render(renderer_, ctx, monitor_id_, region_key_, cfg_, cluster_);
        return {};
    }

    bool needsLiveBlur(Render::CRenderContext&) override {
        return false;
    }

    bool needsPrecomputeBlur(Render::CRenderContext&) override {
        return false;
    }

    bool undiscardable(Render::CRenderContext&) override {
        return true;
    }

    std::optional<CBox> boundingBox(Render::CRenderContext&) override {
        return logical_bounds_;
    }

    const char* passName() override {
        return "CHyprlithicGlassPassElement";
    }

    ePassElementType type() override {
        return EK_CUSTOM;
    }

  private:
    Render::IHyprRenderer* renderer_ = nullptr;
    MONITORID monitor_id_ = MONITOR_INVALID;
    SurfaceRegionKey region_key_{};
    GlassConfig cfg_{};
    RegionCluster cluster_{};
    CBox logical_bounds_{};
};

using RenderLayerFn = void (*)(Render::IHyprRenderer*,
                               Render::CRenderContext&,
                               PHLLS,
                               PHLMONITOR,
                               const Time::steady_tp&,
                               bool,
                               bool,
                               bool);

struct NativeBlurSuppressGuard {
    Desktop::View::CWLSurface* surface = nullptr;
    Desktop::Rule::CLayerRuleApplicator* rules = nullptr;
    bool had_bg_effect = false;
    bool had_blur_set_prop = false;
    bool prev_blur_set_prop = false;
    bool modified_surface = false;
    bool modified_rules = false;

    ~NativeBlurSuppressGuard() noexcept {
        if (modified_surface && surface) {
            surface->m_hasBackgroundEffect = had_bg_effect;
        }
        if (modified_rules && rules) {
            if (had_blur_set_prop) {
                rules->blur().set(prev_blur_set_prop, Desktop::Types::PRIORITY_SET_PROP);
            } else {
                rules->blur().unset(Desktop::Types::PRIORITY_SET_PROP);
            }
        }
    }
};

void hkRenderLayer(Render::IHyprRenderer* thisptr,
                   Render::CRenderContext& ctx,
                   PHLLS layer,
                   PHLMONITOR monitor,
                   const Time::steady_tp& time,
                   bool popups,
                   bool lockscreen,
                   bool workspaceScene) {
    if (thisptr) {
        g_renderer = thisptr;
    }

    NativeBlurSuppressGuard blur_guard{};

    if (thisptr &&
        thisptr->type() == Render::IHyprRenderer::RT_GL &&
        !popups &&
        !ctx.m_renderingSnapshot &&
        ctx.active() &&
        layer &&
        monitor &&
        hyprlithic::glass::is_target_namespace(layer->m_namespace)) {
        if (auto wl_surface = layer->wlSurface();
            wl_surface && wl_surface->m_hasBackgroundEffect && !wl_surface->m_blurRegion.empty()) {
            blur_guard.surface = wl_surface.get();
            blur_guard.had_bg_effect = true;
            blur_guard.modified_surface = true;

            const auto surf_box = layer->surfaceLogicalBox().value_or(layer->m_geometry);
            CRegion local_blur = wl_surface->m_blurRegion.copy();
            local_blur.translate(surf_box.pos() - monitor->m_position);

            const CBox monitor_local_bounds{
                surf_box.x - monitor->m_position.x,
                surf_box.y - monitor->m_position.y,
                surf_box.w,
                surf_box.h,
            };
            local_blur.intersect(monitor_local_bounds.x,
                                 monitor_local_bounds.y,
                                 monitor_local_bounds.w,
                                 monitor_local_bounds.h);

            const uint64_t surface_id = static_cast<uint64_t>(reinterpret_cast<uintptr_t>(layer.get()));
            GlassConfig preset_cfg = hyprlithic::glass::preset_for_namespace(layer->m_namespace, true);

            if (!local_blur.empty()) {
                const float scale = std::max(monitor->m_scale, 0.25F);
                CBox surf_px_box = monitor_local_bounds;
                surf_px_box.scale(scale);
                surf_px_box.round();
                const RectI surf_px_bounds{
                    .x = static_cast<int32_t>(std::lround(surf_px_box.x)),
                    .y = static_cast<int32_t>(std::lround(surf_px_box.y)),
                    .w = static_cast<int32_t>(std::lround(surf_px_box.w)),
                    .h = static_cast<int32_t>(std::lround(surf_px_box.h)),
                };

                uint8_t preferred_edge = 0U;
                if (preset_cfg.preset == GlassPreset::ShellBar) {
                    const double mon_w = monitor->m_size.x;
                    const double mon_h = monitor->m_size.y;
                    if (surf_box.h > surf_box.w && surf_box.w < mon_w * 0.5) {
                        preferred_edge = (monitor_local_bounds.x + surf_box.w * 0.5 < mon_w * 0.5) ? 2U : 3U;
                    } else {
                        preferred_edge = (monitor_local_bounds.y + surf_box.h * 0.5 < mon_h * 0.5) ? 0U : 1U;
                    }
                }

                std::vector<RectI> raw_px_rects;
                local_blur.forEachRect([&](const pixman_box32_t& b) {
                    CBox rbox{
                        static_cast<double>(b.x1),
                        static_cast<double>(b.y1),
                        static_cast<double>(b.x2 - b.x1),
                        static_cast<double>(b.y2 - b.y1),
                    };
                    rbox.scale(scale);
                    rbox.round();
                    const RectI ri{
                        .x = static_cast<int32_t>(std::lround(rbox.x)),
                        .y = static_cast<int32_t>(std::lround(rbox.y)),
                        .w = static_cast<int32_t>(std::lround(rbox.w)),
                        .h = static_cast<int32_t>(std::lround(rbox.h)),
                    };
                    if (!ri.empty()) {
                        raw_px_rects.push_back(ri);
                    }
                });

                std::vector<RegionCluster> clusters;
                if (preset_cfg.optics_model == OpticsModel::TahoeDock) {
                    // Preserve exact single-extent behavior for hyprlithic-dock / dock-popup.
                    const CBox logical_ext = local_blur.getExtents();
                    CBox px_box = logical_ext;
                    px_box.scale(scale);
                    px_box.round();
                    const RectI glass_px{
                        .x = static_cast<int32_t>(std::lround(px_box.x)),
                        .y = static_cast<int32_t>(std::lround(px_box.y)),
                        .w = static_cast<int32_t>(std::lround(px_box.w)),
                        .h = static_cast<int32_t>(std::lround(px_box.h)),
                    };
                    if (!glass_px.empty()) {
                        RegionCluster c{};
                        c.bbox = glass_px;
                        c.rects.push_back(glass_px);
                        c.mask_hash = hyprlithic::glass::hash_region_rects(c.rects);
                        clusters.push_back(std::move(c));
                    }
                } else {
                    clusters = hyprlithic::glass::decompose_blur_region(
                        raw_px_rects,
                        surf_px_bounds,
                        preset_cfg.preset,
                        kDefaultScreenRoundingPx * scale,
                        preferred_edge);
                }

                g_pipeline.trim_surface_regions(
                    monitor->m_id,
                    surface_id,
                    static_cast<uint32_t>(clusters.size()));

                const double inv_scale = 1.0 / static_cast<double>(scale);
                const double margin_logical =
                    static_cast<double>(preset_cfg.refraction_margin) * inv_scale;

                for (std::size_t idx = 0; idx < clusters.size(); ++idx) {
                    const RectI& bbox = clusters[idx].bbox;
                    CBox expanded_logical{
                        static_cast<double>(bbox.x) * inv_scale,
                        static_cast<double>(bbox.y) * inv_scale,
                        static_cast<double>(bbox.w) * inv_scale,
                        static_cast<double>(bbox.h) * inv_scale,
                    };
                    expanded_logical.expand(margin_logical);

                    Render::IHyprRenderer::addPassElement(
                        ctx,
                        makeUnique<CHyprlithicGlassPassElement>(
                            thisptr,
                            monitor->m_id,
                            SurfaceRegionKey{
                                .surface_id = surface_id,
                                .region_index = static_cast<uint32_t>(idx),
                            },
                            preset_cfg,
                            std::move(clusters[idx]),
                            expanded_logical));
                }
            } else {
                g_pipeline.trim_surface_regions(monitor->m_id, surface_id, 0U);
            }

            if (auto* ra = layer->m_ruleApplicator.get(); ra != nullptr) {
                auto& blur_var = ra->blur();
                if (blur_var.valueOr(false)) {
                    blur_guard.rules = ra;
                    blur_guard.modified_rules = true;
                    if (blur_var.hasValue() && blur_var.getPriority() == Desktop::Types::PRIORITY_SET_PROP) {
                        blur_guard.had_blur_set_prop = true;
                        blur_guard.prev_blur_set_prop = blur_var.value();
                    }
                    blur_var.set(false, Desktop::Types::PRIORITY_SET_PROP);
                }
            }
        }
    }

    if (g_renderLayerHook && g_renderLayerHook->m_original) {
        if (blur_guard.modified_surface && blur_guard.surface) {
            blur_guard.surface->m_hasBackgroundEffect = false;
        }
        reinterpret_cast<RenderLayerFn>(g_renderLayerHook->m_original)(
            thisptr, ctx, layer, monitor, time, popups, lockscreen, workspaceScene);
    }
}

void cleanup_all() noexcept {
    if (g_renderLayerHook && g_pluginHandle) {
        HyprlandAPI::removeFunctionHook(g_pluginHandle, g_renderLayerHook);
        g_renderLayerHook = nullptr;
    }
    g_monitorRemovedListener.reset();
    g_layerClosedListener.reset();

    if (eglGetCurrentContext() != EGL_NO_CONTEXT) {
        g_pipeline.destroy_gl_resources();
    } else if (g_renderer && g_renderer->type() == Render::IHyprRenderer::RT_GL) {
        if (auto gl = g_renderer->glBackend(); gl && gl->m_eglContext != EGL_NO_CONTEXT) {
            gl->makeEGLCurrent();
            if (eglGetCurrentContext() != EGL_NO_CONTEXT) {
                g_pipeline.destroy_gl_resources();
            }
        }
    }
    g_renderer = nullptr;
    g_pluginHandle = nullptr;
}

} // namespace

// Force dynamic export of Hyprland's inline client-hash symbol under -O3.
[[gnu::used]] const char* (*volatile g_clientHashExport)() = &__hyprland_api_get_client_hash;

APICALL EXPORT std::string PLUGIN_API_VERSION() {
    return HYPRLAND_API_VERSION;
}

APICALL EXPORT PLUGIN_DESCRIPTION_INFO PLUGIN_INIT(HANDLE handle) {
    g_pluginHandle = handle;

    const char* raw_server_hash = __hyprland_api_get_hash();
    const char* raw_client_hash = g_clientHashExport ? g_clientHashExport() : __hyprland_api_get_client_hash();
    const std::string server_hash = raw_server_hash ? raw_server_hash : "";
    const std::string client_hash = raw_client_hash ? raw_client_hash : "";
    const SVersionInfo ver = HyprlandAPI::getHyprlandVersion(handle);

    const bool hash_ok = !server_hash.empty() &&
                         server_hash == client_hash &&
                         ver.hash == GIT_COMMIT_HASH;
    if (!hash_ok) {
        HyprlandAPI::addNotification(
            handle,
            std::format("[hyprlithic-glass] ABI/hash mismatch (compositor={}, plugin={}); "
                        "refusing to attach render hooks (Tier 2 fallback).",
                        ver.hash,
                        GIT_COMMIT_HASH),
            CHyprColor{1.0F, 0.72F, 0.22F, 1.0F},
            6000.0F);
        return PLUGIN_DESCRIPTION_INFO{
            .name = "hyprlithic-glass",
            .description = "Liquid Glass compositor pass (disabled: Hyprland ABI mismatch)",
            .author = "Hyprlithic",
            .version = "0.2.0",
        };
    }

    const auto matches = HyprlandAPI::findFunctionsByName(handle, "renderLayer");
    void* render_layer_addr = nullptr;
    for (const auto& m : matches) {
        if (m.address != nullptr && m.demangled.contains("IHyprRenderer::renderLayer(")) {
            render_layer_addr = m.address;
            break;
        }
    }

    if (!render_layer_addr) {
        HyprlandAPI::addNotification(
            handle,
            "[hyprlithic-glass] Failed to locate Render::IHyprRenderer::renderLayer; "
            "falling back to Tier 2.",
            CHyprColor{1.0F, 0.45F, 0.35F, 1.0F},
            6000.0F);
        return PLUGIN_DESCRIPTION_INFO{
            .name = "hyprlithic-glass",
            .description = "Liquid Glass compositor pass (disabled: symbol not found)",
            .author = "Hyprlithic",
            .version = "0.2.0",
        };
    }

    g_renderLayerHook = HyprlandAPI::createFunctionHook(
        handle,
        render_layer_addr,
        reinterpret_cast<void*>(&hkRenderLayer));
    if (!g_renderLayerHook || !g_renderLayerHook->hook()) {
        if (g_renderLayerHook) {
            HyprlandAPI::removeFunctionHook(handle, g_renderLayerHook);
            g_renderLayerHook = nullptr;
        }
        HyprlandAPI::addNotification(
            handle,
            "[hyprlithic-glass] Failed to install renderLayer hook; falling back to Tier 2.",
            CHyprColor{1.0F, 0.45F, 0.35F, 1.0F},
            6000.0F);
        return PLUGIN_DESCRIPTION_INFO{
            .name = "hyprlithic-glass",
            .description = "Liquid Glass compositor pass (disabled: hook failed)",
            .author = "Hyprlithic",
            .version = "0.2.0",
        };
    }

    g_monitorRemovedListener = Event::bus()->m_events.monitor.preRemoved.listen([](PHLMONITOR mon) {
        if (mon) {
            g_pipeline.release_monitor(mon->m_id);
        }
    });

    g_layerClosedListener = Event::bus()->m_events.layer.closed.listen([](PHLLS layer) {
        if (layer) {
            g_pipeline.release_surface(static_cast<uint64_t>(reinterpret_cast<uintptr_t>(layer.get())));
        }
    });

    return PLUGIN_DESCRIPTION_INFO{
        .name = "hyprlithic-glass",
        .description = "Tahoe dock + LiquidLens native shell compositor pass (clipped Dual Kawase + Snell + dispersion)",
        .author = "Hyprlithic",
        .version = "0.2.0",
    };
}

APICALL EXPORT void PLUGIN_EXIT() {
    cleanup_all();
}
