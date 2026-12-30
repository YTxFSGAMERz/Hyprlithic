#pragma once

#include <cstdint>
#include <memory>

#include "dock_renderer_core.hpp"
#include "rust/cxx.h"

namespace hyprlithic::dock {

struct DockFramePod;
struct RenderDividerPod;
struct RenderTilePod;

class DockRenderer {
public:
    DockRenderer() = default;

    bool init_display(std::uintptr_t wl_display_ptr);
    bool create_surface(std::uintptr_t wl_surface_ptr, int32_t width_px, int32_t height_px);
    void resize_surface(int32_t width_px, int32_t height_px);
    void destroy_surface();
    void shutdown();

    bool init_icon_atlas(int32_t slot_px, int32_t max_slots);
    bool upload_icon_rgba8(
        uint32_t slot,
        int32_t src_w,
        int32_t src_h,
        rust::Slice<const uint8_t> src_rgba);

    bool render_frame(
        const DockFramePod& frame,
        rust::Slice<const RenderDividerPod> dividers,
        rust::Slice<const RenderTilePod> tiles);

    bool supports_dmabuf_import() const;

    bool is_ready() const;
    bool has_surface() const;
    bool swap_interval_zero() const;
    int32_t atlas_slot_px() const;
    uint64_t frame_count() const;

    rust::String gl_vendor() const;
    rust::String gl_renderer() const;
    rust::String gl_version() const;
    rust::String last_error() const;

private:
    DockEglCore core_;
    std::vector<DividerDrawParams> divider_scratch_;
    std::vector<TileDrawParams> tile_scratch_;
};

std::unique_ptr<DockRenderer> new_dock_renderer();

}  // namespace hyprlithic::dock
