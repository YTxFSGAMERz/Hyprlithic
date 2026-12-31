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

float rand(vec2 co)
{
    return fract(sin(dot(co, vec2(12.98980045318603515625, 78.233001708984375))) * 43758.546875);
}

void main()
{
    vec2 uv = vTexCoord;
    float glitchStrength = sin(uProgress * 3.1415927410125732421875) * 0.07999999821186065673828125;
    float blockY = floor(uv.y * 24.0) / 24.0;
    vec2 param = vec2(blockY, uTime);
    float displace = (rand(param) - 0.5) * glitchStrength;
    vec2 uvGlitched = vec2(uv.x + displace, uv.y);
    float rShift = glitchStrength * 0.5;
    float r = mix(texture(uFromImage, uvGlitched + vec2(rShift, 0.0)).x, texture(uToImage, uvGlitched + vec2(rShift, 0.0)).x, uProgress);
    float g = mix(texture(uFromImage, uvGlitched).y, texture(uToImage, uvGlitched).y, uProgress);
    float b = mix(texture(uFromImage, uvGlitched - vec2(rShift, 0.0)).z, texture(uToImage, uvGlitched - vec2(rShift, 0.0)).z, uProgress);
    vec2 param_1 = uv * uTime;
    float _noise = (rand(param_1) * glitchStrength) * 2.0;
    fragColor = vec4(r + _noise, g + _noise, b + _noise, 1.0) * uOpacity;
}
