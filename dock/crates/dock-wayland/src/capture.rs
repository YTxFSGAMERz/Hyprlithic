/// Tracks optional live window preview capture protocol availability.
///
/// Zero persistent preview buffers or textures are held at rest; when a preview
/// popover opens, the dock uses `ext-image-copy-capture-v1` +
/// `ext-foreign-toplevel-image-capture-source-v1` (with `zwp_linux_dmabuf_v1`
/// EGLImageKHR import) when available, and gracefully falls back to the app icon.
#[derive(Debug, Default, Clone)]
pub struct PreviewCaptureCaps {
    pub has_foreign_toplevel_list: bool,
    pub has_capture_source: bool,
    pub has_copy_capture: bool,
    pub has_linux_dmabuf: bool,
}

impl PreviewCaptureCaps {
    pub fn can_capture_live(&self) -> bool {
        self.has_foreign_toplevel_list && self.has_capture_source && self.has_copy_capture
    }

    pub fn summary(&self) -> &'static str {
        if self.can_capture_live() && self.has_linux_dmabuf {
            "ext-image-copy-capture+dmabuf"
        } else if self.can_capture_live() {
            "ext-image-copy-capture+shm"
        } else {
            "icon-fallback"
        }
    }
}
