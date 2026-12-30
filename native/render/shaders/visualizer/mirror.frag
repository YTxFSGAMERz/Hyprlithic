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
    float count = floor(_43.resolution.x / 10.0);
    float gx = (pos.x - ((_43.resolution.x - (count * 10.0)) * 0.5)) / 10.0;
    if ((gx < 0.0) || (gx >= count))
    {
        fragColor = vec4(0.0);
        return;
    }
    float id = floor(gx);
    float param = (id + 0.5) / count;
    float x = mirrored(param);
    float baseline = _43.resolution.y * 0.7200000286102294921875;
    float maxH = baseline - 12.0;
    float param_1 = x;
    float h = max(6.0, spectrum(param_1) * maxH);
    float param_2 = x;
    float peakY = peak(param_2) * maxH;
    float lx = ((gx - id) - 0.5) * 10.0;
    float up = baseline - pos.y;
    float halfW = 3.0;
    float dBar = length(vec2(lx, up - clamp(up, 0.0, max(h - halfW, 0.0)))) - halfW;
    float bar = (1.0 - smoothstep(-0.699999988079071044921875, 0.699999988079071044921875, dBar)) * step(0.0, up);
    float down = -up;
    float dRef = length(vec2(lx, down - clamp(down, 0.0, max(h - halfW, 0.0)))) - halfW;
    float reflection = (((1.0 - smoothstep(-0.699999988079071044921875, 0.699999988079071044921875, dRef)) * step(0.0, down)) * exp((-down) / (0.180000007152557373046875 * maxH))) * 0.3499999940395355224609375;
    vec2 qd = abs(vec2(lx, up - (peakY + 5.0))) - vec2(halfW, 1.25);
    float dPeak = length(max(qd, vec2(0.0))) + min(max(qd.x, qd.y), 0.0);
    float cap = (1.0 - smoothstep(-0.60000002384185791015625, 0.60000002384185791015625, dPeak)) * step(1.0, peakY);
    float t = clamp(up / maxH, 0.0, 1.0);
    vec3 barColor = mix(_43.color2.xyz, _43.color1.xyz, vec3(t));
    float glow = ((exp((-max(dBar, 0.0)) / (3.0 + (6.0 * t))) * 0.300000011920928955078125) * step(0.0, up)) * (1.0 - bar);
    float line = (1.0 - smoothstep(0.0, 1.0, abs(up))) * 0.119999997317790985107421875;
    vec4 col = vec4(barColor, 1.0) * bar;
    col += ((vec4(mix(_43.color2.xyz, _43.color1.xyz, vec3(0.300000011920928955078125)), 1.0) * reflection) * (1.0 - col.w));
    col = (vec4(_43.color3.xyz, 1.0) * cap) + (col * (1.0 - cap));
    vec4 _558 = col;
    vec3 _560 = _558.xyz + ((barColor * glow) * (1.0 + _43.bass));
    col.x = _560.x;
    col.y = _560.y;
    col.z = _560.z;
    col += ((vec4(_43.color1.xyz, 1.0) * line) * (1.0 - col.w));
    fragColor = (col * _43.fade) * _43.qt_Opacity;
}
