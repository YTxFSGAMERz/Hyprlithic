// Shared optical math for Hyprlithic Dock (macOS 26 Tahoe Liquid Glass).
// Included by both the C++23 GLES3 client renderer and the C++26 Hyprland
// compositor plugin (hyprlithic-glass.so) so SDF geometry, bezel refraction,
// Cauchy dispersion, and specular highlights never drift.

#ifndef HYPRLITHIC_OPTICS_GLSL
#define HYPRLITHIC_OPTICS_GLSL

// Apple's continuous-curvature rounded rectangle ratio relative to full icon width:
// 22.5% of tile_size (45% of half-width) matches the 1024x1024 Tahoe icon mask.
const float HYPRLITHIC_ICON_RADIUS_RATIO = 0.225;

// Refractive indices (air -> typical crown glass)
const float HYPRLITHIC_IOR_AIR = 1.0;
const float HYPRLITHIC_IOR_GLASS = 1.50;
const float HYPRLITHIC_IOR_R = 1.49;
const float HYPRLITHIC_IOR_G = 1.50;
const float HYPRLITHIC_IOR_B = 1.52;

// Quintic smootherstep for seamless C2 blending between inner convex bezel & outer lip.
float hyprlithic_smootherstep(float x) {
    float t = clamp(x, 0.0, 1.0);
    return t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
}

// Analytical rounded-box SDF with superellipse corner exponent (p ~ 2.2 squircle, 2.0 pill).
float hyprlithic_sd_squircle_rect(vec2 p, vec2 half_size, float radius, float corner_power) {
    vec2 q = abs(p) - half_size + vec2(radius);
    vec2 m = max(q, vec2(0.0));
    float outer = pow(pow(m.x, corner_power) + pow(m.y, corner_power), 1.0 / corner_power);
    float inner = min(max(q.x, q.y), 0.0);
    return outer + inner - radius;
}

// Analytical height profiles across normalized inward bezel distance x in [0, 1].
float hyprlithic_profile_convex_circle(float x) {
    float t = 1.0 - clamp(x, 0.0, 1.0);
    return sqrt(max(1.0 - t * t, 0.0));
}

float hyprlithic_profile_convex_squircle(float x) {
    float t = 1.0 - clamp(x, 0.0, 1.0);
    float t2 = t * t;
    return pow(max(1.0 - t2 * t2, 0.0), 0.25);
}

float hyprlithic_profile_lip(float x) {
    float sq = hyprlithic_profile_convex_squircle(x);
    return mix(sq, 1.0 - sq, hyprlithic_smootherstep(x));
}

// Snell's Law lateral ray displacement given height slope df/dx and slab thickness.
float hyprlithic_snell_displacement(float height, float slope, float thickness, float bezel_width, float ior) {
    float theta1 = atan((thickness / max(bezel_width, 1e-4)) * slope);
    float sin_t2 = clamp(sin(theta1) / ior, -1.0, 1.0);
    float theta2 = asin(sin_t2);
    return thickness * height * tan(theta1 - theta2);
}

#endif // HYPRLITHIC_OPTICS_GLSL
