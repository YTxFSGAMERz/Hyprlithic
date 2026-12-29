#pragma once

#include "hyprlithic_render.h"
#include <cstdint>
#include <vector>

namespace hyprlithic::render {

struct GlassRegion {
    float x = 0.0f;
    float y = 0.0f;
    float w = 0.0f;
    float h = 0.0f;
    float radius = 0.0f;
    float opacity = 1.0f;
};

struct ResourcesLayoutResult {
    HyprlithicRect pill_rect{};
    HyprlithicRect reclaim_btn{};
    GlassRegion pill_glass{};
    GlassRegion popup_glass{};
    bool has_popup_glass = false;
};

/** Rasterizes the Material 3 Expressive Top Bar pill + animated 2x4 Resources Popup
 *  using Material Symbols Rounded icons and Google Sans Flex typography (transparent glass body
 *  so the real GLSL liquidLens.frag pass refracts the captured desktop right underneath). */
bool render_resources_ui_rgba(
    const HyprlithicTelemetryView& v,
    uint32_t width,
    uint32_t height,
    std::vector<uint8_t>& out_rgba,
    ResourcesLayoutResult& out_layout
);

} // namespace hyprlithic::render
