#version 300 es
precision highp float;
precision highp int;

uniform float uOpacity;
uniform float uProgress;
uniform vec2 uAspectRatio;
uniform vec2 uOrigin;
uniform highp sampler2D uToImage;
uniform highp sampler2D uFromImage;

in vec2 vTexCoord;
layout(location = 0) out vec4 fragColor;

void main()
{
    vec2 uv = vTexCoord;
    vec2 scaledUV = (uv - uOrigin) * uAspectRatio;
    float _distance = length(scaledUV);
    vec2 maxVec = max(uOrigin, vec2(1.0) - uOrigin) * uAspectRatio;
    float maxDistance = length(maxVec);
    float threshold = uProgress * maxDistance;
    if (_distance < threshold)
    {
        fragColor = texture(uToImage, uv) * uOpacity;
    }
    else
    {
        fragColor = texture(uFromImage, uv) * uOpacity;
    }
}
