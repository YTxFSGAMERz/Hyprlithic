#version 150

struct buf
{
    mat4 qt_Matrix;
    float qt_Opacity;
    float progress;
};

uniform buf _32;

uniform sampler2D fromImage;
uniform sampler2D toImage;

in vec2 qt_TexCoord0;
out vec4 fragColor;

void main()
{
    vec4 from = texture(fromImage, qt_TexCoord0);
    vec4 to = texture(toImage, qt_TexCoord0);
    fragColor = mix(from, to, vec4(_32.progress)) * _32.qt_Opacity;
}
