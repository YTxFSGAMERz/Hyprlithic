pub mod desktop;
pub mod icon_decode;
pub mod matcher;
pub mod stacks;
pub mod trash;

pub use desktop::{
    DesktopEntry, DesktopIndex, DesktopSource, parse_desktop_file, parse_desktop_str,
    parse_exec_argv,
};
pub use icon_decode::{
    DecodedIcon, IconDecodeError, decode_icon_file, decode_png_bytes, decode_svg_bytes,
    render_monogram_rgba8, resolve_and_decode_icon, resolve_icon_path,
};
pub use matcher::{AppMatcher, MatchResult, MatchTier, Monogram, monogram_for_app_id};
pub use stacks::{
    StackItem, StackSortBy, StackViewMode, StackWatcher, middle_ellipsize,
    resolve_stack_view_mode, scan_stack_dir,
};
pub use trash::{
    TrashDir, TrashItem, TrashWatcher, default_trash_dir, move_to_trash,
    percent_decode_trash_path, percent_encode_trash_path,
};
