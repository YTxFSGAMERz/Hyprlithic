#version 300 es
precision highp float;

in vec2 vTexCoord;
out vec4 fragColor;

uniform float uOpacity;
uniform vec2 uTexelStep;
uniform vec2 uFootprint;
uniform sampler2D uSource;

const int MAX_TAPS = 8;

float catmullRom(float x) {
    x = abs(x);
    if (x < 1.0) return (1.5 * x - 2.5) * x * x + 1.0;
    if (x < 2.0) return ((-0.5 * x + 2.5) * x - 4.0) * x + 2.0;
    return 0.0;
}

void main() {
    vec2 scale = max(uFootprint, vec2(1.0));
    vec2 radius = 2.0 * scale;
    vec2 stride = max(vec2(1.0), ceil(radius / float(MAX_TAPS)));
    vec2 pos = vTexCoord / max(uTexelStep, vec2(1e-6));
    vec2 base = floor(pos - 0.5) + 0.5;

    float wx[2 * MAX_TAPS + 1];
    float wy[2 * MAX_TAPS + 1];
    for (int i = 0; i <= 2 * MAX_TAPS; i++) {
        float o = float(i - MAX_TAPS);
        wx[i] = catmullRom((base.x + o * stride.x - pos.x) / scale.x);
        wy[i] = catmullRom((base.y + o * stride.y - pos.y) / scale.y);
    }

    vec4 acc = vec4(0.0);
    float weightSum = 0.0;
    for (int j = 0; j <= 2 * MAX_TAPS; j++) {
        if (wy[j] == 0.0) continue;
        float ty = base.y + float(j - MAX_TAPS) * stride.y;
        for (int i = 0; i <= 2 * MAX_TAPS; i++) {
            if (wx[i] == 0.0) continue;
            float tx = base.x + float(i - MAX_TAPS) * stride.x;
            float w = wx[i] * wy[j];
            acc += w * texture(uSource, vec2(tx, ty) * uTexelStep);
            weightSum += w;
        }
    }
    vec4 res = weightSum > 0.0 ? (acc / weightSum) : vec4(0.0);
    fragColor = clamp(res, 0.0, 1.0) * uOpacity;
}
