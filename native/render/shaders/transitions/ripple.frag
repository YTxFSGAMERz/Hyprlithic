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

uniform buf _26;

uniform highp sampler2D source1;
uniform highp sampler2D source2;

in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

void main()
{
    vec2 uv = qt_TexCoord0;
    vec2 center = vec2(0.5);
    float dist = distance(uv, center);
    float waveFront = _26.progress * 0.89999997615814208984375;
    float wave = sin((dist - waveFront) * 35.0) * exp((-abs(dist - waveFront)) * 10.0);
    float strength = wave * 0.039999999105930328369140625;
    vec2 dir = normalize((uv - center) + vec2(9.9999997473787516355514526367188e-05));
    vec2 uvDistorted = uv + (dir * strength);
    float revealMask = step(dist, waveFront);
    vec4 colorOld = texture(source1, uvDistorted);
    vec4 colorNew = texture(source2, uvDistorted);
    vec4 result = mix(colorOld, colorNew, vec4(revealMask));
    vec4 _99 = result;
    vec3 _101 = _99.xyz + (vec3(max(wave, 0.0)) * 0.25);
    result.x = _101.x;
    result.y = _101.y;
    result.z = _101.z;
    fragColor = result * _26.qt_Opacity;
}
