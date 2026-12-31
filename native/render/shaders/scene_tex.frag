#version 300 es
precision highp float;
precision highp int;

in vec2 vLocalPx;
in vec2 vUV;
layout(location = 0) out vec4 fragColor;

uniform vec2 uSize;
uniform vec4 uRadii;
uniform vec4 uUvRect;
uniform vec4 uTint;
uniform float uOpacity;
uniform int uPremultiplied;
uniform sampler2D uTex;

float roundedDist(vec2 p, vec2 half_, vec4 radii) {
    float r = p.x > 0.0 ? (p.y > 0.0 ? radii.z : radii.y) : (p.y > 0.0 ? radii.w : radii.x);
    r = clamp(r, 0.0, min(half_.x, half_.y));
    vec2 q = abs(p) - half_ + r;
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2(0.0))) - r;
}

void main() {
    float cov = 1.0;
    if (uRadii.x + uRadii.y + uRadii.z + uRadii.w > 0.01) {
        float d = roundedDist(vLocalPx - uSize * 0.5, uSize * 0.5, uRadii);
        float aa = max(fwidth(d), 0.5);
        cov = clamp(0.5 - d / aa, 0.0, 1.0);
        if (cov <= 0.0) {
            fragColor = vec4(0.0);
            return;
        }
    }
    vec2 suv = mix(uUvRect.xy, uUvRect.zw, vUV);
    vec4 tex = texture(uTex, suv);
    vec4 outPremul;
    if (uPremultiplied != 0) {
        outPremul = vec4(tex.rgb * uTint.rgb, tex.a) * uTint.a;
    } else {
        float a = tex.a * uTint.a;
        outPremul = vec4(tex.rgb * uTint.rgb * a, a);
    }
    fragColor = outPremul * cov * uOpacity;
}
