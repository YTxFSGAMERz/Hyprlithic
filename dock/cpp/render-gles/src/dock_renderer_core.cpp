#include "dock_renderer_core.hpp"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <numbers>

#include <EGL/eglext.h>
#include <GLES3/gl3.h>
#include <GLES2/gl2ext.h>
#include <wayland-client.h>
#include <wayland-egl.h>

namespace hyprlithic::dock {

int32_t round_scaled_px(int32_t logical_px, uint32_t scale_120) noexcept {
    if (logical_px <= 0 || scale_120 == 0) {
        return 0;
    }
    const uint64_t num = static_cast<uint64_t>(logical_px) * static_cast<uint64_t>(scale_120) + 60U;
    return static_cast<int32_t>(num / 120U);
}

namespace {

constexpr float kLanczosA = 3.0F;

inline float sinc(float x) noexcept {
    if (std::fabs(x) < 1e-6F) {
        return 1.0F;
    }
    const float px = std::numbers::pi_v<float> * x;
    return std::sin(px) / px;
}

inline float lanczos_kernel(float x) noexcept {
    const float ax = std::fabs(x);
    if (ax >= kLanczosA) {
        return 0.0F;
    }
    return sinc(x) * sinc(x / kLanczosA);
}

struct TapWeight {
    int32_t start = 0;
    std::vector<float> weights;
};

std::vector<TapWeight> build_lanczos_table(int32_t src_len, int32_t dst_len) {
    const float scale = static_cast<float>(src_len) / static_cast<float>(dst_len);
    const float filter_scale = std::max(scale, 1.0F);
    const float support = kLanczosA * filter_scale;

    std::vector<TapWeight> table(static_cast<std::size_t>(dst_len));
    for (int32_t i = 0; i < dst_len; ++i) {
        const float center = (static_cast<float>(i) + 0.5F) * scale - 0.5F;
        const int32_t left = std::max(0, static_cast<int32_t>(std::floor(center - support)));
        const int32_t right = std::min(src_len - 1, static_cast<int32_t>(std::ceil(center + support)));

        TapWeight tap{};
        tap.start = left;
        tap.weights.reserve(static_cast<std::size_t>(right - left + 1));

        float sum = 0.0F;
        for (int32_t k = left; k <= right; ++k) {
            const float w = lanczos_kernel((static_cast<float>(k) - center) / filter_scale);
            tap.weights.push_back(w);
            sum += w;
        }
        if (std::fabs(sum) > 1e-6F) {
            const float inv = 1.0F / sum;
            for (float& w : tap.weights) {
                w *= inv;
            }
        }
        table[static_cast<std::size_t>(i)] = std::move(tap);
    }
    return table;
}

inline uint8_t clamp_u8(float v) noexcept {
    return static_cast<uint8_t>(std::clamp(std::lround(v * 255.0F), 0L, 255L));
}

constexpr const char* kFullscreenVertSrc = R"(#version 300 es
out vec2 v_uv;
void main() {
    vec2 pos = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
    v_uv = vec2(pos.x, 1.0 - pos.y);
    gl_Position = vec4(pos * 2.0 - 1.0, 0.0, 1.0);
}
)";

constexpr const char* kDockChromeFragSrc = R"(#version 300 es
precision highp float;

in vec2 v_uv;
out vec4 frag_color;

uniform vec2 u_resolution;
uniform vec4 u_capsule;
uniform vec2 u_capsule_meta;
uniform vec4 u_pill;
uniform float u_pill_opacity;
uniform vec4 u_style;

float sd_squircle_rect(vec2 p, vec2 half_size, float radius, float corner_power) {
    float r = min(radius, min(half_size.x, half_size.y));
    vec2 q = abs(p) - half_size + vec2(r);
    vec2 m = max(q, vec2(0.0));
    float outer = pow(pow(m.x, corner_power) + pow(m.y, corner_power), 1.0 / corner_power);
    float inner = min(max(q.x, q.y), 0.0);
    return outer + inner - r;
}

float sd_pill(vec2 p, vec2 half_size) {
    float r = min(half_size.x, half_size.y);
    vec2 q = abs(p) - half_size + vec2(r);
    return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

vec4 blend_premul(vec4 dst, vec4 src_straight) {
    vec4 src = vec4(src_straight.rgb * src_straight.a, src_straight.a);
    return src + dst * (1.0 - src.a);
}

void main() {
    vec2 p = v_uv * u_resolution;
    float aa = max(length(vec2(dFdx(p.x), dFdy(p.y))) * 0.7071, 0.5);

    vec4 out_col = vec4(0.0);

    float cap_opacity = u_capsule_meta.y;
    if (cap_opacity > 0.001 && u_capsule.z > 1.0 && u_capsule.w > 1.0) {
        vec2 half_size = u_capsule.zw * 0.5;
        vec2 center = u_capsule.xy + half_size;
        vec2 local = p - center;
        float radius = u_capsule_meta.x;
        float d = sd_squircle_rect(local, half_size, radius, 2.2);

        float is_dark = step(0.5, u_style.y);
        bool solid = (u_style.x > 2.5) || (u_style.z > 0.5);
        bool increase_contrast = (u_style.w > 0.5);

        // Exterior-only contact drop shadow (never drawn inside glass bounds d <= 0).
        float d_shadow = sd_squircle_rect(local - vec2(0.0, 5.0), half_size, radius, 2.2);
        float shadow_outside = smoothstep(-0.25, 0.75, d);
        float shadow_blur = mix(10.0, 14.0, is_dark);
        float shadow_alpha = exp(-max(d_shadow, 0.0) / shadow_blur) *
                             mix(0.14, 0.28, is_dark) *
                             shadow_outside *
                             cap_opacity;
        out_col = blend_premul(out_col, vec4(0.0, 0.0, 0.0, shadow_alpha));

        float mask = 1.0 - smoothstep(-aa, aa, d);
        if (mask > 0.001) {
            float ny = clamp((local.y + half_size.y) / max(u_capsule.w, 1.0), 0.0, 1.0);

            vec3 base_rgb;
            float base_a;
            if (solid) {
                base_rgb = mix(vec3(0.972, 0.972, 0.972), vec3(0.110, 0.110, 0.118), is_dark);
                base_a = 1.0;
            } else {
                float is_clear = step(0.5, u_style.x) * step(u_style.x, 1.5);
                float is_tinted = step(1.5, u_style.x);

                vec3 light_rgb = mix(vec3(0.96, 0.97, 0.99), vec3(0.92, 0.95, 1.0), is_tinted * 0.5);
                vec3 dark_rgb = mix(vec3(0.11, 0.11, 0.12), vec3(0.12, 0.13, 0.16), is_tinted * 0.45);
                base_rgb = mix(light_rgb, dark_rgb, is_dark);

                float sheen = (1.0 - ny) * mix(0.10, 0.06, is_dark);
                base_rgb += vec3(sheen);

                float reg_a = mix(0.54, 0.48, is_dark);
                float clear_a = mix(0.28, 0.24, is_dark);
                float tint_a = mix(0.62, 0.56, is_dark);
                base_a = mix(reg_a, clear_a, is_clear);
                base_a = mix(base_a, tint_a, is_tinted);
            }

            float eps = 1.0;
            float gx = sd_squircle_rect(local + vec2(eps, 0.0), half_size, radius, 2.2) -
                       sd_squircle_rect(local - vec2(eps, 0.0), half_size, radius, 2.2);
            float gy = sd_squircle_rect(local + vec2(0.0, eps), half_size, radius, 2.2) -
                       sd_squircle_rect(local - vec2(0.0, eps), half_size, radius, 2.2);
            vec2 grad = vec2(gx, gy);
            float glen = length(grad);
            vec2 n = (glen > 1e-4) ? (grad / glen) : vec2(0.0, -1.0);

            vec2 dir_tl = normalize(vec2(-0.7071, -0.7071));
            vec2 dir_br = -dir_tl;
            float rim_band = exp(-abs(d + 0.75) * 1.15);
            float spec_tl = pow(max(dot(n, dir_tl), 0.0), 2.0);
            float spec_br = pow(max(dot(n, dir_br), 0.0), 2.0);
            float rim_strength = solid ? (increase_contrast ? 0.42 : 0.14)
                                       : (increase_contrast ? 0.55 : mix(0.30, 0.34, is_dark));
            float hairline = (1.0 - smoothstep(0.0, 1.25, abs(d + 0.5))) *
                             (increase_contrast ? 0.45 : mix(0.22, 0.20, is_dark));
            float rim = rim_band * (0.28 + 0.95 * spec_tl + 0.58 * spec_br) * rim_strength;

            vec3 cap_rgb = clamp(base_rgb + vec3(rim + hairline), 0.0, 1.0);
            float cap_a = clamp(base_a + rim * 0.5 + hairline * 0.4, 0.0, 1.0) * mask * cap_opacity;
            out_col = blend_premul(out_col, vec4(cap_rgb, cap_a));
        }
    }

    if (u_pill_opacity > 0.001 && u_pill.z > 1.0 && u_pill.w > 1.0) {
        vec2 ph = u_pill.zw * 0.5;
        vec2 pc = u_pill.xy + ph;
        float dp = sd_pill(p - pc, ph);

        float halo_outside = smoothstep(-0.2, 0.8, dp);
        float halo_a = exp(-max(dp, 0.0) / 2.2) * 0.36 * halo_outside * u_pill_opacity;
        out_col = blend_premul(out_col, vec4(0.0, 0.0, 0.0, halo_a));

        float pmask = 1.0 - smoothstep(-aa, aa, dp);
        if (pmask > 0.001) {
            out_col = blend_premul(out_col, vec4(1.0, 1.0, 1.0, 0.95 * pmask * u_pill_opacity));
        }
    }

    frag_color = out_col;
}
)";

// Icon quad shader supporting all 6 macOS 26 Tahoe icon styles + active dot.
constexpr const char* kIconVertSrc = R"(#version 300 es
uniform vec2 u_icon_resolution;
uniform vec4 u_icon_rect; // (x, y, size, dot_pad)
out vec2 v_local;
out vec2 v_uv;

void main() {
    vec2 corners[4] = vec2[4](
        vec2(0.0, 0.0),
        vec2(1.0, 0.0),
        vec2(0.0, 1.0),
        vec2(1.0, 1.0)
    );
    vec2 c = corners[gl_VertexID];
    float pad = u_icon_rect.w;
    vec2 origin = u_icon_rect.xy - vec2(pad);
    vec2 span = vec2(u_icon_rect.z + pad * 2.0, u_icon_rect.z + pad * 2.0 + 12.0);
    vec2 p = origin + c * span;
    v_local = p - u_icon_rect.xy;
    v_uv = v_local / max(u_icon_rect.z, 1.0);

    vec2 ndc = vec2((p.x / u_icon_resolution.x) * 2.0 - 1.0,
                    1.0 - (p.y / u_icon_resolution.y) * 2.0);
    gl_Position = vec4(ndc, 0.0, 1.0);
}
)";

constexpr const char* kIconFragSrc = R"(#version 300 es
precision highp float;
precision highp sampler2DArray;

in vec2 v_local;
in vec2 v_uv;
out vec4 frag_color;

uniform sampler2DArray u_icon_atlas;
uniform vec4 u_icon_rect;    // (x, y, size, pad)
uniform vec4 u_icon_meta;    // (slot, opacity, is_pressed, is_running)
uniform vec3 u_icon_tint;    // accent RGB for Tinted styles
uniform vec2 u_icon_style;   // (icon_style 0..5, appearance 0=light 1=dark)
uniform vec4 u_icon_dot;     // (dot_dx, dot_dy, flags: contrast + 2*urgent, icon_dim)

float sd_squircle_rect(vec2 p, vec2 half_size, float radius, float corner_power) {
    float r = min(radius, min(half_size.x, half_size.y));
    vec2 q = abs(p) - half_size + vec2(r);
    vec2 m = max(q, vec2(0.0));
    float outer = pow(pow(m.x, corner_power) + pow(m.y, corner_power), 1.0 / corner_power);
    float inner = min(max(q.x, q.y), 0.0);
    return outer + inner - r;
}

float luma(vec3 c) {
    return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

void main() {
    float size = u_icon_rect.z;
    float opacity = u_icon_meta.y;
    float pressed = u_icon_meta.z;
    float running = u_icon_meta.w;
    float style = u_icon_style.x;
    float is_dark_ui = step(0.5, u_icon_style.y);

    vec2 half_size = vec2(size * 0.5);
    vec2 center_local = v_local - half_size;
    float radius = size * 0.225;
    float aa = max(length(vec2(dFdx(v_local.x), dFdy(v_local.y))) * 0.7071, 0.5);
    float d = sd_squircle_rect(center_local, half_size, radius, 2.2);

    vec4 out_col = vec4(0.0);

    // Icon body masked strictly by continuous squircle SDF.
    float mask = 1.0 - smoothstep(-aa, aa, d);
    if (mask > 0.001 && v_uv.x >= -0.02 && v_uv.x <= 1.02 && v_uv.y >= -0.02 && v_uv.y <= 1.02) {
        vec4 tex = texture(u_icon_atlas, vec3(clamp(v_uv, 0.0, 1.0), u_icon_meta.x));
        // Straighten premultiplied sample for style remapping.
        vec3 rgb = (tex.a > 1e-4) ? clamp(tex.rgb / tex.a, 0.0, 1.0) : vec3(0.0);
        float a = tex.a;
        float lum = luma(rgb);
        float ny = clamp(v_uv.y, 0.0, 1.0);

        // Dual opposing rim glint for glass icon styles.
        vec2 n = normalize(center_local + vec2(1e-4));
        float rim = (1.0 - smoothstep(0.0, 1.6, abs(d + 0.8))) *
                    (0.35 + 0.65 * max(dot(n, normalize(vec2(-0.7071, -0.7071))), 0.0));

        if (style < 0.5) {
            // 0: Default — full-color Lanczos-3 icon
            rgb = rgb;
        } else if (style < 1.5) {
            // 1: Dark — remap bright neutral background plates onto #1C1C1E slate,
            // preserving foreground glyph saturation.
            float max_c = max(rgb.r, max(rgb.g, rgb.b));
            float min_c = min(rgb.r, min(rgb.g, rgb.b));
            float sat = (max_c > 1e-4) ? ((max_c - min_c) / max_c) : 0.0;
            float is_white_plate = smoothstep(0.70, 0.92, lum) * (1.0 - smoothstep(0.12, 0.32, sat));
            vec3 dark_plate = mix(vec3(0.11, 0.11, 0.12), vec3(0.17, 0.17, 0.19), 1.0 - ny);
            rgb = mix(rgb * 0.96, dark_plate, is_white_plate);
            rgb += vec3(rim * 0.16);
        } else if (style < 2.5) {
            // 2: Clear Light — monochrome frosted light glass
            float mono = smoothstep(0.08, 0.95, lum);
            vec3 glass_bg = mix(vec3(0.95, 0.96, 0.98), vec3(0.84, 0.86, 0.90), ny);
            vec3 glass_fg = vec3(0.16, 0.17, 0.20);
            rgb = mix(glass_fg, glass_bg, mono) + vec3(rim * 0.28);
            a = mix(a * 0.88, 0.72, 0.18);
        } else if (style < 3.5) {
            // 3: Clear Dark — monochrome smoked glass
            float mono = smoothstep(0.08, 0.95, lum);
            vec3 glass_bg = mix(vec3(0.24, 0.25, 0.28), vec3(0.12, 0.12, 0.14), ny);
            vec3 glass_fg = vec3(0.94, 0.95, 0.98);
            rgb = mix(glass_bg, glass_fg, mono) + vec3(rim * 0.34);
            a = mix(a * 0.88, 0.76, 0.18);
        } else if (style < 4.5) {
            // 4: Tinted Light — monochrome luminance tinted with accent hex
            float mono = smoothstep(0.05, 0.95, lum);
            rgb = mix(u_icon_tint * 0.35, mix(vec3(1.0), u_icon_tint, 0.45), mono) + vec3(rim * 0.22);
        } else {
            // 5: Tinted Dark — deep slate plate with luminous accent glyph
            float mono = smoothstep(0.05, 0.95, lum);
            vec3 dark_bg = mix(vec3(0.10, 0.10, 0.12), vec3(0.15, 0.15, 0.18), 1.0 - ny);
            rgb = mix(dark_bg, u_icon_tint * 1.15, mono * 0.92) + vec3(rim * 0.22);
        }

        // Finder press feedback: dim to 60% while held; minimized apps dim via u_icon_dot.w.
        float press_dim = mix(1.0, 0.60, pressed) * u_icon_dot.w;
        float final_a = clamp(a * mask * opacity * press_dim, 0.0, 1.0);
        out_col = vec4(clamp(rgb, 0.0, 1.0) * final_a, final_a);
    }

    // Active application indicator dot beneath running icon.
    if (running > 0.5) {
        vec2 dot_center = vec2(u_icon_dot.x, u_icon_dot.y);
        float dot_r = 2.1;
        float dd = length(v_local - dot_center) - dot_r;
        float dmask = 1.0 - smoothstep(-aa * 0.8, aa * 0.8, dd);
        if (dmask > 0.001) {
            float contrast = step(0.5, mod(u_icon_dot.z, 2.0));
            float urgent = step(1.5, u_icon_dot.z);
            vec3 normal_rgb = mix(vec3(0.114, 0.114, 0.122), vec3(1.0), is_dark_ui);
            if (contrast > 0.5) {
                normal_rgb = mix(vec3(0.0), vec3(1.0), is_dark_ui);
            }
            vec3 urgent_rgb = mix(vec3(1.0, 0.231, 0.188), vec3(1.0, 0.271, 0.227), is_dark_ui);
            vec3 dot_rgb = mix(normal_rgb, urgent_rgb, urgent);
            float dot_a = mix(mix(0.76, 0.84, is_dark_ui), 1.0, max(contrast, urgent)) * dmask * opacity;
            vec4 src = vec4(dot_rgb * dot_a, dot_a);
            out_col = src + out_col * (1.0 - src.a);
        }
    }

    frag_color = out_col;
}
)";

// Resolution-independent SDF overlay shader for macOS 26 Tahoe unread count
// badge pill (#FF3B30 light / #FF453A dark) and bottom-edge progress bar.
// Zero Cairo/Pango/fontconfig dependency, zero extra textures, zero allocations.
constexpr const char* kOverlayVertSrc = R"(#version 300 es
uniform vec2 u_ov_resolution;
uniform vec4 u_ov_rect; // (x, y, size, pad)
out vec2 v_local;

void main() {
    vec2 corners[4] = vec2[4](
        vec2(0.0, 0.0),
        vec2(1.0, 0.0),
        vec2(0.0, 1.0),
        vec2(1.0, 1.0)
    );
    vec2 c = corners[gl_VertexID];
    float pad = u_ov_rect.w;
    vec2 origin = u_ov_rect.xy - vec2(pad);
    vec2 span = vec2(u_ov_rect.z + pad * 2.0);
    vec2 p = origin + c * span;
    v_local = p - u_ov_rect.xy;

    vec2 ndc = vec2((p.x / u_ov_resolution.x) * 2.0 - 1.0,
                    1.0 - (p.y / u_ov_resolution.y) * 2.0);
    gl_Position = vec4(ndc, 0.0, 1.0);
}
)";

constexpr const char* kOverlayFragSrc = R"(#version 300 es
precision highp float;

in vec2 v_local;
out vec4 frag_color;

uniform vec4 u_ov_rect;     // (x, y, size, pad)
uniform vec4 u_ov_badge;    // (badge_enabled, is_dark_ui, opacity, increase_contrast)
uniform vec4 u_ov_digits;   // (g0, g1, g2, num_glyphs; 0..9 digits, 10='+')
uniform vec2 u_ov_progress; // (progress 0..1, progress_visible)

float sd_seg(vec2 p, vec2 a, vec2 b) {
    vec2 pa = p - a;
    vec2 ba = b - a;
    float h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
    return length(pa - ba * h);
}

float sd_round_box(vec2 p, vec2 half_size, float r) {
    vec2 q = abs(p) - half_size + vec2(r);
    return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

float sd_capsule_pill(vec2 p, vec2 half_size) {
    return sd_round_box(p, half_size, min(half_size.x, half_size.y));
}

float sd_glyph(vec2 p, int code) {
    if (code == 0) {
        return abs(sd_round_box(p, vec2(0.215, 0.36), 0.215));
    }
    if (code == 1) {
        float d = sd_seg(p, vec2(0.04, -0.36), vec2(0.04, 0.36));
        d = min(d, sd_seg(p, vec2(-0.15, -0.19), vec2(0.04, -0.36)));
        return d;
    }
    if (code == 2) {
        vec2 c = vec2(0.0, -0.17);
        float d_arc = (p.y <= -0.15 || (p.x >= -0.02 && p.y <= -0.03))
            ? abs(length(p - c) - 0.195)
            : min(length(p - vec2(-0.195, -0.15)), length(p - vec2(0.18, -0.05)));
        float d = min(d_arc, sd_seg(p, vec2(0.18, -0.05), vec2(-0.21, 0.36)));
        d = min(d, sd_seg(p, vec2(-0.21, 0.36), vec2(0.22, 0.36)));
        return d;
    }
    if (code == 3) {
        vec2 cu = vec2(-0.02, -0.18);
        vec2 cl = vec2(-0.01, 0.18);
        float du = (p.x >= -0.08 || p.y <= -0.25)
            ? abs(length(p - cu) - 0.185)
            : min(length(p - vec2(-0.18, -0.26)), length(p - vec2(-0.02, 0.005)));
        float dl = (p.x >= -0.08 || p.y >= 0.25)
            ? abs(length(p - cl) - 0.19)
            : min(length(p - vec2(-0.01, -0.01)), length(p - vec2(-0.18, 0.26)));
        return min(min(du, dl), sd_seg(p, vec2(-0.09, 0.0), vec2(0.01, 0.0)));
    }
    if (code == 4) {
        float d = sd_seg(p, vec2(0.12, -0.36), vec2(0.12, 0.36));
        d = min(d, sd_seg(p, vec2(0.12, -0.36), vec2(-0.23, 0.12)));
        d = min(d, sd_seg(p, vec2(-0.23, 0.12), vec2(0.24, 0.12)));
        return d;
    }
    if (code == 5) {
        vec2 cl = vec2(-0.01, 0.16);
        float d_arc = (p.x >= -0.05 || p.y >= 0.09)
            ? abs(length(p - cl) - 0.20)
            : min(length(p - vec2(-0.19, -0.01)), length(p - vec2(-0.18, 0.25)));
        float d = min(d_arc, sd_seg(p, vec2(-0.16, -0.36), vec2(0.19, -0.36)));
        d = min(d, sd_seg(p, vec2(-0.16, -0.36), vec2(-0.19, -0.01)));
        return d;
    }
    if (code == 6) {
        float d = abs(length(p - vec2(0.0, 0.16)) - 0.20);
        d = min(d, sd_seg(p, vec2(-0.20, 0.16), vec2(-0.18, -0.10)));
        d = min(d, sd_seg(p, vec2(-0.18, -0.10), vec2(-0.05, -0.34)));
        d = min(d, sd_seg(p, vec2(-0.05, -0.34), vec2(0.13, -0.35)));
        return d;
    }
    if (code == 7) {
        float d = sd_seg(p, vec2(-0.21, -0.36), vec2(0.21, -0.36));
        d = min(d, sd_seg(p, vec2(0.21, -0.36), vec2(-0.08, 0.36)));
        return d;
    }
    if (code == 8) {
        float du = abs(length(p - vec2(0.0, -0.185)) - 0.175);
        float dl = abs(length(p - vec2(0.0, 0.175)) - 0.195);
        return min(du, dl);
    }
    if (code == 9) {
        float d = abs(length(p - vec2(0.0, -0.16)) - 0.20);
        d = min(d, sd_seg(p, vec2(0.20, -0.16), vec2(0.18, 0.10)));
        d = min(d, sd_seg(p, vec2(0.18, 0.10), vec2(0.05, 0.34)));
        d = min(d, sd_seg(p, vec2(0.05, 0.34), vec2(-0.13, 0.35)));
        return d;
    }
    // code == 10: '+'
    return min(sd_seg(p, vec2(-0.18, 0.0), vec2(0.18, 0.0)),
               sd_seg(p, vec2(0.0, -0.18), vec2(0.0, 0.18)));
}

vec4 blend_premul(vec4 dst, vec4 src_straight) {
    vec4 src = vec4(src_straight.rgb * src_straight.a, src_straight.a);
    return src + dst * (1.0 - src.a);
}

void main() {
    float size = u_ov_rect.z;
    float is_dark_ui = step(0.5, u_ov_badge.y);
    float opacity = u_ov_badge.z;
    float contrast = u_ov_badge.w;
    float aa = max(length(vec2(dFdx(v_local.x), dFdy(v_local.y))) * 0.7071, 0.5);

    vec4 out_col = vec4(0.0);

    // 1. Sleek progress bar along the bottom icon edge.
    if (u_ov_progress.y > 0.5) {
        float prog = clamp(u_ov_progress.x, 0.0, 1.0);
        float bar_w = max(size * 0.74, 18.0);
        float bar_h = clamp(size * 0.085, 3.6, 5.4);
        vec2 bar_center = vec2(size * 0.5, size - bar_h * 0.5 - 3.5);
        vec2 half_bar = vec2(bar_w * 0.5, bar_h * 0.5);
        vec2 bp = v_local - bar_center;
        float d_bar = sd_capsule_pill(bp, half_bar);

        // Subtle exterior shadow for separation on bright icons.
        float sh_a = exp(-max(d_bar - 0.3, 0.0) / 1.8) * 0.35 * smoothstep(-0.2, 0.6, d_bar) * opacity;
        out_col = blend_premul(out_col, vec4(0.0, 0.0, 0.0, sh_a));

        float track_mask = 1.0 - smoothstep(-aa * 0.8, aa * 0.8, d_bar);
        if (track_mask > 0.001) {
            vec3 track_rgb = vec3(0.08, 0.08, 0.10);
            float track_a = (contrast > 0.5 ? 0.86 : 0.72) * track_mask * opacity;
            out_col = blend_premul(out_col, vec4(track_rgb, track_a));

            float inset = 1.0;
            float inner_h = max(bar_h - inset * 2.0, 1.4);
            float inner_w = max(bar_w - inset * 2.0, 1.4);
            float fill_w = inner_w * prog;
            if (fill_w > 0.5) {
                float fill_cx = -inner_w * 0.5 + fill_w * 0.5;
                float d_fill = sd_capsule_pill(bp - vec2(fill_cx, 0.0), vec2(fill_w * 0.5, inner_h * 0.5));
                float fill_mask = 1.0 - smoothstep(-aa * 0.7, aa * 0.7, d_fill);
                if (fill_mask > 0.001) {
                    out_col = blend_premul(out_col, vec4(1.0, 1.0, 1.0, 0.96 * fill_mask * opacity));
                }
            }

            float rim = (1.0 - smoothstep(0.0, 0.9, abs(d_bar + 0.45))) * (contrast > 0.5 ? 0.65 : 0.34);
            out_col = blend_premul(out_col, vec4(1.0, 1.0, 1.0, rim * track_mask * opacity));
        }
    }

    // 2. macOS 26 Tahoe unread notification badge pill at icon top-right.
    if (u_ov_badge.x > 0.5) {
        float num_g = u_ov_digits.w;
        float badge_h = clamp(size * 0.34, 15.0, 22.0);
        float width_mul = (num_g < 1.5) ? 1.0 : ((num_g < 2.5) ? 1.38 : 1.78);
        float badge_w = badge_h * width_mul;
        vec2 half_badge = vec2(badge_w * 0.5, badge_h * 0.5);
        vec2 badge_center = vec2(size - badge_h * 0.30, badge_h * 0.30);
        vec2 lp = v_local - badge_center;
        float d_badge = sd_capsule_pill(lp, half_badge);

        // Exterior contact shadow.
        float bsh = exp(-max(d_badge, 0.0) / 2.2) * 0.38 * smoothstep(-0.2, 0.8, d_badge) * opacity;
        out_col = blend_premul(out_col, vec4(0.0, 0.0, 0.0, bsh));

        float bmask = 1.0 - smoothstep(-aa * 0.8, aa * 0.8, d_badge);
        if (bmask > 0.001) {
            vec3 badge_rgb = mix(vec3(1.0, 0.231, 0.188), vec3(1.0, 0.271, 0.227), is_dark_ui);
            out_col = blend_premul(out_col, vec4(badge_rgb, bmask * opacity));

            float rim = (1.0 - smoothstep(0.0, 1.0, abs(d_badge + 0.5))) * (contrast > 0.5 ? 0.55 : 0.18);
            out_col = blend_premul(out_col, vec4(1.0, 1.0, 1.0, rim * bmask * opacity));

            // Crisp SDF semibold digits inside badge capsule.
            float g_scale = badge_h * 0.62;
            float aa_g = aa / g_scale;
            float stroke = 0.088;
            float d_text = 10.0;
            int count_i = int(num_g + 0.5);
            if (count_i == 1) {
                d_text = sd_glyph(lp / g_scale, int(u_ov_digits.x + 0.5));
            } else if (count_i == 2) {
                float pitch = 0.58;
                d_text = min(
                    sd_glyph((lp / g_scale) - vec2(-pitch * 0.5, 0.0), int(u_ov_digits.x + 0.5)),
                    sd_glyph((lp / g_scale) - vec2(pitch * 0.5, 0.0), int(u_ov_digits.y + 0.5)));
            } else if (count_i >= 3) {
                float pitch = 0.54;
                d_text = min(
                    sd_glyph((lp / g_scale) - vec2(-pitch, 0.0), int(u_ov_digits.x + 0.5)),
                    min(sd_glyph((lp / g_scale), int(u_ov_digits.y + 0.5)),
                        sd_glyph((lp / g_scale) - vec2(pitch, 0.0), int(u_ov_digits.z + 0.5))));
            }
            float tmask = 1.0 - smoothstep(stroke - aa_g, stroke + aa_g, d_text);
            if (tmask > 0.001) {
                out_col = blend_premul(out_col, vec4(1.0, 1.0, 1.0, tmask * bmask * opacity));
            }
        }
    }

    frag_color = out_col;
}
)";

// Lightweight procedural shader for crisp 1 px zone dividers and the macOS
// drag-off cloud "poof" particle burst animation.
constexpr const char* kFxVertSrc = R"(#version 300 es
uniform vec2 u_fx_resolution;
uniform vec4 u_fx_rect; // (x, y, w, h)
out vec2 v_uv;

void main() {
    vec2 corners[4] = vec2[4](
        vec2(0.0, 0.0),
        vec2(1.0, 0.0),
        vec2(0.0, 1.0),
        vec2(1.0, 1.0)
    );
    vec2 c = corners[gl_VertexID];
    v_uv = c;
    vec2 p = u_fx_rect.xy + c * u_fx_rect.zw;
    vec2 ndc = vec2((p.x / u_fx_resolution.x) * 2.0 - 1.0,
                    1.0 - (p.y / u_fx_resolution.y) * 2.0);
    gl_Position = vec4(ndc, 0.0, 1.0);
}
)";

constexpr const char* kFxFragSrc = R"(#version 300 es
precision highp float;

in vec2 v_uv;
out vec4 frag_color;

uniform vec4 u_fx_color;
uniform vec2 u_fx_mode; // (mode: 0=solid divider, 1=poof cloud, progress 0..1)

void main() {
    if (u_fx_mode.x < 0.5) {
        frag_color = vec4(u_fx_color.rgb * u_fx_color.a, u_fx_color.a);
        return;
    }

    float t = clamp(u_fx_mode.y, 0.0, 1.0);
    vec2 p = v_uv * 2.0 - 1.0;
    float ease = 1.0 - pow(1.0 - t, 3.0);
    float fade = (1.0 - smoothstep(0.18, 1.0, t)) * smoothstep(0.0, 0.08, t + 0.04);

    // 7 overlapping expanding smoke puffs matching classic macOS dock poof.
    float cloud = 0.0;
    for (int i = 0; i < 7; ++i) {
        float fi = float(i);
        float angle = fi * 0.8975979 + (fi - 3.0) * 0.14;
        float dist = (0.14 + 0.56 * ease) * (0.68 + 0.32 * sin(fi * 2.1));
        vec2 c = (i == 6) ? vec2(0.0, 0.0) : vec2(cos(angle), sin(angle)) * dist;
        float r = (i == 6) ? (0.28 + 0.24 * ease) : (0.19 + 0.20 * ease);
        float d = length(p - c);
        float puff = 1.0 - smoothstep(r * 0.25, r, d);
        cloud = max(cloud, puff * (0.85 + 0.15 * sin(fi * 1.7)));
    }

    float a = clamp(cloud * fade * 0.88, 0.0, 1.0);
    vec3 col = mix(vec3(0.84, 0.86, 0.90), vec3(0.98, 0.99, 1.0), clamp(cloud, 0.0, 1.0));
    frag_color = vec4(col * a, a);
}
)";

EGLDisplay acquire_wayland_egl_display(wl_display* wl_disp) {
    const char* client_exts = eglQueryString(EGL_NO_DISPLAY, EGL_EXTENSIONS);
    if (client_exts != nullptr &&
        std::strstr(client_exts, "EGL_EXT_platform_wayland") != nullptr) {
        auto get_platform_display = reinterpret_cast<PFNEGLGETPLATFORMDISPLAYEXTPROC>(
            eglGetProcAddress("eglGetPlatformDisplayEXT"));
        if (get_platform_display != nullptr) {
            EGLDisplay disp =
                get_platform_display(EGL_PLATFORM_WAYLAND_EXT, wl_disp, nullptr);
            if (disp != EGL_NO_DISPLAY) {
                return disp;
            }
        }
    }

    if (client_exts != nullptr &&
        std::strstr(client_exts, "EGL_KHR_platform_wayland") != nullptr) {
        auto get_platform_display = reinterpret_cast<PFNEGLGETPLATFORMDISPLAYPROC>(
            eglGetProcAddress("eglGetPlatformDisplay"));
        if (get_platform_display != nullptr) {
            EGLDisplay disp = get_platform_display(EGL_PLATFORM_WAYLAND_KHR, wl_disp, nullptr);
            if (disp != EGL_NO_DISPLAY) {
                return disp;
            }
        }
    }

    return eglGetDisplay(reinterpret_cast<EGLNativeDisplayType>(wl_disp));
}

std::string read_gl_string(GLenum name) {
    const GLubyte* raw = glGetString(name);
    if (raw == nullptr) {
        return {};
    }
    return reinterpret_cast<const char*>(raw);
}

uint32_t compile_shader(GLenum stage, const char* source, std::string& error_out) {
    const uint32_t shader = glCreateShader(stage);
    if (shader == 0) {
        error_out = "glCreateShader returned 0";
        return 0;
    }
    glShaderSource(shader, 1, &source, nullptr);
    glCompileShader(shader);

    GLint ok = GL_FALSE;
    glGetShaderiv(shader, GL_COMPILE_STATUS, &ok);
    if (ok != GL_TRUE) {
        GLint log_len = 0;
        glGetShaderiv(shader, GL_INFO_LOG_LENGTH, &log_len);
        std::string log(static_cast<std::size_t>(std::max(log_len, 1)), '\0');
        glGetShaderInfoLog(shader, static_cast<GLsizei>(log.size()), nullptr, log.data());
        glDeleteShader(shader);
        error_out = "shader compile failed: " + log;
        return 0;
    }
    return shader;
}

uint32_t link_program(const char* vert_src, const char* frag_src, std::string& error_out) {
    const uint32_t vert = compile_shader(GL_VERTEX_SHADER, vert_src, error_out);
    if (vert == 0) {
        return 0;
    }
    const uint32_t frag = compile_shader(GL_FRAGMENT_SHADER, frag_src, error_out);
    if (frag == 0) {
        glDeleteShader(vert);
        return 0;
    }
    const uint32_t program = glCreateProgram();
    if (program == 0) {
        glDeleteShader(vert);
        glDeleteShader(frag);
        error_out = "glCreateProgram returned 0";
        return 0;
    }
    glAttachShader(program, vert);
    glAttachShader(program, frag);
    glLinkProgram(program);
    glDeleteShader(vert);
    glDeleteShader(frag);

    GLint ok = GL_FALSE;
    glGetProgramiv(program, GL_LINK_STATUS, &ok);
    if (ok != GL_TRUE) {
        GLint log_len = 0;
        glGetProgramiv(program, GL_INFO_LOG_LENGTH, &log_len);
        std::string log(static_cast<std::size_t>(std::max(log_len, 1)), '\0');
        glGetProgramInfoLog(program, static_cast<GLsizei>(log.size()), nullptr, log.data());
        glDeleteProgram(program);
        error_out = "shader link failed: " + log;
        return 0;
    }
    return program;
}

}  // namespace

std::vector<uint8_t> lanczos3_resize_rgba8(
    const uint8_t* src_rgba,
    int32_t src_w,
    int32_t src_h,
    int32_t dst_w,
    int32_t dst_h) {
    if (src_rgba == nullptr || src_w <= 0 || src_h <= 0 || dst_w <= 0 || dst_h <= 0) {
        return {};
    }

    const std::size_t src_pixels = static_cast<std::size_t>(src_w) * static_cast<std::size_t>(src_h);
    const std::size_t dst_pixels = static_cast<std::size_t>(dst_w) * static_cast<std::size_t>(dst_h);

    // Fast path when source matches target atlas slot size exactly: premultiply only.
    if (src_w == dst_w && src_h == dst_h) {
        std::vector<uint8_t> out(dst_pixels * 4U);
        for (std::size_t i = 0; i < src_pixels; ++i) {
            const float a = static_cast<float>(src_rgba[i * 4U + 3U]) / 255.0F;
            out[i * 4U + 0U] = clamp_u8((static_cast<float>(src_rgba[i * 4U + 0U]) / 255.0F) * a);
            out[i * 4U + 1U] = clamp_u8((static_cast<float>(src_rgba[i * 4U + 1U]) / 255.0F) * a);
            out[i * 4U + 2U] = clamp_u8((static_cast<float>(src_rgba[i * 4U + 2U]) / 255.0F) * a);
            out[i * 4U + 3U] = src_rgba[i * 4U + 3U];
        }
        return out;
    }

    const auto x_taps = build_lanczos_table(src_w, dst_w);
    const auto y_taps = build_lanczos_table(src_h, dst_h);

    // Pass 1: horizontal resample into premultiplied float buffer (src_h x dst_w).
    std::vector<float> tmp(
        static_cast<std::size_t>(src_h) * static_cast<std::size_t>(dst_w) * 4U, 0.0F);
    for (int32_t y = 0; y < src_h; ++y) {
        const std::size_t src_row = static_cast<std::size_t>(y) * static_cast<std::size_t>(src_w) * 4U;
        const std::size_t tmp_row = static_cast<std::size_t>(y) * static_cast<std::size_t>(dst_w) * 4U;
        for (int32_t x = 0; x < dst_w; ++x) {
            const TapWeight& tap = x_taps[static_cast<std::size_t>(x)];
            float r = 0.0F;
            float g = 0.0F;
            float b = 0.0F;
            float a = 0.0F;
            for (std::size_t k = 0; k < tap.weights.size(); ++k) {
                const float w = tap.weights[k];
                const std::size_t idx =
                    src_row + static_cast<std::size_t>(tap.start + static_cast<int32_t>(k)) * 4U;
                const float sa = static_cast<float>(src_rgba[idx + 3U]) / 255.0F;
                r += (static_cast<float>(src_rgba[idx + 0U]) / 255.0F) * sa * w;
                g += (static_cast<float>(src_rgba[idx + 1U]) / 255.0F) * sa * w;
                b += (static_cast<float>(src_rgba[idx + 2U]) / 255.0F) * sa * w;
                a += sa * w;
            }
            const std::size_t o = tmp_row + static_cast<std::size_t>(x) * 4U;
            tmp[o + 0U] = r;
            tmp[o + 1U] = g;
            tmp[o + 2U] = b;
            tmp[o + 3U] = a;
        }
    }

    // Pass 2: vertical resample with ringing clamp -> premultiplied RGBA8 output.
    std::vector<uint8_t> out(dst_pixels * 4U);
    for (int32_t y = 0; y < dst_h; ++y) {
        const TapWeight& tap = y_taps[static_cast<std::size_t>(y)];
        const std::size_t out_row = static_cast<std::size_t>(y) * static_cast<std::size_t>(dst_w) * 4U;
        for (int32_t x = 0; x < dst_w; ++x) {
            float r = 0.0F;
            float g = 0.0F;
            float b = 0.0F;
            float a = 0.0F;
            for (std::size_t k = 0; k < tap.weights.size(); ++k) {
                const float w = tap.weights[k];
                const int32_t sy = tap.start + static_cast<int32_t>(k);
                const std::size_t idx =
                    (static_cast<std::size_t>(sy) * static_cast<std::size_t>(dst_w) +
                     static_cast<std::size_t>(x)) *
                    4U;
                r += tmp[idx + 0U] * w;
                g += tmp[idx + 1U] * w;
                b += tmp[idx + 2U] * w;
                a += tmp[idx + 3U] * w;
            }
            const float ca = std::clamp(a, 0.0F, 1.0F);
            const std::size_t o = out_row + static_cast<std::size_t>(x) * 4U;
            out[o + 0U] = clamp_u8(std::clamp(r, 0.0F, ca));
            out[o + 1U] = clamp_u8(std::clamp(g, 0.0F, ca));
            out[o + 2U] = clamp_u8(std::clamp(b, 0.0F, ca));
            out[o + 3U] = clamp_u8(ca);
        }
    }
    return out;
}

DockEglCore::~DockEglCore() {
    shutdown();
}

bool DockEglCore::init_display(std::uintptr_t wl_display_ptr) {
    shutdown();
    last_error_.clear();

    if (wl_display_ptr == 0) {
        last_error_ = "null wl_display pointer";
        return false;
    }

    auto* wl_disp = reinterpret_cast<wl_display*>(wl_display_ptr);
    egl_display_ = acquire_wayland_egl_display(wl_disp);
    if (egl_display_ == EGL_NO_DISPLAY) {
        last_error_ = "failed to acquire Wayland EGLDisplay";
        return false;
    }

    EGLint major = 0;
    EGLint minor = 0;
    if (eglInitialize(egl_display_, &major, &minor) != EGL_TRUE) {
        last_error_ = "eglInitialize failed";
        egl_display_ = EGL_NO_DISPLAY;
        return false;
    }

    if (eglBindAPI(EGL_OPENGL_ES_API) != EGL_TRUE) {
        last_error_ = "eglBindAPI(EGL_OPENGL_ES_API) failed";
        shutdown();
        return false;
    }

    constexpr EGLint kConfigAttribs[] = {
        EGL_SURFACE_TYPE, EGL_WINDOW_BIT,
        EGL_RENDERABLE_TYPE, EGL_OPENGL_ES3_BIT,
        EGL_RED_SIZE, 8,
        EGL_GREEN_SIZE, 8,
        EGL_BLUE_SIZE, 8,
        EGL_ALPHA_SIZE, 8,
        EGL_NONE,
    };

    EGLint num_configs = 0;
    if (eglChooseConfig(egl_display_, kConfigAttribs, &egl_config_, 1, &num_configs) != EGL_TRUE ||
        num_configs < 1) {
        last_error_ = "no RGBA8888 OpenGL ES 3 EGLConfig available";
        shutdown();
        return false;
    }

    constexpr EGLint kContextAttribs[] = {
        EGL_CONTEXT_CLIENT_VERSION, 3,
        EGL_NONE,
    };

    egl_context_ = eglCreateContext(egl_display_, egl_config_, EGL_NO_CONTEXT, kContextAttribs);
    if (egl_context_ == EGL_NO_CONTEXT) {
        last_error_ = "eglCreateContext(GLES3) failed";
        shutdown();
        return false;
    }

    if (eglMakeCurrent(egl_display_, EGL_NO_SURFACE, EGL_NO_SURFACE, egl_context_) == EGL_TRUE) {
        query_gl_strings();
        eglMakeCurrent(egl_display_, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
    }

    return true;
}

bool DockEglCore::create_surface(std::uintptr_t wl_surface_ptr,
                                 int32_t width_px,
                                 int32_t height_px) {
    last_error_.clear();

    if (!is_ready()) {
        last_error_ = "EGL display/context not initialized";
        return false;
    }
    if (wl_surface_ptr == 0) {
        last_error_ = "null wl_surface pointer";
        return false;
    }
    if (width_px <= 0 || height_px <= 0) {
        last_error_ = "surface dimensions must be positive";
        return false;
    }

    destroy_surface();

    auto* wl_surf = reinterpret_cast<wl_surface*>(wl_surface_ptr);
    egl_window_ = wl_egl_window_create(wl_surf, width_px, height_px);
    if (egl_window_ == nullptr) {
        last_error_ = "wl_egl_window_create failed";
        return false;
    }

    egl_surface_ = eglCreateWindowSurface(
        egl_display_,
        egl_config_,
        reinterpret_cast<EGLNativeWindowType>(egl_window_),
        nullptr);
    if (egl_surface_ == EGL_NO_SURFACE) {
        last_error_ = "eglCreateWindowSurface failed";
        wl_egl_window_destroy(egl_window_);
        egl_window_ = nullptr;
        return false;
    }

    buffer_width_ = width_px;
    buffer_height_ = height_px;

    if (!ensure_current()) {
        last_error_ = "eglMakeCurrent failed for new surface";
        destroy_surface();
        return false;
    }

    swap_interval_zero_ = (eglSwapInterval(egl_display_, 0) == EGL_TRUE);
    if (!swap_interval_zero_) {
        last_error_ = "eglSwapInterval(0) failed";
        destroy_surface();
        return false;
    }

    query_gl_strings();
    if (!ensure_shader_resources()) {
        destroy_surface();
        return false;
    }

    return true;
}

void DockEglCore::resize_surface(int32_t width_px, int32_t height_px) {
    if (egl_window_ == nullptr || width_px <= 0 || height_px <= 0) {
        return;
    }
    if (width_px == buffer_width_ && height_px == buffer_height_) {
        return;
    }
    wl_egl_window_resize(egl_window_, width_px, height_px, 0, 0);
    buffer_width_ = width_px;
    buffer_height_ = height_px;
}

void DockEglCore::destroy_surface() {
    if (egl_display_ != EGL_NO_DISPLAY && egl_surface_ != EGL_NO_SURFACE) {
        if (eglGetCurrentSurface(EGL_DRAW) == egl_surface_) {
            eglMakeCurrent(egl_display_, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
        }
        eglDestroySurface(egl_display_, egl_surface_);
        egl_surface_ = EGL_NO_SURFACE;
    }
    if (egl_window_ != nullptr) {
        wl_egl_window_destroy(egl_window_);
        egl_window_ = nullptr;
    }
    buffer_width_ = 0;
    buffer_height_ = 0;
    swap_interval_zero_ = false;
}

void DockEglCore::shutdown() {
    if (egl_display_ != EGL_NO_DISPLAY && egl_context_ != EGL_NO_CONTEXT) {
        if (eglMakeCurrent(egl_display_, egl_surface_, egl_surface_, egl_context_) == EGL_TRUE) {
            destroy_atlas_resources();
            destroy_shader_resources();
            eglMakeCurrent(egl_display_, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
        }
    }
    // Always reset GL object handles and cached atlas metadata even if eglMakeCurrent failed,
    // so reinitializing the renderer never observes stale IDs.
    atlas_tex_ = 0;
    atlas_slot_px_ = 0;
    atlas_max_slots_ = 0;
    empty_vao_ = 0;
    fx_program_ = 0;
    overlay_program_ = 0;
    icon_program_ = 0;
    chrome_program_ = 0;
    destroy_surface();
    if (egl_display_ != EGL_NO_DISPLAY) {
        if (egl_context_ != EGL_NO_CONTEXT) {
            eglDestroyContext(egl_display_, egl_context_);
            egl_context_ = EGL_NO_CONTEXT;
        }
        eglTerminate(egl_display_);
        egl_display_ = EGL_NO_DISPLAY;
    }
    egl_config_ = nullptr;
    frame_count_ = 0;
    gl_vendor_.clear();
    gl_renderer_.clear();
    gl_version_.clear();
    eglReleaseThread();
}

bool DockEglCore::init_icon_atlas(int32_t slot_px, int32_t max_slots) {
    last_error_.clear();
    if (!is_ready() || !has_surface()) {
        last_error_ = "cannot allocate icon atlas without active surface";
        return false;
    }
    if (slot_px <= 0 || max_slots <= 0) {
        last_error_ = "icon atlas dimensions must be positive";
        return false;
    }
    if (atlas_tex_ != 0 && atlas_slot_px_ == slot_px && atlas_max_slots_ == max_slots) {
        return true;
    }
    if (!ensure_current()) {
        last_error_ = "eglMakeCurrent failed before atlas allocation";
        return false;
    }

    destroy_atlas_resources();

    uint32_t tex = 0;
    glGenTextures(1, &tex);
    glBindTexture(GL_TEXTURE_2D_ARRAY, tex);
    glTexParameteri(GL_TEXTURE_2D_ARRAY, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D_ARRAY, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D_ARRAY, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D_ARRAY, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    glTexStorage3D(GL_TEXTURE_2D_ARRAY, 1, GL_RGBA8, slot_px, slot_px, max_slots);
    glBindTexture(GL_TEXTURE_2D_ARRAY, 0);

    const GLenum err = glGetError();
    if (err != GL_NO_ERROR) {
        glDeleteTextures(1, &tex);
        last_error_ = "glTexStorage3D failed for icon atlas";
        return false;
    }

    atlas_tex_ = tex;
    atlas_slot_px_ = slot_px;
    atlas_max_slots_ = max_slots;
    return true;
}

bool DockEglCore::upload_icon_rgba8(
    uint32_t slot,
    int32_t src_w,
    int32_t src_h,
    const uint8_t* src_rgba,
    std::size_t byte_len) {
    last_error_.clear();
    if (atlas_tex_ == 0 || atlas_max_slots_ <= 0 ||
        slot >= static_cast<uint32_t>(atlas_max_slots_)) {
        last_error_ = "icon atlas slot out of bounds or uninitialized";
        return false;
    }
    if (src_rgba == nullptr || src_w <= 0 || src_h <= 0) {
        last_error_ = "invalid icon source buffer";
        return false;
    }
    const std::size_t expected =
        static_cast<std::size_t>(src_w) * static_cast<std::size_t>(src_h) * 4U;
    if (byte_len < expected) {
        last_error_ = "icon source byte length smaller than width*height*4";
        return false;
    }
    if (!ensure_current()) {
        last_error_ = "eglMakeCurrent failed before icon upload";
        return false;
    }

    const std::vector<uint8_t> resized =
        lanczos3_resize_rgba8(src_rgba, src_w, src_h, atlas_slot_px_, atlas_slot_px_);
    if (resized.empty()) {
        last_error_ = "lanczos3_resize_rgba8 returned empty buffer";
        return false;
    }

    glBindTexture(GL_TEXTURE_2D_ARRAY, atlas_tex_);
    glPixelStorei(GL_UNPACK_ALIGNMENT, 4);
    glTexSubImage3D(
        GL_TEXTURE_2D_ARRAY,
        0,
        0,
        0,
        static_cast<GLint>(slot),
        atlas_slot_px_,
        atlas_slot_px_,
        1,
        GL_RGBA,
        GL_UNSIGNED_BYTE,
        resized.data());
    glBindTexture(GL_TEXTURE_2D_ARRAY, 0);
    return true;
}

bool DockEglCore::render_frame(const FrameDrawParams& params) {
    last_error_.clear();

    if (!is_ready() || !has_surface()) {
        last_error_ = "cannot render without initialized surface";
        return false;
    }

    if (params.width_px > 0 && params.height_px > 0) {
        resize_surface(params.width_px, params.height_px);
    }

    if (!ensure_current()) {
        last_error_ = "eglMakeCurrent failed before draw";
        return false;
    }

    if (!ensure_shader_resources()) {
        return false;
    }

    const float logical_w = (params.logical_width > 0.0F)
                                ? params.logical_width
                                : static_cast<float>(buffer_width_) / std::max(params.scale, 0.25F);
    const float logical_h = (params.logical_height > 0.0F)
                                ? params.logical_height
                                : static_cast<float>(buffer_height_) / std::max(params.scale, 0.25F);

    glViewport(0, 0, buffer_width_, buffer_height_);
    glDisable(GL_DEPTH_TEST);
    glDisable(GL_BLEND);
    glClearColor(
        params.clear_color.r,
        params.clear_color.g,
        params.clear_color.b,
        params.clear_color.a);
    glClear(GL_COLOR_BUFFER_BIT);

    if (params.capsule.opacity > 0.001F || params.pill.opacity > 0.001F) {
        glUseProgram(chrome_program_);
        glBindVertexArray(empty_vao_);
        glUniform2f(u_resolution_, logical_w, logical_h);
        glUniform4f(u_capsule_, params.capsule.x, params.capsule.y, params.capsule.w, params.capsule.h);
        glUniform2f(u_capsule_meta_, params.capsule.radius, params.capsule.opacity);
        glUniform4f(u_pill_, params.pill.x, params.pill.y, params.pill.w, params.pill.h);
        glUniform1f(u_pill_opacity_, params.pill.opacity);
        glUniform4f(
            u_style_,
            static_cast<float>(params.material),
            static_cast<float>(params.appearance),
            params.reduce_transparency ? 1.0F : 0.0F,
            params.increase_contrast ? 1.0F : 0.0F);
        glDrawArrays(GL_TRIANGLES, 0, 3);
        glBindVertexArray(0);
    }

    // Zone divider pass (crisp 1 logical px hairline inside glass capsule).
    if (params.dividers != nullptr && params.divider_count > 0 &&
        params.capsule.opacity > 0.001F) {
        glEnable(GL_BLEND);
        glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
        glUseProgram(fx_program_);
        glBindVertexArray(empty_vao_);
        glUniform2f(u_fx_resolution_, logical_w, logical_h);
        const bool is_dark = (params.appearance != 0);
        const float div_rgb = is_dark ? 1.0F : 0.0F;
        const float div_alpha =
            (params.increase_contrast ? 0.22F : 0.11F) * params.capsule.opacity;
        glUniform4f(u_fx_color_, div_rgb, div_rgb, div_rgb, div_alpha);
        glUniform2f(u_fx_mode_, 0.0F, 0.0F);
        for (std::size_t i = 0; i < params.divider_count; ++i) {
            const DividerDrawParams& d = params.dividers[i];
            if (d.w <= 0.0F || d.h <= 0.0F) {
                continue;
            }
            glUniform4f(u_fx_rect_, d.x, d.y, d.w, d.h);
            glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
        }
        glBindVertexArray(0);
        glDisable(GL_BLEND);
    }

    // Icon pass (strictly above glass chrome, never blurred or refracted).
    if (atlas_tex_ != 0 && params.tiles != nullptr && params.tile_count > 0 &&
        params.capsule.opacity > 0.001F) {
        glEnable(GL_BLEND);
        glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);

        glUseProgram(icon_program_);
        glBindVertexArray(empty_vao_);
        glActiveTexture(GL_TEXTURE0);
        glBindTexture(GL_TEXTURE_2D_ARRAY, atlas_tex_);
        glUniform1i(u_icon_atlas_, 0);
        glUniform2f(u_icon_resolution_, logical_w, logical_h);
        glUniform3f(u_icon_tint_, params.tint_r, params.tint_g, params.tint_b);
        glUniform2f(
            u_icon_style_,
            static_cast<float>(params.icon_style),
            static_cast<float>(params.appearance));

        for (std::size_t i = 0; i < params.tile_count; ++i) {
            const TileDrawParams& t = params.tiles[i];
            if (t.size <= 1.0F || t.opacity <= 0.001F || atlas_max_slots_ <= 0 ||
                t.atlas_slot >= static_cast<uint32_t>(atlas_max_slots_)) {
                continue;
            }
            const float draw_scale = t.is_pressed ? 0.96F : 1.0F;
            const float draw_size = t.size * draw_scale;
            const float offset_fix = (t.size - draw_size) * 0.5F;
            const float tx = t.x + offset_fix;
            const float ty = t.y + offset_fix - t.bounce_offset_y;

            const float dot_x = draw_size * 0.5F;
            const float dot_y = draw_size + 4.5F + t.bounce_offset_y;
            const float dot_flags =
                (params.increase_contrast ? 1.0F : 0.0F) + (t.is_urgent ? 2.0F : 0.0F);
            const float icon_dim = (t.is_minimized && params.dim_minimized) ? 0.60F : 1.0F;

            glUniform4f(u_icon_rect_, tx, ty, draw_size, 4.0F);
            glUniform4f(
                u_icon_meta_,
                static_cast<float>(t.atlas_slot),
                t.opacity * params.capsule.opacity,
                t.is_pressed ? 1.0F : 0.0F,
                (t.is_running && params.show_indicators) ? 1.0F : 0.0F);
            glUniform4f(u_icon_dot_, dot_x, dot_y, dot_flags, icon_dim);
            glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
        }

        // Overlay pass: unread badge pills and progress bars (only drawn on tiles that need them).
        glUseProgram(overlay_program_);
        glUniform2f(u_ov_resolution_, logical_w, logical_h);
        for (std::size_t i = 0; i < params.tile_count; ++i) {
            const TileDrawParams& t = params.tiles[i];
            const bool show_badge = t.badge_visible && t.badge_count > 0;
            const bool show_progress = t.progress_visible;
            if ((!show_badge && !show_progress) || t.size <= 1.0F || t.opacity <= 0.001F) {
                continue;
            }
            const float draw_scale = t.is_pressed ? 0.96F : 1.0F;
            const float draw_size = t.size * draw_scale;
            const float offset_fix = (t.size - draw_size) * 0.5F;
            const float tx = t.x + offset_fix;
            const float ty = t.y + offset_fix - t.bounce_offset_y;
            const float badge_h = std::clamp(draw_size * 0.34F, 15.0F, 22.0F);
            const float ov_pad = std::max(badge_h * 0.90F, 12.0F);

            float g0 = 0.0F;
            float g1 = 0.0F;
            float g2 = 0.0F;
            float num_g = 0.0F;
            if (show_badge) {
                if (t.badge_count <= 9) {
                    g0 = static_cast<float>(t.badge_count);
                    num_g = 1.0F;
                } else if (t.badge_count <= 99) {
                    g0 = static_cast<float>(t.badge_count / 10);
                    g1 = static_cast<float>(t.badge_count % 10);
                    num_g = 2.0F;
                } else {
                    g0 = 9.0F;
                    g1 = 9.0F;
                    g2 = 10.0F;  // '+'
                    num_g = 3.0F;
                }
            }

            glUniform4f(u_ov_rect_, tx, ty, draw_size, ov_pad);
            glUniform4f(
                u_ov_badge_,
                show_badge ? 1.0F : 0.0F,
                static_cast<float>(params.appearance),
                t.opacity * params.capsule.opacity,
                params.increase_contrast ? 1.0F : 0.0F);
            glUniform4f(u_ov_digits_, g0, g1, g2, num_g);
            const float safe_progress =
                std::isfinite(t.progress) ? std::clamp(t.progress, 0.0F, 1.0F) : 0.0F;
            glUniform2f(
                u_ov_progress_,
                safe_progress,
                show_progress ? 1.0F : 0.0F);
            glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
        }

        glBindTexture(GL_TEXTURE_2D_ARRAY, 0);
        glBindVertexArray(0);
        glDisable(GL_BLEND);
    }

    // Drag-off removal cloud "poof" burst pass.
    if (params.poof.active && std::isfinite(params.poof.progress) &&
        params.poof.progress >= 0.0F && params.poof.progress <= 1.0F) {
        const float poof_span = 96.0F;
        glEnable(GL_BLEND);
        glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
        glUseProgram(fx_program_);
        glBindVertexArray(empty_vao_);
        glUniform2f(u_fx_resolution_, logical_w, logical_h);
        glUniform4f(
            u_fx_rect_,
            params.poof.x - poof_span * 0.5F,
            params.poof.y - poof_span * 0.5F,
            poof_span,
            poof_span);
        glUniform4f(u_fx_color_, 1.0F, 1.0F, 1.0F, 1.0F);
        glUniform2f(u_fx_mode_, 1.0F, params.poof.progress);
        glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
        glBindVertexArray(0);
        glDisable(GL_BLEND);
    }

    if (eglSwapBuffers(egl_display_, egl_surface_) != EGL_TRUE) {
        last_error_ = "eglSwapBuffers failed";
        return false;
    }

    ++frame_count_;
    return true;
}

bool DockEglCore::ensure_current() const {
    if (eglGetCurrentContext() == egl_context_ &&
        eglGetCurrentSurface(EGL_DRAW) == egl_surface_) {
        return true;
    }
    return eglMakeCurrent(egl_display_, egl_surface_, egl_surface_, egl_context_) == EGL_TRUE;
}

bool DockEglCore::supports_dmabuf_import() const noexcept {
    if (egl_display_ == EGL_NO_DISPLAY) {
        return false;
    }
    const char* exts = eglQueryString(egl_display_, EGL_EXTENSIONS);
    return exts != nullptr &&
           std::strstr(exts, "EGL_EXT_image_dma_buf_import") != nullptr &&
           std::strstr(exts, "EGL_KHR_image_base") != nullptr;
}

bool DockEglCore::readback_dmabuf_preview_rgba8(
    int32_t fd,
    uint32_t fourcc,
    uint32_t width,
    uint32_t height,
    uint32_t stride,
    uint32_t offset,
    uint64_t modifier,
    uint32_t dst_w,
    uint32_t dst_h,
    std::vector<uint8_t>& out_rgba) {
    last_error_.clear();
    if (!is_ready() || !has_surface() || !supports_dmabuf_import()) {
        last_error_ = "DMA-BUF EGLImage import unavailable";
        return false;
    }
    if (fd < 0 || width == 0 || height == 0 || dst_w == 0 || dst_h == 0 ||
        width > 8192U || height > 8192U || dst_w > 1024U || dst_h > 1024U) {
        last_error_ = "invalid DMA-BUF dimensions or fd";
        return false;
    }
    if (!ensure_current()) {
        last_error_ = "eglMakeCurrent failed for DMA-BUF import";
        return false;
    }

    auto create_img = reinterpret_cast<PFNEGLCREATEIMAGEKHRPROC>(
        eglGetProcAddress("eglCreateImageKHR"));
    auto destroy_img = reinterpret_cast<PFNEGLDESTROYIMAGEKHRPROC>(
        eglGetProcAddress("eglDestroyImageKHR"));
    auto image_target_tex = reinterpret_cast<PFNGLEGLIMAGETARGETTEXTURE2DOESPROC>(
        eglGetProcAddress("glEGLImageTargetTexture2DOES"));
    if (create_img == nullptr || destroy_img == nullptr || image_target_tex == nullptr) {
        last_error_ = "missing EGLImageKHR/OES extension entrypoints";
        return false;
    }

    constexpr uint64_t kInvalidMod = 0x00ffffffffffffffULL;
    EGLint attribs[24]{};
    std::size_t n = 0;
    attribs[n++] = EGL_WIDTH;
    attribs[n++] = static_cast<EGLint>(width);
    attribs[n++] = EGL_HEIGHT;
    attribs[n++] = static_cast<EGLint>(height);
    attribs[n++] = EGL_LINUX_DRM_FOURCC_EXT;
    attribs[n++] = static_cast<EGLint>(fourcc);
    attribs[n++] = EGL_DMA_BUF_PLANE0_FD_EXT;
    attribs[n++] = fd;
    attribs[n++] = EGL_DMA_BUF_PLANE0_OFFSET_EXT;
    attribs[n++] = static_cast<EGLint>(offset);
    attribs[n++] = EGL_DMA_BUF_PLANE0_PITCH_EXT;
    attribs[n++] = static_cast<EGLint>(stride);
    if (modifier != kInvalidMod) {
        attribs[n++] = EGL_DMA_BUF_PLANE0_MODIFIER_LO_EXT;
        attribs[n++] = static_cast<EGLint>(modifier & 0xffffffffULL);
        attribs[n++] = EGL_DMA_BUF_PLANE0_MODIFIER_HI_EXT;
        attribs[n++] = static_cast<EGLint>((modifier >> 32U) & 0xffffffffULL);
    }
    attribs[n++] = EGL_NONE;

    EGLImageKHR img = create_img(
        egl_display_, EGL_NO_CONTEXT, EGL_LINUX_DMA_BUF_EXT, nullptr, attribs);
    if (img == EGL_NO_IMAGE_KHR) {
        last_error_ = "eglCreateImageKHR(DMA-BUF) failed";
        return false;
    }

    uint32_t tex = 0;
    uint32_t fbo = 0;
    glGenTextures(1, &tex);
    glBindTexture(GL_TEXTURE_2D, tex);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    image_target_tex(GL_TEXTURE_2D, img);

    glGenFramebuffers(1, &fbo);
    glBindFramebuffer(GL_READ_FRAMEBUFFER, fbo);
    glFramebufferTexture2D(GL_READ_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, tex, 0);

    bool ok = (glCheckFramebufferStatus(GL_READ_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE);
    if (ok) {
        std::vector<uint8_t> full(
            static_cast<std::size_t>(width) * static_cast<std::size_t>(height) * 4U);
        glPixelStorei(GL_PACK_ALIGNMENT, 4);
        glReadPixels(
            0,
            0,
            static_cast<GLsizei>(width),
            static_cast<GLsizei>(height),
            GL_RGBA,
            GL_UNSIGNED_BYTE,
            full.data());
        ok = (glGetError() == GL_NO_ERROR);
        if (ok) {
            out_rgba = lanczos3_resize_rgba8(
                full.data(),
                static_cast<int32_t>(width),
                static_cast<int32_t>(height),
                static_cast<int32_t>(dst_w),
                static_cast<int32_t>(dst_h));
            ok = !out_rgba.empty();
        }
    }

    glBindFramebuffer(GL_READ_FRAMEBUFFER, 0);
    glDeleteFramebuffers(1, &fbo);
    glBindTexture(GL_TEXTURE_2D, 0);
    glDeleteTextures(1, &tex);
    destroy_img(egl_display_, img);
    return ok;
}

bool DockEglCore::ensure_shader_resources() {
    if (chrome_program_ != 0 && icon_program_ != 0 && overlay_program_ != 0 &&
        fx_program_ != 0 && empty_vao_ != 0) {
        return true;
    }

    const uint32_t chrome_prog = link_program(kFullscreenVertSrc, kDockChromeFragSrc, last_error_);
    if (chrome_prog == 0) {
        return false;
    }
    const uint32_t icon_prog = link_program(kIconVertSrc, kIconFragSrc, last_error_);
    if (icon_prog == 0) {
        glDeleteProgram(chrome_prog);
        return false;
    }
    const uint32_t overlay_prog = link_program(kOverlayVertSrc, kOverlayFragSrc, last_error_);
    if (overlay_prog == 0) {
        glDeleteProgram(icon_prog);
        glDeleteProgram(chrome_prog);
        return false;
    }
    const uint32_t fx_prog = link_program(kFxVertSrc, kFxFragSrc, last_error_);
    if (fx_prog == 0) {
        glDeleteProgram(overlay_prog);
        glDeleteProgram(icon_prog);
        glDeleteProgram(chrome_prog);
        return false;
    }

    // Release shader compiler caches right after linking to reduce driver RAM.
    glReleaseShaderCompiler();

    uint32_t vao = 0;
    glGenVertexArrays(1, &vao);

    chrome_program_ = chrome_prog;
    icon_program_ = icon_prog;
    overlay_program_ = overlay_prog;
    fx_program_ = fx_prog;
    empty_vao_ = vao;

    u_resolution_ = glGetUniformLocation(chrome_prog, "u_resolution");
    u_capsule_ = glGetUniformLocation(chrome_prog, "u_capsule");
    u_capsule_meta_ = glGetUniformLocation(chrome_prog, "u_capsule_meta");
    u_pill_ = glGetUniformLocation(chrome_prog, "u_pill");
    u_pill_opacity_ = glGetUniformLocation(chrome_prog, "u_pill_opacity");
    u_style_ = glGetUniformLocation(chrome_prog, "u_style");

    u_icon_resolution_ = glGetUniformLocation(icon_prog, "u_icon_resolution");
    u_icon_rect_ = glGetUniformLocation(icon_prog, "u_icon_rect");
    u_icon_meta_ = glGetUniformLocation(icon_prog, "u_icon_meta");
    u_icon_tint_ = glGetUniformLocation(icon_prog, "u_icon_tint");
    u_icon_style_ = glGetUniformLocation(icon_prog, "u_icon_style");
    u_icon_atlas_ = glGetUniformLocation(icon_prog, "u_icon_atlas");
    u_icon_dot_ = glGetUniformLocation(icon_prog, "u_icon_dot");

    u_ov_resolution_ = glGetUniformLocation(overlay_prog, "u_ov_resolution");
    u_ov_rect_ = glGetUniformLocation(overlay_prog, "u_ov_rect");
    u_ov_badge_ = glGetUniformLocation(overlay_prog, "u_ov_badge");
    u_ov_digits_ = glGetUniformLocation(overlay_prog, "u_ov_digits");
    u_ov_progress_ = glGetUniformLocation(overlay_prog, "u_ov_progress");

    u_fx_resolution_ = glGetUniformLocation(fx_prog, "u_fx_resolution");
    u_fx_rect_ = glGetUniformLocation(fx_prog, "u_fx_rect");
    u_fx_color_ = glGetUniformLocation(fx_prog, "u_fx_color");
    u_fx_mode_ = glGetUniformLocation(fx_prog, "u_fx_mode");
    return true;
}

void DockEglCore::destroy_shader_resources() {
    if (empty_vao_ != 0) {
        glDeleteVertexArrays(1, &empty_vao_);
        empty_vao_ = 0;
    }
    if (fx_program_ != 0) {
        glDeleteProgram(fx_program_);
        fx_program_ = 0;
    }
    if (overlay_program_ != 0) {
        glDeleteProgram(overlay_program_);
        overlay_program_ = 0;
    }
    if (icon_program_ != 0) {
        glDeleteProgram(icon_program_);
        icon_program_ = 0;
    }
    if (chrome_program_ != 0) {
        glDeleteProgram(chrome_program_);
        chrome_program_ = 0;
    }
}

void DockEglCore::destroy_atlas_resources() {
    if (atlas_tex_ != 0) {
        glDeleteTextures(1, &atlas_tex_);
        atlas_tex_ = 0;
    }
    atlas_slot_px_ = 0;
    atlas_max_slots_ = 0;
}

void DockEglCore::query_gl_strings() {
    gl_vendor_ = read_gl_string(GL_VENDOR);
    gl_renderer_ = read_gl_string(GL_RENDERER);
    gl_version_ = read_gl_string(GL_VERSION);
}

}  // namespace hyprlithic::dock
