use std::ffi::CString;
use std::io;
use std::os::fd::{AsFd, BorrowedFd, FromRawFd, OwnedFd};
use std::ptr::NonNull;
use std::slice;

use dock_render_ffi::{PopupPaintPod, PopupRowPod, ThemeAppearance, paint_popup_argb32};
use wayland_client::protocol::{wl_buffer, wl_shm, wl_shm_pool};
use wayland_client::QueueHandle;

/// Action executed when a popup menu or Stack popover row is clicked.
#[derive(Debug, Clone)]
pub enum PopupRowAction {
    None,
    FocusWindow(String),
    CloseWindow(String),
    ToggleKeepInDock(String),
    ToggleOpenAtLogin(String),
    ShowInFiles(String),
    ShowAllWindows(String),
    HideApp(String),
    QuitApp(String, bool), // (key, force)
    EmptyTrash,
    OpenTrash,
    OpenStackPath(std::path::PathBuf, bool), // (path, is_dir)
    StackBack,
    StackOpenInFiles(std::path::PathBuf),
    SetStackDisplay(std::path::PathBuf, dock_config::StackDisplayAs),
    SetStackView(std::path::PathBuf, dock_config::StackViewAs),
    SetStackSort(std::path::PathBuf, dock_config::StackSortBy),
    RemoveStack(std::path::PathBuf),
}

#[derive(Debug, Clone)]
pub struct PopupRow {
    pub pod: PopupRowPod,
    pub action: PopupRowAction,
}

/// Temporary `memfd_create` + `mmap` backing buffer for a single `wl_shm` popup.
/// Dropping this struct immediately unmaps memory and closes the fd (`0` resting RAM).
pub struct ShmPopupBuffer {
    fd: OwnedFd,
    ptr: NonNull<u8>,
    len: usize,
    pub width_px: i32,
    pub height_px: i32,
}

impl ShmPopupBuffer {
    pub fn allocate(width_px: i32, height_px: i32) -> io::Result<Self> {
        if width_px <= 0 || height_px <= 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "popup dimensions must be positive",
            ));
        }
        let len = (width_px as usize)
            .checked_mul(height_px as usize)
            .and_then(|p| p.checked_mul(4))
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "popup buffer overflow"))?;

        let name = CString::new("hyprlithic-dock-popup").expect("valid CString");
        // SAFETY: memfd_create with MFD_CLOEXEC returns a new fd or -1.
        let raw_fd = unsafe { libc::memfd_create(name.as_ptr(), libc::MFD_CLOEXEC) };
        if raw_fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: raw_fd is newly owned by us.
        let fd = unsafe { OwnedFd::from_raw_fd(raw_fd) };
        // SAFETY: ftruncate sizes the new anonymous memfd before mmap.
        if unsafe { libc::ftruncate(raw_fd, len as libc::off_t) } != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: mmap maps `len` writable bytes backed by `fd`.
        let mapped = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                raw_fd,
                0,
            )
        };
        if mapped == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        let ptr = NonNull::new(mapped.cast::<u8>())
            .ok_or_else(|| io::Error::other("mmap returned null"))?;
        Ok(Self {
            fd,
            ptr,
            len,
            width_px,
            height_px,
        })
    }

    pub fn as_bytes_mut(&mut self) -> &mut [u8] {
        // SAFETY: `self.ptr` is uniquely mapped for `self.len` bytes until Drop.
        unsafe { slice::from_raw_parts_mut(self.ptr.as_ptr(), self.len) }
    }

    pub fn as_borrowed_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }

    pub fn create_wl_buffer<S>(
        &self,
        shm: &wl_shm::WlShm,
        qh: &QueueHandle<S>,
    ) -> (wl_shm_pool::WlShmPool, wl_buffer::WlBuffer)
    where
        S: wayland_client::Dispatch<wl_shm_pool::WlShmPool, ()>
            + wayland_client::Dispatch<wl_buffer::WlBuffer, ()>
            + 'static,
    {
        let pool = shm.create_pool(self.as_borrowed_fd(), self.len as i32, qh, ());
        let buffer = pool.create_buffer(
            0,
            self.width_px,
            self.height_px,
            self.width_px * 4,
            wl_shm::Format::Argb8888,
            qh,
            (),
        );
        (pool, buffer)
    }

    pub fn paint(
        &mut self,
        spec: &PopupPaintPod,
        rows: &[PopupRowPod],
        preview_rgba: &[u8],
    ) -> bool {
        paint_popup_argb32(spec, rows, preview_rgba, self.as_bytes_mut())
    }
}

impl Drop for ShmPopupBuffer {
    fn drop(&mut self) {
        // SAFETY: `self.ptr` and `self.len` came from a successful `mmap` call.
        unsafe {
            libc::munmap(self.ptr.as_ptr().cast::<libc::c_void>(), self.len);
        }
    }
}

pub fn build_tooltip_spec(
    label: &str,
    is_remove_tag: bool,
    scale_120: u32,
    appearance: ThemeAppearance,
    edge: u8,
    reduce_transparency: bool,
    increase_contrast: bool,
) -> (f32, f32, PopupPaintPod) {
    let char_count = label.chars().count().clamp(4, 36) as f32;
    let lw = (char_count * 7.6 + 28.0).clamp(64.0, 320.0);
    let lh = if is_remove_tag { 30.0 } else { 34.0 };
    let scale = (scale_120 as f32) / 120.0;
    let wp = (lw * scale).ceil().max(1.0) as i32;
    let hp = (lh * scale).ceil().max(1.0) as i32;
    let pod = PopupPaintPod {
        width_px: wp,
        height_px: hp,
        logical_w: lw,
        logical_h: lh,
        scale,
        kind: if is_remove_tag { 1 } else { 0 },
        appearance: appearance.repr,
        edge,
        reduce_transparency,
        increase_contrast,
        title: label.to_string(),
        preview_w: 0,
        preview_h: 0,
    };
    (lw, lh, pod)
}

pub fn layout_menu_rows(
    entries: Vec<(u8, String, String, bool, PopupRowAction)>,
    min_w: f32,
) -> (f32, f32, Vec<PopupRow>) {
    let mut max_chars = 16usize;
    for (_, label, hint, _, _) in &entries {
        max_chars = max_chars.max(label.chars().count() + hint.chars().count() + 4);
    }
    let lw = ((max_chars as f32) * 7.1 + 38.0).max(min_w).min(360.0);
    let mut y = 8.0_f32;
    let mut rows = Vec::with_capacity(entries.len());
    for (kind, label, hint, checked, action) in entries {
        let h = match kind {
            1 => 9.0,
            2 => 20.0,
            _ => 26.0,
        };
        rows.push(PopupRow {
            pod: PopupRowPod {
                x: 6.0,
                y,
                w: lw - 12.0,
                h,
                kind,
                hovered: false,
                checked,
                label,
                hint,
            },
            action,
        });
        y += h;
    }
    let lh = y + 8.0;
    (lw, lh, rows)
}
