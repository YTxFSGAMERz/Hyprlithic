#version 300 es
precision highp float;
precision highp int;

uniform float uOpacity;
uniform float uProgress;
uniform highp sampler2D uFromImage;
uniform highp sampler2D uToImage;

in vec2 vTexCoord;
layout(location = 0) out vec4 fragColor;

void main()
{
    vec4 from = texture(uFromImage, vTexCoord);
    vec4 to = texture(uToImage, vTexCoord);
    fragColor = mix(from, to, vec4(uProgress)) * uOpacity;
}
