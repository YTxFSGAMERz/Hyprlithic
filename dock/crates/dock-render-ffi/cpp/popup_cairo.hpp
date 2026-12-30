#pragma once

#include <cstdint>

#include "rust/cxx.h"

namespace hyprlithic::dock {

struct PopupPaintPod;
struct PopupRowPod;

/// Render a Liquid Glass styled tooltip, context menu, "Remove" tag, Stacks
/// popover (Fan/Grid/List), or window preview card into a caller-supplied
/// `WL_SHM_FORMAT_ARGB8888` buffer (`width_px * height_px * 4` bytes).
/// Frees all Cairo/Pango state before returning so closed popups hold 0 bytes.
bool paint_popup_argb32(
    const PopupPaintPod& spec,
    rust::Slice<const PopupRowPod> rows,
    rust::Slice<const uint8_t> preview_rgba,
    rust::Slice<uint8_t> out_argb);

}  // namespace hyprlithic::dock