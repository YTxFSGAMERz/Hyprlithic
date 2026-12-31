#include "scene_renderer.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstring>

namespace hyprlithic::render {

namespace {

uint64_t fnv1a_bytes(uint64_t h, const void* data, size_t len) {
    if (data == nullptr || len == 0) {
        return h;
    }
    const auto* p = static_cast<const uint8_t*>(data);
    for (size_t i = 0; i < len; ++i) {
        h ^= static_cast<uint64_t>(p[i]);
        h *= 1099511628211ULL;
    }
    return h;
}

void upload_gradient(GLuint prog, const HyprlithicSceneBatch& batch, uint32_t gradient_index) {
    const GLint loc_kind = glGetUniformLocation(prog, "uGradKind");
    if (loc_kind < 0) return;

    if (gradient_index == 0 || batch.gradients == nullptr || gradient_index > batch.gradient_count) {
        glUniform1i(loc_kind, 0);
        return;
    }
    const HyprlithicGradient& g = batch.gradients[gradient_index - 1u];
    const uint32_t count = std::min<uint32_t>(g.stop_count, HYPRLITHIC_MAX_GRADIENT_STOPS);
    if (g.kind == HYPRLITHIC_GRADIENT_NONE || count == 0) {
        glUniform1i(loc_kind, 0);
        return;
    }

    glUniform1i(loc_kind, g.kind);
    glUniform4f(glGetUniformLocation(prog, "uGradGeom"), g.start_x, g.start_y, g.end_x, g.end_y);
    glUniform1f(glGetUniformLocation(prog, "uGradRadius"), g.radius);
    glUniform1i(glGetUniformLocation(prog, "uGradStopCount"), static_cast<GLint>(count));

    float offsets[HYPRLITHIC_MAX_GRADIENT_STOPS]{};
    float colors[HYPRLITHIC_MAX_GRADIENT_STOPS * 4]{};
    for (uint32_t i = 0; i < count; ++i) {
        offsets[i] = g.stops[i].offset;
        colors[i * 4 + 0] = g.stops[i].color.r;
        colors[i * 4 + 1] = g.stops[i].color.g;
        colors[i * 4 + 2] = g.stops[i].color.b;
        colors[i * 4 + 3] = g.stops[i].color.a;
    }
    glUniform1fv(glGetUniformLocation(prog, "uGradOffsets"), HYPRLITHIC_MAX_GRADIENT_STOPS, offsets);
    glUniform4fv(glGetUniformLocation(prog, "uGradColors"), HYPRLITHIC_MAX_GRADIENT_STOPS, colors);
}

void compute_image_uv(const HyprlithicDrawCmd& cmd, const TextureEntry& te, float out_uv[4]) {
    float u0 = cmd.uv_rect[0];
    float v0 = cmd.uv_rect[1];
    float u1 = cmd.uv_rect[2];
    float v1 = cmd.uv_rect[3];
    if (u0 == 0.0f && v0 == 0.0f && u1 == 0.0f && v1 == 0.0f) {
        u0 = 0.0f; v0 = 0.0f; u1 = 1.0f; v1 = 1.0f;
    }
    if (cmd.image_fit == HYPRLITHIC_IMAGE_FIT_COVER && cmd.rect.w > 0.0f && cmd.rect.h > 0.0f &&
        te.width > 0 && te.height > 0) {
        const float dst_aspect = cmd.rect.w / cmd.rect.h;
        const float src_aspect = static_cast<float>(te.width) / static_cast<float>(te.height);
        if (src_aspect > dst_aspect) {
            const float keep = dst_aspect / src_aspect;
            const float pad = (1.0f - keep) * 0.5f;
            const float span = u1 - u0;
            u0 += span * pad;
            u1 -= span * pad;
        } else if (dst_aspect > src_aspect) {
            const float keep = src_aspect / dst_aspect;
            const float pad = (1.0f - keep) * 0.5f;
            const float span = v1 - v0;
            v0 += span * pad;
            v1 -= span * pad;
        }
    }
    out_uv[0] = u0; out_uv[1] = v0; out_uv[2] = u1; out_uv[3] = v1;
}

HyprlithicRectF compute_contain_rect(const HyprlithicDrawCmd& cmd, const TextureEntry& te) {
    if (cmd.image_fit != HYPRLITHIC_IMAGE_FIT_CONTAIN || te.width == 0 || te.height == 0 ||
        cmd.rect.w <= 0.0f || cmd.rect.h <= 0.0f) {
        return cmd.rect;
    }
    const float sx = cmd.rect.w / static_cast<float>(te.width);
    const float sy = cmd.rect.h / static_cast<float>(te.height);
    const float s = std::min(sx, sy);
    const float nw = static_cast<float>(te.width) * s;
    const float nh = static_cast<float>(te.height) * s;
    return { cmd.rect.x + (cmd.rect.w - nw) * 0.5f, cmd.rect.y + (cmd.rect.h - nh) * 0.5f, nw, nh };
}

} // namespace


SceneRenderer::~SceneRenderer() {
    destroy();
}

void SceneRenderer::destroy() noexcept {
    if (glass_temp_tex_ != 0) {
        glDeleteTextures(1, &glass_temp_tex_);
        glass_temp_tex_ = 0;
    }
    glass_crop_scratch_.clear();
}

SceneRenderer::Mat3 SceneRenderer::Mat3::identity() {
    return Mat3{{ 1.0f, 0.0f, 0.0f,
                  0.0f, 1.0f, 0.0f,
                  0.0f, 0.0f, 1.0f }};
}

SceneRenderer::Mat3 SceneRenderer::Mat3::multiply(const Mat3& a, const Mat3& b) {
    Mat3 r{};
    for (int col = 0; col < 3; ++col) {
        for (int row = 0; row < 3; ++row) {
            r.m[col * 3 + row] =
                a.m[0 * 3 + row] * b.m[col * 3 + 0] +
                a.m[1 * 3 + row] * b.m[col * 3 + 1] +
                a.m[2 * 3 + row] * b.m[col * 3 + 2];
        }
    }
    return r;
}

SceneRenderer::Mat3 SceneRenderer::Mat3::transform(float tx, float ty, float px, float py,
                                                   float sx, float sy, float rot_rad) {
    const float c = std::cos(rot_rad);
    const float s = std::sin(rot_rad);
    const Mat3 t1{{ 1.0f, 0.0f, 0.0f,  0.0f, 1.0f, 0.0f,  tx + px, ty + py, 1.0f }};
    const Mat3 rs{{ c * sx, s * sx, 0.0f,  -s * sy, c * sy, 0.0f,  0.0f, 0.0f, 1.0f }};
    const Mat3 t0{{ 1.0f, 0.0f, 0.0f,  0.0f, 1.0f, 0.0f,  -px, -py, 1.0f }};
    return multiply(multiply(t1, rs), t0);
}

void SceneRenderer::Mat3::apply(float x, float y, float& ox, float& oy) const {
    ox = m[0] * x + m[3] * y + m[6];
    oy = m[1] * x + m[4] * y + m[7];
}

uint64_t SceneRenderer::compute_batch_hash(const HyprlithicSceneBatch& batch) {
    if (batch.scene_hash != 0) {
        return batch.scene_hash;
    }
    uint64_t h = 1469598103934665603ULL;
    h = fnv1a_bytes(h, &batch.width, sizeof(batch.width));
    h = fnv1a_bytes(h, &batch.height, sizeof(batch.height));
    h = fnv1a_bytes(h, &batch.scale, sizeof(batch.scale));
    h = fnv1a_bytes(h, &batch.flags, sizeof(batch.flags));
    h = fnv1a_bytes(h, &batch.clear_color, sizeof(batch.clear_color));
    h = fnv1a_bytes(h, batch.cmds, static_cast<size_t>(batch.cmd_count) * sizeof(HyprlithicDrawCmd));
    h = fnv1a_bytes(h, batch.text_data, static_cast<size_t>(batch.text_len));
    h = fnv1a_bytes(h, batch.text_styles, static_cast<size_t>(batch.text_style_count) * sizeof(HyprlithicTextStyle));
    h = fnv1a_bytes(h, batch.gradients, static_cast<size_t>(batch.gradient_count) * sizeof(HyprlithicGradient));
    h = fnv1a_bytes(h, batch.glass_regions, static_cast<size_t>(batch.glass_region_count) * sizeof(HyprlithicGlassRegion));
    h = fnv1a_bytes(h, batch.glass_mask_rects, static_cast<size_t>(batch.glass_mask_rect_count) * sizeof(HyprlithicRect));
    h = fnv1a_bytes(h, batch.shaders, static_cast<size_t>(batch.shader_count) * sizeof(HyprlithicShaderParams));
    if (batch.input_region_count > 0) {
        h = fnv1a_bytes(h, batch.input_regions, static_cast<size_t>(batch.input_region_count) * sizeof(HyprlithicRect));
    }
    return h;
}

bool SceneRenderer::render_batch(const HyprlithicSceneBatch& batch,
                                 const ShaderLibrary& shaders,
                                 const TextureStore& textures,
                                 TextTextureCache& text_cache,
                                 const BackdropSource& backdrop,
                                 bool has_bg_effect_compositor,
                                 uint32_t phys_w,
                                 uint32_t phys_h,
                                 float scale,
                                 std::string& err) {
    if (shaders.scene_rect_prog() == 0 || shaders.scene_sdf_prog() == 0 ||
        shaders.scene_tex_prog() == 0 || shaders.unit_quad_vao() == 0) {
        err = "scene shaders not initialized";
        return false;
    }

    const float log_w = static_cast<float>(std::max<uint32_t>(1u, batch.width));
    const float log_h = static_cast<float>(std::max<uint32_t>(1u, batch.height));
    const float eff_scale = scale > 0.01f ? scale : 1.0f;

    glViewport(0, 0, static_cast<GLsizei>(phys_w), static_cast<GLsizei>(phys_h));
    glDisable(GL_SCISSOR_TEST);
    glDisable(GL_DEPTH_TEST);
    glEnable(GL_BLEND);
    glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);

    if ((batch.flags & HYPRLITHIC_SCENE_FLAG_SOLID_BG) != 0) {
        glClearColor(batch.clear_color.r * batch.clear_color.a,
                     batch.clear_color.g * batch.clear_color.a,
                     batch.clear_color.b * batch.clear_color.a,
                     batch.clear_color.a);
    } else {
        glClearColor(0.0f, 0.0f, 0.0f, 0.0f);
    }
    glClear(GL_COLOR_BUFFER_BIT);

    std::vector<Mat3> xform_stack;
    xform_stack.push_back(Mat3::identity());
    std::vector<float> opacity_stack;
    opacity_stack.push_back(1.0f);
    std::vector<ScissorBox> clip_stack;

    auto draw_unit_quad = [&]() {
        glBindVertexArray(shaders.unit_quad_vao());
        glDrawArrays(GL_TRIANGLES, 0, 6);
    };

    auto apply_scene_vert = [&](GLuint prog, const HyprlithicRectF& r, float expand) {
        glUniform2f(glGetUniformLocation(prog, "uViewport"), log_w, log_h);
        glUniform4f(glGetUniformLocation(prog, "uRect"), r.x, r.y, r.w, r.h);
        glUniform1f(glGetUniformLocation(prog, "uExpand"), expand);
        glUniformMatrix3fv(glGetUniformLocation(prog, "uTransform"), 1, GL_FALSE, xform_stack.back().m);
    };

    auto draw_rect_mode = [&](int mode, const HyprlithicDrawCmd& cmd, float expand, float group_op) {
        const GLuint prog = shaders.scene_rect_prog();
        glUseProgram(prog);
        apply_scene_vert(prog, cmd.rect, expand);
        glUniform1i(glGetUniformLocation(prog, "uMode"), mode);
        glUniform2f(glGetUniformLocation(prog, "uSize"), std::max(cmd.rect.w, 1.0f), std::max(cmd.rect.h, 1.0f));
        glUniform4fv(glGetUniformLocation(prog, "uRadii"), 1, cmd.radii);
        glUniform1f(glGetUniformLocation(prog, "uSuperellipseN"), cmd.superellipse_n);
        glUniform2fv(glGetUniformLocation(prog, "uFlares"), 1, cmd.flares);
        glUniform2fv(glGetUniformLocation(prog, "uHangs"), 1, cmd.hangs);
        glUniform1f(glGetUniformLocation(prog, "uEdge"), cmd.edge);
        glUniform4f(glGetUniformLocation(prog, "uColor"), cmd.color.r, cmd.color.g, cmd.color.b, cmd.color.a);
        glUniform4f(glGetUniformLocation(prog, "uBorderColor"),
                    cmd.border_color.r, cmd.border_color.g, cmd.border_color.b, cmd.border_color.a);
        glUniform1f(glGetUniformLocation(prog, "uBorderWidth"), cmd.border_width);
        glUniform1f(glGetUniformLocation(prog, "uOpacity"), group_op);
        glUniform1f(glGetUniformLocation(prog, "uBlurRadius"), cmd.blur_radius);
        glUniform1f(glGetUniformLocation(prog, "uSpread"), cmd.spread);
        glUniform1f(glGetUniformLocation(prog, "uArcStart"), cmd.arc_start_rad);
        glUniform1f(glGetUniformLocation(prog, "uArcSweep"), cmd.arc_sweep_rad);
        glUniform1i(glGetUniformLocation(prog, "uRoundCap"),
                    (cmd.flags & HYPRLITHIC_CMD_FLAG_ROUND_CAP) != 0 ? 1 : 0);
        upload_gradient(prog, batch, cmd.gradient_index);
        draw_unit_quad();
    };

    for (uint32_t i = 0; i < batch.cmd_count && batch.cmds != nullptr; ++i) {
        const HyprlithicDrawCmd& cmd = batch.cmds[i];
        const float eff_op = std::clamp(opacity_stack.back() * cmd.opacity, 0.0f, 1.0f);

        switch (cmd.kind) {
            case HYPRLITHIC_CMD_NONE:
                break;

            case HYPRLITHIC_CMD_TRANSFORM_PUSH: {
                const float sx = cmd.scale_x == 0.0f ? 1.0f : cmd.scale_x;
                const float sy = cmd.scale_y == 0.0f ? 1.0f : cmd.scale_y;
                const Mat3 local = Mat3::transform(cmd.tx, cmd.ty, cmd.pivot_x, cmd.pivot_y,
                                                   sx, sy, cmd.rotation_rad);
                xform_stack.push_back(Mat3::multiply(xform_stack.back(), local));
                const float next_op = std::clamp(opacity_stack.back() * cmd.opacity, 0.0f, 1.0f);
                opacity_stack.push_back(next_op);
                break;
            }
            case HYPRLITHIC_CMD_TRANSFORM_POP:
                if (xform_stack.size() > 1) xform_stack.pop_back();
                if (opacity_stack.size() > 1) opacity_stack.pop_back();
                break;

            case HYPRLITHIC_CMD_CLIP_PUSH: {
                float x0 = cmd.rect.x, y0 = cmd.rect.y;
                float x1 = cmd.rect.x + cmd.rect.w, y1 = cmd.rect.y + cmd.rect.h;
                float corners_x[4], corners_y[4];
                xform_stack.back().apply(x0, y0, corners_x[0], corners_y[0]);
                xform_stack.back().apply(x1, y0, corners_x[1], corners_y[1]);
                xform_stack.back().apply(x1, y1, corners_x[2], corners_y[2]);
                xform_stack.back().apply(x0, y1, corners_x[3], corners_y[3]);
                const float min_x = std::min({ corners_x[0], corners_x[1], corners_x[2], corners_x[3] });
                const float max_x = std::max({ corners_x[0], corners_x[1], corners_x[2], corners_x[3] });
                const float min_y = std::min({ corners_y[0], corners_y[1], corners_y[2], corners_y[3] });
                const float max_y = std::max({ corners_y[0], corners_y[1], corners_y[2], corners_y[3] });
                const int32_t sx0 = std::clamp(static_cast<int32_t>(std::floor(min_x * eff_scale)), 0, static_cast<int32_t>(phys_w));
                const int32_t sx1 = std::clamp(static_cast<int32_t>(std::ceil(max_x * eff_scale)), 0, static_cast<int32_t>(phys_w));
                const int32_t sy_top = std::clamp(static_cast<int32_t>(std::floor(min_y * eff_scale)), 0, static_cast<int32_t>(phys_h));
                const int32_t sy_bot = std::clamp(static_cast<int32_t>(std::ceil(max_y * eff_scale)), 0, static_cast<int32_t>(phys_h));
                ScissorBox box{ sx0, static_cast<int32_t>(phys_h) - sy_bot, std::max(0, sx1 - sx0), std::max(0, sy_bot - sy_top) };
                if (!clip_stack.empty()) {
                    const ScissorBox& p = clip_stack.back();
                    const int32_t ix0 = std::max(box.x, p.x);
                    const int32_t iy0 = std::max(box.y, p.y);
                    const int32_t ix1 = std::min(box.x + box.w, p.x + p.w);
                    const int32_t iy1 = std::min(box.y + box.h, p.y + p.h);
                    box = { ix0, iy0, std::max(0, ix1 - ix0), std::max(0, iy1 - iy0) };
                }
                clip_stack.push_back(box);
                glEnable(GL_SCISSOR_TEST);
                glScissor(box.x, box.y, box.w, box.h);
                break;
            }
            case HYPRLITHIC_CMD_CLIP_POP:
                if (!clip_stack.empty()) clip_stack.pop_back();
                if (clip_stack.empty()) {
                    glDisable(GL_SCISSOR_TEST);
                } else {
                    const ScissorBox& p = clip_stack.back();
                    glScissor(p.x, p.y, p.w, p.h);
                }
                break;

            case HYPRLITHIC_CMD_RECT:
                if (eff_op > 0.001f) draw_rect_mode(0, cmd, 1.5f, eff_op);
                break;

            case HYPRLITHIC_CMD_TAB_FILLET_RECT:
                if (eff_op > 0.001f) draw_rect_mode(1, cmd, 1.5f, eff_op);
                break;

            case HYPRLITHIC_CMD_SHADOW:
                if (eff_op > 0.001f) {
                    const float expand = std::max(4.0f, cmd.blur_radius * 1.4f + std::max(0.0f, cmd.spread));
                    draw_rect_mode(2, cmd, expand, eff_op);
                }
                break;

            case HYPRLITHIC_CMD_PROGRESS_ARC:
                if (eff_op > 0.001f) draw_rect_mode(3, cmd, 1.5f, eff_op);
                break;

            case HYPRLITHIC_CMD_M3_SHAPE: {
                if (eff_op <= 0.001f) break;
                const GLuint prog = shaders.scene_sdf_prog();
                glUseProgram(prog);
                apply_scene_vert(prog, cmd.rect, 1.5f);
                glUniform2f(glGetUniformLocation(prog, "uSize"), std::max(cmd.rect.w, 1.0f), std::max(cmd.rect.h, 1.0f));
                glUniform1i(glGetUniformLocation(prog, "uShape"), cmd.shape);
                glUniform1i(glGetUniformLocation(prog, "uMorphTarget"), cmd.morph_target_shape);
                glUniform1f(glGetUniformLocation(prog, "uMorphProgress"), cmd.morph_progress);
                glUniform1f(glGetUniformLocation(prog, "uCustomSides"), cmd.custom_sides);
                glUniform1f(glGetUniformLocation(prog, "uRotationRad"), cmd.rotation_rad);
                glUniform4f(glGetUniformLocation(prog, "uColor"), cmd.color.r, cmd.color.g, cmd.color.b, cmd.color.a);
                glUniform4f(glGetUniformLocation(prog, "uBorderColor"),
                            cmd.border_color.r, cmd.border_color.g, cmd.border_color.b, cmd.border_color.a);
                glUniform1f(glGetUniformLocation(prog, "uBorderWidth"), cmd.border_width);
                glUniform1f(glGetUniformLocation(prog, "uOpacity"), eff_op);
                glUniform1i(glGetUniformLocation(prog, "uHasTexture"), 0);
                upload_gradient(prog, batch, cmd.gradient_index);
                draw_unit_quad();
                break;
            }

            case HYPRLITHIC_CMD_IMAGE: {
                if (eff_op <= 0.001f) break;
                const TextureEntry* te = textures.lookup(cmd.texture_handle);
                if (te == nullptr || te->gl_tex == 0) break;
                float uv[4];
                compute_image_uv(cmd, *te, uv);
                const HyprlithicRectF dst = compute_contain_rect(cmd, *te);

                if ((cmd.flags & HYPRLITHIC_CMD_FLAG_MASK_M3_SHAPE) != 0) {
                    const GLuint prog = shaders.scene_sdf_prog();
                    glUseProgram(prog);
                    apply_scene_vert(prog, dst, 1.5f);
                    glUniform2f(glGetUniformLocation(prog, "uSize"), std::max(dst.w, 1.0f), std::max(dst.h, 1.0f));
                    glUniform1i(glGetUniformLocation(prog, "uShape"), cmd.shape);
                    glUniform1i(glGetUniformLocation(prog, "uMorphTarget"), cmd.morph_target_shape);
                    glUniform1f(glGetUniformLocation(prog, "uMorphProgress"), cmd.morph_progress);
                    glUniform1f(glGetUniformLocation(prog, "uCustomSides"), cmd.custom_sides);
                    glUniform1f(glGetUniformLocation(prog, "uRotationRad"), cmd.rotation_rad);
                    glUniform4f(glGetUniformLocation(prog, "uColor"), cmd.color.r, cmd.color.g, cmd.color.b, cmd.color.a);
                    glUniform4f(glGetUniformLocation(prog, "uBorderColor"),
                                cmd.border_color.r, cmd.border_color.g, cmd.border_color.b, cmd.border_color.a);
                    glUniform1f(glGetUniformLocation(prog, "uBorderWidth"), cmd.border_width);
                    glUniform1f(glGetUniformLocation(prog, "uOpacity"), eff_op);
                    glUniform1i(glGetUniformLocation(prog, "uHasTexture"), 1);
                    glUniform4fv(glGetUniformLocation(prog, "uUvRect"), 1, uv);
                    glUniform1i(glGetUniformLocation(prog, "uImageFit"), cmd.image_fit);
                    glActiveTexture(GL_TEXTURE0);
                    glBindTexture(GL_TEXTURE_2D, te->gl_tex);
                    glUniform1i(glGetUniformLocation(prog, "uTex"), 0);
                    draw_unit_quad();
                } else {
                    const GLuint prog = shaders.scene_tex_prog();
                    glUseProgram(prog);
                    apply_scene_vert(prog, dst, 1.5f);
                    glUniform2f(glGetUniformLocation(prog, "uSize"), std::max(dst.w, 1.0f), std::max(dst.h, 1.0f));
                    glUniform4fv(glGetUniformLocation(prog, "uRadii"), 1, cmd.radii);
                    glUniform4fv(glGetUniformLocation(prog, "uUvRect"), 1, uv);
                    glUniform4f(glGetUniformLocation(prog, "uTint"), cmd.color.r, cmd.color.g, cmd.color.b, cmd.color.a);
                    glUniform1f(glGetUniformLocation(prog, "uOpacity"), eff_op);
                    glUniform1i(glGetUniformLocation(prog, "uPremultiplied"), te->premultiplied ? 1 : 0);
                    glActiveTexture(GL_TEXTURE0);
                    glBindTexture(GL_TEXTURE_2D, te->gl_tex);
                    glUniform1i(glGetUniformLocation(prog, "uTex"), 0);
                    draw_unit_quad();
                }
                break;
            }

            case HYPRLITHIC_CMD_TEXT: {
                if (eff_op <= 0.001f || batch.text_data == nullptr || batch.text_styles == nullptr) break;
                if (cmd.style_index >= batch.text_style_count || cmd.text_len == 0) break;
                if (cmd.text_offset > batch.text_len || cmd.text_len > batch.text_len - cmd.text_offset) break;

                const HyprlithicTextStyle& st = batch.text_styles[cmd.style_index];
                const char* str = batch.text_data + cmd.text_offset;
                const CachedTextGlyph* glyph = text_cache.get_or_rasterize(
                    str, cmd.text_len, st, cmd.rect.w, cmd.rect.h, eff_scale);
                if (glyph == nullptr || glyph->tex == 0) break;

                // Pango aligns LEFT/CENTER/RIGHT directly within [0, cmd.rect.w] whenever cmd.rect.w > 0,
                // so never re-offset draw_x here (avoids double-centering/double-right-shifting).
                const float draw_x = cmd.rect.x - glyph->origin_x;
                float draw_y = cmd.rect.y - glyph->origin_y;
                if (cmd.rect.h > 0.0f) {
                    if (st.valign == HYPRLITHIC_TEXT_VALIGN_CENTER) {
                        draw_y = cmd.rect.y + (cmd.rect.h - glyph->logical_h) * 0.5f;
                    } else if (st.valign == HYPRLITHIC_TEXT_VALIGN_BOTTOM) {
                        draw_y = cmd.rect.y + (cmd.rect.h - glyph->logical_h) + 2.0f;
                    }
                }

                const GLuint prog = shaders.scene_tex_prog();
                glUseProgram(prog);
                const HyprlithicRectF dst{ draw_x, draw_y, glyph->logical_w, glyph->logical_h };
                apply_scene_vert(prog, dst, 0.0f);
                glUniform2f(glGetUniformLocation(prog, "uSize"), dst.w, dst.h);
                const float zero4[4]{};
                const float unit_uv[4]{ 0.0f, 0.0f, 1.0f, 1.0f };
                glUniform4fv(glGetUniformLocation(prog, "uRadii"), 1, zero4);
                glUniform4fv(glGetUniformLocation(prog, "uUvRect"), 1, unit_uv);
                glUniform4f(glGetUniformLocation(prog, "uTint"), 1.0f, 1.0f, 1.0f, 1.0f);
                glUniform1f(glGetUniformLocation(prog, "uOpacity"), eff_op);
                glUniform1i(glGetUniformLocation(prog, "uPremultiplied"), 1);
                glActiveTexture(GL_TEXTURE0);
                glBindTexture(GL_TEXTURE_2D, glyph->tex);
                glUniform1i(glGetUniformLocation(prog, "uTex"), 0);
                draw_unit_quad();
                break;
            }

            case HYPRLITHIC_CMD_GLASS_REGION: {
                if (eff_op <= 0.001f || batch.glass_regions == nullptr ||
                    cmd.ref_index >= batch.glass_region_count) {
                    break;
                }
                const HyprlithicGlassRegion& gr = batch.glass_regions[cmd.ref_index];
                const int32_t tier = gr.tier_hint == HYPRLITHIC_GLASS_TIER_AUTO
                    ? (has_bg_effect_compositor ? HYPRLITHIC_GLASS_TIER_EXT_BG_EFFECT
                       : (backdrop.valid ? HYPRLITHIC_GLASS_TIER_SCREENCOPY
                                         : HYPRLITHIC_GLASS_TIER_SOLID))
                    : gr.tier_hint;

                if (tier == HYPRLITHIC_GLASS_TIER_SCREENCOPY && backdrop.valid && backdrop.rgba != nullptr) {
                    const int bx = std::clamp(static_cast<int>(std::floor(gr.bounds.x * eff_scale)), 0, static_cast<int>(backdrop.width));
                    const int by = std::clamp(static_cast<int>(std::floor(gr.bounds.y * eff_scale)), 0, static_cast<int>(backdrop.height));
                    const int bw = std::clamp(static_cast<int>(std::ceil(gr.bounds.w * eff_scale)), 1, static_cast<int>(backdrop.width) - bx);
                    const int bh = std::clamp(static_cast<int>(std::ceil(gr.bounds.h * eff_scale)), 1, static_cast<int>(backdrop.height) - by);
                    if (bw > 0 && bh > 0) {
                        glass_crop_scratch_.resize(static_cast<size_t>(bw) * static_cast<size_t>(bh) * 4u);
                        for (int y = 0; y < bh; ++y) {
                            const uint8_t* sr = backdrop.rgba +
                                (static_cast<size_t>(by + y) * backdrop.width + static_cast<size_t>(bx)) * 4u;
                            std::memcpy(glass_crop_scratch_.data() + static_cast<size_t>(y) * static_cast<size_t>(bw) * 4u,
                                        sr, static_cast<size_t>(bw) * 4u);
                        }
                        if (glass_temp_tex_ == 0) {
                            glGenTextures(1, &glass_temp_tex_);
                        }
                        glBindTexture(GL_TEXTURE_2D, glass_temp_tex_);
                        glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
                        glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8, bw, bh, 0, GL_RGBA, GL_UNSIGNED_BYTE, glass_crop_scratch_.data());
                        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR_MIPMAP_LINEAR);
                        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
                        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
                        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
                        glGenerateMipmap(GL_TEXTURE_2D);

                        const int gl_x = static_cast<int>(std::floor(gr.bounds.x * eff_scale));
                        const int gl_y = static_cast<int>(phys_h) - static_cast<int>(std::ceil((gr.bounds.y + gr.bounds.h) * eff_scale));
                        const int gl_w = std::max(1, static_cast<int>(std::ceil(gr.bounds.w * eff_scale)));
                        const int gl_h = std::max(1, static_cast<int>(std::ceil(gr.bounds.h * eff_scale)));
                        glViewport(gl_x, gl_y, gl_w, gl_h);
                        HyprlithicGlassParams scaled_p = gr.params;
                        scaled_p.opacity *= eff_op;
                        scaled_p.width = static_cast<float>(gl_w);
                        scaled_p.height = static_cast<float>(gl_h);
                        for (int k = 0; k < 4; ++k) scaled_p.radii[k] *= eff_scale;
                        for (int k = 0; k < 2; ++k) {
                            scaled_p.flares[k] *= eff_scale;
                            scaled_p.hangs[k] *= eff_scale;
                        }
                        scaled_p.rim_width *= eff_scale;
                        scaled_p.pull *= eff_scale;
                        scaled_p.haze *= eff_scale;
                        const GLuint prog = shaders.program_for_id(
                            gr.use_frosted_edge != 0 ? HYPRLITHIC_SHADER_FROSTED_EDGE
                                                     : HYPRLITHIC_SHADER_LIQUID_LENS);
                        if (prog != 0) {
                            ShaderLibrary::upload_glass_uniforms(prog, scaled_p, glass_temp_tex_);
                            glBindVertexArray(shaders.fullscreen_vao());
                            glDrawArrays(GL_TRIANGLES, 0, 6);
                        }
                        glViewport(0, 0, static_cast<GLsizei>(phys_w), static_cast<GLsizei>(phys_h));
                    }
                } else {
                    // Tier 1 (compositor ext-background-effect-v1 handles refraction/blur) or Tier 3 (solid wash).
                    HyprlithicDrawCmd wash_cmd{};
                    wash_cmd.rect = gr.bounds;
                    std::memcpy(wash_cmd.radii, gr.params.radii, sizeof(wash_cmd.radii));
                    std::memcpy(wash_cmd.flares, gr.params.flares, sizeof(wash_cmd.flares));
                    std::memcpy(wash_cmd.hangs, gr.params.hangs, sizeof(wash_cmd.hangs));
                    wash_cmd.edge = gr.params.edge;
                    const float fallback_a = (tier == HYPRLITHIC_GLASS_TIER_SOLID)
                        ? std::max(gr.params.wash[3], 0.78f)
                        : gr.params.wash[3];
                    wash_cmd.color = { gr.params.wash[0], gr.params.wash[1], gr.params.wash[2], fallback_a };
                    wash_cmd.opacity = gr.params.opacity * eff_op;
                    const bool has_fillets = gr.params.flares[0] > 0.0f || gr.params.flares[1] > 0.0f ||
                                             gr.params.hangs[0] > 0.0f || gr.params.hangs[1] > 0.0f;
                    draw_rect_mode(has_fillets ? 1 : 0, wash_cmd, 1.5f, wash_cmd.opacity);
                }
                break;
            }

            case HYPRLITHIC_CMD_SHADER_QUAD: {
                if (eff_op <= 0.001f || batch.shaders == nullptr || cmd.ref_index >= batch.shader_count) {
                    break;
                }
                const HyprlithicShaderParams& sp = batch.shaders[cmd.ref_index];
                const GLuint prog = shaders.program_for_id(sp.shader_id);
                if (prog == 0) break;
                const TextureEntry* t0 = textures.lookup(sp.tex0);
                const TextureEntry* t1 = textures.lookup(sp.tex1);
                const int gl_x = static_cast<int>(std::floor(cmd.rect.x * eff_scale));
                const int gl_y = static_cast<int>(phys_h) - static_cast<int>(std::ceil((cmd.rect.y + cmd.rect.h) * eff_scale));
                const int gl_w = std::max(1, static_cast<int>(std::ceil(cmd.rect.w * eff_scale)));
                const int gl_h = std::max(1, static_cast<int>(std::ceil(cmd.rect.h * eff_scale)));
                glViewport(gl_x, gl_y, gl_w, gl_h);
                HyprlithicShaderParams scaled_sp = sp;
                scaled_sp.opacity *= eff_op;
                shaders.upload_shader_uniforms(prog, scaled_sp,
                                               static_cast<float>(gl_w), static_cast<float>(gl_h),
                                               t0 != nullptr ? t0->gl_tex : 0u,
                                               t1 != nullptr ? t1->gl_tex : 0u);
                glBindVertexArray(shaders.fullscreen_vao());
                glDrawArrays(GL_TRIANGLES, 0, 6);
                glViewport(0, 0, static_cast<GLsizei>(phys_w), static_cast<GLsizei>(phys_h));
                break;
            }

            default:
                break;
        }
    }

    glDisable(GL_SCISSOR_TEST);
    glBindVertexArray(0);
    return true;
}

} // namespace hyprlithic::render
