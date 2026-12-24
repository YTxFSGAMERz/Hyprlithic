#version 300 es
precision highp float;

in vec2 vTexCoord;
out vec4 fragColor;

uniform sampler2D uTexture;
uniform float uOpacity;

void main() {
    fragColor = texture(uTexture, vTexCoord) * uOpacity;
}
