#include "glass_optics_core.hpp"

#include "embedded_optics_glsl.hpp"

#include <algorithm>
#include <bit>
#include <cmath>
#include <cstdint>
#include <limits>
#include <sstream>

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

uint64_t GlassConfig::config_hash() const noexcept {
    uint64_t h = 0x517cc1b727220a95ULL;
    hash_combine(h, static_cast<uint64_t>(material));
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
    return h;
}

bool is_target_namespace(std::string_view ns) noexcept {
    return ns == "hyprlithic-dock" || ns == "hyprlithic-dock-popup";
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
    if (clamped_glass.empty()) {
        return plan;
    }

    const int32_t margin = std::max<int32_t>(0, refraction_margin_px);
    plan.capture_bbox = clamped_glass.expand(margin).clamp_to(monitor_w, monitor_h);
    if (plan.capture_bbox.empty()) {
        return plan;
    }

    const uint32_t clamped_passes = std::clamp<uint32_t>(passes, 1U, 4U);
    int32_t lw = plan.capture_bbox.w;
    int32_t lh = plan.capture_bbox.h;

    plan.levels.reserve(clamped_passes);
    for (uint32_t i = 0; i < clamped_passes; ++i) {
        lw = std::max<int32_t>(1, (lw + 1) / 2);
        lh = std::max<int32_t>(1, (lh + 1) / 2);
        const std::size_t b = surface_bytes(lw, lh, plan.bytes_per_pixel);
        plan.levels.push_back(Level{.width = lw, .height = lh, .bytes = b});
        plan.pyramid_bytes += b;
    }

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
    } else {
        plan.has_full_res_source = false;
        plan.full_res_source = {};
        plan.total_vram_bytes = plan.pyramid_bytes;
    }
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

std::string build_glass_fragment_shader(const GlassConfig& cfg, bool desktop_gl) {
    (void)cfg; // Defaults are pushed via uniforms at runtime; shader stays invariant.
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
