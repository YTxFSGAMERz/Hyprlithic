pub mod capture;
pub mod dnd;
pub mod geometry;
pub mod glass_tier;
pub mod icons;
pub mod popup;
pub mod spring;
pub mod thumbnails;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use calloop::generic::Generic;
use calloop::ping::make_ping;
use calloop::signals::{Signal, Signals};
use calloop::timer::{TimeoutAction, Timer};
use calloop::{EventLoop, Interest, Mode, PostAction, RegistrationToken};
use calloop_wayland_source::WaylandSource;
use dock_config::{
    AutohideMode, ConfigEvent, ConfigManager, DockConfig, DockConfigWatcher,
    DockEdge as ConfigDockEdge, GlassMaterial as ConfigGlassMaterial,
    IconStyle as ConfigIconStyle, MagnificationKernelConfig, PinnedItemKind, SoundEngine,
    SoundEvent, StackDisplayAs, StackSortBy, StackViewAs, default_config_path,
    default_matugen_path, load_default_accent_rgb, parse_hex_rgb,
};
use dock_ipc::{
    ColorScheme, CtlCommand, CtlServer, DbusEvent, DbusMonitor, HyprClientInfo, HyprEvent,
    HyprlandClient, HyprlandEventStream, IconRect, WakeupCallback, WindowTracker,
    default_icon_rects_path, is_open_at_login, set_open_at_login, show_items_in_file_manager,
    spawn_detached, write_icon_rects_json,
};
use dock_physics::{DockPhysicsEngine, MagnificationKernel, PhysicsConfig};
use dock_render_ffi::{
    DockFramePod, DockRenderer, GlassMaterial, IconStyle, PopupPaintPod, RenderDividerPod,
    RenderTilePod, ThemeAppearance, UniquePtr, new_dock_renderer,
};
use dock_xdg::{
    AppMatcher, DesktopEntry, DesktopIndex, MatchResult, StackSortBy as XdgStackSortBy,
    StackViewMode, TrashDir, TrashWatcher, default_trash_dir, middle_ellipsize, move_to_trash,
    resolve_and_decode_icon, resolve_stack_view_mode, scan_stack_dir,
};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_buffer, wl_callback, wl_compositor, wl_data_device, wl_data_device_manager, wl_data_offer,
    wl_keyboard, wl_pointer, wl_region, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::ext::background_effect::v1::client::{
    ext_background_effect_manager_v1, ext_background_effect_surface_v1,
};
use wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_device_v1, wp_cursor_shape_manager_v1,
};
use wayland_protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1, wp_fractional_scale_v1,
};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use wayland_protocols::xdg::shell::client::{xdg_popup, xdg_positioner, xdg_surface, xdg_wm_base};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

use crate::capture::PreviewCaptureCaps;
use crate::dnd::parse_uri_list;
pub use crate::geometry::{DockEdge, RectI32, SurfaceLayout, round_scaled_px};
use crate::glass_tier::GlassTier;
use crate::icons::{generate_stack_icon_rgba8, generate_trash_icon_rgba8};
use crate::popup::{PopupRow, PopupRowAction, ShmPopupBuffer, build_tooltip_spec, layout_menu_rows};
use crate::spring::CriticallyDampedSpring;
use crate::thumbnails::{
    capture_window_thumbnail, composite_minimized_tile_rgba8, load_thumbnail_rgba8,
    remove_thumbnail,
};

const MAX_ATLAS_SLOTS: usize = 64;
const DIVIDER_EXTRA_GAP: f32 = 12.0;
const DRAG_THRESHOLD_PX: f64 = 6.0;
const DRAG_OFF_REMOVE_PX: f64 = 80.0;
const POOF_DURATION_SECS: f32 = 0.42;
const BTN_LEFT: u32 = 272;
const BTN_RIGHT: u32 = 273;
const BTN_MIDDLE: u32 = 274;
const DEFAULT_TINT_RGB: [f32; 3] = [0.35, 0.62, 1.0];
const DEFAULT_PINNED_CANDIDATES: &[&str] = &[
    "org.gnome.Nautilus",
    "firefox_firefox",
    "google-chrome",
    "kitty",
    "antigravity_antigravity",
    "code",
    "discord_discord",
    "telegram-desktop_telegram-desktop",
    "thunderbird_thunderbird",
];

/// CLI flags that explicitly override `~/.config/hyprlithic/dock.toml`.
#[derive(Debug, Clone, Default)]
pub struct DockRunConfig {
    pub edge: Option<DockEdge>,
    pub material: Option<GlassMaterial>,
    pub icon_style: Option<IconStyle>,
    pub always_visible: bool,
    pub reveal_on_start: bool,
    pub bounce_demo: bool,
    pub smoke_test: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TileKind {
    App,
    Stack(usize),
    MinimizedWindow(String),
    Trash,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TileZone {
    Apps,
    Recents,
    RightUtility,
}

#[derive(Debug, Clone, Default)]
struct LauncherBadgeState {
    count: i32,
    count_visible: bool,
    progress: f32,
    progress_visible: bool,
    urgent: bool,
}

#[derive(Debug, Clone)]
struct TileItem {
    key: String,
    app_id: String,
    display_name: String,
    kind: TileKind,
    zone: TileZone,
    entry: Option<DesktopEntry>,
    icon_name: Option<String>,
    icon_key: String,
    atlas_slot: u32,
    pinned: bool,
    is_running: bool,
    is_focused: bool,
    is_minimized: bool,
    is_urgent: bool,
    launching: bool,
    badge_count: i32,
    badge_visible: bool,
    progress: f32,
    progress_visible: bool,
    windows: Vec<String>,
    minimized_windows: Vec<String>,
}

#[derive(Debug, Clone, Default)]
struct LiveAgg {
    app_id: String,
    entry: Option<DesktopEntry>,
    focused: bool,
    urgent: bool,
    windows: Vec<String>,
    minimized_windows: Vec<String>,
}

#[derive(Debug, Clone)]
struct CachedWindowMatch {
    class: String,
    pid: Option<u32>,
    key: String,
    app_id: String,
    entry: Option<DesktopEntry>,
}

#[derive(Debug, Clone)]
struct PendingDrag {
    key: String,
    start_x: f64,
    start_y: f64,
}

#[derive(Debug, Clone)]
enum ActiveDrag {
    Divider {
        start_x: f64,
        start_y: f64,
        start_size: u32,
        current_size: u32,
    },
    PinnedApp {
        key: String,
        pinned_from: usize,
        cur_x: f64,
        cur_y: f64,
        off_dock: bool,
    },
}

#[derive(Debug, Clone)]
enum PopupMode {
    Tooltip,
    RemoveTag,
    Menu,
    StackPopover {
        root_path: PathBuf,
        current_path: PathBuf,
        display_as: StackDisplayAs,
        view_as: StackViewAs,
        sort_by: StackSortBy,
        zoom: f32,
    },
    #[allow(dead_code)]
    WindowPreview,
}

struct ActivePopup {
    mode: PopupMode,
    spec: PopupPaintPod,
    rows: Vec<PopupRow>,
    hovered_row: Option<usize>,
    preview_rgba: Vec<u8>,
    wl_surface: wl_surface::WlSurface,
    xdg_surface: xdg_surface::XdgSurface,
    xdg_popup: xdg_popup::XdgPopup,
    bg_effect: Option<ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1>,
    shm_pool: Option<wl_shm_pool::WlShmPool>,
    wl_buffer: Option<wl_buffer::WlBuffer>,
    shm_buf: Option<ShmPopupBuffer>,
    configured: bool,
}

impl ActivePopup {
    fn destroy(mut self) {
        if let Some(b) = self.wl_buffer.take() {
            b.destroy();
        }
        if let Some(p) = self.shm_pool.take() {
            p.destroy();
        }
        self.shm_buf.take();
        if let Some(bg) = self.bg_effect.take() {
            bg.destroy();
        }
        self.xdg_popup.destroy();
        self.xdg_surface.destroy();
        self.wl_surface.destroy();
    }
}

struct PendingDndRead {
    read_fd: OwnedFd,
    offer: wl_data_offer::WlDataOffer,
    target_key: Option<String>,
    target_kind: Option<TileKind>,
    target_zone: Option<TileZone>,
    buf: Vec<u8>,
}

struct DndOfferMeta {
    offer: wl_data_offer::WlDataOffer,
    has_uri_list: bool,
}

#[derive(Debug, Clone, Copy)]
struct DividerSpan {
    zone_boundary_slot: usize,
    resizable: bool,
    rect: RectI32,
}

fn config_edge_to_dock(edge: ConfigDockEdge) -> DockEdge {
    match edge {
        ConfigDockEdge::Bottom => DockEdge::Bottom,
        ConfigDockEdge::Left => DockEdge::Left,
        ConfigDockEdge::Right => DockEdge::Right,
        ConfigDockEdge::Top => DockEdge::Top,
    }
}

fn config_material_to_ffi(material: ConfigGlassMaterial) -> GlassMaterial {
    match material {
        ConfigGlassMaterial::Regular => GlassMaterial::Regular,
        ConfigGlassMaterial::Clear => GlassMaterial::Clear,
        ConfigGlassMaterial::Tinted => GlassMaterial::Tinted,
        ConfigGlassMaterial::Solid => GlassMaterial::Solid,
    }
}

fn resolve_icon_style(
    cfg_style: ConfigIconStyle,
    appearance: ThemeAppearance,
    cli_override: Option<IconStyle>,
) -> IconStyle {
    if let Some(ov) = cli_override {
        return ov;
    }
    let is_light = appearance == ThemeAppearance::Light;
    match cfg_style {
        ConfigIconStyle::Default => IconStyle::Default,
        ConfigIconStyle::Dark => IconStyle::Dark,
        ConfigIconStyle::Clear if is_light => IconStyle::ClearLight,
        ConfigIconStyle::Clear => IconStyle::ClearDark,
        ConfigIconStyle::Tinted if is_light => IconStyle::TintedLight,
        ConfigIconStyle::Tinted => IconStyle::TintedDark,
    }
}

fn stack_sort_to_xdg(sort: StackSortBy) -> XdgStackSortBy {
    match sort {
        StackSortBy::Name => XdgStackSortBy::Name,
        StackSortBy::DateAdded => XdgStackSortBy::DateAdded,
        StackSortBy::DateModified => XdgStackSortBy::DateModified,
        StackSortBy::DateCreated => XdgStackSortBy::DateCreated,
        StackSortBy::Kind => XdgStackSortBy::Kind,
    }
}

fn stack_view_to_xdg(view: StackViewAs) -> StackViewMode {
    match view {
        StackViewAs::Auto => StackViewMode::Auto,
        StackViewAs::Fan => StackViewMode::Fan,
        StackViewAs::Grid => StackViewMode::Grid,
        StackViewAs::List => StackViewMode::List,
    }
}

fn build_physics_config(cfg: &DockConfig) -> PhysicsConfig {
    let kernel = match cfg.physics.kernel {
        MagnificationKernelConfig::Quintic => MagnificationKernel::QuinticSmootherstep,
        MagnificationKernelConfig::Cosine => MagnificationKernel::RaisedCosine,
    };
    let tile_size = cfg.layout.tile_size as f64;
    let large_size = (cfg.physics.large_size as f64).max(tile_size);
    let max_headroom = (large_size - tile_size).max(0.0) + 34.0;
    PhysicsConfig {
        tile_size,
        large_size,
        gap: cfg.layout.gap as f64,
        pad_main: cfg.layout.pad_main as f64,
        pad_cross: cfg.layout.pad_cross as f64,
        dot_band: 6.0,
        influence_radius_tiles: cfg.physics.influence_radius_tiles,
        magnification_enabled: cfg.physics.magnification && !cfg.accessibility.reduce_motion,
        kernel,
        bounce_amplitude: 28.0_f64.min(max_headroom),
        max_headroom,
    }
}

fn reveal_omega_from_duration(duration_ms: u32) -> f64 {
    if duration_ms == 0 {
        return 100.0;
    }
    (5.32 / (duration_ms as f64 / 1000.0)).clamp(6.0, 45.0)
}

fn build_surface_layout(
    edge: DockEdge,
    cfg: &DockConfig,
    tile_count: usize,
    divider_count: usize,
) -> SurfaceLayout {
    let capacity_slots = tile_count.max(8).div_ceil(4) * 4;
    let mut layout = SurfaceLayout::from_params(
        edge,
        capacity_slots,
        cfg.layout.tile_size as f32,
        cfg.physics.large_size as f32,
        cfg.layout.gap as f32,
        cfg.layout.pad_main as f32,
        cfg.layout.pad_cross as f32,
        cfg.physics.influence_radius_tiles as f32,
        cfg.physics.magnification && !cfg.accessibility.reduce_motion,
    );
    let extra = (divider_count as f32 * DIVIDER_EXTRA_GAP).ceil() as i32;
    if edge.is_horizontal() {
        layout.logical_w += extra;
    } else {
        layout.logical_h += extra;
    }
    layout
}

fn resolve_tint_rgb(cfg: &DockConfig, matugen_rgb: Option<[f32; 3]>) -> [f32; 3] {
    if let Some(hex) = cfg.icons.tint_hex.as_deref()
        && let Some(rgb) = parse_hex_rgb(hex)
    {
        return rgb;
    }
    if cfg.icons.sync_matugen
        && let Some(rgb) = matugen_rgb
    {
        return rgb;
    }
    DEFAULT_TINT_RGB
}

fn key_and_entry_from_match(app_id: &str, res: MatchResult) -> (String, Option<DesktopEntry>) {
    match res {
        MatchResult::Matched { entry, .. } => (entry.desktop_id.to_ascii_lowercase(), Some(entry)),
        MatchResult::Fallback(_) => {
            let trimmed = app_id.trim().to_ascii_lowercase();
            (format!("monogram:{trimmed}"), None)
        }
    }
}

fn icon_key_for(key: &str, icon_name: Option<&str>, entry: Option<&DesktopEntry>) -> String {
    if let Some(name) = icon_name
        && !name.trim().is_empty()
    {
        return format!("icon:{name}");
    }
    if entry.is_some() {
        format!("desktop:{key}")
    } else {
        format!("mono:{key}")
    }
}

fn normalize_badge_key(raw_desktop_id: &str, matcher: &AppMatcher) -> String {
    let trimmed = raw_desktop_id.trim();
    let stripped = trimmed
        .strip_suffix(".desktop")
        .or_else(|| trimmed.strip_suffix(".DESKTOP"))
        .unwrap_or(trimmed);
    match matcher.resolve(stripped, None) {
        MatchResult::Matched { entry, .. } => entry.desktop_id.to_ascii_lowercase(),
        MatchResult::Fallback(_) => stripped.to_ascii_lowercase(),
    }
}

fn edge_anchor(edge: DockEdge) -> zwlr_layer_surface_v1::Anchor {
    match edge {
        DockEdge::Bottom => zwlr_layer_surface_v1::Anchor::Bottom,
        DockEdge::Top => zwlr_layer_surface_v1::Anchor::Top,
        DockEdge::Left => zwlr_layer_surface_v1::Anchor::Left,
        DockEdge::Right => zwlr_layer_surface_v1::Anchor::Right,
    }
}

fn create_nonblocking_pipe() -> io::Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0i32; 2];
    // SAFETY: pipe2 initializes two valid fds on success.
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: fds[0] and fds[1] are newly created owned fds.
    Ok(unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) })
}

struct DockState {
    cli: DockRunConfig,
    config_mgr: ConfigManager,
    matugen_rgb: Option<[f32; 3]>,
    sounds: SoundEngine,
    matcher: AppMatcher,
    hypr_client: Option<HyprlandClient>,
    tracker: WindowTracker,
    trash: TrashDir,
    trash_count: usize,
    glass_tier: GlassTier,
    capture_caps: PreviewCaptureCaps,

    edge: DockEdge,
    material: GlassMaterial,
    icon_style: IconStyle,
    appearance: ThemeAppearance,
    tint_rgb: [f32; 3],

    layout: SurfaceLayout,
    physics: DockPhysicsEngine,
    items: Vec<TileItem>,
    dividers: Vec<DividerSpan>,
    divider_pods: Vec<RenderDividerPod>,
    tile_pods: Vec<RenderTilePod>,
    recent_closed: Vec<(String, String, Option<DesktopEntry>)>,
    minimized_order: Vec<String>,
    thumb_generations: HashMap<String, u64>,
    next_thumb_gen: u64,
    last_written_rects: Vec<(String, i32, i32, i32, i32)>,

    pressed_slot: Option<usize>,
    hovered_slot: Option<usize>,
    hovered_divider: Option<usize>,
    pending_drag: Option<PendingDrag>,
    active_drag: Option<ActiveDrag>,
    slide_springs: HashMap<String, CriticallyDampedSpring>,
    pending_slide_prev: HashMap<String, f32>,
    draw_pods: Vec<RenderTilePod>,
    last_pointer_serial: u32,
    alt_held: bool,
    ctrl_held: bool,

    poof_active: bool,
    poof_x: f32,
    poof_y: f32,
    poof_progress: f32,

    badge_states: HashMap<String, LauncherBadgeState>,
    launching_keys: HashMap<String, Instant>,
    window_key_cache: HashMap<String, CachedWindowMatch>,
    atlas_slots: HashMap<String, u32>,
    next_atlas_slot: u32,
    atlas_slot_px: i32,
    atlas_max_slots: usize,

    scale_120: u32,
    configured: bool,
    closed: bool,
    running: bool,

    pointer_inside: bool,
    pointer_on_popup: bool,
    pointer_x: f64,
    pointer_y: f64,
    fullscreen_active: bool,
    target_revealed: bool,
    reveal_spring: CriticallyDampedSpring,

    frame_pending: bool,
    dirty: bool,
    surface_needs_resize: bool,
    last_tick: Instant,
    last_input_region: Option<RectI32>,
    last_blur_region: Option<RectI32>,
    last_exclusive_zone: Option<i32>,

    reveal_timer: Option<RegistrationToken>,
    hide_timer: Option<RegistrationToken>,
    pending_reveal_timer: bool,
    pending_hide_timer: bool,
    cancel_timers: bool,

    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    xdg_wm_base: Option<xdg_wm_base::XdgWmBase>,
    seat: Option<wl_seat::WlSeat>,
    cursor_shape_mgr: Option<wp_cursor_shape_manager_v1::WpCursorShapeManagerV1>,
    cursor_shape_dev: Option<wp_cursor_shape_device_v1::WpCursorShapeDeviceV1>,
    surface: Option<wl_surface::WlSurface>,
    layer_surface: Option<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1>,
    viewport: Option<wp_viewport::WpViewport>,
    bg_effect_mgr: Option<ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1>,
    bg_effect: Option<ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    data_device: Option<wl_data_device::WlDataDevice>,
    frame_cb: Option<wl_callback::WlCallback>,
    renderer: Option<UniquePtr<DockRenderer>>,

    popup: Option<ActivePopup>,
    pending_popup_open: Option<(PopupMode, i32, i32, f32, f32, PopupPaintPod, Vec<PopupRow>, Vec<u8>)>,
    close_popup_requested: bool,

    dnd_offers: HashMap<wayland_client::backend::ObjectId, DndOfferMeta>,
    active_dnd_offer: Option<wayland_client::backend::ObjectId>,
    dnd_x: f64,
    dnd_y: f64,
    pending_dnd_reads: Vec<PendingDndRead>,

    has_fractional_scale: bool,
    has_viewporter: bool,
    has_bg_effect: bool,

    cfg_rx: Option<mpsc::Receiver<ConfigEvent>>,
    dbus_rx: Option<mpsc::Receiver<DbusEvent>>,
    trash_dirty_flag: Arc<std::sync::atomic::AtomicBool>,
    ctl_server: Option<CtlServer>,
    qh: Option<QueueHandle<Self>>,
}

impl DockState {
    fn new(
        cli: DockRunConfig,
        config_mgr: ConfigManager,
        matugen_rgb: Option<[f32; 3]>,
        index: DesktopIndex,
        hypr_client: Option<HyprlandClient>,
        tracker: WindowTracker,
        trash: TrashDir,
        trash_dirty_flag: Arc<std::sync::atomic::AtomicBool>,
    ) -> Self {
        let cfg = config_mgr.config().clone();
        let edge = cli
            .edge
            .unwrap_or_else(|| config_edge_to_dock(cfg.layout.edge));
        let material = cli
            .material
            .unwrap_or_else(|| config_material_to_ffi(cfg.glass.material));
        let appearance = ThemeAppearance::Dark;
        let icon_style = resolve_icon_style(cfg.icons.style, appearance, cli.icon_style);
        let tint_rgb = resolve_tint_rgb(&cfg, matugen_rgb);
        let matcher = AppMatcher::new(index, cfg.app_overrides.clone());
        let physics_cfg = build_physics_config(&cfg);
        let omega = reveal_omega_from_duration(cfg.autohide.duration_ms);
        let trash_count = trash.item_count();

        let mut state = Self {
            cli,
            config_mgr,
            matugen_rgb,
            sounds: SoundEngine::with_default_cache(),
            matcher,
            hypr_client,
            tracker,
            trash,
            trash_count,
            glass_tier: GlassTier::Tier2NativeBlur,
            capture_caps: PreviewCaptureCaps::default(),
            edge,
            material,
            icon_style,
            appearance,
            tint_rgb,
            layout: build_surface_layout(edge, &cfg, 8, 1),
            physics: DockPhysicsEngine::new(physics_cfg, 0),
            items: Vec::new(),
            dividers: Vec::new(),
            divider_pods: Vec::with_capacity(4),
            tile_pods: Vec::with_capacity(24),
            recent_closed: Vec::new(),
            minimized_order: Vec::new(),
            thumb_generations: HashMap::new(),
            next_thumb_gen: 1,
            last_written_rects: Vec::new(),
            pressed_slot: None,
            hovered_slot: None,
            hovered_divider: None,
            pending_drag: None,
            active_drag: None,
            slide_springs: HashMap::new(),
            pending_slide_prev: HashMap::new(),
            draw_pods: Vec::with_capacity(24),
            last_pointer_serial: 0,
            alt_held: false,
            ctrl_held: false,
            poof_active: false,
            poof_x: 0.0,
            poof_y: 0.0,
            poof_progress: 0.0,
            badge_states: HashMap::new(),
            launching_keys: HashMap::new(),
            window_key_cache: HashMap::new(),
            atlas_slots: HashMap::new(),
            next_atlas_slot: 0,
            atlas_slot_px: 0,
            atlas_max_slots: 0,
            scale_120: 120,
            configured: false,
            closed: false,
            running: true,
            pointer_inside: false,
            pointer_on_popup: false,
            pointer_x: 0.0,
            pointer_y: 0.0,
            fullscreen_active: false,
            target_revealed: false,
            reveal_spring: CriticallyDampedSpring::new(0.0, omega, 0.002),
            frame_pending: false,
            dirty: true,
            surface_needs_resize: false,
            last_tick: Instant::now(),
            last_input_region: None,
            last_blur_region: None,
            last_exclusive_zone: None,
            reveal_timer: None,
            hide_timer: None,
            pending_reveal_timer: false,
            pending_hide_timer: false,
            cancel_timers: false,
            compositor: None,
            shm: None,
            xdg_wm_base: None,
            seat: None,
            cursor_shape_mgr: None,
            cursor_shape_dev: None,
            surface: None,
            layer_surface: None,
            viewport: None,
            bg_effect_mgr: None,
            bg_effect: None,
            pointer: None,
            keyboard: None,
            data_device: None,
            frame_cb: None,
            renderer: None,
            popup: None,
            pending_popup_open: None,
            close_popup_requested: false,
            dnd_offers: HashMap::new(),
            active_dnd_offer: None,
            dnd_x: 0.0,
            dnd_y: 0.0,
            pending_dnd_reads: Vec::new(),
            has_fractional_scale: false,
            has_viewporter: false,
            has_bg_effect: false,
            cfg_rx: None,
            dbus_rx: None,
            trash_dirty_flag,
            ctl_server: None,
            qh: None,
        };

        state.fullscreen_active = state.tracker.is_fullscreen();
        state.sync_items();
        state.layout = build_surface_layout(
            state.edge,
            state.config_mgr.config(),
            state.items.len(),
            state.dividers.len(),
        );
        let start_revealed = state.should_stay_open() || state.cli.reveal_on_start;
        let hidden_by_fs = state.is_hidden_by_fullscreen();
        let initial_reveal = if !hidden_by_fs && start_revealed {
            1.0
        } else {
            0.0
        };
        state.target_revealed = !hidden_by_fs && start_revealed;
        state.reveal_spring.snap(initial_reveal);
        state
    }

    fn is_hidden_by_fullscreen(&self) -> bool {
        self.fullscreen_active && self.config_mgr.config().autohide.hide_in_fullscreen
    }

    fn is_already_fullscreen_cleared(&self) -> bool {
        self.is_hidden_by_fullscreen()
            && !self.target_revealed
            && self.reveal_spring.value() <= 0.001
            && self.last_input_region == Some(RectI32::EMPTY)
            && (!self.has_bg_effect || self.last_blur_region == Some(RectI32::EMPTY))
    }

    fn reserves_exclusive_zone(&self) -> bool {
        self.cli.always_visible || self.config_mgr.config().autohide.mode == AutohideMode::Off
    }

    fn should_stay_open(&self) -> bool {
        if self.is_hidden_by_fullscreen() {
            return false;
        }
        if self.cli.always_visible || self.popup_is_grabbing() || self.active_drag.is_some() {
            return true;
        }
        match self.config_mgr.config().autohide.mode {
            AutohideMode::Off => true,
            AutohideMode::Always => false,
            AutohideMode::DodgeActive => {
                let Some(focused) = self.tracker.focused_client() else {
                    return true;
                };
                if focused.is_minimized() || !focused.mapped {
                    return true;
                }
                match self.tracker.active_workspace() {
                    Some(ws) => focused.workspace_name != ws,
                    None => false,
                }
            }
            AutohideMode::DodgeAny => {
                let Some(ws) = self.tracker.active_workspace() else {
                    return self.tracker.clients().all(|c| c.is_minimized() || !c.mapped);
                };
                !self
                    .tracker
                    .clients()
                    .any(|c| c.mapped && !c.is_minimized() && c.workspace_name == ws)
            }
        }
    }

    fn popup_is_grabbing(&self) -> bool {
        matches!(
            self.popup.as_ref().map(|p| &p.mode),
            Some(PopupMode::Menu | PopupMode::StackPopover { .. } | PopupMode::WindowPreview)
        )
    }

    fn update_cursor_shape(&self, shape: wp_cursor_shape_device_v1::Shape) {
        if let Some(dev) = self.cursor_shape_dev.as_ref() {
            dev.set_shape(self.last_pointer_serial, shape);
        }
    }

    fn resolve_pinned_entries(&self) -> Vec<(String, String, Option<DesktopEntry>)> {
        let cfg = self.config_mgr.config();
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();

        if !cfg.pinned_apps.is_empty() {
            for item in &cfg.pinned_apps {
                if item.kind != PinnedItemKind::App {
                    continue;
                }
                let Some(raw_id) = item.desktop_id.as_deref() else {
                    continue;
                };
                let res = self.matcher.resolve(raw_id, None);
                let (key, entry) = key_and_entry_from_match(raw_id, res);
                if seen.insert(key.clone()) {
                    out.push((key, raw_id.to_string(), entry));
                }
            }
            return out;
        }

        for candidate in DEFAULT_PINNED_CANDIDATES {
            if out.len() >= 7 {
                break;
            }
            let res = self.matcher.resolve(candidate, None);
            if let MatchResult::Matched { entry, .. } = res {
                let key = entry.desktop_id.to_ascii_lowercase();
                if seen.insert(key.clone()) {
                    out.push((key, entry.desktop_id.clone(), Some(entry)));
                }
            }
        }

        if out.len() < 4 {
            for entry in self.matcher.index().visible_entries() {
                if out.len() >= 6 {
                    break;
                }
                let key = entry.desktop_id.to_ascii_lowercase();
                if seen.insert(key.clone()) {
                    out.push((key, entry.desktop_id.clone(), Some(entry.clone())));
                }
            }
        }

        out
    }

    fn resolve_client_cached(
        &mut self,
        c: &HyprClientInfo,
    ) -> (String, String, Option<DesktopEntry>) {
        let class = if !c.class.trim().is_empty() {
            c.class.trim()
        } else {
            c.initial_class.trim()
        };
        let pid = c.positive_pid();
        if let Some(cached) = self.window_key_cache.get(&c.address)
            && cached.class == class
            && cached.pid == pid
        {
            return (cached.key.clone(), cached.app_id.clone(), cached.entry.clone());
        }

        let res = self.matcher.resolve(class, pid);
        let (key, entry) = key_and_entry_from_match(class, res);
        let app_id = class.to_string();
        self.window_key_cache.insert(
            c.address.clone(),
            CachedWindowMatch {
                class: app_id.clone(),
                pid,
                key: key.clone(),
                app_id: app_id.clone(),
                entry: entry.clone(),
            },
        );
        (key, app_id, entry)
    }

    fn sync_items(&mut self) {
        let pinned = self.resolve_pinned_entries();
        let cfg = self.config_mgr.config().clone();
        let focused_addr = self.tracker.focused_address().map(str::to_owned);

        let live_clients: Vec<HyprClientInfo> = self.tracker.clients().cloned().collect();
        let live_addrs: HashSet<&str> = live_clients.iter().map(|c| c.address.as_str()).collect();
        self.window_key_cache
            .retain(|addr, _| live_addrs.contains(addr.as_str()));
        self.minimized_order
            .retain(|addr| live_addrs.contains(addr.as_str()));

        let mut live_by_key: HashMap<String, LiveAgg> = HashMap::new();
        let mut live_order: Vec<String> = Vec::new();
        let mut minimized_tiles: Vec<(HyprClientInfo, Option<DesktopEntry>)> = Vec::new();
        let mut active_minimized_addrs: HashSet<String> = HashSet::new();

        for c in &live_clients {
            if !c.mapped {
                continue;
            }
            let (key, app_id, entry) = self.resolve_client_cached(c);
            let is_urgent = self.tracker.is_urgent(&c.address);
            let is_focused = focused_addr.as_deref() == Some(c.address.as_str());
            let agg = live_by_key.entry(key.clone()).or_insert_with(|| {
                live_order.push(key.clone());
                LiveAgg {
                    app_id: app_id.clone(),
                    entry: entry.clone(),
                    ..LiveAgg::default()
                }
            });
            if agg.entry.is_none() && entry.is_some() {
                agg.entry = entry.clone();
            }
            if is_focused {
                agg.focused = true;
            }
            if is_urgent {
                agg.urgent = true;
            }
            if c.is_minimized() {
                agg.minimized_windows.push(c.address.clone());
                active_minimized_addrs.insert(c.address.clone());
                if !self.minimized_order.contains(&c.address) {
                    self.minimized_order.push(c.address.clone());
                }
                if !cfg.minimize.into_app_icon {
                    minimized_tiles.push((c.clone(), entry));
                }
            } else {
                agg.windows.push(c.address.clone());
                self.minimized_order.retain(|a| a != &c.address);
            }
        }

        // Clean up cached thumbnails for windows that were restored or closed.
        let stale_thumbs: Vec<String> = self
            .thumb_generations
            .keys()
            .filter(|addr| !active_minimized_addrs.contains(*addr))
            .cloned()
            .collect();
        for addr in stale_thumbs {
            self.thumb_generations.remove(&addr);
            remove_thumbnail(&addr);
        }

        // Clear launching state immediately once a matching window is running,
        // or after a 5 s safety timeout so an app can never bounce forever.
        let now = Instant::now();
        self.launching_keys.retain(|k, started| {
            let became_running = live_by_key.contains_key(k)
                || self.items.iter().any(|it| &it.key == k && it.is_running);
            let timed_out = now.duration_since(*started) > Duration::from_secs(5);
            !became_running && !timed_out
        });

        let old_keys: Vec<String> = self.items.iter().map(|i| i.key.clone()).collect();
        let mut next_items: Vec<TileItem> = Vec::with_capacity(pinned.len() + live_order.len() + 6);
        let mut seen = HashSet::new();

        for (key, app_id, entry) in pinned {
            let agg = live_by_key.remove(&key);
            let is_running = agg.is_some();
            let launching = self.launching_keys.contains_key(&key);
            if cfg.zones.running_only && !is_running && !launching {
                continue;
            }
            seen.insert(key.clone());
            self.recent_closed.retain(|(rk, _, _)| rk != &key);
            next_items.push(self.build_app_tile(key, app_id, entry, true, TileZone::Apps, agg));
        }

        for key in live_order {
            if seen.contains(&key) {
                continue;
            }
            if let Some(agg) = live_by_key.remove(&key) {
                let app_id = agg.app_id.clone();
                let entry = agg.entry.clone();
                seen.insert(key.clone());
                self.recent_closed.retain(|(rk, _, _)| rk != &key);
                next_items.push(self.build_app_tile(key, app_id, entry, false, TileZone::Apps, Some(agg)));
            }
        }

        // Zone boundary: Divider 1 separates Apps from Recents (or RightUtility).
        let div1_boundary = next_items.len();

        // Optional Recents zone (recently closed unpinned apps, capped by max_recents).
        let mut has_recents = false;
        if cfg.zones.show_recents && !cfg.zones.running_only && cfg.zones.max_recents > 0 {
            let mut added = 0usize;
            for (rkey, rapp_id, rentry) in &self.recent_closed {
                if added >= cfg.zones.max_recents || seen.contains(rkey) {
                    continue;
                }
                seen.insert(rkey.clone());
                next_items.push(self.build_app_tile(
                    rkey.clone(),
                    rapp_id.clone(),
                    rentry.clone(),
                    false,
                    TileZone::Recents,
                    None,
                ));
                has_recents = true;
                added += 1;
            }
        }

        // Zone boundary: Divider 2 separates Recents from Stacks/Minimized/Trash.
        let div2_boundary = next_items.len();

        // Stacks tiles.
        for (idx, stack) in cfg.stacks.iter().enumerate() {
            let expanded = stack.expanded_path();
            let name = expanded
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Stack")
                .to_string();
            let key = format!("__stack__:{idx}:{}", stack.path);
            let icon_key = "__builtin__:stack".to_string();
            let atlas_slot = self.atlas_slots.get(&icon_key).copied().unwrap_or(0);
            next_items.push(TileItem {
                key,
                app_id: name.clone(),
                display_name: name,
                kind: TileKind::Stack(idx),
                zone: TileZone::RightUtility,
                entry: None,
                icon_name: None,
                icon_key,
                atlas_slot,
                pinned: false,
                is_running: false,
                is_focused: false,
                is_minimized: false,
                is_urgent: false,
                launching: false,
                badge_count: 0,
                badge_visible: false,
                progress: 0.0,
                progress_visible: false,
                windows: Vec::new(),
                minimized_windows: Vec::new(),
            });
        }

        // Individual minimized window tiles when minimize.into_app_icon == false.
        for (mc, parent_entry) in minimized_tiles {
            let title = if mc.title.trim().is_empty() {
                mc.class.clone()
            } else {
                mc.title.clone()
            };
            let thumb_gen = *self.thumb_generations.entry(mc.address.clone()).or_insert_with(|| {
                let g = self.next_thumb_gen;
                self.next_thumb_gen = self.next_thumb_gen.wrapping_add(1).max(1);
                g
            });
            let key = format!("__minimized__:{}", mc.address);
            let icon_key = format!("__minimized__:{}:{thumb_gen}", mc.address);
            let icon_name = parent_entry.as_ref().and_then(|e| e.icon.clone());
            let atlas_slot = self.atlas_slots.get(&icon_key).copied().unwrap_or(0);
            next_items.push(TileItem {
                key,
                app_id: mc.class.clone(),
                display_name: title,
                kind: TileKind::MinimizedWindow(mc.address.clone()),
                zone: TileZone::RightUtility,
                entry: parent_entry,
                icon_name,
                icon_key,
                atlas_slot,
                pinned: false,
                is_running: false,
                is_focused: false,
                is_minimized: false,
                is_urgent: false,
                launching: false,
                badge_count: 0,
                badge_visible: false,
                progress: 0.0,
                progress_visible: false,
                windows: Vec::new(),
                minimized_windows: vec![mc.address],
            });
        }

        // Trash tile (always rightmost utility item).
        let trash_full = self.trash_count > 0;
        let trash_icon_key = if trash_full {
            "__builtin__:trash-full"
        } else {
            "__builtin__:trash-empty"
        }
        .to_string();
        let trash_slot = self.atlas_slots.get(&trash_icon_key).copied().unwrap_or(0);
        next_items.push(TileItem {
            key: "__trash__".to_string(),
            app_id: "Trash".to_string(),
            display_name: if trash_full {
                format!("Trash ({})", self.trash_count)
            } else {
                "Trash".to_string()
            },
            kind: TileKind::Trash,
            zone: TileZone::RightUtility,
            entry: None,
            icon_name: None,
            icon_key: trash_icon_key,
            atlas_slot: trash_slot,
            pinned: false,
            is_running: false,
            is_focused: false,
            is_minimized: false,
            is_urgent: false,
            launching: false,
            badge_count: 0,
            badge_visible: false,
            progress: 0.0,
            progress_visible: false,
            windows: Vec::new(),
            minimized_windows: Vec::new(),
        });

        // Cap visible tiles safely within atlas bounds (always preserving Trash at end).
        if next_items.len() > MAX_ATLAS_SLOTS {
            let trash_item = next_items.pop();
            next_items.truncate(MAX_ATLAS_SLOTS - 1);
            if let Some(t) = trash_item {
                next_items.push(t);
            }
        }

        let mut dividers = Vec::new();
        if div1_boundary > 0 && div1_boundary < next_items.len() {
            dividers.push(DividerSpan {
                zone_boundary_slot: div1_boundary,
                resizable: true,
                rect: RectI32::EMPTY,
            });
        }
        if has_recents && div2_boundary > div1_boundary && div2_boundary < next_items.len() {
            dividers.push(DividerSpan {
                zone_boundary_slot: div2_boundary,
                resizable: false,
                rect: RectI32::EMPTY,
            });
        }
        self.dividers = dividers;

        let new_keys: Vec<String> = next_items.iter().map(|i| i.key.clone()).collect();
        self.items = next_items;

        if new_keys != old_keys {
            if self.items.len() != old_keys.len() {
                let prev_alpha = self.physics.hover_alpha();
                let prev_ptr = self.physics.pointer_resting();
                let phys_cfg = build_physics_config(self.config_mgr.config());
                self.physics = DockPhysicsEngine::new(phys_cfg, self.items.len());
                if prev_alpha > 0.001 && self.pointer_inside {
                    self.physics.set_pointer_resting(prev_ptr);
                }
                self.maybe_update_surface_layout();
            }
        }
        for (idx, item) in self.items.iter().enumerate() {
            if (item.launching || (item.is_urgent && !item.is_focused))
                && !self.config_mgr.config().accessibility.reduce_motion
                && !self.is_hidden_by_fullscreen()
            {
                self.physics.start_bounce(idx);
            } else {
                self.physics.stop_bounce(idx);
            }
        }

        if !self.is_already_fullscreen_cleared() {
            self.dirty = true;
        }
    }

    fn build_app_tile(
        &self,
        key: String,
        app_id: String,
        entry: Option<DesktopEntry>,
        pinned: bool,
        zone: TileZone,
        agg: Option<LiveAgg>,
    ) -> TileItem {
        let (is_running, is_focused, agg_urgent, windows, minimized_windows, fallback_entry) =
            match agg {
                Some(a) => (
                    true,
                    a.focused,
                    a.urgent,
                    a.windows,
                    a.minimized_windows,
                    a.entry,
                ),
                None => (false, false, false, Vec::new(), Vec::new(), None),
            };
        let entry = entry.or(fallback_entry);
        let display_name = entry
            .as_ref()
            .map(|e| e.name.clone())
            .unwrap_or_else(|| app_id.clone());
        let icon_name = entry.as_ref().and_then(|e| e.icon.clone());
        let icon_key = icon_key_for(&key, icon_name.as_deref(), entry.as_ref());
        let atlas_slot = self.atlas_slots.get(&icon_key).copied().unwrap_or(0);
        let is_minimized = is_running && windows.is_empty() && !minimized_windows.is_empty();
        let badge = self.badge_states.get(&key);
        let is_urgent = agg_urgent || badge.is_some_and(|b| b.urgent);

        TileItem {
            launching: self.launching_keys.contains_key(&key),
            badge_count: badge.map_or(0, |b| b.count),
            badge_visible: badge.is_some_and(|b| b.count_visible),
            progress: badge.map_or(0.0, |b| b.progress),
            progress_visible: badge.is_some_and(|b| b.progress_visible),
            key,
            app_id,
            display_name,
            kind: TileKind::App,
            zone,
            entry,
            icon_name,
            icon_key,
            atlas_slot,
            pinned,
            is_running,
            is_focused,
            is_minimized,
            is_urgent,
            windows,
            minimized_windows,
        }
    }

    fn maybe_update_surface_layout(&mut self) {
        let desired = build_surface_layout(
            self.edge,
            self.config_mgr.config(),
            self.items.len(),
            self.dividers.len(),
        );
        let size_changed = desired.logical_w != self.layout.logical_w
            || desired.logical_h != self.layout.logical_h
            || desired.edge != self.layout.edge;
        self.layout = desired;
        let exclusive = if self.reserves_exclusive_zone() {
            (self.layout.resting_capsule_thick + self.layout.edge_margin) as i32
        } else {
            0
        };
        let exclusive_changed = self.last_exclusive_zone != Some(exclusive);
        if size_changed || exclusive_changed {
            if size_changed {
                self.surface_needs_resize = true;
                self.last_input_region = None;
                self.last_blur_region = None;
            }
            if let Some(ls) = self.layer_surface.as_ref() {
                if size_changed {
                    ls.set_anchor(edge_anchor(self.edge));
                    ls.set_size(self.layout.logical_w as u32, self.layout.logical_h as u32);
                }
                if exclusive_changed {
                    ls.set_exclusive_zone(exclusive);
                    self.last_exclusive_zone = Some(exclusive);
                }
            }
            if let Some(s) = self.surface.as_ref() {
                if size_changed {
                    self.apply_viewport_destination();
                }
                s.commit();
            }
        }
    }

    fn ensure_icon_atlas(&mut self) {
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        let dpr = (self.scale_120 as f64) / 120.0;
        let pcfg = self.physics.config();
        let slot_px = ((pcfg.tile_size * pcfg.max_scale() * dpr).ceil() as i32).clamp(32, 256);
        let needed_slots = self
            .items
            .iter()
            .map(|i| i.icon_key.as_str())
            .collect::<HashSet<_>>()
            .len()
            .max(16)
            .min(MAX_ATLAS_SLOTS);
        let target_max_slots = needed_slots.next_power_of_two().min(MAX_ATLAS_SLOTS);

        let reallocate = self.atlas_slot_px != slot_px
            || self.atlas_max_slots < target_max_slots
            || (self.next_atlas_slot as usize >= self.atlas_max_slots
                && self
                    .items
                    .iter()
                    .any(|i| !self.atlas_slots.contains_key(&i.icon_key)));

        if reallocate {
            let alloc_slots = target_max_slots.max(self.atlas_max_slots).min(MAX_ATLAS_SLOTS);
            if !renderer.pin_mut().init_icon_atlas(slot_px, alloc_slots as i32) {
                eprintln!("init_icon_atlas failed: {}", renderer.last_error());
                return;
            }
            self.atlas_slot_px = slot_px;
            self.atlas_max_slots = alloc_slots;
            self.atlas_slots.clear();
            self.next_atlas_slot = 0;
        }

        let decode_px = slot_px.max(96) as u32;
        for item in &mut self.items {
            if let Some(&slot) = self.atlas_slots.get(&item.icon_key) {
                item.atlas_slot = slot;
                continue;
            }
            if self.next_atlas_slot as usize >= self.atlas_max_slots {
                item.atlas_slot = 0;
                continue;
            }
            let slot = self.next_atlas_slot;
            let (pixels, w, h) = match item.icon_key.as_str() {
                "__builtin__:trash-empty" => (generate_trash_icon_rgba8(false, 128), 128, 128),
                "__builtin__:trash-full" => (generate_trash_icon_rgba8(true, 128), 128, 128),
                "__builtin__:stack" => (generate_stack_icon_rgba8(128), 128, 128),
                ik if ik.starts_with("__minimized__:") => {
                    let addr = match item.kind {
                        TileKind::MinimizedWindow(ref a) => a.as_str(),
                        _ => "",
                    };
                    let app_icon =
                        resolve_and_decode_icon(item.icon_name.as_deref(), &item.app_id, decode_px);
                    let shot = load_thumbnail_rgba8(addr);
                    let shot_ref = shot
                        .as_ref()
                        .map(|(px, sw, sh)| (px.as_slice(), *sw, *sh));
                    let composed = composite_minimized_tile_rgba8(
                        decode_px as i32,
                        shot_ref,
                        &app_icon.pixels,
                        app_icon.width,
                        app_icon.height,
                    );
                    (composed, decode_px as i32, decode_px as i32)
                }
                _ => {
                    let decoded =
                        resolve_and_decode_icon(item.icon_name.as_deref(), &item.app_id, decode_px);
                    (decoded.pixels, decoded.width as i32, decoded.height as i32)
                }
            };
            if renderer
                .pin_mut()
                .upload_icon_rgba8(slot, w, h, &pixels)
            {
                self.atlas_slots.insert(item.icon_key.clone(), slot);
                item.atlas_slot = slot;
                self.next_atlas_slot += 1;
            } else {
                eprintln!(
                    "upload_icon_rgba8({slot}, '{}') failed: {}",
                    item.app_id,
                    renderer.last_error()
                );
            }
        }
    }

    fn main_axis_resting_coord(&self, sx: f64, sy: f64) -> f64 {
        if self.edge.is_horizontal() {
            sx - (self.layout.logical_w as f64 * 0.5)
        } else {
            sy - (self.layout.logical_h as f64 * 0.5)
        }
    }

    fn hit_test_tile(&self, sx: f64, sy: f64) -> Option<usize> {
        for (i, t) in self.tile_pods.iter().enumerate() {
            let x0 = t.x as f64;
            let y0 = (t.y - t.bounce_offset_y) as f64;
            let s = t.size as f64;
            if sx >= x0 && sx <= x0 + s && sy >= y0 && sy <= y0 + s {
                return Some(i);
            }
        }
        None
    }

    fn hit_test_divider(&self, sx: f64, sy: f64) -> Option<usize> {
        for (i, div) in self.dividers.iter().enumerate() {
            if !div.rect.is_empty() && div.rect.contains(sx, sy) {
                return Some(i);
            }
        }
        None
    }

    fn compute_dynamic_capsule_rect(
        &self,
        reveal: f32,
        cap_main_start: f32,
        snap_len: f32,
    ) -> (geometry::RectF32, RectI32) {
        let r = reveal.clamp(0.0, 1.0);
        let thick = self.layout.resting_capsule_thick;
        let travel = thick + self.layout.edge_margin + 6.0;
        let offset = (1.0 - r) * travel;
        let cap_f = match self.edge {
            DockEdge::Bottom => geometry::RectF32 {
                x: cap_main_start,
                y: self.layout.logical_h as f32 - self.layout.edge_margin - thick + offset,
                w: snap_len,
                h: thick,
            },
            DockEdge::Top => geometry::RectF32 {
                x: cap_main_start,
                y: self.layout.edge_margin - offset,
                w: snap_len,
                h: thick,
            },
            DockEdge::Left => geometry::RectF32 {
                x: self.layout.edge_margin - offset,
                y: cap_main_start,
                w: thick,
                h: snap_len,
            },
            DockEdge::Right => geometry::RectF32 {
                x: self.layout.logical_w as f32 - self.layout.edge_margin - thick + offset,
                y: cap_main_start,
                w: thick,
                h: snap_len,
            },
        };
        let x0 = cap_f.x.round().max(0.0) as i32;
        let y0 = cap_f.y.round().max(0.0) as i32;
        let x1 = (cap_f.x + cap_f.w).round().min(self.layout.logical_w as f32) as i32;
        let y1 = (cap_f.y + cap_f.h).round().min(self.layout.logical_h as f32) as i32;
        let cap_i = if x1 <= x0 || y1 <= y0 {
            RectI32::EMPTY
        } else {
            RectI32 {
                x: x0,
                y: y0,
                w: x1 - x0,
                h: y1 - y0,
            }
        };
        (cap_f, cap_i)
    }

    fn apply_input_and_blur_regions(&mut self, qh: &QueueHandle<Self>, cap_i: RectI32) {
        let (Some(compositor), Some(surface)) = (self.compositor.as_ref(), self.surface.as_ref())
        else {
            return;
        };

        let hidden_by_fs = self.is_hidden_by_fullscreen();
        let reveal = self.reveal_spring.value() as f32;
        let desired_input = if hidden_by_fs {
            RectI32::EMPTY
        } else if self.target_revealed || reveal > 0.05 {
            if cap_i.is_empty() {
                self.layout.trigger_input_region()
            } else {
                match self.edge {
                    DockEdge::Bottom => RectI32 {
                        x: (cap_i.x - 10).max(0),
                        y: (cap_i.y - 24).max(0),
                        w: (cap_i.w + 20).min(self.layout.logical_w - (cap_i.x - 10).max(0)),
                        h: self.layout.logical_h - (cap_i.y - 24).max(0),
                    },
                    DockEdge::Top => RectI32 {
                        x: (cap_i.x - 10).max(0),
                        y: 0,
                        w: (cap_i.w + 20).min(self.layout.logical_w - (cap_i.x - 10).max(0)),
                        h: (cap_i.y + cap_i.h + 24).min(self.layout.logical_h),
                    },
                    DockEdge::Left => RectI32 {
                        x: 0,
                        y: (cap_i.y - 10).max(0),
                        w: (cap_i.x + cap_i.w + 24).min(self.layout.logical_w),
                        h: (cap_i.h + 20).min(self.layout.logical_h - (cap_i.y - 10).max(0)),
                    },
                    DockEdge::Right => RectI32 {
                        x: (cap_i.x - 24).max(0),
                        y: (cap_i.y - 10).max(0),
                        w: self.layout.logical_w - (cap_i.x - 24).max(0),
                        h: (cap_i.h + 20).min(self.layout.logical_h - (cap_i.y - 10).max(0)),
                    },
                }
            }
        } else {
            self.layout.trigger_input_region()
        };

        if self.last_input_region != Some(desired_input) {
            let region: wl_region::WlRegion = compositor.create_region(qh, ());
            if !desired_input.is_empty() {
                region.add(
                    desired_input.x,
                    desired_input.y,
                    desired_input.w,
                    desired_input.h,
                );
            }
            surface.set_input_region(Some(&region));
            region.destroy();
            self.last_input_region = Some(desired_input);
        }

        if let Some(bg) = self.bg_effect.as_ref() {
            let (_, cap_opacity) = SurfaceLayout::opacities(hidden_by_fs, reveal);
            let desired_blur = if hidden_by_fs || cap_opacity <= 0.05 {
                RectI32::EMPTY
            } else {
                cap_i
            };

            if self.last_blur_region != Some(desired_blur) {
                if desired_blur.is_empty() {
                    bg.set_blur_region(None);
                } else {
                    let region: wl_region::WlRegion = compositor.create_region(qh, ());
                    region.add(
                        desired_blur.x,
                        desired_blur.y,
                        desired_blur.w,
                        desired_blur.h,
                    );
                    bg.set_blur_region(Some(&region));
                    region.destroy();
                }
                self.last_blur_region = Some(desired_blur);
            }
        }
    }

    fn apply_viewport_destination(&self) {
        if let Some(vp) = self.viewport.as_ref() {
            vp.set_destination(self.layout.logical_w, self.layout.logical_h);
        }
    }

    fn set_target_revealed(&mut self, revealed: bool) {
        let hidden_by_fs = self.is_hidden_by_fullscreen();
        let desired = if hidden_by_fs {
            false
        } else if self.should_stay_open() {
            true
        } else {
            revealed
        };
        if desired != self.target_revealed {
            self.target_revealed = desired;
            let reduce_motion = self.config_mgr.config().accessibility.reduce_motion
                || self.config_mgr.config().autohide.duration_ms == 0;
            if reduce_motion {
                self.reveal_spring.snap(if desired { 1.0 } else { 0.0 });
            } else {
                self.reveal_spring
                    .set_target(if desired { 1.0 } else { 0.0 });
            }
            if !desired {
                self.physics.pointer_leave();
                self.close_popup_requested = true;
            }
            self.last_tick = Instant::now();
            self.dirty = true;
        }
    }

    fn update_visibility_policy(&mut self) {
        let hidden_by_fs = self.is_hidden_by_fullscreen();
        if hidden_by_fs {
            self.cancel_timers = true;
            self.target_revealed = false;
            self.reveal_spring.snap(0.0);
            self.physics.pointer_leave();
            self.close_popup_requested = true;
            if !self.is_already_fullscreen_cleared() {
                self.dirty = true;
            }
        } else if self.should_stay_open() {
            self.set_target_revealed(true);
        } else if !self.pointer_inside && !self.pointer_on_popup {
            self.set_target_revealed(false);
        }
    }

    fn snapshot_tile_positions_for_slide(&mut self) {
        if self.config_mgr.config().accessibility.reduce_motion {
            return;
        }
        for (i, pod) in self.tile_pods.iter().enumerate() {
            if let Some(item) = self.items.get(i) {
                let pos = if self.edge.is_horizontal() {
                    pod.x
                } else {
                    pod.y
                };
                self.pending_slide_prev.insert(item.key.clone(), pos);
            }
        }
    }

    fn seed_drag_release_slide(&mut self, key: &str, cur_x: f64, cur_y: f64) {
        if self.config_mgr.config().accessibility.reduce_motion {
            return;
        }
        if let Some((idx, _)) = self.items.iter().enumerate().find(|(_, it)| it.key == key)
            && let Some(pod) = self.tile_pods.get(idx)
        {
            let cur_pos = if self.edge.is_horizontal() {
                (cur_x as f32) - pod.size * 0.5
            } else {
                (cur_y as f32) - pod.size * 0.5
            };
            self.pending_slide_prev.insert(key.to_string(), cur_pos);
            self.dirty = true;
        }
    }

    fn trigger_poof(&mut self, x: f32, y: f32) {
        if self.config_mgr.config().accessibility.reduce_motion {
            return;
        }
        self.poof_active = true;
        self.poof_x = x;
        self.poof_y = y;
        self.poof_progress = 0.0;
        self.last_tick = Instant::now();
        self.dirty = true;
    }

    fn handle_tile_click(&mut self, slot: usize) {
        let Some(item) = self.items.get(slot).cloned() else {
            return;
        };
        let cfg = self.config_mgr.config().clone();
        let sounds_cfg = cfg.sounds.clone();

        match item.kind {
            TileKind::Trash => {
                let trash_uri = format!("file://{}", self.trash.files_dir.display());
                let _ = show_items_in_file_manager(&[trash_uri]);
                return;
            }
            TileKind::Stack(idx) => {
                if let Some(stack) = cfg.stacks.get(idx) {
                    let root = stack.expanded_path();
                    self.request_stack_popover(slot, root.clone(), root, stack.display_as, stack.view_as, stack.sort_by, 1.0);
                }
                return;
            }
            TileKind::MinimizedWindow(ref addr) => {
                if let Some(client) = self.hypr_client.as_ref() {
                    let target_ws = self
                        .tracker
                        .active_workspace()
                        .or_else(|| self.tracker.minimized_return_workspace(addr))
                        .unwrap_or("1");
                    if let Err(err) = client.restore_window(addr, target_ws) {
                        eprintln!("restore_window failed for {addr}: {err}");
                    } else {
                        remove_thumbnail(addr);
                        self.thumb_generations.remove(addr);
                        self.sounds.play(SoundEvent::Restore, &sounds_cfg);
                    }
                }
                return;
            }
            TileKind::App => {}
        }

        if item.is_running
            && let Some(client) = self.hypr_client.as_ref()
        {
            if let Some(live) = self.items.get_mut(slot) {
                live.is_urgent = false;
            }
            if let Some(badge) = self.badge_states.get_mut(&item.key) {
                badge.urgent = false;
            }
            self.physics.stop_bounce(slot);
            if !item.minimized_windows.is_empty() && item.windows.is_empty() {
                let addr = &item.minimized_windows[0];
                let target_ws = self
                    .tracker
                    .minimized_return_workspace(addr)
                    .or_else(|| self.tracker.active_workspace())
                    .unwrap_or("1");
                if let Err(err) = client.restore_window(addr, target_ws) {
                    eprintln!("restore_window failed for {addr}: {err}");
                } else {
                    self.sounds.play(SoundEvent::Restore, &sounds_cfg);
                }
                return;
            }
            if !item.windows.is_empty() {
                let focused = self.tracker.focused_address();
                let target_addr = if item.windows.len() > 1
                    && let Some(pos) = item
                        .windows
                        .iter()
                        .position(|w| Some(w.as_str()) == focused)
                {
                    &item.windows[(pos + 1) % item.windows.len()]
                } else {
                    &item.windows[0]
                };
                if let Err(err) = client.focus_window(target_addr) {
                    eprintln!("focus_window failed for {target_addr}: {err}");
                }
                return;
            }
        }

        if let Some(entry) = item.entry.as_ref() {
            let argv = entry.exec_argv();
            if !argv.is_empty() {
                if let Err(err) = spawn_detached(&argv, None) {
                    eprintln!("spawn_detached failed for '{}': {err}", item.app_id);
                } else if cfg.animations.launch_bounce && !cfg.accessibility.reduce_motion {
                    self.launching_keys.insert(item.key.clone(), Instant::now());
                    if let Some(live) = self.items.get_mut(slot) {
                        live.launching = true;
                    }
                    self.physics.start_bounce(slot);
                    self.last_tick = Instant::now();
                    self.dirty = true;
                }
                return;
            }
        }

        if cfg.animations.launch_bounce && !cfg.accessibility.reduce_motion {
            self.physics.start_bounce(slot);
            self.physics.stop_bounce(slot);
            self.last_tick = Instant::now();
            self.dirty = true;
        }
    }

    fn request_tooltip(&mut self, slot: usize, is_remove_tag: bool) {
        let Some(tile) = self.tile_pods.get(slot) else {
            return;
        };
        let label = if is_remove_tag {
            "Remove".to_string()
        } else if let Some(item) = self.items.get(slot) {
            item.display_name.clone()
        } else {
            return;
        };
        let cfg = self.config_mgr.config();
        let (lw, lh, spec) = build_tooltip_spec(
            &label,
            is_remove_tag,
            self.scale_120,
            self.appearance,
            self.edge as u8,
            cfg.accessibility.reduce_transparency,
            cfg.accessibility.increase_contrast,
        );
        let ax = (tile.x + tile.size * 0.5).round() as i32;
        let ay = (tile.y - tile.bounce_offset_y).round() as i32;
        let mode = if is_remove_tag {
            PopupMode::RemoveTag
        } else {
            PopupMode::Tooltip
        };
        self.pending_popup_open = Some((mode, ax, ay, lw, lh, spec, Vec::new(), Vec::new()));
    }

    fn request_context_menu(&mut self, slot: usize) {
        let Some(item) = self.items.get(slot).cloned() else {
            return;
        };
        let Some(tile) = self.tile_pods.get(slot) else {
            return;
        };
        let cfg = self.config_mgr.config().clone();
        let mut entries: Vec<(u8, String, String, bool, PopupRowAction)> = Vec::new();

        match item.kind {
            TileKind::Trash => {
                entries.push((0, "Open Trash".into(), "".into(), false, PopupRowAction::OpenTrash));
                if self.trash_count > 0 {
                    entries.push((1, "".into(), "".into(), false, PopupRowAction::None));
                    entries.push((0, "Empty Trash".into(), "".into(), false, PopupRowAction::EmptyTrash));
                }
            }
            TileKind::Stack(idx) => {
                let Some(stack) = cfg.stacks.get(idx) else {
                    return;
                };
                let sp = stack.expanded_path();
                entries.push((2, "Display as".into(), "".into(), false, PopupRowAction::None));
                entries.push((0, "Stack".into(), "".into(), stack.display_as == StackDisplayAs::Stack, PopupRowAction::SetStackDisplay(sp.clone(), StackDisplayAs::Stack)));
                entries.push((0, "Folder".into(), "".into(), stack.display_as == StackDisplayAs::Folder, PopupRowAction::SetStackDisplay(sp.clone(), StackDisplayAs::Folder)));
                entries.push((1, "".into(), "".into(), false, PopupRowAction::None));
                entries.push((2, "View content as".into(), "".into(), false, PopupRowAction::None));
                for (v, name) in [
                    (StackViewAs::Auto, "Automatic"),
                    (StackViewAs::Fan, "Fan"),
                    (StackViewAs::Grid, "Grid"),
                    (StackViewAs::List, "List"),
                ] {
                    entries.push((0, name.into(), "".into(), stack.view_as == v, PopupRowAction::SetStackView(sp.clone(), v)));
                }
                entries.push((1, "".into(), "".into(), false, PopupRowAction::None));
                entries.push((2, "Sort by".into(), "".into(), false, PopupRowAction::None));
                for (s, name) in [
                    (StackSortBy::Name, "Name"),
                    (StackSortBy::DateAdded, "Date Added"),
                    (StackSortBy::DateModified, "Date Modified"),
                    (StackSortBy::DateCreated, "Date Created"),
                    (StackSortBy::Kind, "Kind"),
                ] {
                    entries.push((0, name.into(), "".into(), stack.sort_by == s, PopupRowAction::SetStackSort(sp.clone(), s)));
                }
                entries.push((1, "".into(), "".into(), false, PopupRowAction::None));
                entries.push((0, "Open in Files".into(), "".into(), false, PopupRowAction::StackOpenInFiles(sp.clone())));
                entries.push((0, "Remove from Dock".into(), "".into(), false, PopupRowAction::RemoveStack(sp)));
            }
            TileKind::MinimizedWindow(ref addr) => {
                entries.push((0, "Restore Window".into(), "".into(), false, PopupRowAction::FocusWindow(addr.clone())));
                entries.push((1, "".into(), "".into(), false, PopupRowAction::None));
                entries.push((0, "Close Window".into(), "".into(), false, PopupRowAction::CloseWindow(addr.clone())));
            }
            TileKind::App => {
                let mut has_win = false;
                for addr in item.windows.iter().chain(item.minimized_windows.iter()) {
                    if let Some(c) = self.tracker.client(addr) {
                        let label = if c.title.trim().is_empty() {
                            item.display_name.clone()
                        } else {
                            middle_ellipsize(&c.title, 34)
                        };
                        let hint = if c.is_minimized() { "Hidden" } else { "" };
                        entries.push((
                            0,
                            label,
                            hint.into(),
                            self.tracker.focused_address() == Some(addr.as_str()),
                            PopupRowAction::FocusWindow(addr.clone()),
                        ));
                        has_win = true;
                    }
                }
                if has_win {
                    entries.push((1, "".into(), "".into(), false, PopupRowAction::None));
                }
                entries.push((2, "Options".into(), "".into(), false, PopupRowAction::None));
                let pinned = self.config_mgr.is_pinned(&item.key) || item.pinned;
                entries.push((
                    0,
                    if pinned { "Remove from Dock".into() } else { "Keep in Dock".into() },
                    "".into(),
                    false,
                    PopupRowAction::ToggleKeepInDock(item.key.clone()),
                ));
                let autostart = is_open_at_login(&item.key);
                entries.push((
                    0,
                    "Open at Login".into(),
                    "".into(),
                    autostart,
                    PopupRowAction::ToggleOpenAtLogin(item.key.clone()),
                ));
                if item.entry.is_some() {
                    entries.push((0, "Show in Files".into(), "".into(), false, PopupRowAction::ShowInFiles(item.key.clone())));
                }
                if item.is_running {
                    entries.push((1, "".into(), "".into(), false, PopupRowAction::None));
                    entries.push((0, "Show All Windows".into(), "".into(), false, PopupRowAction::ShowAllWindows(item.key.clone())));
                    entries.push((0, "Hide".into(), "".into(), false, PopupRowAction::HideApp(item.key.clone())));
                    let force = self.alt_held;
                    entries.push((
                        0,
                        if force { "Force Quit".into() } else { "Quit".into() },
                        if force { "Alt" } else { "" }.into(),
                        false,
                        PopupRowAction::QuitApp(item.key.clone(), force),
                    ));
                }
            }
        }

        let (lw, lh, rows) = layout_menu_rows(entries, 196.0);
        let scale = (self.scale_120 as f32) / 120.0;
        let spec = PopupPaintPod {
            width_px: (lw * scale).ceil().max(1.0) as i32,
            height_px: (lh * scale).ceil().max(1.0) as i32,
            logical_w: lw,
            logical_h: lh,
            scale,
            kind: 2,
            appearance: self.appearance.repr,
            edge: self.edge as u8,
            reduce_transparency: cfg.accessibility.reduce_transparency,
            increase_contrast: cfg.accessibility.increase_contrast,
            title: String::new(),
            preview_w: 0,
            preview_h: 0,
        };
        let ax = (tile.x + tile.size * 0.5).round() as i32;
        let ay = tile.y.round() as i32;
        self.pending_popup_open = Some((PopupMode::Menu, ax, ay, lw, lh, spec, rows, Vec::new()));
    }

    #[allow(clippy::too_many_arguments)]
    fn request_stack_popover(
        &mut self,
        slot: usize,
        root_path: PathBuf,
        current_path: PathBuf,
        display_as: StackDisplayAs,
        view_as: StackViewAs,
        sort_by: StackSortBy,
        zoom: f32,
    ) {
        let Some(tile) = self.tile_pods.get(slot) else {
            return;
        };
        let items = scan_stack_dir(&current_path, stack_sort_to_xdg(sort_by), 48).unwrap_or_default();
        let resolved_view = resolve_stack_view_mode(stack_view_to_xdg(view_as), items.len());
        let scale = (self.scale_120 as f32) / 120.0;
        let cfg = self.config_mgr.config();
        let z = zoom.clamp(0.75, 1.5);
        let title = current_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Stack")
            .to_string();

        let (kind, lw, lh, rows) = match resolved_view {
            StackViewMode::Grid => {
                let cols = 4usize;
                let cell_w = 88.0 * z;
                let cell_h = 84.0 * z;
                let pad = 12.0;
                let header_h = 30.0;
                let footer_h = 32.0;
                let rows_n = items.len().max(1).div_ceil(cols).min(5);
                let lw = cols as f32 * cell_w + pad * 2.0;
                let lh = header_h + rows_n as f32 * cell_h + footer_h + pad;
                let mut rows = Vec::new();
                if current_path != root_path {
                    rows.push(PopupRow {
                        pod: dock_render_ffi::PopupRowPod {
                            x: pad,
                            y: 6.0,
                            w: 72.0,
                            h: 22.0,
                            kind: 0,
                            hovered: false,
                            checked: false,
                            label: "< Back".into(),
                            hint: String::new(),
                        },
                        action: PopupRowAction::StackBack,
                    });
                }
                rows.push(PopupRow {
                    pod: dock_render_ffi::PopupRowPod {
                        x: if current_path != root_path { pad + 78.0 } else { pad },
                        y: 6.0,
                        w: lw - pad * 2.0 - if current_path != root_path { 78.0 } else { 0.0 },
                        h: 22.0,
                        kind: 2,
                        hovered: false,
                        checked: false,
                        label: middle_ellipsize(&title, 28),
                        hint: String::new(),
                    },
                    action: PopupRowAction::None,
                });
                for (i, si) in items.iter().take(cols * 5).enumerate() {
                    let r = i / cols;
                    let c = i % cols;
                    rows.push(PopupRow {
                        pod: dock_render_ffi::PopupRowPod {
                            x: pad + c as f32 * cell_w,
                            y: header_h + r as f32 * cell_h,
                            w: cell_w - 4.0,
                            h: cell_h - 4.0,
                            kind: if si.is_dir { 4 } else { 5 },
                            hovered: false,
                            checked: false,
                            label: middle_ellipsize(&si.display_name, 16),
                            hint: String::new(),
                        },
                        action: PopupRowAction::OpenStackPath(si.path.clone(), si.is_dir),
                    });
                }
                rows.push(PopupRow {
                    pod: dock_render_ffi::PopupRowPod {
                        x: pad,
                        y: lh - footer_h - 4.0,
                        w: lw - pad * 2.0,
                        h: 6.0,
                        kind: 1,
                        hovered: false,
                        checked: false,
                        label: String::new(),
                        hint: String::new(),
                    },
                    action: PopupRowAction::None,
                });
                rows.push(PopupRow {
                    pod: dock_render_ffi::PopupRowPod {
                        x: pad,
                        y: lh - footer_h + 4.0,
                        w: lw - pad * 2.0,
                        h: 24.0,
                        kind: 0,
                        hovered: false,
                        checked: true,
                        label: "Open in Files".into(),
                        hint: String::new(),
                    },
                    action: PopupRowAction::StackOpenInFiles(current_path.clone()),
                });
                (4u8, lw, lh, rows)
            }
            mode => {
                let mut entries: Vec<(u8, String, String, bool, PopupRowAction)> = Vec::new();
                if current_path != root_path {
                    entries.push((0, "< Back".into(), String::new(), false, PopupRowAction::StackBack));
                }
                entries.push((2, middle_ellipsize(&title, 28), String::new(), false, PopupRowAction::None));
                let cap = if mode == StackViewMode::Fan { 8 } else { 14 };
                if items.is_empty() {
                    entries.push((2, "(Empty Folder)".into(), String::new(), false, PopupRowAction::None));
                } else {
                    for si in items.iter().take(cap) {
                        entries.push((
                            if si.is_dir { 4 } else { 5 },
                            middle_ellipsize(&si.display_name, 26),
                            if si.is_dir { ">".into() } else { String::new() },
                            false,
                            PopupRowAction::OpenStackPath(si.path.clone(), si.is_dir),
                        ));
                    }
                }
                entries.push((1, String::new(), String::new(), false, PopupRowAction::None));
                entries.push((0, "Open in Files".into(), String::new(), false, PopupRowAction::StackOpenInFiles(current_path.clone())));
                let (lw, lh, rows) = layout_menu_rows(entries, 240.0 * z);
                (if mode == StackViewMode::Fan { 3u8 } else { 5u8 }, lw, lh, rows)
            }
        };

        let spec = PopupPaintPod {
            width_px: (lw * scale).ceil().max(1.0) as i32,
            height_px: (lh * scale).ceil().max(1.0) as i32,
            logical_w: lw,
            logical_h: lh,
            scale,
            kind,
            appearance: self.appearance.repr,
            edge: self.edge as u8,
            reduce_transparency: cfg.accessibility.reduce_transparency,
            increase_contrast: cfg.accessibility.increase_contrast,
            title,
            preview_w: 0,
            preview_h: 0,
        };
        let ax = (tile.x + tile.size * 0.5).round() as i32;
        let ay = tile.y.round() as i32;
        self.pending_popup_open = Some((
            PopupMode::StackPopover {
                root_path,
                current_path,
                display_as,
                view_as,
                sort_by,
                zoom: z,
            },
            ax,
            ay,
            lw,
            lh,
            spec,
            rows,
            Vec::new(),
        ));
    }

    fn execute_popup_action(&mut self, action: PopupRowAction) {
        let sounds_cfg = self.config_mgr.config().sounds.clone();
        match action {
            PopupRowAction::None => {}
            PopupRowAction::FocusWindow(addr) => {
                if let Some(client) = self.hypr_client.as_ref() {
                    if let Some(c) = self.tracker.client(&addr)
                        && c.is_minimized()
                    {
                        let target_ws = self
                            .tracker
                            .active_workspace()
                            .or_else(|| self.tracker.minimized_return_workspace(&addr))
                            .unwrap_or("1");
                        if client.restore_window(&addr, target_ws).is_ok() {
                            remove_thumbnail(&addr);
                            self.thumb_generations.remove(&addr);
                            self.sounds.play(SoundEvent::Restore, &sounds_cfg);
                        }
                    } else {
                        let _ = client.focus_window(&addr);
                    }
                }
                self.close_popup_requested = true;
            }
            PopupRowAction::CloseWindow(addr) => {
                if let Some(client) = self.hypr_client.as_ref() {
                    if let Err(err) = client.close_window(&addr) {
                        eprintln!("close_window failed for {addr}: {err}");
                    } else {
                        remove_thumbnail(&addr);
                        self.thumb_generations.remove(&addr);
                    }
                }
                self.close_popup_requested = true;
            }
            PopupRowAction::ToggleKeepInDock(key) => {
                if self.config_mgr.is_pinned(&key) {
                    self.config_mgr.unpin_app(&key);
                } else {
                    self.config_mgr.pin_app(&key);
                }
                let _ = self.config_mgr.save_atomic();
                self.sync_items();
                self.close_popup_requested = true;
            }
            PopupRowAction::ToggleOpenAtLogin(key) => {
                let enabled = !is_open_at_login(&key);
                if let Some(entry) = self
                    .items
                    .iter()
                    .find(|i| i.key == key)
                    .and_then(|i| i.entry.as_ref())
                {
                    if let Err(err) = set_open_at_login(&key, &entry.path, enabled) {
                        eprintln!("set_open_at_login failed: {err}");
                    }
                }
                self.close_popup_requested = true;
            }
            PopupRowAction::ShowInFiles(key) => {
                if let Some(entry) = self
                    .items
                    .iter()
                    .find(|i| i.key == key)
                    .and_then(|i| i.entry.as_ref())
                {
                    let uri = format!("file://{}", entry.path.display());
                    let _ = show_items_in_file_manager(&[uri]);
                }
                self.close_popup_requested = true;
            }
            PopupRowAction::ShowAllWindows(key) => {
                if let (Some(client), Some(item)) = (
                    self.hypr_client.as_ref(),
                    self.items.iter().find(|i| i.key == key),
                ) {
                    let ws = self.tracker.active_workspace().unwrap_or("1").to_string();
                    for addr in &item.minimized_windows {
                        let _ = client.restore_window(addr, &ws);
                    }
                    if let Some(first) = item.windows.first().or(item.minimized_windows.first()) {
                        let _ = client.focus_window(first);
                    }
                }
                self.close_popup_requested = true;
            }
            PopupRowAction::HideApp(key) => {
                if let (Some(client), Some(item)) = (
                    self.hypr_client.as_ref(),
                    self.items.iter().find(|i| i.key == key),
                ) {
                    let mut hid = false;
                    for addr in &item.windows {
                        if client.minimize_window(addr).is_ok() {
                            hid = true;
                        }
                    }
                    if hid {
                        self.sounds.play(SoundEvent::Minimize, &sounds_cfg);
                    }
                }
                self.close_popup_requested = true;
            }
            PopupRowAction::QuitApp(key, force) => {
                if let (Some(client), Some(item)) = (
                    self.hypr_client.as_ref(),
                    self.items.iter().find(|i| i.key == key),
                ) {
                    for addr in item.windows.iter().chain(item.minimized_windows.iter()) {
                        if force
                            && let Some(pid) = self
                                .tracker
                                .client(addr)
                                .and_then(|c| c.positive_pid())
                        {
                            // SAFETY: sending SIGKILL only on explicit user Alt+Force Quit.
                            unsafe {
                                libc::kill(pid as libc::pid_t, libc::SIGKILL);
                            }
                        } else {
                            let _ = client.close_window(addr);
                        }
                    }
                }
                self.close_popup_requested = true;
            }
            PopupRowAction::OpenTrash => {
                let uri = format!("file://{}", self.trash.files_dir.display());
                let _ = show_items_in_file_manager(&[uri]);
                self.close_popup_requested = true;
            }
            PopupRowAction::EmptyTrash => {
                if self.trash.empty_trash().is_ok() {
                    self.trash_count = 0;
                    self.sounds.play(SoundEvent::TrashEmpty, &sounds_cfg);
                    self.sync_items();
                }
                self.close_popup_requested = true;
            }
            PopupRowAction::OpenStackPath(path, is_dir) => {
                if is_dir
                    && let Some(PopupMode::StackPopover {
                        root_path,
                        display_as,
                        view_as,
                        sort_by,
                        zoom,
                        ..
                    }) = self.popup.as_ref().map(|p| p.mode.clone())
                {
                    let slot = self
                        .items
                        .iter()
                        .position(|i| matches!(i.kind, TileKind::Stack(_)))
                        .unwrap_or(0);
                    self.request_stack_popover(slot, root_path, path, display_as, view_as, sort_by, zoom);
                } else {
                    let _ = spawn_detached(&["xdg-open".to_string(), path.to_string_lossy().into_owned()], None);
                    self.close_popup_requested = true;
                }
            }
            PopupRowAction::StackBack => {
                if let Some(PopupMode::StackPopover {
                    root_path,
                    current_path,
                    display_as,
                    view_as,
                    sort_by,
                    zoom,
                }) = self.popup.as_ref().map(|p| p.mode.clone())
                    && let Some(parent) = current_path.parent()
                {
                    let next = if parent.starts_with(&root_path) {
                        parent.to_path_buf()
                    } else {
                        root_path.clone()
                    };
                    let slot = self
                        .items
                        .iter()
                        .position(|i| matches!(i.kind, TileKind::Stack(_)))
                        .unwrap_or(0);
                    self.request_stack_popover(slot, root_path, next, display_as, view_as, sort_by, zoom);
                }
            }
            PopupRowAction::StackOpenInFiles(path) => {
                let uri = format!("file://{}", path.display());
                let _ = show_items_in_file_manager(&[uri]);
                self.close_popup_requested = true;
            }
            PopupRowAction::SetStackDisplay(path, disp) => {
                self.config_mgr.update_stack(&path, Some(disp), None, None);
                let _ = self.config_mgr.save_atomic();
                self.close_popup_requested = true;
            }
            PopupRowAction::SetStackView(path, view) => {
                self.config_mgr.update_stack(&path, None, Some(view), None);
                let _ = self.config_mgr.save_atomic();
                self.close_popup_requested = true;
            }
            PopupRowAction::SetStackSort(path, sort) => {
                self.config_mgr.update_stack(&path, None, None, Some(sort));
                let _ = self.config_mgr.save_atomic();
                self.close_popup_requested = true;
            }
            PopupRowAction::RemoveStack(path) => {
                self.config_mgr.remove_stack(&path);
                let _ = self.config_mgr.save_atomic();
                self.sync_items();
                self.close_popup_requested = true;
            }
        }
    }

    fn flush_popup_lifecycle(&mut self) {
        if self.close_popup_requested {
            self.close_popup_requested = false;
            if let Some(p) = self.popup.take() {
                p.destroy();
            }
            self.pointer_on_popup = false;
            if !self.pointer_inside && !self.should_stay_open() {
                self.pending_hide_timer = true;
            }
        }

        if let Some((mode, ax, ay, lw, lh, spec, rows, preview_rgba)) =
            self.pending_popup_open.take()
        {
            if let Some(old) = self.popup.take() {
                old.destroy();
            }
            let (Some(compositor), Some(xdg_wm), Some(ls), Some(qh)) = (
                self.compositor.as_ref(),
                self.xdg_wm_base.as_ref(),
                self.layer_surface.as_ref(),
                self.qh.as_ref(),
            ) else {
                return;
            };
            let wl_surface = compositor.create_surface(qh, ());
            let xdg_surface = xdg_wm.get_xdg_surface(&wl_surface, qh, ());
            let positioner = xdg_wm.create_positioner(qh, ());
            positioner.set_size(lw.ceil().max(1.0) as i32, lh.ceil().max(1.0) as i32);
            positioner.set_anchor_rect(ax.max(0), ay.max(0), 1, 1);
            match self.edge {
                DockEdge::Bottom => {
                    positioner.set_anchor(xdg_positioner::Anchor::Top);
                    positioner.set_gravity(xdg_positioner::Gravity::Top);
                    positioner.set_offset(0, -10);
                }
                DockEdge::Top => {
                    positioner.set_anchor(xdg_positioner::Anchor::Bottom);
                    positioner.set_gravity(xdg_positioner::Gravity::Bottom);
                    positioner.set_offset(0, 10);
                }
                DockEdge::Left => {
                    positioner.set_anchor(xdg_positioner::Anchor::Right);
                    positioner.set_gravity(xdg_positioner::Gravity::Right);
                    positioner.set_offset(10, 0);
                }
                DockEdge::Right => {
                    positioner.set_anchor(xdg_positioner::Anchor::Left);
                    positioner.set_gravity(xdg_positioner::Gravity::Left);
                    positioner.set_offset(-10, 0);
                }
            }
            positioner.set_constraint_adjustment(
                xdg_positioner::ConstraintAdjustment::SlideX
                    | xdg_positioner::ConstraintAdjustment::SlideY
                    | xdg_positioner::ConstraintAdjustment::FlipX
                    | xdg_positioner::ConstraintAdjustment::FlipY,
            );
            let xdg_popup = xdg_surface.get_popup(None, &positioner, qh, ());
            ls.get_popup(&xdg_popup);
            positioner.destroy();

            let is_grab = matches!(
                mode,
                PopupMode::Menu | PopupMode::StackPopover { .. } | PopupMode::WindowPreview
            );
            if is_grab
                && let Some(seat) = self.seat.as_ref()
            {
                xdg_popup.grab(seat, self.last_pointer_serial);
            }

            let bg_effect = self
                .bg_effect_mgr
                .as_ref()
                .map(|bm| bm.get_background_effect(&wl_surface, qh, ()));
            if let Some(bg) = bg_effect.as_ref() {
                let region = compositor.create_region(qh, ());
                region.add(2, 2, (lw.ceil() as i32 - 4).max(1), (lh.ceil() as i32 - 4).max(1));
                bg.set_blur_region(Some(&region));
                region.destroy();
            }

            let shm_buf = ShmPopupBuffer::allocate(spec.width_px, spec.height_px).ok();

            wl_surface.commit();
            self.popup = Some(ActivePopup {
                mode,
                spec,
                rows,
                hovered_row: None,
                preview_rgba,
                wl_surface,
                xdg_surface,
                xdg_popup,
                bg_effect,
                shm_pool: None,
                wl_buffer: None,
                shm_buf,
                configured: false,
            });
        }
    }

    fn repaint_popup(&mut self) {
        let (Some(shm), Some(qh), Some(popup)) =
            (self.shm.as_ref(), self.qh.as_ref(), self.popup.as_mut())
        else {
            return;
        };
        if !popup.configured {
            return;
        }
        if popup.shm_buf.is_none() {
            popup.shm_buf = ShmPopupBuffer::allocate(popup.spec.width_px, popup.spec.height_px).ok();
        }
        let Some(sb) = popup.shm_buf.as_mut() else {
            return;
        };
        let row_pods: Vec<_> = popup.rows.iter().map(|r| r.pod.clone()).collect();
        if !sb.paint(&popup.spec, &row_pods, &popup.preview_rgba) {
            return;
        }
        if let Some(old_buf) = popup.wl_buffer.take() {
            old_buf.destroy();
        }
        if let Some(old_pool) = popup.shm_pool.take() {
            old_pool.destroy();
        }
        let (pool, buf) = sb.create_wl_buffer(shm, qh);
        popup.wl_surface.attach(Some(&buf), 0, 0);
        popup
            .wl_surface
            .damage_buffer(0, 0, sb.width_px, sb.height_px);
        popup.wl_surface.commit();
        popup.shm_pool = Some(pool);
        popup.wl_buffer = Some(buf);
    }

    fn apply_config_reload(&mut self) {
        if let Some(warn) = self.config_mgr.load() {
            eprintln!("dock-config warning: {warn}");
        }
        let cfg = self.config_mgr.config().clone();
        self.edge = self
            .cli
            .edge
            .unwrap_or_else(|| config_edge_to_dock(cfg.layout.edge));
        self.material = self
            .cli
            .material
            .unwrap_or_else(|| config_material_to_ffi(cfg.glass.material));
        self.icon_style = resolve_icon_style(cfg.icons.style, self.appearance, self.cli.icon_style);
        self.tint_rgb = resolve_tint_rgb(&cfg, self.matugen_rgb);
        self.glass_tier = GlassTier::detect(cfg.accessibility.reduce_transparency, self.has_bg_effect);
        self.matcher.set_overrides(cfg.app_overrides.clone());
        self.window_key_cache.clear();

        let omega = reveal_omega_from_duration(cfg.autohide.duration_ms);
        let cur_reveal = self.reveal_spring.value();
        self.reveal_spring = CriticallyDampedSpring::new(cur_reveal, omega, 0.002);
        self.reveal_spring
            .set_target(if self.target_revealed { 1.0 } else { 0.0 });

        self.physics.set_config(build_physics_config(&cfg));
        self.sync_items();
        self.maybe_update_surface_layout();
        self.update_visibility_policy();
        self.dirty = true;
    }

    fn handle_ctl_command(&mut self, cmd: CtlCommand) -> String {
        let sounds_cfg = self.config_mgr.config().sounds.clone();
        match cmd {
            CtlCommand::MinimizeActive => {
                if let (Some(client), Some(focused)) = (
                    self.hypr_client.as_ref(),
                    self.tracker.focused_address().map(str::to_owned),
                ) {
                    if let Some(info) = self.tracker.client(&focused) {
                        let _ = capture_window_thumbnail(info);
                        let thumb_gen = self.next_thumb_gen;
                        self.next_thumb_gen = self.next_thumb_gen.wrapping_add(1).max(1);
                        self.thumb_generations.insert(focused.clone(), thumb_gen);
                    }
                    if let Err(err) = client.minimize_window(&focused) {
                        remove_thumbnail(&focused);
                        self.thumb_generations.remove(&focused);
                        return format!("err {err}");
                    }
                    self.sounds.play(SoundEvent::Minimize, &sounds_cfg);
                    return format!("ok minimized={focused}");
                }
                "err no-active-window".into()
            }
            CtlCommand::RestoreLast => {
                if let Some(client) = self.hypr_client.as_ref() {
                    let candidate = self
                        .minimized_order
                        .last()
                        .cloned()
                        .or_else(|| self.tracker.minimized_clients().into_iter().next().map(|c| c.address.clone()));
                    if let Some(addr) = candidate {
                        let ws = self
                            .tracker
                            .active_workspace()
                            .or_else(|| self.tracker.minimized_return_workspace(&addr))
                            .unwrap_or("1");
                        if let Err(err) = client.restore_window(&addr, ws) {
                            return format!("err {err}");
                        }
                        remove_thumbnail(&addr);
                        self.thumb_generations.remove(&addr);
                        self.sounds.play(SoundEvent::Restore, &sounds_cfg);
                        return format!("ok restored={addr}");
                    }
                }
                "err no-minimized-window".into()
            }
            CtlCommand::Reveal => {
                self.set_target_revealed(true);
                "ok revealed".into()
            }
            CtlCommand::Hide => {
                self.set_target_revealed(false);
                "ok hidden".into()
            }
            CtlCommand::Toggle => {
                let next = !self.target_revealed;
                self.set_target_revealed(next);
                if next { "ok revealed" } else { "ok hidden" }.into()
            }
            CtlCommand::Status => {
                let cfg = self.config_mgr.config();
                format!(
                    "ok tier={} capture={} tiles={} dividers={} trash={} tile_size={} edge={:?} material={:?} icon_style={:?} revealed={} fullscreen={}",
                    self.glass_tier.as_str(),
                    self.capture_caps.summary(),
                    self.items.len(),
                    self.dividers.len(),
                    self.trash_count,
                    cfg.layout.tile_size,
                    self.edge,
                    self.material,
                    self.icon_style,
                    self.target_revealed,
                    self.fullscreen_active,
                )
            }
            CtlCommand::Quit => {
                self.running = false;
                "ok quitting".into()
            }
        }
    }

    fn drain_async_channels(&mut self) {
        if self
            .trash_dirty_flag
            .swap(false, std::sync::atomic::Ordering::AcqRel)
        {
            let next_count = self.trash.item_count();
            if next_count != self.trash_count {
                self.trash_count = next_count;
                self.sync_items();
            }
        }

        let mut cfg_changed = false;
        let mut matugen_changed = false;
        if let Some(rx) = self.cfg_rx.as_ref() {
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    ConfigEvent::ConfigChanged => cfg_changed = true,
                    ConfigEvent::MatugenChanged => matugen_changed = true,
                }
            }
        }
        if matugen_changed {
            self.matugen_rgb = load_default_accent_rgb();
            self.tint_rgb = resolve_tint_rgb(self.config_mgr.config(), self.matugen_rgb);
            self.dirty = true;
        }
        if cfg_changed {
            self.apply_config_reload();
        }

        let mut pending_dbus = Vec::new();
        if let Some(rx) = self.dbus_rx.as_ref() {
            while let Ok(ev) = rx.try_recv() {
                pending_dbus.push(ev);
            }
        }
        for ev in pending_dbus {
            match ev {
                DbusEvent::ColorScheme(scheme) => {
                    let next = match scheme {
                        ColorScheme::Light => ThemeAppearance::Light,
                        ColorScheme::Dark => ThemeAppearance::Dark,
                    };
                    if next != self.appearance {
                        self.appearance = next;
                        self.icon_style = resolve_icon_style(
                            self.config_mgr.config().icons.style,
                            self.appearance,
                            self.cli.icon_style,
                        );
                        self.dirty = true;
                    }
                }
                DbusEvent::LauncherUpdate {
                    desktop_id,
                    count,
                    count_visible,
                    progress,
                    progress_visible,
                    urgent,
                } => {
                    let key = normalize_badge_key(&desktop_id, &self.matcher);
                    let entry = self.badge_states.entry(key.clone()).or_default();
                    let was_urgent = entry.urgent;
                    if let Some(c) = count {
                        entry.count = c.clamp(0, i32::MAX as i64) as i32;
                    }
                    if let Some(cv) = count_visible {
                        entry.count_visible = cv;
                    }
                    if let Some(p) = progress {
                        entry.progress = (p as f32).clamp(0.0, 1.0);
                    }
                    if let Some(pv) = progress_visible {
                        entry.progress_visible = pv;
                    }
                    if let Some(u) = urgent {
                        entry.urgent = u;
                    }
                    let becomes_urgent = entry.urgent && !was_urgent;
                    let cleared_urgent = !entry.urgent && was_urgent;
                    let badge_copy = entry.clone();

                    let hidden_by_fs = self.is_hidden_by_fullscreen();
                    if let Some((idx, item)) =
                        self.items.iter_mut().enumerate().find(|(_, i)| i.key == key)
                    {
                        item.badge_count = badge_copy.count;
                        item.badge_visible = badge_copy.count_visible;
                        item.progress = badge_copy.progress;
                        item.progress_visible = badge_copy.progress_visible;
                        let tracker_urgent = item
                            .windows
                            .iter()
                            .chain(item.minimized_windows.iter())
                            .any(|addr| self.tracker.is_urgent(addr));
                        item.is_urgent = badge_copy.urgent || tracker_urgent;
                        if becomes_urgent
                            && !self.config_mgr.config().accessibility.reduce_motion
                            && !hidden_by_fs
                        {
                            self.physics.start_bounce(idx);
                            self.sounds
                                .play(SoundEvent::Bounce, &self.config_mgr.config().sounds);
                        } else if cleared_urgent && !tracker_urgent && !item.launching {
                            self.physics.stop_bounce(idx);
                        }
                    }
                    if !self.is_already_fullscreen_cleared() {
                        self.dirty = true;
                    }
                }
            }
        }
    }

    fn handle_hypr_events(&mut self, events: Vec<HyprEvent>) {
        let mut needs_items_sync = false;
        let mut needs_clients_refresh = false;
        let mut needs_fs_refresh = false;

        for ev in events {
            let changed = self.tracker.apply_event(&ev);
            match ev {
                HyprEvent::OpenWindow { class, .. } => {
                    needs_clients_refresh = true;
                    needs_items_sync = true;
                    let res = self.matcher.resolve(&class, None);
                    let (key, _) = key_and_entry_from_match(&class, res);
                    if self.launching_keys.remove(&key).is_some()
                        && let Some((idx, item)) =
                            self.items.iter_mut().enumerate().find(|(_, i)| i.key == key)
                    {
                        item.launching = false;
                        self.physics.stop_bounce(idx);
                    }
                }
                HyprEvent::CloseWindow { addr } => {
                    if let Some(cached) = self.window_key_cache.remove(&addr)
                        && !self.config_mgr.is_pinned(&cached.key)
                    {
                        self.recent_closed.retain(|(rk, _, _)| rk != &cached.key);
                        self.recent_closed
                            .insert(0, (cached.key, cached.app_id, cached.entry));
                        self.recent_closed.truncate(20);
                    }
                    needs_items_sync = true;
                    needs_fs_refresh = true;
                }
                HyprEvent::ActiveWindow { .. } | HyprEvent::ActiveWindowAddr { .. } => {
                    if changed {
                        needs_items_sync = true;
                    }
                }
                HyprEvent::MoveWindow { .. }
                | HyprEvent::Workspace { .. }
                | HyprEvent::FocusedMon { .. } => {
                    needs_fs_refresh = true;
                    if changed {
                        needs_items_sync = true;
                    }
                }
                HyprEvent::Fullscreen(fs) => {
                    self.fullscreen_active = fs;
                    self.update_visibility_policy();
                }
                HyprEvent::Urgent { addr } => {
                    needs_items_sync = true;
                    if let Some(c) = self.tracker.client(&addr).cloned() {
                        let (key, _, _) = self.resolve_client_cached(&c);
                        if !self.is_hidden_by_fullscreen()
                            && let Some((idx, item)) =
                                self.items.iter_mut().enumerate().find(|(_, i)| i.key == key)
                        {
                            item.is_urgent = true;
                            if !self.config_mgr.config().accessibility.reduce_motion {
                                self.physics.start_bounce(idx);
                                self.sounds
                                    .play(SoundEvent::Bounce, &self.config_mgr.config().sounds);
                            }
                        }
                    }
                }
            }
        }

        if needs_clients_refresh && let Some(client) = self.hypr_client.as_ref() {
            if let Ok(clients) = client.clients() {
                let active_addr = client.active_window().ok().flatten().map(|c| c.address);
                let fs = client
                    .active_workspace_fullscreen()
                    .unwrap_or(self.tracker.is_fullscreen());
                self.tracker
                    .sync_snapshot(clients, active_addr.as_deref(), fs);
                self.fullscreen_active = fs;
                let mut launched_now = Vec::new();
                for c in self.tracker.clients().cloned().collect::<Vec<_>>() {
                    let (key, _, _) = self.resolve_client_cached(&c);
                    if self.launching_keys.contains_key(&key) {
                        launched_now.push(key);
                    }
                }
                for key in launched_now {
                    self.launching_keys.remove(&key);
                    if let Some((idx, item)) =
                        self.items.iter_mut().enumerate().find(|(_, i)| i.key == key)
                    {
                        item.launching = false;
                        self.physics.stop_bounce(idx);
                    }
                }
            }
        } else if needs_fs_refresh
            && let Some(client) = self.hypr_client.as_ref()
            && let Ok(fs) = client.active_workspace_fullscreen()
        {
            self.tracker.set_fullscreen(fs);
            self.fullscreen_active = fs;
        }

        if needs_items_sync {
            self.sync_items();
        }
        self.update_visibility_policy();
        if !self.is_already_fullscreen_cleared() {
            self.dirty = true;
        }
    }

    fn flush_genie_icon_rects(&mut self) {
        if self.cli.smoke_test {
            return;
        }
        let mut sig = Vec::with_capacity(self.items.len());
        let mut out = Vec::with_capacity(self.items.len());
        for (i, pod) in self.tile_pods.iter().enumerate() {
            let Some(item) = self.items.get(i) else {
                break;
            };
            if item.kind != TileKind::App {
                continue;
            }
            let x = pod.x.round() as i32;
            let y = pod.y.round() as i32;
            let w = pod.size.round() as i32;
            let h = w;
            sig.push((item.key.clone(), x, y, w, h));
            out.push(IconRect::new(
                item.key.clone(),
                pod.x as f64,
                pod.y as f64,
                pod.size as f64,
                pod.size as f64,
            ));
        }
        if sig != self.last_written_rects {
            let _ = write_icon_rects_json(&default_icon_rects_path(), &out);
            self.last_written_rects = sig;
        }
    }

    fn complete_dnd_drop(&mut self, read_state: PendingDndRead) {
        read_state.offer.finish();
        let paths = parse_uri_list(&read_state.buf);
        if paths.is_empty() {
            return;
        }
        let sounds_cfg = self.config_mgr.config().sounds.clone();
        match (read_state.target_kind, read_state.target_zone) {
            (Some(TileKind::Trash), _) => {
                let mut moved = false;
                for p in paths {
                    if move_to_trash(&p).is_ok() {
                        moved = true;
                    }
                }
                if moved {
                    self.trash_count = self.trash.item_count();
                    self.sounds.play(SoundEvent::TrashMove, &sounds_cfg);
                    self.sync_items();
                }
            }
            (Some(TileKind::Stack(_)), _) | (None, Some(TileZone::RightUtility)) => {
                let mut changed = false;
                for p in paths {
                    if p.is_dir() && self.config_mgr.add_stack(p) {
                        changed = true;
                    }
                }
                if changed {
                    let _ = self.config_mgr.save_atomic();
                    self.sync_items();
                }
            }
            (Some(TileKind::App), _) => {
                if let Some(key) = read_state.target_key
                    && let Some(entry) = self
                        .items
                        .iter()
                        .find(|i| i.key == key)
                        .and_then(|i| i.entry.as_ref())
                {
                    let mut argv = entry.exec_argv();
                    if !argv.is_empty() {
                        for p in paths {
                            argv.push(p.to_string_lossy().into_owned());
                        }
                        let _ = spawn_detached(&argv, None);
                    }
                }
            }
            _ => {
                // Dropping a directory on empty dock space adds it as a Stack.
                let mut changed = false;
                for p in paths {
                    if p.is_dir() && self.config_mgr.add_stack(p) {
                        changed = true;
                    }
                }
                if changed {
                    let _ = self.config_mgr.save_atomic();
                    self.sync_items();
                }
            }
        }
    }

    fn render_now(&mut self, qh: &QueueHandle<Self>, schedule_next_if_moving: bool) -> bool {
        if !self.configured || self.renderer.is_none() {
            return false;
        }
        let Some(surface) = self.surface.clone() else {
            return false;
        };

        self.ensure_icon_atlas();

        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f64();
        self.last_tick = now;

        let hidden_by_fs = self.is_hidden_by_fullscreen();
        let dpr = (self.scale_120 as f64) / 120.0;
        let (reveal_moving, physics_moving) = if hidden_by_fs {
            (false, false)
        } else {
            let rm = self.reveal_spring.step(dt);
            let pm = self.physics.step(dt, dpr);
            (rm, pm)
        };
        let mut poof_moving = false;
        if self.poof_active {
            self.poof_progress += (dt.clamp(0.0, 1.0 / 30.0) as f32) / POOF_DURATION_SECS;
            if self.poof_progress >= 1.0 {
                self.poof_active = false;
                self.poof_progress = 0.0;
            } else {
                poof_moving = true;
            }
        }
        let mut slide_moving = false;
        if !self.pending_slide_prev.is_empty() && !hidden_by_fs {
            slide_moving = true;
        }
        let reduce_motion = self.config_mgr.config().accessibility.reduce_motion;
        if reduce_motion {
            self.slide_springs.clear();
            self.pending_slide_prev.clear();
        } else {
            self.slide_springs.retain(|_, spring| {
                let moving = spring.step(dt);
                if moving {
                    slide_moving = true;
                }
                moving
            });
        }
        let still_moving = reveal_moving || physics_moving || poof_moving || slide_moving;

        let snap = self.physics.evaluate_layout();
        let total_div_extra = self.dividers.len() as f32 * DIVIDER_EXTRA_GAP;
        let snap_len = snap.capsule_len as f32 + total_div_extra;
        let (buf_w, buf_h) = self.layout.buffer_size(self.scale_120);
        let scale_f = (self.scale_120 as f32) / 120.0;
        let reveal = self.reveal_spring.value() as f32;
        let (pill_opacity, capsule_opacity) = SurfaceLayout::opacities(hidden_by_fs, reveal);

        let main_center = if self.edge.is_horizontal() {
            self.layout.logical_w as f32 * 0.5
        } else {
            self.layout.logical_h as f32 * 0.5
        };
        let cap_main_start = main_center + snap.capsule_start as f32 - total_div_extra * 0.5;
        let (cap, cap_i) = self.compute_dynamic_capsule_rect(reveal, cap_main_start, snap_len);
        let pill = self.layout.pill_rect();

        self.tile_pods.clear();
        self.divider_pods.clear();
        let pad_cross = self.physics.config().pad_cross as f32;
        let dot_band = self.physics.config().dot_band as f32;

        let dragged_state = match self.active_drag.as_ref() {
            Some(ActiveDrag::PinnedApp {
                key,
                cur_x,
                cur_y,
                off_dock,
                ..
            }) => Some((key.clone(), *cur_x as f32, *cur_y as f32, *off_dock)),
            _ => None,
        };

        let mut div_iter = 0usize;
        let mut dragged_idx: Option<usize> = None;
        for (i, t) in snap.tiles.iter().enumerate() {
            let Some(item) = self.items.get(i) else {
                break;
            };
            while div_iter < self.dividers.len() && self.dividers[div_iter].zone_boundary_slot <= i {
                div_iter += 1;
            }
            let shift = (div_iter as f32) * DIVIDER_EXTRA_GAP - total_div_extra * 0.5;
            let size = t.size as f32;
            let target_main_pos = main_center + t.main_start as f32 + shift;

            let is_dragged = dragged_state
                .as_ref()
                .is_some_and(|(dk, _, _, _)| dk == &item.key);
            if is_dragged {
                dragged_idx = Some(i);
                self.pending_slide_prev.remove(&item.key);
                self.slide_springs.remove(&item.key);
            } else if let Some(prev_pos) = self.pending_slide_prev.remove(&item.key) {
                // `prev_pos` is the already-rendered position (includes any previous
                // slide offset), so `prev_pos - target_main_pos` is the exact new
                // offset needed for zero jump (do NOT add `cur_off` again!).
                let max_span = self.layout.logical_w.max(self.layout.logical_h) as f32;
                let delta = (prev_pos - target_main_pos).clamp(-max_span, max_span);
                if delta.is_finite() && delta.abs() > 0.5 && !reduce_motion {
                    let mut spring = CriticallyDampedSpring::new(delta as f64, 26.0, 0.25);
                    spring.set_target(0.0);
                    self.slide_springs.insert(item.key.clone(), spring);
                    self.dirty = true;
                } else {
                    self.slide_springs.remove(&item.key);
                }
            }

            let slide_off = if is_dragged {
                0.0
            } else {
                self.slide_springs
                    .get(&item.key)
                    .map_or(0.0, |s| s.value() as f32)
            };
            let main_pos = target_main_pos + slide_off;

            let (tx, ty) = match self.edge {
                DockEdge::Bottom => (main_pos, cap.y + cap.h - pad_cross - dot_band - size),
                DockEdge::Top => (main_pos, cap.y + pad_cross),
                DockEdge::Left => (cap.x + pad_cross, main_pos),
                DockEdge::Right => (cap.x + cap.w - pad_cross - dot_band - size, main_pos),
            };
            self.tile_pods.push(RenderTilePod {
                x: tx,
                y: ty,
                size,
                bounce_offset_y: t.bounce_offset as f32,
                opacity: t.opacity as f32,
                progress: item.progress,
                atlas_slot: item.atlas_slot,
                badge_count: item.badge_count,
                is_running: item.is_running,
                is_focused: item.is_focused,
                is_pressed: self.pressed_slot == Some(i) && !is_dragged,
                badge_visible: item.badge_visible,
                progress_visible: item.progress_visible,
                is_minimized: item.is_minimized,
                is_urgent: item.is_urgent,
            });
        }
        self.pending_slide_prev.clear();

        // Place crisp 1 logical px zone dividers centered in each divider gap.
        let thick = self.layout.resting_capsule_thick;
        for div in &mut self.dividers {
            let b = div.zone_boundary_slot;
            if b == 0 || b >= self.tile_pods.len() {
                div.rect = RectI32::EMPTY;
                continue;
            }
            let prev = &self.tile_pods[b - 1];
            let next = &self.tile_pods[b];
            if self.edge.is_horizontal() {
                let mid_x = ((prev.x + prev.size) + next.x) * 0.5;
                let dh = thick * 0.58;
                let dy = cap.y + (cap.h - dh) * 0.5;
                self.divider_pods.push(RenderDividerPod {
                    x: mid_x - 0.5,
                    y: dy,
                    w: 1.0,
                    h: dh,
                });
                div.rect = RectI32 {
                    x: (mid_x - 6.0).round() as i32,
                    y: cap.y.round() as i32,
                    w: 12,
                    h: cap.h.round().max(1.0) as i32,
                };
            } else {
                let mid_y = ((prev.y + prev.size) + next.y) * 0.5;
                let dw = thick * 0.58;
                let dx = cap.x + (cap.w - dw) * 0.5;
                self.divider_pods.push(RenderDividerPod {
                    x: dx,
                    y: mid_y - 0.5,
                    w: dw,
                    h: 1.0,
                });
                div.rect = RectI32 {
                    x: cap.x.round() as i32,
                    y: (mid_y - 6.0).round() as i32,
                    w: cap.w.round().max(1.0) as i32,
                    h: 12,
                };
            }
        }

        if self.surface_needs_resize {
            if let Some(renderer) = self.renderer.as_mut() {
                renderer.pin_mut().resize_surface(buf_w, buf_h);
            }
            self.surface_needs_resize = false;
        }

        self.apply_viewport_destination();
        self.apply_input_and_blur_regions(qh, cap_i);

        let cfg = self.config_mgr.config();
        let frame = DockFramePod {
            buffer_width: buf_w,
            buffer_height: buf_h,
            logical_width: self.layout.logical_w as f32,
            logical_height: self.layout.logical_h as f32,
            scale: scale_f,
            capsule_x: cap.x,
            capsule_y: cap.y,
            capsule_w: cap.w,
            capsule_h: cap.h,
            capsule_radius: self.layout.capsule_radius,
            capsule_opacity,
            pill_x: pill.x,
            pill_y: pill.y,
            pill_w: pill.w,
            pill_h: pill.h,
            pill_opacity,
            poof_x: self.poof_x,
            poof_y: self.poof_y,
            poof_progress: self.poof_progress,
            poof_active: self.poof_active,
            pointer_x: self.pointer_x as f32,
            pointer_y: self.pointer_y as f32,
            clear_r: 0.0,
            clear_g: 0.0,
            clear_b: 0.0,
            clear_a: 0.0,
            tint_r: self.tint_rgb[0],
            tint_g: self.tint_rgb[1],
            tint_b: self.tint_rgb[2],
            material: self.material,
            icon_style: self.icon_style,
            appearance: self.appearance,
            edge: self.edge as u8,
            reduce_transparency: cfg.accessibility.reduce_transparency,
            increase_contrast: cfg.accessibility.increase_contrast,
            show_indicators: cfg.appearance.show_indicators,
            dim_minimized: cfg.appearance.dim_minimized,
        };

        if schedule_next_if_moving && still_moving && !self.frame_pending {
            let cb = surface.frame(qh, ());
            self.frame_cb = Some(cb);
            self.frame_pending = true;
        }

        // Build draw order buffer so a held/dragged icon glides directly under
        // the cursor with subtle lift & scale, strictly on top of shifting neighbors.
        self.draw_pods.clear();
        self.draw_pods.extend_from_slice(&self.tile_pods);
        if let (Some(didx), Some((_, cur_x, cur_y, off_dock))) = (dragged_idx, dragged_state)
            && didx < self.draw_pods.len()
        {
            let mut dragged = self.draw_pods.remove(didx);
            let scale_boost = if reduce_motion { 1.0 } else { 1.06 };
            let lift = if reduce_motion { 0.0 } else { 6.0 };
            dragged.size *= scale_boost;
            if off_dock {
                dragged.x = cur_x - dragged.size * 0.5;
                dragged.y = cur_y - dragged.size * 0.5;
                dragged.opacity *= 0.78;
            } else {
                match self.edge {
                    DockEdge::Bottom => {
                        let min_x = cap.x + 2.0;
                        let max_x = (cap.x + cap.w - dragged.size - 2.0).max(min_x);
                        dragged.x = (cur_x - dragged.size * 0.5).clamp(min_x, max_x);
                        dragged.y = cap.y + cap.h - pad_cross - dot_band - dragged.size - lift;
                    }
                    DockEdge::Top => {
                        let min_x = cap.x + 2.0;
                        let max_x = (cap.x + cap.w - dragged.size - 2.0).max(min_x);
                        dragged.x = (cur_x - dragged.size * 0.5).clamp(min_x, max_x);
                        dragged.y = cap.y + pad_cross + lift;
                    }
                    DockEdge::Left => {
                        let min_y = cap.y + 2.0;
                        let max_y = (cap.y + cap.h - dragged.size - 2.0).max(min_y);
                        dragged.x = cap.x + pad_cross + lift;
                        dragged.y = (cur_y - dragged.size * 0.5).clamp(min_y, max_y);
                    }
                    DockEdge::Right => {
                        let min_y = cap.y + 2.0;
                        let max_y = (cap.y + cap.h - dragged.size - 2.0).max(min_y);
                        dragged.x = cap.x + cap.w - pad_cross - dot_band - dragged.size - lift;
                        dragged.y = (cur_y - dragged.size * 0.5).clamp(min_y, max_y);
                    }
                }
            }
            self.draw_pods.push(dragged);
        }

        let Some(renderer) = self.renderer.as_mut() else {
            return false;
        };
        let ok = renderer
            .pin_mut()
            .render_frame(&frame, &self.divider_pods, &self.draw_pods);
        if !ok {
            eprintln!("hyprlithic-dock render error: {}", renderer.last_error());
        }
        self.dirty = still_moving;
        if !still_moving {
            self.flush_genie_icon_rects();
        }
        ok
    }

    fn flush_timers(&mut self, handle: &calloop::LoopHandle<'_, Self>) {
        if self.cancel_timers {
            if let Some(tok) = self.reveal_timer.take() {
                handle.remove(tok);
            }
            if let Some(tok) = self.hide_timer.take() {
                handle.remove(tok);
            }
            self.pending_reveal_timer = false;
            self.pending_hide_timer = false;
            self.cancel_timers = false;
        }

        if self.pending_reveal_timer {
            self.pending_reveal_timer = false;
            if let Some(tok) = self.hide_timer.take() {
                handle.remove(tok);
            }
            if self.reveal_timer.is_none()
                && !self.is_hidden_by_fullscreen()
                && !self.target_revealed
            {
                let delay =
                    Duration::from_millis(self.config_mgr.config().autohide.delay_ms as u64);
                let token = handle
                    .insert_source(Timer::from_duration(delay), |_, _, state| {
                        state.reveal_timer = None;
                        if state.pointer_inside && !state.is_hidden_by_fullscreen() {
                            state.set_target_revealed(true);
                        }
                        TimeoutAction::Drop
                    })
                    .ok();
                self.reveal_timer = token;
            }
        }

        if self.pending_hide_timer {
            self.pending_hide_timer = false;
            if let Some(tok) = self.reveal_timer.take() {
                handle.remove(tok);
            }
            if !self.should_stay_open() && self.hide_timer.is_none() && self.target_revealed {
                let delay =
                    Duration::from_millis(self.config_mgr.config().autohide.hide_delay_ms as u64);
                let token = handle
                    .insert_source(Timer::from_duration(delay), |_, _, state| {
                        state.hide_timer = None;
                        if !state.pointer_inside && !state.pointer_on_popup && !state.should_stay_open() {
                            state.set_target_revealed(false);
                        }
                        TimeoutAction::Drop
                    })
                    .ok();
                self.hide_timer = token;
            }
        }
    }

    fn flush_dnd_reads(&mut self, handle: &calloop::LoopHandle<'_, Self>) {
        let pending = std::mem::take(&mut self.pending_dnd_reads);
        for read_item in pending {
            let Ok(dup_fd) = read_item.read_fd.try_clone() else {
                continue;
            };
            let mut slot = Some(read_item);
            let generic = Generic::new(dup_fd, Interest::READ, Mode::Level);
            let _ = handle.insert_source(generic, move |_, _, state| {
                let Some(mut item) = slot.take() else {
                    return Ok(PostAction::Remove);
                };
                let mut tmp = [0u8; 4096];
                let mut eof = false;
                loop {
                    // SAFETY: `item.read_fd` is a valid non-blocking pipe fd owned by `item`.
                    let n = unsafe {
                        libc::read(
                            item.read_fd.as_raw_fd(),
                            tmp.as_mut_ptr().cast::<libc::c_void>(),
                            tmp.len(),
                        )
                    };
                    if n == 0 {
                        eof = true;
                        break;
                    } else if n > 0 {
                        let nu = n as usize;
                        if item.buf.len() + nu <= 256 * 1024 {
                            item.buf.extend_from_slice(&tmp[..nu]);
                        }
                    } else {
                        let err = io::Error::last_os_error();
                        if err.kind() == io::ErrorKind::WouldBlock {
                            break;
                        }
                        eof = true;
                        break;
                    }
                }
                if eof {
                    state.complete_dnd_drop(item);
                    Ok(PostAction::Remove)
                } else {
                    slot = Some(item);
                    Ok(PostAction::Continue)
                }
            });
        }
    }
}

delegate_noop!(DockState: ignore wl_compositor::WlCompositor);
delegate_noop!(DockState: ignore wl_region::WlRegion);
delegate_noop!(DockState: ignore wl_surface::WlSurface);
delegate_noop!(DockState: ignore wl_shm::WlShm);
delegate_noop!(DockState: ignore wl_shm_pool::WlShmPool);
delegate_noop!(DockState: ignore wl_buffer::WlBuffer);
delegate_noop!(DockState: ignore wl_data_device_manager::WlDataDeviceManager);
delegate_noop!(DockState: ignore zwlr_layer_shell_v1::ZwlrLayerShellV1);
delegate_noop!(DockState: ignore wp_viewporter::WpViewporter);
delegate_noop!(DockState: ignore wp_viewport::WpViewport);
delegate_noop!(DockState: ignore wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1);
delegate_noop!(DockState: ignore wp_cursor_shape_manager_v1::WpCursorShapeManagerV1);
delegate_noop!(DockState: ignore wp_cursor_shape_device_v1::WpCursorShapeDeviceV1);
delegate_noop!(DockState: ignore ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1);
delegate_noop!(DockState: ignore xdg_positioner::XdgPositioner);

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for DockState {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1, ()> for DockState {
    fn event(
        _: &mut Self,
        _: &ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1,
        _: ext_background_effect_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for DockState {
    fn event(
        _: &mut Self,
        wm: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm.pong(serial);
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for DockState {
    fn event(
        state: &mut Self,
        xdg_surf: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            xdg_surf.ack_configure(serial);
            if let Some(p) = state.popup.as_mut()
                && p.xdg_surface.id() == xdg_surf.id()
            {
                p.configured = true;
            }
            state.repaint_popup();
        }
    }
}

impl Dispatch<xdg_popup::XdgPopup, ()> for DockState {
    fn event(
        state: &mut Self,
        _: &xdg_popup::XdgPopup,
        event: xdg_popup::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if matches!(event, xdg_popup::Event::PopupDone) {
            state.close_popup_requested = true;
        }
    }
}

impl Dispatch<wp_fractional_scale_v1::WpFractionalScaleV1, ()> for DockState {
    fn event(
        state: &mut Self,
        _: &wp_fractional_scale_v1::WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event
            && scale > 0
            && scale != state.scale_120
        {
            state.scale_120 = scale;
            state.dirty = true;
        }
    }
}

impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, ()> for DockState {
    fn event(
        state: &mut Self,
        layer_surface: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, .. } => {
                layer_surface.ack_configure(serial);
                state.configured = true;
                state.dirty = true;
            }
            zwlr_layer_surface_v1::Event::Closed => {
                state.closed = true;
                state.running = false;
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_callback::WlCallback, ()> for DockState {
    fn event(
        state: &mut Self,
        _: &wl_callback::WlCallback,
        event: wl_callback::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event {
            state.frame_pending = false;
            state.frame_cb = None;
            state.dirty = true;
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for DockState {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities { capabilities } = event
            && let Ok(flags) = capabilities.into_result()
        {
            if flags.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
                let p = seat.get_pointer(qh, ());
                if let Some(mgr) = state.cursor_shape_mgr.as_ref() {
                    state.cursor_shape_dev = Some(mgr.get_pointer(&p, qh, ()));
                }
                state.pointer = Some(p);
            } else if !flags.contains(wl_seat::Capability::Pointer)
                && let Some(p) = state.pointer.take()
            {
                if let Some(dev) = state.cursor_shape_dev.take() {
                    dev.destroy();
                }
                p.release();
            }
            if flags.contains(wl_seat::Capability::Keyboard) && state.keyboard.is_none() {
                state.keyboard = Some(seat.get_keyboard(qh, ()));
            } else if !flags.contains(wl_seat::Capability::Keyboard)
                && let Some(k) = state.keyboard.take()
            {
                k.release();
            }
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for DockState {
    fn event(
        state: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Modifiers { mods_depressed, .. } => {
                state.ctrl_held = (mods_depressed & (1 << 2)) != 0;
                state.alt_held = (mods_depressed & (1 << 3)) != 0;
            }
            wl_keyboard::Event::Key {
                key,
                state: key_state,
                ..
            } => {
                if let Ok(wl_keyboard::KeyState::Pressed) = key_state.into_result() {
                    if key == 1 {
                        // KEY_ESC
                        state.close_popup_requested = true;
                    } else if state.ctrl_held && (key == 13 || key == 12) {
                        // KEY_EQUAL / KEY_MINUS zoom Stack popover
                        if let Some(PopupMode::StackPopover {
                            root_path,
                            current_path,
                            display_as,
                            view_as,
                            sort_by,
                            zoom,
                        }) = state.popup.as_ref().map(|p| p.mode.clone())
                        {
                            let next_z = if key == 13 { zoom + 0.15 } else { zoom - 0.15 };
                            let slot = state
                                .items
                                .iter()
                                .position(|i| matches!(i.kind, TileKind::Stack(_)))
                                .unwrap_or(0);
                            state.request_stack_popover(
                                slot,
                                root_path,
                                current_path,
                                display_as,
                                view_as,
                                sort_by,
                                next_z,
                            );
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_data_offer::WlDataOffer, ()> for DockState {
    fn event(
        state: &mut Self,
        offer: &wl_data_offer::WlDataOffer,
        event: wl_data_offer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_data_offer::Event::Offer { mime_type } = event
            && mime_type == "text/uri-list"
            && let Some(meta) = state.dnd_offers.get_mut(&offer.id())
        {
            meta.has_uri_list = true;
        }
    }
}

impl Dispatch<wl_data_device::WlDataDevice, ()> for DockState {
    fn event(
        state: &mut Self,
        _: &wl_data_device::WlDataDevice,
        event: wl_data_device::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_device::Event::DataOffer { id } => {
                let oid = id.id();
                state.dnd_offers.insert(
                    oid,
                    DndOfferMeta {
                        offer: id,
                        has_uri_list: false,
                    },
                );
            }
            wl_data_device::Event::Enter {
                serial,
                x,
                y,
                id,
                ..
            } => {
                state.dnd_x = x;
                state.dnd_y = y;
                state.active_dnd_offer = id.as_ref().map(|o| o.id());
                if let Some(offer) = id {
                    let has_uri = state
                        .dnd_offers
                        .get(&offer.id())
                        .is_some_and(|m| m.has_uri_list);
                    // Strictly Copy action only — never Move!
                    offer.set_actions(
                        wl_data_device_manager::DndAction::Copy,
                        wl_data_device_manager::DndAction::Copy,
                    );
                    offer.accept(serial, has_uri.then_some("text/uri-list".to_string()));
                }
                if !state.is_hidden_by_fullscreen() {
                    if state.target_revealed {
                        let r = state.main_axis_resting_coord(x, y);
                        state.physics.set_pointer_resting(r);
                        state.last_tick = Instant::now();
                        state.dirty = true;
                    } else {
                        state.set_target_revealed(true);
                    }
                }
            }
            wl_data_device::Event::Motion { x, y, .. } => {
                state.dnd_x = x;
                state.dnd_y = y;
                if state.target_revealed && !state.is_hidden_by_fullscreen() {
                    let r = state.main_axis_resting_coord(x, y);
                    state.physics.set_pointer_resting(r);
                    state.last_tick = Instant::now();
                    state.dirty = true;
                }
            }
            wl_data_device::Event::Leave => {
                if let Some(oid) = state.active_dnd_offer.take()
                    && let Some(meta) = state.dnd_offers.remove(&oid)
                {
                    meta.offer.destroy();
                }
                state.physics.pointer_leave();
                state.dirty = true;
            }
            wl_data_device::Event::Selection { id } => {
                // Destroy non-active offers sent solely for clipboard selection so
                // dnd_offers stays bounded to active drag operations.
                if let Some(offer) = id {
                    let oid = offer.id();
                    if state.active_dnd_offer.as_ref() != Some(&oid) {
                        state.dnd_offers.remove(&oid);
                        offer.destroy();
                    }
                }
            }
            wl_data_device::Event::Drop => {
                if let Some(oid) = state.active_dnd_offer.take()
                    && let Some(meta) = state.dnd_offers.remove(&oid)
                    && meta.has_uri_list
                    && let Ok((read_fd, write_fd)) = create_nonblocking_pipe()
                {
                    use std::os::fd::AsFd;
                    meta.offer.receive("text/uri-list".to_string(), write_fd.as_fd());
                    drop(write_fd);
                    let target_slot = state.hit_test_tile(state.dnd_x, state.dnd_y);
                    let target_item = target_slot.and_then(|s| state.items.get(s));
                    state.pending_dnd_reads.push(PendingDndRead {
                        read_fd,
                        offer: meta.offer,
                        target_key: target_item.map(|i| i.key.clone()),
                        target_kind: target_item.map(|i| i.kind.clone()),
                        target_zone: target_item.map(|i| i.zone),
                        buf: Vec::new(),
                    });
                }
            }
            _ => {}
        }
    }

    wayland_client::event_created_child!(DockState, wl_data_device::WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (wl_data_offer::WlDataOffer, ()),
    ]);
}

impl Dispatch<wl_pointer::WlPointer, ()> for DockState {
    fn event(
        state: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                serial,
                surface,
                surface_x,
                surface_y,
            } => {
                state.last_pointer_serial = serial;
                if let Some(p) = state.popup.as_ref()
                    && p.wl_surface.id() == surface.id()
                {
                    state.pointer_on_popup = true;
                    return;
                }
                state.pointer_inside = true;
                state.pointer_x = surface_x;
                state.pointer_y = surface_y;
                if !state.is_hidden_by_fullscreen() {
                    if state.target_revealed {
                        let r = state.main_axis_resting_coord(surface_x, surface_y);
                        state.physics.set_pointer_resting(r);
                        state.last_tick = Instant::now();
                        state.dirty = true;
                    } else {
                        state.pending_reveal_timer = true;
                    }
                }
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                if state.pointer_on_popup {
                    let mut changed = false;
                    if let Some(p) = state.popup.as_mut() {
                        let mut next_hover = None;
                        for (i, row) in p.rows.iter().enumerate() {
                            if row.pod.kind == 1 || row.pod.kind == 2 {
                                continue;
                            }
                            if surface_x as f32 >= row.pod.x
                                && surface_x as f32 <= row.pod.x + row.pod.w
                                && surface_y as f32 >= row.pod.y
                                && surface_y as f32 <= row.pod.y + row.pod.h
                            {
                                next_hover = Some(i);
                                break;
                            }
                        }
                        if next_hover != p.hovered_row {
                            for (i, row) in p.rows.iter_mut().enumerate() {
                                row.pod.hovered = next_hover == Some(i);
                            }
                            p.hovered_row = next_hover;
                            changed = true;
                        }
                    }
                    if changed {
                        state.repaint_popup();
                    }
                    return;
                }

                state.pointer_x = surface_x;
                state.pointer_y = surface_y;

                // Promote pending pinned-app drag once threshold exceeded.
                if let Some(pd) = state.pending_drag.clone() {
                    let dist = ((surface_x - pd.start_x).powi(2) + (surface_y - pd.start_y).powi(2)).sqrt();
                    if dist > DRAG_THRESHOLD_PX {
                        // Promote current app-zone order into pinned_apps if the dragged
                        // icon isn't pinned yet, so holding & dragging ANY app icon works!
                        let has_key = state.config_mgr.config().pinned_apps.iter().any(|p| {
                            p.desktop_id
                                .as_deref()
                                .is_some_and(|id| id.eq_ignore_ascii_case(&pd.key))
                        });
                        if !has_key {
                            let app_keys: Vec<String> = state
                                .items
                                .iter()
                                .filter(|i| i.kind == TileKind::App && i.zone == TileZone::Apps)
                                .map(|i| i.key.clone())
                                .collect();
                            for k in app_keys {
                                state.config_mgr.pin_app(&k);
                            }
                        }
                        let pinned_from = state
                            .config_mgr
                            .config()
                            .pinned_apps
                            .iter()
                            .position(|p| {
                                p.desktop_id
                                    .as_deref()
                                    .is_some_and(|id| id.eq_ignore_ascii_case(&pd.key))
                            });
                        state.pending_drag = None;
                        if let Some(from) = pinned_from {
                            state.active_drag = Some(ActiveDrag::PinnedApp {
                                key: pd.key,
                                pinned_from: from,
                                cur_x: surface_x,
                                cur_y: surface_y,
                                off_dock: false,
                            });
                            state.update_cursor_shape(wp_cursor_shape_device_v1::Shape::Grabbing);
                        }
                    }
                }

                if let Some(drag) = state.active_drag.clone() {
                    match drag {
                        ActiveDrag::Divider {
                            start_x,
                            start_y,
                            start_size,
                            ..
                        } => {
                            let delta = match state.edge {
                                DockEdge::Bottom => start_y - surface_y,
                                DockEdge::Top => surface_y - start_y,
                                DockEdge::Left => surface_x - start_x,
                                DockEdge::Right => start_x - surface_x,
                            };
                            let next_size = (start_size as f64 + delta).round().clamp(16.0, 128.0) as u32;
                            state.active_drag = Some(ActiveDrag::Divider {
                                start_x,
                                start_y,
                                start_size,
                                current_size: next_size,
                            });
                            state.config_mgr.set_tile_size(next_size);
                            state.physics.set_config(build_physics_config(state.config_mgr.config()));
                            state.maybe_update_surface_layout();
                            state.dirty = true;
                            return;
                        }
                        ActiveDrag::PinnedApp {
                            key,
                            pinned_from,
                            off_dock: was_off,
                            ..
                        } => {
                            let cross_out = match state.edge {
                                DockEdge::Bottom => (state.layout.logical_h as f64 - state.layout.resting_capsule_thick as f64) - surface_y,
                                DockEdge::Top => surface_y - state.layout.resting_capsule_thick as f64,
                                DockEdge::Left => surface_x - state.layout.resting_capsule_thick as f64,
                                DockEdge::Right => (state.layout.logical_w as f64 - state.layout.resting_capsule_thick as f64) - surface_x,
                            };
                            let off_dock = cross_out >= DRAG_OFF_REMOVE_PX;
                            let r = state.main_axis_resting_coord(surface_x, surface_y);
                            let mut next_from = pinned_from;
                            if !off_dock {
                                let max_pinned = state.config_mgr.config().pinned_apps.len();
                                if max_pinned > 1 {
                                    let target_idx = state
                                        .physics
                                        .resting_insertion_index(r)
                                        .min(max_pinned - 1);
                                    if target_idx != pinned_from
                                        && {
                                            state.snapshot_tile_positions_for_slide();
                                            state.config_mgr.reorder_pinned(pinned_from, target_idx)
                                        }
                                    {
                                        next_from = target_idx;
                                        state.sync_items();
                                    }
                                }
                            }
                            state.active_drag = Some(ActiveDrag::PinnedApp {
                                key,
                                pinned_from: next_from,
                                cur_x: surface_x,
                                cur_y: surface_y,
                                off_dock,
                            });
                            if off_dock && !was_off {
                                if let Some(slot) = state.hovered_slot {
                                    state.request_tooltip(slot, true);
                                }
                            } else if !off_dock && was_off {
                                state.close_popup_requested = true;
                            }
                            state.physics.set_pointer_resting(r);
                            state.dirty = true;
                            return;
                        }
                    }
                }

                if state.target_revealed && !state.is_hidden_by_fullscreen() {
                    let r = state.main_axis_resting_coord(surface_x, surface_y);
                    state.physics.set_pointer_resting(r);
                    state.last_tick = Instant::now();
                    state.dirty = true;

                    let div_hit = state.hit_test_divider(surface_x, surface_y);
                    if let Some(d_idx) = div_hit
                        && state.dividers.get(d_idx).is_some_and(|d| d.resizable)
                    {
                        if state.hovered_divider != Some(d_idx) {
                            state.hovered_divider = Some(d_idx);
                            let shape = if state.edge.is_horizontal() {
                                wp_cursor_shape_device_v1::Shape::NsResize
                            } else {
                                wp_cursor_shape_device_v1::Shape::EwResize
                            };
                            state.update_cursor_shape(shape);
                            if !state.popup_is_grabbing() {
                                state.close_popup_requested = true;
                            }
                        }
                        return;
                    } else if state.hovered_divider.take().is_some() {
                        state.update_cursor_shape(wp_cursor_shape_device_v1::Shape::Default);
                    }

                    let tile_hit = state.hit_test_tile(surface_x, surface_y);
                    if tile_hit != state.hovered_slot {
                        state.hovered_slot = tile_hit;
                        if !state.popup_is_grabbing() {
                            if let Some(slot) = tile_hit {
                                state.request_tooltip(slot, false);
                            } else {
                                state.close_popup_requested = true;
                            }
                        }
                    }
                }
            }
            wl_pointer::Event::Button {
                serial,
                button,
                state: btn_state,
                ..
            } => {
                state.last_pointer_serial = serial;
                let Ok(bs) = btn_state.into_result() else {
                    return;
                };
                if state.pointer_on_popup {
                    if bs == wl_pointer::ButtonState::Pressed && button == BTN_LEFT {
                        let action = state
                            .popup
                            .as_ref()
                            .and_then(|p| p.hovered_row.and_then(|i| p.rows.get(i)))
                            .map(|r| r.action.clone());
                        if let Some(act) = action {
                            state.execute_popup_action(act);
                        }
                    }
                    return;
                }
                match (bs, button) {
                    (wl_pointer::ButtonState::Pressed, BTN_RIGHT) => {
                        if let Some(slot) = state.hit_test_tile(state.pointer_x, state.pointer_y) {
                            state.request_context_menu(slot);
                        }
                    }
                    (wl_pointer::ButtonState::Pressed, BTN_MIDDLE) => {
                        if let Some(slot) = state.hit_test_tile(state.pointer_x, state.pointer_y)
                            && let Some(item) = state.items.get(slot)
                            && let TileKind::MinimizedWindow(ref addr) = item.kind
                        {
                            let addr = addr.clone();
                            if let Some(client) = state.hypr_client.as_ref() {
                                if let Err(err) = client.close_window(&addr) {
                                    eprintln!("close_window failed for {addr}: {err}");
                                } else {
                                    remove_thumbnail(&addr);
                                    state.thumb_generations.remove(&addr);
                                }
                            }
                        }
                    }
                    (wl_pointer::ButtonState::Pressed, BTN_LEFT) => {
                        if state.popup_is_grabbing() {
                            state.close_popup_requested = true;
                            return;
                        }
                        if let Some(d_idx) = state.hit_test_divider(state.pointer_x, state.pointer_y)
                            && state.dividers.get(d_idx).is_some_and(|d| d.resizable)
                        {
                            let sz = state.config_mgr.config().layout.tile_size;
                            state.active_drag = Some(ActiveDrag::Divider {
                                start_x: state.pointer_x,
                                start_y: state.pointer_y,
                                start_size: sz,
                                current_size: sz,
                            });
                            return;
                        }
                        let slot = state.hit_test_tile(state.pointer_x, state.pointer_y);
                        state.pressed_slot = slot;
                        if let Some(s) = slot
                            && let Some(item) = state.items.get(s)
                            && item.kind == TileKind::App
                            && item.zone == TileZone::Apps
                        {
                            state.pending_drag = Some(PendingDrag {
                                key: item.key.clone(),
                                start_x: state.pointer_x,
                                start_y: state.pointer_y,
                            });
                        }
                        state.dirty = true;
                    }
                    (wl_pointer::ButtonState::Released, BTN_LEFT) => {
                        state.pending_drag = None;
                        if let Some(drag) = state.active_drag.take() {
                            state.pressed_slot = None;
                            state.update_cursor_shape(wp_cursor_shape_device_v1::Shape::Default);
                            match drag {
                                ActiveDrag::Divider { current_size, .. } => {
                                    state.config_mgr.set_tile_size(current_size);
                                    let _ = state.config_mgr.save_atomic();
                                    state.ensure_icon_atlas();
                                    state.dirty = true;
                                }
                                ActiveDrag::PinnedApp {
                                    key,
                                    pinned_from,
                                    cur_x,
                                    cur_y,
                                    off_dock,
                                } => {
                                    state.close_popup_requested = true;
                                    if off_dock {
                                        if state.config_mgr.unpin_app(&key) {
                                            let _ = state.config_mgr.save_atomic();
                                            state.trigger_poof(cur_x as f32, cur_y as f32);
                                            state
                                                .sounds
                                                .play(SoundEvent::Poof, &state.config_mgr.config().sounds);
                                            state.sync_items();
                                        }
                                    } else {
                                        let r = state.main_axis_resting_coord(cur_x, cur_y);
                                        let max_pinned = state.config_mgr.config().pinned_apps.len();
                                        if max_pinned > 1 {
                                            let to_idx = state
                                                .physics
                                                .resting_insertion_index(r)
                                                .min(max_pinned - 1);
                                            if to_idx != pinned_from {
                                                state.snapshot_tile_positions_for_slide();
                                                state.config_mgr.reorder_pinned(pinned_from, to_idx);
                                            }
                                        }
                                        state.seed_drag_release_slide(&key, cur_x, cur_y);
                                        let _ = state.config_mgr.save_atomic();
                                        state.sync_items();
                                    }
                                }
                            }
                            return;
                        }
                        if let Some(slot) = state.pressed_slot.take() {
                            state.handle_tile_click(slot);
                            state.dirty = true;
                        }
                    }
                    _ => {}
                }
            }
            wl_pointer::Event::Leave { surface, .. } => {
                if let Some(p) = state.popup.as_ref()
                    && p.wl_surface.id() == surface.id()
                {
                    state.pointer_on_popup = false;
                    return;
                }
                state.pointer_inside = false;
                state.pressed_slot = None;
                state.hovered_slot = None;
                state.hovered_divider = None;
                state.pending_drag = None;
                state.update_cursor_shape(wp_cursor_shape_device_v1::Shape::Default);
                if !state.popup_is_grabbing() && state.active_drag.is_none() {
                    state.close_popup_requested = true;
                }
                state.physics.pointer_leave();
                state.last_tick = Instant::now();
                state.dirty = true;
                if !state.should_stay_open() {
                    state.pending_hide_timer = true;
                }
            }
            wl_pointer::Event::Axis {
                axis, value, ..
            } => {
                if state.pointer_on_popup
                    && state.ctrl_held
                    && matches!(axis, WEnum::Value(wl_pointer::Axis::VerticalScroll))
                    && let Some(PopupMode::StackPopover {
                        root_path,
                        current_path,
                        display_as,
                        view_as,
                        sort_by,
                        zoom,
                    }) = state.popup.as_ref().map(|p| p.mode.clone())
                {
                    let delta = if value < 0.0 { 0.15 } else { -0.15 };
                    let slot = state
                        .items
                        .iter()
                        .position(|i| matches!(i.kind, TileKind::Stack(_)))
                        .unwrap_or(0);
                    state.request_stack_popover(
                        slot,
                        root_path,
                        current_path,
                        display_as,
                        view_as,
                        sort_by,
                        zoom + delta,
                    );
                }
            }
            _ => {}
        }
    }
}

pub fn run(cli: DockRunConfig) -> Result<(), Box<dyn std::error::Error>> {
    let config_path = default_config_path();
    let matugen_path = default_matugen_path();
    let (config_mgr, warn) = ConfigManager::load_or_default(config_path.clone());
    if let Some(w) = warn {
        eprintln!("dock-config warning: {w}");
    }
    let matugen_rgb = load_default_accent_rgb();
    let desktop_index = DesktopIndex::load_default();
    let trash = default_trash_dir();
    let trash_dirty_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));

    let hypr_client = HyprlandClient::new().ok();
    let mut tracker = WindowTracker::new();
    if let Some(client) = hypr_client.as_ref() {
        let clients = client.clients().unwrap_or_default();
        let active_addr = client.active_window().ok().flatten().map(|c| c.address);
        let fs = client.active_workspace_fullscreen().unwrap_or(false);
        tracker.sync_snapshot(clients, active_addr.as_deref(), fs);
    }

    let conn = Connection::connect_to_env()?;
    let (globals, event_queue) = registry_queue_init::<DockState>(&conn)?;
    let qh = event_queue.handle();

    let mut state = DockState::new(
        cli.clone(),
        config_mgr,
        matugen_rgb,
        desktop_index,
        hypr_client,
        tracker,
        trash.clone(),
        trash_dirty_flag.clone(),
    );
    state.qh = Some(qh.clone());

    let compositor: wl_compositor::WlCompositor = globals.bind(&qh, 4..=6, ())?;
    let layer_shell: zwlr_layer_shell_v1::ZwlrLayerShellV1 = globals.bind(&qh, 1..=4, ())?;
    let shm: Option<wl_shm::WlShm> = globals.bind(&qh, 1..=1, ()).ok();
    let xdg_wm_base: Option<xdg_wm_base::XdgWmBase> = globals.bind(&qh, 1..=6, ()).ok();
    let seat: Option<wl_seat::WlSeat> = globals.bind(&qh, 1..=9, ()).ok();
    let viewporter: Option<wp_viewporter::WpViewporter> = globals.bind(&qh, 1..=1, ()).ok();
    let fractional_mgr: Option<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1> =
        globals.bind(&qh, 1..=1, ()).ok();
    let bg_effect_mgr: Option<ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1> =
        globals.bind(&qh, 1..=1, ()).ok();
    let cursor_shape_mgr: Option<wp_cursor_shape_manager_v1::WpCursorShapeManagerV1> =
        globals.bind(&qh, 1..=1, ()).ok();
    let data_device_mgr: Option<wl_data_device_manager::WlDataDeviceManager> =
        globals.bind(&qh, 3..=3, ()).ok();

    state.capture_caps = globals.contents().with_list(|list| {
        let has = |iface: &str| list.iter().any(|g| g.interface == iface);
        PreviewCaptureCaps {
            has_foreign_toplevel_list: has("ext_foreign_toplevel_list_v1"),
            has_capture_source: has("ext_foreign_toplevel_image_capture_source_manager_v1"),
            has_copy_capture: has("ext_image_copy_capture_manager_v1"),
            has_linux_dmabuf: has("zwp_linux_dmabuf_v1"),
        }
    });

    state.has_viewporter = viewporter.is_some();
    state.has_fractional_scale = fractional_mgr.is_some();
    state.has_bg_effect = bg_effect_mgr.is_some();
    state.glass_tier = GlassTier::detect(
        state.config_mgr.config().accessibility.reduce_transparency,
        state.has_bg_effect,
    );

    if let (Some(ddm), Some(s)) = (data_device_mgr.as_ref(), seat.as_ref()) {
        state.data_device = Some(ddm.get_data_device(s, &qh, ()));
    }

    let wl_surface = compositor.create_surface(&qh, ());
    let layer_surface = layer_shell.get_layer_surface(
        &wl_surface,
        None,
        zwlr_layer_shell_v1::Layer::Top,
        "hyprlithic-dock".to_string(),
        &qh,
        (),
    );

    layer_surface.set_anchor(edge_anchor(state.edge));
    layer_surface.set_size(state.layout.logical_w as u32, state.layout.logical_h as u32);
    let exclusive_zone = if state.reserves_exclusive_zone() {
        (state.layout.resting_capsule_thick + state.layout.edge_margin) as i32
    } else {
        0
    };
    layer_surface.set_exclusive_zone(exclusive_zone);
    state.last_exclusive_zone = Some(exclusive_zone);
    layer_surface.set_keyboard_interactivity(zwlr_layer_surface_v1::KeyboardInteractivity::None);

    let viewport = viewporter.map(|vp| vp.get_viewport(&wl_surface, &qh, ()));
    let _frac_scale = fractional_mgr.map(|fm| fm.get_fractional_scale(&wl_surface, &qh, ()));
    let bg_effect = bg_effect_mgr
        .as_ref()
        .map(|bm| bm.get_background_effect(&wl_surface, &qh, ()));

    state.compositor = Some(compositor);
    state.shm = shm;
    state.xdg_wm_base = xdg_wm_base;
    state.seat = seat;
    state.cursor_shape_mgr = cursor_shape_mgr;
    state.surface = Some(wl_surface.clone());
    state.layer_surface = Some(layer_surface.clone());
    state.viewport = viewport;
    state.bg_effect_mgr = bg_effect_mgr;
    state.bg_effect = bg_effect;

    let init_cap = state.layout.capsule_region(state.reveal_spring.value() as f32);
    state.apply_input_and_blur_regions(&qh, init_cap);
    wl_surface.commit();

    let mut event_loop: EventLoop<'_, DockState> = EventLoop::try_new()?;
    let loop_handle = event_loop.handle();

    let wl_source = WaylandSource::new(conn.clone(), event_queue);
    loop_handle.insert_source(wl_source, |_, queue, state| queue.dispatch_pending(state))?;

    let signals = Signals::new(&[Signal::SIGINT, Signal::SIGTERM])?;
    loop_handle.insert_source(signals, |_, _, state| {
        state.running = false;
    })?;

    // Non-blocking ping wakeup for config/matugen, D-Bus, and Trash watchers (zero polling).
    let (ping, ping_source) = make_ping()?;
    let wakeup: WakeupCallback = Arc::new(move || ping.ping());
    loop_handle.insert_source(ping_source, |_, _, state| {
        state.drain_async_channels();
    })?;

    let (cfg_tx, cfg_rx) = mpsc::channel();
    state.cfg_rx = Some(cfg_rx);
    let mut cfg_watcher = if cli.smoke_test {
        None
    } else {
        DockConfigWatcher::start_with_wakeup(
            Some(config_path),
            Some(matugen_path),
            cfg_tx,
            Some(wakeup.clone()),
        )
        .ok()
    };

    let (dbus_tx, dbus_rx) = mpsc::channel();
    state.dbus_rx = Some(dbus_rx);
    let mut dbus_monitor = if cli.smoke_test {
        None
    } else {
        DbusMonitor::spawn(dbus_tx, Some(wakeup.clone())).ok()
    };

    let mut trash_watcher = if cli.smoke_test {
        None
    } else {
        let flag = trash_dirty_flag.clone();
        let wake = wakeup.clone();
        TrashWatcher::start(
            &trash,
            Arc::new(move || {
                flag.store(true, std::sync::atomic::Ordering::Release);
                wake();
            }),
        )
        .ok()
    };

    // Control socket ($XDG_RUNTIME_DIR/hyprlithic-dock.sock) integrated directly into epoll.
    if !cli.smoke_test
        && let Ok(ctl_srv) = CtlServer::bind_default()
        && let Ok(listener_clone) = ctl_srv.listener().try_clone()
    {
        state.ctl_server = Some(ctl_srv);
        let generic = Generic::new(listener_clone, Interest::READ, Mode::Level);
        let _ = loop_handle.insert_source(generic, |_, _, state| {
            let pending = state
                .ctl_server
                .as_ref()
                .map(|s| s.accept_pending())
                .unwrap_or_default();
            for (cmd, responder) in pending {
                let reply = state.handle_ctl_command(cmd);
                let _ = responder.reply(&reply);
            }
            Ok(PostAction::Continue)
        });
    }

    // Attach Hyprland .socket2.sock directly into calloop epoll.
    if let Ok(Some(mut hypr_stream)) = HyprlandEventStream::connect() {
        let fd_clone = hypr_stream.stream().try_clone()?;
        let generic = Generic::new(fd_clone, Interest::READ, Mode::Level);
        loop_handle.insert_source(generic, move |_, _, state| match hypr_stream.read_events() {
            Ok(events) => {
                if !events.is_empty() {
                    state.handle_hypr_events(events);
                }
                Ok(PostAction::Continue)
            }
            Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => Ok(PostAction::Remove),
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => Ok(PostAction::Continue),
            Err(_) => Ok(PostAction::Remove),
        })?;
    }

    while !state.configured && state.running {
        event_loop.dispatch(Some(Duration::from_millis(250)), &mut state)?;
    }

    if !state.running {
        if let Some(mut w) = cfg_watcher.take() {
            w.stop();
        }
        if let Some(mut m) = dbus_monitor.take() {
            m.stop();
        }
        if let Some(mut t) = trash_watcher.take() {
            t.stop();
        }
        return Ok(());
    }

    let mut renderer = new_dock_renderer();
    let display_ptr = conn.backend().display_ptr() as usize;
    let surface_ptr = wl_surface.id().as_ptr() as usize;
    let (buf_w, buf_h) = state.layout.buffer_size(state.scale_120);

    if !renderer.pin_mut().init_display(display_ptr) {
        return Err(format!("init_display failed: {}", renderer.last_error()).into());
    }
    if !renderer.pin_mut().create_surface(surface_ptr, buf_w, buf_h) {
        return Err(format!("create_surface failed: {}", renderer.last_error()).into());
    }

    state.renderer = Some(renderer);
    state.ensure_icon_atlas();
    state.dirty = true;

    if cli.bounce_demo && !state.items.is_empty() {
        state.physics.start_bounce(0);
    }

    if cli.smoke_test {
        let index_len = state.matcher.index().len();
        assert!(index_len > 0, "expected real Ubuntu .desktop index entries");

        let tb_match = state.matcher.resolve("thunderbird-esr", None);
        if state.matcher.index().get("thunderbird_thunderbird").is_some() {
            assert_eq!(tb_match.desktop_id(), Some("thunderbird_thunderbird"));
        }
        let tb_id = tb_match.desktop_id().unwrap_or("fallback").to_string();
        let live_clients = state.tracker.clients().count();

        // 1. Pill-only hidden state.
        state.fullscreen_active = false;
        state.reveal_spring.snap(0.0);
        state.target_revealed = false;
        assert!(state.render_now(&qh, false));

        // 2. Revealed + magnified hover + dividers + badge/progress/minimized + poof burst.
        state.reveal_spring.snap(1.0);
        state.target_revealed = true;
        state.physics.set_pointer_resting(0.0);
        for _ in 0..90 {
            state.physics.step(1.0 / 165.0, 1.0);
        }
        assert!(!state.dividers.is_empty(), "expected zone divider between Apps and Trash");
        if let Some(first) = state.items.get_mut(0) {
            first.badge_count = 3;
            first.badge_visible = true;
            first.progress = 0.65;
            first.progress_visible = true;
        }
        if let Some(second) = state.items.get_mut(1) {
            second.badge_count = 125;
            second.badge_visible = true;
            second.is_minimized = true;
            second.is_urgent = true;
        }
        state.poof_active = true;
        state.poof_x = state.layout.logical_w as f32 * 0.5;
        state.poof_y = 40.0;
        state.poof_progress = 0.45;
        for style in [
            IconStyle::Default,
            IconStyle::Dark,
            IconStyle::ClearLight,
            IconStyle::ClearDark,
            IconStyle::TintedLight,
            IconStyle::TintedDark,
        ] {
            state.icon_style = style;
            assert!(state.render_now(&qh, false));
        }
        state.poof_active = false;

        // 3. Test Cairo/Pango popup painting into temporary shm buffer (then drop immediately).
        let (tw, th, tspec) = build_tooltip_spec(
            "Firefox",
            false,
            state.scale_120,
            state.appearance,
            state.edge as u8,
            false,
            false,
        );
        assert!(tw > 0.0 && th > 0.0);
        let mut tmp_shm = ShmPopupBuffer::allocate(tspec.width_px, tspec.height_px)?;
        assert!(tmp_shm.paint(&tspec, &[], &[]));
        drop(tmp_shm);

        // 4. Test Trash empty/full icon synthesis + ctl socket round-trip + genie icon rects JSON.
        let trash_e = generate_trash_icon_rgba8(false, 64);
        let trash_f = generate_trash_icon_rgba8(true, 64);
        assert_ne!(trash_e, trash_f);
        let test_sock = std::env::temp_dir().join(format!(
            "hyprlithic-dock-smoke-{}.sock",
            std::process::id()
        ));
        let test_rects = std::env::temp_dir().join(format!(
            "hyprlithic-dock-smoke-{}.json",
            std::process::id()
        ));
        let srv = CtlServer::bind_path(test_sock.clone())?;
        let sock_clone = test_sock.clone();
        let client_th = std::thread::spawn(move || {
            dock_ipc::send_ctl_command_to(&sock_clone, CtlCommand::Status)
        });
        let mut accepted = Vec::new();
        for _ in 0..50 {
            accepted = srv.accept_pending();
            if !accepted.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(accepted.len(), 1);
        let (cmd, resp) = accepted.remove(0);
        assert_eq!(cmd, CtlCommand::Status);
        let _ = resp.reply(&state.handle_ctl_command(cmd));
        let reply = client_th.join().expect("ctl thread")?;
        assert!(reply.starts_with("ok tier="));
        drop(srv);
        write_icon_rects_json(&test_rects, &[IconRect::new("kitty", 10.0, 20.0, 48.0, 48.0)])?;
        assert!(test_rects.is_file());
        let _ = std::fs::remove_file(&test_rects);

        // 5. Fullscreen hide empties both input and blur regions.
        state.fullscreen_active = true;
        state.reveal_spring.snap(0.0);
        state.target_revealed = false;
        assert!(state.render_now(&qh, false));
        assert_eq!(state.last_input_region, Some(RectI32::EMPTY));
        if state.has_bg_effect {
            assert_eq!(state.last_blur_region, Some(RectI32::EMPTY));
        }
        conn.flush()?;

        let r = state.renderer.as_ref().expect("renderer present");
        println!(
            "Phase 4 smoke OK | tier={} | capture={} | dmabuf={} | desktop_entries={} | thunderbird-esr={} | live_clients={} | tiles={} | dividers={} | trash={} | unique_icons={} | atlas={}px | edge={:?} | gpu={} | swap_interval_zero={} | frames={}",
            state.glass_tier.as_str(),
            state.capture_caps.summary(),
            r.supports_dmabuf_import(),
            index_len,
            tb_id,
            live_clients,
            state.tile_pods.len(),
            state.dividers.len(),
            state.trash_count,
            state.atlas_slots.len(),
            r.atlas_slot_px(),
            state.edge,
            r.gl_renderer(),
            r.swap_interval_zero(),
            r.frame_count(),
        );
        state.running = false;
    }

    while state.running {
        state.drain_async_channels();
        state.flush_popup_lifecycle();
        state.flush_dnd_reads(&loop_handle);
        state.flush_timers(&loop_handle);
        if state.dirty && !state.frame_pending {
            state.render_now(&qh, true);
            let _ = conn.flush();
        }
        event_loop.dispatch(None, &mut state)?;
    }

    if let Some(p) = state.popup.take() {
        p.destroy();
    }
    if let Some(mut w) = cfg_watcher.take() {
        w.stop();
    }
    if let Some(mut m) = dbus_monitor.take() {
        m.stop();
    }
    if let Some(mut t) = trash_watcher.take() {
        t.stop();
    }
    state.ctl_server.take();
    if let Some(mut r) = state.renderer.take() {
        r.pin_mut().shutdown();
    }
    drop(state.frame_cb.take());
    if let Some(bg) = state.bg_effect.take() {
        bg.destroy();
    }
    if let Some(vp) = state.viewport.take() {
        vp.destroy();
    }
    if let Some(ls) = state.layer_surface.take() {
        ls.destroy();
    }
    if let Some(s) = state.surface.take() {
        s.destroy();
    }
    let _ = conn.roundtrip();
    Ok(())
}
