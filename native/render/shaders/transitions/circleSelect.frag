#version 150

struct buf
{
    mat4 qt_Matrix;
    float qt_Opacity;
    float progress;
    vec2 aspectRatio;
    vec2 origin;
};

uniform buf _19;

uniform sampler2D toImage;
uniform sampler2D fromImage;

in vec2 qt_TexCoord0;
out vec4 fragColor;

void main()
{
    vec2 uv = qt_TexCoord0;
    vec2 scaledUV = (uv - _19.origin) * _19.aspectRatio;
    float _distance = length(scaledUV);
    vec2 maxVec = max(_19.origin, vec2(1.0) - _19.origin) * _19.aspectRatio;
    float maxDistance = length(maxVec);
    float threshold = _19.progress * maxDistance;
    if (_distance < threshold)
    {
        fragColor = texture(toImage, uv) * _19.qt_Opacity;
    }
    else
    {
        fragColor = texture(fromImage, uv) * _19.qt_Opacity;
    }
}
