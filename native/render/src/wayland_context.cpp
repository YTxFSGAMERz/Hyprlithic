#include "wayland_context.hpp"

extern "C" {
#define namespace wl_namespace
#include "cursor-shape-v1-client-protocol.h"
#include "ext-background-effect-v1-client-protocol.h"
#include "ext-session-lock-v1-client-protocol.h"
#include "fractional-scale-v1-client-protocol.h"
#include "viewporter-client-protocol.h"
#include "wlr-layer-shell-unstable-v1-client-protocol.h"
#include "wlr-screencopy-unstable-v1-client-protocol.h"
#include "xdg-shell-client-protocol.h"
#undef namespace
}

#include <fcntl.h>
#include <poll.h>
#include <sys/mman.h>
#include <unistd.h>

#include <algorithm>
#include <cmath>
#include <cstring>

namespace hyprlithic::render {

namespace {

int create_shm_file(size_t size) {
    int fd = memfd_create("hyprlithic-sc", MFD_CLOEXEC);
    if (fd < 0) return -1;
    if (ftruncate(fd, static_cast<off_t>(size)) < 0) {
        close(fd);
        return -1;
    }
    return fd;
}

template <size_t N>
void copy_str(char (&dst)[N], const char* src) {
    if (src == nullptr) {
        dst[0] = '\0';
        return;
    }
    const size_t n = std::min(N - 1, std::strlen(src));
    std::memcpy(dst, src, n);
    dst[n] = '\0';
}

uint32_t map_wp_cursor_shape(int32_t shape) {
    switch (shape) {
        case HYPRLITHIC_CURSOR_POINTER:     return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_POINTER;
        case HYPRLITHIC_CURSOR_TEXT:        return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_TEXT;
        case HYPRLITHIC_CURSOR_CROSSHAIR:   return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_CROSSHAIR;
        case HYPRLITHIC_CURSOR_GRAB:        return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_GRAB;
        case HYPRLITHIC_CURSOR_GRABBING:    return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_GRABBING;
        case HYPRLITHIC_CURSOR_MOVE:        return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_MOVE;
        case HYPRLITHIC_CURSOR_NOT_ALLOWED: return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_NOT_ALLOWED;
        case HYPRLITHIC_CURSOR_WAIT:        return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_WAIT;
        case HYPRLITHIC_CURSOR_PROGRESS:    return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_PROGRESS;
        case HYPRLITHIC_CURSOR_EW_RESIZE:   return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_EW_RESIZE;
        case HYPRLITHIC_CURSOR_NS_RESIZE:   return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_NS_RESIZE;
        case HYPRLITHIC_CURSOR_NESW_RESIZE: return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_NESW_RESIZE;
        case HYPRLITHIC_CURSOR_NWSE_RESIZE: return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_NWSE_RESIZE;
        case HYPRLITHIC_CURSOR_ALL_SCROLL:  return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_ALL_SCROLL;
        default:                            return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_DEFAULT;
    }
}

const char* map_wl_cursor_name(int32_t shape) {
    switch (shape) {
        case HYPRLITHIC_CURSOR_POINTER:     return "pointer";
        case HYPRLITHIC_CURSOR_TEXT:        return "text";
        case HYPRLITHIC_CURSOR_CROSSHAIR:   return "crosshair";
        case HYPRLITHIC_CURSOR_GRAB:        return "grab";
        case HYPRLITHIC_CURSOR_GRABBING:    return "grabbing";
        case HYPRLITHIC_CURSOR_MOVE:        return "move";
        case HYPRLITHIC_CURSOR_NOT_ALLOWED: return "not-allowed";
        case HYPRLITHIC_CURSOR_WAIT:        return "wait";
        case HYPRLITHIC_CURSOR_PROGRESS:    return "progress";
        case HYPRLITHIC_CURSOR_EW_RESIZE:   return "ew-resize";
        case HYPRLITHIC_CURSOR_NS_RESIZE:   return "ns-resize";
        case HYPRLITHIC_CURSOR_NESW_RESIZE: return "nesw-resize";
        case HYPRLITHIC_CURSOR_NWSE_RESIZE: return "nwse-resize";
        case HYPRLITHIC_CURSOR_ALL_SCROLL:  return "all-scroll";
        default:                            return "default";
    }
}

// --- Wayland C listener trampolines ---

void cb_global(void* data, wl_registry* reg, uint32_t name, const char* iface, uint32_t ver) {
    static_cast<WaylandContext*>(data)->on_global(reg, name, iface, ver);
}
void cb_global_remove(void* data, wl_registry*, uint32_t name) {
    static_cast<WaylandContext*>(data)->on_global_remove(name);
}
const wl_registry_listener kRegistryListener = {
    .global = cb_global,
    .global_remove = cb_global_remove,
};

void cb_wm_ping(void*, xdg_wm_base* base, uint32_t serial) {
    xdg_wm_base_pong(base, serial);
}
const xdg_wm_base_listener kXdgWmBaseListener = { .ping = cb_wm_ping };

void cb_output_geom(void* data, wl_output*, int32_t x, int32_t y, int32_t, int32_t, int32_t,
                    const char* make, const char* model, int32_t transform) {
    auto* oe = static_cast<OutputEntry*>(data);
    oe->info.x = x;
    oe->info.y = y;
    oe->info.transform = static_cast<uint32_t>(std::max(0, transform));
    copy_str(oe->info.make, make);
    copy_str(oe->info.model, model);
}
void cb_output_mode(void* data, wl_output*, uint32_t flags, int32_t w, int32_t h, int32_t) {
    if ((flags & WL_OUTPUT_MODE_CURRENT) != 0) {
        auto* oe = static_cast<OutputEntry*>(data);
        oe->info.width = w;
        oe->info.height = h;
    }
}
void cb_output_scale(void* data, wl_output*, int32_t factor) {
    auto* oe = static_cast<OutputEntry*>(data);
    oe->info.scale = factor > 0 ? factor : 1;
    if (oe->info.fractional_scale <= 0.0f) {
        oe->info.fractional_scale = static_cast<float>(oe->info.scale);
    }
}
void cb_output_name(void* data, wl_output*, const char* name) {
    auto* oe = static_cast<OutputEntry*>(data);
    copy_str(oe->info.name, name);
}
void cb_output_desc(void*, wl_output*, const char*) {}

struct OutputListenerCtx {
    WaylandContext* ctx;
    OutputEntry* entry;
};

void cb_out_geom_w(void* d, wl_output* o, int32_t x, int32_t y, int32_t pw, int32_t ph,
                   int32_t sp, const char* mk, const char* md, int32_t tr) {
    cb_output_geom(static_cast<OutputListenerCtx*>(d)->entry, o, x, y, pw, ph, sp, mk, md, tr);
}
void cb_out_mode_w(void* d, wl_output* o, uint32_t fl, int32_t w, int32_t h, int32_t rf) {
    cb_output_mode(static_cast<OutputListenerCtx*>(d)->entry, o, fl, w, h, rf);
}
void cb_out_done_w(void* d, wl_output*) {
    auto* c = static_cast<OutputListenerCtx*>(d);
    c->ctx->on_output_event(c->entry, true);
}
void cb_out_scale_w(void* d, wl_output* o, int32_t factor) {
    cb_output_scale(static_cast<OutputListenerCtx*>(d)->entry, o, factor);
}
void cb_out_name_w(void* d, wl_output* o, const char* name) {
    cb_output_name(static_cast<OutputListenerCtx*>(d)->entry, o, name);
}
void cb_out_desc_w(void* d, wl_output* o, const char* desc) {
    cb_output_desc(static_cast<OutputListenerCtx*>(d)->entry, o, desc);
}
const wl_output_listener kOutputListener = {
    .geometry = cb_out_geom_w,
    .mode = cb_out_mode_w,
    .done = cb_out_done_w,
    .scale = cb_out_scale_w,
    .name = cb_out_name_w,
    .description = cb_out_desc_w,
};

void cb_seat_caps(void* data, wl_seat*, uint32_t caps) {
    static_cast<WaylandContext*>(data)->on_seat_capabilities(caps);
}
void cb_seat_name(void*, wl_seat*, const char*) {}
const wl_seat_listener kSeatListener = { .capabilities = cb_seat_caps, .name = cb_seat_name };

void cb_ptr_enter(void* d, wl_pointer*, uint32_t s, wl_surface* surf, wl_fixed_t x, wl_fixed_t y) {
    static_cast<WaylandContext*>(d)->on_pointer_enter(s, surf, wl_fixed_to_double(x), wl_fixed_to_double(y));
}
void cb_ptr_leave(void* d, wl_pointer*, uint32_t s, wl_surface* surf) {
    static_cast<WaylandContext*>(d)->on_pointer_leave(s, surf);
}
void cb_ptr_motion(void* d, wl_pointer*, uint32_t t, wl_fixed_t x, wl_fixed_t y) {
    static_cast<WaylandContext*>(d)->on_pointer_motion(t, wl_fixed_to_double(x), wl_fixed_to_double(y));
}
void cb_ptr_btn(void* d, wl_pointer*, uint32_t s, uint32_t t, uint32_t btn, uint32_t state) {
    static_cast<WaylandContext*>(d)->on_pointer_button(s, t, btn, state);
}
void cb_ptr_axis(void* d, wl_pointer*, uint32_t t, uint32_t axis, wl_fixed_t val) {
    static_cast<WaylandContext*>(d)->on_pointer_axis(t, axis, wl_fixed_to_double(val));
}
void cb_ptr_frame(void* d, wl_pointer*) {
    static_cast<WaylandContext*>(d)->on_pointer_frame();
}
void cb_ptr_axis_src(void*, wl_pointer*, uint32_t) {}
void cb_ptr_axis_stop(void*, wl_pointer*, uint32_t, uint32_t) {}
void cb_ptr_axis_disc(void* d, wl_pointer*, uint32_t axis, int32_t disc) {
    static_cast<WaylandContext*>(d)->on_pointer_axis_discrete(axis, disc);
}
void cb_ptr_axis_v120(void* d, wl_pointer*, uint32_t axis, int32_t v120) {
    static_cast<WaylandContext*>(d)->on_pointer_axis_value120(axis, v120);
}
void cb_ptr_axis_reldir(void*, wl_pointer*, uint32_t, uint32_t) {}
const wl_pointer_listener kPointerListener = {
    .enter = cb_ptr_enter,
    .leave = cb_ptr_leave,
    .motion = cb_ptr_motion,
    .button = cb_ptr_btn,
    .axis = cb_ptr_axis,
    .frame = cb_ptr_frame,
    .axis_source = cb_ptr_axis_src,
    .axis_stop = cb_ptr_axis_stop,
    .axis_discrete = cb_ptr_axis_disc,
    .axis_value120 = cb_ptr_axis_v120,
    .axis_relative_direction = cb_ptr_axis_reldir,
};

void cb_touch_down(void* d, wl_touch*, uint32_t s, uint32_t t, wl_surface* surf, int32_t id,
                   wl_fixed_t x, wl_fixed_t y) {
    static_cast<WaylandContext*>(d)->on_touch_down(s, t, surf, id, wl_fixed_to_double(x), wl_fixed_to_double(y));
}
void cb_touch_up(void* d, wl_touch*, uint32_t s, uint32_t t, int32_t id) {
    static_cast<WaylandContext*>(d)->on_touch_up(s, t, id);
}
void cb_touch_motion(void* d, wl_touch*, uint32_t t, int32_t id, wl_fixed_t x, wl_fixed_t y) {
    static_cast<WaylandContext*>(d)->on_touch_motion(t, id, wl_fixed_to_double(x), wl_fixed_to_double(y));
}
void cb_touch_frame(void* d, wl_touch*) { static_cast<WaylandContext*>(d)->on_touch_frame(); }
void cb_touch_cancel(void* d, wl_touch*) { static_cast<WaylandContext*>(d)->on_touch_cancel(); }
void cb_touch_shape(void*, wl_touch*, int32_t, wl_fixed_t, wl_fixed_t) {}
void cb_touch_orient(void*, wl_touch*, int32_t, wl_fixed_t) {}
const wl_touch_listener kTouchListener = {
    .down = cb_touch_down,
    .up = cb_touch_up,
    .motion = cb_touch_motion,
    .frame = cb_touch_frame,
    .cancel = cb_touch_cancel,
    .shape = cb_touch_shape,
    .orientation = cb_touch_orient,
};

void cb_kb_keymap(void* d, wl_keyboard*, uint32_t fmt, int32_t fd, uint32_t size) {
    static_cast<WaylandContext*>(d)->on_kb_keymap(fmt, fd, size);
}
void cb_kb_enter(void* d, wl_keyboard*, uint32_t s, wl_surface* surf, wl_array*) {
    static_cast<WaylandContext*>(d)->on_kb_enter(s, surf);
}
void cb_kb_leave(void* d, wl_keyboard*, uint32_t s, wl_surface* surf) {
    static_cast<WaylandContext*>(d)->on_kb_leave(s, surf);
}
void cb_kb_key(void* d, wl_keyboard*, uint32_t s, uint32_t t, uint32_t key, uint32_t state) {
    static_cast<WaylandContext*>(d)->on_kb_key(s, t, key, state);
}
void cb_kb_mods(void* d, wl_keyboard*, uint32_t s, uint32_t dep, uint32_t lat, uint32_t lock, uint32_t grp) {
    static_cast<WaylandContext*>(d)->on_kb_modifiers(s, dep, lat, lock, grp);
}
void cb_kb_repeat(void*, wl_keyboard*, int32_t, int32_t) {}
const wl_keyboard_listener kKeyboardListener = {
    .keymap = cb_kb_keymap,
    .enter = cb_kb_enter,
    .leave = cb_kb_leave,
    .key = cb_kb_key,
    .modifiers = cb_kb_mods,
    .repeat_info = cb_kb_repeat,
};

void cb_offer_mime(void* d, wl_data_offer* offer, const char* mime) {
    static_cast<WaylandContext*>(d)->on_offer_mime(offer, mime);
}
void cb_offer_src_actions(void*, wl_data_offer*, uint32_t) {}
void cb_offer_action(void*, wl_data_offer*, uint32_t) {}
const wl_data_offer_listener kOfferListener = {
    .offer = cb_offer_mime,
    .source_actions = cb_offer_src_actions,
    .action = cb_offer_action,
};

void cb_data_offer(void* d, wl_data_device*, wl_data_offer* offer) {
    static_cast<WaylandContext*>(d)->on_data_offer(offer);
}
void cb_dnd_enter(void* d, wl_data_device*, uint32_t serial, wl_surface* surf,
                  wl_fixed_t x, wl_fixed_t y, wl_data_offer* offer) {
    static_cast<WaylandContext*>(d)->on_dnd_enter(
        serial, surf, wl_fixed_to_double(x), wl_fixed_to_double(y), offer);
}
void cb_dnd_leave(void* d, wl_data_device*) {
    static_cast<WaylandContext*>(d)->on_dnd_leave();
}
void cb_dnd_motion(void* d, wl_data_device*, uint32_t t, wl_fixed_t x, wl_fixed_t y) {
    static_cast<WaylandContext*>(d)->on_dnd_motion(t, wl_fixed_to_double(x), wl_fixed_to_double(y));
}
void cb_dnd_drop(void* d, wl_data_device*) {
    static_cast<WaylandContext*>(d)->on_dnd_drop();
}
void cb_dnd_sel(void*, wl_data_device*, wl_data_offer*) {}
const wl_data_device_listener kDataDeviceListener = {
    .data_offer = cb_data_offer,
    .enter = cb_dnd_enter,
    .leave = cb_dnd_leave,
    .motion = cb_dnd_motion,
    .drop = cb_dnd_drop,
    .selection = cb_dnd_sel,
};

void cb_layer_cfg(void* d, zwlr_layer_surface_v1*, uint32_t s, uint32_t w, uint32_t h) {
    static_cast<WaylandSurface*>(d)->on_layer_configure(s, w, h);
}
void cb_layer_closed(void* d, zwlr_layer_surface_v1*) {
    static_cast<WaylandSurface*>(d)->on_layer_closed();
}
const zwlr_layer_surface_v1_listener kLayerSurfListener = {
    .configure = cb_layer_cfg,
    .closed = cb_layer_closed,
};

void cb_xdg_surf_cfg(void* d, xdg_surface*, uint32_t s) {
    static_cast<WaylandSurface*>(d)->on_xdg_surface_configure(s);
}
const xdg_surface_listener kXdgSurfListener = { .configure = cb_xdg_surf_cfg };

void cb_popup_cfg(void* d, xdg_popup*, int32_t x, int32_t y, int32_t w, int32_t h) {
    static_cast<WaylandSurface*>(d)->on_xdg_popup_configure(x, y, w, h);
}
void cb_popup_done(void* d, xdg_popup*) {
    static_cast<WaylandSurface*>(d)->on_xdg_popup_done();
}
void cb_popup_repositioned(void*, xdg_popup*, uint32_t) {}
const xdg_popup_listener kXdgPopupListener = {
    .configure = cb_popup_cfg,
    .popup_done = cb_popup_done,
    .repositioned = cb_popup_repositioned,
};

void cb_lock_surf_cfg(void* d, ext_session_lock_surface_v1*, uint32_t s, uint32_t w, uint32_t h) {
    static_cast<WaylandSurface*>(d)->on_lock_surface_configure(s, w, h);
}
const ext_session_lock_surface_v1_listener kLockSurfListener = {
    .configure = cb_lock_surf_cfg,
};

void cb_lock_locked(void* d, ext_session_lock_v1*) {
    static_cast<WaylandSessionLock*>(d)->on_locked();
}
void cb_lock_finished(void* d, ext_session_lock_v1*) {
    static_cast<WaylandSessionLock*>(d)->on_finished();
}
const ext_session_lock_v1_listener kLockListener = {
    .locked = cb_lock_locked,
    .finished = cb_lock_finished,
};

void cb_frac_scale(void* d, wp_fractional_scale_v1*, uint32_t scale120) {
    static_cast<WaylandSurface*>(d)->on_preferred_scale(scale120);
}
const wp_fractional_scale_v1_listener kFracScaleListener = {
    .preferred_scale = cb_frac_scale,
};

void cb_frame_done(void* d, wl_callback*, uint32_t time_ms) {
    static_cast<WaylandSurface*>(d)->on_frame_done(time_ms);
}
const wl_callback_listener kFrameListener = { .done = cb_frame_done };

void cb_sc_buf(void* d, zwlr_screencopy_frame_v1*, uint32_t fmt, uint32_t w, uint32_t h, uint32_t stride) {
    static_cast<WaylandSurface*>(d)->on_sc_buffer(fmt, w, h, stride);
}
void cb_sc_flags(void*, zwlr_screencopy_frame_v1*, uint32_t) {}
void cb_sc_ready(void* d, zwlr_screencopy_frame_v1*, uint32_t, uint32_t, uint32_t) {
    static_cast<WaylandSurface*>(d)->on_sc_ready();
}
void cb_sc_failed(void* d, zwlr_screencopy_frame_v1*) {
    static_cast<WaylandSurface*>(d)->on_sc_failed();
}
void cb_sc_damage(void*, zwlr_screencopy_frame_v1*, uint32_t, uint32_t, uint32_t, uint32_t) {}
void cb_sc_dmabuf(void*, zwlr_screencopy_frame_v1*, uint32_t, uint32_t, uint32_t) {}
void cb_sc_buf_done(void*, zwlr_screencopy_frame_v1*) {}
const zwlr_screencopy_frame_v1_listener kScFrameListener = {
    .buffer = cb_sc_buf,
    .flags = cb_sc_flags,
    .ready = cb_sc_ready,
    .failed = cb_sc_failed,
    .damage = cb_sc_damage,
    .linux_dmabuf = cb_sc_dmabuf,
    .buffer_done = cb_sc_buf_done,
};

// Track heap-allocated OutputListenerCtx so destruction cleans up cleanly.
std::unordered_map<wl_output*, std::unique_ptr<OutputListenerCtx>>& output_ctxs() {
    static std::unordered_map<wl_output*, std::unique_ptr<OutputListenerCtx>> map;
    return map;
}

} // namespace

// ============================================================================
// WaylandSurface
// ============================================================================

WaylandSurface::WaylandSurface(WaylandContext& ctx, uint32_t id, HyprlithicSurfaceKind kind)
    : ctx_(ctx), id_(id), kind_(kind) {}

WaylandSurface::~WaylandSurface() {
    destroy();
}

void WaylandSurface::destroy() noexcept {
    if (frame_cb_ != nullptr) {
        wl_callback_destroy(frame_cb_);
        frame_cb_ = nullptr;
    }
    frame_pending_ = false;
    if (wl_surface_ != nullptr) {
        ctx_.unregister_surface(wl_surface_);
    }
    if (bg_effect_surface_ != nullptr) {
        ext_background_effect_surface_v1_destroy(bg_effect_surface_);
        bg_effect_surface_ = nullptr;
    }
    if (frac_scale_ != nullptr) {
        wp_fractional_scale_v1_destroy(frac_scale_);
        frac_scale_ = nullptr;
    }
    if (viewport_ != nullptr) {
        wp_viewport_destroy(viewport_);
        viewport_ = nullptr;
    }
    if (egl_surface_ != EGL_NO_SURFACE) {
        ctx_.egl().destroy_surface(egl_surface_);
        egl_surface_ = EGL_NO_SURFACE;
    }
    if (egl_window_ != nullptr) {
        wl_egl_window_destroy(egl_window_);
        egl_window_ = nullptr;
    }
    if (lock_surface_ != nullptr) {
        ext_session_lock_surface_v1_destroy(lock_surface_);
        lock_surface_ = nullptr;
    }
    if (xdg_popup_ != nullptr) {
        xdg_popup_destroy(xdg_popup_);
        xdg_popup_ = nullptr;
    }
    if (xdg_surface_ != nullptr) {
        xdg_surface_destroy(xdg_surface_);
        xdg_surface_ = nullptr;
    }
    if (layer_surface_ != nullptr) {
        zwlr_layer_surface_v1_destroy(layer_surface_);
        layer_surface_ = nullptr;
    }
    if (wl_surface_ != nullptr) {
        wl_surface_destroy(wl_surface_);
        wl_surface_ = nullptr;
    }
}

bool WaylandSurface::finalize_surface_egl(uint32_t init_w, uint32_t init_h, bool enable_bg_effect) {
    width_ = std::max<uint32_t>(1u, init_w);
    height_ = std::max<uint32_t>(1u, init_h);
    enable_bg_effect_ = enable_bg_effect;

    if (ctx_.viewporter() != nullptr) {
        viewport_ = wp_viewporter_get_viewport(ctx_.viewporter(), wl_surface_);
    }
    if (ctx_.frac_scale_mgr() != nullptr) {
        frac_scale_ = wp_fractional_scale_manager_v1_get_fractional_scale(ctx_.frac_scale_mgr(), wl_surface_);
        wp_fractional_scale_v1_add_listener(frac_scale_, &kFracScaleListener, this);
    }
    if (enable_bg_effect_ && ctx_.bg_effect_mgr() != nullptr) {
        bg_effect_surface_ = ext_background_effect_manager_v1_get_background_effect(
            ctx_.bg_effect_mgr(), wl_surface_);
    }

    const int pw = std::max(1, static_cast<int>(std::lround(static_cast<float>(width_) * scale_)));
    const int ph = std::max(1, static_cast<int>(std::lround(static_cast<float>(height_) * scale_)));
    egl_window_ = wl_egl_window_create(wl_surface_, pw, ph);
    if (egl_window_ == nullptr) {
        ctx_.set_error("wl_egl_window_create failed");
        return false;
    }
    std::string err;
    egl_surface_ = ctx_.egl().create_window_surface(egl_window_, err);
    if (egl_surface_ == EGL_NO_SURFACE) {
        ctx_.set_error(err);
        return false;
    }
    if (viewport_ != nullptr) {
        wp_viewport_set_destination(viewport_, static_cast<int32_t>(width_), static_cast<int32_t>(height_));
    }
    ctx_.register_surface(this);
    return true;
}

void WaylandSurface::sync_buffer_size() {
    const int pw = std::max(1, static_cast<int>(std::lround(static_cast<float>(width_) * scale_)));
    const int ph = std::max(1, static_cast<int>(std::lround(static_cast<float>(height_) * scale_)));
    if (egl_window_ != nullptr) {
        wl_egl_window_resize(egl_window_, pw, ph, 0, 0);
    }
    if (viewport_ != nullptr) {
        wp_viewport_set_destination(viewport_, static_cast<int32_t>(width_), static_cast<int32_t>(height_));
    } else if (wl_surface_ != nullptr) {
        wl_surface_set_buffer_scale(wl_surface_, std::max(1, static_cast<int32_t>(std::lround(scale_))));
    }
}

void WaylandSurface::on_layer_configure(uint32_t serial, uint32_t w, uint32_t h) {
    zwlr_layer_surface_v1_ack_configure(layer_surface_, serial);
    if (w > 0) width_ = w;
    if (h > 0) height_ = h;
    configured_ = true;
    dirty_ = true;
    sync_buffer_size();
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_SURFACE_CONFIGURE;
    ev.surface_id = id_;
    ev.serial = serial;
    ev.width = width_;
    ev.height = height_;
    ev.scale = scale_;
    ctx_.push_event(ev);
}

void WaylandSurface::on_layer_closed() {
    closed_ = true;
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_SURFACE_CLOSE;
    ev.surface_id = id_;
    ctx_.push_event(ev);
}

void WaylandSurface::on_xdg_surface_configure(uint32_t serial) {
    xdg_surface_ack_configure(xdg_surface_, serial);
    configured_ = true;
    dirty_ = true;
    sync_buffer_size();
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_SURFACE_CONFIGURE;
    ev.surface_id = id_;
    ev.serial = serial;
    ev.width = width_;
    ev.height = height_;
    ev.scale = scale_;
    ctx_.push_event(ev);
}

void WaylandSurface::on_xdg_popup_configure(int32_t, int32_t, int32_t w, int32_t h) {
    if (w > 0) width_ = static_cast<uint32_t>(w);
    if (h > 0) height_ = static_cast<uint32_t>(h);
    dirty_ = true;
}

void WaylandSurface::on_xdg_popup_done() {
    closed_ = true;
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_POPUP_DONE;
    ev.surface_id = id_;
    ctx_.push_event(ev);
}

void WaylandSurface::on_lock_surface_configure(uint32_t serial, uint32_t w, uint32_t h) {
    ext_session_lock_surface_v1_ack_configure(lock_surface_, serial);
    if (w > 0) width_ = w;
    if (h > 0) height_ = h;
    configured_ = true;
    dirty_ = true;
    sync_buffer_size();
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_SURFACE_CONFIGURE;
    ev.surface_id = id_;
    ev.serial = serial;
    ev.width = width_;
    ev.height = height_;
    ev.scale = scale_;
    ctx_.push_event(ev);
}

void WaylandSurface::on_preferred_scale(uint32_t scale120) {
    const float next = std::max(0.5f, static_cast<float>(scale120) / 120.0f);
    if (std::abs(next - scale_) > 0.001f) {
        scale_ = next;
        dirty_ = true;
        sync_buffer_size();
        HyprlithicEvent ev{};
        ev.type = HYPRLITHIC_EV_SURFACE_CONFIGURE;
        ev.surface_id = id_;
        ev.width = width_;
        ev.height = height_;
        ev.scale = scale_;
        ctx_.push_event(ev);
    }
}

void WaylandSurface::on_frame_done(uint32_t time_ms) {
    if (frame_cb_ != nullptr) {
        wl_callback_destroy(frame_cb_);
        frame_cb_ = nullptr;
    }
    frame_pending_ = false;
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_FRAME_READY;
    ev.surface_id = id_;
    ev.time_ms = time_ms;
    ctx_.push_event(ev);
}

void WaylandSurface::request_frame() {
    if (frame_pending_ || wl_surface_ == nullptr || closed_) {
        return;
    }
    frame_cb_ = wl_surface_frame(wl_surface_);
    wl_callback_add_listener(frame_cb_, &kFrameListener, this);
    frame_pending_ = true;
}

bool WaylandSurface::resize(uint32_t width, uint32_t height) {
    width_ = std::max<uint32_t>(1u, width);
    height_ = std::max<uint32_t>(1u, height);
    if (layer_surface_ != nullptr) {
        zwlr_layer_surface_v1_set_size(layer_surface_, width_, height_);
    }
    sync_buffer_size();
    dirty_ = true;
    if (wl_surface_ != nullptr) {
        wl_surface_commit(wl_surface_);
        wl_display_flush(ctx_.display());
    }
    return true;
}

bool WaylandSurface::set_layer_props(const HyprlithicLayerDesc& desc) {
    if (layer_surface_ == nullptr) {
        return false;
    }
    if (desc.width > 0 || desc.height > 0) {
        width_ = std::max<uint32_t>(1u, desc.width);
        height_ = std::max<uint32_t>(1u, desc.height);
        zwlr_layer_surface_v1_set_size(layer_surface_, desc.width, desc.height);
    }
    zwlr_layer_surface_v1_set_anchor(layer_surface_, desc.anchor);
    zwlr_layer_surface_v1_set_exclusive_zone(layer_surface_, desc.exclusive_zone);
    zwlr_layer_surface_v1_set_margin(layer_surface_, desc.margin_top, desc.margin_right,
                                     desc.margin_bottom, desc.margin_left);
    zwlr_layer_surface_v1_set_keyboard_interactivity(layer_surface_, desc.keyboard_interactivity);
    zwlr_layer_surface_v1_set_layer(layer_surface_, desc.layer);
    sync_buffer_size();
    dirty_ = true;
    wl_surface_commit(wl_surface_);
    wl_display_flush(ctx_.display());
    return true;
}

bool WaylandSurface::set_cursor_shape(int32_t shape, uint32_t enter_serial) {
    return ctx_.set_cursor_shape(shape, enter_serial);
}

void WaylandSurface::on_sc_buffer(uint32_t fmt, uint32_t w, uint32_t h, uint32_t stride) {
    sc_fmt_ = fmt;
    sc_w_ = w;
    sc_h_ = h;
    sc_stride_ = stride;
}
void WaylandSurface::on_sc_ready() { sc_done_ = true; sc_ok_ = true; }
void WaylandSurface::on_sc_failed() { sc_done_ = true; sc_ok_ = false; }

bool WaylandSurface::recapture_backdrop(int32_t output_x, int32_t output_y, uint32_t width, uint32_t height) {
    if (!enable_screencopy_ || ctx_.screencopy_mgr() == nullptr || ctx_.shm() == nullptr) {
        return false;
    }
    wl_output* out = target_output_ != nullptr ? target_output_ : ctx_.find_output(nullptr);
    if (out == nullptr) {
        return false;
    }
    const uint32_t cw = width > 0 ? width : width_;
    const uint32_t ch = height > 0 ? height : height_;
    sc_done_ = false;
    sc_ok_ = false;
    sc_w_ = sc_h_ = sc_stride_ = 0;

    zwlr_screencopy_frame_v1* frame = zwlr_screencopy_manager_v1_capture_output_region(
        ctx_.screencopy_mgr(), 0, out, output_x, output_y,
        static_cast<int32_t>(cw), static_cast<int32_t>(ch));
    zwlr_screencopy_frame_v1_add_listener(frame, &kScFrameListener, this);
    wl_display_roundtrip(ctx_.display());

    if (sc_w_ == 0 || sc_h_ == 0 || sc_stride_ == 0) {
        zwlr_screencopy_frame_v1_destroy(frame);
        return false;
    }
    const size_t size = static_cast<size_t>(sc_stride_) * static_cast<size_t>(sc_h_);
    int fd = create_shm_file(size);
    if (fd < 0) {
        zwlr_screencopy_frame_v1_destroy(frame);
        return false;
    }
    void* map = mmap(nullptr, size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (map == MAP_FAILED) {
        close(fd);
        zwlr_screencopy_frame_v1_destroy(frame);
        return false;
    }

    wl_shm_pool* pool = wl_shm_create_pool(ctx_.shm(), fd, static_cast<int32_t>(size));
    wl_buffer* buf = wl_shm_pool_create_buffer(pool, 0, static_cast<int32_t>(sc_w_),
                                               static_cast<int32_t>(sc_h_),
                                               static_cast<int32_t>(sc_stride_), sc_fmt_);
    zwlr_screencopy_frame_v1_copy(frame, buf);
    while (!sc_done_ && wl_display_dispatch(ctx_.display()) >= 0) {}

    const bool ok = sc_ok_;
    if (ok) {
        const auto* src = static_cast<const uint8_t*>(map);
        backdrop_rgba_.resize(static_cast<size_t>(sc_w_) * static_cast<size_t>(sc_h_) * 4u);
        for (uint32_t y = 0; y < sc_h_; ++y) {
            const uint8_t* sr = src + static_cast<size_t>(y) * static_cast<size_t>(sc_stride_);
            uint8_t* dr = backdrop_rgba_.data() + static_cast<size_t>(y) * static_cast<size_t>(sc_w_) * 4u;
            for (uint32_t x = 0; x < sc_w_; ++x) {
                const size_t i = static_cast<size_t>(x) * 4u;
                dr[i + 0] = sr[i + 2];
                dr[i + 1] = sr[i + 1];
                dr[i + 2] = sr[i + 0];
                dr[i + 3] = 255u;
            }
        }
        dirty_ = true;
    }
    wl_buffer_destroy(buf);
    wl_shm_pool_destroy(pool);
    zwlr_screencopy_frame_v1_destroy(frame);
    munmap(map, size);
    close(fd);
    return ok;
}

void WaylandSurface::update_input_region(const HyprlithicSceneBatch& batch) {
    if (wl_surface_ == nullptr || ctx_.compositor() == nullptr) return;
    if ((batch.flags & HYPRLITHIC_SCENE_FLAG_EMPTY_INPUT_MASK) != 0) {
        wl_region* empty = wl_compositor_create_region(ctx_.compositor());
        wl_surface_set_input_region(wl_surface_, empty);
        wl_region_destroy(empty);
        return;
    }
    if (batch.input_region_count < 0) {
        wl_surface_set_input_region(wl_surface_, nullptr);
        return;
    }
    wl_region* reg = wl_compositor_create_region(ctx_.compositor());
    for (int32_t i = 0; i < batch.input_region_count && batch.input_regions != nullptr; ++i) {
        const auto& r = batch.input_regions[i];
        if (r.w > 0 && r.h > 0) {
            wl_region_add(reg, r.x, r.y, r.w, r.h);
        }
    }
    wl_surface_set_input_region(wl_surface_, reg);
    wl_region_destroy(reg);
}

void WaylandSurface::update_blur_region(const HyprlithicSceneBatch& batch) {
    if (bg_effect_surface_ == nullptr || ctx_.compositor() == nullptr) return;
    if (batch.glass_region_count == 0 || batch.glass_regions == nullptr) {
        ext_background_effect_surface_v1_set_blur_region(bg_effect_surface_, nullptr);
        return;
    }
    wl_region* reg = wl_compositor_create_region(ctx_.compositor());
    for (uint32_t i = 0; i < batch.glass_region_count; ++i) {
        const auto& gr = batch.glass_regions[i];
        if (gr.mask_rect_count > 0 && batch.glass_mask_rects != nullptr &&
            gr.mask_rect_offset <= batch.glass_mask_rect_count) {
            const uint32_t end = std::min(batch.glass_mask_rect_count,
                                          gr.mask_rect_offset + gr.mask_rect_count);
            for (uint32_t m = gr.mask_rect_offset; m < end; ++m) {
                const auto& mr = batch.glass_mask_rects[m];
                if (mr.w > 0 && mr.h > 0) wl_region_add(reg, mr.x, mr.y, mr.w, mr.h);
            }
        } else if (gr.bounds.w > 0.0f && gr.bounds.h > 0.0f) {
            wl_region_add(reg,
                          static_cast<int32_t>(std::floor(gr.bounds.x)),
                          static_cast<int32_t>(std::floor(gr.bounds.y)),
                          static_cast<int32_t>(std::ceil(gr.bounds.w)),
                          static_cast<int32_t>(std::ceil(gr.bounds.h)));
        }
    }
    ext_background_effect_surface_v1_set_blur_region(bg_effect_surface_, reg);
    wl_region_destroy(reg);
}

bool WaylandSurface::submit_scene(const HyprlithicSceneBatch& batch) {
    if (closed_ || egl_surface_ == EGL_NO_SURFACE) {
        return false;
    }
    const uint64_t hash = SceneRenderer::compute_batch_hash(batch);
    const bool force = (batch.flags & HYPRLITHIC_SCENE_FLAG_FORCE_DAMAGE) != 0;
    const bool animating = (batch.flags & HYPRLITHIC_SCENE_FLAG_ANIMATING) != 0;

    // Zero-idle redraw gating: skip identical static scenes and do not request frame callbacks at rest.
    if (mapped_once_ && !dirty_ && !force && !animating && hash == last_scene_hash_) {
        return true;
    }
    if (frame_pending_ && !force) {
        pending_redraw_ = true;
        return true;
    }

    const float eff_scale = batch.scale > 0.01f ? batch.scale : scale_;
    if (batch.width > 0 && batch.height > 0 && (batch.width != width_ || batch.height != height_)) {
        width_ = batch.width;
        height_ = batch.height;
        sync_buffer_size();
    } else if (std::abs(eff_scale - scale_) > 0.001f) {
        scale_ = eff_scale;
        sync_buffer_size();
    }

    const uint32_t phys_w = std::max<uint32_t>(1u, static_cast<uint32_t>(std::lround(static_cast<float>(width_) * eff_scale)));
    const uint32_t phys_h = std::max<uint32_t>(1u, static_cast<uint32_t>(std::lround(static_cast<float>(height_) * eff_scale)));

    std::string err;
    if (!ctx_.egl().make_current(egl_surface_, err)) {
        ctx_.set_error(err);
        return false;
    }

    update_input_region(batch);
    update_blur_region(batch);

    BackdropSource bd{};
    if (!backdrop_rgba_.empty() && sc_w_ > 0 && sc_h_ > 0) {
        bd = { true, sc_w_, sc_h_, backdrop_rgba_.data() };
    }

    if (!ctx_.scene_renderer().render_batch(batch, ctx_.shaders(), ctx_.textures(),
                                            ctx_.text_cache(), bd, bg_effect_surface_ != nullptr,
                                            phys_w, phys_h, eff_scale, err)) {
        ctx_.set_error(err);
        return false;
    }

    if (batch.damage_rect_count > 0 && batch.damage_rects != nullptr) {
        for (uint32_t i = 0; i < batch.damage_rect_count; ++i) {
            const auto& d = batch.damage_rects[i];
            if (d.w > 0 && d.h > 0) {
                wl_surface_damage_buffer(wl_surface_,
                                         static_cast<int32_t>(std::floor(static_cast<float>(d.x) * eff_scale)),
                                         static_cast<int32_t>(std::floor(static_cast<float>(d.y) * eff_scale)),
                                         static_cast<int32_t>(std::ceil(static_cast<float>(d.w) * eff_scale)),
                                         static_cast<int32_t>(std::ceil(static_cast<float>(d.h) * eff_scale)));
            }
        }
    }

    // Request next frame callback ONLY when animating (zero idle CPU wakeups at rest).
    if (animating) {
        request_frame();
    }

    const bool ok = ctx_.egl().swap_buffers(egl_surface_);
    if (!ok) {
        ctx_.set_error("eglSwapBuffers failed");
        return false;
    }
    mapped_once_ = true;
    dirty_ = false;
    pending_redraw_ = false;
    last_scene_hash_ = hash;
    return true;
}

// ============================================================================
// WaylandSessionLock
// ============================================================================

WaylandSessionLock::WaylandSessionLock(WaylandContext& ctx) : ctx_(ctx) {}

WaylandSessionLock::~WaylandSessionLock() {
    destroy(true);
}

bool WaylandSessionLock::init() {
    if (ctx_.session_lock_mgr() == nullptr) {
        ctx_.set_error("compositor missing ext-session-lock-v1");
        return false;
    }
    lock_ = ext_session_lock_manager_v1_lock(ctx_.session_lock_mgr());
    if (lock_ == nullptr) {
        ctx_.set_error("ext_session_lock_manager_v1_lock failed");
        return false;
    }
    ext_session_lock_v1_add_listener(lock_, &kLockListener, this);
    wl_display_flush(ctx_.display());
    return true;
}

void WaylandSessionLock::destroy(bool unlock_and_destroy) noexcept {
    if (lock_ != nullptr) {
        if (unlock_and_destroy && locked_) {
            ext_session_lock_v1_unlock_and_destroy(lock_);
        } else {
            ext_session_lock_v1_destroy(lock_);
        }
        lock_ = nullptr;
        locked_ = false;
        if (ctx_.display() != nullptr) {
            wl_display_flush(ctx_.display());
        }
    }
}

void WaylandSessionLock::on_locked() {
    locked_ = true;
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_LOCK_LOCKED;
    ctx_.push_event(ev);
}

void WaylandSessionLock::on_finished() {
    locked_ = false;
    finished_ = true;
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_LOCK_FINISHED;
    ctx_.push_event(ev);
}

WaylandSurface* WaylandSessionLock::create_surface(const char* output_name) {
    if (lock_ == nullptr || finished_) {
        ctx_.set_error("session lock not active");
        return nullptr;
    }
    wl_output* out = ctx_.find_output(output_name);
    if (out == nullptr) {
        ctx_.set_error("no wl_output available for session lock surface");
        return nullptr;
    }
    auto surf = std::make_unique<WaylandSurface>(ctx_, ctx_.next_surface_id(), HYPRLITHIC_SURFACE_SESSION_LOCK);
    surf->wl_surface_ = wl_compositor_create_surface(ctx_.compositor());
    surf->target_output_ = out;
    surf->lock_surface_ = ext_session_lock_v1_get_lock_surface(lock_, surf->wl_surface_, out);
    if (surf->lock_surface_ == nullptr) {
        ctx_.set_error("ext_session_lock_v1_get_lock_surface failed");
        return nullptr;
    }
    ext_session_lock_surface_v1_add_listener(surf->lock_surface_, &kLockSurfListener, surf.get());
    wl_surface_commit(surf->wl_surface_);
    wl_display_roundtrip(ctx_.display());
    if (!surf->finalize_surface_egl(surf->width_, surf->height_, false)) {
        return nullptr;
    }
    return surf.release();
}

// ============================================================================
// WaylandContext
// ============================================================================

WaylandContext::~WaylandContext() {
    destroy();
}

void WaylandContext::destroy() noexcept {
    if (egl_.valid()) {
        std::string err;
        egl_.make_current(EGL_NO_SURFACE, err);
        scene_renderer_.destroy();
        text_cache_.clear();
        textures_.clear();
        shaders_.destroy();
    }
    egl_.destroy();

    if (cursor_surface_ != nullptr) { wl_surface_destroy(cursor_surface_); cursor_surface_ = nullptr; }
    if (cursor_theme_ != nullptr) { wl_cursor_theme_destroy(cursor_theme_); cursor_theme_ = nullptr; }
    if (cursor_shape_dev_ != nullptr) { wp_cursor_shape_device_v1_destroy(cursor_shape_dev_); cursor_shape_dev_ = nullptr; }
    if (cursor_shape_mgr_ != nullptr) { wp_cursor_shape_manager_v1_destroy(cursor_shape_mgr_); cursor_shape_mgr_ = nullptr; }

    for (auto& kv : offers_) {
        if (kv.second->proxy != nullptr) wl_data_offer_destroy(kv.second->proxy);
    }
    offers_.clear();
    active_dnd_offer_ = nullptr;

    if (data_device_ != nullptr) { wl_data_device_destroy(data_device_); data_device_ = nullptr; }
    if (data_dev_mgr_ != nullptr) { wl_data_device_manager_destroy(data_dev_mgr_); data_dev_mgr_ = nullptr; }
    if (keyboard_ != nullptr) { wl_keyboard_destroy(keyboard_); keyboard_ = nullptr; }
    if (touch_ != nullptr) { wl_touch_destroy(touch_); touch_ = nullptr; }
    if (pointer_ != nullptr) { wl_pointer_destroy(pointer_); pointer_ = nullptr; }
    if (seat_ != nullptr) { wl_seat_destroy(seat_); seat_ = nullptr; }

    if (xkb_state_ != nullptr) { xkb_state_unref(xkb_state_); xkb_state_ = nullptr; }
    if (xkb_keymap_ != nullptr) { xkb_keymap_unref(xkb_keymap_); xkb_keymap_ = nullptr; }
    if (xkb_ctx_ != nullptr) { xkb_context_unref(xkb_ctx_); xkb_ctx_ = nullptr; }

    for (auto& oe : outputs_) {
        output_ctxs().erase(oe->proxy);
        if (oe->proxy != nullptr) wl_output_destroy(oe->proxy);
    }
    outputs_.clear();

    if (session_lock_mgr_ != nullptr) { ext_session_lock_manager_v1_destroy(session_lock_mgr_); session_lock_mgr_ = nullptr; }
    if (bg_effect_mgr_ != nullptr) { ext_background_effect_manager_v1_destroy(bg_effect_mgr_); bg_effect_mgr_ = nullptr; }
    if (frac_scale_mgr_ != nullptr) { wp_fractional_scale_manager_v1_destroy(frac_scale_mgr_); frac_scale_mgr_ = nullptr; }
    if (viewporter_ != nullptr) { wp_viewporter_destroy(viewporter_); viewporter_ = nullptr; }
    if (screencopy_mgr_ != nullptr) { zwlr_screencopy_manager_v1_destroy(screencopy_mgr_); screencopy_mgr_ = nullptr; }
    if (layer_shell_ != nullptr) { zwlr_layer_shell_v1_destroy(layer_shell_); layer_shell_ = nullptr; }
    if (xdg_wm_base_ != nullptr) { xdg_wm_base_destroy(xdg_wm_base_); xdg_wm_base_ = nullptr; }
    if (shm_ != nullptr) { wl_shm_destroy(shm_); shm_ = nullptr; }
    if (compositor_ != nullptr) { wl_compositor_destroy(compositor_); compositor_ = nullptr; }
    if (registry_ != nullptr) { wl_registry_destroy(registry_); registry_ = nullptr; }
    if (display_ != nullptr) { wl_display_disconnect(display_); display_ = nullptr; }
}

bool WaylandContext::init(const char* shader_dir) {
    destroy();
    xkb_ctx_ = xkb_context_new(XKB_CONTEXT_NO_FLAGS);
    if (xkb_ctx_ == nullptr) {
        last_error_ = "xkb_context_new failed";
        return false;
    }

    display_ = wl_display_connect(nullptr);
    if (display_ == nullptr) {
        last_error_ = "wl_display_connect failed";
        destroy();
        return false;
    }

    registry_ = wl_display_get_registry(display_);
    wl_registry_add_listener(registry_, &kRegistryListener, this);
    wl_display_roundtrip(display_);
    wl_display_roundtrip(display_);

    if (compositor_ == nullptr) {
        last_error_ = "compositor missing wl_compositor";
        destroy();
        return false;
    }

    if (!egl_.init_wayland(display_, last_error_)) {
        destroy();
        return false;
    }

    std::string sdir = (shader_dir != nullptr) ? shader_dir : "";
    if (!sdir.empty()) {
        std::string err;
        egl_.make_current(EGL_NO_SURFACE, err);
        if (!shaders_.init(sdir, last_error_)) {
            destroy();
            return false;
        }
    }

    return true;
}

int32_t WaylandContext::glass_tier() const noexcept {
    if (bg_effect_mgr_ != nullptr) return HYPRLITHIC_GLASS_TIER_EXT_BG_EFFECT;
    if (screencopy_mgr_ != nullptr) return HYPRLITHIC_GLASS_TIER_SCREENCOPY;
    return HYPRLITHIC_GLASS_TIER_SOLID;
}

int32_t WaylandContext::wl_fd() const noexcept {
    return display_ != nullptr ? wl_display_get_fd(display_) : -1;
}

void WaylandContext::on_global(wl_registry* reg, uint32_t name, const char* iface, uint32_t ver) {
    if (std::strcmp(iface, wl_compositor_interface.name) == 0) {
        compositor_ = static_cast<wl_compositor*>(wl_registry_bind(reg, name, &wl_compositor_interface, std::min(ver, 6u)));
    } else if (std::strcmp(iface, wl_shm_interface.name) == 0 && shm_ == nullptr) {
        shm_ = static_cast<wl_shm*>(wl_registry_bind(reg, name, &wl_shm_interface, 1));
    } else if (std::strcmp(iface, wl_seat_interface.name) == 0 && seat_ == nullptr) {
        seat_ = static_cast<wl_seat*>(wl_registry_bind(reg, name, &wl_seat_interface, std::min(ver, 8u)));
        wl_seat_add_listener(seat_, &kSeatListener, this);
        if (data_dev_mgr_ != nullptr && data_device_ == nullptr) {
            data_device_ = wl_data_device_manager_get_data_device(data_dev_mgr_, seat_);
            wl_data_device_add_listener(data_device_, &kDataDeviceListener, this);
        }
    } else if (std::strcmp(iface, wl_data_device_manager_interface.name) == 0 && data_dev_mgr_ == nullptr) {
        data_dev_mgr_ = static_cast<wl_data_device_manager*>(
            wl_registry_bind(reg, name, &wl_data_device_manager_interface, std::min(ver, 3u)));
        if (seat_ != nullptr && data_device_ == nullptr) {
            data_device_ = wl_data_device_manager_get_data_device(data_dev_mgr_, seat_);
            wl_data_device_add_listener(data_device_, &kDataDeviceListener, this);
        }
    } else if (std::strcmp(iface, xdg_wm_base_interface.name) == 0 && xdg_wm_base_ == nullptr) {
        xdg_wm_base_ = static_cast<xdg_wm_base*>(wl_registry_bind(reg, name, &xdg_wm_base_interface, std::min(ver, 5u)));
        xdg_wm_base_add_listener(xdg_wm_base_, &kXdgWmBaseListener, this);
    } else if (std::strcmp(iface, zwlr_layer_shell_v1_interface.name) == 0 && layer_shell_ == nullptr) {
        layer_shell_ = static_cast<zwlr_layer_shell_v1*>(
            wl_registry_bind(reg, name, &zwlr_layer_shell_v1_interface, std::min(ver, 4u)));
    } else if (std::strcmp(iface, zwlr_screencopy_manager_v1_interface.name) == 0 && screencopy_mgr_ == nullptr) {
        screencopy_mgr_ = static_cast<zwlr_screencopy_manager_v1*>(
            wl_registry_bind(reg, name, &zwlr_screencopy_manager_v1_interface, std::min(ver, 3u)));
    } else if (std::strcmp(iface, wp_viewporter_interface.name) == 0 && viewporter_ == nullptr) {
        viewporter_ = static_cast<wp_viewporter*>(wl_registry_bind(reg, name, &wp_viewporter_interface, 1));
    } else if (std::strcmp(iface, wp_fractional_scale_manager_v1_interface.name) == 0 && frac_scale_mgr_ == nullptr) {
        frac_scale_mgr_ = static_cast<wp_fractional_scale_manager_v1*>(
            wl_registry_bind(reg, name, &wp_fractional_scale_manager_v1_interface, 1));
    } else if (std::strcmp(iface, ext_background_effect_manager_v1_interface.name) == 0 && bg_effect_mgr_ == nullptr) {
        bg_effect_mgr_ = static_cast<ext_background_effect_manager_v1*>(
            wl_registry_bind(reg, name, &ext_background_effect_manager_v1_interface, 1));
    } else if (std::strcmp(iface, ext_session_lock_manager_v1_interface.name) == 0 && session_lock_mgr_ == nullptr) {
        session_lock_mgr_ = static_cast<ext_session_lock_manager_v1*>(
            wl_registry_bind(reg, name, &ext_session_lock_manager_v1_interface, 1));
    } else if (std::strcmp(iface, wp_cursor_shape_manager_v1_interface.name) == 0 && cursor_shape_mgr_ == nullptr) {
        cursor_shape_mgr_ = static_cast<wp_cursor_shape_manager_v1*>(
            wl_registry_bind(reg, name, &wp_cursor_shape_manager_v1_interface, std::min(ver, 1u)));
        if (pointer_ != nullptr && cursor_shape_dev_ == nullptr) {
            cursor_shape_dev_ = wp_cursor_shape_manager_v1_get_pointer(cursor_shape_mgr_, pointer_);
        }
    } else if (std::strcmp(iface, wl_output_interface.name) == 0) {
        auto oe = std::make_unique<OutputEntry>();
        oe->registry_name = name;
        oe->info.id = name;
        oe->info.scale = 1;
        oe->info.fractional_scale = 1.0f;
        oe->proxy = static_cast<wl_output*>(wl_registry_bind(reg, name, &wl_output_interface, std::min(ver, 4u)));
        auto lctx = std::make_unique<OutputListenerCtx>(OutputListenerCtx{ this, oe.get() });
        wl_output_add_listener(oe->proxy, &kOutputListener, lctx.get());
        output_ctxs()[oe->proxy] = std::move(lctx);
        outputs_.push_back(std::move(oe));
    }
}

void WaylandContext::on_global_remove(uint32_t name) {
    for (auto it = outputs_.begin(); it != outputs_.end(); ++it) {
        if ((*it)->registry_name == name) {
            HyprlithicEvent ev{};
            ev.type = HYPRLITHIC_EV_OUTPUT_REMOVED;
            ev.output_id = (*it)->info.id;
            push_event(ev);
            output_ctxs().erase((*it)->proxy);
            wl_output_destroy((*it)->proxy);
            outputs_.erase(it);
            break;
        }
    }
}

void WaylandContext::on_output_event(OutputEntry* out, bool) {
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_OUTPUT_CHANGED;
    ev.output_id = out->info.id;
    ev.width = static_cast<uint32_t>(std::max(0, out->info.width));
    ev.height = static_cast<uint32_t>(std::max(0, out->info.height));
    ev.scale = out->info.fractional_scale > 0.0f ? out->info.fractional_scale : static_cast<float>(out->info.scale);
    push_event(ev);
}

void WaylandContext::on_seat_capabilities(uint32_t caps) {
    if ((caps & WL_SEAT_CAPABILITY_POINTER) != 0 && pointer_ == nullptr) {
        pointer_ = wl_seat_get_pointer(seat_);
        wl_pointer_add_listener(pointer_, &kPointerListener, this);
        if (cursor_shape_mgr_ != nullptr && cursor_shape_dev_ == nullptr) {
            cursor_shape_dev_ = wp_cursor_shape_manager_v1_get_pointer(cursor_shape_mgr_, pointer_);
        }
    } else if ((caps & WL_SEAT_CAPABILITY_POINTER) == 0 && pointer_ != nullptr) {
        if (cursor_shape_dev_ != nullptr) {
            wp_cursor_shape_device_v1_destroy(cursor_shape_dev_);
            cursor_shape_dev_ = nullptr;
        }
        wl_pointer_destroy(pointer_);
        pointer_ = nullptr;
    }

    if ((caps & WL_SEAT_CAPABILITY_TOUCH) != 0 && touch_ == nullptr) {
        touch_ = wl_seat_get_touch(seat_);
        wl_touch_add_listener(touch_, &kTouchListener, this);
    } else if ((caps & WL_SEAT_CAPABILITY_TOUCH) == 0 && touch_ != nullptr) {
        wl_touch_destroy(touch_);
        touch_ = nullptr;
    }

    if ((caps & WL_SEAT_CAPABILITY_KEYBOARD) != 0 && keyboard_ == nullptr) {
        keyboard_ = wl_seat_get_keyboard(seat_);
        wl_keyboard_add_listener(keyboard_, &kKeyboardListener, this);
    } else if ((caps & WL_SEAT_CAPABILITY_KEYBOARD) == 0 && keyboard_ != nullptr) {
        wl_keyboard_destroy(keyboard_);
        keyboard_ = nullptr;
    }
}

uint32_t WaylandContext::current_modifiers() const noexcept {
    if (xkb_state_ == nullptr) return 0u;
    uint32_t m = 0u;
    if (xkb_state_mod_name_is_active(xkb_state_, XKB_MOD_NAME_SHIFT, XKB_STATE_MODS_EFFECTIVE) > 0) m |= HYPRLITHIC_MOD_SHIFT;
    if (xkb_state_mod_name_is_active(xkb_state_, XKB_MOD_NAME_CAPS, XKB_STATE_MODS_EFFECTIVE) > 0)  m |= HYPRLITHIC_MOD_CAPS;
    if (xkb_state_mod_name_is_active(xkb_state_, XKB_MOD_NAME_CTRL, XKB_STATE_MODS_EFFECTIVE) > 0)  m |= HYPRLITHIC_MOD_CTRL;
    if (xkb_state_mod_name_is_active(xkb_state_, XKB_MOD_NAME_ALT, XKB_STATE_MODS_EFFECTIVE) > 0)   m |= HYPRLITHIC_MOD_ALT;
    if (xkb_state_mod_name_is_active(xkb_state_, XKB_MOD_NAME_NUM, XKB_STATE_MODS_EFFECTIVE) > 0)   m |= HYPRLITHIC_MOD_NUM;
    if (xkb_state_mod_name_is_active(xkb_state_, XKB_MOD_NAME_LOGO, XKB_STATE_MODS_EFFECTIVE) > 0)  m |= HYPRLITHIC_MOD_SUPER;
    return m;
}

void WaylandContext::on_pointer_enter(uint32_t serial, wl_surface* surf, double x, double y) {
    pointer_surface_id_ = surface_id_for(surf);
    pointer_x_ = x;
    pointer_y_ = y;
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_POINTER_ENTER;
    ev.surface_id = pointer_surface_id_;
    ev.serial = serial;
    ev.x = x;
    ev.y = y;
    ev.modifiers = current_modifiers();
    push_event(ev);
}

void WaylandContext::on_pointer_leave(uint32_t serial, wl_surface* surf) {
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_POINTER_LEAVE;
    ev.surface_id = surface_id_for(surf);
    ev.serial = serial;
    pointer_surface_id_ = 0;
    push_event(ev);
}

void WaylandContext::on_pointer_motion(uint32_t time_ms, double x, double y) {
    pointer_x_ = x;
    pointer_y_ = y;
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_POINTER_MOTION;
    ev.surface_id = pointer_surface_id_;
    ev.time_ms = time_ms;
    ev.x = x;
    ev.y = y;
    ev.modifiers = current_modifiers();
    push_event(ev);
}

void WaylandContext::on_pointer_button(uint32_t serial, uint32_t time_ms, uint32_t button, uint32_t state) {
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_POINTER_BUTTON;
    ev.surface_id = pointer_surface_id_;
    ev.serial = serial;
    ev.time_ms = time_ms;
    ev.x = pointer_x_;
    ev.y = pointer_y_;
    ev.button = button;
    ev.pressed = (state == WL_POINTER_BUTTON_STATE_PRESSED) ? 1u : 0u;
    ev.modifiers = current_modifiers();
    push_event(ev);
}

void WaylandContext::on_pointer_axis(uint32_t time_ms, uint32_t axis, double value) {
    pending_axis_ = true;
    pending_axis_time_ = time_ms;
    if (axis == WL_POINTER_AXIS_HORIZONTAL_SCROLL) pending_axis_dx_ += value;
    else pending_axis_dy_ += value;
}

void WaylandContext::on_pointer_axis_discrete(uint32_t axis, int32_t discrete) {
    pending_axis_ = true;
    if (axis == WL_POINTER_AXIS_HORIZONTAL_SCROLL) pending_disc_x_ += discrete;
    else pending_disc_y_ += discrete;
}

void WaylandContext::on_pointer_axis_value120(uint32_t axis, int32_t value120) {
    pending_axis_ = true;
    if (axis == WL_POINTER_AXIS_HORIZONTAL_SCROLL) pending_v120_x_ += value120;
    else pending_v120_y_ += value120;
}

void WaylandContext::on_pointer_frame() {
    if (!pending_axis_) return;
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_POINTER_AXIS;
    ev.surface_id = pointer_surface_id_;
    ev.time_ms = pending_axis_time_;
    ev.x = pointer_x_;
    ev.y = pointer_y_;
    ev.axis_dx = pending_axis_dx_;
    ev.axis_dy = pending_axis_dy_;
    ev.axis_discrete_x = pending_disc_x_ != 0 ? pending_disc_x_ : (pending_v120_x_ / 120);
    ev.axis_discrete_y = pending_disc_y_ != 0 ? pending_disc_y_ : (pending_v120_y_ / 120);
    ev.axis_value120_x = pending_v120_x_;
    ev.axis_value120_y = pending_v120_y_;
    ev.modifiers = current_modifiers();
    pending_axis_ = false;
    pending_axis_dx_ = pending_axis_dy_ = 0.0;
    pending_disc_x_ = pending_disc_y_ = pending_v120_x_ = pending_v120_y_ = 0;
    push_event(ev);
}

void WaylandContext::on_touch_down(uint32_t serial, uint32_t time_ms, wl_surface* surf,
                                   int32_t tid, double x, double y) {
    touch_surface_id_ = surface_id_for(surf);
    touch_pts_[tid] = { x, y };
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_TOUCH_DOWN;
    ev.surface_id = touch_surface_id_;
    ev.serial = serial;
    ev.time_ms = time_ms;
    ev.touch_id = tid;
    ev.x = x;
    ev.y = y;
    push_event(ev);
}

void WaylandContext::on_touch_up(uint32_t serial, uint32_t time_ms, int32_t tid) {
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_TOUCH_UP;
    ev.surface_id = touch_surface_id_;
    ev.serial = serial;
    ev.time_ms = time_ms;
    ev.touch_id = tid;
    auto it = touch_pts_.find(tid);
    if (it != touch_pts_.end()) {
        ev.x = it->second.first;
        ev.y = it->second.second;
        touch_pts_.erase(it);
    }
    push_event(ev);
}

void WaylandContext::on_touch_motion(uint32_t time_ms, int32_t tid, double x, double y) {
    touch_pts_[tid] = { x, y };
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_TOUCH_MOTION;
    ev.surface_id = touch_surface_id_;
    ev.time_ms = time_ms;
    ev.touch_id = tid;
    ev.x = x;
    ev.y = y;
    push_event(ev);
}

void WaylandContext::on_touch_frame() {
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_TOUCH_FRAME;
    ev.surface_id = touch_surface_id_;
    push_event(ev);
}

void WaylandContext::on_touch_cancel() {
    touch_pts_.clear();
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_TOUCH_CANCEL;
    ev.surface_id = touch_surface_id_;
    push_event(ev);
}

void WaylandContext::on_kb_keymap(uint32_t format, int32_t fd, uint32_t size) {
    if (format != WL_KEYBOARD_KEYMAP_FORMAT_XKB_V1 || xkb_ctx_ == nullptr) {
        close(fd);
        return;
    }
    char* map = static_cast<char*>(mmap(nullptr, size, PROT_READ, MAP_PRIVATE, fd, 0));
    if (map == MAP_FAILED) {
        close(fd);
        return;
    }
    xkb_keymap* km = xkb_keymap_new_from_string(xkb_ctx_, map, XKB_KEYMAP_FORMAT_TEXT_V1,
                                                XKB_KEYMAP_COMPILE_NO_FLAGS);
    munmap(map, size);
    close(fd);
    if (km == nullptr) return;
    if (xkb_state_ != nullptr) xkb_state_unref(xkb_state_);
    if (xkb_keymap_ != nullptr) xkb_keymap_unref(xkb_keymap_);
    xkb_keymap_ = km;
    xkb_state_ = xkb_state_new(xkb_keymap_);
}

void WaylandContext::on_kb_enter(uint32_t, wl_surface* surf) {
    kb_surface_id_ = surface_id_for(surf);
}

void WaylandContext::on_kb_leave(uint32_t, wl_surface*) {
    kb_surface_id_ = 0;
}

void WaylandContext::on_kb_key(uint32_t serial, uint32_t time_ms, uint32_t key, uint32_t state) {
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_KEY;
    ev.surface_id = kb_surface_id_;
    ev.serial = serial;
    ev.time_ms = time_ms;
    ev.key_code = key;
    ev.pressed = (state == WL_KEYBOARD_KEY_STATE_PRESSED) ? 1u : 0u;
    ev.modifiers = current_modifiers();
    if (xkb_state_ != nullptr) {
        const xkb_keycode_t xkb_key = key + 8u;
        ev.keysym = static_cast<uint32_t>(xkb_state_key_get_one_sym(xkb_state_, xkb_key));
        if (ev.pressed != 0) {
            xkb_state_key_get_utf8(xkb_state_, xkb_key, ev.utf8, sizeof(ev.utf8));
        }
    }
    push_event(ev);
}

void WaylandContext::on_kb_modifiers(uint32_t serial, uint32_t dep, uint32_t lat, uint32_t lock, uint32_t group) {
    if (xkb_state_ != nullptr) {
        xkb_state_update_mask(xkb_state_, dep, lat, lock, 0, 0, group);
    }
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_KEY_MODIFIERS;
    ev.surface_id = kb_surface_id_;
    ev.serial = serial;
    ev.modifiers = current_modifiers();
    push_event(ev);
}

void WaylandContext::on_data_offer(wl_data_offer* offer) {
    auto entry = std::make_unique<DndOfferEntry>();
    entry->id = next_offer_id_++;
    entry->proxy = offer;
    wl_data_offer_add_listener(offer, &kOfferListener, this);
    offers_[offer] = std::move(entry);
}

void WaylandContext::on_offer_mime(wl_data_offer* offer, const char* mime_type) {
    auto it = offers_.find(offer);
    if (it != offers_.end() && mime_type != nullptr) {
        it->second->mimes.emplace_back(mime_type);
    }
}

void WaylandContext::on_dnd_enter(uint32_t serial, wl_surface* surf, double x, double y, wl_data_offer* offer) {
    active_dnd_offer_ = offer;
    dnd_surface_id_ = surface_id_for(surf);
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_DND_ENTER;
    ev.surface_id = dnd_surface_id_;
    ev.serial = serial;
    ev.x = x;
    ev.y = y;
    auto it = offers_.find(offer);
    if (it != offers_.end()) {
        it->second->surface_id = dnd_surface_id_;
        ev.offer_id = it->second->id;
        std::string joined;
        for (const auto& m : it->second->mimes) {
            if (!joined.empty()) joined.push_back('\n');
            joined.append(m);
        }
        copy_str(ev.mime_types, joined.c_str());
    }
    push_event(ev);
}

void WaylandContext::on_dnd_leave() {
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_DND_LEAVE;
    ev.surface_id = dnd_surface_id_;
    auto it = offers_.find(active_dnd_offer_);
    if (it != offers_.end()) {
        ev.offer_id = it->second->id;
    }
    push_event(ev);
    active_dnd_offer_ = nullptr;
    dnd_surface_id_ = 0;
}

void WaylandContext::on_dnd_motion(uint32_t time_ms, double x, double y) {
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_DND_MOTION;
    ev.surface_id = dnd_surface_id_;
    ev.time_ms = time_ms;
    ev.x = x;
    ev.y = y;
    auto it = offers_.find(active_dnd_offer_);
    if (it != offers_.end()) ev.offer_id = it->second->id;
    push_event(ev);
}

void WaylandContext::on_dnd_drop() {
    HyprlithicEvent ev{};
    ev.type = HYPRLITHIC_EV_DND_DROP;
    ev.surface_id = dnd_surface_id_;
    auto it = offers_.find(active_dnd_offer_);
    if (it != offers_.end()) ev.offer_id = it->second->id;
    push_event(ev);
}

bool WaylandContext::accept_dnd(uint64_t offer_id, const char* mime_type) {
    for (auto& kv : offers_) {
        if (kv.second->id == offer_id && kv.second->proxy != nullptr) {
            wl_data_offer_accept(kv.second->proxy, 0, mime_type);
            wl_display_flush(display_);
            return true;
        }
    }
    return false;
}

bool WaylandContext::read_dnd(uint64_t offer_id, const char* mime_type,
                              uint8_t* out_buf, size_t cap, size_t* out_len) {
    if (mime_type == nullptr || out_buf == nullptr || out_len == nullptr) return false;
    *out_len = 0;
    wl_data_offer* proxy = nullptr;
    for (auto& kv : offers_) {
        if (kv.second->id == offer_id) {
            proxy = kv.second->proxy;
            break;
        }
    }
    if (proxy == nullptr) return false;
    int fds[2] = { -1, -1 };
    if (pipe2(fds, O_CLOEXEC) != 0) return false;
    wl_data_offer_receive(proxy, mime_type, fds[1]);
    close(fds[1]);
    wl_display_flush(display_);
    size_t total = 0;
    pollfd pfd{ fds[0], POLLIN, 0 };
    while (total < cap) {
        const int pr = ::poll(&pfd, 1, 200);
        if (pr <= 0) break;
        const ssize_t n = ::read(fds[0], out_buf + total, cap - total);
        if (n <= 0) break;
        total += static_cast<size_t>(n);
    }
    close(fds[0]);
    *out_len = total;
    return true;
}

bool WaylandContext::finish_dnd(uint64_t offer_id) {
    for (auto it = offers_.begin(); it != offers_.end(); ++it) {
        if (it->second->id == offer_id) {
            if (it->second->proxy != nullptr) {
                wl_data_offer_finish(it->second->proxy);
                wl_data_offer_destroy(it->second->proxy);
            }
            if (active_dnd_offer_ == it->first) active_dnd_offer_ = nullptr;
            offers_.erase(it);
            wl_display_flush(display_);
            return true;
        }
    }
    return false;
}

bool WaylandContext::set_cursor_shape(int32_t shape, uint32_t enter_serial) {
    if (cursor_shape_dev_ != nullptr) {
        wp_cursor_shape_device_v1_set_shape(cursor_shape_dev_, enter_serial, map_wp_cursor_shape(shape));
        wl_display_flush(display_);
        return true;
    }
    if (pointer_ == nullptr || shm_ == nullptr || compositor_ == nullptr) {
        return false;
    }
    if (cursor_theme_ == nullptr) {
        cursor_theme_ = wl_cursor_theme_load(nullptr, 24, shm_);
        if (cursor_theme_ == nullptr) return false;
    }
    if (cursor_surface_ == nullptr) {
        cursor_surface_ = wl_compositor_create_surface(compositor_);
    }
    wl_cursor* cur = wl_cursor_theme_get_cursor(cursor_theme_, map_wl_cursor_name(shape));
    if (cur == nullptr || cur->image_count == 0) {
        cur = wl_cursor_theme_get_cursor(cursor_theme_, "left_ptr");
    }
    if (cur == nullptr || cur->image_count == 0) return false;
    wl_cursor_image* img = cur->images[0];
    wl_buffer* buf = wl_cursor_image_get_buffer(img);
    wl_surface_attach(cursor_surface_, buf, 0, 0);
    wl_surface_damage(cursor_surface_, 0, 0, static_cast<int32_t>(img->width), static_cast<int32_t>(img->height));
    wl_surface_commit(cursor_surface_);
    wl_pointer_set_cursor(pointer_, enter_serial, cursor_surface_,
                          static_cast<int32_t>(img->hotspot_x), static_cast<int32_t>(img->hotspot_y));
    wl_display_flush(display_);
    return true;
}

uint32_t WaylandContext::get_outputs(HyprlithicOutputInfo* out_arr, uint32_t max_count) const {
    if (out_arr == nullptr || max_count == 0) {
        return static_cast<uint32_t>(outputs_.size());
    }
    const uint32_t n = std::min<uint32_t>(max_count, static_cast<uint32_t>(outputs_.size()));
    for (uint32_t i = 0; i < n; ++i) {
        out_arr[i] = outputs_[i]->info;
    }
    return n;
}

wl_output* WaylandContext::find_output(const char* name) const noexcept {
    if (outputs_.empty()) return nullptr;
    if (name == nullptr || name[0] == '\0') return outputs_.front()->proxy;
    for (const auto& oe : outputs_) {
        if (std::strcmp(oe->info.name, name) == 0) {
            return oe->proxy;
        }
    }
    return outputs_.front()->proxy;
}

void WaylandContext::register_surface(WaylandSurface* surf) {
    if (surf != nullptr && surf->wl_surface_ != nullptr) {
        surfaces_[surf->wl_surface_] = surf;
    }
}

void WaylandContext::unregister_surface(wl_surface* ws) noexcept {
    surfaces_.erase(ws);
}

uint32_t WaylandContext::surface_id_for(wl_surface* ws) const noexcept {
    auto it = surfaces_.find(ws);
    return it == surfaces_.end() ? 0u : it->second->id();
}

void WaylandContext::push_event(const HyprlithicEvent& ev) {
    events_.push(ev);
}

bool WaylandContext::dispatch_pending() {
    if (display_ == nullptr) return false;
    const int r = wl_display_dispatch_pending(display_);
    wl_display_flush(display_);
    return r >= 0;
}

bool WaylandContext::poll_event(HyprlithicEvent& out_ev, int32_t timeout_ms) {
    if (!events_.empty()) {
        out_ev = events_.front();
        events_.pop();
        return true;
    }
    if (display_ == nullptr) return false;
    wl_display_dispatch_pending(display_);
    wl_display_flush(display_);
    if (events_.empty() && timeout_ms != 0) {
        pollfd pfd{ wl_display_get_fd(display_), POLLIN, 0 };
        if (::poll(&pfd, 1, timeout_ms) > 0 && (pfd.revents & POLLIN) != 0) {
            wl_display_dispatch(display_);
        }
    }
    if (!events_.empty()) {
        out_ev = events_.front();
        events_.pop();
        return true;
    }
    return false;
}

WaylandSurface* WaylandContext::create_layer_surface(const HyprlithicLayerDesc& desc) {
    if (layer_shell_ == nullptr || compositor_ == nullptr) {
        last_error_ = "compositor missing zwlr_layer_shell_v1";
        return nullptr;
    }
    auto surf = std::make_unique<WaylandSurface>(*this, next_surface_id(), HYPRLITHIC_SURFACE_LAYER);
    surf->wl_surface_ = wl_compositor_create_surface(compositor_);
    surf->target_output_ = find_output(desc.output_name);
    surf->enable_screencopy_ = desc.enable_screencopy != 0;
    const char* ns = (desc.name_space != nullptr && desc.name_space[0] != '\0')
                         ? desc.name_space
                         : "hyprlithic-layer";
    surf->layer_surface_ = zwlr_layer_shell_v1_get_layer_surface(
        layer_shell_, surf->wl_surface_, surf->target_output_, desc.layer, ns);
    if (surf->layer_surface_ == nullptr) {
        last_error_ = "zwlr_layer_shell_v1_get_layer_surface failed";
        return nullptr;
    }
    const uint32_t init_w = std::max<uint32_t>(1u, desc.width);
    const uint32_t init_h = std::max<uint32_t>(1u, desc.height);
    zwlr_layer_surface_v1_set_size(surf->layer_surface_, desc.width, desc.height);
    zwlr_layer_surface_v1_set_anchor(surf->layer_surface_, desc.anchor);
    zwlr_layer_surface_v1_set_exclusive_zone(surf->layer_surface_, desc.exclusive_zone);
    zwlr_layer_surface_v1_set_margin(surf->layer_surface_, desc.margin_top, desc.margin_right,
                                     desc.margin_bottom, desc.margin_left);
    zwlr_layer_surface_v1_set_keyboard_interactivity(surf->layer_surface_, desc.keyboard_interactivity);
    zwlr_layer_surface_v1_add_listener(surf->layer_surface_, &kLayerSurfListener, surf.get());
    wl_surface_commit(surf->wl_surface_);
    wl_display_roundtrip(display_);

    const uint32_t final_w = surf->configured_ ? surf->width_ : init_w;
    const uint32_t final_h = surf->configured_ ? surf->height_ : init_h;
    if (!surf->finalize_surface_egl(final_w, final_h, desc.enable_bg_effect != 0)) {
        return nullptr;
    }
    return surf.release();
}

WaylandSurface* WaylandContext::create_popup_surface(const HyprlithicPopupDesc& desc, WaylandSurface* parent_impl) {
    if (xdg_wm_base_ == nullptr || compositor_ == nullptr || parent_impl == nullptr) {
        last_error_ = "missing xdg_wm_base or parent surface for xdg_popup";
        return nullptr;
    }
    xdg_positioner* pos = xdg_wm_base_create_positioner(xdg_wm_base_);
    if (pos == nullptr) {
        last_error_ = "xdg_wm_base_create_positioner failed";
        return nullptr;
    }
    const uint32_t w = std::max<uint32_t>(1u, desc.width);
    const uint32_t h = std::max<uint32_t>(1u, desc.height);
    xdg_positioner_set_size(pos, static_cast<int32_t>(w), static_cast<int32_t>(h));
    xdg_positioner_set_anchor_rect(pos, desc.anchor_rect.x, desc.anchor_rect.y,
                                   std::max(1, desc.anchor_rect.w), std::max(1, desc.anchor_rect.h));
    xdg_positioner_set_anchor(pos, desc.anchor);
    xdg_positioner_set_gravity(pos, desc.gravity);
    xdg_positioner_set_constraint_adjustment(pos, desc.constraint_adj);
    xdg_positioner_set_offset(pos, desc.offset_x, desc.offset_y);
    if (desc.reactive != 0) {
        xdg_positioner_set_reactive(pos);
    }

    auto surf = std::make_unique<WaylandSurface>(*this, next_surface_id(), HYPRLITHIC_SURFACE_XDG_POPUP);
    surf->wl_surface_ = wl_compositor_create_surface(compositor_);
    surf->xdg_surface_ = xdg_wm_base_get_xdg_surface(xdg_wm_base_, surf->wl_surface_);
    xdg_surface_add_listener(surf->xdg_surface_, &kXdgSurfListener, surf.get());

    // Parent can be either another xdg_surface popup or a wlr-layer-shell surface (assign_popup).
    surf->xdg_popup_ = xdg_surface_get_popup(surf->xdg_surface_, parent_impl->xdg_surf(), pos);
    xdg_positioner_destroy(pos);
    if (surf->xdg_popup_ == nullptr) {
        last_error_ = "xdg_surface_get_popup failed";
        return nullptr;
    }
    if (parent_impl->xdg_surf() == nullptr && parent_impl->layer_surf() != nullptr) {
        zwlr_layer_surface_v1_get_popup(parent_impl->layer_surf(), surf->xdg_popup_);
    }
    if (desc.grab != 0 && seat_ != nullptr) {
        xdg_popup_grab(surf->xdg_popup_, seat_, desc.grab_serial);
    }
    xdg_popup_add_listener(surf->xdg_popup_, &kXdgPopupListener, surf.get());
    wl_surface_commit(surf->wl_surface_);
    wl_display_roundtrip(display_);

    if (!surf->finalize_surface_egl(w, h, desc.enable_bg_effect != 0)) {
        return nullptr;
    }
    return surf.release();
}

bool WaylandContext::ensure_gl_current_for_upload() {
    std::string err;
    if (!egl_.make_current(EGL_NO_SURFACE, err)) {
        last_error_ = err;
        return false;
    }
    return true;
}

uint32_t WaylandContext::texture_create_rgba(const uint8_t* rgba, uint32_t w, uint32_t h,
                                             uint32_t stride, bool mipmaps) {
    if (!ensure_gl_current_for_upload()) return 0u;
    return textures_.create_rgba(rgba, w, h, stride, mipmaps);
}

bool WaylandContext::texture_update_rgba(uint32_t handle, const uint8_t* rgba, uint32_t w, uint32_t h,
                                         uint32_t stride, bool mipmaps) {
    if (!ensure_gl_current_for_upload()) return false;
    return textures_.update_rgba(handle, rgba, w, h, stride, mipmaps);
}

uint32_t WaylandContext::texture_load_file(const char* path, uint32_t tw, uint32_t th,
                                           uint32_t* ow, uint32_t* oh) {
    if (!ensure_gl_current_for_upload()) return 0u;
    return textures_.load_file(path, tw, th, ow, oh);
}

uint32_t WaylandContext::texture_load_svg_data(const uint8_t* bytes, size_t len, uint32_t tw, uint32_t th,
                                               uint32_t* ow, uint32_t* oh) {
    if (!ensure_gl_current_for_upload()) return 0u;
    return textures_.load_svg_data(bytes, len, tw, th, ow, oh);
}

void WaylandContext::texture_destroy(uint32_t handle) {
    if (ensure_gl_current_for_upload()) {
        textures_.destroy(handle);
    }
}

} // namespace hyprlithic::render
