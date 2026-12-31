#version 300 es
precision highp float;
precision highp int;

uniform float uOpacity;
uniform float uProgress;
uniform float uAspectX;
uniform float uAspectY;
uniform vec2 uAspectRatio;
uniform vec2 uOrigin;
uniform highp sampler2D uFromImage;
uniform highp sampler2D uToImage;

in vec2 vTexCoord;
layout(location = 0) out vec4 fragColor;

void main()
{
    vec2 uv = vTexCoord;
    float pixelIntensity = 1.0 - abs((2.0 * uProgress) - 1.0);
    vec2 sampleUV = uv;
    if (pixelIntensity > 0.001000000047497451305389404296875)
    {
        float blockSize = 0.0500000007450580596923828125 * pixelIntensity;
        sampleUV = (floor(uv / vec2(blockSize)) * blockSize) + vec2(blockSize * 0.5);
    }
    vec4 color1 = texture(uFromImage, sampleUV);
    vec4 color2 = texture(uToImage, sampleUV);
    float blend = smoothstep(0.4000000059604644775390625, 0.60000002384185791015625, uProgress);
    fragColor = mix(color1, color2, vec4(blend)) * uOpacity;
}
