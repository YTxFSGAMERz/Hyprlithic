#pragma once

#include "hyprlithic_render.h"
#include <cstdint>
#include <vector>

namespace hyprlithic::render {

struct RectI {
    int x = 0;
    int y = 0;
    int w = 0;
    int h = 0;
};

/** Rasterizes the Liquid Glass Top Bar pill + optional 2x4 Resources Popup into tightly packed RGBA8. */
bool render_resources_ui_rgba(
    const HyprlithicTelemetryView& v,
    uint32_t width,
    uint32_t height,
    std::vector<uint8_t>& out_rgba,
    RectI& out_reclaim_btn
);

} // namespace hyprlithic::render
