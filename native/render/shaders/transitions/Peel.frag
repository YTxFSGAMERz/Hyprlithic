#version 150

struct buf
{
    mat4 qt_Matrix;
    float qt_Opacity;
    float progress;
};

uniform buf _19;

uniform sampler2D toImage;
uniform sampler2D fromImage;

in vec2 qt_TexCoord0;
out vec4 fragColor;

void main()
{
    vec2 uv = qt_TexCoord0;
    float threshold = _19.progress;
    float diagonal = (uv.x + uv.y) / 2.0;
    if (diagonal < threshold)
    {
        fragColor = texture(toImage, uv) * _19.qt_Opacity;
    }
    else
    {
        vec2 newUv = uv - vec2(_19.progress * 0.20000000298023223876953125);
        fragColor = texture(fromImage, newUv) * _19.qt_Opacity;
    }
}
