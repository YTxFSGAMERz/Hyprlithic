#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <string>
#include <string_view>
#include <vector>

namespace hyprlithic::glass {

/// Apple continuous-curvature rounded-rect radius ratio (22.5% of tile_size).
inline constexpr float kIconRadiusRatio = 0.225F;
/// Default refraction sampling margin around the glass bounding box (pixels).
inline constexpr int32_t kDefaultRefractionMarginPx = 20;
/// Strict per-monitor VRAM budget for tightly-clipped Dual Kawase buffers (1 MiB).
inline constexpr std::size_t kDefaultMaxVramBytes = 1024U * 1024U;
/// Default clear-glass dimming floor so foreground white glyphs remain legible.
inline constexpr float kDefaultClearDimFloor = 0.35F;
/// Default screen rounding / Split Hug tab fillet radius (matches spec-bar.md).
inline constexpr float kDefaultScreenRoundingPx = 23.0F;

struct RectI {
    int32_t x = 0;
    int32_t y = 0;
    int32_t w = 0;
    int32_t h = 0;

    [[nodiscard]] constexpr bool empty() const noexcept {
        return w <= 0 || h <= 0;
    }

    [[nodiscard]] constexpr int32_t right() const noexcept {
        return x + w;
    }

    [[nodiscard]] constexpr int32_t bottom() const noexcept {
        return y + h;
    }

    [[nodiscard]] constexpr bool operator==(const RectI&) const noexcept = default;

    [[nodiscard]] bool intersects(const RectI& other) const noexcept;
    [[nodiscard]] RectI intersection(const RectI& other) const noexcept;
    [[nodiscard]] RectI expand(int32_t margin) const noexcept;
    [[nodiscard]] RectI clamp_to(int32_t max_w, int32_t max_h) const noexcept;
};

enum class GlassMaterial : uint8_t {
    Regular = 0,
    Clear = 1,
    Tinted = 2,
};

enum class OpticsModel : uint8_t {
    /// Exact macOS 26 Tahoe Liquid Glass shader (dock/shaders/optics.glsl) for hyprlithic-dock*.
    TahoeDock = 0,
    /// spec-bar.md liquidLens.frag Snell IOR 1.5 dome + Dual Kawase mip blur + opposing rims.
    LiquidLens = 1,
};

enum class GlassPreset : uint8_t {
    Dock = 0,
    ShellBar = 1,
    ShellPopup = 2,
    ShellSidebar = 3,
    ShellOverview = 4,
    ShellOsd = 5,
    ShellSession = 6,
    ShellLock = 7,
    ShellOverlay = 8,
    ShellRegion = 9,
    ShellOsk = 10,
    ShellBgWidget = 11,
};

[[nodiscard]] GlassMaterial material_from_string(std::string_view name) noexcept;
[[nodiscard]] const char* material_to_string(GlassMaterial mat) noexcept;

[[nodiscard]] GlassPreset preset_from_namespace(std::string_view ns) noexcept;
[[nodiscard]] const char* preset_to_string(GlassPreset preset) noexcept;
[[nodiscard]] std::string_view namespace_for_preset(GlassPreset preset) noexcept;

struct GlassConfig {
    GlassMaterial material = GlassMaterial::Clear;
    GlassPreset preset = GlassPreset::Dock;
    OpticsModel optics_model = OpticsModel::TahoeDock;

    // Refractive indices (crown glass with subtle visible rim-only Cauchy spread)
    float ior_air = 1.00F;
    float ior_glass = 1.50F;
    float ior_r = 1.46F;
    float ior_g = 1.50F;
    float ior_b = 1.56F;

    // Squircle geometry & bezel refraction slab parameters (pixels)
    float bevel_width = 20.0F;
    float slab_thickness = 22.0F;
    float corner_radius = 17.0F;
    float corner_power = 2.2F;
    int32_t refraction_margin = kDefaultRefractionMarginPx;

    // Tightly-clipped Dual Kawase blur parameters
    float blur_radius = 1.35F;
    uint32_t blur_passes = 2;

    // Adaptive legibility & clear-glass dimming floor
    bool dark_mode = true;
    bool increase_contrast = false;
    bool clear_dim_floor_enabled = true;
    float clear_dim_floor = 0.16F;

    // Dark quadratic backdrop-luma adaptation curve: a*L^2 + b*L + c
    float dark_luma_a = 0.30F;
    float dark_luma_b = 0.04F;
    float dark_luma_c = 0.14F;

    // Opposing +45 / -135 vibrantColorMatrix specular rim highlights (TahoeDock)
    float highlight_angle_pos_deg = 45.0F;
    float highlight_angle_neg_deg = -135.0F;
    float highlight_intensity = 0.68F;
    float vibrant_saturation = 1.65F;

    // Tinted material accent RGB (linear/sRGB [0, 1])
    std::array<float, 3> tint_rgb{0.92F, 0.95F, 1.0F};
    float tint_strength = 0.18F;

    // LiquidLens parameters matching spec-bar.md (background.widgets.glass.*)
    float liquid_rim_width = 18.0F;
    float liquid_pull = 32.0F;
    float liquid_split = 0.08F;
    float liquid_haze = 2.0F;
    float liquid_vividness = 1.35F;
    float liquid_sheen = 0.78F;
    std::array<float, 3> wash_rgb{0.08F, 0.075F, 0.08F};
    float wash_alpha = 0.04F;
    float light_dir_x = -0.6F;
    float light_dir_y = -0.8F;

    [[nodiscard]] uint64_t config_hash() const noexcept;
};

/// Exact namespace classifiers for dock vs. native shell glass layers.
[[nodiscard]] bool is_dock_namespace(std::string_view ns) noexcept;
[[nodiscard]] bool is_shell_namespace(std::string_view ns) noexcept;
/// Exact namespace filter matching dock, dock-popup, and all 11 native shell glass namespaces.
[[nodiscard]] bool is_target_namespace(std::string_view ns) noexcept;

/// Returns the canonical optical preset for a layer namespace (dock preset untouched).
[[nodiscard]] GlassConfig preset_for_namespace(std::string_view ns, bool dark_mode = true) noexcept;

/// Per-cluster concave tab geometry mirroring liquidLens.frag (flares/hangs/edge/radii).
struct TabFillets {
    float flare_left = 0.0F;
    float flare_right = 0.0F;
    float hang_left = 0.0F;
    float hang_right = 0.0F;
    uint8_t edge = 0; // 0=top, 1=bottom, 2=left, 3=right
    std::array<float, 4> radii{0.0F, 0.0F, 0.0F, 0.0F}; // tl, tr, br, bl

    [[nodiscard]] bool has_concaves() const noexcept {
        return flare_left > 0.0F || flare_right > 0.0F || hang_left > 0.0F || hang_right > 0.0F;
    }

    [[nodiscard]] constexpr bool operator==(const TabFillets&) const noexcept = default;
};

struct RegionCluster {
    RectI bbox{};
    std::vector<RectI> rects;
    TabFillets tab{};
    uint64_t mask_hash = 0;
};

/// Deterministic order-independent hash of a cluster's clipped sub-rectangles.
[[nodiscard]] uint64_t hash_region_rects(const std::vector<RectI>& rects) noexcept;

/// Clusters touching/overlapping blur-region rectangles into disjoint regions without
/// ever merging across transparent gaps (e.g. Split Hug bar tabs), and detects concave
/// flares/hangs tab geometry for hyprlithic-bar.
[[nodiscard]] std::vector<RegionCluster> decompose_blur_region(
    const std::vector<RectI>& raw_rects,
    const RectI& clip_bounds,
    GlassPreset preset,
    float screen_rounding_px = kDefaultScreenRoundingPx,
    uint8_t preferred_edge = 0);

// Pure CPU optical math mirroring dock/shaders/optics.glsl for deterministic testing.
[[nodiscard]] float smootherstep(float x) noexcept;
[[nodiscard]] float sd_squircle_rect(float px, float py, float half_w, float half_h,
                                     float radius, float corner_power) noexcept;
[[nodiscard]] float profile_convex_squircle(float x) noexcept;
[[nodiscard]] float profile_lip(float x) noexcept;
[[nodiscard]] float snell_displacement(float height, float slope, float thickness,
                                       float bezel_width, float ior) noexcept;
[[nodiscard]] float eval_dark_backdrop_luma_curve(float luma, const GlassConfig& cfg) noexcept;

// Pure CPU optical math mirroring spec-bar.md liquidLens.frag for deterministic testing.
[[nodiscard]] float liquid_dome_slope(float u) noexcept;
[[nodiscard]] float liquid_bend_ray_magnitude(float slope, float ior, float travel) noexcept;
[[nodiscard]] float liquid_adaptive_wash_alpha(float bg_luma, bool dark_mode,
                                               float base_wash_alpha,
                                               const GlassConfig& cfg) noexcept;

/// Damage-gated cache decision preventing unnecessary GPU blur resampling.
class DamageGate {
  public:
    struct Decision {
        bool resample_blur = false;
        bool composite_glass = false;
        RectI glass_bbox{};
        RectI capture_bbox{};
    };

    explicit DamageGate(int32_t default_margin_px = kDefaultRefractionMarginPx) noexcept;

    [[nodiscard]] Decision evaluate(const RectI& glass_bbox,
                                    const std::vector<RectI>& damage_rects,
                                    int32_t refraction_margin_px,
                                    uint64_t config_hash,
                                    uint64_t monitor_id,
                                    int32_t monitor_w,
                                    int32_t monitor_h) const noexcept;

    /// Marks the last successfully resampled region as fresh.
    void commit(const RectI& glass_bbox,
                int32_t refraction_margin_px,
                uint64_t config_hash,
                uint64_t monitor_id) noexcept;

    void invalidate() noexcept;

    [[nodiscard]] bool has_valid_cache() const noexcept { return valid_; }
    [[nodiscard]] RectI last_glass_bbox() const noexcept { return last_bbox_; }
    [[nodiscard]] int32_t default_margin_px() const noexcept { return default_margin_px_; }

  private:
    int32_t default_margin_px_ = kDefaultRefractionMarginPx;
    RectI last_bbox_{};
    int32_t last_margin_ = kDefaultRefractionMarginPx;
    uint64_t last_config_hash_ = 0;
    uint64_t last_monitor_id_ = 0;
    bool valid_ = false;
};

/// Tightly-clipped Dual Kawase pyramid dimensions derived strictly from (glass_bbox + margin).
struct DualKawasePlan {
    struct Level {
        int32_t width = 0;
        int32_t height = 0;
        std::size_t bytes = 0;
    };

    RectI capture_bbox{};
    int32_t monitor_w = 0;
    int32_t monitor_h = 0;
    std::size_t bytes_per_pixel = 4;

    bool has_full_res_source = false;
    Level full_res_source{};
    std::vector<Level> levels;

    std::size_t pyramid_bytes = 0;
    std::size_t total_vram_bytes = 0;

    [[nodiscard]] bool valid() const noexcept {
        return !capture_bbox.empty() && !levels.empty();
    }

    [[nodiscard]] static DualKawasePlan build(const RectI& glass_bbox,
                                              int32_t refraction_margin_px,
                                              uint32_t passes,
                                              int32_t monitor_w,
                                              int32_t monitor_h,
                                              std::size_t bytes_per_pixel = 4,
                                              std::size_t max_vram_bytes = kDefaultMaxVramBytes);
};

// Shader source generators (GLES 3.00 by default, or desktop GL 3.30 core).
[[nodiscard]] std::string build_fullscreen_vertex_shader(bool desktop_gl = false);
[[nodiscard]] std::string build_quad_vertex_shader(bool desktop_gl = false);
[[nodiscard]] std::string build_copy_fragment_shader(bool desktop_gl = false);
[[nodiscard]] std::string build_kawase_downsample_shader(bool desktop_gl = false);
[[nodiscard]] std::string build_kawase_upsample_shader(bool desktop_gl = false);
[[nodiscard]] std::string build_liquid_lens_fragment_shader(bool desktop_gl = false);
[[nodiscard]] std::string build_glass_fragment_shader(const GlassConfig& cfg = {},
                                                      bool desktop_gl = false);

} // namespace hyprlithic::glass
