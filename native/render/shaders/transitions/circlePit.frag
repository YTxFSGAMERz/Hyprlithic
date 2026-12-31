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
    vec2 center = vec2(0.5);
    float _distance = length(uv - center);
    float threshold = uProgress;
    if (_distance < threshold)
    {
        fragColor = texture(uToImage, uv) * uOpacity;
    }
    else
    {
        fragColor = texture(uFromImage, uv) * uOpacity;
    }
}
