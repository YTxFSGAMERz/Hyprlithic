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

uniform highp sampler2D uCover;

int clampBand(int i)
{
    return clamp(i, 0, max(int(uBandCount) - 1, 0));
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

void main()
{
    vec2 p = (vTexCoord - vec2(0.5)) * 2.0;
    float r = length(p);
    float px = 2.0 / max(uResolution.x, 1.0);
    float turn = fract(((atan(p.x, -p.y) / 6.283185482025146484375) + 1.0) + (uTime * 0.00999999977648258209228515625));
    float center = (floor(turn * 90.0) + 0.5) / 90.0;
    float a = spectrum(abs(center - 0.5) * 2.0);
    float innerR = 0.5 * (1.0 + (0.0599999986588954925537109375 * uBass));
    float maxLen = 0.4199999868869781494140625;
    float len = 0.014999999664723873138427734375 + (a * maxLen);
    float across = ((turn - center) * 6.283185482025146484375) * r;
    float along = r - innerR;
    float halfW = ((6.283185482025146484375 * innerR) / 90.0) * 0.2800000011920928955078125;
    float dist = length(vec2(across, along - clamp(along, 0.0, len))) - halfW;
    float bar = 1.0 - smoothstep(-px, px, dist);
    float glow = (exp((-max(dist, 0.0)) / (0.014999999664723873138427734375 + (0.0500000007450580596923828125 * a))) * (0.25 + (0.75 * a))) * 0.550000011920928955078125;
    vec3 barColor = mix(uColor1.xyz, uColor2.xyz, vec3(clamp(along / maxLen, 0.0, 1.0)));
    float coverR = innerR - 0.070000000298023223876953125;
    float disc = 1.0 - smoothstep(coverR - px, coverR + px, r);
    vec3 fallback = mix(uColor3.xyz, uColor1.xyz, vec3(0.3499999940395355224609375 + (0.3499999940395355224609375 * p.y)));
    vec3 coverColor = mix(fallback, texture(uCover, (p / vec2(coverR * 2.0)) + vec2(0.5)).xyz, vec3(uHasCover));
    float rimR = coverR + 0.02999999932944774627685546875;
    float rim = 1.0 - smoothstep(0.0, px * 1.5, abs(r - rimR) - (px * 0.5));
    vec4 col = vec4(coverColor, 1.0) * disc;
    col += (((vec4(uColor1.xyz, 1.0) * rim) * 0.550000011920928955078125) * (1.0 - col.w));
    col = (vec4(barColor, 1.0) * bar) + (col * (1.0 - bar));
    col.xyz += ((barColor * glow) * (1.0 - bar));
    col.xyz += (((uColor2.xyz * exp((-abs(r - rimR)) / 0.039999999105930328369140625)) * 0.3499999940395355224609375) * uBass);
    fragColor = (col * uFade) * uOpacity;
}
