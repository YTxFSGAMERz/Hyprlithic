#include "glass_optics_core.hpp"

#include <cassert>
#include <cmath>
#include <iostream>
#include <string>
#include <vector>

using namespace hyprlithic::glass;

namespace {

void expect(bool cond, const char* msg) {
    if (!cond) {
        std::cerr << "FAIL: " << msg << '\n';
        std::exit(1);
    }
}

void test_namespace_filter() {
    expect(is_target_namespace("hyprlithic-dock"), "matches hyprlithic-dock");
    expect(is_target_namespace("hyprlithic-dock-popup"), "matches hyprlithic-dock-popup");
    expect(!is_target_namespace("hyprlithic-dock-extra"), "rejects suffix");
    expect(!is_target_namespace("xhyprlithic-dock"), "rejects prefix");
    expect(!is_target_namespace("waybar"), "rejects waybar");
    expect(!is_target_namespace(""), "rejects empty");
}

void test_damage_gate() {
    DamageGate gate;
    expect(gate.default_margin_px() == 20, "default refraction margin is 20px");
    const RectI dock{510, 990, 900, 84};
    const uint64_t cfg_hash = GlassConfig{}.config_hash();

    // First frame must resample and composite.
    auto d0 = gate.evaluate(dock, {}, 20, cfg_hash, 1, 1920, 1080);
    expect(d0.resample_blur && d0.composite_glass, "first evaluation resamples");
    expect(d0.capture_bbox == RectI{490, 970, 940, 110}, "capture bbox clamped to 1080p height");

    // Failing to commit keeps cache invalid.
    auto d_uncommitted = gate.evaluate(dock, {}, 20, cfg_hash, 1, 1920, 1080);
    expect(d_uncommitted.resample_blur, "uncommitted frame still resamples");

    gate.commit(d0.glass_bbox, 20, cfg_hash, 1);
    expect(gate.has_valid_cache(), "cache valid after commit");

    // Static desktop: 0 redraws.
    auto d_static = gate.evaluate(dock, {}, 20, cfg_hash, 1, 1920, 1080);
    expect(!d_static.resample_blur && !d_static.composite_glass, "static desktop skips redraw");

    // Damage strictly outside the 20px refraction margin: 0 redraws.
    std::vector<RectI> far_damage{{0, 0, 1920, 969}, {0, 970, 489, 110}, {1431, 970, 489, 110}};
    auto d_far = gate.evaluate(dock, far_damage, 20, cfg_hash, 1, 1920, 1080);
    expect(!d_far.resample_blur && !d_far.composite_glass, "outside-margin damage skips redraw");

    // Damage inside the 20px refraction margin (outside glass body): resamples blur + composites.
    auto d_margin = gate.evaluate(dock, {{495, 975, 10, 10}}, 20, cfg_hash, 1, 1920, 1080);
    expect(d_margin.resample_blur && d_margin.composite_glass, "margin damage triggers resample");

    // Moving glass bbox triggers resample.
    auto d_moved = gate.evaluate(RectI{512, 990, 900, 84}, {}, 20, cfg_hash, 1, 1920, 1080);
    expect(d_moved.resample_blur && d_moved.composite_glass, "moved bbox triggers resample");

    // Config change triggers resample.
    GlassConfig tinted;
    tinted.material = GlassMaterial::Tinted;
    auto d_cfg = gate.evaluate(dock, {}, 20, tinted.config_hash(), 1, 1920, 1080);
    expect(d_cfg.resample_blur && d_cfg.composite_glass, "config change triggers resample");
    expect(tinted.config_hash() != cfg_hash, "config hash differs across materials");

    // Empty glass bbox never draws.
    auto d_empty = gate.evaluate(RectI{0, 0, 0, 0}, {{0, 0, 100, 100}}, 20, cfg_hash, 1, 1920, 1080);
    expect(!d_empty.resample_blur && !d_empty.composite_glass, "empty bbox skips draw");
}

void test_dual_kawase_plan_budget() {
    // Typical 1080p dock: 900x84 + 20px margin -> 940x110 clamped at bottom edge.
    const auto plan = DualKawasePlan::build(RectI{510, 990, 900, 84}, 20, 3, 1920, 1080);
    expect(plan.valid(), "plan valid");
    expect(plan.capture_bbox.w == 940 && plan.capture_bbox.h == 110, "tightly clipped capture");
    expect(plan.levels.size() == 3U, "3 pyramid levels");
    expect(plan.levels[0].width == 470 && plan.levels[0].height == 55, "level 0 is half res");
    expect(plan.levels[1].width == 235 && plan.levels[1].height == 28, "level 1 is quarter res");
    expect(plan.levels[2].width == 118 && plan.levels[2].height == 14, "level 2 is eighth res");
    expect(plan.has_full_res_source, "1080p typical dock fits full-res copy inside 1 MiB");
    expect(plan.total_vram_bytes < kDefaultMaxVramBytes, "total VRAM strictly under 1 MiB");

    // Full-width huge dock at 1080p drops 1:1 copy gracefully to stay strictly < 1 MiB.
    const auto wide = DualKawasePlan::build(RectI{0, 900, 1920, 180}, 20, 4, 1920, 1080);
    expect(wide.valid(), "wide plan valid");
    expect(!wide.has_full_res_source, "wide dock skips full-res copy to preserve 1 MiB cap");
    expect(wide.total_vram_bytes < kDefaultMaxVramBytes, "wide dock pyramid still strictly under 1 MiB");

    // Off-screen dock yields invalid empty plan.
    const auto off = DualKawasePlan::build(RectI{2000, 1200, 100, 80}, 20, 3, 1920, 1080);
    expect(!off.valid() && off.total_vram_bytes == 0, "offscreen dock allocates zero VRAM");

    std::cout << "  1080p typical dock VRAM: " << plan.total_vram_bytes << " bytes (pyramid "
              << plan.pyramid_bytes << " bytes)\n";
    std::cout << "  1080p full-width dock VRAM: " << wide.total_vram_bytes << " bytes\n";
}

void test_optics_math_and_config() {
    GlassConfig cfg;
    expect(cfg.material == GlassMaterial::Clear, "default material clear");
    expect(std::fabs(cfg.ior_glass - 1.50F) < 1e-6F, "IOR 1.50");
    expect(std::fabs(cfg.ior_r - 1.46F) < 1e-6F, "Cauchy R 1.46");
    expect(std::fabs(cfg.ior_g - 1.50F) < 1e-6F, "Cauchy G 1.50");
    expect(std::fabs(cfg.ior_b - 1.56F) < 1e-6F, "Cauchy B 1.56");
    expect(std::fabs(cfg.clear_dim_floor - 0.16F) < 1e-6F, "16% clear dim floor");
    expect(std::fabs(cfg.highlight_angle_pos_deg - 45.0F) < 1e-6F, "+45 highlight angle");
    expect(std::fabs(cfg.highlight_angle_neg_deg - (-135.0F)) < 1e-6F, "-135 highlight angle");

    // Smootherstep endpoints and midpoint.
    expect(std::fabs(smootherstep(0.0F)) < 1e-6F, "smootherstep(0)==0");
    expect(std::fabs(smootherstep(0.5F) - 0.5F) < 1e-6F, "smootherstep(0.5)==0.5");
    expect(std::fabs(smootherstep(1.0F) - 1.0F) < 1e-6F, "smootherstep(1)==1");

    // Squircle SDF inside/edge/outside.
    expect(sd_squircle_rect(0.0F, 0.0F, 100.0F, 40.0F, 20.0F, 2.2F) < 0.0F, "center inside");
    expect(std::fabs(sd_squircle_rect(100.0F, 0.0F, 100.0F, 40.0F, 20.0F, 2.2F)) < 1e-4F, "edge zero");
    expect(sd_squircle_rect(120.0F, 0.0F, 100.0F, 40.0F, 20.0F, 2.2F) > 0.0F, "outside positive");

    // Lip profile blends convex-squircle to concave end cleanly.
    expect(std::fabs(profile_lip(0.0F) - 0.0F) < 1e-5F, "lip(0)==0");
    expect(std::fabs(profile_lip(0.5F) - 0.5F) < 1e-5F, "lip(0.5)==0.5");
    expect(std::fabs(profile_lip(1.0F) - 0.0F) < 1e-5F, "lip(1)==0");

    // Snell dispersion separates R < G < B magnitudes.
    const float dr = snell_displacement(0.6F, 1.2F, 12.0F, 16.0F, cfg.ior_r);
    const float dg = snell_displacement(0.6F, 1.2F, 12.0F, 16.0F, cfg.ior_g);
    const float db = snell_displacement(0.6F, 1.2F, 12.0F, 16.0F, cfg.ior_b);
    expect(dr > 0.0F && dg > dr && db > dg, "Snell Cauchy dispersion monotonic R<G<B");

    // Dark quadratic backdrop-luma adaptation strictly increases with backdrop brightness.
    const float l0 = eval_dark_backdrop_luma_curve(0.0F, cfg);
    const float l5 = eval_dark_backdrop_luma_curve(0.5F, cfg);
    const float l1 = eval_dark_backdrop_luma_curve(1.0F, cfg);
    expect(l0 < l5 && l5 < l1, "dark quadratic luma curve monotonic");
    expect(l0 >= 0.10F && l1 <= 0.75F, "dark quadratic luma curve bounded");
}

void test_shader_generation() {
    const std::string gles = build_glass_fragment_shader(GlassConfig{}, false);
    const std::string gl33 = build_glass_fragment_shader(GlassConfig{}, true);

    expect(gles.contains("#version 300 es"), "GLES 3.00 header present");
    expect(gl33.contains("#version 330 core"), "desktop GL 3.30 header present");

    for (const char* token : {
             "HYPRLITHIC_OPTICS_GLSL",
             "hyprlithic_sd_squircle_rect",
             "hyprlithic_smootherstep",
             "hyprlithic_profile_lip",
             "hyprlithic_snell_displacement",
             "if (x < 1.0)",
             "hyprlithic_vibrant_color_matrix",
             "u_dark_luma_curve",
             "clear_dim_floor",
             "if (d > aa)",
             "discard;",
             "s0",
             "s1",
             "s2",
             "s3",
             "s4",
         }) {
        expect(gles.contains(token), token);
    }
    expect(!gles.contains("drop_shadow") && !gles.contains("d_shadow"),
           "exterior shadow excluded from glass shader");
}

} // namespace

int main() {
    test_namespace_filter();
    test_damage_gate();
    test_dual_kawase_plan_budget();
    test_optics_math_and_config();
    test_shader_generation();
    std::cout << "glass_unit_test: PASS\n";
    return 0;
}
