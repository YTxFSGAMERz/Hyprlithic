#version 300 es
precision highp float;
precision highp int;

uniform float uOpacity;
uniform float uProgress;
uniform vec2 uAspectRatio;
uniform vec2 uOrigin;
uniform highp sampler2D uFromImage;
uniform highp sampler2D uToImage;

in vec2 vTexCoord;
layout(location = 0) out vec4 fragColor;

float getDistance(vec2 uv)
{
    vec2 scaled = (uv - uOrigin) * uAspectRatio;
    return length(scaled);
}

float random(vec2 co)
{
    return fract(sin(dot(co, vec2(12.98980045318603515625, 78.233001708984375))) * 43758.546875);
}

void main()
{
    vec2 uv = vTexCoord;
    float p = clamp(uProgress, 0.0, 1.0);
    if (p <= 0.0)
    {
        fragColor = texture(uFromImage, uv) * uOpacity;
        return;
    }
    if (p >= 1.0)
    {
        fragColor = texture(uToImage, uv) * uOpacity;
        return;
    }
    vec2 distortedUV = clamp(uv, vec2(0.0), vec2(1.0));
    vec4 fromColor = texture(uToImage, distortedUV);
    vec4 toColor = texture(uFromImage, distortedUV);
    vec2 param = uv;
    float dist = getDistance(param);
    vec2 maxVec = max(uOrigin, vec2(1.0) - uOrigin) * uAspectRatio;
    float maxDistance = length(maxVec);
    float threshold = p * maxDistance;
    vec2 param_1 = uv * 150.0;
    float edgeNoise = smoothstep(0.0, 1.0, random(param_1)) * 0.119999997317790985107421875;
    float blend = smoothstep(threshold - 0.0500000007450580596923828125, threshold + edgeNoise, dist);
    fragColor = mix(toColor, fromColor, vec4(1.0 - blend)) * uOpacity;
}
