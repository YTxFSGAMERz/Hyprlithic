#include "hyprlithic_render.h"
#include "bar_renderer.hpp"
#include "egl_context.hpp"
#include "liquid_glass.hpp"
#include "m3_shapes.hpp"
#include "scene_renderer.hpp"
#include "text_engine.hpp"
#include "texture_store.hpp"
#include "wayland_context.hpp"
#include "wayland_layer.hpp"

#include <cairo/cairo.h>
#include <gdk-pixbuf/gdk-pixbuf.h>
#include <pango/pangocairo.h>

#include <algorithm>
#include <cstring>
#include <memory>
#include <string>
#include <vector>

struct HyprlithicRenderer {
    hyprlithic::render::EglContext egl;
    hyprlithic::render::LiquidGlassPipeline glass;
    hyprlithic::render::TextureStore textures;
    hyprlithic::render::TextTextureCache text_cache;
    hyprlithic::render::SceneRenderer scene;
    std::string last_error;

    ~HyprlithicRenderer() {
        if (egl.valid()) {
            std::string err;
            egl.make_current(err);
            scene.destroy();
            text_cache.clear();
            textures.clear();
            glass.destroy();
        }
    }
};

struct HyprlithicLayerWindow {
    hyprlithic::render::WaylandLayerWindow win;
};

struct HyprlithicContext {
    hyprlithic::render::WaylandContext ctx;
};

struct HyprlithicSurface {
    std::unique_ptr<hyprlithic::render::WaylandSurface> impl;
};

struct HyprlithicSessionLock {
    std::unique_ptr<hyprlithic::render::WaylandSessionLock> impl;
};

extern "C" {

/* --------------------------------------------------------------------------
 * M3 SDF helpers
 * -------------------------------------------------------------------------- */

float hyprlithic_m3_shape_sdf(int32_t shape, float px, float py, float custom_sides) {
    return hyprlithic::render::m3_shape_sdf(shape, px, py, custom_sides);
}

float hyprlithic_m3_shape_min_boundary_radius(int32_t shape) {
    return hyprlithic::render::m3_shape_min_boundary_radius(shape);
}

float hyprlithic_tab_fillet_sdf(float px, float py, float w, float h,
                                const float radii[4],
                                const float flares[2],
                                const float hangs[2],
                                float edge) {
    const float r_def[4] = { 0.0f, 0.0f, 0.0f, 0.0f };
    const float z2[2] = { 0.0f, 0.0f };
    return hyprlithic::render::tab_fillet_sdf(px, py, w, h,
                                              radii != nullptr ? radii : r_def,
                                              flares != nullptr ? flares : z2,
                                              hangs != nullptr ? hangs : z2,
                                              edge);
}

/* --------------------------------------------------------------------------
 * Context, surfaces, session lock, DnD, textures
 * -------------------------------------------------------------------------- */

HyprlithicContext* hyprlithic_context_create(const char* shader_dir) {
    try {
        auto h = std::make_unique<HyprlithicContext>();
        if (!h->ctx.init(shader_dir)) {
            return nullptr;
        }
        return h.release();
    } catch (...) {
        return nullptr;
    }
}

void hyprlithic_context_destroy(HyprlithicContext* ctx) {
    delete ctx;
}

const char* hyprlithic_context_last_error(const HyprlithicContext* ctx) {
    if (ctx == nullptr) return "null context";
    return ctx->ctx.last_error().c_str();
}

int32_t hyprlithic_context_get_gpu_info(const HyprlithicContext* ctx, HyprlithicGpuInfo* out_info) {
    if (ctx == nullptr || out_info == nullptr) return 0;
    *out_info = ctx->ctx.gpu_info();
    return 1;
}

int32_t hyprlithic_context_has_bg_effect(const HyprlithicContext* ctx) {
    return (ctx != nullptr && ctx->ctx.has_bg_effect()) ? 1 : 0;
}

int32_t hyprlithic_context_has_screencopy(const HyprlithicContext* ctx) {
    return (ctx != nullptr && ctx->ctx.has_screencopy()) ? 1 : 0;
}

int32_t hyprlithic_context_has_session_lock(const HyprlithicContext* ctx) {
    return (ctx != nullptr && ctx->ctx.has_session_lock()) ? 1 : 0;
}

int32_t hyprlithic_context_has_cursor_shape(const HyprlithicContext* ctx) {
    return (ctx != nullptr && ctx->ctx.has_cursor_shape()) ? 1 : 0;
}

int32_t hyprlithic_context_has_fractional_scale(const HyprlithicContext* ctx) {
    return (ctx != nullptr && ctx->ctx.has_fractional_scale()) ? 1 : 0;
}

int32_t hyprlithic_context_glass_tier(const HyprlithicContext* ctx) {
    return ctx != nullptr ? ctx->ctx.glass_tier() : HYPRLITHIC_GLASS_TIER_SOLID;
}

int32_t hyprlithic_context_get_wl_fd(const HyprlithicContext* ctx) {
    return ctx != nullptr ? ctx->ctx.wl_fd() : -1;
}

uint32_t hyprlithic_context_get_outputs(const HyprlithicContext* ctx,
                                        HyprlithicOutputInfo* out_outputs,
                                        uint32_t max_count) {
    if (ctx == nullptr) return 0u;
    return ctx->ctx.get_outputs(out_outputs, max_count);
}

int32_t hyprlithic_context_poll_event(HyprlithicContext* ctx,
                                      HyprlithicEvent* out_event,
                                      int32_t timeout_ms) {
    if (ctx == nullptr || out_event == nullptr) return 0;
    return ctx->ctx.poll_event(*out_event, timeout_ms) ? 1 : 0;
}

int32_t hyprlithic_context_dispatch_pending(HyprlithicContext* ctx) {
    if (ctx == nullptr) return 0;
    return ctx->ctx.dispatch_pending() ? 1 : 0;
}

HyprlithicSurface* hyprlithic_layer_surface_create(HyprlithicContext* ctx,
                                                   const HyprlithicLayerDesc* desc) {
    if (ctx == nullptr || desc == nullptr) return nullptr;
    try {
        std::unique_ptr<hyprlithic::render::WaylandSurface> raw(ctx->ctx.create_layer_surface(*desc));
        if (!raw) return nullptr;
        auto h = std::make_unique<HyprlithicSurface>();
        h->impl = std::move(raw);
        return h.release();
    } catch (...) {
        return nullptr;
    }
}

HyprlithicSurface* hyprlithic_popup_surface_create(HyprlithicContext* ctx,
                                                   const HyprlithicPopupDesc* desc) {
    if (ctx == nullptr || desc == nullptr || desc->parent == nullptr || !desc->parent->impl) {
        return nullptr;
    }
    try {
        std::unique_ptr<hyprlithic::render::WaylandSurface> raw(
            ctx->ctx.create_popup_surface(*desc, desc->parent->impl.get()));
        if (!raw) return nullptr;
        auto h = std::make_unique<HyprlithicSurface>();
        h->impl = std::move(raw);
        return h.release();
    } catch (...) {
        return nullptr;
    }
}

void hyprlithic_surface_destroy(HyprlithicSurface* surf) {
    delete surf;
}

uint32_t hyprlithic_surface_id(const HyprlithicSurface* surf) {
    return (surf != nullptr && surf->impl) ? surf->impl->id() : 0u;
}

int32_t hyprlithic_surface_kind(const HyprlithicSurface* surf) {
    return (surf != nullptr && surf->impl) ? static_cast<int32_t>(surf->impl->kind()) : -1;
}

float hyprlithic_surface_scale(const HyprlithicSurface* surf) {
    return (surf != nullptr && surf->impl) ? surf->impl->scale() : 1.0f;
}

int32_t hyprlithic_surface_resize(HyprlithicSurface* surf, uint32_t width, uint32_t height) {
    return (surf != nullptr && surf->impl && surf->impl->resize(width, height)) ? 1 : 0;
}

int32_t hyprlithic_surface_set_layer_props(HyprlithicSurface* surf, const HyprlithicLayerDesc* desc) {
    return (surf != nullptr && surf->impl && desc != nullptr && surf->impl->set_layer_props(*desc)) ? 1 : 0;
}

int32_t hyprlithic_surface_set_cursor_shape(HyprlithicSurface* surf, int32_t shape, uint32_t enter_serial) {
    return (surf != nullptr && surf->impl && surf->impl->set_cursor_shape(shape, enter_serial)) ? 1 : 0;
}

int32_t hyprlithic_surface_submit_scene(HyprlithicSurface* surf, const HyprlithicSceneBatch* batch) {
    if (surf == nullptr || !surf->impl || batch == nullptr) return 0;
    try {
        return surf->impl->submit_scene(*batch) ? 1 : 0;
    } catch (...) {
        return 0;
    }
}

int32_t hyprlithic_surface_frame_pending(const HyprlithicSurface* surf) {
    return (surf != nullptr && surf->impl && surf->impl->frame_pending()) ? 1 : 0;
}

int32_t hyprlithic_surface_needs_redraw(const HyprlithicSurface* surf) {
    return (surf != nullptr && surf->impl && surf->impl->needs_redraw()) ? 1 : 0;
}

void hyprlithic_surface_mark_dirty(HyprlithicSurface* surf) {
    if (surf != nullptr && surf->impl) surf->impl->mark_dirty();
}

void hyprlithic_surface_request_frame(HyprlithicSurface* surf) {
    if (surf != nullptr && surf->impl) surf->impl->request_frame();
}

int32_t hyprlithic_surface_recapture_backdrop(HyprlithicSurface* surf,
                                              int32_t output_x,
                                              int32_t output_y,
                                              uint32_t width,
                                              uint32_t height) {
    return (surf != nullptr && surf->impl &&
            surf->impl->recapture_backdrop(output_x, output_y, width, height)) ? 1 : 0;
}

int32_t hyprlithic_context_accept_dnd(HyprlithicContext* ctx, uint64_t offer_id, const char* mime_type) {
    return (ctx != nullptr && ctx->ctx.accept_dnd(offer_id, mime_type)) ? 1 : 0;
}

int32_t hyprlithic_context_read_dnd(HyprlithicContext* ctx,
                                    uint64_t offer_id,
                                    const char* mime_type,
                                    uint8_t* out_buf,
                                    size_t buf_cap,
                                    size_t* out_len) {
    return (ctx != nullptr && ctx->ctx.read_dnd(offer_id, mime_type, out_buf, buf_cap, out_len)) ? 1 : 0;
}

int32_t hyprlithic_context_finish_dnd(HyprlithicContext* ctx, uint64_t offer_id) {
    return (ctx != nullptr && ctx->ctx.finish_dnd(offer_id)) ? 1 : 0;
}

HyprlithicSessionLock* hyprlithic_session_lock_create(HyprlithicContext* ctx) {
    if (ctx == nullptr) return nullptr;
    try {
        auto h = std::make_unique<HyprlithicSessionLock>();
        h->impl = std::make_unique<hyprlithic::render::WaylandSessionLock>(ctx->ctx);
        if (!h->impl->init()) {
            return nullptr;
        }
        return h.release();
    } catch (...) {
        return nullptr;
    }
}

void hyprlithic_session_lock_destroy(HyprlithicSessionLock* lock, int32_t unlock_and_destroy) {
    if (lock == nullptr) return;
    if (lock->impl) {
        lock->impl->destroy(unlock_and_destroy != 0);
    }
    delete lock;
}

int32_t hyprlithic_session_lock_is_locked(const HyprlithicSessionLock* lock) {
    return (lock != nullptr && lock->impl && lock->impl->is_locked()) ? 1 : 0;
}

HyprlithicSurface* hyprlithic_session_lock_create_surface(HyprlithicSessionLock* lock,
                                                          const char* output_name) {
    if (lock == nullptr || !lock->impl) return nullptr;
    try {
        std::unique_ptr<hyprlithic::render::WaylandSurface> raw(lock->impl->create_surface(output_name));
        if (!raw) return nullptr;
        auto h = std::make_unique<HyprlithicSurface>();
        h->impl = std::move(raw);
        return h.release();
    } catch (...) {
        return nullptr;
    }
}

uint32_t hyprlithic_texture_create_rgba(HyprlithicContext* ctx,
                                        const uint8_t* rgba,
                                        uint32_t width,
                                        uint32_t height,
                                        uint32_t stride_bytes,
                                        int32_t generate_mipmaps) {
    if (ctx == nullptr) return 0u;
    return ctx->ctx.texture_create_rgba(rgba, width, height, stride_bytes, generate_mipmaps != 0);
}

int32_t hyprlithic_texture_update_rgba(HyprlithicContext* ctx,
                                       uint32_t handle,
                                       const uint8_t* rgba,
                                       uint32_t width,
                                       uint32_t height,
                                       uint32_t stride_bytes,
                                       int32_t generate_mipmaps) {
    return (ctx != nullptr &&
            ctx->ctx.texture_update_rgba(handle, rgba, width, height, stride_bytes, generate_mipmaps != 0))
               ? 1
               : 0;
}

uint32_t hyprlithic_texture_load_file(HyprlithicContext* ctx,
                                      const char* path,
                                      uint32_t target_w,
                                      uint32_t target_h,
                                      uint32_t* out_w,
                                      uint32_t* out_h) {
    if (ctx == nullptr) return 0u;
    return ctx->ctx.texture_load_file(path, target_w, target_h, out_w, out_h);
}

uint32_t hyprlithic_texture_load_svg_data(HyprlithicContext* ctx,
                                          const uint8_t* svg_bytes,
                                          size_t len,
                                          uint32_t target_w,
                                          uint32_t target_h,
                                          uint32_t* out_w,
                                          uint32_t* out_h) {
    if (ctx == nullptr) return 0u;
    return ctx->ctx.texture_load_svg_data(svg_bytes, len, target_w, target_h, out_w, out_h);
}

void hyprlithic_texture_destroy(HyprlithicContext* ctx, uint32_t handle) {
    if (ctx != nullptr) ctx->ctx.texture_destroy(handle);
}

/* --------------------------------------------------------------------------
 * Pango / Cairo / HarfBuzz text & font API
 * -------------------------------------------------------------------------- */

int32_t hyprlithic_register_font_file(const char* font_path) {
    return hyprlithic::render::register_font_file(font_path) ? 1 : 0;
}

int32_t hyprlithic_register_font_dir(const char* dir_path) {
    return hyprlithic::render::register_font_dir(dir_path);
}

int32_t hyprlithic_text_measure(const char* text,
                                size_t text_len,
                                const HyprlithicTextStyle* style,
                                float max_width,
                                float max_height,
                                HyprlithicTextMetrics* out_metrics) {
    if (text == nullptr || style == nullptr || out_metrics == nullptr) return 0;
    return hyprlithic::render::measure_text_styled(text, text_len, *style, max_width, max_height, *out_metrics)
               ? 1
               : 0;
}

int32_t hyprlithic_text_rasterize_rgba(const char* text,
                                       size_t text_len,
                                       const HyprlithicTextStyle* style,
                                       float max_width,
                                       float max_height,
                                       float scale,
                                       uint8_t* out_rgba,
                                       size_t buf_cap,
                                       uint32_t* out_w,
                                       uint32_t* out_h,
                                       HyprlithicTextMetrics* out_metrics) {
    if (text == nullptr || style == nullptr || out_w == nullptr || out_h == nullptr) return 0;
    std::vector<uint8_t> rgba;
    HyprlithicTextMetrics metrics{};
    uint32_t w = 0, h = 0;
    if (!hyprlithic::render::rasterize_text_premul_rgba(text, text_len, *style, max_width, max_height,
                                                        scale, rgba, w, h, metrics)) {
        return 0;
    }
    *out_w = w;
    *out_h = h;
    if (out_metrics != nullptr) *out_metrics = metrics;
    if (out_rgba == nullptr) return 1;
    if (buf_cap < rgba.size()) return 0;
    std::memcpy(out_rgba, rgba.data(), rgba.size());
    return 1;
}

/* --------------------------------------------------------------------------
 * Headless renderer & legacy Wave 0 compatibility API
 * -------------------------------------------------------------------------- */

HyprlithicRenderer* hyprlithic_renderer_create_headless(const char* shader_dir) {
    try {
        auto renderer = std::make_unique<HyprlithicRenderer>();
        if (!renderer->egl.init_headless(renderer->last_error)) {
            return renderer.release();
        }
        if (shader_dir != nullptr) {
            renderer->glass.init(shader_dir, renderer->last_error);
        }
        return renderer.release();
    } catch (...) {
        return nullptr;
    }
}

void hyprlithic_renderer_destroy(HyprlithicRenderer* renderer) {
    delete renderer;
}

int hyprlithic_renderer_shaders_ready(const HyprlithicRenderer* renderer) {
    return (renderer != nullptr && renderer->glass.ready()) ? 1 : 0;
}

int hyprlithic_renderer_all_shaders_ready(const HyprlithicRenderer* renderer) {
    return (renderer != nullptr && renderer->glass.all_ready()) ? 1 : 0;
}

const char* hyprlithic_renderer_gl_version(const HyprlithicRenderer* renderer) {
    return renderer != nullptr ? renderer->egl.gl_version() : nullptr;
}

int32_t hyprlithic_renderer_get_gpu_info(const HyprlithicRenderer* renderer, HyprlithicGpuInfo* out_info) {
    if (renderer == nullptr || out_info == nullptr) return 0;
    *out_info = renderer->egl.gpu_info();
    return 1;
}

const char* hyprlithic_renderer_last_error(const HyprlithicRenderer* renderer) {
    return renderer != nullptr ? renderer->last_error.c_str() : "null renderer";
}

int hyprlithic_renderer_draw_glass_offscreen(
    HyprlithicRenderer* renderer,
    const HyprlithicGlassParams* params,
    int use_frosted_edge
) {
    if (renderer == nullptr || params == nullptr) return 0;
    try {
        if (!renderer->egl.make_current(renderer->last_error)) return 0;
        return renderer->glass.draw_offscreen(*params, use_frosted_edge != 0, renderer->last_error) ? 1 : 0;
    } catch (const std::exception& ex) {
        renderer->last_error = ex.what();
        return 0;
    } catch (...) {
        renderer->last_error = "unknown C++ exception";
        return 0;
    }
}

int hyprlithic_renderer_draw_shader_offscreen(
    HyprlithicRenderer* renderer,
    const HyprlithicShaderParams* params,
    uint32_t width,
    uint32_t height
) {
    if (renderer == nullptr || params == nullptr) return 0;
    try {
        if (!renderer->egl.make_current(renderer->last_error)) return 0;
        const auto* t0 = renderer->textures.lookup(params->tex0);
        const auto* t1 = renderer->textures.lookup(params->tex1);
        return renderer->glass.draw_shader_offscreen(
                   *params, width, height,
                   t0 != nullptr ? t0->gl_tex : 0u,
                   t1 != nullptr ? t1->gl_tex : 0u,
                   renderer->last_error)
                   ? 1
                   : 0;
    } catch (const std::exception& ex) {
        renderer->last_error = ex.what();
        return 0;
    } catch (...) {
        renderer->last_error = "unknown C++ exception";
        return 0;
    }
}

static int submit_scene_offscreen_impl(
    HyprlithicRenderer* renderer,
    const HyprlithicSceneBatch* batch,
    const uint8_t* backdrop_rgba,
    uint32_t backdrop_w,
    uint32_t backdrop_h,
    uint8_t* out_rgba,
    size_t out_cap
) {
    if (renderer == nullptr || batch == nullptr) return 0;
    try {
        if (!renderer->egl.make_current(renderer->last_error)) return 0;
        const float scale = batch->scale > 0.01f ? batch->scale : 1.0f;
        const uint32_t pw = std::max<uint32_t>(1u, static_cast<uint32_t>(static_cast<float>(batch->width) * scale));
        const uint32_t ph = std::max<uint32_t>(1u, static_cast<uint32_t>(static_cast<float>(batch->height) * scale));
        const size_t needed = static_cast<size_t>(pw) * static_cast<size_t>(ph) * 4u;
        if (out_rgba != nullptr && out_cap < needed) {
            renderer->last_error = "output buffer too small";
            return 0;
        }

        GLuint tex_out = 0, fbo = 0;
        glGenTextures(1, &tex_out);
        glBindTexture(GL_TEXTURE_2D, tex_out);
        glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8, static_cast<GLsizei>(pw), static_cast<GLsizei>(ph),
                     0, GL_RGBA, GL_UNSIGNED_BYTE, nullptr);
        glGenFramebuffers(1, &fbo);
        glBindFramebuffer(GL_FRAMEBUFFER, fbo);
        glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, tex_out, 0);

        bool ok = glCheckFramebufferStatus(GL_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE;
        if (!ok) {
            renderer->last_error = "scene offscreen framebuffer incomplete";
        } else {
            std::vector<uint8_t> bd;
            hyprlithic::render::BackdropSource src{};
            if (backdrop_rgba != nullptr && backdrop_w > 0 && backdrop_h > 0) {
                src = hyprlithic::render::BackdropSource{ true, backdrop_w, backdrop_h, backdrop_rgba };
            } else {
                // Simple synthetic gradient backdrop fallback when no wallpaper is provided.
                bd.resize(needed);
                for (uint32_t y = 0; y < ph; ++y) {
                    for (uint32_t x = 0; x < pw; ++x) {
                        const size_t idx = (static_cast<size_t>(y) * pw + x) * 4u;
                        bd[idx + 0] = static_cast<uint8_t>((x * 255u) / std::max<uint32_t>(1u, pw - 1u));
                        bd[idx + 1] = static_cast<uint8_t>((y * 255u) / std::max<uint32_t>(1u, ph - 1u));
                        bd[idx + 2] = 160u;
                        bd[idx + 3] = 255u;
                    }
                }
                src = hyprlithic::render::BackdropSource{ true, pw, ph, bd.data() };
            }
            ok = renderer->scene.render_batch(*batch, renderer->glass.shaders(), renderer->textures,
                                              renderer->text_cache, src, false, pw, ph, scale,
                                              renderer->last_error);
            glFinish();
            if (ok && out_rgba != nullptr) {
                glReadPixels(0, 0, static_cast<GLsizei>(pw), static_cast<GLsizei>(ph),
                             GL_RGBA, GL_UNSIGNED_BYTE, out_rgba);
            }
        }

        glBindFramebuffer(GL_FRAMEBUFFER, 0);
        glDeleteFramebuffers(1, &fbo);
        glDeleteTextures(1, &tex_out);
        return ok ? 1 : 0;
    } catch (const std::exception& ex) {
        renderer->last_error = ex.what();
        return 0;
    } catch (...) {
        renderer->last_error = "unknown C++ exception";
        return 0;
    }
}

int hyprlithic_renderer_submit_scene_offscreen(
    HyprlithicRenderer* renderer,
    const HyprlithicSceneBatch* batch,
    uint8_t* out_rgba,
    size_t out_cap
) {
    return submit_scene_offscreen_impl(renderer, batch, nullptr, 0, 0, out_rgba, out_cap);
}

int hyprlithic_renderer_submit_scene_offscreen_with_backdrop(
    HyprlithicRenderer* renderer,
    const HyprlithicSceneBatch* batch,
    const uint8_t* backdrop_rgba,
    uint32_t backdrop_w,
    uint32_t backdrop_h,
    uint8_t* out_rgba,
    size_t out_cap
) {
    return submit_scene_offscreen_impl(renderer, batch, backdrop_rgba, backdrop_w, backdrop_h, out_rgba, out_cap);
}

int hyprlithic_load_image_rgba_scaled(
    const char* path,
    uint32_t target_w,
    uint32_t target_h,
    uint8_t* out_rgba,
    size_t out_cap
) {
    if (path == nullptr || out_rgba == nullptr || target_w == 0 || target_h == 0) return 0;
    const size_t needed = static_cast<size_t>(target_w) * static_cast<size_t>(target_h) * 4u;
    if (out_cap < needed) return 0;

    GError* gerr = nullptr;
    GdkPixbuf* raw = gdk_pixbuf_new_from_file(path, &gerr);
    if (raw == nullptr) {
        if (gerr != nullptr) g_error_free(gerr);
        return 0;
    }

    const int src_w = gdk_pixbuf_get_width(raw);
    const int src_h = gdk_pixbuf_get_height(raw);
    if (src_w <= 0 || src_h <= 0) {
        g_object_unref(raw);
        return 0;
    }

    const double sx = static_cast<double>(target_w) / static_cast<double>(src_w);
    const double sy = static_cast<double>(target_h) / static_cast<double>(src_h);
    const double scale = std::max(sx, sy);
    const int scaled_w = std::max(static_cast<int>(target_w), static_cast<int>(std::ceil(static_cast<double>(src_w) * scale)));
    const int scaled_h = std::max(static_cast<int>(target_h), static_cast<int>(std::ceil(static_cast<double>(src_h) * scale)));

    GdkPixbuf* scaled = gdk_pixbuf_scale_simple(raw, scaled_w, scaled_h, GDK_INTERP_BILINEAR);
    g_object_unref(raw);
    if (scaled == nullptr) return 0;

    const int off_x = std::max(0, (scaled_w - static_cast<int>(target_w)) / 2);
    const int off_y = std::max(0, (scaled_h - static_cast<int>(target_h)) / 2);
    GdkPixbuf* cropped = gdk_pixbuf_new_subpixbuf(scaled, off_x, off_y, static_cast<int>(target_w), static_cast<int>(target_h));
    if (cropped == nullptr) {
        g_object_unref(scaled);
        return 0;
    }

    const int rowstride = gdk_pixbuf_get_rowstride(cropped);
    const int n_ch = gdk_pixbuf_get_n_channels(cropped);
    const guchar* pixels = gdk_pixbuf_read_pixels(cropped);
    for (uint32_t y = 0; y < target_h; ++y) {
        const guchar* sr = pixels + static_cast<size_t>(y) * static_cast<size_t>(rowstride);
        uint8_t* dr = out_rgba + static_cast<size_t>(y) * static_cast<size_t>(target_w) * 4u;
        for (uint32_t x = 0; x < target_w; ++x) {
            const guchar* p = sr + static_cast<size_t>(x) * static_cast<size_t>(n_ch);
            dr[x * 4u + 0u] = p[0];
            dr[x * 4u + 1u] = p[1];
            dr[x * 4u + 2u] = p[2];
            dr[x * 4u + 3u] = n_ch >= 4 ? p[3] : 255u;
        }
    }

    g_object_unref(cropped);
    g_object_unref(scaled);
    return 1;
}

uint64_t hyprlithic_renderer_compute_scene_hash(const HyprlithicSceneBatch* batch) {
    if (batch == nullptr) return 0ULL;
    return hyprlithic::render::SceneRenderer::compute_batch_hash(*batch);
}

int hyprlithic_renderer_measure_text(
    const char* text,
    const char* font_desc,
    int* out_width,
    int* out_height
) {
    if (text == nullptr || out_width == nullptr || out_height == nullptr) return 0;
    cairo_surface_t* surface = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, 1, 1);
    if (cairo_surface_status(surface) != CAIRO_STATUS_SUCCESS) {
        cairo_surface_destroy(surface);
        return 0;
    }
    cairo_t* cr = cairo_create(surface);
    PangoLayout* layout = pango_cairo_create_layout(cr);
    if (font_desc != nullptr && font_desc[0] != '\0') {
        PangoFontDescription* desc = pango_font_description_from_string(font_desc);
        pango_layout_set_font_description(layout, desc);
        pango_font_description_free(desc);
    }
    pango_layout_set_text(layout, text, -1);
    int w = 0, h = 0;
    pango_layout_get_pixel_size(layout, &w, &h);
    *out_width = w;
    *out_height = h;
    g_object_unref(layout);
    cairo_destroy(cr);
    cairo_surface_destroy(surface);
    return 1;
}

uint32_t hyprlithic_renderer_texture_create_rgba(
    HyprlithicRenderer* renderer,
    const uint8_t* rgba,
    uint32_t width,
    uint32_t height,
    uint32_t stride_bytes,
    int32_t generate_mipmaps
) {
    if (renderer == nullptr || !renderer->egl.make_current(renderer->last_error)) return 0u;
    return renderer->textures.create_rgba(rgba, width, height, stride_bytes, generate_mipmaps != 0);
}

uint32_t hyprlithic_renderer_texture_load_svg_data(
    HyprlithicRenderer* renderer,
    const uint8_t* svg_bytes,
    size_t len,
    uint32_t target_w,
    uint32_t target_h,
    uint32_t* out_w,
    uint32_t* out_h
) {
    if (renderer == nullptr || !renderer->egl.make_current(renderer->last_error)) return 0u;
    return renderer->textures.load_svg_data(svg_bytes, len, target_w, target_h, out_w, out_h);
}

void hyprlithic_renderer_texture_destroy(HyprlithicRenderer* renderer, uint32_t handle) {
    if (renderer == nullptr) return;
    if (renderer->egl.make_current(renderer->last_error)) {
        renderer->textures.destroy(handle);
    }
}

HyprlithicLayerWindow* hyprlithic_layer_create(const HyprlithicLayerConfig* cfg) {
    if (cfg == nullptr) return nullptr;
    try {
        auto w = std::make_unique<HyprlithicLayerWindow>();
        if (!w->win.init(*cfg)) return nullptr;
        return w.release();
    } catch (...) {
        return nullptr;
    }
}

void hyprlithic_layer_destroy(HyprlithicLayerWindow* win) {
    delete win;
}

int hyprlithic_layer_poll(HyprlithicLayerWindow* win, HyprlithicInputEvent* out_event, int timeout_ms) {
    if (win == nullptr || out_event == nullptr) return 0;
    return win->win.poll_event(*out_event, timeout_ms) ? 1 : 0;
}

int hyprlithic_layer_resize(HyprlithicLayerWindow* win, uint32_t width, uint32_t height) {
    if (win == nullptr) return 0;
    return win->win.resize(width, height) ? 1 : 0;
}

int hyprlithic_layer_recapture_backdrop(HyprlithicLayerWindow* win, int32_t output_x, int32_t output_y) {
    if (win == nullptr) return 0;
    return win->win.recapture_backdrop(output_x, output_y) ? 1 : 0;
}

int hyprlithic_layer_render_resources_ui(
    HyprlithicLayerWindow* win,
    const HyprlithicTelemetryView* view,
    uint32_t width,
    uint32_t height,
    HyprlithicRect* out_pill_rect,
    HyprlithicRect* out_reclaim_rect
) {
    if (win == nullptr || view == nullptr) return 0;
    try {
        std::vector<uint8_t> rgba;
        hyprlithic::render::ResourcesLayoutResult layout{};
        if (!hyprlithic::render::render_resources_ui_rgba(*view, width, height, rgba, layout)) {
            return 0;
        }
        if (out_pill_rect != nullptr) *out_pill_rect = layout.pill_rect;
        if (out_reclaim_rect != nullptr) *out_reclaim_rect = layout.reclaim_btn;
        return win->win.present_glass_and_ui(rgba.data(), width, height, layout, view->theme) ? 1 : 0;
    } catch (...) {
        return 0;
    }
}

const char* hyprlithic_layer_last_error(const HyprlithicLayerWindow* win) {
    return win != nullptr ? win->win.last_error().c_str() : "null layer window";
}

} // extern "C"
