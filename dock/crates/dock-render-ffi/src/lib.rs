#[cxx::bridge(namespace = "hyprlithic::dock")]
pub mod ffi {
    /// Material variant corresponding to macOS 26 Tahoe Liquid Glass settings.
    #[repr(u8)]
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum GlassMaterial {
        Regular = 0,
        Clear = 1,
        Tinted = 2,
        Solid = 3,
    }

    /// Independent icon styling axis (macOS 26 Tahoe six-mode system).
    #[repr(u8)]
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum IconStyle {
        Default = 0,
        Dark = 1,
        ClearLight = 2,
        ClearDark = 3,
        TintedLight = 4,
        TintedDark = 5,
    }

    #[repr(u8)]
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum ThemeAppearance {
        Light = 0,
        Dark = 1,
    }

    /// Zero-copy per-frame POD snapshot passed from Rust into C++23 GLES3 renderer.
    #[derive(Debug, Clone, Copy)]
    pub struct DockFramePod {
        pub buffer_width: i32,
        pub buffer_height: i32,
        pub logical_width: f32,
        pub logical_height: f32,
        pub scale: f32,
        pub capsule_x: f32,
        pub capsule_y: f32,
        pub capsule_w: f32,
        pub capsule_h: f32,
        pub capsule_radius: f32,
        pub capsule_opacity: f32,
        pub pill_x: f32,
        pub pill_y: f32,
        pub pill_w: f32,
        pub pill_h: f32,
        pub pill_opacity: f32,
        pub poof_x: f32,
        pub poof_y: f32,
        pub poof_progress: f32,
        pub poof_active: bool,
        pub pointer_x: f32,
        pub pointer_y: f32,
        pub clear_r: f32,
        pub clear_g: f32,
        pub clear_b: f32,
        pub clear_a: f32,
        pub tint_r: f32,
        pub tint_g: f32,
        pub tint_b: f32,
        pub material: GlassMaterial,
        pub icon_style: IconStyle,
        pub appearance: ThemeAppearance,
        pub edge: u8,
        pub reduce_transparency: bool,
        pub increase_contrast: bool,
        pub show_indicators: bool,
        pub dim_minimized: bool,
    }

    /// Zero-copy per-tile POD entry aligned with resting-space physics output.
    #[derive(Debug, Clone, Copy)]
    pub struct RenderTilePod {
        pub x: f32,
        pub y: f32,
        pub size: f32,
        pub bounce_offset_y: f32,
        pub opacity: f32,
        pub progress: f32,
        pub atlas_slot: u32,
        pub badge_count: i32,
        pub is_running: bool,
        pub is_focused: bool,
        pub is_pressed: bool,
        pub badge_visible: bool,
        pub progress_visible: bool,
        pub is_minimized: bool,
        pub is_urgent: bool,
    }

    /// Zero-copy 1 logical px zone divider rectangle inside the glass capsule.
    #[derive(Debug, Clone, Copy)]
    pub struct RenderDividerPod {
        pub x: f32,
        pub y: f32,
        pub w: f32,
        pub h: f32,
    }

    /// Popup painting specification rendered via Cairo/Pango into `wl_shm`.
    #[derive(Debug, Clone)]
    pub struct PopupPaintPod {
        pub width_px: i32,
        pub height_px: i32,
        pub logical_w: f32,
        pub logical_h: f32,
        pub scale: f32,
        pub kind: u8,       // 0=Tooltip, 1=RemoveTag, 2=Menu, 3=StackFan, 4=StackGrid, 5=StackList, 6=Preview
        pub appearance: u8, // 0=Light, 1=Dark
        pub edge: u8,       // 0=Bottom, 1=Left, 2=Right, 3=Top
        pub reduce_transparency: bool,
        pub increase_contrast: bool,
        pub title: String,
        pub preview_w: i32,
        pub preview_h: i32,
    }

    /// Single row/tile item inside a popup menu or Stacks popover.
    #[derive(Debug, Clone)]
    pub struct PopupRowPod {
        pub x: f32,
        pub y: f32,
        pub w: f32,
        pub h: f32,
        pub kind: u8, // 0=Action, 1=Separator, 2=Header, 3=Check, 4=DirItem, 5=FileItem
        pub hovered: bool,
        pub checked: bool,
        pub label: String,
        pub hint: String,
    }

    unsafe extern "C++" {
        include!("dock_renderer_bridge.hpp");
        include!("popup_cairo.hpp");

        type DockRenderer;

        fn new_dock_renderer() -> UniquePtr<DockRenderer>;
        fn paint_popup_argb32(
            spec: &PopupPaintPod,
            rows: &[PopupRowPod],
            preview_rgba: &[u8],
            out_argb: &mut [u8],
        ) -> bool;

        fn init_display(self: Pin<&mut DockRenderer>, wl_display_ptr: usize) -> bool;
        fn create_surface(
            self: Pin<&mut DockRenderer>,
            wl_surface_ptr: usize,
            width_px: i32,
            height_px: i32,
        ) -> bool;
        fn resize_surface(self: Pin<&mut DockRenderer>, width_px: i32, height_px: i32);
        fn destroy_surface(self: Pin<&mut DockRenderer>);
        fn shutdown(self: Pin<&mut DockRenderer>);

        fn init_icon_atlas(self: Pin<&mut DockRenderer>, slot_px: i32, max_slots: i32) -> bool;
        fn upload_icon_rgba8(
            self: Pin<&mut DockRenderer>,
            slot: u32,
            src_w: i32,
            src_h: i32,
            src_rgba: &[u8],
        ) -> bool;

        fn render_frame(
            self: Pin<&mut DockRenderer>,
            frame: &DockFramePod,
            dividers: &[RenderDividerPod],
            tiles: &[RenderTilePod],
        ) -> bool;

        fn supports_dmabuf_import(&self) -> bool;

        fn is_ready(&self) -> bool;
        fn has_surface(&self) -> bool;
        fn swap_interval_zero(&self) -> bool;
        fn atlas_slot_px(&self) -> i32;
        fn frame_count(&self) -> u64;

        fn gl_vendor(&self) -> String;
        fn gl_renderer(&self) -> String;
        fn gl_version(&self) -> String;
        fn last_error(&self) -> String;
    }
}

pub use cxx::UniquePtr;
pub use ffi::{
    DockFramePod, DockRenderer, GlassMaterial, IconStyle, PopupPaintPod, PopupRowPod,
    RenderDividerPod, RenderTilePod, ThemeAppearance, new_dock_renderer, paint_popup_argb32,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renderer_initial_state_and_null_guards() {
        let mut renderer = new_dock_renderer();
        assert!(!renderer.is_ready());
        assert!(!renderer.has_surface());
        assert!(!renderer.swap_interval_zero());
        assert_eq!(renderer.frame_count(), 0);

        assert!(!renderer.pin_mut().init_display(0));
        assert!(!renderer.last_error().is_empty());

        let frame = DockFramePod {
            buffer_width: 320,
            buffer_height: 80,
            logical_width: 320.0,
            logical_height: 80.0,
            scale: 1.0,
            capsule_x: 0.0,
            capsule_y: 0.0,
            capsule_w: 320.0,
            capsule_h: 64.0,
            capsule_radius: 16.8,
            capsule_opacity: 1.0,
            pill_x: 90.0,
            pill_y: 70.0,
            pill_w: 140.0,
            pill_h: 5.0,
            pill_opacity: 0.0,
            poof_x: 0.0,
            poof_y: 0.0,
            poof_progress: 0.0,
            poof_active: false,
            pointer_x: 0.0,
            pointer_y: 0.0,
            clear_r: 0.0,
            clear_g: 0.0,
            clear_b: 0.0,
            clear_a: 0.0,
            tint_r: 0.35,
            tint_g: 0.62,
            tint_b: 1.0,
            material: GlassMaterial::Clear,
            icon_style: IconStyle::Default,
            appearance: ThemeAppearance::Dark,
            edge: 0,
            reduce_transparency: false,
            increase_contrast: false,
            show_indicators: true,
            dim_minimized: true,
        };
        assert!(!renderer.pin_mut().render_frame(&frame, &[], &[]));
    }

    #[test]
    fn pod_structs_stay_compact() {
        assert!(std::mem::size_of::<DockFramePod>() <= 144);
        assert!(std::mem::size_of::<RenderTilePod>() <= 48);
        assert!(std::mem::size_of::<RenderDividerPod>() <= 16);
    }
}
