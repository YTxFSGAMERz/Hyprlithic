#version 300 es
precision highp float;
precision highp int;

uniform float uOpacity;
uniform float uProgress;
uniform float uTime;

uniform highp sampler2D uFromImage;
uniform highp sampler2D uToImage;

in vec2 vTexCoord;
layout(location = 0) out vec4 fragColor;

float rand(vec2 co)
{
    return fract(sin(dot(co, vec2(12.98980045318603515625, 78.233001708984375))) * 43758.546875);
}

float _noise(vec2 uv)
{
    vec2 i = floor(uv);
    vec2 f = fract(uv);
    vec2 param = i;
    float a = rand(param);
    vec2 param_1 = i + vec2(1.0, 0.0);
    float b = rand(param_1);
    vec2 param_2 = i + vec2(0.0, 1.0);
    float c = rand(param_2);
    vec2 param_3 = i + vec2(1.0);
    float d = rand(param_3);
    vec2 u = (f * f) * (vec2(3.0) - (f * 2.0));
    return (mix(a, b, u.x) + (((c - a) * u.y) * (1.0 - u.x))) + (((d - b) * u.x) * u.y);
}

void main()
{
    vec2 uv = vTexCoord;
    vec2 param = uv * 6.0;
    vec2 param_1 = uv * 15.0;
    float n = (_noise(param) * 0.699999988079071044921875) + (_noise(param_1) * 0.300000011920928955078125);
    float reveal = step(n, uProgress);
    float dist = abs(n - uProgress);
    float edgeGlow = 1.0 - smoothstep(0.0, 0.0500000007450580596923828125, dist);
    vec4 colorOld = texture(uFromImage, uv);
    vec4 colorNew = texture(uToImage, uv);
    vec4 result = mix(colorOld, colorNew, vec4(reveal));
    vec4 _172 = result;
    vec3 _174 = _172.xyz + ((vec3(1.0, 0.819999992847442626953125, 0.449999988079071044921875) * edgeGlow) * 1.2999999523162841796875);
    result.x = _174.x;
    result.y = _174.y;
    result.z = _174.z;
    fragColor = result * uOpacity;
}
