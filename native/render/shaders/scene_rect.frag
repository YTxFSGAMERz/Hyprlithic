#version 300 es
precision highp float;
precision highp int;

in vec2 vLocalPx;
in vec2 vUV;
layout(location = 0) out vec4 fragColor;

uniform int uMode;            /* 0=rect/superellipse, 1=tab_fillet, 2=shadow, 3=progress_arc */
uniform vec2 uSize;
uniform vec4 uRadii;          /* TL, TR, BR, BL */
uniform float uSuperellipseN; /* <=2.01 => circular corner */
uniform vec2 uFlares;
uniform vec2 uHangs;
uniform float uEdge;
uniform vec4 uColor;
uniform vec4 uBorderColor;
uniform float uBorderWidth;
uniform float uOpacity;
uniform float uBlurRadius;
uniform float uSpread;
uniform float uArcStart;
uniform float uArcSweep;
uniform int uRoundCap;

uniform int uGradKind;        /* 0=none, 1=linear, 2=radial */
uniform vec4 uGradGeom;       /* start_x, start_y, end_x, end_y (normalized 0..1) */
uniform float uGradRadius;
uniform int uGradStopCount;
uniform float uGradOffsets[8];
uniform vec4 uGradColors[8];

float roundedDist(vec2 p, vec2 half_, vec4 radii, float seN) {
    /* p.y < 0 is top edge (screen coords) */
    float r = p.x > 0.0 ? (p.y > 0.0 ? radii.z : radii.y) : (p.y > 0.0 ? radii.w : radii.x);
    r = clamp(r, 0.0, min(half_.x, half_.y));
    vec2 q = abs(p) - half_ + r;
    if (seN > 2.05 && r > 0.5 && q.x > 0.0 && q.y > 0.0) {
        float n = clamp(seN, 2.0, 8.0);
        vec2 k = clamp(q / r, vec2(0.0), vec2(2.0));
        float dnorm = pow(pow(k.x, n) + pow(k.y, n), 1.0 / n);
        return (dnorm - 1.0) * r;
    }
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2(0.0))) - r;
}

float boxDist(vec2 p, vec2 half_) {
    vec2 q = abs(p) - half_;
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2(0.0)));
}

float filletDist(vec2 p, float s, vec2 center, vec2 boxCenter, vec2 boxHalf) {
    return max(boxDist(p - boxCenter, boxHalf), -(length(p - center) - s));
}

float tabFilletDist(vec2 p) {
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
    vec2 bodySize = hi - lo;
    float d = 1e6;
    if (bodySize.x > 0.01 && bodySize.y > 0.01) {
        d = roundedDist(q - (lo + hi) * 0.5, bodySize * 0.5, uRadii, 2.0);
    }

    if (uFlares.x > 0.0) d = min(d, filletDist(vec2(u, v), uFlares.x, vec2(0.0, uFlares.x), vec2(uFlares.x, uFlares.x * 0.5), vec2(uFlares.x, uFlares.x * 0.5)));
    if (uFlares.y > 0.0) d = min(d, filletDist(vec2(along - u, v), uFlares.y, vec2(0.0, uFlares.y), vec2(uFlares.y, uFlares.y * 0.5), vec2(uFlares.y, uFlares.y * 0.5)));
    if (uHangs.x > 0.0) d = min(d, filletDist(vec2(u, v - depth), uHangs.x, vec2(uHangs.x), vec2(uHangs.x * 0.5, 0.0), vec2(uHangs.x * 0.5, uHangs.x)));
    if (uHangs.y > 0.0) d = min(d, filletDist(vec2(along - u, v - depth), uHangs.y, vec2(uHangs.y), vec2(uHangs.y * 0.5, 0.0), vec2(uHangs.y * 0.5, uHangs.y)));
    return d;
}

vec4 evalFillColor(vec2 uv) {
    if (uGradKind == 0 || uGradStopCount <= 0) {
        return uColor;
    }
    float t = 0.0;
    if (uGradKind == 1) {
        vec2 a = uGradGeom.xy;
        vec2 b = uGradGeom.zw;
        vec2 ab = b - a;
        float denom = max(dot(ab, ab), 1e-6);
        t = clamp(dot(uv - a, ab) / denom, 0.0, 1.0);
    } else {
        vec2 c = uGradGeom.xy;
        vec2 d = (uv - c);
        float r = max(uGradRadius, 1e-4);
        t = clamp(length(d) / r, 0.0, 1.0);
    }
    if (uGradStopCount == 1) return uGradColors[0];
    vec4 col = uGradColors[0];
    for (int i = 1; i < 8; ++i) {
        if (i >= uGradStopCount) break;
        float o0 = uGradOffsets[i - 1];
        float o1 = uGradOffsets[i];
        if (t >= o0 && t <= o1) {
            float span = max(o1 - o0, 1e-5);
            return mix(uGradColors[i - 1], uGradColors[i], (t - o0) / span);
        }
        if (t > o1) {
            col = uGradColors[i];
        }
    }
    return col;
}

float sdArc(vec2 p, float startA, float sweepA, float radius, float thickness, int roundCap) {
    const float kTau = 6.283185307179586;
    if (abs(sweepA) >= kTau - 0.001) {
        return abs(length(p) - radius) - thickness * 0.5;
    }
    float mid = startA + sweepA * 0.5;
    float halfSweep = abs(sweepA) * 0.5;
    float cs = cos(-mid);
    float sn = sin(-mid);
    vec2 rp = vec2(cs * p.x - sn * p.y, sn * p.x + cs * p.y);
    float ang = abs(atan(rp.y, rp.x));
    float dRing = abs(length(rp) - radius);
    if (ang <= halfSweep) {
        return dRing - thickness * 0.5;
    }
    vec2 endPt = vec2(cos(halfSweep), sin(halfSweep)) * radius;
    vec2 q = vec2(rp.x, abs(rp.y));
    float dEnd = length(q - endPt);
    if (roundCap != 0) {
        return dEnd - thickness * 0.5;
    }
    /* Butt cap: radial box distance at end angle */
    vec2 n = vec2(cos(halfSweep), sin(halfSweep));
    vec2 tangent = vec2(-sin(halfSweep), cos(halfSweep));
    vec2 rel = q - endPt;
    vec2 localBox = vec2(abs(dot(rel, n)) - thickness * 0.5, abs(dot(rel, tangent)));
    return length(max(localBox, vec2(0.0))) + min(max(localBox.x, localBox.y), 0.0);
}

void main() {
    vec2 p = vLocalPx - uSize * 0.5;
    vec2 half_ = uSize * 0.5;

    if (uMode == 2) {
        vec2 shHalf = max(half_ + vec2(uSpread), vec2(0.5));
        vec4 shRadii = uRadii + vec4(uSpread);
        float d = roundedDist(p, shHalf, shRadii, 2.0);
        float blur = max(uBlurRadius, 1.0);
        float alpha = (1.0 - smoothstep(-blur * 0.35, blur * 1.15, d)) * uColor.a * uOpacity;
        fragColor = vec4(uColor.rgb * alpha, alpha);
        return;
    }

    if (uMode == 3) {
        float thickness = max(uBorderWidth, 0.5);
        float radius = max(min(half_.x, half_.y) - thickness * 0.5, 0.5);
        float d = sdArc(p, uArcStart, uArcSweep, radius, thickness, uRoundCap);
        float aa = max(fwidth(d), 0.5);
        float cov = 1.0 - smoothstep(-aa * 0.5, aa * 0.5, d);
        vec4 fill = evalFillColor(vUV);
        float a = fill.a * cov * uOpacity;
        fragColor = vec4(fill.rgb * a, a);
        return;
    }

    float d = (uMode == 1) ? tabFilletDist(p) : roundedDist(p, half_, uRadii, uSuperellipseN);
    float aa = max(fwidth(d), 0.5);
    float outerCov = clamp(0.5 - d / aa, 0.0, 1.0);
    if (outerCov <= 0.0) {
        fragColor = vec4(0.0);
        return;
    }

    vec4 fill = evalFillColor(vUV);
    vec4 outPremul = vec4(fill.rgb * fill.a, fill.a);

    if (uBorderWidth > 0.01 && uBorderColor.a > 0.001) {
        float innerCov = clamp(0.5 - (d + uBorderWidth) / aa, 0.0, 1.0);
        float borderMix = clamp(1.0 - innerCov, 0.0, 1.0);
        vec4 bPremul = vec4(uBorderColor.rgb * uBorderColor.a, uBorderColor.a);
        outPremul = bPremul * borderMix + outPremul * (1.0 - borderMix);
    }

    fragColor = outPremul * outerCov * uOpacity;
}
