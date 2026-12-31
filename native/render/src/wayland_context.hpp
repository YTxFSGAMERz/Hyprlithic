#pragma once

#include "egl_context.hpp"
#include "hyprlithic_render.h"
#include "scene_renderer.hpp"
#include "shader_library.hpp"
#include "text_engine.hpp"
#include "texture_store.hpp"

#include <wayland-client.h>
#include <wayland-cursor.h>
#include <wayland-egl.h>
#include <xkbcommon/xkbcommon.h>

#include <cstdint>
#include <memory>
#include <queue>
#include <string>
#include <unordered_map>
#include <vector>

struct xdg_wm_base;
struct xdg_surface;
struct xdg_positioner;
struct xdg_popup;
struct zwlr_layer_shell_v1;
struct zwlr_layer_surface_v1;
struct zwlr_screencopy_manager_v1;
struct zwlr_screencopy_frame_v1;
struct wp_viewporter;
struct wp_viewport;
struct wp_fractional_scale_manager_v1;
struct wp_fractional_scale_v1;
struct ext_background_effect_manager_v1;
struct ext_background_effect_surface_v1;
struct ext_session_lock_manager_v1;
struct ext_session_lock_v1;
struct ext_session_lock_surface_v1;
struct wp_cursor_shape_manager_v1;
struct wp_cursor_shape_device_v1;

namespace hyprlithic::render {

class WaylandContext;
class WaylandSurface;
class WaylandSessionLock;

struct OutputEntry {
    uint32_t registry_name = 0;
    wl_output* proxy = nullptr;
    HyprlithicOutputInfo info{};
};

struct DndOfferEntry {
    uint64_t id = 0;
    wl_data_offer* proxy = nullptr;
    std::vector<std::string> mimes;
    uint32_t surface_id = 0;
};

class WaylandSurface {
public:
    WaylandSurface(WaylandContext& ctx, uint32_t id, HyprlithicSurfaceKind kind);
    ~WaylandSurface();

    WaylandSurface(const WaylandSurface&) = delete;
    WaylandSurface& operator=(const WaylandSurface&) = delete;

    [[nodiscard]] uint32_t id() const noexcept { return id_; }
    [[nodiscard]] HyprlithicSurfaceKind kind() const noexcept { return kind_; }
    [[nodiscard]] float scale() const noexcept { return scale_; }
    [[nodiscard]] uint32_t width() const noexcept { return width_; }
    [[nodiscard]] uint32_t height() const noexcept { return height_; }
    [[nodiscard]] wl_surface* wl_surf() const noexcept { return wl_surface_; }
    [[nodiscard]] zwlr_layer_surface_v1* layer_surf() const noexcept { return layer_surface_; }
    [[nodiscard]] xdg_surface* xdg_surf() const noexcept { return xdg_surface_; }
    [[nodiscard]] xdg_popup* popup_surf() const noexcept { return xdg_popup_; }
    [[nodiscard]] bool frame_pending() const noexcept { return frame_pending_; }
    [[nodiscard]] bool needs_redraw() const noexcept { return dirty_ || pending_redraw_; }

    void mark_dirty() noexcept { dirty_ = true; }
    void request_frame();
    bool resize(uint32_t width, uint32_t height);
    bool set_layer_props(const HyprlithicLayerDesc& desc);
    bool set_cursor_shape(int32_t shape, uint32_t enter_serial);
    bool recapture_backdrop(int32_t output_x, int32_t output_y, uint32_t width, uint32_t height);
    bool submit_scene(const HyprlithicSceneBatch& batch);

    // Wayland listeners
    void on_layer_configure(uint32_t serial, uint32_t w, uint32_t h);
    void on_layer_closed();
    void on_xdg_surface_configure(uint32_t serial);
    void on_xdg_popup_configure(int32_t x, int32_t y, int32_t w, int32_t h);
    void on_xdg_popup_done();
    void on_lock_surface_configure(uint32_t serial, uint32_t w, uint32_t h);
    void on_preferred_scale(uint32_t scale120);
    void on_frame_done(uint32_t time_ms);

    // Screencopy listeners
    void on_sc_buffer(uint32_t fmt, uint32_t w, uint32_t h, uint32_t stride);
    void on_sc_ready();
    void on_sc_failed();

    void destroy() noexcept;

private:
    friend class WaylandContext;
    friend class WaylandSessionLock;

    bool finalize_surface_egl(uint32_t init_w, uint32_t init_h, bool enable_bg_effect);
    void sync_buffer_size();
    void update_input_region(const HyprlithicSceneBatch& batch);
    void update_blur_region(const HyprlithicSceneBatch& batch);

    WaylandContext& ctx_;
    uint32_t id_ = 0;
    HyprlithicSurfaceKind kind_ = HYPRLITHIC_SURFACE_LAYER;

    wl_surface* wl_surface_ = nullptr;
    wl_egl_window* egl_window_ = nullptr;
    EGLSurface egl_surface_ = EGL_NO_SURFACE;
    zwlr_layer_surface_v1* layer_surface_ = nullptr;
    xdg_surface* xdg_surface_ = nullptr;
    xdg_popup* xdg_popup_ = nullptr;
    ext_session_lock_surface_v1* lock_surface_ = nullptr;
    wp_viewport* viewport_ = nullptr;
    wp_fractional_scale_v1* frac_scale_ = nullptr;
    ext_background_effect_surface_v1* bg_effect_surface_ = nullptr;
    wl_callback* frame_cb_ = nullptr;
    wl_output* target_output_ = nullptr;

    uint32_t width_ = 1;
    uint32_t height_ = 1;
    float scale_ = 1.0f;
    bool configured_ = false;
    bool mapped_once_ = false;
    bool frame_pending_ = false;
    bool pending_redraw_ = false;
    bool dirty_ = true;
    uint64_t last_scene_hash_ = 0;
    bool enable_bg_effect_ = true;
    bool enable_screencopy_ = true;
    bool closed_ = false;

    // Screencopy Tier 2 fallback backdrop
    bool sc_done_ = false;
    bool sc_ok_ = false;
    uint32_t sc_fmt_ = 0;
    uint32_t sc_w_ = 0;
    uint32_t sc_h_ = 0;
    uint32_t sc_stride_ = 0;
    std::vector<uint8_t> backdrop_rgba_;
};

class WaylandSessionLock {
public:
    explicit WaylandSessionLock(WaylandContext& ctx);
    ~WaylandSessionLock();

    WaylandSessionLock(const WaylandSessionLock&) = delete;
    WaylandSessionLock& operator=(const WaylandSessionLock&) = delete;

    bool init();
    void destroy(bool unlock_and_destroy) noexcept;
    [[nodiscard]] bool is_locked() const noexcept { return locked_; }
    WaylandSurface* create_surface(const char* output_name);

    void on_locked();
    void on_finished();

private:
    WaylandContext& ctx_;
    ext_session_lock_v1* lock_ = nullptr;
    bool locked_ = false;
    bool finished_ = false;
};

class WaylandContext {
public:
    WaylandContext() = default;
    ~WaylandContext();

    WaylandContext(const WaylandContext&) = delete;
    WaylandContext& operator=(const WaylandContext&) = delete;

    bool init(const char* shader_dir);
    void destroy() noexcept;

    [[nodiscard]] const std::string& last_error() const noexcept { return last_error_; }
    [[nodiscard]] const HyprlithicGpuInfo& gpu_info() const noexcept { return egl_.gpu_info(); }
    [[nodiscard]] bool has_bg_effect() const noexcept { return bg_effect_mgr_ != nullptr; }
    [[nodiscard]] bool has_screencopy() const noexcept { return screencopy_mgr_ != nullptr; }
    [[nodiscard]] bool has_session_lock() const noexcept { return session_lock_mgr_ != nullptr; }
    [[nodiscard]] bool has_cursor_shape() const noexcept { return cursor_shape_mgr_ != nullptr; }
    [[nodiscard]] bool has_fractional_scale() const noexcept { return frac_scale_mgr_ != nullptr; }
    [[nodiscard]] int32_t glass_tier() const noexcept;
    [[nodiscard]] int32_t wl_fd() const noexcept;

    uint32_t get_outputs(HyprlithicOutputInfo* out_arr, uint32_t max_count) const;
    bool poll_event(HyprlithicEvent& out_ev, int32_t timeout_ms);
    bool dispatch_pending();

    WaylandSurface* create_layer_surface(const HyprlithicLayerDesc& desc);
    WaylandSurface* create_popup_surface(const HyprlithicPopupDesc& desc, WaylandSurface* parent_impl);
    void unregister_surface(wl_surface* ws) noexcept;
    uint32_t surface_id_for(wl_surface* ws) const noexcept;
    wl_output* find_output(const char* name) const noexcept;

    // DnD helpers
    bool accept_dnd(uint64_t offer_id, const char* mime_type);
    bool read_dnd(uint64_t offer_id, const char* mime_type, uint8_t* out_buf, size_t cap, size_t* out_len);
    bool finish_dnd(uint64_t offer_id);

    // Cursor shape helper (wp_cursor_shape_v1 w/ wl_cursor_theme fallback)
    bool set_cursor_shape(int32_t shape, uint32_t enter_serial);

    // Texture helpers (context owns shared GL context)
    uint32_t texture_create_rgba(const uint8_t* rgba, uint32_t w, uint32_t h, uint32_t stride, bool mipmaps);
    bool texture_update_rgba(uint32_t handle, const uint8_t* rgba, uint32_t w, uint32_t h, uint32_t stride, bool mipmaps);
    uint32_t texture_load_file(const char* path, uint32_t tw, uint32_t th, uint32_t* ow, uint32_t* oh);
    uint32_t texture_load_svg_data(const uint8_t* bytes, size_t len, uint32_t tw, uint32_t th, uint32_t* ow, uint32_t* oh);
    void texture_destroy(uint32_t handle);

    // Internal accessors for WaylandSurface / WaylandSessionLock
    wl_display* display() const noexcept { return display_; }
    wl_compositor* compositor() const noexcept { return compositor_; }
    wl_shm* shm() const noexcept { return shm_; }
    wl_seat* seat() const noexcept { return seat_; }
    xdg_wm_base* xdg_wm_base_obj() const noexcept { return xdg_wm_base_; }
    zwlr_layer_shell_v1* layer_shell() const noexcept { return layer_shell_; }
    zwlr_screencopy_manager_v1* screencopy_mgr() const noexcept { return screencopy_mgr_; }
    wp_viewporter* viewporter() const noexcept { return viewporter_; }
    wp_fractional_scale_manager_v1* frac_scale_mgr() const noexcept { return frac_scale_mgr_; }
    ext_background_effect_manager_v1* bg_effect_mgr() const noexcept { return bg_effect_mgr_; }
    ext_session_lock_manager_v1* session_lock_mgr() const noexcept { return session_lock_mgr_; }
    EglContext& egl() noexcept { return egl_; }
    ShaderLibrary& shaders() noexcept { return shaders_; }
    TextureStore& textures() noexcept { return textures_; }
    TextTextureCache& text_cache() noexcept { return text_cache_; }
    SceneRenderer& scene_renderer() noexcept { return scene_renderer_; }
    uint32_t next_surface_id() noexcept { return next_surface_id_++; }
    void register_surface(WaylandSurface* surf);
    void push_event(const HyprlithicEvent& ev);
    void set_error(std::string err) { last_error_ = std::move(err); }

    // Wayland global/seat/input/dnd callbacks
    void on_global(wl_registry* reg, uint32_t name, const char* iface, uint32_t ver);
    void on_global_remove(uint32_t name);
    void on_seat_capabilities(uint32_t caps);
    void on_pointer_enter(uint32_t serial, wl_surface* surf, double x, double y);
    void on_pointer_leave(uint32_t serial, wl_surface* surf);
    void on_pointer_motion(uint32_t time_ms, double x, double y);
    void on_pointer_button(uint32_t serial, uint32_t time_ms, uint32_t button, uint32_t state);
    void on_pointer_axis(uint32_t time_ms, uint32_t axis, double value);
    void on_pointer_axis_discrete(uint32_t axis, int32_t discrete);
    void on_pointer_axis_value120(uint32_t axis, int32_t value120);
    void on_pointer_frame();
    void on_touch_down(uint32_t serial, uint32_t time_ms, wl_surface* surf, int32_t tid, double x, double y);
    void on_touch_up(uint32_t serial, uint32_t time_ms, int32_t tid);
    void on_touch_motion(uint32_t time_ms, int32_t tid, double x, double y);
    void on_touch_frame();
    void on_touch_cancel();
    void on_kb_keymap(uint32_t format, int32_t fd, uint32_t size);
    void on_kb_enter(uint32_t serial, wl_surface* surf);
    void on_kb_leave(uint32_t serial, wl_surface* surf);
    void on_kb_key(uint32_t serial, uint32_t time_ms, uint32_t key, uint32_t state);
    void on_kb_modifiers(uint32_t serial, uint32_t dep, uint32_t lat, uint32_t lock, uint32_t group);
    void on_data_offer(wl_data_offer* offer);
    void on_offer_mime(wl_data_offer* offer, const char* mime_type);
    void on_dnd_enter(uint32_t serial, wl_surface* surf, double x, double y, wl_data_offer* offer);
    void on_dnd_leave();
    void on_dnd_motion(uint32_t time_ms, double x, double y);
    void on_dnd_drop();
    void on_output_event(OutputEntry* out, bool changed);

private:
    uint32_t current_modifiers() const noexcept;
    bool ensure_gl_current_for_upload();

    wl_display* display_ = nullptr;
    wl_registry* registry_ = nullptr;
    wl_compositor* compositor_ = nullptr;
    wl_shm* shm_ = nullptr;
    wl_seat* seat_ = nullptr;
    wl_pointer* pointer_ = nullptr;
    wl_touch* touch_ = nullptr;
    wl_keyboard* keyboard_ = nullptr;
    wl_data_device_manager* data_dev_mgr_ = nullptr;
    wl_data_device* data_device_ = nullptr;
    xdg_wm_base* xdg_wm_base_ = nullptr;
    zwlr_layer_shell_v1* layer_shell_ = nullptr;
    zwlr_screencopy_manager_v1* screencopy_mgr_ = nullptr;
    wp_viewporter* viewporter_ = nullptr;
    wp_fractional_scale_manager_v1* frac_scale_mgr_ = nullptr;
    ext_background_effect_manager_v1* bg_effect_mgr_ = nullptr;
    ext_session_lock_manager_v1* session_lock_mgr_ = nullptr;
    wp_cursor_shape_manager_v1* cursor_shape_mgr_ = nullptr;
    wp_cursor_shape_device_v1* cursor_shape_dev_ = nullptr;

    // wl_cursor fallback when wp_cursor_shape_v1 is unavailable
    wl_cursor_theme* cursor_theme_ = nullptr;
    wl_surface* cursor_surface_ = nullptr;

    xkb_context* xkb_ctx_ = nullptr;
    xkb_keymap* xkb_keymap_ = nullptr;
    xkb_state* xkb_state_ = nullptr;
    uint32_t kb_surface_id_ = 0;

    uint32_t pointer_surface_id_ = 0;
    double pointer_x_ = 0.0;
    double pointer_y_ = 0.0;
    double pending_axis_dx_ = 0.0;
    double pending_axis_dy_ = 0.0;
    int32_t pending_disc_x_ = 0;
    int32_t pending_disc_y_ = 0;
    int32_t pending_v120_x_ = 0;
    int32_t pending_v120_y_ = 0;
    bool pending_axis_ = false;
    uint32_t pending_axis_time_ = 0;

    uint32_t touch_surface_id_ = 0;
    std::unordered_map<int32_t, std::pair<double, double>> touch_pts_;

    uint64_t next_offer_id_ = 1;
    std::unordered_map<wl_data_offer*, std::unique_ptr<DndOfferEntry>> offers_;
    wl_data_offer* active_dnd_offer_ = nullptr;
    uint32_t dnd_surface_id_ = 0;

    std::vector<std::unique_ptr<OutputEntry>> outputs_;
    std::unordered_map<wl_surface*, WaylandSurface*> surfaces_;
    uint32_t next_surface_id_ = 1;

    EglContext egl_;
    ShaderLibrary shaders_;
    TextureStore textures_;
    TextTextureCache text_cache_;
    SceneRenderer scene_renderer_;

    std::queue<HyprlithicEvent> events_;
    std::string last_error_;
};

} // namespace hyprlithic::render
