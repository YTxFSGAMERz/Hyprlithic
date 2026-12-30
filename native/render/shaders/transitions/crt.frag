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

uniform buf _24;

uniform highp sampler2D source1;
uniform highp sampler2D source2;

in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

void main()
{
    vec2 uv = qt_TexCoord0;
    vec3 color = vec3(0.0);
    float half1 = clamp(_24.progress * 2.0, 0.0, 1.0);
    float half2 = clamp((_24.progress * 2.0) - 1.0, 0.0, 1.0);
    float distFromCenter = abs(uv.y - 0.5);
    if (_24.progress < 0.5)
    {
        float band = mix(0.5, 0.0040000001899898052215576171875, half1);
        if (distFromCenter < band)
        {
            vec2 sampleUv = vec2(uv.x, 0.5 + ((uv.y - 0.5) / max(band / 0.5, 0.001000000047497451305389404296875)));
            color = texture(source1, sampleUv).xyz;
            float edgeGlow = smoothstep(band, band * 0.699999988079071044921875, distFromCenter);
            color += ((vec3(0.800000011920928955078125, 0.89999997615814208984375, 1.0) * edgeGlow) * half1);
        }
    }
    else
    {
        float band_1 = mix(0.0040000001899898052215576171875, 0.5, half2);
        if (distFromCenter < band_1)
        {
            vec2 sampleUv_1 = vec2(uv.x, 0.5 + ((uv.y - 0.5) / max(band_1 / 0.5, 0.001000000047497451305389404296875)));
            color = texture(source2, sampleUv_1).xyz;
            float edgeGlow_1 = smoothstep(band_1, band_1 * 0.699999988079071044921875, distFromCenter);
            color += ((vec3(0.800000011920928955078125, 0.89999997615814208984375, 1.0) * edgeGlow_1) * (1.0 - half2));
        }
    }
    fragColor = vec4(color, 1.0) * _24.qt_Opacity;
}
