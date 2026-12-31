#version 300 es
precision highp float;
precision highp int;

uniform float uOpacity;
uniform float uProgress;
uniform float uTime;

uniform highp sampler2D uFromImage;
uniform highp sampler2D uToImage;

in vec2 vTexCoord;
layout(location = 0) out vec4 fragColor;

vec2 hash2(inout vec2 p)
{
    p = vec2(dot(p, vec2(127.09999847412109375, 311.70001220703125)), dot(p, vec2(269.5, 183.3000030517578125)));
    return fract(sin(p) * 43758.546875);
}

void main()
{
    vec2 uv = vTexCoord;
    float cellCount = 10.0;
    vec2 gridUv = uv * cellCount;
    vec2 cellId = floor(gridUv);
    vec2 cellUv = fract(gridUv);
    vec2 param = cellId;
    vec2 _51 = hash2(param);
    vec2 rnd = _51;
    float delay = rnd.x * 0.60000002384185791015625;
    vec2 dir = normalize(rnd - vec2(0.5));
    float localProgress = clamp((uProgress - delay) / (1.0 - delay), 0.0, 1.0);
    float shardScale = 1.0 - (localProgress * 0.3499999940395355224609375);
    float shardRot = (localProgress * (rnd.y - 0.5)) * 3.0;
    vec2 centered = cellUv - vec2(0.5);
    float s = sin(shardRot);
    float c = cos(shardRot);
    centered = (mat2(vec2(c, -s), vec2(s, c)) * centered) * shardScale;
    centered += ((dir * localProgress) * 0.60000002384185791015625);
    vec2 distortedUv = ((cellId + centered) + vec2(0.5)) / vec2(cellCount);
    vec4 colorOld = texture(uFromImage, distortedUv);
    vec4 colorNew = texture(uToImage, uv);
    float oldAlpha = 1.0 - smoothstep(0.0, 1.0, localProgress);
    vec4 result = mix(colorNew, colorOld, vec4(oldAlpha));
    fragColor = result * uOpacity;
}
