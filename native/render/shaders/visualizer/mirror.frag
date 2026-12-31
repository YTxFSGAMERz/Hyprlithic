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
    float count = floor(uResolution.x / 10.0);
    float gx = (pos.x - ((uResolution.x - (count * 10.0)) * 0.5)) / 10.0;
    if ((gx < 0.0) || (gx >= count))
    {
        fragColor = vec4(0.0);
        return;
    }
    float id = floor(gx);
    float x = mirrored((id + 0.5) / count);
    float baseline = uResolution.y * 0.7200000286102294921875;
    float maxH = baseline - 12.0;
    float h = max(6.0, spectrum(x) * maxH);
    float peakY = peak(x) * maxH;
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
    vec3 barColor = mix(uColor2.xyz, uColor1.xyz, vec3(t));
    float glow = ((exp((-max(dBar, 0.0)) / (3.0 + (6.0 * t))) * 0.300000011920928955078125) * step(0.0, up)) * (1.0 - bar);
    float line = (1.0 - smoothstep(0.0, 1.0, abs(up))) * 0.119999997317790985107421875;
    vec4 col = vec4(barColor, 1.0) * bar;
    col += ((vec4(mix(uColor2.xyz, uColor1.xyz, vec3(0.300000011920928955078125)), 1.0) * reflection) * (1.0 - col.w));
    col = (vec4(uColor3.xyz, 1.0) * cap) + (col * (1.0 - cap));
    col.xyz += ((barColor * glow) * (1.0 + uBass));
    col += ((vec4(uColor1.xyz, 1.0) * line) * (1.0 - col.w));
    fragColor = (col * uFade) * uOpacity;
}
