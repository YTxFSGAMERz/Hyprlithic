#pragma once

#include <cstdint>
#include <string>
#include <vector>

#include <EGL/egl.h>

struct wl_egl_window;

namespace hyprlithic::dock {

struct ClearColor {
    float r = 0.0F;
    float g = 0.0F;
    float b = 0.0F;
    float a = 0.0F;
};

struct CapsuleChromeParams {
    float x = 0.0F;
    float y = 0.0F;
    float w = 0.0F;
    float h = 0.0F;
    float radius = 0.0F;
    float opacity = 0.0F;
};

struct IndicatorPillParams {
    float x = 0.0F;
    float y = 0.0F;
    float w = 0.0F;
    float h = 0.0F;
    float opacity = 0.0F;
};

struct TileDrawParams {
    float x = 0.0F;
    float y = 0.0F;
    float size = 0.0F;
    float bounce_offset_y = 0.0F;
    float opacity = 1.0F;
    float progress = 0.0F;
    uint32_t atlas_slot = 0;
    int32_t badge_count = 0;
    bool is_running = false;
    bool is_focused = false;
    bool is_pressed = false;
    bool badge_visible = false;
    bool progress_visible = false;
    bool is_minimized = false;
    bool is_urgent = false;
};

struct DividerDrawParams {
    float x = 0.0F;
    float y = 0.0F;
    float w = 1.0F;
    float h = 0.0F;
};

struct PoofBurstParams {
    bool active = false;
    float x = 0.0F;
    float y = 0.0F;
    float progress = 0.0F;  // 0.0 -> 1.0
};

struct FrameDrawParams {
    int32_t width_px = 0;
    int32_t height_px = 0;
    float logical_width = 0.0F;
    float logical_height = 0.0F;
    float scale = 1.0F;
    ClearColor clear_color{};
    CapsuleChromeParams capsule{};
    IndicatorPillParams pill{};
    PoofBurstParams poof{};
    float tint_r = 0.35F;
    float tint_g = 0.62F;
    float tint_b = 1.0F;
    uint8_t material = 1;    // 0=Regular, 1=Clear, 2=Tinted, 3=Solid
    uint8_t icon_style = 0;  // 0=Default, 1=Dark, 2=ClearL, 3=ClearD, 4=TintedL, 5=TintedD
    uint8_t appearance = 1;  // 0=Light, 1=Dark
    uint8_t edge = 0;        // 0=Bottom, 1=Left, 2=Right, 3=Top
    bool reduce_transparency = false;
    bool increase_contrast = false;
    bool show_indicators = true;
    bool dim_minimized = true;
    const DividerDrawParams* dividers = nullptr;
    std::size_t divider_count = 0;
    const TileDrawParams* tiles = nullptr;
    std::size_t tile_count = 0;
};

/// Compute physical buffer pixels from logical points and fractional scale/120
/// using round-half-away-from-zero (prevents 1 px seams at 125%, 150%, 175%).
[[nodiscard]] int32_t round_scaled_px(int32_t logical_px, uint32_t scale_120) noexcept;

/// Separable two-pass Lanczos-3 resampler for straight RGBA8 icons.
/// Resamples in premultiplied space so semi-transparent edges never develop
/// dark fringes, and clamps ringing overshoot cleanly to `[0, 255]`.
[[nodiscard]] std::vector<uint8_t> lanczos3_resize_rgba8(
    const uint8_t* src_rgba,
    int32_t src_w,
    int32_t src_h,
    int32_t dst_w,
    int32_t dst_h);

/// Pure C++23 EGL/OpenGL ES 3.x renderer for Hyprlithic Dock.
class DockEglCore {
public:
    DockEglCore() = default;
    ~DockEglCore();

    DockEglCore(const DockEglCore&) = delete;
    DockEglCore& operator=(const DockEglCore&) = delete;
    DockEglCore(DockEglCore&&) = delete;
    DockEglCore& operator=(DockEglCore&&) = delete;

    [[nodiscard]] bool init_display(std::uintptr_t wl_display_ptr);
    [[nodiscard]] bool create_surface(std::uintptr_t wl_surface_ptr,
                                      int32_t width_px,
                                      int32_t height_px);
    void resize_surface(int32_t width_px, int32_t height_px);
    void destroy_surface();
    void shutdown();

    /// Allocate (or reallocate when slot_px changes) the GL_TEXTURE_2D_ARRAY
    /// icon atlas sized once to `ceil(tile_size * max_scale * dpr)`.
    [[nodiscard]] bool init_icon_atlas(int32_t slot_px, int32_t max_slots);

    /// Downsample an RGBA8 icon via two-pass Lanczos-3 and upload to `slot`.
    [[nodiscard]] bool upload_icon_rgba8(
        uint32_t slot,
        int32_t src_w,
        int32_t src_h,
        const uint8_t* src_rgba,
        std::size_t byte_len);

    [[nodiscard]] bool render_frame(const FrameDrawParams& params);

    /// Check whether zero-copy EGLImageKHR Linux DMA-BUF import is supported.
    [[nodiscard]] bool supports_dmabuf_import() const noexcept;

    /// Import a single-plane Linux DMA-BUF fd via EGLImageKHR and copy out tightly
    /// packed straight RGBA8 preview pixels (returns false cleanly if unsupported).
    [[nodiscard]] bool readback_dmabuf_preview_rgba8(
        int32_t fd,
        uint32_t fourcc,
        uint32_t width,
        uint32_t height,
        uint32_t stride,
        uint32_t offset,
        uint64_t modifier,
        uint32_t dst_w,
        uint32_t dst_h,
        std::vector<uint8_t>& out_rgba);

    [[nodiscard]] bool is_ready() const noexcept { return egl_context_ != EGL_NO_CONTEXT; }
    [[nodiscard]] bool has_surface() const noexcept { return egl_surface_ != EGL_NO_SURFACE; }
    [[nodiscard]] bool swap_interval_zero() const noexcept { return swap_interval_zero_; }
    [[nodiscard]] int32_t buffer_width() const noexcept { return buffer_width_; }
    [[nodiscard]] int32_t buffer_height() const noexcept { return buffer_height_; }
    [[nodiscard]] int32_t atlas_slot_px() const noexcept { return atlas_slot_px_; }
    [[nodiscard]] int32_t atlas_max_slots() const noexcept { return atlas_max_slots_; }
    [[nodiscard]] uint64_t frame_count() const noexcept { return frame_count_; }

    [[nodiscard]] const std::string& gl_vendor() const noexcept { return gl_vendor_; }
    [[nodiscard]] const std::string& gl_renderer() const noexcept { return gl_renderer_; }
    [[nodiscard]] const std::string& gl_version() const noexcept { return gl_version_; }
    [[nodiscard]] const std::string& last_error() const noexcept { return last_error_; }

private:
    [[nodiscard]] bool ensure_current() const;
    [[nodiscard]] bool ensure_shader_resources();
    void destroy_shader_resources();
    void destroy_atlas_resources();
    void query_gl_strings();

    EGLDisplay egl_display_ = EGL_NO_DISPLAY;
    EGLConfig egl_config_ = nullptr;
    EGLContext egl_context_ = EGL_NO_CONTEXT;
    EGLSurface egl_surface_ = EGL_NO_SURFACE;
    wl_egl_window* egl_window_ = nullptr;

    uint32_t chrome_program_ = 0;
    uint32_t icon_program_ = 0;
    uint32_t overlay_program_ = 0;
    uint32_t fx_program_ = 0;
    uint32_t empty_vao_ = 0;

    int32_t u_resolution_ = -1;
    int32_t u_capsule_ = -1;
    int32_t u_capsule_meta_ = -1;
    int32_t u_pill_ = -1;
    int32_t u_pill_opacity_ = -1;
    int32_t u_style_ = -1;

    int32_t u_icon_resolution_ = -1;
    int32_t u_icon_rect_ = -1;
    int32_t u_icon_meta_ = -1;
    int32_t u_icon_tint_ = -1;
    int32_t u_icon_style_ = -1;
    int32_t u_icon_atlas_ = -1;
    int32_t u_icon_dot_ = -1;

    int32_t u_ov_resolution_ = -1;
    int32_t u_ov_rect_ = -1;
    int32_t u_ov_badge_ = -1;
    int32_t u_ov_digits_ = -1;
    int32_t u_ov_progress_ = -1;

    int32_t u_fx_resolution_ = -1;
    int32_t u_fx_rect_ = -1;
    int32_t u_fx_color_ = -1;
    int32_t u_fx_mode_ = -1;

    uint32_t atlas_tex_ = 0;
    int32_t atlas_slot_px_ = 0;
    int32_t atlas_max_slots_ = 0;

    int32_t buffer_width_ = 0;
    int32_t buffer_height_ = 0;
    uint64_t frame_count_ = 0;
    bool swap_interval_zero_ = false;

    std::string gl_vendor_;
    std::string gl_renderer_;
    std::string gl_version_;
    std::string last_error_;
};

}  // namespace hyprlithic::dock
