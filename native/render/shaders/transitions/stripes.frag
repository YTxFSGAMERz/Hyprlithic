#version 300 es
precision highp float;
precision highp int;

uniform float uOpacity;
uniform float uProgress;
uniform float uAspectX;
uniform float uAspectY;
uniform vec2 uAspectRatio;
uniform vec2 uOrigin;
uniform highp sampler2D uFromImage;
uniform highp sampler2D uToImage;

in vec2 vTexCoord;
layout(location = 0) out vec4 fragColor;

void main()
{
    vec2 uv = vTexCoord;
    vec4 color1 = texture(uFromImage, uv);
    vec4 color2 = texture(uToImage, uv);
    float stripes = 12.0;
    float angleRad = 0.52359879016876220703125;
    float edgeSmooth = 0.0199999995529651641845703125;
    float cosA = cos(angleRad);
    float sinA = sin(angleRad);
    float stripeCoord = (uv.x * cosA) + (uv.y * sinA);
    float perpCoord = ((-uv.x) * sinA) + (uv.y * cosA);
    float minPerp = min(min(0.0 * cosA, (-sinA) + (0.0 * cosA)), min((0.0 * cosA) + cosA, (-sinA) + cosA));
    float maxPerp = max(max(0.0 * cosA, (-sinA) + (0.0 * cosA)), max((0.0 * cosA) + cosA, (-sinA) + cosA));
    float stripePos = stripeCoord * stripes;
    int stripeIndex = int(floor(stripePos));
    bool isOdd = mod(float(stripeIndex), 2.0) != 0.0;
    float normalizedPos = clamp(stripePos / stripes, 0.0, 1.0);
    float maxDelay = 0.100000001490116119384765625;
    float stripeDelay = normalizedPos * maxDelay;
    float stripeProgress;
    if (uProgress <= stripeDelay)
    {
        stripeProgress = 0.0;
    }
    else
    {
        if (uProgress >= (stripeDelay + (1.0 - maxDelay)))
        {
            stripeProgress = 1.0;
        }
        else
        {
            float activeStart = stripeDelay;
            float activeEnd = stripeDelay + (1.0 - maxDelay);
            stripeProgress = (uProgress - activeStart) / (activeEnd - activeStart);
        }
    }
    float perpRange = maxPerp - minPerp;
    float margin = edgeSmooth;
    float edgePos;
    if (isOdd)
    {
        edgePos = (maxPerp + margin) - (stripeProgress * (perpRange + (margin * 2.0)));
    }
    else
    {
        edgePos = (minPerp - margin) + (stripeProgress * (perpRange + (margin * 2.0)));
    }
    float mask;
    if (isOdd)
    {
        mask = smoothstep(edgePos - edgeSmooth, edgePos + edgeSmooth, perpCoord);
    }
    else
    {
        mask = 1.0 - smoothstep(edgePos - edgeSmooth, edgePos + edgeSmooth, perpCoord);
    }
    if (uProgress <= 0.0)
    {
        fragColor = color1;
    }
    else
    {
        if (uProgress >= 1.0)
        {
            fragColor = color2;
        }
        else
        {
            fragColor = mix(color1, color2, vec4(mask));
            float edgeDist = abs(perpCoord - edgePos);
            float shadowStr = 1.0 - smoothstep(0.0, edgeSmooth * 2.5, edgeDist);
            shadowStr *= (0.20000000298023223876953125 * (1.0 - (abs(stripeProgress - 0.5) * 2.0)));
            vec4 _272 = fragColor;
            vec3 _274 = _272.xyz * (1.0 - shadowStr);
            fragColor.x = _274.x;
            fragColor.y = _274.y;
            fragColor.z = _274.z;
            float vignette = 1.0 - ((uProgress * 0.100000001490116119384765625) * (1.0 - (abs(stripeProgress - 0.5) * 2.0)));
            vec4 _295 = fragColor;
            vec3 _297 = _295.xyz * vignette;
            fragColor.x = _297.x;
            fragColor.y = _297.y;
            fragColor.z = _297.z;
        }
    }
    fragColor *= uOpacity;
}
