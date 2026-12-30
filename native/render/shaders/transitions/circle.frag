#version 150

struct buf
{
    mat4 qt_Matrix;
    float qt_Opacity;
    float progress;
    vec2 aspectRatio;
};

uniform buf _24;

uniform sampler2D toImage;
uniform sampler2D fromImage;

in vec2 qt_TexCoord0;
out vec4 fragColor;

void main()
{
    vec2 uv = qt_TexCoord0;
    vec2 center = vec2(0.5);
    vec2 scaledUV = (uv - center) * _24.aspectRatio;
    float _distance = length(scaledUV);
    float threshold = _24.progress;
    if (_distance < threshold)
    {
        fragColor = texture(toImage, uv) * _24.qt_Opacity;
    }
    else
    {
        fragColor = texture(fromImage, uv) * _24.qt_Opacity;
    }
}
