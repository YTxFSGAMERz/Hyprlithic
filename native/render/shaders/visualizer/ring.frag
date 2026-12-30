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

uniform buf _34;

uniform sampler2D cover;

vec4 bandBlocks[13];
vec4 peakBlocks[13];

void loadSpectrum()
{
    bandBlocks[0] = _34.b0; bandBlocks[1] = _34.b1; bandBlocks[2] = _34.b2; bandBlocks[3] = _34.b3;
    bandBlocks[4] = _34.b4; bandBlocks[5] = _34.b5; bandBlocks[6] = _34.b6; bandBlocks[7] = _34.b7;
    bandBlocks[8] = _34.b8; bandBlocks[9] = _34.b9; bandBlocks[10] = _34.b10; bandBlocks[11] = _34.b11;
    bandBlocks[12] = _34.b12;

    peakBlocks[0] = _34.p0; peakBlocks[1] = _34.p1; peakBlocks[2] = _34.p2; peakBlocks[3] = _34.p3;
    peakBlocks[4] = _34.p4; peakBlocks[5] = _34.p5; peakBlocks[6] = _34.p6; peakBlocks[7] = _34.p7;
    peakBlocks[8] = _34.p8; peakBlocks[9] = _34.p9; peakBlocks[10] = _34.p10; peakBlocks[11] = _34.p11;
    peakBlocks[12] = _34.p12;
}

int clampBand(int i)
{
    return clamp(i, 0, max(int(_34.bandCount) - 1, 0));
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
    float f = clamp(x, 0.0, 1.0) * max(_34.bandCount - 1.0, 0.0);
    int i = int(floor(f));
    float t = f - float(i);
    int param = i - 1;
    float _170 = bandAt(param);
    float v0 = _170;
    int param_1 = i;
    float _174 = bandAt(param_1);
    float v1 = _174;
    int param_2 = i + 1;
    float _179 = bandAt(param_2);
    float v2 = _179;
    int param_3 = i + 2;
    float _185 = bandAt(param_3);
    float v3 = _185;
    float v = v1 + ((0.5 * t) * ((v2 - v0) + (t * (((((2.0 * v0) - (5.0 * v1)) + (4.0 * v2)) - v3) + (t * (((3.0 * (v1 - v2)) + v3) - v0))))));
    return clamp(v, 0.0, 1.0);
}

void main()
{
    loadSpectrum();
    vec2 p = (qt_TexCoord0 - vec2(0.5)) * 2.0;
    float r = length(p);
    float px = 2.0 / max(_34.resolution.x, 1.0);
    float turn = fract(((atan(p.x, -p.y) / 6.283185482025146484375) + 1.0) + (_34.time * 0.00999999977648258209228515625));
    float center = (floor(turn * 90.0) + 0.5) / 90.0;
    float param = abs(center - 0.5) * 2.0;
    float a = spectrum(param);
    float innerR = 0.5 * (1.0 + (0.0599999986588954925537109375 * _34.bass));
    float maxLen = 0.4199999868869781494140625;
    float len = 0.014999999664723873138427734375 + (a * maxLen);
    float across = ((turn - center) * 6.283185482025146484375) * r;
    float along = r - innerR;
    float halfW = ((6.283185482025146484375 * innerR) / 90.0) * 0.2800000011920928955078125;
    float dist = length(vec2(across, along - clamp(along, 0.0, len))) - halfW;
    float bar = 1.0 - smoothstep(-px, px, dist);
    float glow = (exp((-max(dist, 0.0)) / (0.014999999664723873138427734375 + (0.0500000007450580596923828125 * a))) * (0.25 + (0.75 * a))) * 0.550000011920928955078125;
    vec3 barColor = mix(_34.color1.xyz, _34.color2.xyz, vec3(clamp(along / maxLen, 0.0, 1.0)));
    float coverR = innerR - 0.070000000298023223876953125;
    float disc = 1.0 - smoothstep(coverR - px, coverR + px, r);
    vec3 fallback = mix(_34.color3.xyz, _34.color1.xyz, vec3(0.3499999940395355224609375 + (0.3499999940395355224609375 * p.y)));
    vec3 coverColor = mix(fallback, texture2D(cover, (p / vec2(coverR * 2.0)) + vec2(0.5)).xyz, vec3(_34.hasCover));
    float rimR = coverR + 0.02999999932944774627685546875;
    float rim = 1.0 - smoothstep(0.0, px * 1.5, abs(r - rimR) - (px * 0.5));
    vec4 col = vec4(coverColor, 1.0) * disc;
    col += (((vec4(_34.color1.xyz, 1.0) * rim) * 0.550000011920928955078125) * (1.0 - col.w));
    col = (vec4(barColor, 1.0) * bar) + (col * (1.0 - bar));
    vec4 _475 = col;
    vec3 _477 = _475.xyz + ((barColor * glow) * (1.0 - bar));
    col.x = _477.x;
    col.y = _477.y;
    col.z = _477.z;
    vec4 _501 = col;
    vec3 _503 = _501.xyz + (((_34.color2.xyz * exp((-abs(r - rimR)) / 0.039999999105930328369140625)) * 0.3499999940395355224609375) * _34.bass);
    col.x = _503.x;
    col.y = _503.y;
    col.z = _503.z;
    gl_FragData[0] = (col * _34.fade) * _34.qt_Opacity;
}
