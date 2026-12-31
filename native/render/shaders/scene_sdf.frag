#version 300 es
precision highp float;
precision highp int;

in vec2 vLocalPx;
in vec2 vUV;
layout(location = 0) out vec4 fragColor;

uniform vec2 uSize;
uniform int uShape;
uniform int uMorphTarget;
uniform float uMorphProgress;
uniform float uCustomSides;
uniform float uRotationRad;
uniform vec4 uColor;
uniform vec4 uBorderColor;
uniform float uBorderWidth;
uniform float uOpacity;

uniform int uHasTexture;
uniform sampler2D uTex;
uniform vec4 uUvRect;
uniform int uImageFit;

uniform int uGradKind;
uniform vec4 uGradGeom;
uniform float uGradRadius;
uniform int uGradStopCount;
uniform float uGradOffsets[8];
uniform vec4 uGradColors[8];

const float PI = 3.14159265359;
const float TAU = 6.28318530718;

float sdRoundBox(vec2 p, vec2 b, float r) {
    vec2 q = abs(p) - b + r;
    return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

float sdRoundBox4(vec2 p, vec2 b, vec4 r4) {
    float r = p.x > 0.0 ? (p.y > 0.0 ? r4.z : r4.y) : (p.y > 0.0 ? r4.w : r4.x);
    r = clamp(r, 0.0, min(b.x, b.y));
    vec2 q = abs(p) - b + r;
    return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

float sdNGon(vec2 p, float r, float n, float roundAmt) {
    float an = TAU / n;
    float a = atan(p.x, -p.y);
    float bn = mod(a + an * 0.5, an) - an * 0.5;
    float d = length(p) * cos(bn) - (r - roundAmt);
    return d - roundAmt;
}

float sdPolarWave(vec2 p, float baseR, float amp, float lobes, float phase, float sharpness) {
    float r = length(p);
    float a = atan(p.y, p.x);
    float w = cos(lobes * a + phase);
    if (sharpness != 1.0) {
        w = sign(w) * pow(abs(w), sharpness);
    }
    return r - (baseR + amp * w);
}

float sdEqTriangle(vec2 p, float r) {
    const float k = 1.73205080757;
    p.x = abs(p.x) - r;
    p.y = p.y + r / k;
    if (p.x + k * p.y > 0.0) p = vec2(p.x - k * p.y, -k * p.x - p.y) * 0.5;
    p.x -= clamp(p.x, -2.0 * r, 0.0);
    return -length(p) * sign(p.y);
}

float sdDiamond(vec2 p, vec2 b, float r) {
    vec2 ap = abs(p);
    vec2 q = ap - b * 0.5;
    float h = clamp((b.y * b.y - 2.0 * ap.x * b.x + 2.0 * ap.y * b.y) / max(b.x * b.x + b.y * b.y, 1e-5), -1.0, 1.0);
    float nd = dot(ap, normalize(vec2(b.y, b.x))) - (b.x * b.y) / max(length(b), 1e-5);
    return nd - r + 0.0 * (q.x + h);
}

float sdHeart(vec2 p) {
    vec2 q = p * vec2(2.3, -2.3) + vec2(0.0, 0.55);
    q.x = abs(q.x);
    if (q.y + q.x > 1.0) {
        return (length(q - vec2(0.25, 0.75)) - 0.35355339) / 2.3;
    }
    float d1 = dot(q - vec2(0.0, 1.0), q - vec2(0.0, 1.0));
    float t = 0.5 * max(q.x + q.y, 0.0);
    float d2 = dot(q - vec2(t), q - vec2(t));
    return (sqrt(min(d1, d2)) * sign(q.x - q.y)) / 2.3;
}

float evalShape(int shape, vec2 p, float customSides) {
    /* p is in [-0.5, 0.5]^2 with +y down */
    switch (shape) {
        case 0: /* Circle */
            return length(p) - 0.49;
        case 1: /* Square */
            return sdRoundBox(p, vec2(0.49), 0.14);
        case 2: { /* Slanted */
            vec2 sp = vec2(p.x + p.y * 0.24, p.y * 1.15);
            return sdRoundBox(sp, vec2(0.42, 0.43), 0.11);
        }
        case 3: /* Arch */
            return sdRoundBox4(p, vec2(0.48, 0.48), vec4(0.48, 0.48, 0.10, 0.10));
        case 4: { /* Fan */
            vec2 fp = p - vec2(0.0, 0.06);
            return sdRoundBox4(fp, vec2(0.45, 0.42), vec4(0.45, 0.08, 0.08, 0.08));
        }
        case 5: { /* Arrow */
            vec2 ap = vec2(p.x, -p.y);
            float tri = sdEqTriangle(ap * vec2(1.0, 0.92) - vec2(0.0, 0.04), 0.36) - 0.06;
            float notch = length(ap - vec2(0.0, -0.45)) - 0.24;
            return max(tri, -notch);
        }
        case 6: { /* SemiCircle */
            vec2 sp = p + vec2(0.0, -0.10);
            return max(length(sp) - 0.46, sp.y - 0.18);
        }
        case 7: { /* Oval */
            vec2 op = vec2(p.x / 0.48, p.y / 0.34);
            return (length(op) - 1.0) * 0.34;
        }
        case 8: /* Pill */
            return sdRoundBox(p, vec2(0.48, 0.30), 0.30);
        case 9: /* Triangle */
            return sdEqTriangle(vec2(p.x, -p.y) - vec2(0.0, -0.05), 0.38) - 0.06;
        case 10: /* Diamond */
            return sdDiamond(p, vec2(0.41, 0.48), 0.07);
        case 11: /* ClamShell */
            return max(sdRoundBox(p * vec2(1.0, 1.32), vec2(0.47, 0.42), 0.32), -0.35 + abs(p.y * 1.1) * 0.05);
        case 12: /* Pentagon */
            return sdNGon(p + vec2(0.0, 0.03), 0.43, 5.0, 0.09);
        case 13: /* Gem */
            return sdNGon(vec2(p.x, p.y) + vec2(0.0, 0.01), 0.43, 6.0, 0.10);
        case 14: /* Sunny */
            return sdPolarWave(p, 0.435, 0.045, 8.0, 0.0, 0.85);
        case 15: /* VerySunny */
            return sdPolarWave(p, 0.41, 0.075, 8.0, 0.0, 0.72);
        case 16: { /* Cookie4Sided */
            float n = customSides > 0.5 ? customSides : 4.0;
            return sdPolarWave(p, 0.41, 0.065, n, PI * 0.25, 0.75);
        }
        case 17: { /* Cookie6Sided */
            float n = customSides > 0.5 ? customSides : 6.0;
            return sdPolarWave(p, 0.43, 0.045, n, 0.0, 0.85);
        }
        case 18: { /* Cookie7Sided */
            float n = customSides > 0.5 ? customSides : 7.0;
            return sdPolarWave(p, 0.435, 0.042, n, -PI * 0.5, 0.88);
        }
        case 19: { /* Cookie9Sided */
            float n = customSides > 0.5 ? customSides : 9.0;
            return sdPolarWave(p, 0.445, 0.035, n, -PI * 0.5, 0.90);
        }
        case 20: { /* Cookie12Sided */
            float n = customSides > 0.5 ? customSides : 12.0;
            return sdPolarWave(p, 0.455, 0.028, n, 0.0, 0.92);
        }
        case 21: { /* Ghostish */
            vec2 gp = p;
            float base = sdRoundBox4(gp, vec2(0.41, 0.47), vec4(0.41, 0.41, 0.14, 0.14));
            float wave = gp.y - (0.37 + 0.06 * cos(gp.x * 16.0));
            return max(base, wave);
        }
        case 22: /* Clover4Leaf */
            return sdPolarWave(p, 0.36, 0.115, 4.0, PI * 0.25, 0.65);
        case 23: /* Clover8Leaf */
            return sdPolarWave(p, 0.40, 0.08, 8.0, 0.0, 0.68);
        case 24: /* Burst */
            return sdPolarWave(p, 0.39, 0.10, 12.0, 0.0, 0.50);
        case 25: /* SoftBurst */
            return sdPolarWave(p, 0.41, 0.075, 10.0, 0.0, 0.82);
        case 26: /* Boom */
            return sdPolarWave(p, 0.33, 0.16, 15.0, 0.0, 0.42);
        case 27: /* SoftBoom */
            return sdPolarWave(p, 0.36, 0.125, 15.0, 0.0, 0.78);
        case 28: /* Flower */
            return sdPolarWave(p, 0.37, 0.105, 8.0, PI * 0.125, 0.60);
        case 29: /* Puffy */
            return sdRoundBox(p, vec2(0.44, 0.35), 0.24) - 0.02 * cos(atan(p.y, p.x) * 6.0);
        case 30: /* PuffyDiamond */
            return sdDiamond(p, vec2(0.45, 0.45), 0.08) - 0.025 * cos(atan(p.y, p.x) * 4.0);
        case 31: { /* PixelCircle */
            vec2 q = floor((p + 0.5) * 8.0) / 8.0 - 0.5 + 0.0625;
            return length(q) - 0.47;
        }
        case 32: { /* PixelTriangle */
            vec2 q = floor((p + 0.5) * 8.0) / 8.0 - 0.5 + 0.0625;
            return sdEqTriangle(vec2(q.x, -q.y), 0.39);
        }
        case 33: /* Bun */
            return min(sdRoundBox(p - vec2(0.0, -0.14), vec2(0.40, 0.24), 0.24),
                       sdRoundBox(p - vec2(0.0, 0.14), vec2(0.40, 0.24), 0.24));
        case 34: /* Heart */
            return sdHeart(p);
        default:
            return length(p) - 0.48;
    }
}

vec4 evalFillColor(vec2 uv) {
    if (uHasTexture != 0) {
        vec2 suv = mix(uUvRect.xy, uUvRect.zw, clamp(uv, vec2(0.0), vec2(1.0)));
        return texture(uTex, suv) * uColor;
    }
    if (uGradKind == 0 || uGradStopCount <= 0) {
        return uColor;
    }
    float t = 0.0;
    if (uGradKind == 1) {
        vec2 ab = uGradGeom.zw - uGradGeom.xy;
        t = clamp(dot(uv - uGradGeom.xy, ab) / max(dot(ab, ab), 1e-6), 0.0, 1.0);
    } else {
        t = clamp(length(uv - uGradGeom.xy) / max(uGradRadius, 1e-4), 0.0, 1.0);
    }
    if (uGradStopCount == 1) return uGradColors[0];
    vec4 col = uGradColors[0];
    for (int i = 1; i < 8; ++i) {
        if (i >= uGradStopCount) break;
        float o0 = uGradOffsets[i - 1];
        float o1 = uGradOffsets[i];
        if (t >= o0 && t <= o1) {
            return mix(uGradColors[i - 1], uGradColors[i], (t - o0) / max(o1 - o0, 1e-5));
        }
        if (t > o1) col = uGradColors[i];
    }
    return col;
}

void main() {
    float minDim = max(min(uSize.x, uSize.y), 1.0);
    vec2 pPx = vLocalPx - uSize * 0.5;
    vec2 np = pPx / minDim;

    if (abs(uRotationRad) > 1e-5) {
        float c = cos(-uRotationRad);
        float s = sin(-uRotationRad);
        np = vec2(c * np.x - s * np.y, s * np.x + c * np.y);
    }

    float dNorm = evalShape(uShape, np, uCustomSides);
    if (uMorphTarget >= 0 && uMorphTarget != uShape && uMorphProgress > 0.0) {
        float dTarget = evalShape(uMorphTarget, np, uCustomSides);
        dNorm = mix(dNorm, dTarget, clamp(uMorphProgress, 0.0, 1.0));
    }

    float d = dNorm * minDim;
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
