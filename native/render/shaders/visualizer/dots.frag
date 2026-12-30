#version 300 es
precision highp float;
precision highp int;
in vec2 qt_TexCoord0;
out vec4 fragColor;

struct buf
{
    mat4 qt_Matrix;
    float qt_Opacity;
    float time;
    float bass;
    float fade;
    vec2 resolution;
    float bandCount;
    float hasCover;
    vec4 color1;
    vec4 color2;
    vec4 color3;
    vec4 b0;
    vec4 b1;
    vec4 b2;
    vec4 b3;
    vec4 b4;
    vec4 b5;
    vec4 b6;
    vec4 b7;
    vec4 b8;
    vec4 b9;
    vec4 b10;
    vec4 b11;
    vec4 b12;
    vec4 p0;
    vec4 p1;
    vec4 p2;
    vec4 p3;
    vec4 p4;
    vec4 p5;
    vec4 p6;
    vec4 p7;
    vec4 p8;
    vec4 p9;
    vec4 p10;
    vec4 p11;
    vec4 p12;
};

uniform buf _43;

vec4 bandBlocks[13];
vec4 peakBlocks[13];

void loadSpectrum()
{
    bandBlocks[0] = _43.b0; bandBlocks[1] = _43.b1; bandBlocks[2] = _43.b2; bandBlocks[3] = _43.b3;
    bandBlocks[4] = _43.b4; bandBlocks[5] = _43.b5; bandBlocks[6] = _43.b6; bandBlocks[7] = _43.b7;
    bandBlocks[8] = _43.b8; bandBlocks[9] = _43.b9; bandBlocks[10] = _43.b10; bandBlocks[11] = _43.b11;
    bandBlocks[12] = _43.b12;

    peakBlocks[0] = _43.p0; peakBlocks[1] = _43.p1; peakBlocks[2] = _43.p2; peakBlocks[3] = _43.p3;
    peakBlocks[4] = _43.p4; peakBlocks[5] = _43.p5; peakBlocks[6] = _43.p6; peakBlocks[7] = _43.p7;
    peakBlocks[8] = _43.p8; peakBlocks[9] = _43.p9; peakBlocks[10] = _43.p10; peakBlocks[11] = _43.p11;
    peakBlocks[12] = _43.p12;
}

float mirrored(float x)
{
    return abs(x - 0.5) * 2.0;
}

int clampBand(int i)
{
    return clamp(i, 0, max((int(_43.bandCount) - 1), 0));
}


float getVec4Component(vec4 v, int idx) {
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
    return getVec4Component(bandBlocks[k], comp);
}

float spectrum(float x)
{
    float f = clamp(x, 0.0, 1.0) * max(_43.bandCount - 1.0, 0.0);
    int i = int(floor(f));
    float t = f - float(i);
    int param = i - 1;
    float _194 = bandAt(param);
    float v0 = _194;
    int param_1 = i;
    float _198 = bandAt(param_1);
    float v1 = _198;
    int param_2 = i + 1;
    float _203 = bandAt(param_2);
    float v2 = _203;
    int param_3 = i + 2;
    float _209 = bandAt(param_3);
    float v3 = _209;
    float v = v1 + ((0.5 * t) * ((v2 - v0) + (t * (((((2.0 * v0) - (5.0 * v1)) + (4.0 * v2)) - v3) + (t * (((3.0 * (v1 - v2)) + v3) - v0))))));
    return clamp(v, 0.0, 1.0);
}

float peakAt(inout int i)
{
    int param = i;
    i = clampBand(param);
    int k = i / 4;
    int comp = i - (k * 4);
    return getVec4Component(peakBlocks[k], comp);
}

float peak(float x)
{
    float f = clamp(x, 0.0, 1.0) * max(_43.bandCount - 1.0, 0.0);
    int i = int(floor(f));
    int param = i;
    float _266 = peakAt(param);
    int param_1 = i + 1;
    float _270 = peakAt(param_1);
    return mix(_266, _270, f - float(i));
}

void main()
{
    loadSpectrum();
    vec2 pos = qt_TexCoord0 * _43.resolution;
    float cols = floor(_43.resolution.x / 14.0);
    float rows = floor(_43.resolution.y / 14.0);
    vec2 origin = vec2((_43.resolution.x - (cols * 14.0)) * 0.5, _43.resolution.y - (rows * 14.0));
    vec2 g = (pos - origin) / vec2(14.0);
    bool _330 = g.x < 0.0;
    bool _337;
    if (!_330)
    {
        _337 = g.y < 0.0;
    }
    else
    {
        _337 = _330;
    }
    bool _345;
    if (!_337)
    {
        _345 = g.x >= cols;
    }
    else
    {
        _345 = _337;
    }
    bool _353;
    if (!_345)
    {
        _353 = g.y >= rows;
    }
    else
    {
        _353 = _345;
    }
    if (_353)
    {
        fragColor = vec4(0.0);
        return;
    }
    vec2 cell = floor(g);
    vec2 f = (g - cell) - vec2(0.5);
    float param = (cell.x + 0.5) / cols;
    float x = mirrored(param);
    float param_1 = x;
    float level = spectrum(param_1) * rows;
    float param_2 = x;
    float top = peak(param_2) * rows;
    float row = (rows - 1.0) - cell.y;
    float lit = step(row + 0.5, level);
    float isPeak = ((1.0 - lit) * step(abs(row - floor(top)), 0.5)) * step(1.0, top);
    float on = max(lit, isPeak);
    float d = length(f) - (0.300000011920928955078125 + (0.0599999986588954925537109375 * on));
    float aa = 0.085714288055896759033203125;
    float dotMask = 1.0 - smoothstep(-aa, aa, d);
    vec3 litColor = mix(_43.color1.xyz, _43.color2.xyz, vec3(row / max(rows - 1.0, 1.0)));
    vec3 c = mix(_43.color1.xyz, litColor, vec3(lit));
    c = mix(c, _43.color3.xyz, vec3(isPeak));
    float alpha = mix(0.070000000298023223876953125, 1.0, on);
    vec4 col = (vec4(c, 1.0) * alpha) * dotMask;
    vec4 _501 = col;
    vec3 _503 = _501.xyz + ((((c * exp((-max(d, 0.0)) * 6.0)) * 0.180000007152557373046875) * on) * (1.0 + _43.bass));
    col.x = _503.x;
    col.y = _503.y;
    col.z = _503.z;
    fragColor = (col * _43.fade) * _43.qt_Opacity;
}
