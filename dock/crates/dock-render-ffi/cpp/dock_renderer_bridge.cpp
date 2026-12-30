#include "dock_renderer_bridge.hpp"

#include "dock-render-ffi/src/lib.rs.h"

namespace hyprlithic::dock {

bool DockRenderer::init_display(std::uintptr_t wl_display_ptr) {
    return core_.init_display(wl_display_ptr);
}

bool DockRenderer::create_surface(std::uintptr_t wl_surface_ptr,
                                  int32_t width_px,
                                  int32_t height_px) {
    return core_.create_surface(wl_surface_ptr, width_px, height_px);
}

void DockRenderer::resize_surface(int32_t width_px, int32_t height_px) {
    core_.resize_surface(width_px, height_px);
}

void DockRenderer::destroy_surface() {
    core_.destroy_surface();
}

void DockRenderer::shutdown() {
    core_.shutdown();
}

bool DockRenderer::init_icon_atlas(int32_t slot_px, int32_t max_slots) {
    return core_.init_icon_atlas(slot_px, max_slots);
}

bool DockRenderer::upload_icon_rgba8(
    uint32_t slot,
    int32_t src_w,
    int32_t src_h,
    rust::Slice<const uint8_t> src_rgba) {
    return core_.upload_icon_rgba8(slot, src_w, src_h, src_rgba.data(), src_rgba.size());
}

bool DockRenderer::render_frame(
    const DockFramePod& frame,
    rust::Slice<const RenderDividerPod> dividers,
    rust::Slice<const RenderTilePod> tiles) {
    // Reuse scratch buffers to guarantee zero per-frame heap allocations.
    divider_scratch_.resize(dividers.size());
    for (std::size_t i = 0; i < dividers.size(); ++i) {
        const RenderDividerPod& d = dividers[i];
        divider_scratch_[i] = DividerDrawParams{
            .x = d.x,
            .y = d.y,
            .w = d.w,
            .h = d.h,
        };
    }

    tile_scratch_.resize(tiles.size());
    for (std::size_t i = 0; i < tiles.size(); ++i) {
        const RenderTilePod& t = tiles[i];
        tile_scratch_[i] = TileDrawParams{
            .x = t.x,
            .y = t.y,
            .size = t.size,
            .bounce_offset_y = t.bounce_offset_y,
            .opacity = t.opacity,
            .progress = t.progress,
            .atlas_slot = t.atlas_slot,
            .badge_count = t.badge_count,
            .is_running = t.is_running,
            .is_focused = t.is_focused,
            .is_pressed = t.is_pressed,
            .badge_visible = t.badge_visible,
            .progress_visible = t.progress_visible,
            .is_minimized = t.is_minimized,
            .is_urgent = t.is_urgent,
        };
    }

    FrameDrawParams params{};
    params.width_px = frame.buffer_width;
    params.height_px = frame.buffer_height;
    params.logical_width = frame.logical_width;
    params.logical_height = frame.logical_height;
    params.scale = frame.scale;
    params.clear_color = {
        frame.clear_r,
        frame.clear_g,
        frame.clear_b,
        frame.clear_a,
    };
    params.capsule = {
        frame.capsule_x,
        frame.capsule_y,
        frame.capsule_w,
        frame.capsule_h,
        frame.capsule_radius,
        frame.capsule_opacity,
    };
    params.pill = {
        frame.pill_x,
        frame.pill_y,
        frame.pill_w,
        frame.pill_h,
        frame.pill_opacity,
    };
    params.poof = {
        frame.poof_active,
        frame.poof_x,
        frame.poof_y,
        frame.poof_progress,
    };
    params.tint_r = frame.tint_r;
    params.tint_g = frame.tint_g;
    params.tint_b = frame.tint_b;
    params.material = static_cast<uint8_t>(frame.material);
    params.icon_style = static_cast<uint8_t>(frame.icon_style);
    params.appearance = static_cast<uint8_t>(frame.appearance);
    params.edge = frame.edge;
    params.reduce_transparency = frame.reduce_transparency;
    params.increase_contrast = frame.increase_contrast;
    params.show_indicators = frame.show_indicators;
    params.dim_minimized = frame.dim_minimized;
    params.dividers = divider_scratch_.data();
    params.divider_count = divider_scratch_.size();
    params.tiles = tile_scratch_.data();
    params.tile_count = tile_scratch_.size();
    return core_.render_frame(params);
}

bool DockRenderer::supports_dmabuf_import() const {
    return core_.supports_dmabuf_import();
}

bool DockRenderer::is_ready() const {
    return core_.is_ready();
}

bool DockRenderer::has_surface() const {
    return core_.has_surface();
}

bool DockRenderer::swap_interval_zero() const {
    return core_.swap_interval_zero();
}

int32_t DockRenderer::atlas_slot_px() const {
    return core_.atlas_slot_px();
}

uint64_t DockRenderer::frame_count() const {
    return core_.frame_count();
}

rust::String DockRenderer::gl_vendor() const {
    return rust::String(core_.gl_vendor());
}

rust::String DockRenderer::gl_renderer() const {
    return rust::String(core_.gl_renderer());
}

rust::String DockRenderer::gl_version() const {
    return rust::String(core_.gl_version());
}

rust::String DockRenderer::last_error() const {
    return rust::String(core_.last_error());
}

std::unique_ptr<DockRenderer> new_dock_renderer() {
    return std::make_unique<DockRenderer>();
}

}  // namespace hyprlithic::dock
