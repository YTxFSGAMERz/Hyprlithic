#include "hyprlithic_render.h"

#include <cstdio>
#include <cstdlib>
#include <cstring>

int main(int argc, char** argv) {
    const char* shader_dir = (argc > 1) ? argv[1] : "shaders";

    // 1. Pango+Cairo text measurement test
    int tw = 0, th = 0;
    if (!hyprlithic_renderer_measure_text("Hyprlithic 100%", "Sans Bold 14", &tw, &th) || tw <= 0 || th <= 0) {
        std::fprintf(stderr, "FAIL: pango text measure failed (%dx%d)\n", tw, th);
        return 1;
    }
    std::printf("PASS: Pango text measure 'Hyprlithic 100%%' -> %dx%d px\n", tw, th);

    // 2. Headless EGL 1.5 + GLES 3.2 Liquid Glass shader compilation & render test
    HyprlithicRenderer* renderer = hyprlithic_renderer_create_headless(shader_dir);
    if (renderer == nullptr) {
        std::fprintf(stderr, "FAIL: renderer allocation returned null\n");
        return 1;
    }

    const char* gl_ver = hyprlithic_renderer_gl_version(renderer);
    std::printf("INFO: GL_VERSION = %s\n", gl_ver ? gl_ver : "(null)");

    if (!hyprlithic_renderer_shaders_ready(renderer)) {
        std::fprintf(stderr, "FAIL: shaders not ready: %s\n", hyprlithic_renderer_last_error(renderer));
        hyprlithic_renderer_destroy(renderer);
        return 1;
    }
    std::printf("PASS: liquidLens.frag, frostedEdge.frag, areaDownsample.frag compiled & linked (GLES 3.00)\n");

    HyprlithicGlassParams params{};
    params.radii[0] = params.radii[1] = params.radii[2] = params.radii[3] = 16.0f;
    params.wash[0] = 0.08f;
    params.wash[1] = 0.14f;
    params.wash[2] = 0.18f;
    params.wash[3] = 0.45f;
    params.opacity = 1.0f;
    params.width = 240.0f;
    params.height = 120.0f;
    params.rim_width = 14.0f;
    params.pull = 12.0f;
    params.split = 0.04f;
    params.haze = 4.0f;
    params.vividness = 1.2f;
    params.sheen = 0.85f;
    params.edge = 0.0f;

    if (!hyprlithic_renderer_draw_glass_offscreen(renderer, &params, 0)) {
        std::fprintf(stderr, "FAIL: liquidLens offscreen draw failed: %s\n", hyprlithic_renderer_last_error(renderer));
        hyprlithic_renderer_destroy(renderer);
        return 1;
    }
    std::printf("PASS: liquidLens offscreen draw succeeded\n");

    if (!hyprlithic_renderer_draw_glass_offscreen(renderer, &params, 1)) {
        std::fprintf(stderr, "FAIL: frostedEdge offscreen draw failed: %s\n", hyprlithic_renderer_last_error(renderer));
        hyprlithic_renderer_destroy(renderer);
        return 1;
    }
    std::printf("PASS: frostedEdge offscreen draw succeeded\n");

    hyprlithic_renderer_destroy(renderer);
    std::printf("ALL RENDER TESTS PASSED\n");
    return 0;
}
