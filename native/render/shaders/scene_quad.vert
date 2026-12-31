#version 300 es
precision highp float;

layout(location = 0) in vec2 aUnitPos;

uniform vec2 uViewport;
uniform vec4 uRect;      /* x, y, w, h in logical px (top-left origin) */
uniform float uExpand;   /* pixel expansion for AA / shadow blur */
uniform mat3 uTransform; /* 2D affine transform in logical px */

out vec2 vLocalPx;
out vec2 vUV;

void main() {
    vec2 size = max(uRect.zw, vec2(1.0));
    vLocalPx = mix(vec2(-uExpand), size + vec2(uExpand), aUnitPos);
    vUV = vLocalPx / size;
    vec3 world = uTransform * vec3(uRect.xy + vLocalPx, 1.0);
    vec2 ndc = vec2(
        (world.x / max(uViewport.x, 1.0)) * 2.0 - 1.0,
        1.0 - (world.y / max(uViewport.y, 1.0)) * 2.0
    );
    gl_Position = vec4(ndc, 0.0, 1.0);
}
