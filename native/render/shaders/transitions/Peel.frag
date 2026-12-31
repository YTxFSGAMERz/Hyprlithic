#version 300 es
precision highp float;
precision highp int;

uniform float uOpacity;
uniform float uProgress;
uniform highp sampler2D uToImage;
uniform highp sampler2D uFromImage;

in vec2 vTexCoord;
layout(location = 0) out vec4 fragColor;

void main()
{
    vec2 uv = vTexCoord;
    float threshold = uProgress;
    float diagonal = (uv.x + uv.y) / 2.0;
    if (diagonal < threshold)
    {
        fragColor = texture(uToImage, uv) * uOpacity;
    }
    else
    {
        vec2 newUv = uv - vec2(uProgress * 0.20000000298023223876953125);
        fragColor = texture(uFromImage, newUv) * uOpacity;
    }
}
