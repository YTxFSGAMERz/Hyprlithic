#include "glass_optics_core.hpp"

#include "embedded_optics_glsl.hpp"

#include <algorithm>
#include <bit>
#include <cmath>
#include <cstdint>
#include <limits>
#include <numeric>
#include <sstream>
#include <utility>

namespace hyprlithic::glass {

namespace {

inline int32_t saturating_add(int32_t a, int32_t b) noexcept {
    const int64_t s = static_cast<int64_t>(a) + static_cast<int64_t>(b);
    return static_cast<int32_t>(
        std::clamp<int64_t>(s, std::numeric_limits<int32_t>::min(), std::numeric_limits<int32_t>::max()));
}

inline int32_t saturating_sub(int32_t a, int32_t b) noexcept {
    const int64_t s = static_cast<int64_t>(a) - static_cast<int64_t>(b);
    return static_cast<int32_t>(
        std::clamp<int64_t>(s, std::numeric_limits<int32_t>::min(), std::numeric_limits<int32_t>::max()));
}

inline void hash_combine(uint64_t& seed, uint64_t val) noexcept {
    // SplitMix64-style mixing for deterministic cache-invalidation keys.
    val += 0x9e3779b97f4a7c15ULL;
    val = (val ^ (val >> 30U)) * 0xbf58476d1ce4e5b9ULL;
    val = (val ^ (val >> 27U)) * 0x94d049bb133111ebULL;
    val = val ^ (val >> 31U);
    seed ^= val + 0x9e3779b97f4a7c15ULL + (seed << 6U) + (seed >> 2U);
}

inline void hash_float(uint64_t& seed, float f) noexcept {
    const float normalized = (f == 0.0F) ? 0.0F : f;
    hash_combine(seed, static_cast<uint64_t>(std::bit_cast<uint32_t>(normalized)));
}

inline std::string shader_preamble(bool desktop_gl) {
    if (desktop_gl) {
        return "#version 330 core\n";
    }
    return "#version 300 es\nprecision highp float;\n";
}

inline std::size_t surface_bytes(int32_t w, int32_t h, std::size_t bpp) noexcept {
    if (w <= 0 || h <= 0 || bpp == 0) {
        return 0;
    }
    return static_cast<std::size_t>(w) * static_cast<std::size_t>(h) * bpp;
}

inline bool rects_overlap_or_share_edge(const RectI& a, const RectI& b) noexcept {
    const int64_t ax0 = a.x;
    const int64_t ay0 = a.y;
    const int64_t ax1 = static_cast<int64_t>(a.x) + static_cast<int64_t>(a.w);
    const int64_t ay1 = static_cast<int64_t>(a.y) + static_cast<int64_t>(a.h);
    const int64_t bx0 = b.x;
    const int64_t by0 = b.y;
    const int64_t bx1 = static_cast<int64_t>(b.x) + static_cast<int64_t>(b.w);
    const int64_t by1 = static_cast<int64_t>(b.y) + static_cast<int64_t>(b.h);

    const bool x_overlap = ax0 < bx1 && ax1 > bx0;
    const bool y_overlap = ay0 < by1 && ay1 > by0;
    const bool x_touch = ax0 <= bx1 && ax1 >= bx0;
    const bool y_touch = ay0 <= by1 && ay1 >= by0;
    return (x_overlap && y_touch) || (y_overlap && x_touch);
}

inline RectI union_rect(const RectI& a, const RectI& b) noexcept {
    if (a.empty()) return b;
    if (b.empty()) return a;
    const int64_t x0 = std::min<int64_t>(a.x, b.x);
    const int64_t y0 = std::min<int64_t>(a.y, b.y);
    const int64_t x1 = std::max<int64_t>(static_cast<int64_t>(a.x) + a.w,
                                         static_cast<int64_t>(b.x) + b.w);
    const int64_t y1 = std::max<int64_t>(static_cast<int64_t>(a.y) + a.h,
                                         static_cast<int64_t>(b.y) + b.h);
    return RectI{
        .x = static_cast<int32_t>(x0),
        .y = static_cast<int32_t>(y0),
        .w = static_cast<int32_t>(x1 - x0),
        .h = static_cast<int32_t>(y1 - y0),
    };
}

std::pair<int32_t, int32_t> scanline_x_span(const std::vector<RectI>& rects,
                                            int32_t y,
                                            bool& found) noexcept {
    int32_t min_x = std::numeric_limits<int32_t>::max();
    int32_t max_x = std::numeric_limits<int32_t>::min();
    found = false;
    for (const RectI& r : rects) {
        if (y >= r.y && y < r.bottom()) {
            min_x = std::min(min_x, r.x);
            max_x = std::max(max_x, r.right());
            found = true;
        }
    }
    return {min_x, max_x};
}

std::pair<int32_t, int32_t> scanline_y_span(const std::vector<RectI>& rects,
                                            int32_t x,
                                            bool& found) noexcept {
    int32_t min_y = std::numeric_limits<int32_t>::max();
    int32_t max_y = std::numeric_limits<int32_t>::min();
    found = false;
    for (const RectI& r : rects) {
        if (x >= r.x && x < r.right()) {
            min_y = std::min(min_y, r.y);
            max_y = std::max(max_y, r.bottom());
            found = true;
        }
    }
    return {min_y, max_y};
}

TabFillets detect_bar_tab_fillets(const RegionCluster& cluster,
                                  const RectI& clip_bounds,
                                  float screen_rounding_px,
                                  uint8_t preferred_edge) noexcept {
    TabFillets tab{};
    tab.edge = (preferred_edge <= 3U) ? preferred_edge : 0U;

    const RectI& b = cluster.bbox;
    if (b.empty() || clip_bounds.empty()) {
        return tab;
    }

    const float max_r = std::max(0.0F, screen_rounding_px);
    const bool vert = tab.edge > 1U;
    const bool single_rect = (cluster.rects.size() == 1U);

    if (!vert) {
        const bool is_top = (tab.edge == 0U);
        const bool flush_lo = (b.x <= clip_bounds.x + 1);
        const bool flush_hi = (b.right() >= clip_bounds.right() - 1);

        if (!single_rect) {
            const int32_t wide_thresh = std::max<int32_t>(1, b.w * 45 / 100);
            int32_t body_inner = is_top ? b.y : b.bottom();
            bool has_wide = false;
            for (const RectI& r : cluster.rects) {
                if (r.w >= wide_thresh) {
                    if (is_top) {
                        body_inner = std::max(body_inner, r.bottom());
                    } else {
                        body_inner = std::min(body_inner, r.y);
                    }
                    has_wide = true;
                }
            }

            if (has_wide) {
                const int32_t raw_hang = is_top ? (b.bottom() - body_inner) : (body_inner - b.y);
                if (raw_hang > 0) {
                    const int32_t clamped_hang = std::min<int32_t>(
                        raw_hang, static_cast<int32_t>(std::lround(max_r)));
                    for (const RectI& r : cluster.rects) {
                        const bool reaches_tip = is_top ? (r.bottom() >= b.bottom() - 1)
                                                        : (r.y <= b.y + 1);
                        if (reaches_tip && r.w < wide_thresh) {
                            if (r.x <= b.x + 2) {
                                tab.hang_left = static_cast<float>(clamped_hang);
                            }
                            if (r.right() >= b.right() - 2) {
                                tab.hang_right = static_cast<float>(clamped_hang);
                            }
                        }
                    }
                }

                const int32_t body_h = is_top ? (body_inner - b.y) : (b.bottom() - body_inner);
                if (body_h >= 4) {
                    const int32_t sample_offset = std::clamp<int32_t>(
                        body_h - std::max<int32_t>(1, static_cast<int32_t>(std::lround(max_r * 0.85F))),
                        body_h / 2,
                        body_h - 1);
                    const int32_t sample_y = is_top ? (b.y + sample_offset) : (b.bottom() - 1 - sample_offset);
                    bool found = false;
                    const auto [bx0, bx1] = scanline_x_span(cluster.rects, sample_y, found);
                    if (found) {
                        const int32_t raw_fl = bx0 - b.x;
                        const int32_t raw_fr = b.right() - bx1;
                        if (raw_fl > 1 && !flush_lo) {
                            tab.flare_left = std::min(static_cast<float>(raw_fl), max_r);
                        }
                        if (raw_fr > 1 && !flush_hi) {
                            tab.flare_right = std::min(static_cast<float>(raw_fr), max_r);
                        }
                    }
                }
            }
        }

        const float hang = std::max(tab.hang_left, tab.hang_right);
        const float body_w = std::max(1.0F, static_cast<float>(b.w) - tab.flare_left - tab.flare_right);
        const float body_h = std::max(1.0F, static_cast<float>(b.h) - hang);
        const float corner_r = std::min(max_r, std::min(body_w, body_h) * 0.5F);
        const float lo_r = flush_lo ? 0.0F : corner_r;
        const float hi_r = flush_hi ? 0.0F : corner_r;
        if (is_top) {
            tab.radii = {0.0F, 0.0F, hi_r, lo_r};
        } else {
            tab.radii = {lo_r, hi_r, 0.0F, 0.0F};
        }
    } else {
        const bool is_left = (tab.edge == 2U);
        const bool flush_lo = (b.y <= clip_bounds.y + 1);
        const bool flush_hi = (b.bottom() >= clip_bounds.bottom() - 1);

        if (!single_rect) {
            const int32_t tall_thresh = std::max<int32_t>(1, b.h * 45 / 100);
            int32_t body_inner = is_left ? b.x : b.right();
            bool has_tall = false;
            for (const RectI& r : cluster.rects) {
                if (r.h >= tall_thresh) {
                    if (is_left) {
                        body_inner = std::max(body_inner, r.right());
                    } else {
                        body_inner = std::min(body_inner, r.x);
                    }
                    has_tall = true;
                }
            }

            if (has_tall) {
                const int32_t raw_hang = is_left ? (b.right() - body_inner) : (body_inner - b.x);
                if (raw_hang > 0) {
                    const int32_t clamped_hang = std::min<int32_t>(
                        raw_hang, static_cast<int32_t>(std::lround(max_r)));
                    for (const RectI& r : cluster.rects) {
                        const bool reaches_tip = is_left ? (r.right() >= b.right() - 1)
                                                         : (r.x <= b.x + 1);
                        if (reaches_tip && r.h < tall_thresh) {
                            if (r.y <= b.y + 2) {
                                tab.hang_left = static_cast<float>(clamped_hang);
                            }
                            if (r.bottom() >= b.bottom() - 2) {
                                tab.hang_right = static_cast<float>(clamped_hang);
                            }
                        }
                    }
                }

                const int32_t body_w = is_left ? (body_inner - b.x) : (b.right() - body_inner);
                if (body_w >= 4) {
                    const int32_t sample_offset = std::clamp<int32_t>(
                        body_w - std::max<int32_t>(1, static_cast<int32_t>(std::lround(max_r * 0.85F))),
                        body_w / 2,
                        body_w - 1);
                    const int32_t sample_x = is_left ? (b.x + sample_offset) : (b.right() - 1 - sample_offset);
                    bool found = false;
                    const auto [by0, by1] = scanline_y_span(cluster.rects, sample_x, found);
                    if (found) {
                        const int32_t raw_fl = by0 - b.y;
                        const int32_t raw_fr = b.bottom() - by1;
                        if (raw_fl > 1 && !flush_lo) {
                            tab.flare_left = std::min(static_cast<float>(raw_fl), max_r);
                        }
                        if (raw_fr > 1 && !flush_hi) {
                            tab.flare_right = std::min(static_cast<float>(raw_fr), max_r);
                        }
                    }
                }
            }
        }

        const float hang = std::max(tab.hang_left, tab.hang_right);
        const float body_w = std::max(1.0F, static_cast<float>(b.w) - hang);
        const float body_h = std::max(1.0F, static_cast<float>(b.h) - tab.flare_left - tab.flare_right);
        const float corner_r = std::min(max_r, std::min(body_w, body_h) * 0.5F);
        const float lo_r = flush_lo ? 0.0F : corner_r;
        const float hi_r = flush_hi ? 0.0F : corner_r;
        if (is_left) {
            tab.radii = {0.0F, lo_r, hi_r, 0.0F};
        } else {
            tab.radii = {lo_r, 0.0F, 0.0F, hi_r};
        }
    }

    return tab;
}

GlassConfig make_liquid_lens_base(GlassPreset preset, bool dark_mode) noexcept {
    GlassConfig cfg{};
    cfg.material = GlassMaterial::Clear;
    cfg.preset = preset;
    cfg.optics_model = OpticsModel::LiquidLens;
    cfg.ior_air = 1.00F;
    cfg.ior_glass = 1.50F;
    cfg.ior_r = 1.42F;
    cfg.ior_g = 1.50F;
    cfg.ior_b = 1.58F;
    cfg.refraction_margin = kDefaultRefractionMarginPx;
    cfg.blur_radius = 1.35F;
    cfg.blur_passes = 2;
    cfg.dark_mode = dark_mode;
    cfg.liquid_rim_width = 18.0F;
    cfg.liquid_pull = 32.0F;
    cfg.liquid_split = 0.08F;
    cfg.liquid_haze = 2.0F;
    cfg.liquid_vividness = 1.35F;
    cfg.liquid_sheen = 0.78F;
    cfg.bevel_width = cfg.liquid_rim_width;
    cfg.slab_thickness = cfg.liquid_pull;
    cfg.light_dir_x = -0.6F;
    cfg.light_dir_y = -0.8F;
    cfg.wash_rgb = dark_mode ? std::array<float, 3>{0.08F, 0.075F, 0.08F}
                             : std::array<float, 3>{0.96F, 0.96F, 0.97F};
    cfg.wash_alpha = 0.04F;
    cfg.tint_rgb = cfg.wash_rgb;
    cfg.tint_strength = 0.08F;
    return cfg;
}

} // namespace

bool RectI::intersects(const RectI& other) const noexcept {
    if (empty() || other.empty()) {
        return false;
    }
    const int64_t ax0 = x;
    const int64_t ay0 = y;
    const int64_t ax1 = static_cast<int64_t>(x) + static_cast<int64_t>(w);
    const int64_t ay1 = static_cast<int64_t>(y) + static_cast<int64_t>(h);
    const int64_t bx0 = other.x;
    const int64_t by0 = other.y;
    const int64_t bx1 = static_cast<int64_t>(other.x) + static_cast<int64_t>(other.w);
    const int64_t by1 = static_cast<int64_t>(other.y) + static_cast<int64_t>(other.h);
    return ax0 < bx1 && ax1 > bx0 && ay0 < by1 && ay1 > by0;
}

RectI RectI::intersection(const RectI& other) const noexcept {
    if (empty() || other.empty()) {
        return {};
    }
    const int64_t x0 = std::max<int64_t>(x, other.x);
    const int64_t y0 = std::max<int64_t>(y, other.y);
    const int64_t x1 = std::min<int64_t>(static_cast<int64_t>(x) + w, static_cast<int64_t>(other.x) + other.w);
    const int64_t y1 = std::min<int64_t>(static_cast<int64_t>(y) + h, static_cast<int64_t>(other.y) + other.h);
    if (x1 <= x0 || y1 <= y0) {
        return {};
    }
    return RectI{
        .x = static_cast<int32_t>(x0),
        .y = static_cast<int32_t>(y0),
        .w = static_cast<int32_t>(x1 - x0),
        .h = static_cast<int32_t>(y1 - y0),
    };
}

RectI RectI::expand(int32_t margin) const noexcept {
    if (empty()) {
        return {};
    }
    const int32_t m = std::max<int32_t>(0, margin);
    const int32_t x0 = saturating_sub(x, m);
    const int32_t y0 = saturating_sub(y, m);
    const int32_t x1 = saturating_add(saturating_add(x, w), m);
    const int32_t y1 = saturating_add(saturating_add(y, h), m);
    return RectI{
        .x = x0,
        .y = y0,
        .w = std::max<int32_t>(0, saturating_sub(x1, x0)),
        .h = std::max<int32_t>(0, saturating_sub(y1, y0)),
    };
}

RectI RectI::clamp_to(int32_t max_w, int32_t max_h) const noexcept {
    if (empty() || max_w <= 0 || max_h <= 0) {
        return {};
    }
    return intersection(RectI{0, 0, max_w, max_h});
}

GlassMaterial material_from_string(std::string_view name) noexcept {
    if (name == "regular" || name == "REGULAR") {
        return GlassMaterial::Regular;
    }
    if (name == "tinted" || name == "TINTED") {
        return GlassMaterial::Tinted;
    }
    return GlassMaterial::Clear;
}

const char* material_to_string(GlassMaterial mat) noexcept {
    switch (mat) {
        case GlassMaterial::Regular:
            return "regular";
        case GlassMaterial::Clear:
            return "clear";
        case GlassMaterial::Tinted:
            return "tinted";
    }
    return "clear";
}

GlassPreset preset_from_namespace(std::string_view ns) noexcept {
    if (ns == "hyprlithic-dock" || ns == "hyprlithic-dock-popup") {
        return GlassPreset::Dock;
    }
    if (ns == "hyprlithic-bar") return GlassPreset::ShellBar;
    if (ns == "hyprlithic-popup") return GlassPreset::ShellPopup;
    if (ns == "hyprlithic-sidebar") return GlassPreset::ShellSidebar;
    if (ns == "hyprlithic-overview") return GlassPreset::ShellOverview;
    if (ns == "hyprlithic-osd") return GlassPreset::ShellOsd;
    if (ns == "hyprlithic-session") return GlassPreset::ShellSession;
    if (ns == "hyprlithic-lock") return GlassPreset::ShellLock;
    if (ns == "hyprlithic-overlay") return GlassPreset::ShellOverlay;
    if (ns == "hyprlithic-region") return GlassPreset::ShellRegion;
    if (ns == "hyprlithic-osk") return GlassPreset::ShellOsk;
    if (ns == "hyprlithic-bg-widget") return GlassPreset::ShellBgWidget;
    return GlassPreset::Dock;
}

const char* preset_to_string(GlassPreset preset) noexcept {
    switch (preset) {
        case GlassPreset::Dock: return "dock";
        case GlassPreset::ShellBar: return "bar";
        case GlassPreset::ShellPopup: return "popup";
        case GlassPreset::ShellSidebar: return "sidebar";
        case GlassPreset::ShellOverview: return "overview";
        case GlassPreset::ShellOsd: return "osd";
        case GlassPreset::ShellSession: return "session";
        case GlassPreset::ShellLock: return "lock";
        case GlassPreset::ShellOverlay: return "overlay";
        case GlassPreset::ShellRegion: return "region";
        case GlassPreset::ShellOsk: return "osk";
        case GlassPreset::ShellBgWidget: return "bg-widget";
    }
    return "dock";
}

std::string_view namespace_for_preset(GlassPreset preset) noexcept {
    switch (preset) {
        case GlassPreset::Dock: return "hyprlithic-dock";
        case GlassPreset::ShellBar: return "hyprlithic-bar";
        case GlassPreset::ShellPopup: return "hyprlithic-popup";
        case GlassPreset::ShellSidebar: return "hyprlithic-sidebar";
        case GlassPreset::ShellOverview: return "hyprlithic-overview";
        case GlassPreset::ShellOsd: return "hyprlithic-osd";
        case GlassPreset::ShellSession: return "hyprlithic-session";
        case GlassPreset::ShellLock: return "hyprlithic-lock";
        case GlassPreset::ShellOverlay: return "hyprlithic-overlay";
        case GlassPreset::ShellRegion: return "hyprlithic-region";
        case GlassPreset::ShellOsk: return "hyprlithic-osk";
        case GlassPreset::ShellBgWidget: return "hyprlithic-bg-widget";
    }
    return "hyprlithic-dock";
}

bool is_dock_namespace(std::string_view ns) noexcept {
    return ns == "hyprlithic-dock" || ns == "hyprlithic-dock-popup";
}

bool is_shell_namespace(std::string_view ns) noexcept {
    return ns == "hyprlithic-bar" ||
           ns == "hyprlithic-popup" ||
           ns == "hyprlithic-sidebar" ||
           ns == "hyprlithic-overview" ||
           ns == "hyprlithic-osd" ||
           ns == "hyprlithic-session" ||
           ns == "hyprlithic-lock" ||
           ns == "hyprlithic-overlay" ||
           ns == "hyprlithic-region" ||
           ns == "hyprlithic-osk" ||
           ns == "hyprlithic-bg-widget";
}

bool is_target_namespace(std::string_view ns) noexcept {
    return is_dock_namespace(ns) || is_shell_namespace(ns);
}

GlassConfig preset_for_namespace(std::string_view ns, bool dark_mode) noexcept {
    const GlassPreset preset = preset_from_namespace(ns);
    if (preset == GlassPreset::Dock) {
        // Keep hyprlithic-dock and hyprlithic-dock-popup exact optical preset untouched.
        GlassConfig dock{};
        dock.dark_mode = dark_mode;
        return dock;
    }

    GlassConfig cfg = make_liquid_lens_base(preset, dark_mode);
    switch (preset) {
        case GlassPreset::ShellBar:
            cfg.corner_radius = kDefaultScreenRoundingPx;
            cfg.wash_alpha = 0.04F;
            cfg.blur_passes = 2;
            break;
        case GlassPreset::ShellPopup:
            cfg.corner_radius = 28.0F; // Appearance.rounding.large (23) + 5
            cfg.wash_alpha = 0.08F;    // StyledPopup WindowGlass tintStrength
            cfg.blur_passes = 2;
            break;
        case GlassPreset::ShellSidebar:
            cfg.corner_radius = kDefaultScreenRoundingPx;
            cfg.liquid_haze = 2.5F;
            cfg.wash_alpha = 0.08F;
            cfg.blur_passes = 3;
            break;
        case GlassPreset::ShellOverview:
            cfg.corner_radius = kDefaultScreenRoundingPx;
            cfg.liquid_haze = 3.0F;
            cfg.wash_alpha = 0.08F;
            cfg.blur_passes = 3;
            break;
        case GlassPreset::ShellOsd:
            cfg.corner_radius = 18.0F; // Appearance.rounding.windowRounding
            cfg.liquid_rim_width = 16.0F;
            cfg.liquid_pull = 28.0F;
            cfg.bevel_width = cfg.liquid_rim_width;
            cfg.slab_thickness = cfg.liquid_pull;
            cfg.wash_alpha = 0.08F;
            cfg.blur_passes = 2;
            break;
        case GlassPreset::ShellSession:
            cfg.corner_radius = 0.0F;
            cfg.liquid_pull = 24.0F;
            cfg.liquid_split = 0.06F;
            cfg.liquid_haze = 4.0F;
            cfg.liquid_vividness = 1.25F;
            cfg.liquid_sheen = 0.65F;
            cfg.slab_thickness = cfg.liquid_pull;
            cfg.wash_alpha = 0.18F;
            cfg.blur_passes = 3;
            break;
        case GlassPreset::ShellLock:
            cfg.corner_radius = 0.0F;
            cfg.liquid_pull = 24.0F;
            cfg.liquid_split = 0.06F;
            cfg.liquid_haze = 4.0F;
            cfg.liquid_vividness = 1.25F;
            cfg.liquid_sheen = 0.65F;
            cfg.slab_thickness = cfg.liquid_pull;
            cfg.wash_alpha = 0.18F;
            cfg.blur_passes = 3;
            break;
        case GlassPreset::ShellOverlay:
            cfg.corner_radius = kDefaultScreenRoundingPx;
            cfg.liquid_haze = 2.5F;
            cfg.wash_alpha = 0.08F;
            cfg.blur_passes = 3;
            break;
        case GlassPreset::ShellRegion:
            cfg.corner_radius = 12.0F; // Appearance.rounding.small
            cfg.liquid_rim_width = 14.0F;
            cfg.liquid_pull = 24.0F;
            cfg.liquid_split = 0.07F;
            cfg.liquid_sheen = 0.72F;
            cfg.bevel_width = cfg.liquid_rim_width;
            cfg.slab_thickness = cfg.liquid_pull;
            cfg.wash_alpha = 0.06F;
            cfg.blur_passes = 2;
            break;
        case GlassPreset::ShellOsk:
            cfg.corner_radius = 20.0F;
            cfg.liquid_pull = 28.0F;
            cfg.liquid_haze = 2.5F;
            cfg.slab_thickness = cfg.liquid_pull;
            cfg.wash_alpha = 0.08F;
            cfg.blur_passes = 2;
            break;
        case GlassPreset::ShellBgWidget:
            cfg.corner_radius = 30.0F; // FrostedGlass cardRadius default
            cfg.wash_alpha = 0.04F;
            cfg.blur_passes = 2;
            break;
        case GlassPreset::Dock:
            break;
    }
    return cfg;
}

uint64_t GlassConfig::config_hash() const noexcept {
    uint64_t h = 0x517cc1b727220a95ULL;
    hash_combine(h, static_cast<uint64_t>(material));
    hash_combine(h, static_cast<uint64_t>(preset));
    hash_combine(h, static_cast<uint64_t>(optics_model));
    hash_float(h, ior_air);
    hash_float(h, ior_glass);
    hash_float(h, ior_r);
    hash_float(h, ior_g);
    hash_float(h, ior_b);
    hash_float(h, bevel_width);
    hash_float(h, slab_thickness);
    hash_float(h, corner_radius);
    hash_float(h, corner_power);
    hash_combine(h, static_cast<uint64_t>(static_cast<uint32_t>(refraction_margin)));
    hash_float(h, blur_radius);
    hash_combine(h, static_cast<uint64_t>(blur_passes));
    hash_combine(h, dark_mode ? 1ULL : 0ULL);
    hash_combine(h, increase_contrast ? 1ULL : 0ULL);
    hash_combine(h, clear_dim_floor_enabled ? 1ULL : 0ULL);
    hash_float(h, clear_dim_floor);
    hash_float(h, dark_luma_a);
    hash_float(h, dark_luma_b);
    hash_float(h, dark_luma_c);
    hash_float(h, highlight_angle_pos_deg);
    hash_float(h, highlight_angle_neg_deg);
    hash_float(h, highlight_intensity);
    hash_float(h, vibrant_saturation);
    hash_float(h, tint_rgb[0]);
    hash_float(h, tint_rgb[1]);
    hash_float(h, tint_rgb[2]);
    hash_float(h, tint_strength);
    hash_float(h, liquid_rim_width);
    hash_float(h, liquid_pull);
    hash_float(h, liquid_split);
    hash_float(h, liquid_haze);
    hash_float(h, liquid_vividness);
    hash_float(h, liquid_sheen);
    hash_float(h, wash_rgb[0]);
    hash_float(h, wash_rgb[1]);
    hash_float(h, wash_rgb[2]);
    hash_float(h, wash_alpha);
    hash_float(h, light_dir_x);
    hash_float(h, light_dir_y);
    return h;
}

uint64_t hash_region_rects(const std::vector<RectI>& rects) noexcept {
    std::vector<RectI> sorted = rects;
    std::sort(sorted.begin(), sorted.end(), [](const RectI& a, const RectI& b) {
        if (a.y != b.y) return a.y < b.y;
        if (a.x != b.x) return a.x < b.x;
        if (a.w != b.w) return a.w < b.w;
        return a.h < b.h;
    });
    uint64_t h = 0x9e3779b97f4a7c15ULL;
    hash_combine(h, static_cast<uint64_t>(sorted.size()));
    for (const RectI& r : sorted) {
        hash_combine(h, static_cast<uint64_t>(static_cast<uint32_t>(r.x)));
        hash_combine(h, static_cast<uint64_t>(static_cast<uint32_t>(r.y)));
        hash_combine(h, static_cast<uint64_t>(static_cast<uint32_t>(r.w)));
        hash_combine(h, static_cast<uint64_t>(static_cast<uint32_t>(r.h)));
    }
    return h;
}

std::vector<RegionCluster> decompose_blur_region(const std::vector<RectI>& raw_rects,
                                                 const RectI& clip_bounds,
                                                 GlassPreset preset,
                                                 float screen_rounding_px,
                                                 uint8_t preferred_edge) {
    if (raw_rects.empty() || clip_bounds.empty()) {
        return {};
    }

    std::vector<RectI> clipped;
    clipped.reserve(raw_rects.size());
    for (const RectI& r : raw_rects) {
        const RectI c = r.intersection(clip_bounds);
        if (!c.empty()) {
            clipped.push_back(c);
        }
    }
    if (clipped.empty()) {
        return {};
    }

    const std::size_t n = clipped.size();
    std::vector<std::size_t> parent(n);
    std::iota(parent.begin(), parent.end(), 0U);

    auto find_root = [&](std::size_t i) noexcept {
        while (parent[i] != i) {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        return i;
    };

    auto unite = [&](std::size_t a, std::size_t b) noexcept {
        const std::size_t ra = find_root(a);
        const std::size_t rb = find_root(b);
        if (ra != rb) {
            parent[rb] = ra;
        }
    };

    for (std::size_t i = 0; i < n; ++i) {
        for (std::size_t j = i + 1U; j < n; ++j) {
            if (rects_overlap_or_share_edge(clipped[i], clipped[j])) {
                unite(i, j);
            }
        }
    }

    std::vector<std::size_t> root_to_cluster(n, n);
    std::vector<RegionCluster> clusters;
    for (std::size_t i = 0; i < n; ++i) {
        const std::size_t root = find_root(i);
        if (root_to_cluster[root] == n) {
            root_to_cluster[root] = clusters.size();
            clusters.push_back(RegionCluster{});
        }
        RegionCluster& c = clusters[root_to_cluster[root]];
        c.bbox = union_rect(c.bbox, clipped[i]);
        c.rects.push_back(clipped[i]);
    }

    std::sort(clusters.begin(), clusters.end(), [](const RegionCluster& a, const RegionCluster& b) {
        if (a.bbox.y != b.bbox.y) return a.bbox.y < b.bbox.y;
        return a.bbox.x < b.bbox.x;
    });

    const float default_r = preset_for_namespace(namespace_for_preset(preset), true).corner_radius;
    for (RegionCluster& c : clusters) {
        if (preset == GlassPreset::ShellBar) {
            c.tab = detect_bar_tab_fillets(c, clip_bounds, screen_rounding_px, preferred_edge);
        } else {
            const float r = std::min(default_r,
                                     std::min(static_cast<float>(c.bbox.w),
                                              static_cast<float>(c.bbox.h)) * 0.5F);
            c.tab.edge = (preferred_edge <= 3U) ? preferred_edge : 0U;
            c.tab.radii = {r, r, r, r};
        }
        c.mask_hash = hash_region_rects(c.rects);
    }

    return clusters;
}

float smootherstep(float x) noexcept {
    const float t = std::clamp(x, 0.0F, 1.0F);
    return t * t * t * (t * (t * 6.0F - 15.0F) + 10.0F);
}

float sd_squircle_rect(float px, float py, float half_w, float half_h,
                       float radius, float corner_power) noexcept {
    const float r = std::min(radius, std::min(half_w, half_h));
    const float qx = std::fabs(px) - half_w + r;
    const float qy = std::fabs(py) - half_h + r;
    const float mx = std::max(qx, 0.0F);
    const float my = std::max(qy, 0.0F);
    const float p = std::max(corner_power, 1.0F);
    const float outer = std::pow(std::pow(mx, p) + std::pow(my, p), 1.0F / p);
    const float inner = std::min(std::max(qx, qy), 0.0F);
    return outer + inner - r;
}

float profile_convex_squircle(float x) noexcept {
    const float t = 1.0F - std::clamp(x, 0.0F, 1.0F);
    const float t2 = t * t;
    return std::pow(std::max(1.0F - t2 * t2, 0.0F), 0.25F);
}

float profile_lip(float x) noexcept {
    const float sq = profile_convex_squircle(x);
    const float s = smootherstep(x);
    return sq * (1.0F - s) + (1.0F - sq) * s;
}

float snell_displacement(float height, float slope, float thickness,
                         float bezel_width, float ior) noexcept {
    const float safe_ior = std::max(ior, 1.0F);
    const float theta1 = std::atan((thickness / std::max(bezel_width, 1e-4F)) * slope);
    const float sin_t2 = std::clamp(std::sin(theta1) / safe_ior, -1.0F, 1.0F);
    const float theta2 = std::asin(sin_t2);
    return thickness * height * std::tan(theta1 - theta2);
}

float eval_dark_backdrop_luma_curve(float luma, const GlassConfig& cfg) noexcept {
    const float l = std::clamp(luma, 0.0F, 1.0F);
    const float v = cfg.dark_luma_a * l * l + cfg.dark_luma_b * l + cfg.dark_luma_c;
    return std::clamp(v, 0.0F, 1.0F);
}

float liquid_dome_slope(float u) noexcept {
    const float v = 1.0F - std::clamp(u, 0.0F, 1.0F);
    return std::min(v / std::max(std::sqrt(std::max(1.0F - v * v, 0.0F)), 0.12F), 5.0F);
}

float liquid_bend_ray_magnitude(float slope, float ior, float travel) noexcept {
    const float safe_ior = std::max(ior, 1.001F);
    const float nlen = std::sqrt(slope * slope + 1.0F);
    const float nx = slope / nlen;
    const float nz = 1.0F / nlen;
    const float eta = 1.0F / safe_ior;
    // GLSL refract(I=(0,0,-1), N=(nx,0,nz), eta): dot(N, I) = -nz.
    const float ndoti = -nz;
    const float k = 1.0F - eta * eta * (1.0F - ndoti * ndoti);
    if (k < 0.0F) {
        return 0.0F;
    }
    const float factor = eta * ndoti + std::sqrt(k);
    const float rx = -factor * nx;
    const float rz = -eta - factor * nz;
    return std::fabs(rx / std::max(-rz, 0.25F)) * travel;
}

float liquid_adaptive_wash_alpha(float bg_luma, bool dark_mode,
                                 float base_wash_alpha, const GlassConfig& cfg) noexcept {
    const float l = std::clamp(bg_luma, 0.0F, 1.0F);
    const float base = std::clamp(base_wash_alpha, 0.0F, 1.0F);
    if (dark_mode) {
        const float dark_adapt = std::clamp(
            cfg.dark_luma_a * l * l + cfg.dark_luma_b * l + cfg.dark_luma_c,
            0.0F, 0.55F);
        return std::max(base, dark_adapt * 0.45F);
    }
    const float light_adapt = 0.18F * (1.0F - l) + 0.08F * l;
    return std::max(base, light_adapt * 0.45F);
}

DamageGate::DamageGate(int32_t default_margin_px) noexcept
    : default_margin_px_(std::max<int32_t>(0, default_margin_px)),
      last_margin_(std::max<int32_t>(0, default_margin_px)) {}

DamageGate::Decision DamageGate::evaluate(const RectI& glass_bbox,
                                          const std::vector<RectI>& damage_rects,
                                          int32_t refraction_margin_px,
                                          uint64_t config_hash,
                                          uint64_t monitor_id,
                                          int32_t monitor_w,
                                          int32_t monitor_h) const noexcept {
    const int32_t margin = std::max<int32_t>(0, refraction_margin_px);
    const RectI clamped_glass = glass_bbox.clamp_to(monitor_w, monitor_h);
    if (clamped_glass.empty()) {
        return Decision{};
    }

    const RectI capture_bbox = clamped_glass.expand(margin).clamp_to(monitor_w, monitor_h);
    const bool state_changed = !valid_ ||
                               clamped_glass != last_bbox_ ||
                               margin != last_margin_ ||
                               config_hash != last_config_hash_ ||
                               monitor_id != last_monitor_id_;

    bool margin_damaged = false;
    bool glass_damaged = false;
    for (const RectI& rect : damage_rects) {
        if (!margin_damaged && rect.intersects(capture_bbox)) {
            margin_damaged = true;
        }
        if (!glass_damaged && rect.intersects(clamped_glass)) {
            glass_damaged = true;
        }
        if (margin_damaged && glass_damaged) {
            break;
        }
    }

    const bool resample = state_changed || margin_damaged;
    const bool composite = resample || glass_damaged;
    return Decision{
        .resample_blur = resample,
        .composite_glass = composite,
        .glass_bbox = clamped_glass,
        .capture_bbox = capture_bbox,
    };
}

void DamageGate::commit(const RectI& glass_bbox,
                        int32_t refraction_margin_px,
                        uint64_t config_hash,
                        uint64_t monitor_id) noexcept {
    if (glass_bbox.empty()) {
        invalidate();
        return;
    }
    last_bbox_ = glass_bbox;
    last_margin_ = std::max<int32_t>(0, refraction_margin_px);
    last_config_hash_ = config_hash;
    last_monitor_id_ = monitor_id;
    valid_ = true;
}

void DamageGate::invalidate() noexcept {
    valid_ = false;
    last_bbox_ = {};
}

DualKawasePlan DualKawasePlan::build(const RectI& glass_bbox,
                                     int32_t refraction_margin_px,
                                     uint32_t passes,
                                     int32_t monitor_w,
                                     int32_t monitor_h,
                                     std::size_t bytes_per_pixel,
                                     std::size_t max_vram_bytes) {
    DualKawasePlan plan{};
    plan.monitor_w = monitor_w;
    plan.monitor_h = monitor_h;
    plan.bytes_per_pixel = std::max<std::size_t>(1U, bytes_per_pixel);

    const RectI clamped_glass = glass_bbox.clamp_to(monitor_w, monitor_h);
    if (clamped_glass.empty() || max_vram_bytes == 0U) {
        return plan;
    }

    const int32_t margin = std::max<int32_t>(0, refraction_margin_px);
    plan.capture_bbox = clamped_glass.expand(margin).clamp_to(monitor_w, monitor_h);
    if (plan.capture_bbox.empty()) {
        return plan;
    }

    const uint32_t clamped_passes = std::clamp<uint32_t>(passes, 1U, 4U);
    auto fill_pyramid = [&](uint32_t start_shift) {
        plan.levels.clear();
        plan.pyramid_bytes = 0;
        int32_t lw = plan.capture_bbox.w;
        int32_t lh = plan.capture_bbox.h;
        for (uint32_t s = 0; s < start_shift; ++s) {
            lw = std::max<int32_t>(1, (lw + 1) / 2);
            lh = std::max<int32_t>(1, (lh + 1) / 2);
        }
        plan.levels.reserve(clamped_passes);
        for (uint32_t i = 0; i < clamped_passes; ++i) {
            const std::size_t b = surface_bytes(lw, lh, plan.bytes_per_pixel);
            plan.levels.push_back(Level{.width = lw, .height = lh, .bytes = b});
            plan.pyramid_bytes += b;
            lw = std::max<int32_t>(1, (lw + 1) / 2);
            lh = std::max<int32_t>(1, (lh + 1) / 2);
        }
    };

    // Start pyramid at 1/2 resolution (shift = 1), matching existing dock behavior verbatim.
    fill_pyramid(1U);

    const std::size_t full_bytes =
        surface_bytes(plan.capture_bbox.w, plan.capture_bbox.h, plan.bytes_per_pixel);
    if (full_bytes + plan.pyramid_bytes <= max_vram_bytes) {
        plan.has_full_res_source = true;
        plan.full_res_source = Level{
            .width = plan.capture_bbox.w,
            .height = plan.capture_bbox.h,
            .bytes = full_bytes,
        };
        plan.total_vram_bytes = full_bytes + plan.pyramid_bytes;
        return plan;
    }

    if (plan.pyramid_bytes <= max_vram_bytes) {
        plan.has_full_res_source = false;
        plan.full_res_source = {};
        plan.total_vram_bytes = plan.pyramid_bytes;
        return plan;
    }

    // Large / fullscreen surfaces (e.g. lock/session) step down the pyramid base level
    // so aggregate per-monitor VRAM never exceeds the strict 1 MiB budget.
    for (uint32_t shift = 2U; shift <= 8U; ++shift) {
        fill_pyramid(shift);
        if (plan.pyramid_bytes <= max_vram_bytes) {
            plan.has_full_res_source = false;
            plan.full_res_source = {};
            plan.total_vram_bytes = plan.pyramid_bytes;
            return plan;
        }
    }

    plan.levels.clear();
    plan.pyramid_bytes = 0;
    plan.total_vram_bytes = 0;
    return plan;
}

std::string build_fullscreen_vertex_shader(bool desktop_gl) {
    std::ostringstream oss;
    oss << shader_preamble(desktop_gl) << R"(
out vec2 v_uv;
void main() {
    vec2 pos = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
    v_uv = pos;
    gl_Position = vec4(pos * 2.0 - 1.0, 0.0, 1.0);
}
)";
    return oss.str();
}

std::string build_quad_vertex_shader(bool desktop_gl) {
    std::ostringstream oss;
    oss << shader_preamble(desktop_gl) << R"(
uniform vec4 u_quad_rect; // (x, y, w, h) in framebuffer pixels
uniform vec2 u_fb_size;   // (fb_w, fb_h) in framebuffer pixels

out vec2 v_fb_px;

void main() {
    const vec2 corners[4] = vec2[4](
        vec2(0.0, 0.0),
        vec2(1.0, 0.0),
        vec2(0.0, 1.0),
        vec2(1.0, 1.0)
    );
    vec2 c = corners[gl_VertexID];
    vec2 px = u_quad_rect.xy + c * u_quad_rect.zw;
    v_fb_px = px;
    vec2 ndc = (px / max(u_fb_size, vec2(1.0))) * 2.0 - 1.0;
    gl_Position = vec4(ndc, 0.0, 1.0);
}
)";
    return oss.str();
}

std::string build_copy_fragment_shader(bool desktop_gl) {
    std::ostringstream oss;
    oss << shader_preamble(desktop_gl) << R"(
uniform sampler2D u_tex;
uniform vec4 u_capture_rect; // (x, y, w, h) in source framebuffer pixels
uniform vec2 u_src_size;     // (src_w, src_h) in source framebuffer pixels

in vec2 v_uv;
out vec4 frag_color;

void main() {
    vec2 src_px = u_capture_rect.xy + v_uv * u_capture_rect.zw;
    vec2 uv = clamp(src_px / max(u_src_size, vec2(1.0)), vec2(0.0), vec2(1.0));
    frag_color = texture(u_tex, uv);
}
)";
    return oss.str();
}

std::string build_kawase_downsample_shader(bool desktop_gl) {
    std::ostringstream oss;
    oss << shader_preamble(desktop_gl) << R"(
uniform sampler2D u_tex;
uniform vec2 u_halfpixel;
uniform float u_radius;
uniform vec4 u_src_uv_bounds; // (u0, v0, u1, v1) inside source texture

in vec2 v_uv;
out vec4 frag_color;

vec4 sample_clamped(vec2 uv) {
    return texture(u_tex, clamp(uv, u_src_uv_bounds.xy, u_src_uv_bounds.zw));
}

void main() {
    vec2 uv = mix(u_src_uv_bounds.xy, u_src_uv_bounds.zw, v_uv);
    vec2 d = u_halfpixel * u_radius;
    vec4 sum = sample_clamped(uv) * 4.0;
    sum += sample_clamped(uv - d);
    sum += sample_clamped(uv + d);
    sum += sample_clamped(uv + vec2(d.x, -d.y));
    sum += sample_clamped(uv - vec2(d.x, -d.y));
    frag_color = sum * 0.125;
}
)";
    return oss.str();
}

std::string build_kawase_upsample_shader(bool desktop_gl) {
    std::ostringstream oss;
    oss << shader_preamble(desktop_gl) << R"(
uniform sampler2D u_tex;
uniform vec2 u_halfpixel;
uniform float u_radius;

in vec2 v_uv;
out vec4 frag_color;

void main() {
    vec2 uv = v_uv;
    vec2 d = u_halfpixel * u_radius;
    vec4 sum = texture(u_tex, clamp(uv + vec2(-d.x * 2.0, 0.0), vec2(0.0), vec2(1.0)));
    sum += texture(u_tex, clamp(uv + vec2(-d.x,  d.y), vec2(0.0), vec2(1.0))) * 2.0;
    sum += texture(u_tex, clamp(uv + vec2(0.0,   d.y * 2.0), vec2(0.0), vec2(1.0)));
    sum += texture(u_tex, clamp(uv + vec2( d.x,  d.y), vec2(0.0), vec2(1.0))) * 2.0;
    sum += texture(u_tex, clamp(uv + vec2( d.x * 2.0, 0.0), vec2(0.0), vec2(1.0)));
    sum += texture(u_tex, clamp(uv + vec2( d.x, -d.y), vec2(0.0), vec2(1.0))) * 2.0;
    sum += texture(u_tex, clamp(uv + vec2(0.0,  -d.y * 2.0), vec2(0.0), vec2(1.0)));
    sum += texture(u_tex, clamp(uv + vec2(-d.x, -d.y), vec2(0.0), vec2(1.0))) * 2.0;
    frag_color = sum * (1.0 / 12.0);
}
)";
    return oss.str();
}

std::string build_liquid_lens_fragment_shader(bool desktop_gl) {
    std::ostringstream oss;
    oss << shader_preamble(desktop_gl) << R"(
// spec-bar.md liquidLens shader backed by clipped Dual Kawase mip pyramid.
uniform sampler2D u_blur_tex;
uniform sampler2D u_source_tex;
uniform sampler2D u_env_tex;

uniform vec4 u_glass_rect;        // (x, y, w, h) in framebuffer pixels
uniform vec4 u_capture_rect;      // (x, y, w, h) in framebuffer pixels
uniform vec4 u_radii;             // (tl, tr, br, bl) in framebuffer pixels
uniform vec4 u_wash;              // (rgb, a) smart contrast / tint wash
uniform vec4 u_lens_params;       // (rim_width, pull, split, haze)
uniform vec4 u_finish_params;     // (vividness, sheen, dark_mode, edge)
uniform vec4 u_flares_hangs;      // (flare_left, flare_right, hang_left, hang_right)
uniform vec3 u_dark_luma_curve;   // (a, b, c) adaptive dark face luma
uniform vec2 u_light_dir;         // (-0.6, -0.8) opposing rim light vector

in vec2 v_fb_px;
out vec4 frag_color;

const float GLASS_IOR = 1.5;

float roundedDist(vec2 p, vec2 half_, vec4 radii) {
    float r = p.x > 0.0 ? (p.y > 0.0 ? radii.z : radii.y) : (p.y > 0.0 ? radii.w : radii.x);
    r = min(r, min(half_.x, half_.y));
    vec2 q = abs(p) - half_ + r;
    return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}

float boxDist(vec2 p, vec2 half_) {
    vec2 q = abs(p) - half_;
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2(0.0)));
}

float filletDist(vec2 p, float s, vec2 center, vec2 boxCenter, vec2 boxHalf) {
    return max(boxDist(p - boxCenter, boxHalf), -(length(p - center) - s));
}

float shapeDist(vec2 p) {
    vec2 size = max(u_glass_rect.zw, vec2(1.0));
    vec2 flares = u_flares_hangs.xy;
    vec2 hangs = u_flares_hangs.zw;
    float edge = u_finish_params.w;

    vec2 q = p + size * 0.5;
    float hang = max(hangs.x, hangs.y);
    bool vert = edge > 1.5;
    float along = vert ? size.y : size.x;
    float depth = max((vert ? size.x : size.y) - hang, 1.0);

    float u = vert ? q.y : q.x;
    float v = edge < 0.5 ? q.y : edge < 1.5 ? size.y - q.y : edge < 2.5 ? q.x : size.x - q.x;

    vec2 lo = edge < 0.5 ? vec2(flares.x, 0.0)
        : edge < 1.5 ? vec2(flares.x, size.y - depth)
        : edge < 2.5 ? vec2(0.0, flares.x)
        : vec2(size.x - depth, flares.x);
    vec2 hi = edge < 0.5 ? vec2(along - flares.y, depth)
        : edge < 1.5 ? vec2(along - flares.y, size.y)
        : edge < 2.5 ? vec2(depth, along - flares.y)
        : vec2(size.x, along - flares.y);
    float d = roundedDist(q - (lo + hi) * 0.5, max((hi - lo) * 0.5, vec2(0.5)), u_radii);

    if (flares.x > 0.0) d = min(d, filletDist(vec2(u, v), flares.x, vec2(0.0, flares.x), vec2(flares.x, flares.x * 0.5), vec2(flares.x, flares.x * 0.5)));
    if (flares.y > 0.0) d = min(d, filletDist(vec2(along - u, v), flares.y, vec2(0.0, flares.y), vec2(flares.y, flares.y * 0.5), vec2(flares.y, flares.y * 0.5)));
    if (hangs.x > 0.0) d = min(d, filletDist(vec2(u, v - depth), hangs.x, vec2(hangs.x), vec2(hangs.x * 0.5, 0.0), vec2(hangs.x * 0.5, hangs.x)));
    if (hangs.y > 0.0) d = min(d, filletDist(vec2(along - u, v - depth), hangs.y, vec2(hangs.y), vec2(hangs.y * 0.5, 0.0), vec2(hangs.y * 0.5, hangs.y)));
    return d;
}

float domeSlope(float u) {
    float v = 1.0 - clamp(u, 0.0, 1.0);
    return min(v / max(sqrt(max(1.0 - v * v, 0.0)), 0.12), 5.0);
}

vec2 bendRay(vec2 outward, float slope, float ior, float travel) {
    vec3 normal = normalize(vec3(outward * slope, 1.0));
    vec3 ray = refract(vec3(0.0, 0.0, -1.0), normal, 1.0 / max(ior, 1.001));
    return ray.xy / max(-ray.z, 0.25) * travel;
}

vec3 backdropAt(vec2 fb_px, float blur_mix) {
    vec2 uv = clamp((fb_px - u_capture_rect.xy) / max(u_capture_rect.zw, vec2(1.0)), vec2(0.002), vec2(0.998));
    vec3 sharp_rgb = texture(u_source_tex, uv).rgb;
    vec3 blur_rgb = texture(u_blur_tex, uv).rgb;
    return mix(sharp_rgb, blur_rgb, blur_mix);
}

vec3 diffuseAt(vec2 fb_px, float blur_mix, float reach) {
    vec3 acc = backdropAt(fb_px, blur_mix) * 2.0;
    for (int i = 0; i < 6; ++i) {
        float a = 1.0471976 * float(i) + 0.3;
        acc += backdropAt(fb_px + vec2(cos(a), sin(a)) * reach, blur_mix);
    }
    return acc / 8.0;
}

void main() {
    vec2 size = max(u_glass_rect.zw, vec2(1.0));
    vec2 center = u_glass_rect.xy + size * 0.5;
    vec2 p = v_fb_px - center;

    float d = shapeDist(p);
    float cover = clamp(0.5 - d, 0.0, 1.0);
    if (cover <= 0.0) {
        discard;
    }

    float depth = max(-d, 0.0);
    vec2 e = vec2(0.8, 0.0);
    vec2 outward = vec2(
        shapeDist(p + e.xy) - shapeDist(p - e.xy),
        shapeDist(p + e.yx) - shapeDist(p - e.yx));
    outward = length(outward) > 1e-4 ? normalize(outward) : vec2(0.0, -1.0);

    float rimWidth = max(u_lens_params.x, 1.0);
    float pull = u_lens_params.y;
    float split = u_lens_params.z;
    float haze = max(u_lens_params.w, 1.0);
    float vividness = u_finish_params.x;
    float sheen = u_finish_params.y;
    float is_dark = step(0.5, u_finish_params.z);

    float u = clamp(depth / rimWidth, 0.0, 1.0);
    float slope = domeSlope(u);
    float fall = (1.0 - u) * (1.0 - u);

    float spreadK = split * (0.4 + 1.4 * fall);
    vec2 shiftG = bendRay(outward, slope, GLASS_IOR, pull);
    vec2 shiftR = bendRay(outward, slope, GLASS_IOR - spreadK, pull);
    vec2 shiftB = bendRay(outward, slope, GLASS_IOR + spreadK, pull);

    float blur_mix = clamp(log2(haze) / 3.0, 0.0, 1.0);
    float reach = haze * 0.6;
    vec3 col;
    col.r = diffuseAt(v_fb_px + shiftR, blur_mix, reach).r;
    col.g = diffuseAt(v_fb_px + shiftG, blur_mix, reach).g;
    col.b = diffuseAt(v_fb_px + shiftB, blur_mix, reach).b;

    float lum = dot(col, vec3(0.299, 0.587, 0.114));
    col = mix(vec3(lum), col, vividness);

    vec2 L = normalize(u_light_dir);
    float facing = dot(outward, L);
    float lit = pow(max(facing, 0.0), 1.6);
    float away = pow(max(-facing, 0.0), 2.2);

    float hair = exp(-depth / 1.0);
    float wide = exp(-depth / (rimWidth * 0.5));
    float rimLight = (hair * (0.2 + 0.75 * lit + 0.25 * away) + wide * 0.14 * lit) * sheen;

    float rimEnv = pow(1.0 - clamp(u, 0.0, 1.0), 2.0);
    vec2 env_uv = clamp((v_fb_px + outward * rimWidth * 1.2 - u_capture_rect.xy) / max(u_capture_rect.zw, vec2(1.0)), vec2(0.002), vec2(0.998));
    vec3 env = texture(u_env_tex, env_uv).rgb;
    col = mix(col, env * 1.1 + 0.03, clamp(rimEnv * 0.35 * (0.4 + 0.6 * lit), 0.0, 0.5));

    col *= 1.0 - 0.14 * wide * away;

    float top = 1.0 - smoothstep(0.0, size.y * 0.55, p.y + size.y * 0.5);
    col += vec3(0.03 * top * sheen);

    // Adaptive light/dark face luma wash matching spec-bar.md smart glass.
    float bg_luma = clamp(dot(col, vec3(0.2126, 0.7152, 0.0722)), 0.0, 1.0);
    float dark_adapt = clamp(
        u_dark_luma_curve.x * bg_luma * bg_luma +
        u_dark_luma_curve.y * bg_luma +
        u_dark_luma_curve.z,
        0.0, 0.55);
    float light_adapt = mix(0.18, 0.08, bg_luma);
    float wash_a = max(u_wash.a, mix(light_adapt, dark_adapt, is_dark) * 0.45);
    col = mix(col, u_wash.rgb, wash_a);
    col += vec3(rimLight);

    frag_color = vec4(clamp(col, 0.0, 1.0) * cover, cover);
}
)";
    return oss.str();
}

std::string build_glass_fragment_shader(const GlassConfig& cfg, bool desktop_gl) {
    if (cfg.optics_model == OpticsModel::LiquidLens) {
        return build_liquid_lens_fragment_shader(desktop_gl);
    }

    std::ostringstream oss;
    oss << shader_preamble(desktop_gl) << "\n";
    oss << kEmbeddedOpticsGlsl << "\n";
    oss << R"(
uniform sampler2D u_blur_tex;
uniform sampler2D u_source_tex;

uniform vec4 u_glass_rect;        // (x, y, w, h) in framebuffer pixels
uniform vec4 u_capture_rect;      // (x, y, w, h) in framebuffer pixels
uniform vec4 u_shape_params;      // (corner_radius, corner_power, bezel_width, slab_thickness)
uniform vec4 u_ior_params;        // (ior_r, ior_g, ior_b, glass_material: 0=regular,1=clear,2=tinted)
uniform vec4 u_style_params;      // (dark_mode, increase_contrast, clear_dim_floor_enabled, clear_dim_floor)
uniform vec3 u_dark_luma_curve;   // (a, b, c) quadratic dark backdrop-luma adaptation
uniform vec4 u_highlight_params;  // (angle_pos_rad, angle_neg_rad, intensity, vibrant_saturation)
uniform vec4 u_tint_params;       // (tint_r, tint_g, tint_b, tint_strength)

in vec2 v_fb_px;
out vec4 frag_color;

float hyprlithic_luma(vec3 rgb) {
    return dot(rgb, vec3(0.2126, 0.7152, 0.0722));
}

// Saturation-preserving vibrantColorMatrix transform for opposing rim highlights.
vec3 hyprlithic_vibrant_color_matrix(vec3 rgb, float saturation, float lift) {
    const vec3 lw = vec3(0.2126, 0.7152, 0.0722);
    float inv_s = 1.0 - saturation;
    mat3 m = mat3(
        inv_s * lw.r + saturation, inv_s * lw.r,              inv_s * lw.r,
        inv_s * lw.g,              inv_s * lw.g + saturation, inv_s * lw.g,
        inv_s * lw.b,              inv_s * lw.b,              inv_s * lw.b + saturation
    );
    return clamp(m * rgb + vec3(lift), 0.0, 1.0);
}

vec2 hyprlithic_px_to_cap_uv(vec2 fb_px) {
    vec2 uv = (fb_px - u_capture_rect.xy) / max(u_capture_rect.zw, vec2(1.0));
    return clamp(uv, vec2(0.0), vec2(1.0));
}

vec3 hyprlithic_sample_backdrop(vec2 fb_px, float blur_mix) {
    vec2 uv = hyprlithic_px_to_cap_uv(fb_px);
    vec3 blur_rgb = texture(u_blur_tex, uv).rgb;
    vec3 sharp_rgb = texture(u_source_tex, uv).rgb;
    return mix(sharp_rgb, blur_rgb, blur_mix);
}

void main() {
    vec2 half_size = max(u_glass_rect.zw * 0.5, vec2(1.0));
    vec2 center = u_glass_rect.xy + half_size;
    vec2 local = v_fb_px - center;

    float radius = min(u_shape_params.x, min(half_size.x, half_size.y));
    float corner_power = max(u_shape_params.y, 1.0);
    float bezel_width = max(u_shape_params.z, 1.0);
    float slab_thickness = max(u_shape_params.w, 0.0);

    float d = hyprlithic_sd_squircle_rect(local, half_size, radius, corner_power);
    float aa = max(length(vec2(dFdx(v_fb_px.x), dFdy(v_fb_px.y))) * 0.7071, 0.5);

    // Exterior shadow is strictly excluded from the compositor glass pass.
    if (d > aa) {
        discard;
    }

    float coverage = 1.0 - smoothstep(-aa, aa, d);
    float dist_in = max(-d, 0.0);
    float x = dist_in / bezel_width;

    float mat_id = u_ior_params.w;
    bool is_clear = (mat_id > 0.5 && mat_id < 1.5);
    bool is_tinted = (mat_id >= 1.5);
    float is_dark = step(0.5, u_style_params.x);
    float increase_contrast = step(0.5, u_style_params.y);
    float clear_dim_floor_enabled = step(0.5, u_style_params.z);
    float clear_dim_floor = clamp(u_style_params.w, 0.0, 1.0);

    // Clear glass stays crystal-transparent so background shapes bend cleanly through the lens;
    // regular/tinted lean on Dual Kawase diffusion.
    float base_blur_mix = is_clear ? 0.14 : (is_tinted ? 0.72 : 0.85);

    vec3 refracted_rgb;
    vec2 normal = vec2(0.0, -1.0);
    float rim_factor = 0.0;

    if (x < 1.0) {
        // Convex-squircle + outer concave lip profile via smootherstep, strictly in bezel x < 1.
        float eps = 1.0;
        float gx = hyprlithic_sd_squircle_rect(local + vec2(eps, 0.0), half_size, radius, corner_power) -
                   hyprlithic_sd_squircle_rect(local - vec2(eps, 0.0), half_size, radius, corner_power);
        float gy = hyprlithic_sd_squircle_rect(local + vec2(0.0, eps), half_size, radius, corner_power) -
                   hyprlithic_sd_squircle_rect(local - vec2(0.0, eps), half_size, radius, corner_power);
        vec2 grad = vec2(gx, gy);
        float glen = length(grad);
        normal = (glen > 1e-4) ? (grad / glen) : vec2(0.0, -1.0);

        float dx_step = 0.01;
        float h = hyprlithic_profile_lip(x);
        float h_next = hyprlithic_profile_lip(min(x + dx_step, 1.0));
        float h_prev = hyprlithic_profile_lip(max(x - dx_step, 0.0));
        float slope = (h_next - h_prev) / (2.0 * dx_step);

        float ior_r = u_ior_params.x;
        float ior_g = u_ior_params.y;
        float ior_b = u_ior_params.z;

        // 5-tap Cauchy rim dispersion strictly for x < 1 using Snell's Law displacement.
        float d0 = hyprlithic_snell_displacement(h, slope, slab_thickness, bezel_width, ior_r);
        float d1 = hyprlithic_snell_displacement(h, slope, slab_thickness, bezel_width, mix(ior_r, ior_g, 0.5));
        float d2 = hyprlithic_snell_displacement(h, slope, slab_thickness, bezel_width, ior_g);
        float d3 = hyprlithic_snell_displacement(h, slope, slab_thickness, bezel_width, mix(ior_g, ior_b, 0.5));
        float d4 = hyprlithic_snell_displacement(h, slope, slab_thickness, bezel_width, ior_b);

        // Keep bezel refraction sharp so the curved lens edge genuinely bends scene detail.
        float rim_blur_mix = is_clear ? 0.04 : base_blur_mix * 0.45;
        vec3 s0 = hyprlithic_sample_backdrop(v_fb_px + normal * d0, rim_blur_mix);
        vec3 s1 = hyprlithic_sample_backdrop(v_fb_px + normal * d1, rim_blur_mix);
        vec3 s2 = hyprlithic_sample_backdrop(v_fb_px + normal * d2, rim_blur_mix);
        vec3 s3 = hyprlithic_sample_backdrop(v_fb_px + normal * d3, rim_blur_mix);
        vec3 s4 = hyprlithic_sample_backdrop(v_fb_px + normal * d4, rim_blur_mix);

        float r_ch = s0.r * 0.65 + s1.r * 0.35;
        float g_ch = s1.g * 0.25 + s2.g * 0.50 + s3.g * 0.25;
        float b_ch = s3.b * 0.35 + s4.b * 0.65;
        refracted_rgb = vec3(r_ch, g_ch, b_ch);
        rim_factor = 1.0 - hyprlithic_smootherstep(x);
    } else {
        // Flat center plateau: strictly zero Snell distortion and single clean sample.
        refracted_rgb = hyprlithic_sample_backdrop(v_fb_px, base_blur_mix);
    }

    float bg_luma = clamp(hyprlithic_luma(refracted_rgb), 0.0, 1.0);

    // Dark quadratic backdrop-luma adaptation curve: a*L^2 + b*L + c.
    float dark_adapt = clamp(
        u_dark_luma_curve.x * bg_luma * bg_luma +
        u_dark_luma_curve.y * bg_luma +
        u_dark_luma_curve.z,
        0.0, 1.0
    );
    float light_adapt = mix(0.24, 0.38, 1.0 - bg_luma);
    float dim_amount = mix(light_adapt, dark_adapt, is_dark);

    if (is_clear) {
        dim_amount = mix(dim_amount * 0.45, max(dim_amount * 0.45, clear_dim_floor), clear_dim_floor_enabled);
    }
    if (increase_contrast > 0.5) {
        dim_amount = clamp(dim_amount + 0.16, 0.0, 0.85);
    }

    // Subtle glass saturation lift + delicate studio overhead sheen for authentic wet-glass depth.
    vec3 saturated_bg = hyprlithic_vibrant_color_matrix(refracted_rgb, is_clear ? 1.18 : 1.08, 0.0);
    float ny = clamp((local.y + half_size.y) / max(u_glass_rect.w, 1.0), 0.0, 1.0);
    vec3 body_tint = mix(vec3(0.96, 0.98, 1.0), vec3(0.09, 0.10, 0.12), is_dark);
    vec3 glass_rgb = mix(saturated_bg, body_tint, dim_amount);
    glass_rgb += vec3((1.0 - ny) * (is_clear ? 0.055 : 0.035));

    if (is_tinted) {
        glass_rgb = mix(glass_rgb, u_tint_params.rgb, clamp(u_tint_params.a, 0.0, 0.65));
    }

    // Opposing +45 / -135 degree vibrantColorMatrix specular highlights + crisp outer meniscus lip.
    if (x < 1.0) {
        vec2 dir_pos = normalize(vec2(cos(u_highlight_params.x), sin(u_highlight_params.x)));
        vec2 dir_neg = normalize(vec2(cos(u_highlight_params.y), sin(u_highlight_params.y)));
        float spec_pos = pow(max(dot(normal, dir_pos), 0.0), 2.0);
        float spec_neg = pow(max(dot(normal, dir_neg), 0.0), 2.0);
        float outer_lip = 1.0 - smoothstep(0.0, 1.5, abs(d + 0.75));
        float inner_fresnel = exp(-abs(d + 2.2) * 0.42) * rim_factor;
        float strength = u_highlight_params.z * (increase_contrast > 0.5 ? 1.4 : 1.0);
        vec3 vibrant_spec = hyprlithic_vibrant_color_matrix(
            refracted_rgb, u_highlight_params.w, mix(0.72, 0.62, is_dark));
        float lip_weight = outer_lip * (0.34 + 0.72 * spec_pos + 0.90 * spec_neg) * strength;
        float fresnel_weight = inner_fresnel * (0.14 + 0.36 * spec_pos + 0.46 * spec_neg) * strength;
        glass_rgb = clamp(mix(glass_rgb, vibrant_spec, clamp(lip_weight + fresnel_weight, 0.0, 0.92)), 0.0, 1.0);
    }

    // Output premultiplied RGBA; interior replaces backdrop cleanly without exterior shadow.
    frag_color = vec4(glass_rgb * coverage, coverage);
}
)";
    return oss.str();
}

} // namespace hyprlithic::glass
