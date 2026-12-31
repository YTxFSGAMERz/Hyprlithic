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

vec3 softSample(vec2 px, float lod) {
    vec2 uv = clamp((px + uSize * 0.5) / uSize, vec2(0.002), vec2(0.998));
    return textureLod(uBackdrop, uv, lod).rgb;
}

vec3 hazeSample(vec2 px, float lod, float reach) {
    vec3 sum = softSample(px, lod) * 2.0;
    for (int i = 0; i < 6; ++i) {
        float a = 1.0471976 * float(i) + 0.3;
        sum += softSample(px + vec2(cos(a), sin(a)) * reach, lod);
    }
    return sum / 8.0;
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
    vec2 n = vec2(
        shapeDist(p + e.xy) - shapeDist(p - e.xy),
        shapeDist(p + e.yx) - shapeDist(p - e.yx));
    n = length(n) > 1e-4 ? normalize(n) : vec2(0.0, -1.0);

    float k = clamp(1.0 - depth / max(uRimWidth, 1.0), 0.0, 1.0);
    float bend = k * k * (1.6 - 0.6 * k);
    vec2 shift = -n * bend * uPull;

    float lod = log2(max(uHaze, 1.0));
    float reach = uHaze * 0.6;
    vec3 col;
    col.r = hazeSample(p + shift * (1.0 + uSplit), lod, reach).r;
    col.g = hazeSample(p + shift, lod, reach).g;
    col.b = hazeSample(p + shift * (1.0 - uSplit), lod, reach).b;

    float lum = dot(col, vec3(0.299, 0.587, 0.114));
    col = mix(vec3(lum), col, uVividness);

    vec2 L = normalize(vec2(-0.6, -0.8));
    float facing = dot(n, L);
    float lit = pow(max(facing, 0.0), 2.0);
    float back = pow(max(-facing, 0.0), 2.5);

    float hairline = exp(-depth / 0.9);
    float soft = exp(-depth / (max(uRimWidth, 1.0) * 0.55));
    float glint = (hairline * (0.22 + 0.7 * lit) + soft * 0.16 * lit + hairline * 0.12 * back) * uSheen;

    col *= 1.0 - 0.12 * soft * back;

    float top = 1.0 - smoothstep(0.0, uSize.y * 0.55, p.y + uSize.y * 0.5);
    col += vec3(0.035 * top * uSheen);

    col = mix(col, uWash.rgb, uWash.a);
    col += vec3(glint);

    fragColor = vec4(clamp(col, 0.0, 1.0) * cover, cover) * uOpacity;
}
