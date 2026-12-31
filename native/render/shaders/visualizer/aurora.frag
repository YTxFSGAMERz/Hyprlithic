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

float smoothSpectrum(float x)
{
    float param = x - 0.07999999821186065673828125;
    float param_1 = x - 0.039999999105930328369140625;
    float param_2 = x;
    float param_3 = x + 0.039999999105930328369140625;
    float param_4 = x + 0.07999999821186065673828125;
    return ((((spectrum(param) + (2.0 * spectrum(param_1))) + (3.0 * spectrum(param_2))) + (2.0 * spectrum(param_3))) + spectrum(param_4)) / 9.0;
}

float hash(float n)
{
    return fract(sin(n) * 43758.546875);
}

float _noise(float x)
{
    float i = floor(x);
    float f = fract(x);
    float param = i;
    float param_1 = i + 1.0;
    return mix(hash(param), hash(param_1), (f * f) * (3.0 - (2.0 * f)));
}

vec3 saturateColor(vec3 c, float amount)
{
    float grey = dot(c, vec3(0.2989999949932098388671875, 0.58700001239776611328125, 0.114000000059604644775390625));
    return clamp(mix(vec3(grey), c, vec3(amount)), vec3(0.0), vec3(1.0));
}

void main()
{
    vec2 uv = vTexCoord;
    float y = 1.0 - uv.y;
    float aspect = uResolution.x / max(uResolution.y, 1.0);
    vec3 light = vec3(0.0);
    float coverage = 0.0;
    float _495;
    for (int layer = 0; layer < 3; layer++)
    {
        float l = float(layer);
        float x = uv.x;
        float param = x;
        float param_1 = (mirrored(param) * 0.89999997615814208984375) + (0.039999999105930328369140625 * l);
        float a = smoothSpectrum(param_1);
        float swell = sin((((x * aspect) * (0.89999997615814208984375 + (0.5 * l))) + (uTime * (0.25 + (0.100000001490116119384765625 * l)))) + (l * 2.099999904632568359375));
        float h = ((0.100000001490116119384765625 + (0.07999999821186065673828125 * l)) + (a * (0.4199999868869781494140625 - (0.07999999821186065673828125 * l)))) + (0.039999999105930328369140625 * swell);
        h *= (1.0 + (0.100000001490116119384765625 * uBass));
        float d = y - h;
        float param_2 = (((x * uResolution.x) / (18.0 + (6.0 * l))) + (uTime * (0.4000000059604644775390625 + (0.1500000059604644775390625 * l)))) + (l * 17.0);
        float rays = _noise(param_2);
        rays = 0.3499999940395355224609375 + ((0.64999997615814208984375 * rays) * rays);
        float height = 0.180000007152557373046875 + (0.449999988079071044921875 * a);
        float curtain = (exp((-max(d, 0.0)) / height) * rays) * smoothstep(-0.02999999932944774627685546875, 0.0500000007450580596923828125, d);
        float ribbon = exp((-(d * d)) / 0.00120000005699694156646728515625) * 0.800000011920928955078125;
        if (d < 0.0)
        {
            _495 = exp(d / 0.0500000007450580596923828125) * 0.3499999940395355224609375;
        }
        else
        {
            _495 = 0.0;
        }
        float below = _495;
        float energy = (((curtain * (0.3499999940395355224609375 + (0.89999997615814208984375 * a))) + (ribbon * (0.300000011920928955078125 + a))) + (below * (0.20000000298023223876953125 + (0.5 * a)))) * (1.0 - (0.25 * l));
        vec3 c = mix(uColor1.xyz, uColor2.xyz, vec3(clamp(d / height, 0.0, 1.0)));
        c = mix(c, uColor3.xyz, vec3(0.20000000298023223876953125 * l));
        c = saturateColor(c, 1.89999997615814208984375);
        light += (c * energy);
        coverage += (energy * 0.0500000007450580596923828125);
    }
    float top = smoothstep(1.0, 0.60000002384185791015625, y);
    float k = top * uFade;
    light = vec3(1.0) - exp((-light) * (0.89999997615814208984375 + (0.4000000059604644775390625 * uBass)));
    fragColor = vec4(light * k, clamp(coverage * k, 0.0, 0.3499999940395355224609375)) * uOpacity;
}
