#include "glass_optics_core.hpp"

#include <cassert>
#include <cmath>
#include <iostream>
#include <string>
#include <string_view>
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
    // Dock namespaces (untouched).
    expect(is_target_namespace("hyprlithic-dock"), "matches hyprlithic-dock");
    expect(is_target_namespace("hyprlithic-dock-popup"), "matches hyprlithic-dock-popup");
    expect(is_dock_namespace("hyprlithic-dock"), "dock classifier hyprlithic-dock");
    expect(is_dock_namespace("hyprlithic-dock-popup"), "dock classifier hyprlithic-dock-popup");
    expect(!is_shell_namespace("hyprlithic-dock"), "dock is not shell namespace");

    // All 11 native shell glass layer namespaces.
    const std::vector<std::string_view> shell_namespaces{
        "hyprlithic-bar",
        "hyprlithic-popup",
        "hyprlithic-sidebar",
        "hyprlithic-overview",
        "hyprlithic-osd",
        "hyprlithic-session",
        "hyprlithic-lock",
        "hyprlithic-overlay",
        "hyprlithic-region",
        "hyprlithic-osk",
        "hyprlithic-bg-widget",
    };
    for (std::string_view ns : shell_namespaces) {
        expect(is_target_namespace(ns), "matches target shell namespace");
        expect(is_shell_namespace(ns), "matches shell classifier");
        expect(!is_dock_namespace(ns), "shell namespace is not dock");
    }

    // Strict exact-match rejections.
    expect(!is_target_namespace("hyprlithic-dock-extra"), "rejects dock suffix");
    expect(!is_target_namespace("hyprlithic-bar-extra"), "rejects bar suffix");
    expect(!is_target_namespace("xhyprlithic-dock"), "rejects prefix");
    expect(!is_target_namespace("quickshell:bar"), "rejects legacy quickshell namespace");
    expect(!is_target_namespace("waybar"), "rejects waybar");
    expect(!is_target_namespace(""), "rejects empty");
}

void test_preset_separation() {
    const GlassConfig base_dock{};
    const GlassConfig dock = preset_for_namespace("hyprlithic-dock", true);
    const GlassConfig dock_popup = preset_for_namespace("hyprlithic-dock-popup", true);
    expect(dock.optics_model == OpticsModel::TahoeDock, "dock keeps TahoeDock model");
    expect(dock.preset == GlassPreset::Dock, "dock keeps Dock preset");
    expect(dock.config_hash() == base_dock.config_hash(), "dock preset hash bit-identical to default");
    expect(dock_popup.optics_model == OpticsModel::TahoeDock, "dock-popup keeps TahoeDock model");
    expect(dock_popup.config_hash() == base_dock.config_hash(), "dock-popup hash bit-identical to default");

    const std::vector<std::string_view> shell_namespaces{
        "hyprlithic-bar",
        "hyprlithic-popup",
        "hyprlithic-sidebar",
        "hyprlithic-overview",
        "hyprlithic-osd",
        "hyprlithic-session",
        "hyprlithic-lock",
        "hyprlithic-overlay",
        "hyprlithic-region",
        "hyprlithic-osk",
        "hyprlithic-bg-widget",
    };
    for (std::string_view ns : shell_namespaces) {
        const GlassConfig dark = preset_for_namespace(ns, true);
        const GlassConfig light = preset_for_namespace(ns, false);
        expect(dark.optics_model == OpticsModel::LiquidLens, "shell uses LiquidLens model");
        expect(dark.preset != GlassPreset::Dock, "shell preset distinct from Dock");
        expect(std::fabs(dark.ior_glass - 1.50F) < 1e-6F, "LiquidLens IOR 1.50");
        expect(dark.config_hash() != base_dock.config_hash(), "shell hash distinct from dock");
        expect(light.config_hash() != dark.config_hash(), "light/dark hashes differ");
        expect(light.wash_rgb[0] > dark.wash_rgb[0], "light mode wash brighter than dark mode");
        expect(namespace_for_preset(dark.preset) == ns, "preset round-trips namespace");
    }

    const GlassConfig bar = preset_for_namespace("hyprlithic-bar", true);
    expect(std::fabs(bar.corner_radius - 23.0F) < 1e-6F, "bar radius 23px (screenRounding)");
    expect(std::fabs(bar.liquid_rim_width - 18.0F) < 1e-6F, "bar rimWidth 18");
    expect(std::fabs(bar.liquid_pull - 32.0F) < 1e-6F, "bar pull 32");
    expect(std::fabs(bar.liquid_split - 0.08F) < 1e-6F, "bar split 0.08");
    expect(std::fabs(bar.liquid_haze - 2.0F) < 1e-6F, "bar haze 2.0");
    expect(std::fabs(bar.liquid_vividness - 1.35F) < 1e-6F, "bar vividness 1.35");
    expect(std::fabs(bar.liquid_sheen - 0.78F) < 1e-6F, "bar sheen 0.78 (active config.json)");
    expect(std::fabs(bar.wash_alpha - 0.04F) < 1e-6F, "bar smartContrast wash 0.04");

    const GlassConfig popup = preset_for_namespace("hyprlithic-popup", true);
    expect(std::fabs(popup.corner_radius - 28.0F) < 1e-6F, "popup radius 28px (large + 5)");
    expect(std::fabs(popup.wash_alpha - 0.08F) < 1e-6F, "popup tintStrength 0.08");

    const GlassConfig bg_widget = preset_for_namespace("hyprlithic-bg-widget", true);
    expect(std::fabs(bg_widget.corner_radius - 30.0F) < 1e-6F, "bg-widget radius 30px (FrostedGlass default)");

    const GlassConfig osd = preset_for_namespace("hyprlithic-osd", true);
    expect(std::fabs(osd.corner_radius - 18.0F) < 1e-6F, "osd radius 18px");

    const GlassConfig region = preset_for_namespace("hyprlithic-region", true);
    expect(std::fabs(region.corner_radius - 12.0F) < 1e-6F, "region radius 12px");

    const GlassConfig lock = preset_for_namespace("hyprlithic-lock", true);
    const GlassConfig session = preset_for_namespace("hyprlithic-session", true);
    expect(lock.corner_radius == 0.0F && session.corner_radius == 0.0F, "fullscreen lock/session radius 0");
}

void test_multi_rect_bar_tabs() {
    const RectI bar_bounds{0, 0, 1920, 67};

    // cornerStyle: 6 Split Hug with concave hang/flare strips on all 3 tabs.
    const std::vector<RectI> split_hug_rects{
        // Right tab (supplied out of order to verify deterministic sorting)
        {1457, 0, 23, 23},
        {1480, 0, 440, 44},
        {1897, 44, 23, 23},
        // Center tab
        {780, 0, 23, 23},
        {803, 0, 320, 44},
        {1123, 0, 23, 23},
        // Left tab
        {0, 0, 380, 44},
        {0, 44, 23, 23},
        {380, 0, 23, 23},
    };
    const auto tabs = decompose_blur_region(split_hug_rects, bar_bounds, GlassPreset::ShellBar, 23.0F, 0U);
    expect(tabs.size() == 3U, "3 disjoint Split Hug tabs never merged across gaps");

    // Left tab.
    expect(tabs[0].bbox == RectI{0, 0, 403, 67}, "left tab tight bbox");
    expect(tabs[0].rects.size() == 3U, "left tab keeps 3 exact mask rects");
    expect(std::fabs(tabs[0].tab.hang_left - 23.0F) < 1e-4F, "left tab hang_left=23");
    expect(std::fabs(tabs[0].tab.hang_right) < 1e-4F, "left tab hang_right=0");
    expect(std::fabs(tabs[0].tab.flare_left) < 1e-4F, "left tab flare_left=0");
    expect(std::fabs(tabs[0].tab.flare_right - 23.0F) < 1e-4F, "left tab flare_right=23");
    expect(tabs[0].tab.radii[0] == 0.0F && tabs[0].tab.radii[1] == 0.0F &&
               tabs[0].tab.radii[3] == 0.0F && std::fabs(tabs[0].tab.radii[2] - 22.0F) < 1e-4F,
           "left tab rounds inner bottom-right corner only");

    // Center tab.
    expect(tabs[1].bbox == RectI{780, 0, 366, 44}, "center tab tight bbox");
    expect(std::fabs(tabs[1].tab.flare_left - 23.0F) < 1e-4F, "center tab flare_left=23");
    expect(std::fabs(tabs[1].tab.flare_right - 23.0F) < 1e-4F, "center tab flare_right=23");
    expect(!tabs[1].tab.hang_left && !tabs[1].tab.hang_right, "center tab zero hangs");
    expect(tabs[1].tab.radii[0] == 0.0F && tabs[1].tab.radii[1] == 0.0F &&
               std::fabs(tabs[1].tab.radii[2] - 22.0F) < 1e-4F &&
               std::fabs(tabs[1].tab.radii[3] - 22.0F) < 1e-4F,
           "center tab rounds inner bottom corners");

    // Right tab.
    expect(tabs[2].bbox == RectI{1457, 0, 463, 67}, "right tab tight bbox");
    expect(std::fabs(tabs[2].tab.flare_left - 23.0F) < 1e-4F, "right tab flare_left=23");
    expect(std::fabs(tabs[2].tab.flare_right) < 1e-4F, "right tab flare_right=0");
    expect(std::fabs(tabs[2].tab.hang_left) < 1e-4F, "right tab hang_left=0");
    expect(std::fabs(tabs[2].tab.hang_right - 23.0F) < 1e-4F, "right tab hang_right=23");
    expect(tabs[2].tab.radii[0] == 0.0F && tabs[2].tab.radii[1] == 0.0F &&
               tabs[2].tab.radii[2] == 0.0F && std::fabs(tabs[2].tab.radii[3] - 22.0F) < 1e-4F,
           "right tab rounds inner bottom-left corner only");

    // Plain single-rect tabs never set flares/hangs (never shrink height).
    const std::vector<RectI> plain_tabs{{0, 0, 380, 44}, {800, 0, 320, 44}, {1480, 0, 440, 44}};
    const auto plain = decompose_blur_region(plain_tabs, bar_bounds, GlassPreset::ShellBar, 23.0F, 0U);
    expect(plain.size() == 3U, "3 plain tabs stay disjoint");
    for (const auto& t : plain) {
        expect(!t.tab.has_concaves(), "single-rect tab keeps zero concave inset");
    }

    // Full-width cornerStyle: 0 Hug bar with corner hangs.
    const std::vector<RectI> hug_rects{{0, 0, 1920, 44}, {0, 44, 23, 23}, {1897, 44, 23, 23}};
    const auto hug = decompose_blur_region(hug_rects, bar_bounds, GlassPreset::ShellBar, 23.0F, 0U);
    expect(hug.size() == 1U, "hug bar forms 1 cluster");
    expect(std::fabs(hug[0].tab.hang_left - 23.0F) < 1e-4F &&
               std::fabs(hug[0].tab.hang_right - 23.0F) < 1e-4F &&
               hug[0].tab.flare_left == 0.0F && hug[0].tab.flare_right == 0.0F,
           "hug bar detects symmetric hangs with zero flares");

    // Bottom bar mirrors radii and hang orientation.
    const std::vector<RectI> bottom_rects{{0, 23, 380, 44}, {0, 0, 23, 23}, {380, 44, 23, 23}};
    const auto bottom = decompose_blur_region(bottom_rects, bar_bounds, GlassPreset::ShellBar, 23.0F, 1U);
    expect(bottom.size() == 1U, "bottom tab forms 1 cluster");
    expect(std::fabs(bottom[0].tab.hang_left - 23.0F) < 1e-4F &&
               std::fabs(bottom[0].tab.flare_right - 23.0F) < 1e-4F,
           "bottom tab detects hang_left + flare_right");
    expect(bottom[0].tab.radii[2] == 0.0F && bottom[0].tab.radii[3] == 0.0F &&
               std::fabs(bottom[0].tab.radii[1] - 22.0F) < 1e-4F,
           "bottom tab keeps bottom corners flush and rounds inner top-right");

    // Diagonal corner-touching rects stay disjoint.
    const std::vector<RectI> diag{{0, 0, 40, 40}, {40, 40, 40, 40}};
    const auto diag_clusters = decompose_blur_region(diag, RectI{0, 0, 200, 200}, GlassPreset::ShellPopup);
    expect(diag_clusters.size() == 2U, "diagonal-only contact does not merge");
    expect(diag_clusters[0].tab.radii[0] == 20.0F, "popup cluster clamps 28px radius to half-size 20px");

    // Order-independent mask hashing.
    const uint64_t h1 = hash_region_rects({{0, 0, 10, 10}, {10, 0, 20, 10}});
    const uint64_t h2 = hash_region_rects({{10, 0, 20, 10}, {0, 0, 10, 10}});
    const uint64_t h3 = hash_region_rects({{0, 0, 11, 10}, {10, 0, 20, 10}});
    expect(h1 == h2 && h1 != h3, "mask hash order-independent and shape-sensitive");

    // Out-of-bounds rects dropped cleanly.
    const auto empty = decompose_blur_region({{2000, 0, 100, 40}}, bar_bounds, GlassPreset::ShellBar);
    expect(empty.empty(), "off-surface blur rects produce zero clusters");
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

    // Multi-tab bar damage isolation: damage in empty gap between center and right skips all 3 tabs.
    const RectI left_tab{0, 0, 403, 67};
    const RectI center_tab{780, 0, 366, 44};
    const RectI right_tab{1457, 0, 463, 67};
    const uint64_t bar_hash = preset_for_namespace("hyprlithic-bar", true).config_hash();
    DamageGate g_left, g_center, g_right;
    g_left.commit(left_tab, 20, bar_hash ^ 11ULL, 1);
    g_center.commit(center_tab, 20, bar_hash ^ 22ULL, 1);
    g_right.commit(right_tab, 20, bar_hash ^ 33ULL, 1);

    const std::vector<RectI> gap_damage{{1200, 10, 200, 24}};
    expect(!g_left.evaluate(left_tab, gap_damage, 20, bar_hash ^ 11ULL, 1, 1920, 1080).composite_glass,
           "gap damage skips left tab");
    expect(!g_center.evaluate(center_tab, gap_damage, 20, bar_hash ^ 22ULL, 1, 1920, 1080).composite_glass,
           "gap damage skips center tab");
    expect(!g_right.evaluate(right_tab, gap_damage, 20, bar_hash ^ 33ULL, 1, 1920, 1080).composite_glass,
           "gap damage skips right tab");

    const std::vector<RectI> left_damage{{40, 12, 20, 20}};
    expect(g_left.evaluate(left_tab, left_damage, 20, bar_hash ^ 11ULL, 1, 1920, 1080).resample_blur,
           "left tab damage resamples left tab");
    expect(!g_center.evaluate(center_tab, left_damage, 20, bar_hash ^ 22ULL, 1, 1920, 1080).composite_glass,
           "left tab damage skips center tab");
    expect(!g_right.evaluate(right_tab, left_damage, 20, bar_hash ^ 33ULL, 1, 1920, 1080).composite_glass,
           "left tab damage skips right tab");

    // Mask shape change invalidates cache even when bbox is unchanged.
    expect(g_left.evaluate(left_tab, {}, 20, bar_hash ^ 99ULL, 1, 1920, 1080).resample_blur,
           "mask hash change invalidates tab cache");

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

    // 3 Split Hug bar tabs combined stay well under 1 MiB even with full-res copies.
    const auto t0 = DualKawasePlan::build(RectI{0, 0, 403, 67}, 20, 2, 1920, 1080);
    const auto t1 = DualKawasePlan::build(RectI{780, 0, 366, 44}, 20, 2, 1920, 1080);
    const auto t2 = DualKawasePlan::build(RectI{1457, 0, 463, 67}, 20, 2, 1920, 1080);
    expect(t0.valid() && t1.valid() && t2.valid(), "all 3 bar tab plans valid");
    const std::size_t tabs_total = t0.total_vram_bytes + t1.total_vram_bytes + t2.total_vram_bytes;
    expect(tabs_total < kDefaultMaxVramBytes, "combined 3 bar tabs strictly under 1 MiB");

    // Dock + 3 bar tab pyramids coexist strictly under 1 MiB.
    const std::size_t dock_and_tabs = plan.total_vram_bytes + t0.pyramid_bytes + t1.pyramid_bytes + t2.pyramid_bytes;
    expect(dock_and_tabs < kDefaultMaxVramBytes, "dock + 3 bar tab pyramids strictly under 1 MiB");

    // Fullscreen 1080p and 4K lock/session surfaces step down base level to stay < 1 MiB.
    const auto lock_1080 = DualKawasePlan::build(RectI{0, 0, 1920, 1080}, 20, 3, 1920, 1080);
    expect(lock_1080.valid() && !lock_1080.has_full_res_source, "1080p lock valid without full-res");
    expect(lock_1080.total_vram_bytes < kDefaultMaxVramBytes, "1080p lock strictly under 1 MiB");

    const auto lock_4k = DualKawasePlan::build(RectI{0, 0, 3840, 2160}, 20, 3, 3840, 2160);
    expect(lock_4k.valid() && !lock_4k.has_full_res_source, "4K lock valid without full-res");
    expect(lock_4k.total_vram_bytes < kDefaultMaxVramBytes, "4K lock strictly under 1 MiB");

    // Off-screen dock yields invalid empty plan.
    const auto off = DualKawasePlan::build(RectI{2000, 1200, 100, 80}, 20, 3, 1920, 1080);
    expect(!off.valid() && off.total_vram_bytes == 0, "offscreen dock allocates zero VRAM");

    std::cout << "  1080p typical dock VRAM: " << plan.total_vram_bytes << " bytes (pyramid "
              << plan.pyramid_bytes << " bytes)\n";
    std::cout << "  1080p 3 Split Hug bar tabs VRAM: " << tabs_total << " bytes (dock + pyramids "
              << dock_and_tabs << " bytes)\n";
    std::cout << "  1080p full-width dock VRAM: " << wide.total_vram_bytes << " bytes\n";
    std::cout << "  1080p fullscreen lock VRAM: " << lock_1080.total_vram_bytes << " bytes\n";
    std::cout << "  4K fullscreen lock VRAM: " << lock_4k.total_vram_bytes << " bytes\n";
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

    // LiquidLens dome slope and Snell ray bend dispersion.
    expect(liquid_dome_slope(0.0F) > liquid_dome_slope(0.5F) &&
               std::fabs(liquid_dome_slope(1.0F)) < 1e-6F,
           "liquidLens domeSlope steepest at edge and 0 at flat center");
    const GlassConfig bar = preset_for_namespace("hyprlithic-bar", true);
    const float spread = bar.liquid_split * (0.4F + 1.4F);
    const float s_edge = liquid_dome_slope(0.1F);
    const float br = liquid_bend_ray_magnitude(s_edge, bar.ior_glass - spread, bar.liquid_pull);
    const float bg = liquid_bend_ray_magnitude(s_edge, bar.ior_glass, bar.liquid_pull);
    const float bb = liquid_bend_ray_magnitude(s_edge, bar.ior_glass + spread, bar.liquid_pull);
    expect(br > 0.0F && bg > br && bb > bg, "liquidLens Snell dispersion monotonic R<G<B");

    // LiquidLens adaptive light/dark face luma wash opposes backdrop brightness in light mode.
    const float da0 = liquid_adaptive_wash_alpha(0.0F, true, bar.wash_alpha, bar);
    const float da1 = liquid_adaptive_wash_alpha(1.0F, true, bar.wash_alpha, bar);
    const float la0 = liquid_adaptive_wash_alpha(0.0F, false, bar.wash_alpha, bar);
    const float la1 = liquid_adaptive_wash_alpha(1.0F, false, bar.wash_alpha, bar);
    expect(da1 > da0, "dark mode wash strengthens over bright backdrops");
    expect(la0 > la1, "light mode wash strengthens over dark backdrops");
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
           "exterior shadow excluded from dock glass shader");

    // LiquidLens shader emitted for all shell namespaces.
    const GlassConfig bar = preset_for_namespace("hyprlithic-bar", true);
    const std::string ll_gles = build_glass_fragment_shader(bar, false);
    const std::string ll_gl33 = build_glass_fragment_shader(bar, true);
    expect(ll_gles.contains("#version 300 es"), "LiquidLens GLES 3.00 header");
    expect(ll_gl33.contains("#version 330 core"), "LiquidLens GL 3.30 header");
    expect(!ll_gles.contains("HYPRLITHIC_OPTICS_GLSL"), "LiquidLens uses dedicated shader");

    for (const char* token : {
             "GLASS_IOR = 1.5",
             "filletDist",
             "u_flares_hangs",
             "domeSlope",
             "bendRay",
             "diffuseAt",
             "u_env_tex",
             "u_dark_luma_curve",
             "u_light_dir",
             "discard;",
         }) {
        expect(ll_gles.contains(token), token);
    }
    expect(!ll_gles.contains("drop_shadow") && !ll_gles.contains("d_shadow"),
           "exterior shadow excluded from LiquidLens shader");
}

} // namespace

int main() {
    test_namespace_filter();
    test_preset_separation();
    test_multi_rect_bar_tabs();
    test_damage_gate();
    test_dual_kawase_plan_budget();
    test_optics_math_and_config();
    test_shader_generation();
    std::cout << "glass_unit_test: PASS\n";
    return 0;
}
