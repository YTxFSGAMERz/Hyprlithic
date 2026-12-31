#version 300 es
precision highp float;

in vec2 vTexCoord;
out vec4 fragColor;

uniform vec4 uRadii;
uniform vec4 uWash;
uniform float uOpacity;
uniform vec2 uSize;
uniform float uRimWidth;
uniform float uPull;
uniform float uSplit;
uniform float uHaze;
uniform float uVividness;
uniform float uSheen;
uniform vec2 uFlares;
uniform vec2 uHangs;
uniform float uEdge;

uniform sampler2D uBackdrop;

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
    vec2 q = p + uSize * 0.5;
    float hang = max(uHangs.x, uHangs.y);
    bool vert = uEdge > 1.5;
    float along = vert ? uSize.y : uSize.x;
    float depth = max(1.0, (vert ? uSize.x : uSize.y) - hang);

    float u = vert ? q.y : q.x;
    float v = uEdge < 0.5 ? q.y : uEdge < 1.5 ? uSize.y - q.y : uEdge < 2.5 ? q.x : uSize.x - q.x;

    vec2 lo = uEdge < 0.5 ? vec2(uFlares.x, 0.0)
        : uEdge < 1.5 ? vec2(uFlares.x, uSize.y - depth)
        : uEdge < 2.5 ? vec2(0.0, uFlares.x)
        : vec2(uSize.x - depth, uFlares.x);
    vec2 hi = uEdge < 0.5 ? vec2(along - uFlares.y, depth)
        : uEdge < 1.5 ? vec2(along - uFlares.y, uSize.y)
        : uEdge < 2.5 ? vec2(depth, along - uFlares.y)
        : vec2(uSize.x, along - uFlares.y);
    float d = roundedDist(q - (lo + hi) * 0.5, (hi - lo) * 0.5, uRadii);

    if (uFlares.x > 0.0) d = min(d, filletDist(vec2(u, v), uFlares.x, vec2(0.0, uFlares.x), vec2(uFlares.x, uFlares.x * 0.5), vec2(uFlares.x, uFlares.x * 0.5)));
    if (uFlares.y > 0.0) d = min(d, filletDist(vec2(along - u, v), uFlares.y, vec2(0.0, uFlares.y), vec2(uFlares.y, uFlares.y * 0.5), vec2(uFlares.y, uFlares.y * 0.5)));
    if (uHangs.x > 0.0) d = min(d, filletDist(vec2(u, v - depth), uHangs.x, vec2(uHangs.x), vec2(uHangs.x * 0.5, 0.0), vec2(uHangs.x * 0.5, uHangs.x)));
    if (uHangs.y > 0.0) d = min(d, filletDist(vec2(along - u, v - depth), uHangs.y, vec2(uHangs.y), vec2(uHangs.y * 0.5, 0.0), vec2(uHangs.y * 0.5, uHangs.y)));
    return d;
}

const float GLASS_IOR = 1.5;
const vec2 LIGHT = vec2(-0.6, -0.8);

vec3 backdropAt(vec2 px, float lod) {
    vec2 uv = clamp((px + uSize * 0.5) / uSize, vec2(0.002), vec2(0.998));
    return textureLod(uBackdrop, uv, lod).rgb;
}

vec3 diffuseAt(vec2 px, float lod, float reach) {
    vec3 acc = backdropAt(px, lod) * 2.0;
    for (int i = 0; i < 6; ++i) {
        float a = 1.0471976 * float(i) + 0.3;
        acc += backdropAt(px + vec2(cos(a), sin(a)) * reach, lod);
    }
    return acc / 8.0;
}

float domeSlope(float u) {
    float v = 1.0 - u;
    return min(v / max(sqrt(max(1.0 - v * v, 0.0)), 0.12), 5.0);
}

vec2 bendRay(vec2 outward, float slope, float ior, float travel) {
    vec3 normal = normalize(vec3(outward * slope, 1.0));
    vec3 ray = refract(vec3(0.0, 0.0, -1.0), normal, 1.0 / ior);
    return ray.xy / max(-ray.z, 0.25) * travel;
}

void main() {
    vec2 p = vTexCoord * uSize - uSize * 0.5;
    float d = shapeDist(p);
    float cover = clamp(0.5 - d, 0.0, 1.0);
    if (cover <= 0.0) {
        fragColor = vec4(0.0);
        return;
    }

    float depth = max(-d, 0.0);
    vec2 e = vec2(0.8, 0.0);
    vec2 outward = vec2(
        shapeDist(p + e.xy) - shapeDist(p - e.xy),
        shapeDist(p + e.yx) - shapeDist(p - e.yx));
    outward = length(outward) > 1e-4 ? normalize(outward) : vec2(0.0, -1.0);

    float bezel = max(uRimWidth, 1.0);
    float u = clamp(depth / bezel, 0.0, 1.0);
    float slope = domeSlope(u);
    float fall = (1.0 - u) * (1.0 - u);

    float spreadK = uSplit * (0.4 + 1.4 * fall);
    vec2 shiftG = bendRay(outward, slope, GLASS_IOR, uPull);
    vec2 shiftR = bendRay(outward, slope, GLASS_IOR - spreadK, uPull);
    vec2 shiftB = bendRay(outward, slope, GLASS_IOR + spreadK, uPull);

    float lod = log2(max(uHaze, 1.0));
    float reach = uHaze * 0.6;
    vec3 col;
    col.r = diffuseAt(p + shiftR, lod, reach).r;
    col.g = diffuseAt(p + shiftG, lod, reach).g;
    col.b = diffuseAt(p + shiftB, lod, reach).b;

    float lum = dot(col, vec3(0.299, 0.587, 0.114));
    col = mix(vec3(lum), col, uVividness);

    vec2 L = normalize(LIGHT);
    float facing = dot(outward, L);
    float lit = pow(max(facing, 0.0), 1.6);
    float away = pow(max(-facing, 0.0), 2.2);

    float hair = exp(-depth / 1.0);
    float wide = exp(-depth / (bezel * 0.5));
    float rimLight = (hair * (0.2 + 0.75 * lit + 0.25 * away) + wide * 0.14 * lit) * uSheen;

    float rimEnv = pow(1.0 - clamp(u, 0.0, 1.0), 2.0);
    vec3 env = backdropAt(p + outward * bezel * 1.2, min(lod + 2.0, 6.0));
    col = mix(col, env * 1.1 + 0.03, clamp(rimEnv * 0.35 * (0.4 + 0.6 * lit), 0.0, 0.5));

    col *= 1.0 - 0.14 * wide * away;

    float top = 1.0 - smoothstep(0.0, uSize.y * 0.55, p.y + uSize.y * 0.5);
    col += vec3(0.03 * top * uSheen);

    col = mix(col, uWash.rgb, uWash.a);
    col += vec3(rimLight);

    fragColor = vec4(clamp(col, 0.0, 1.0) * cover, cover) * uOpacity;
}
