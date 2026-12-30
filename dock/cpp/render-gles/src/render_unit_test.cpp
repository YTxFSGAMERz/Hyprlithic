#include "dock_renderer_core.hpp"

#include <cassert>
#include <cmath>
#include <iostream>
#include <vector>

int main() {
    using hyprlithic::dock::DockEglCore;
    using hyprlithic::dock::FrameDrawParams;
    using hyprlithic::dock::lanczos3_resize_rgba8;
    using hyprlithic::dock::round_scaled_px;

    // Fractional scale rounding invariants (round half away from zero).
    assert(round_scaled_px(0, 120) == 0);
    assert(round_scaled_px(100, 120) == 100);
    assert(round_scaled_px(100, 150) == 125);
    assert(round_scaled_px(100, 180) == 150);
    assert(round_scaled_px(100, 210) == 175);
    assert(round_scaled_px(51, 150) == 64);
    assert(round_scaled_px(1, 180) == 2);

    // Two-pass Lanczos-3 downsampler preserves uniform colors & exact dimensions.
    {
        const int32_t sw = 128;
        const int32_t sh = 128;
        const int32_t dw = 78;
        const int32_t dh = 78;
        std::vector<uint8_t> src(static_cast<std::size_t>(sw * sh * 4));
        for (std::size_t i = 0; i < static_cast<std::size_t>(sw * sh); ++i) {
            src[i * 4 + 0] = 64;
            src[i * 4 + 1] = 160;
            src[i * 4 + 2] = 240;
            src[i * 4 + 3] = 255;
        }
        const auto dst = lanczos3_resize_rgba8(src.data(), sw, sh, dw, dh);
        assert(dst.size() == static_cast<std::size_t>(dw * dh * 4));
        for (std::size_t i = 0; i < static_cast<std::size_t>(dw * dh); ++i) {
            assert(std::abs(static_cast<int>(dst[i * 4 + 0]) - 64) <= 1);
            assert(std::abs(static_cast<int>(dst[i * 4 + 1]) - 160) <= 1);
            assert(std::abs(static_cast<int>(dst[i * 4 + 2]) - 240) <= 1);
            assert(dst[i * 4 + 3] == 255);
        }
    }

    // Premultiplied alpha invariant: transparent pixels never bleed RGB.
    {
        std::vector<uint8_t> src(16 * 16 * 4, 0);
        for (std::size_t i = 0; i < 16 * 16; ++i) {
            src[i * 4 + 0] = 255;
            src[i * 4 + 3] = 0;
        }
        const auto dst = lanczos3_resize_rgba8(src.data(), 16, 16, 8, 8);
        for (uint8_t v : dst) {
            assert(v == 0);
        }
    }

    DockEglCore core;
    assert(!core.is_ready());
    assert(!core.has_surface());
    assert(!core.swap_interval_zero());
    assert(core.frame_count() == 0);
    assert(!core.init_display(0));
    assert(!core.last_error().empty());

    FrameDrawParams params{};
    params.width_px = 320;
    params.height_px = 80;
    params.logical_width = 320.0F;
    params.logical_height = 80.0F;
    params.capsule = {16.0F, 8.0F, 288.0F, 64.0F, 16.8F, 1.0F};
    hyprlithic::dock::TileDrawParams tile{};
    tile.x = 24.0F;
    tile.y = 16.0F;
    tile.size = 48.0F;
    tile.badge_count = 12;
    tile.badge_visible = true;
    tile.progress = 0.65F;
    tile.progress_visible = true;
    tile.is_minimized = true;
    tile.is_urgent = true;
    hyprlithic::dock::DividerDrawParams div{};
    div.x = 80.0F;
    div.y = 14.0F;
    div.w = 1.0F;
    div.h = 38.0F;
    params.dividers = &div;
    params.divider_count = 1;
    params.poof = {true, 100.0F, 30.0F, 0.5F};
    params.tiles = &tile;
    params.tile_count = 1;
    params.dim_minimized = true;
    assert(!core.render_frame(params));
    assert(!core.supports_dmabuf_import());
    assert(!core.create_surface(0, 320, 80));
    assert(!core.init_icon_atlas(78, 16));

    core.destroy_surface();
    core.shutdown();
    core.shutdown();

    std::cout << "dock_render_unit_test: PASS\n";
    return 0;
}
