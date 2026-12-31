#version 300 es
precision highp float;
precision highp int;

in vec2 vTexCoord;
layout(location = 0) out vec4 fragColor;

uniform float uOpacity;
uniform float uTime;
uniform float uBass;
uniform float uFade;
uniform vec2 uResolution;
uniform float uBandCount;
uniform float uHasCover;
uniform vec4 uColor1;
uniform vec4 uColor2;
uniform vec4 uColor3;
uniform vec4 uBands[13];
uniform vec4 uPeaks[13];

float mirrored(float x)
{
    return abs(x - 0.5) * 2.0;
}

int clampBand(int i)
{
    return clamp(i, 0, max((int(uBandCount) - 1), 0));
}

float getVec4Component(vec4 v, int idx)
{
    if (idx == 0) return v.x;
    if (idx == 1) return v.y;
    if (idx == 2) return v.z;
    return v.w;
}

float bandAt(inout int i)
{
    int param = i;
    i = clampBand(param);
    int k = i / 4;
    int comp = i - (k * 4);
    return getVec4Component(uBands[k], comp);
}

float spectrum(float x)
{
    float f = clamp(x, 0.0, 1.0) * max(uBandCount - 1.0, 0.0);
    int i = int(floor(f));
    float t = f - float(i);
    int param = i - 1;
    float v0 = bandAt(param);
    int param_1 = i;
    float v1 = bandAt(param_1);
    int param_2 = i + 1;
    float v2 = bandAt(param_2);
    int param_3 = i + 2;
    float v3 = bandAt(param_3);
    float v = v1 + ((0.5 * t) * ((v2 - v0) + (t * (((((2.0 * v0) - (5.0 * v1)) + (4.0 * v2)) - v3) + (t * (((3.0 * (v1 - v2)) + v3) - v0))))));
    return clamp(v, 0.0, 1.0);
}

float peakAt(inout int i)
{
    int param = i;
    i = clampBand(param);
    int k = i / 4;
    int comp = i - (k * 4);
    return getVec4Component(uPeaks[k], comp);
}

float peak(float x)
{
    float f = clamp(x, 0.0, 1.0) * max(uBandCount - 1.0, 0.0);
    int i = int(floor(f));
    int param = i;
    float p0 = peakAt(param);
    int param_1 = i + 1;
    float p1 = peakAt(param_1);
    return mix(p0, p1, f - float(i));
}

void main()
{
    vec2 pos = vTexCoord * uResolution;
    float cols = floor(uResolution.x / 14.0);
    float rows = floor(uResolution.y / 14.0);
    vec2 origin = vec2((uResolution.x - (cols * 14.0)) * 0.5, uResolution.y - (rows * 14.0));
    vec2 g = (pos - origin) / vec2(14.0);
    if (g.x < 0.0 || g.y < 0.0 || g.x >= cols || g.y >= rows)
    {
        fragColor = vec4(0.0);
        return;
    }
    vec2 cell = floor(g);
    vec2 f = (g - cell) - vec2(0.5);
    float param = (cell.x + 0.5) / cols;
    float x = mirrored(param);
    float level = spectrum(x) * rows;
    float top = peak(x) * rows;
    float row = (rows - 1.0) - cell.y;
    float lit = step(row + 0.5, level);
    float isPeak = ((1.0 - lit) * step(abs(row - floor(top)), 0.5)) * step(1.0, top);
    float on = max(lit, isPeak);
    float d = length(f) - (0.300000011920928955078125 + (0.0599999986588954925537109375 * on));
    float aa = 0.085714288055896759033203125;
    float dotMask = 1.0 - smoothstep(-aa, aa, d);
    vec3 litColor = mix(uColor1.xyz, uColor2.xyz, vec3(row / max(rows - 1.0, 1.0)));
    vec3 c = mix(uColor1.xyz, litColor, vec3(lit));
    c = mix(c, uColor3.xyz, vec3(isPeak));
    float alpha = mix(0.070000000298023223876953125, 1.0, on);
    vec4 col = (vec4(c, 1.0) * alpha) * dotMask;
    col.xyz += ((((c * exp((-max(d, 0.0)) * 6.0)) * 0.180000007152557373046875) * on) * (1.0 + uBass));
    fragColor = (col * uFade) * uOpacity;
}
