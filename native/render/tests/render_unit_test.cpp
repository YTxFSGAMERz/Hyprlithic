#include "hyprlithic_render.h"

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <vector>

namespace {

int fail(const char* msg) {
    std::fprintf(stderr, "FAIL: %s\n", msg);
    return 1;
}

void maybe_register_font(const char* path) {
    if (std::filesystem::is_regular_file(path)) {
        hyprlithic_register_font_file(path);
    }
}

} // namespace

int main(int argc, char** argv) {
    const char* shader_dir = (argc > 1) ? argv[1] : "shaders";

    // Register real Hyprlithic fonts if present on host (tests variable axes & Material Symbols).
    const char* home = std::getenv("HOME");
    if (home != nullptr) {
        std::string h(home);
        maybe_register_font((h + "/.local/share/fonts/illogical-impulse/GoogleSansFlex.ttf").c_str());
        maybe_register_font((h + "/.local/share/fonts/illogical-impulse/SpaceGrotesk.ttf").c_str());
        maybe_register_font((h + "/.local/share/fonts/illogical-impulse/ReadexPro.ttf").c_str());
        maybe_register_font((h + "/.config/quickshell/hyprlithic/assets/fonts/MaterialSymbolsLite.ttf").c_str());
    }

    // 1. Legacy Pango text measurement test
    int tw = 0, th = 0;
    if (!hyprlithic_renderer_measure_text("Hyprlithic 100%", "Sans Bold 14", &tw, &th) || tw <= 0 || th <= 0) {
        return fail("legacy pango text measure failed");
    }
    std::printf("PASS: legacy Pango text measure 'Hyprlithic 100%%' -> %dx%d px\n", tw, th);

    // 2. Styled Pango/Cairo/HarfBuzz variable font axes + bidi + emoji + rasterize test
    {
        HyprlithicTextStyle light{};
        std::strncpy(light.family, "Google Sans Flex,Sans", sizeof(light.family) - 1);
        light.pixel_size = 24.0f;
        light.weight = 300;
        light.color = { 1.0f, 1.0f, 1.0f, 1.0f };
        light.axis_count = 2;
        std::memcpy(light.axes[0].tag, "wght", 4);
        light.axes[0].value = 300.0f;
        std::memcpy(light.axes[1].tag, "wdth", 4);
        light.axes[1].value = 85.0f;
        light.flags = HYPRLITHIC_TEXT_FLAG_NO_HINTING | HYPRLITHIC_TEXT_FLAG_TABULAR_NUMS;

        HyprlithicTextStyle heavy = light;
        heavy.weight = 800;
        heavy.axes[0].value = 800.0f;
        heavy.axes[1].value = 120.0f;

        const char* sample = "Hyprlithic 12:34";
        HyprlithicTextMetrics m_light{}, m_heavy{};
        if (!hyprlithic_text_measure(sample, std::strlen(sample), &light, -1.0f, -1.0f, &m_light) ||
            !hyprlithic_text_measure(sample, std::strlen(sample), &heavy, -1.0f, -1.0f, &m_heavy)) {
            return fail("styled text measure failed");
        }
        if (m_light.width <= 0.0f || m_light.height <= 0.0f || m_heavy.width <= 0.0f) {
            return fail("styled text metrics non-positive");
        }
        std::printf("PASS: variable axes measure light=%.1fx%.1f heavy=%.1fx%.1f (lines=%u)\n",
                    m_light.width, m_light.height, m_heavy.width, m_heavy.height, m_light.line_count);

        // Material Symbols Lite FILL/opsz axes
        HyprlithicTextStyle icon{};
        std::strncpy(icon.family, "Material Symbols Lite,Sans", sizeof(icon.family) - 1);
        icon.pixel_size = 20.0f;
        icon.color = { 1.0f, 1.0f, 1.0f, 1.0f };
        icon.axis_count = 2;
        std::memcpy(icon.axes[0].tag, "FILL", 4);
        icon.axes[0].value = 1.0f;
        std::memcpy(icon.axes[1].tag, "opsz", 4);
        icon.axes[1].value = 20.0f;
        icon.flags = HYPRLITHIC_TEXT_FLAG_NO_HINTING;
        HyprlithicTextMetrics m_icon{};
        const char* icon_txt = "memory";
        if (!hyprlithic_text_measure(icon_txt, std::strlen(icon_txt), &icon, -1.0f, -1.0f, &m_icon) ||
            m_icon.width <= 0.0f) {
            return fail("Material Symbols Lite measure failed");
        }
        std::printf("PASS: Material Symbols Lite measure -> %.1fx%.1f\n", m_icon.width, m_icon.height);

        // Bidi + emoji text rasterization
        HyprlithicTextStyle bidi = light;
        bidi.axis_count = 0;
        bidi.bidi_dir = HYPRLITHIC_BIDI_AUTO;
        bidi.flags = HYPRLITHIC_TEXT_FLAG_COLOR_EMOJI;
        const char* bidi_str = "Hello مرحبا";
        uint32_t rw = 0, rh = 0;
        HyprlithicTextMetrics bm{};
        if (!hyprlithic_text_rasterize_rgba(bidi_str, std::strlen(bidi_str), &bidi, -1.0f, -1.0f, 1.5f,
                                            nullptr, 0, &rw, &rh, &bm) || rw == 0 || rh == 0) {
            return fail("bidi text size query failed");
        }
        std::vector<uint8_t> buf(static_cast<size_t>(rw) * static_cast<size_t>(rh) * 4u, 0);
        if (!hyprlithic_text_rasterize_rgba(bidi_str, std::strlen(bidi_str), &bidi, -1.0f, -1.0f, 1.5f,
                                            buf.data(), buf.size(), &rw, &rh, &bm)) {
            return fail("bidi text rasterize failed");
        }
        bool any_alpha = false;
        for (size_t i = 3; i < buf.size(); i += 4) {
            if (buf[i] > 0) { any_alpha = true; break; }
        }
        if (!any_alpha) {
            return fail("bidi text rasterization produced empty image");
        }
        std::printf("PASS: Pango bidi rasterize -> %ux%u px (scale 1.5)\n", rw, rh);
    }

    // 3. M3 Expressive SDF math + tab fillet SDF check (all 35 shapes)
    for (int32_t s = 0; s < HYPRLITHIC_M3_SHAPE_COUNT; ++s) {
        const float center_d = hyprlithic_m3_shape_sdf(s, 0.0f, 0.0f, 0.0f);
        const float far_d = hyprlithic_m3_shape_sdf(s, 1.2f, 1.2f, 0.0f);
        const float min_r = hyprlithic_m3_shape_min_boundary_radius(s);
        if (!(center_d < 0.0f) || !(far_d > 0.0f) || !(min_r > 0.1f && min_r <= 0.51f)) {
            std::fprintf(stderr, "FAIL: M3 shape %d center=%f far=%f min_r=%f\n", s, center_d, far_d, min_r);
            return 1;
        }
    }
    const float custom_cookie_d = hyprlithic_m3_shape_sdf(HYPRLITHIC_M3_COOKIE_12_SIDED, 0.0f, 0.0f, 18.0f);
    if (!(custom_cookie_d < 0.0f)) {
        return fail("custom 18-sided cookie center not inside");
    }
    const float tab_radii[4] = { 0.0f, 0.0f, 23.0f, 23.0f };
    const float tab_flares[2] = { 23.0f, 23.0f };
    const float zero2[2] = { 0.0f, 0.0f };
    const float tab_in = hyprlithic_tab_fillet_sdf(0.0f, -10.0f, 240.0f, 44.0f, tab_radii, tab_flares, zero2, 0.0f);
    const float tab_out = hyprlithic_tab_fillet_sdf(-118.0f, 18.0f, 240.0f, 44.0f, tab_radii, tab_flares, zero2, 0.0f);
    if (!(tab_in < 0.0f) || !(tab_out > 0.0f)) {
        std::fprintf(stderr, "FAIL: tab fillet sdf in=%f out=%f\n", tab_in, tab_out);
        return 1;
    }
    std::printf("PASS: M3 Expressive SDF (35 shapes + custom cookie + Split Hug tab fillets)\n");

    // 4. Headless EGL (AMD iGPU pinned via Mesa) + compile ALL 25 shaders (3 glass + 14 transitions + 4 vis + 4 scene)
    HyprlithicRenderer* renderer = hyprlithic_renderer_create_headless(shader_dir);
    if (renderer == nullptr) {
        return fail("renderer allocation returned null");
    }

    HyprlithicGpuInfo gpu{};
    hyprlithic_renderer_get_gpu_info(renderer, &gpu);
    std::printf("INFO: GL_VERSION=%s | VENDOR=%s | RENDERER=%s | NODE=%s | amd=%d nvidia=%d\n",
                gpu.gl_version, gpu.vendor, gpu.renderer, gpu.render_node,
                gpu.is_amd_igpu, gpu.is_nvidia);
    if (gpu.is_nvidia != 0) {
        hyprlithic_renderer_destroy(renderer);
        return fail("EGL selected NVIDIA dGPU instead of AMD/Mesa iGPU!");
    }

    if (!hyprlithic_renderer_shaders_ready(renderer)) {
        std::fprintf(stderr, "FAIL: glass shaders not ready: %s\n", hyprlithic_renderer_last_error(renderer));
        hyprlithic_renderer_destroy(renderer);
        return 1;
    }
    if (!hyprlithic_renderer_all_shaders_ready(renderer)) {
        std::fprintf(stderr, "FAIL: not all shaders compiled: %s\n", hyprlithic_renderer_last_error(renderer));
        hyprlithic_renderer_destroy(renderer);
        return 1;
    }
    std::printf("PASS: ALL shaders compiled & linked cleanly (3 glass + 14 transitions + 4 visualizers + 3 scene + blit)\n");

    // 5. Offscreen glass + ALL 14 transitions + ALL 4 visualizers + areaDownsample draw sanity
    HyprlithicGlassParams gp{};
    gp.radii[0] = gp.radii[1] = gp.radii[2] = gp.radii[3] = 16.0f;
    gp.wash[0] = 0.08f; gp.wash[1] = 0.14f; gp.wash[2] = 0.18f; gp.wash[3] = 0.45f;
    gp.opacity = 1.0f; gp.width = 240.0f; gp.height = 120.0f;
    gp.rim_width = 18.0f; gp.pull = 32.0f; gp.split = 0.08f; gp.haze = 2.0f;
    gp.vividness = 1.35f; gp.sheen = 0.78f; gp.edge = 0.0f;

    if (!hyprlithic_renderer_draw_glass_offscreen(renderer, &gp, 0) ||
        !hyprlithic_renderer_draw_glass_offscreen(renderer, &gp, 1)) {
        std::fprintf(stderr, "FAIL: glass offscreen draw: %s\n", hyprlithic_renderer_last_error(renderer));
        hyprlithic_renderer_destroy(renderer);
        return 1;
    }

    const uint8_t px_a[16] = { 255, 60, 60, 255,  60, 255, 60, 255,  60, 60, 255, 255,  220, 220, 60, 255 };
    const uint8_t px_b[16] = { 40, 180, 255, 255, 255, 140, 40, 255, 180, 40, 255, 255, 40, 255, 180, 255 };
    const uint32_t t0 = hyprlithic_renderer_texture_create_rgba(renderer, px_a, 2, 2, 8, 1);
    const uint32_t t1 = hyprlithic_renderer_texture_create_rgba(renderer, px_b, 2, 2, 8, 1);
    if (t0 == 0 || t1 == 0) {
        hyprlithic_renderer_destroy(renderer);
        return fail("texture upload failed");
    }

    static constexpr int32_t kAllNonGlass[] = {
        HYPRLITHIC_SHADER_AREA_DOWNSAMPLE,
        HYPRLITHIC_SHADER_TRANS_CIRCLE,
        HYPRLITHIC_SHADER_TRANS_CIRCLE_PIT,
        HYPRLITHIC_SHADER_TRANS_CIRCLE_SELECT,
        HYPRLITHIC_SHADER_TRANS_CRT,
        HYPRLITHIC_SHADER_TRANS_DISSOLVE,
        HYPRLITHIC_SHADER_TRANS_DOOM,
        HYPRLITHIC_SHADER_TRANS_GLITCH,
        HYPRLITHIC_SHADER_TRANS_MAGIC,
        HYPRLITHIC_SHADER_TRANS_PEEL,
        HYPRLITHIC_SHADER_TRANS_PIXELATE,
        HYPRLITHIC_SHADER_TRANS_RIPPLE,
        HYPRLITHIC_SHADER_TRANS_SHATTER,
        HYPRLITHIC_SHADER_TRANS_STRIPES,
        HYPRLITHIC_SHADER_TRANS_CROSSFADE,
        HYPRLITHIC_SHADER_VIS_AURORA,
        HYPRLITHIC_SHADER_VIS_DOTS,
        HYPRLITHIC_SHADER_VIS_MIRROR,
        HYPRLITHIC_SHADER_VIS_RING,
    };
    for (int32_t sid : kAllNonGlass) {
        HyprlithicShaderParams sp{};
        sp.shader_id = sid;
        sp.tex0 = t0;
        sp.tex1 = t1;
        sp.opacity = 1.0f;
        sp.progress = 0.45f;
        sp.time = 1.25f;
        sp.bass = 0.4f;
        sp.fade = 1.0f;
        sp.band_count = 32.0f;
        sp.has_cover = 1.0f;
        sp.aspect[0] = 16.0f / 9.0f;
        sp.aspect[1] = 1.0f;
        sp.origin[0] = 0.5f;
        sp.origin[1] = 0.5f;
        sp.texel_step[0] = 1.0f / 64.0f;
        sp.texel_step[1] = 1.0f / 64.0f;
        sp.footprint[0] = 2.0f;
        sp.footprint[1] = 2.0f;
        sp.color1[0] = 0.4f; sp.color1[1] = 0.8f; sp.color1[2] = 1.0f; sp.color1[3] = 1.0f;
        sp.color2[0] = 0.9f; sp.color2[1] = 0.4f; sp.color2[2] = 0.8f; sp.color2[3] = 1.0f;
        sp.color3[0] = 1.0f; sp.color3[1] = 0.9f; sp.color3[2] = 0.4f; sp.color3[3] = 1.0f;
        for (int b = 0; b < 32; ++b) {
            sp.bands[b] = 0.35f + 0.3f * std::sin(static_cast<float>(b) * 0.4f);
            sp.peaks[b] = 0.7f;
        }
        if (!hyprlithic_renderer_draw_shader_offscreen(renderer, &sp, 64, 64)) {
            std::fprintf(stderr, "FAIL: offscreen draw shader_id=%d: %s\n",
                         sid, hyprlithic_renderer_last_error(renderer));
            hyprlithic_renderer_destroy(renderer);
            return 1;
        }
    }
    std::printf("PASS: executed offscreen draw for all 19 non-glass shaders + liquidLens + frostedEdge\n");

    // 6. SVG texture load helper sanity
    static constexpr const char kSvg[] =
        "<svg xmlns='http://www.w3.org/2000/svg' width='32' height='32'>"
        "<circle cx='16' cy='16' r='14' fill='#55aaee'/></svg>";
    uint32_t sw = 0, sh = 0;
    const uint32_t svg_tex = hyprlithic_renderer_texture_load_svg_data(
        renderer, reinterpret_cast<const uint8_t*>(kSvg), sizeof(kSvg) - 1, 32, 32, &sw, &sh);
    if (svg_tex == 0 || sw != 32 || sh != 32) {
        hyprlithic_renderer_destroy(renderer);
        return fail("SVG texture helper failed");
    }
    std::printf("PASS: librsvg texture load -> %ux%u\n", sw, sh);

    // 7. Retained-mode hybrid GLES3 + Pango scene batch sanity + hash stability
    HyprlithicGradient grad{};
    grad.kind = HYPRLITHIC_GRADIENT_LINEAR;
    grad.start_x = 0.0f; grad.start_y = 0.0f;
    grad.end_x = 1.0f; grad.end_y = 1.0f;
    grad.stop_count = 2;
    grad.stops[0] = { 0.0f, { 0.25f, 0.55f, 0.95f, 1.0f } };
    grad.stops[1] = { 1.0f, { 0.75f, 0.35f, 0.85f, 1.0f } };

    HyprlithicGlassRegion gr{};
    gr.bounds = { 16.0f, 8.0f, 220.0f, 44.0f };
    gr.params = gp;
    gr.params.width = 220.0f;
    gr.params.height = 44.0f;
    gr.params.flares[0] = 23.0f;
    gr.params.flares[1] = 23.0f;
    gr.params.radii[0] = 0.0f; gr.params.radii[1] = 0.0f;
    gr.params.radii[2] = 23.0f; gr.params.radii[3] = 23.0f;
    gr.tier_hint = HYPRLITHIC_GLASS_TIER_SCREENCOPY;

    const char* label = "Hyprlithic Bar";
    HyprlithicTextStyle ts{};
    std::strncpy(ts.family, "Google Sans Flex,Sans", sizeof(ts.family) - 1);
    ts.pixel_size = 15.0f;
    ts.weight = 550;
    ts.align = HYPRLITHIC_TEXT_ALIGN_CENTER;
    ts.valign = HYPRLITHIC_TEXT_VALIGN_CENTER;
    ts.color = { 1.0f, 1.0f, 1.0f, 1.0f };

    HyprlithicDrawCmd cmds[9]{};
    cmds[0].kind = HYPRLITHIC_CMD_GLASS_REGION;
    cmds[0].opacity = 1.0f;
    cmds[0].ref_index = 0;

    cmds[1].kind = HYPRLITHIC_CMD_SHADOW;
    cmds[1].rect = { 40.0f, 70.0f, 120.0f, 44.0f };
    cmds[1].radii[0] = cmds[1].radii[1] = cmds[1].radii[2] = cmds[1].radii[3] = 16.0f;
    cmds[1].color = { 0.0f, 0.0f, 0.0f, 0.35f };
    cmds[1].blur_radius = 9.0f;
    cmds[1].spread = 1.0f;
    cmds[1].opacity = 1.0f;

    cmds[2].kind = HYPRLITHIC_CMD_RECT;
    cmds[2].rect = { 40.0f, 70.0f, 120.0f, 44.0f };
    cmds[2].radii[0] = cmds[2].radii[1] = cmds[2].radii[2] = cmds[2].radii[3] = 16.0f;
    cmds[2].superellipse_n = 4.0f;
    cmds[2].border_color = { 1.0f, 1.0f, 1.0f, 0.3f };
    cmds[2].border_width = 1.0f;
    cmds[2].opacity = 1.0f;
    cmds[2].gradient_index = 1;

    cmds[3].kind = HYPRLITHIC_CMD_CLIP_PUSH;
    cmds[3].rect = { 0.0f, 0.0f, 320.0f, 160.0f };
    cmds[3].opacity = 1.0f;

    cmds[4].kind = HYPRLITHIC_CMD_TRANSFORM_PUSH;
    cmds[4].tx = 4.0f; cmds[4].ty = 2.0f;
    cmds[4].scale_x = 1.0f; cmds[4].scale_y = 1.0f;
    cmds[4].opacity = 0.95f;

    cmds[5].kind = HYPRLITHIC_CMD_M3_SHAPE;
    cmds[5].rect = { 180.0f, 64.0f, 52.0f, 52.0f };
    cmds[5].shape = HYPRLITHIC_M3_COOKIE_7_SIDED;
    cmds[5].morph_target_shape = HYPRLITHIC_M3_CLOVER_4_LEAF;
    cmds[5].morph_progress = 0.3f;
    cmds[5].color = { 0.9f, 0.65f, 0.3f, 1.0f };
    cmds[5].opacity = 1.0f;

    cmds[6].kind = HYPRLITHIC_CMD_IMAGE;
    cmds[6].rect = { 244.0f, 72.0f, 32.0f, 32.0f };
    cmds[6].texture_handle = svg_tex;
    cmds[6].color = { 1.0f, 1.0f, 1.0f, 1.0f };
    cmds[6].opacity = 1.0f;
    cmds[6].image_fit = HYPRLITHIC_IMAGE_FIT_CONTAIN;

    cmds[7].kind = HYPRLITHIC_CMD_TEXT;
    cmds[7].rect = { 16.0f, 8.0f, 220.0f, 44.0f };
    cmds[7].text_offset = 0;
    cmds[7].text_len = static_cast<uint32_t>(std::strlen(label));
    cmds[7].style_index = 0;
    cmds[7].opacity = 1.0f;

    cmds[8].kind = HYPRLITHIC_CMD_PROGRESS_ARC;
    cmds[8].rect = { 244.0f, 14.0f, 32.0f, 32.0f };
    cmds[8].color = { 0.4f, 0.9f, 0.7f, 1.0f };
    cmds[8].border_width = 3.0f;
    cmds[8].arc_start_rad = -1.570796f;
    cmds[8].arc_sweep_rad = 4.2f;
    cmds[8].flags = HYPRLITHIC_CMD_FLAG_ROUND_CAP;
    cmds[8].opacity = 1.0f;

    HyprlithicSceneBatch batch{};
    batch.width = 320;
    batch.height = 160;
    batch.scale = 1.0f;
    batch.cmds = cmds;
    batch.cmd_count = 9;
    batch.text_data = label;
    batch.text_len = static_cast<uint32_t>(std::strlen(label));
    batch.text_styles = &ts;
    batch.text_style_count = 1;
    batch.gradients = &grad;
    batch.gradient_count = 1;
    batch.glass_regions = &gr;
    batch.glass_region_count = 1;
    batch.input_region_count = -1;

    const uint64_t h1 = hyprlithic_renderer_compute_scene_hash(&batch);
    const uint64_t h2 = hyprlithic_renderer_compute_scene_hash(&batch);
    if (h1 == 0 || h1 != h2) {
        hyprlithic_renderer_destroy(renderer);
        return fail("scene hash unstable or zero");
    }

    std::vector<uint8_t> fb(320u * 160u * 4u, 0);
    if (!hyprlithic_renderer_submit_scene_offscreen(renderer, &batch, fb.data(), fb.size())) {
        std::fprintf(stderr, "FAIL: submit_scene_offscreen: %s\n", hyprlithic_renderer_last_error(renderer));
        hyprlithic_renderer_destroy(renderer);
        return 1;
    }
    size_t nonzero_alpha = 0;
    for (size_t i = 3; i < fb.size(); i += 4) {
        if (fb[i] > 0) ++nonzero_alpha;
    }
    if (nonzero_alpha < 5000) {
        std::fprintf(stderr, "FAIL: scene batch rendered too few pixels (%zu)\n", nonzero_alpha);
        hyprlithic_renderer_destroy(renderer);
        return 1;
    }
    std::printf("PASS: retained-mode scene batch rendered (%zu nonzero pixels, hash=%llx)\n",
                nonzero_alpha, static_cast<unsigned long long>(h1));

    // 8. Regression checks for #75:
    //    (a) Standalone 10x10 concave fillet has NO degenerate vertical sliver.
    {
        const float r0[4] = { 0.0f, 0.0f, 0.0f, 0.0f };
        const float fl[2] = { 10.0f, 0.0f };
        const float hg[2] = { 0.0f, 0.0f };
        // Inside concave cutout at top-right of [0,10]x[0,10] -> local (4.5, -4.5) should be inside (<0)
        // Bottom-left near center of cutout circle (0, 10) -> local (-4.5, 4.5) must be outside (>0)
        const float d_solid = hyprlithic_tab_fillet_sdf(4.5f, -4.5f, 10.0f, 10.0f, r0, fl, hg, 0.0f);
        const float d_empty = hyprlithic_tab_fillet_sdf(-4.5f, 4.5f, 10.0f, 10.0f, r0, fl, hg, 0.0f);
        // Right edge midpoint local (5.0, 0.0) is inside the circle of radius 10 centered at (0, 10) -> distance 11.18 > 10 => solid?
        // Wait: (u=10, v=5) has dist to (0,10) = sqrt(100+25)=11.18 > 10 => solid.
        // Check (u=5, v=10) -> local (0, 5) has dist to (0,10) = 5 < 10 => must be empty (>0)
        // Previously degenerate body rect at x=10 created a false sliver at u=10!
        const float d_bot_mid = hyprlithic_tab_fillet_sdf(0.0f, 5.0f, 10.0f, 10.0f, r0, fl, hg, 0.0f);
        if (!(d_solid < 0.0f) || !(d_empty > 0.0f) || !(d_bot_mid > 0.0f)) {
            std::fprintf(stderr, "FAIL: standalone fillet SDF solid=%f empty=%f bot_mid=%f\n",
                         d_solid, d_empty, d_bot_mid);
            hyprlithic_renderer_destroy(renderer);
            return 1;
        }
    }
    //    (b) liquidLens Split Hug top-edge flare renders top-flare opaque & bottom corners transparent
    //        (verifies top-down UV orientation of fullscreen_vao_).
    {
        HyprlithicGlassRegion top_tab{};
        top_tab.bounds = { 0.0f, 0.0f, 200.0f, 44.0f };
        top_tab.params = gp;
        top_tab.params.width = 200.0f;
        top_tab.params.height = 44.0f;
        top_tab.params.radii[0] = 0.0f;  // TL flat
        top_tab.params.radii[1] = 0.0f;  // TR flat
        top_tab.params.radii[2] = 22.0f; // BR rounded
        top_tab.params.radii[3] = 22.0f; // BL rounded
        top_tab.params.flares[0] = 22.0f;
        top_tab.params.flares[1] = 22.0f;
        top_tab.params.edge = 0.0f;      // top edge
        top_tab.tier_hint = HYPRLITHIC_GLASS_TIER_SCREENCOPY;

        HyprlithicDrawCmd tc{};
        tc.kind = HYPRLITHIC_CMD_GLASS_REGION;
        tc.opacity = 1.0f;
        tc.ref_index = 0;

        HyprlithicSceneBatch tb{};
        tb.width = 200; tb.height = 44; tb.scale = 1.0f;
        tb.cmds = &tc; tb.cmd_count = 1;
        tb.glass_regions = &top_tab; tb.glass_region_count = 1;
        tb.input_region_count = -1;

        std::vector<uint8_t> tbuf(200u * 44u * 4u, 0);
        if (!hyprlithic_renderer_submit_scene_offscreen(renderer, &tb, tbuf.data(), tbuf.size())) {
            hyprlithic_renderer_destroy(renderer);
            return fail("top-tab UV orientation scene failed");
        }
        // glReadPixels is bottom-up: GL row 42 is near TOP screen edge (y=1); GL row 1 is near BOTTOM (y=42).
        const uint8_t top_left_a = tbuf[(42u * 200u + 10u) * 4u + 3u];
        const uint8_t bot_left_a = tbuf[(1u * 200u + 10u) * 4u + 3u];
        if (top_left_a < 128 || bot_left_a > 10) {
            std::fprintf(stderr, "FAIL: Split Hug UV orientation inverted! top_left_a=%u bot_left_a=%u\n",
                         static_cast<unsigned>(top_left_a), static_cast<unsigned>(bot_left_a));
            hyprlithic_renderer_destroy(renderer);
            return 1;
        }
        std::printf("PASS: Split Hug top-edge UV orientation (top_left_a=%u bot_left_a=%u)\n",
                    static_cast<unsigned>(top_left_a), static_cast<unsigned>(bot_left_a));
    }
    //    (c) CENTER-aligned text in 200px box has pixel centroid near x=100 (NO double-centering!).
    {
        const char* txt = "Hi";
        HyprlithicTextStyle cts{};
        std::strncpy(cts.family, "Google Sans Flex,Sans", sizeof(cts.family) - 1);
        cts.pixel_size = 18.0f;
        cts.weight = 600;
        cts.align = HYPRLITHIC_TEXT_ALIGN_CENTER;
        cts.valign = HYPRLITHIC_TEXT_VALIGN_CENTER;
        cts.color = { 1.0f, 1.0f, 1.0f, 1.0f };

        HyprlithicDrawCmd cc{};
        cc.kind = HYPRLITHIC_CMD_TEXT;
        cc.rect = { 0.0f, 0.0f, 200.0f, 40.0f };
        cc.text_offset = 0;
        cc.text_len = 2;
        cc.style_index = 0;
        cc.opacity = 1.0f;

        HyprlithicSceneBatch cb{};
        cb.width = 200; cb.height = 40; cb.scale = 1.0f;
        cb.cmds = &cc; cb.cmd_count = 1;
        cb.text_data = txt; cb.text_len = 2;
        cb.text_styles = &cts; cb.text_style_count = 1;
        cb.input_region_count = -1;

        std::vector<uint8_t> cbuf(200u * 40u * 4u, 0);
        if (!hyprlithic_renderer_submit_scene_offscreen(renderer, &cb, cbuf.data(), cbuf.size())) {
            hyprlithic_renderer_destroy(renderer);
            return fail("centered text scene failed");
        }
        double sum_x = 0.0, sum_a = 0.0;
        for (uint32_t y = 0; y < 40; ++y) {
            for (uint32_t x = 0; x < 200; ++x) {
                const double a = static_cast<double>(cbuf[(y * 200u + x) * 4u + 3u]);
                sum_x += a * static_cast<double>(x);
                sum_a += a;
            }
        }
        const double cx = sum_a > 0.0 ? (sum_x / sum_a) : -1.0;
        if (std::fabs(cx - 100.0) > 6.0) {
            std::fprintf(stderr, "FAIL: CENTER text centroid=%.2f (expected ~100.0)\n", cx);
            hyprlithic_renderer_destroy(renderer);
            return 1;
        }
        std::printf("PASS: CENTER text centroid=%.2f px in 200px box (no double-centering)\n", cx);
    }

    // 9. Regression check for #89: Expanded Split Hug left_tab (200+23 x 44+23, flares=(0,23), hangs=(23,0))
    //    must fill the FULL 44px tab body, flare rightward along top edge, and hang downward along left edge.
    {
        HyprlithicGlassRegion left_tab{};
        left_tab.bounds = { 0.0f, 0.0f, 223.0f, 67.0f };
        left_tab.params = gp;
        left_tab.params.width = 223.0f;
        left_tab.params.height = 67.0f;
        left_tab.params.radii[0] = 0.0f;
        left_tab.params.radii[1] = 0.0f;
        left_tab.params.radii[2] = 23.0f;
        left_tab.params.radii[3] = 0.0f;
        left_tab.params.flares[0] = 0.0f;
        left_tab.params.flares[1] = 23.0f;
        left_tab.params.hangs[0] = 23.0f;
        left_tab.params.hangs[1] = 0.0f;
        left_tab.params.edge = 0.0f;
        left_tab.tier_hint = HYPRLITHIC_GLASS_TIER_SCREENCOPY;

        HyprlithicDrawCmd lc{};
        lc.kind = HYPRLITHIC_CMD_GLASS_REGION;
        lc.opacity = 1.0f;
        lc.ref_index = 0;

        HyprlithicSceneBatch lb{};
        lb.width = 223; lb.height = 67; lb.scale = 1.0f;
        lb.cmds = &lc; lb.cmd_count = 1;
        lb.glass_regions = &left_tab; lb.glass_region_count = 1;
        lb.input_region_count = -1;

        std::vector<uint8_t> lbuf(223u * 67u * 4u, 0);
        if (!hyprlithic_renderer_submit_scene_offscreen(renderer, &lb, lbuf.data(), lbuf.size())) {
            hyprlithic_renderer_destroy(renderer);
            return fail("expanded Split Hug left_tab scene failed");
        }
        auto alpha_at = [&](uint32_t x, uint32_t y_top) -> uint8_t {
            // glReadPixels is bottom-up
            const uint32_t gl_y = 66u - y_top;
            return lbuf[(gl_y * 223u + x) * 4u + 3u];
        };
        const uint8_t body_bot = alpha_at(100, 42);
        const uint8_t body_right = alpha_at(198, 22);
        const uint8_t hang_solid = alpha_at(1, 58);
        const uint8_t hang_cut = alpha_at(20, 62);
        const uint8_t flare_solid = alpha_at(204, 1);
        const uint8_t flare_cut = alpha_at(218, 18);
        if (body_bot < 200 || body_right < 200 || hang_solid < 128 || hang_cut > 10 ||
            flare_solid < 128 || flare_cut > 10) {
            std::fprintf(stderr,
                         "FAIL: expanded left_tab geometry body_bot=%u body_right=%u hang=(%u/%u) flare=(%u/%u)\n",
                         body_bot, body_right, hang_solid, hang_cut, flare_solid, flare_cut);
            hyprlithic_renderer_destroy(renderer);
            return 1;
        }
        std::printf("PASS: expanded Split Hug left_tab fills full 44px body + top flare + left hang\n");
    }

    hyprlithic_renderer_texture_destroy(renderer, svg_tex);
    hyprlithic_renderer_texture_destroy(renderer, t0);
    hyprlithic_renderer_texture_destroy(renderer, t1);
    hyprlithic_renderer_destroy(renderer);
    std::printf("ALL RENDER TESTS PASSED\n");
    return 0;
}
