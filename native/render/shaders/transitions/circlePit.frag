#version 150

struct buf
{
    mat4 qt_Matrix;
    float qt_Opacity;
    float progress;
};

uniform buf _27;

uniform sampler2D toImage;
uniform sampler2D fromImage;

in vec2 qt_TexCoord0;
out vec4 fragColor;

void main()
{
    vec2 uv = qt_TexCoord0;
    vec2 center = vec2(0.5);
    float _distance = length(uv - center);
    float threshold = _27.progress;
    if (_distance < threshold)
    {
        fragColor = texture(toImage, uv) * _27.qt_Opacity;
    }
    else
    {
        fragColor = texture(fromImage, uv) * _27.qt_Opacity;
    }
}
