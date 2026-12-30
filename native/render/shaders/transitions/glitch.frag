#version 300 es
precision highp float;
precision highp int;

struct buf
{
    mat4 qt_Matrix;
    float qt_Opacity;
    float progress;
    float time;
};

uniform buf _34;

uniform highp sampler2D source1;
uniform highp sampler2D source2;

in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

float rand(vec2 co)
{
    return fract(sin(dot(co, vec2(12.98980045318603515625, 78.233001708984375))) * 43758.546875);
}

void main()
{
    vec2 uv = qt_TexCoord0;
    float glitchStrength = sin(_34.progress * 3.1415927410125732421875) * 0.07999999821186065673828125;
    float blockY = floor(uv.y * 24.0) / 24.0;
    vec2 param = vec2(blockY, _34.time);
    float displace = (rand(param) - 0.5) * glitchStrength;
    vec2 uvGlitched = vec2(uv.x + displace, uv.y);
    float rShift = glitchStrength * 0.5;
    float r = mix(texture(source1, uvGlitched + vec2(rShift, 0.0)).x, texture(source2, uvGlitched + vec2(rShift, 0.0)).x, _34.progress);
    float g = mix(texture(source1, uvGlitched).y, texture(source2, uvGlitched).y, _34.progress);
    float b = mix(texture(source1, uvGlitched - vec2(rShift, 0.0)).z, texture(source2, uvGlitched - vec2(rShift, 0.0)).z, _34.progress);
    vec2 param_1 = uv * _34.time;
    float _noise = (rand(param_1) * glitchStrength) * 2.0;
    fragColor = vec4(r + _noise, g + _noise, b + _noise, 1.0) * _34.qt_Opacity;
}
