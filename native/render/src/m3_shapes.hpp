#pragma once

#include "hyprlithic_render.h"

namespace hyprlithic::render {

float rounded_rect_sdf(float px, float py, float half_w, float half_h,
                       const float radii[4], float superellipse_n);

float m3_shape_sdf(int32_t shape, float px, float py, float custom_sides);
float m3_shape_min_boundary_radius(int32_t shape);

float tab_fillet_sdf(float px, float py, float w, float h,
                     const float radii[4],
                     const float flares[2],
                     const float hangs[2],
                     float edge);

} // namespace hyprlithic::render
