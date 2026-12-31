#include "m3_shapes.hpp"

#include <algorithm>
#include <cmath>

namespace hyprlithic::render {

namespace {

constexpr float kPi = 3.14159265359f;
constexpr float kTau = 6.28318530718f;

float length2(float x, float y) {
    return std::sqrt(x * x + y * y);
}

float box_dist(float px, float py, float hx, float hy) {
    const float qx = std::abs(px) - hx;
    const float qy = std::abs(py) - hy;
    const float inside = std::min(std::max(qx, qy), 0.0f);
    const float outside = length2(std::max(qx, 0.0f), std::max(qy, 0.0f));
    return inside + outside;
}

float sd_round_box(float px, float py, float bx, float by, float r) {
    const float cr = std::clamp(r, 0.0f, std::min(bx, by));
    const float qx = std::abs(px) - bx + cr;
    const float qy = std::abs(py) - by + cr;
    return length2(std::max(qx, 0.0f), std::max(qy, 0.0f)) + std::min(std::max(qx, qy), 0.0f) - cr;
}

float sd_round_box4(float px, float py, float bx, float by,
                    float tl, float tr, float br, float bl) {
    const float r_raw = (px > 0.0f) ? ((py > 0.0f) ? br : tr) : ((py > 0.0f) ? bl : tl);
    return sd_round_box(px, py, bx, by, r_raw);
}

float sd_ngon(float px, float py, float r, float n, float round_amt) {
    const float an = kTau / n;
    const float a = std::atan2(px, -py);
    float bn = std::fmod(a + an * 0.5f, an);
    if (bn < 0.0f) {
        bn += an;
    }
    bn -= an * 0.5f;
    return length2(px, py) * std::cos(bn) - (r - round_amt) - round_amt;
}

float sd_polar_wave(float px, float py, float base_r, float amp, float lobes, float phase, float sharpness) {
    const float r = length2(px, py);
    const float a = std::atan2(py, px);
    float w = std::cos(lobes * a + phase);
    if (sharpness != 1.0f) {
        const float sgn = w < 0.0f ? -1.0f : (w > 0.0f ? 1.0f : 0.0f);
        w = sgn * std::pow(std::abs(w), sharpness);
    }
    return r - (base_r + amp * w);
}

float sd_eq_triangle(float px, float py, float r) {
    constexpr float k = 1.73205080757f;
    float x = std::abs(px) - r;
    float y = py + r / k;
    if (x + k * y > 0.0f) {
        const float nx = (x - k * y) * 0.5f;
        const float ny = (-k * x - y) * 0.5f;
        x = nx;
        y = ny;
    }
    x -= std::clamp(x, -2.0f * r, 0.0f);
    const float sgn = y < 0.0f ? -1.0f : (y > 0.0f ? 1.0f : 0.0f);
    return -length2(x, y) * sgn;
}

float sd_diamond(float px, float py, float bx, float by, float r) {
    const float apx = std::abs(px);
    const float apy = std::abs(py);
    const float blen = std::max(length2(bx, by), 1e-5f);
    return (apx * by + apy * bx) / blen - (bx * by) / blen - r;
}

float sd_heart(float px, float py) {
    float qx = std::abs(px * 2.3f);
    float qy = py * -2.3f + 0.55f;
    if (qy + qx > 1.0f) {
        return (length2(qx - 0.25f, qy - 0.75f) - 0.35355339f) / 2.3f;
    }
    const float dx1 = qx;
    const float dy1 = qy - 1.0f;
    const float d1 = dx1 * dx1 + dy1 * dy1;
    const float t = 0.5f * std::max(qx + qy, 0.0f);
    const float dx2 = qx - t;
    const float dy2 = qy - t;
    const float d2 = dx2 * dx2 + dy2 * dy2;
    const float sgn = (qx - qy) < 0.0f ? -1.0f : ((qx - qy) > 0.0f ? 1.0f : 0.0f);
    return (std::sqrt(std::min(d1, d2)) * sgn) / 2.3f;
}

float fillet_dist(float px, float py, float s, float cx, float cy, float bx, float by, float hx, float hy) {
    return std::max(box_dist(px - bx, py - by, hx, hy), -(length2(px - cx, py - cy) - s));
}

} // namespace

float rounded_rect_sdf(float px, float py, float half_w, float half_h,
                       const float radii[4], float superellipse_n) {
    const float r_raw = (px > 0.0f) ? ((py > 0.0f) ? radii[2] : radii[1])
                                    : ((py > 0.0f) ? radii[3] : radii[0]);
    const float r = std::clamp(r_raw, 0.0f, std::min(half_w, half_h));
    const float qx = std::abs(px) - half_w + r;
    const float qy = std::abs(py) - half_h + r;
    if (superellipse_n > 2.05f && r > 0.5f && qx > 0.0f && qy > 0.0f) {
        const float n = std::clamp(superellipse_n, 2.0f, 8.0f);
        const float kx = std::clamp(qx / r, 0.0f, 2.0f);
        const float ky = std::clamp(qy / r, 0.0f, 2.0f);
        const float dnorm = std::pow(std::pow(kx, n) + std::pow(ky, n), 1.0f / n);
        return (dnorm - 1.0f) * r;
    }
    return std::min(std::max(qx, qy), 0.0f) + length2(std::max(qx, 0.0f), std::max(qy, 0.0f)) - r;
}

float tab_fillet_sdf(float px, float py, float w, float h,
                     const float radii[4],
                     const float flares[2],
                     const float hangs[2],
                     float edge) {
    const float qx = px + w * 0.5f;
    const float qy = py + h * 0.5f;
    const float hang = std::max(hangs[0], hangs[1]);
    const bool vert = edge > 1.5f;
    const float along = vert ? h : w;
    const float depth = std::max(1.0f, (vert ? w : h) - hang);

    const float u = vert ? qy : qx;
    const float v = edge < 0.5f ? qy : edge < 1.5f ? (h - qy) : edge < 2.5f ? qx : (w - qx);

    const float lo_x = edge < 0.5f ? flares[0] : edge < 1.5f ? flares[0] : edge < 2.5f ? 0.0f : (w - depth);
    const float lo_y = edge < 0.5f ? 0.0f : edge < 1.5f ? (h - depth) : edge < 2.5f ? flares[0] : flares[0];
    const float hi_x = edge < 0.5f ? (along - flares[1]) : edge < 1.5f ? (along - flares[1]) : edge < 2.5f ? depth : w;
    const float hi_y = edge < 0.5f ? depth : edge < 1.5f ? h : edge < 2.5f ? (along - flares[1]) : (along - flares[1]);

    float d = 1e6f;
    if ((hi_x - lo_x) > 0.01f && (hi_y - lo_y) > 0.01f) {
        d = rounded_rect_sdf(qx - (lo_x + hi_x) * 0.5f,
                             qy - (lo_y + hi_y) * 0.5f,
                             (hi_x - lo_x) * 0.5f,
                             (hi_y - lo_y) * 0.5f,
                             radii, 2.0f);
    }

    if (flares[0] > 0.0f) {
        d = std::min(d, fillet_dist(u, v, flares[0], 0.0f, flares[0],
                                    flares[0], flares[0] * 0.5f, flares[0], flares[0] * 0.5f));
    }
    if (flares[1] > 0.0f) {
        d = std::min(d, fillet_dist(along - u, v, flares[1], 0.0f, flares[1],
                                    flares[1], flares[1] * 0.5f, flares[1], flares[1] * 0.5f));
    }
    if (hangs[0] > 0.0f) {
        d = std::min(d, fillet_dist(u, v - depth, hangs[0], hangs[0], hangs[0],
                                    hangs[0] * 0.5f, 0.0f, hangs[0] * 0.5f, hangs[0]));
    }
    if (hangs[1] > 0.0f) {
        d = std::min(d, fillet_dist(along - u, v - depth, hangs[1], hangs[1], hangs[1],
                                    hangs[1] * 0.5f, 0.0f, hangs[1] * 0.5f, hangs[1]));
    }
    return d;
}

float m3_shape_sdf(int32_t shape, float px, float py, float custom_sides) {
    switch (shape) {
        case HYPRLITHIC_M3_CIRCLE:
            return length2(px, py) - 0.49f;
        case HYPRLITHIC_M3_SQUARE:
            return sd_round_box(px, py, 0.49f, 0.49f, 0.14f);
        case HYPRLITHIC_M3_SLANTED:
            return sd_round_box(px + py * 0.24f, py * 1.15f, 0.42f, 0.43f, 0.11f);
        case HYPRLITHIC_M3_ARCH:
            return sd_round_box4(px, py, 0.48f, 0.48f, 0.48f, 0.48f, 0.10f, 0.10f);
        case HYPRLITHIC_M3_FAN:
            return sd_round_box4(px, py - 0.06f, 0.45f, 0.42f, 0.45f, 0.08f, 0.08f, 0.08f);
        case HYPRLITHIC_M3_ARROW: {
            const float apy = -py;
            const float tri = sd_eq_triangle(px, apy * 0.92f - 0.04f, 0.36f) - 0.06f;
            const float notch = length2(px, apy + 0.45f) - 0.24f;
            return std::max(tri, -notch);
        }
        case HYPRLITHIC_M3_SEMI_CIRCLE: {
            const float spy = py - 0.10f;
            return std::max(length2(px, spy) - 0.46f, spy - 0.18f);
        }
        case HYPRLITHIC_M3_OVAL:
            return (length2(px / 0.48f, py / 0.34f) - 1.0f) * 0.34f;
        case HYPRLITHIC_M3_PILL:
            return sd_round_box(px, py, 0.48f, 0.30f, 0.30f);
        case HYPRLITHIC_M3_TRIANGLE:
            return sd_eq_triangle(px, -py + 0.05f, 0.38f) - 0.06f;
        case HYPRLITHIC_M3_DIAMOND:
            return sd_diamond(px, py, 0.41f, 0.48f, 0.07f);
        case HYPRLITHIC_M3_CLAM_SHELL:
            return std::max(sd_round_box(px, py * 1.32f, 0.47f, 0.42f, 0.32f),
                            -0.35f + std::abs(py * 1.1f) * 0.05f);
        case HYPRLITHIC_M3_PENTAGON:
            return sd_ngon(px, py + 0.03f, 0.43f, 5.0f, 0.09f);
        case HYPRLITHIC_M3_GEM:
            return sd_ngon(px, py + 0.01f, 0.43f, 6.0f, 0.10f);
        case HYPRLITHIC_M3_SUNNY:
            return sd_polar_wave(px, py, 0.435f, 0.045f, 8.0f, 0.0f, 0.85f);
        case HYPRLITHIC_M3_VERY_SUNNY:
            return sd_polar_wave(px, py, 0.41f, 0.075f, 8.0f, 0.0f, 0.72f);
        case HYPRLITHIC_M3_COOKIE_4_SIDED:
            return sd_polar_wave(px, py, 0.41f, 0.065f, custom_sides > 0.5f ? custom_sides : 4.0f, kPi * 0.25f, 0.75f);
        case HYPRLITHIC_M3_COOKIE_6_SIDED:
            return sd_polar_wave(px, py, 0.43f, 0.045f, custom_sides > 0.5f ? custom_sides : 6.0f, 0.0f, 0.85f);
        case HYPRLITHIC_M3_COOKIE_7_SIDED:
            return sd_polar_wave(px, py, 0.435f, 0.042f, custom_sides > 0.5f ? custom_sides : 7.0f, -kPi * 0.5f, 0.88f);
        case HYPRLITHIC_M3_COOKIE_9_SIDED:
            return sd_polar_wave(px, py, 0.445f, 0.035f, custom_sides > 0.5f ? custom_sides : 9.0f, -kPi * 0.5f, 0.90f);
        case HYPRLITHIC_M3_COOKIE_12_SIDED:
            return sd_polar_wave(px, py, 0.455f, 0.028f, custom_sides > 0.5f ? custom_sides : 12.0f, 0.0f, 0.92f);
        case HYPRLITHIC_M3_GHOSTISH: {
            const float base = sd_round_box4(px, py, 0.41f, 0.47f, 0.41f, 0.41f, 0.14f, 0.14f);
            const float wave = py - (0.37f + 0.06f * std::cos(px * 16.0f));
            return std::max(base, wave);
        }
        case HYPRLITHIC_M3_CLOVER_4_LEAF:
            return sd_polar_wave(px, py, 0.36f, 0.115f, 4.0f, kPi * 0.25f, 0.65f);
        case HYPRLITHIC_M3_CLOVER_8_LEAF:
            return sd_polar_wave(px, py, 0.40f, 0.08f, 8.0f, 0.0f, 0.68f);
        case HYPRLITHIC_M3_BURST:
            return sd_polar_wave(px, py, 0.39f, 0.10f, 12.0f, 0.0f, 0.50f);
        case HYPRLITHIC_M3_SOFT_BURST:
            return sd_polar_wave(px, py, 0.41f, 0.075f, 10.0f, 0.0f, 0.82f);
        case HYPRLITHIC_M3_BOOM:
            return sd_polar_wave(px, py, 0.33f, 0.16f, 15.0f, 0.0f, 0.42f);
        case HYPRLITHIC_M3_SOFT_BOOM:
            return sd_polar_wave(px, py, 0.36f, 0.125f, 15.0f, 0.0f, 0.78f);
        case HYPRLITHIC_M3_FLOWER:
            return sd_polar_wave(px, py, 0.37f, 0.105f, 8.0f, kPi * 0.125f, 0.60f);
        case HYPRLITHIC_M3_PUFFY:
            return sd_round_box(px, py, 0.44f, 0.35f, 0.24f) - 0.02f * std::cos(std::atan2(py, px) * 6.0f);
        case HYPRLITHIC_M3_PUFFY_DIAMOND:
            return sd_diamond(px, py, 0.45f, 0.45f, 0.08f) - 0.025f * std::cos(std::atan2(py, px) * 4.0f);
        case HYPRLITHIC_M3_PIXEL_CIRCLE: {
            const float qx = std::floor((px + 0.5f) * 8.0f) / 8.0f - 0.5f + 0.0625f;
            const float qy = std::floor((py + 0.5f) * 8.0f) / 8.0f - 0.5f + 0.0625f;
            return length2(qx, qy) - 0.47f;
        }
        case HYPRLITHIC_M3_PIXEL_TRIANGLE: {
            const float qx = std::floor((px + 0.5f) * 8.0f) / 8.0f - 0.5f + 0.0625f;
            const float qy = std::floor((py + 0.5f) * 8.0f) / 8.0f - 0.5f + 0.0625f;
            return sd_eq_triangle(qx, -qy, 0.39f);
        }
        case HYPRLITHIC_M3_BUN:
            return std::min(sd_round_box(px, py + 0.14f, 0.40f, 0.24f, 0.24f),
                            sd_round_box(px, py - 0.14f, 0.40f, 0.24f, 0.24f));
        case HYPRLITHIC_M3_HEART:
            return sd_heart(px, py);
        default:
            return length2(px, py) - 0.48f;
    }
}

float m3_shape_min_boundary_radius(int32_t shape) {
    // Exact values from ShapeUtils.qml centeredShapeMinBoundaryRadius().
    static constexpr float kTable[HYPRLITHIC_M3_SHAPE_COUNT] = {
        0.4898f, 0.5000f, 0.4610f, 0.5000f, 0.3710f,
        0.2992f, 0.3125f, 0.3697f, 0.4157f, 0.2665f,
        0.3593f, 0.3373f, 0.3999f, 0.4498f, 0.4185f,
        0.3818f, 0.3841f, 0.4312f, 0.4202f, 0.4370f,
        0.4463f, 0.3637f, 0.4019f, 0.4287f, 0.3562f,
        0.3873f, 0.2175f, 0.2385f, 0.3396f, 0.3297f,
        0.3487f, 0.4723f, 0.2352f, 0.2960f, 0.2141f,
    };
    if (shape >= 0 && shape < HYPRLITHIC_M3_SHAPE_COUNT) {
        return kTable[shape];
    }
    return 0.4202f;
}

} // namespace hyprlithic::render
