use std::collections::{HashSet, VecDeque};
use std::env;
use std::fmt;
use std::fs::{self, File};
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use image::{ImageFormat, ImageReader, Limits};
use resvg::{tiny_skia, usvg};

use crate::matcher::{Monogram, monogram_for_app_id};

const MAX_ICON_DIM: u32 = 4096;
const MAX_ICON_FILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_ICON_ALLOC_BYTES: u64 = (MAX_ICON_DIM as u64) * (MAX_ICON_DIM as u64) * 4 + 4 * 1024 * 1024;

/// Straight (non-premultiplied) RGBA8 icon pixel buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedIcon {
    pub pixels: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub source_path: Option<PathBuf>,
}

#[derive(Debug)]
pub enum IconDecodeError {
    Io(std::io::Error),
    FileTooLarge { bytes: u64, max_bytes: u64 },
    UnsupportedFormat(PathBuf),
    InvalidDimensions { width: u32, height: u32 },
    Png(String),
    Svg(String),
}

impl fmt::Display for IconDecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "icon I/O error: {err}"),
            Self::FileTooLarge { bytes, max_bytes } => {
                write!(f, "icon exceeds size limit ({bytes} > {max_bytes} bytes)")
            }
            Self::UnsupportedFormat(path) => {
                write!(f, "unsupported icon format: {}", path.display())
            }
            Self::InvalidDimensions { width, height } => {
                write!(f, "invalid icon dimensions: {width}x{height}")
            }
            Self::Png(msg) => write!(f, "PNG decode error: {msg}"),
            Self::Svg(msg) => write!(f, "SVG decode error: {msg}"),
        }
    }
}

impl std::error::Error for IconDecodeError {}

impl From<std::io::Error> for IconDecodeError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

#[derive(Debug, Clone)]
struct ThemeDirSpec {
    rel_dir: String,
    size: u32,
    scale: u32,
    is_apps: bool,
    is_symbolic: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct CandidateScore {
    /// Higher is better: 1 = non-symbolic (or symbolic requested), 0 = symbolic fallback.
    color_rank: u8,
    /// Higher is better: 1 = apps context, 0 = other context.
    context_rank: u8,
    /// Higher is better: 2 = SVG/SVGZ, 1 = PNG >= target_px, 0 = PNG < target_px.
    kind_rank: u8,
    /// Higher is better: largest clean effective pixel size (size * scale).
    effective_px: u32,
}

/// Resolves an icon name or absolute path across XDG icon themes, Snap/Flatpak exports,
/// and `/usr/share/pixmaps`, preferring SVG and the largest clean PNG >= `target_px`.
pub fn resolve_icon_path(icon_name: &str, target_px: u32) -> Option<PathBuf> {
    let icon_name = icon_name.trim();
    if icon_name.is_empty() {
        return None;
    }

    let as_path = Path::new(icon_name);
    if as_path.is_absolute() {
        return as_path.is_file().then(|| as_path.to_path_buf());
    }

    let roots = default_icon_roots();
    let pixmaps = default_pixmap_dirs();
    let initial_themes = detect_active_themes(&roots);
    resolve_icon_path_in(icon_name, target_px, &initial_themes, &roots, &pixmaps)
}

/// Resolves an icon name within explicit theme names, icon theme roots, and pixmap directories.
pub fn resolve_icon_path_in(
    icon_name: &str,
    target_px: u32,
    initial_themes: &[String],
    icon_roots: &[PathBuf],
    pixmap_dirs: &[PathBuf],
) -> Option<PathBuf> {
    let trimmed = icon_name.trim();
    if trimmed.is_empty() {
        return None;
    }
    let as_path = Path::new(trimmed);
    if as_path.is_absolute() {
        return as_path.is_file().then(|| as_path.to_path_buf());
    }
    if trimmed.contains("..") || trimmed.contains('/') {
        return None;
    }

    let base_name = strip_icon_extension(trimmed);
    let wants_symbolic = base_name.ends_with("-symbolic");

    let theme_order = expand_theme_chain(initial_themes, icon_roots);

    // Search priority tiers: each theme in inheritance order, picking the best match within
    // the highest-priority theme that actually contains the icon (per XDG Icon Theme Spec).
    for theme in &theme_order {
        let mut best: Option<(CandidateScore, PathBuf)> = None;
        for root in icon_roots {
            let theme_dir = root.join(theme);
            if !theme_dir.is_dir() {
                continue;
            }
            let specs = load_theme_dirs(&theme_dir);
            for spec in &specs {
                let dir = theme_dir.join(&spec.rel_dir);
                if !dir.is_dir() {
                    continue;
                }
                let effective_px = spec.size.saturating_mul(spec.scale);
                let color_rank = if wants_symbolic || !spec.is_symbolic {
                    1
                } else {
                    0
                };
                let context_rank = if spec.is_apps { 1 } else { 0 };

                for (ext, is_svg) in [("svg", true), ("svgz", true), ("png", false)] {
                    let candidate_names = [
                        format!("{base_name}.{ext}"),
                        // Ubuntu Snap exports sometimes name icons `snap.<name>..<ext>`.
                        format!("snap.{base_name}..{ext}"),
                        format!("snap.{base_name}.{ext}"),
                    ];
                    for fname in candidate_names {
                        let path = dir.join(fname);
                        if !path.is_file() {
                            continue;
                        }
                        let kind_rank = if is_svg {
                            2
                        } else if effective_px >= target_px {
                            1
                        } else {
                            0
                        };
                        let score = CandidateScore {
                            color_rank,
                            context_rank,
                            kind_rank,
                            effective_px: if is_svg { u32::MAX } else { effective_px },
                        };
                        if best.as_ref().is_none_or(|(s, _)| score > *s) {
                            best = Some((score, path));
                        }
                        break;
                    }
                }
            }
        }
        if let Some((_, path)) = best {
            return Some(path);
        }
    }

    // Fallback: /usr/share/pixmaps and local pixmaps (prefer SVG over PNG).
    for dir in pixmap_dirs {
        for ext in ["svg", "svgz", "png"] {
            let path = dir.join(format!("{base_name}.{ext}"));
            if path.is_file() {
                return Some(path);
            }
        }
    }

    None
}

/// Decodes a PNG, SVG, or SVGZ file into straight RGBA8 pixels.
pub fn decode_icon_file(path: &Path, target_px: u32) -> Result<DecodedIcon, IconDecodeError> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase);
    if !matches!(ext.as_deref(), Some("png" | "svg" | "svgz")) {
        return Err(IconDecodeError::UnsupportedFormat(path.to_path_buf()));
    }
    let bytes = read_file_bounded(path, MAX_ICON_FILE_BYTES)?;
    match ext.as_deref() {
        Some("png") => decode_png_bytes(&bytes, Some(path.to_path_buf())),
        Some("svg" | "svgz") => decode_svg_bytes(&bytes, target_px, Some(path.to_path_buf())),
        _ => unreachable!(),
    }
}

fn read_file_bounded(path: &Path, max_bytes: u64) -> Result<Vec<u8>, IconDecodeError> {
    let file = File::open(path)?;
    if let Ok(meta) = file.metadata()
        && meta.is_file()
        && meta.len() > max_bytes
    {
        return Err(IconDecodeError::FileTooLarge {
            bytes: meta.len(),
            max_bytes,
        });
    }
    let mut bytes = Vec::new();
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max_bytes {
        return Err(IconDecodeError::FileTooLarge {
            bytes: bytes.len() as u64,
            max_bytes,
        });
    }
    Ok(bytes)
}

/// Decodes PNG bytes into straight RGBA8 pixels using `image` (PNG decoder only).
/// Validates header dimensions and enforces `image::Limits` before allocating pixel buffers.
pub fn decode_png_bytes(
    bytes: &[u8],
    source_path: Option<PathBuf>,
) -> Result<DecodedIcon, IconDecodeError> {
    if bytes.len() as u64 > MAX_ICON_FILE_BYTES {
        return Err(IconDecodeError::FileTooLarge {
            bytes: bytes.len() as u64,
            max_bytes: MAX_ICON_FILE_BYTES,
        });
    }
    let (hdr_w, hdr_h) = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png)
        .into_dimensions()
        .map_err(|e| IconDecodeError::Png(e.to_string()))?;
    if hdr_w == 0 || hdr_h == 0 || hdr_w > MAX_ICON_DIM || hdr_h > MAX_ICON_DIM {
        return Err(IconDecodeError::InvalidDimensions {
            width: hdr_w,
            height: hdr_h,
        });
    }

    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_ICON_DIM);
    limits.max_image_height = Some(MAX_ICON_DIM);
    limits.max_alloc = Some(MAX_ICON_ALLOC_BYTES);

    let mut reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png);
    reader.limits(limits);
    let img = reader
        .decode()
        .map_err(|e| IconDecodeError::Png(e.to_string()))?;
    let rgba = img.into_rgba8();
    let (width, height) = rgba.dimensions();
    if width == 0 || height == 0 || width > MAX_ICON_DIM || height > MAX_ICON_DIM {
        return Err(IconDecodeError::InvalidDimensions { width, height });
    }
    Ok(DecodedIcon {
        pixels: rgba.into_raw(),
        width,
        height,
        source_path,
    })
}

/// Renders SVG or SVGZ bytes with `resvg` (tiny-skia) into a square straight RGBA8 buffer.
pub fn decode_svg_bytes(
    bytes: &[u8],
    target_px: u32,
    source_path: Option<PathBuf>,
) -> Result<DecodedIcon, IconDecodeError> {
    if bytes.len() as u64 > MAX_ICON_FILE_BYTES {
        return Err(IconDecodeError::FileTooLarge {
            bytes: bytes.len() as u64,
            max_bytes: MAX_ICON_FILE_BYTES,
        });
    }
    let size = target_px.clamp(1, MAX_ICON_DIM);
    let opts = usvg::Options {
        resources_dir: source_path
            .as_deref()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf),
        ..usvg::Options::default()
    };
    let resolvers = usvg::Resolvers::default();
    let tree = usvg::Tree::from_data(bytes, &opts, &resolvers)
        .map_err(|e| IconDecodeError::Svg(e.to_string()))?;

    let svg_size = tree.size();
    let svg_w = svg_size.width();
    let svg_h = svg_size.height();
    if svg_w <= 0.0 || svg_h <= 0.0 || !svg_w.is_finite() || !svg_h.is_finite() {
        return Err(IconDecodeError::InvalidDimensions {
            width: 0,
            height: 0,
        });
    }

    let mut pixmap = tiny_skia::Pixmap::new(size, size)
        .ok_or(IconDecodeError::InvalidDimensions {
            width: size,
            height: size,
        })?;

    // Fit aspect ratio cleanly centered inside the square target canvas.
    let scale = (size as f32 / svg_w).min(size as f32 / svg_h);
    let tx = (size as f32 - svg_w * scale) * 0.5;
    let ty = (size as f32 - svg_h * scale) * 0.5;
    let transform = tiny_skia::Transform::from_scale(scale, scale).post_translate(tx, ty);

    resvg::render(&tree, transform, &mut pixmap.as_mut());

    // Convert tiny-skia premultiplied RGBA8 to straight RGBA8.
    let mut pixels = pixmap.take();
    demultiply_rgba8_in_place(&mut pixels);

    Ok(DecodedIcon {
        pixels,
        width: size,
        height: size,
        source_path,
    })
}

/// Resolves and decodes `icon_name` (falling back to `app_id`, then a deterministic monogram).
pub fn resolve_and_decode_icon(
    icon_name: Option<&str>,
    app_id: &str,
    target_px: u32,
) -> DecodedIcon {
    let px = target_px.clamp(1, MAX_ICON_DIM);
    if let Some(name) = icon_name
        && let Some(path) = resolve_icon_path(name, px)
        && let Ok(decoded) = decode_icon_file(&path, px)
    {
        return decoded;
    }

    if !app_id.trim().is_empty()
        && let Some(path) = resolve_icon_path(app_id, px)
        && let Ok(decoded) = decode_icon_file(&path, px)
    {
        return decoded;
    }

    render_monogram_rgba8(&monogram_for_app_id(app_id), px)
}

/// Synthesizes a crisp anti-aliased straight RGBA8 monogram squircle icon for Tier 6 fallback.
pub fn render_monogram_rgba8(monogram: &Monogram, size: u32) -> DecodedIcon {
    let size = size.clamp(1, MAX_ICON_DIM);
    let mut pixels = vec![0u8; (size as usize) * (size as usize) * 4];

    let hue = f32::from(monogram.hue_deg % 360);
    let top_rgb = hsl_to_rgb(hue, 0.62, 0.56);
    let bot_rgb = hsl_to_rgb((hue + 22.0) % 360.0, 0.66, 0.36);

    let chars: Vec<char> = monogram.initials.chars().take(2).collect();
    let count = chars.len().max(1);
    let glyph_h = 0.44_f32;
    let glyph_w = if count == 1 { 0.30_f32 } else { 0.25_f32 };
    let gap = if count == 1 { 0.0 } else { 0.08_f32 };
    let total_w = glyph_w * count as f32 + gap * (count - 1) as f32;
    let start_x = 0.5 - total_w * 0.5;
    let stroke_r = if count == 1 { 0.036_f32 } else { 0.031_f32 };

    let glyph_boxes: Vec<(char, f32, f32, f32, f32)> = chars
        .iter()
        .enumerate()
        .map(|(i, &ch)| {
            let x0 = start_x + i as f32 * (glyph_w + gap);
            let y0 = 0.5 - glyph_h * 0.5;
            (ch, x0, y0, glyph_w, glyph_h)
        })
        .collect();

    let inv = 1.0 / size as f32;
    let aa = 1.35 * inv;

    for y in 0..size {
        let fy = (y as f32 + 0.5) * inv;
        let grad_t = ((fy - 0.08) / 0.84).clamp(0.0, 1.0);
        let br = lerp(top_rgb[0], bot_rgb[0], grad_t);
        let bg = lerp(top_rgb[1], bot_rgb[1], grad_t);
        let bb = lerp(top_rgb[2], bot_rgb[2], grad_t);

        // Subtle inner top sheen for crisp Tahoe-like depth.
        let sheen = (1.0 - fy).powi(3) * 0.14;

        for x in 0..size {
            let fx = (x as f32 + 0.5) * inv;
            let sdf = rounded_rect_sdf(fx - 0.5, fy - 0.5, 0.42, 0.42, 0.19);
            let plate_alpha = (0.5 - sdf / aa).clamp(0.0, 1.0);
            if plate_alpha <= 0.0 {
                continue;
            }

            let mut r = (br + sheen).min(1.0);
            let mut g = (bg + sheen).min(1.0);
            let mut b = (bb + sheen).min(1.0);

            // Subtle crisp rim highlight around the icon plate.
            let rim = (1.0 - ((sdf + 0.006).abs() / (aa * 1.4))).clamp(0.0, 1.0) * 0.22;
            r = (r + rim).min(1.0);
            g = (g + rim).min(1.0);
            b = (b + rim).min(1.0);

            // Compute minimum distance to vector glyph strokes.
            let mut min_dist = f32::MAX;
            for &(ch, gx, gy, gw, gh) in &glyph_boxes {
                let d = glyph_sdf(ch, (fx - gx) / gw, (fy - gy) / gh) * gw.min(gh);
                if d < min_dist {
                    min_dist = d;
                }
            }
            let glyph_alpha = (0.5 - (min_dist - stroke_r) / aa).clamp(0.0, 1.0);
            r = lerp(r, 1.0, glyph_alpha);
            g = lerp(g, 1.0, glyph_alpha);
            b = lerp(b, 1.0, glyph_alpha);

            let idx = ((y as usize) * (size as usize) + (x as usize)) * 4;
            pixels[idx] = (r * 255.0).round().clamp(0.0, 255.0) as u8;
            pixels[idx + 1] = (g * 255.0).round().clamp(0.0, 255.0) as u8;
            pixels[idx + 2] = (b * 255.0).round().clamp(0.0, 255.0) as u8;
            pixels[idx + 3] = (plate_alpha * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }

    DecodedIcon {
        pixels,
        width: size,
        height: size,
        source_path: None,
    }
}

fn demultiply_rgba8_in_place(pixels: &mut [u8]) {
    for px in pixels.chunks_exact_mut(4) {
        let a = px[3];
        if a == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
        } else if a < 255 {
            let a_u16 = u16::from(a);
            let half = a_u16 / 2;
            px[0] = ((u16::from(px[0]) * 255 + half) / a_u16).min(255) as u8;
            px[1] = ((u16::from(px[1]) * 255 + half) / a_u16).min(255) as u8;
            px[2] = ((u16::from(px[2]) * 255 + half) / a_u16).min(255) as u8;
        }
    }
}

fn strip_icon_extension(name: &str) -> &str {
    let lower = name.to_ascii_lowercase();
    for ext in [".png", ".svg", ".svgz", ".xpm"] {
        if lower.ends_with(ext) {
            return &name[..name.len() - ext.len()];
        }
    }
    name
}

fn default_icon_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let mut push_unique = |p: PathBuf| {
        if !roots.contains(&p) {
            roots.push(p);
        }
    };

    if let Some(data_home) = env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
    {
        push_unique(data_home.join("icons"));
        push_unique(data_home.join("flatpak/exports/share/icons"));
    }
    if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
        push_unique(home.join(".icons"));
    }

    push_unique(PathBuf::from("/var/lib/flatpak/exports/share/icons"));
    push_unique(PathBuf::from("/var/lib/snapd/desktop/icons"));
    push_unique(PathBuf::from("/usr/local/share/icons"));
    push_unique(PathBuf::from("/usr/share/icons"));

    if let Some(xdg_dirs) = env::var_os("XDG_DATA_DIRS") {
        for dir in env::split_paths(&xdg_dirs) {
            if !dir.as_os_str().is_empty() {
                push_unique(dir.join("icons"));
            }
        }
    }

    roots
}

fn default_pixmap_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
        dirs.push(home.join(".local/share/pixmaps"));
    }
    dirs.push(PathBuf::from("/usr/local/share/pixmaps"));
    dirs.push(PathBuf::from("/usr/share/pixmaps"));
    dirs
}

fn detect_active_themes(icon_roots: &[PathBuf]) -> Vec<String> {
    let mut themes = Vec::new();
    if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
        for rel in [".config/gtk-3.0/settings.ini", ".config/gtk-4.0/settings.ini"] {
            if let Ok(content) = fs::read_to_string(home.join(rel)) {
                for line in content.lines() {
                    if let Some((k, v)) = line.trim().split_once('=')
                        && k.trim() == "gtk-icon-theme-name"
                    {
                        let name = v.trim();
                        if !name.is_empty() && !themes.iter().any(|t| t == name) {
                            themes.push(name.to_string());
                        }
                    }
                }
            }
        }
    }
    for fallback in ["hicolor", "default"] {
        if !themes.iter().any(|t| t == fallback) {
            themes.push(fallback.to_string());
        }
    }
    // Append remaining installed icon themes (excluding cursor/low-contrast sets).
    for root in icon_roots {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        let mut names: Vec<String> = entries
            .filter_map(|e| e.ok())
            .filter(|e| e.path().is_dir())
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        names.sort();
        for name in names {
            if is_skipped_theme(&name) || themes.iter().any(|t| t == &name) {
                continue;
            }
            themes.push(name);
        }
    }
    themes
}

fn is_skipped_theme(name: &str) -> bool {
    matches!(
        name,
        "DMZ-Black"
            | "DMZ-White"
            | "breeze_cursors"
            | "handhelds"
            | "redglass"
            | "whiteglass"
            | "locolor"
            | "HighContrast"
    )
}

fn expand_theme_chain(initial: &[String], icon_roots: &[PathBuf]) -> Vec<String> {
    let mut visited = HashSet::new();
    let mut order = Vec::new();
    let mut queue: VecDeque<String> = VecDeque::new();

    for name in initial {
        if !name.is_empty() {
            queue.push_back(name.clone());
        }
    }

    while let Some(theme) = queue.pop_front() {
        if !visited.insert(theme.clone()) {
            continue;
        }
        order.push(theme.clone());
        for root in icon_roots {
            let index_path = root.join(&theme).join("index.theme");
            if let Ok(content) = fs::read_to_string(index_path) {
                for parent in parse_theme_inherits(&content) {
                    if !visited.contains(&parent) {
                        queue.push_back(parent);
                    }
                }
            }
        }
    }

    if !visited.contains("hicolor") {
        order.push("hicolor".to_string());
    }
    order
}

fn parse_theme_inherits(index_content: &str) -> Vec<String> {
    let mut in_header = false;
    for raw_line in index_content.lines() {
        let line = raw_line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            in_header = &line[1..line.len() - 1] == "Icon Theme";
            continue;
        }
        if in_header
            && let Some((k, v)) = line.split_once('=')
            && k.trim() == "Inherits"
        {
            return v
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
        }
    }
    Vec::new()
}

fn load_theme_dirs(theme_dir: &Path) -> Vec<ThemeDirSpec> {
    let index_path = theme_dir.join("index.theme");
    if let Ok(content) = fs::read_to_string(index_path) {
        let parsed = parse_theme_dirs(&content);
        if !parsed.is_empty() {
            return parsed;
        }
    }
    // Fallback for theme directories without `index.theme` (such as snapd's hicolor export).
    fallback_theme_dirs()
}

fn parse_theme_dirs(index_content: &str) -> Vec<ThemeDirSpec> {
    let mut specs = Vec::new();
    let mut current_section: Option<&str> = None;
    let mut size: u32 = 0;
    let mut max_size: Option<u32> = None;
    let mut scale: u32 = 1;
    let mut context = "";
    let mut dir_type = "";

    let flush = |section: &str,
                 size: u32,
                 max_size: Option<u32>,
                 scale: u32,
                 context: &str,
                 dir_type: &str,
                 out: &mut Vec<ThemeDirSpec>| {
        if section == "Icon Theme" || section.is_empty() {
            return;
        }
        let is_apps = context.eq_ignore_ascii_case("Applications")
            || section.contains("/apps")
            || section.starts_with("apps/")
            || section == "apps";
        if !is_apps {
            return;
        }
        let is_symbolic = section.contains("symbolic");
        let effective_size = if dir_type.eq_ignore_ascii_case("Scalable") {
            max_size.unwrap_or(size)
        } else {
            size
        };
        let inferred_size = if effective_size > 0 {
            effective_size
        } else {
            infer_dir_size(section)
        };
        out.push(ThemeDirSpec {
            rel_dir: section.to_string(),
            size: inferred_size,
            scale: scale.max(1),
            is_apps,
            is_symbolic,
        });
    };

    for raw_line in index_content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            if let Some(sec) = current_section {
                flush(sec, size, max_size, scale, context, dir_type, &mut specs);
            }
            current_section = Some(&line[1..line.len() - 1]);
            size = 0;
            max_size = None;
            scale = 1;
            context = "";
            dir_type = "";
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        match k.trim() {
            "Size" => size = v.trim().parse().unwrap_or(0),
            "MaxSize" => max_size = v.trim().parse().ok(),
            "Scale" => scale = v.trim().parse().unwrap_or(1),
            "Context" => context = v.trim(),
            "Type" => dir_type = v.trim(),
            _ => {}
        }
    }
    if let Some(sec) = current_section {
        flush(sec, size, max_size, scale, context, dir_type, &mut specs);
    }

    // Ensure scalable/apps is checked even if omitted from index.theme.
    if !specs.iter().any(|s| s.rel_dir == "scalable/apps") {
        specs.push(ThemeDirSpec {
            rel_dir: "scalable/apps".to_string(),
            size: 512,
            scale: 1,
            is_apps: true,
            is_symbolic: false,
        });
    }
    specs
}

fn fallback_theme_dirs() -> Vec<ThemeDirSpec> {
    let mut specs = Vec::new();
    specs.push(ThemeDirSpec {
        rel_dir: "scalable/apps".to_string(),
        size: 512,
        scale: 1,
        is_apps: true,
        is_symbolic: false,
    });
    for sz in [512, 256, 128, 96, 64, 48, 32, 24, 22, 16] {
        specs.push(ThemeDirSpec {
            rel_dir: format!("{sz}x{sz}/apps"),
            size: sz,
            scale: 1,
            is_apps: true,
            is_symbolic: false,
        });
        specs.push(ThemeDirSpec {
            rel_dir: format!("{sz}x{sz}@2/apps"),
            size: sz,
            scale: 2,
            is_apps: true,
            is_symbolic: false,
        });
        specs.push(ThemeDirSpec {
            rel_dir: format!("{sz}x{sz}@2x/apps"),
            size: sz,
            scale: 2,
            is_apps: true,
            is_symbolic: false,
        });
        specs.push(ThemeDirSpec {
            rel_dir: format!("apps/{sz}"),
            size: sz,
            scale: 1,
            is_apps: true,
            is_symbolic: false,
        });
    }
    specs.push(ThemeDirSpec {
        rel_dir: "symbolic/apps".to_string(),
        size: 16,
        scale: 1,
        is_apps: true,
        is_symbolic: true,
    });
    specs
}

fn infer_dir_size(rel_dir: &str) -> u32 {
    for part in rel_dir.split('/') {
        let base = part.split('@').next().unwrap_or(part);
        let num_part = base.split('x').next().unwrap_or(base);
        if let Ok(n) = num_part.parse::<u32>() {
            return n;
        }
    }
    0
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn rounded_rect_sdf(px: f32, py: f32, half_w: f32, half_h: f32, radius: f32) -> f32 {
    let qx = px.abs() - half_w + radius;
    let qy = py.abs() - half_h + radius;
    let out = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let inside = qx.max(qy).min(0.0);
    out + inside - radius
}

fn hsl_to_rgb(h_deg: f32, s: f32, l: f32) -> [f32; 3] {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let h = h_deg / 60.0;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let (r1, g1, b1) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c * 0.5;
    [r1 + m, g1 + m, b1 + m]
}

fn seg_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = bax * bax + bay * bay;
    let h = if denom > 0.0 {
        ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    (dx * dx + dy * dy).sqrt()
}

/// Minimal crisp vector stroke font covering `A-Z`, `0-9`, and `?` in normalized `[0, 1]` space.
fn glyph_sdf(ch: char, u: f32, v: f32) -> f32 {
    let segs: &[(f32, f32, f32, f32)] = match ch.to_ascii_uppercase() {
        'A' => &[(0.05, 1.0, 0.5, 0.0), (0.5, 0.0, 0.95, 1.0), (0.22, 0.65, 0.78, 0.65)],
        'B' => &[
            (0.1, 0.0, 0.1, 1.0),
            (0.1, 0.0, 0.72, 0.0),
            (0.72, 0.0, 0.85, 0.22),
            (0.85, 0.22, 0.72, 0.48),
            (0.1, 0.48, 0.75, 0.48),
            (0.75, 0.48, 0.9, 0.72),
            (0.9, 0.72, 0.75, 1.0),
            (0.1, 1.0, 0.75, 1.0),
        ],
        'C' => &[
            (0.88, 0.18, 0.6, 0.0),
            (0.6, 0.0, 0.25, 0.08),
            (0.25, 0.08, 0.08, 0.5),
            (0.08, 0.5, 0.25, 0.92),
            (0.25, 0.92, 0.6, 1.0),
            (0.6, 1.0, 0.88, 0.82),
        ],
        'D' => &[
            (0.1, 0.0, 0.1, 1.0),
            (0.1, 0.0, 0.62, 0.0),
            (0.62, 0.0, 0.9, 0.3),
            (0.9, 0.3, 0.9, 0.7),
            (0.9, 0.7, 0.62, 1.0),
            (0.62, 1.0, 0.1, 1.0),
        ],
        'E' => &[(0.12, 0.0, 0.12, 1.0), (0.12, 0.0, 0.88, 0.0), (0.12, 0.48, 0.74, 0.48), (0.12, 1.0, 0.88, 1.0)],
        'F' => &[(0.12, 0.0, 0.12, 1.0), (0.12, 0.0, 0.88, 0.0), (0.12, 0.48, 0.74, 0.48)],
        'G' => &[
            (0.88, 0.18, 0.55, 0.0),
            (0.55, 0.0, 0.18, 0.15),
            (0.18, 0.15, 0.08, 0.5),
            (0.08, 0.5, 0.2, 0.88),
            (0.2, 0.88, 0.6, 1.0),
            (0.6, 1.0, 0.9, 0.8),
            (0.9, 0.8, 0.9, 0.52),
            (0.9, 0.52, 0.52, 0.52),
        ],
        'H' => &[(0.12, 0.0, 0.12, 1.0), (0.88, 0.0, 0.88, 1.0), (0.12, 0.48, 0.88, 0.48)],
        'I' => &[(0.5, 0.0, 0.5, 1.0), (0.25, 0.0, 0.75, 0.0), (0.25, 1.0, 0.75, 1.0)],
        'J' => &[(0.78, 0.0, 0.78, 0.76), (0.78, 0.76, 0.5, 1.0), (0.5, 1.0, 0.16, 0.8)],
        'K' => &[(0.14, 0.0, 0.14, 1.0), (0.86, 0.0, 0.16, 0.52), (0.36, 0.38, 0.88, 1.0)],
        'L' => &[(0.15, 0.0, 0.15, 1.0), (0.15, 1.0, 0.88, 1.0)],
        'M' => &[(0.08, 1.0, 0.08, 0.0), (0.08, 0.0, 0.5, 0.65), (0.5, 0.65, 0.92, 0.0), (0.92, 0.0, 0.92, 1.0)],
        'N' => &[(0.12, 1.0, 0.12, 0.0), (0.12, 0.0, 0.88, 1.0), (0.88, 1.0, 0.88, 0.0)],
        'O' | '0' => &[
            (0.5, 0.0, 0.86, 0.18),
            (0.86, 0.18, 0.9, 0.5),
            (0.9, 0.5, 0.86, 0.82),
            (0.86, 0.82, 0.5, 1.0),
            (0.5, 1.0, 0.14, 0.82),
            (0.14, 0.82, 0.1, 0.5),
            (0.1, 0.5, 0.14, 0.18),
            (0.14, 0.18, 0.5, 0.0),
        ],
        'P' => &[
            (0.12, 0.0, 0.12, 1.0),
            (0.12, 0.0, 0.72, 0.0),
            (0.72, 0.0, 0.9, 0.25),
            (0.9, 0.25, 0.72, 0.52),
            (0.72, 0.52, 0.12, 0.52),
        ],
        'Q' => &[
            (0.5, 0.0, 0.86, 0.18),
            (0.86, 0.18, 0.9, 0.5),
            (0.9, 0.5, 0.84, 0.82),
            (0.84, 0.82, 0.5, 1.0),
            (0.5, 1.0, 0.14, 0.82),
            (0.14, 0.82, 0.1, 0.5),
            (0.1, 0.5, 0.14, 0.18),
            (0.14, 0.18, 0.5, 0.0),
            (0.58, 0.68, 0.95, 1.02),
        ],
        'R' => &[
            (0.12, 0.0, 0.12, 1.0),
            (0.12, 0.0, 0.72, 0.0),
            (0.72, 0.0, 0.88, 0.24),
            (0.88, 0.24, 0.72, 0.48),
            (0.72, 0.48, 0.12, 0.48),
            (0.48, 0.48, 0.88, 1.0),
        ],
        'S' | '5' => &[
            (0.85, 0.14, 0.56, 0.0),
            (0.56, 0.0, 0.22, 0.08),
            (0.22, 0.08, 0.12, 0.28),
            (0.12, 0.28, 0.34, 0.45),
            (0.34, 0.45, 0.72, 0.56),
            (0.72, 0.56, 0.9, 0.76),
            (0.9, 0.76, 0.65, 1.0),
            (0.65, 1.0, 0.28, 0.98),
            (0.28, 0.98, 0.12, 0.84),
        ],
        'T' => &[(0.06, 0.0, 0.94, 0.0), (0.5, 0.0, 0.5, 1.0)],
        'U' => &[
            (0.12, 0.0, 0.12, 0.68),
            (0.12, 0.68, 0.3, 0.95),
            (0.3, 0.95, 0.7, 0.95),
            (0.7, 0.95, 0.88, 0.68),
            (0.88, 0.68, 0.88, 0.0),
        ],
        'V' => &[(0.08, 0.0, 0.5, 1.0), (0.5, 1.0, 0.92, 0.0)],
        'W' => &[(0.04, 0.0, 0.24, 1.0), (0.24, 1.0, 0.5, 0.42), (0.5, 0.42, 0.76, 1.0), (0.76, 1.0, 0.96, 0.0)],
        'X' => &[(0.1, 0.0, 0.9, 1.0), (0.9, 0.0, 0.1, 1.0)],
        'Y' => &[(0.1, 0.0, 0.5, 0.5), (0.9, 0.0, 0.5, 0.5), (0.5, 0.5, 0.5, 1.0)],
        'Z' => &[(0.1, 0.0, 0.9, 0.0), (0.9, 0.0, 0.1, 1.0), (0.1, 1.0, 0.9, 1.0)],
        '1' => &[(0.28, 0.2, 0.54, 0.0), (0.54, 0.0, 0.54, 1.0), (0.25, 1.0, 0.82, 1.0)],
        '2' => &[
            (0.14, 0.2, 0.45, 0.0),
            (0.45, 0.0, 0.8, 0.1),
            (0.8, 0.1, 0.85, 0.34),
            (0.85, 0.34, 0.12, 1.0),
            (0.12, 1.0, 0.88, 1.0),
        ],
        '3' => &[
            (0.15, 0.12, 0.55, 0.0),
            (0.55, 0.0, 0.85, 0.22),
            (0.85, 0.22, 0.52, 0.48),
            (0.52, 0.48, 0.88, 0.74),
            (0.88, 0.74, 0.55, 1.0),
            (0.55, 1.0, 0.15, 0.86),
        ],
        '4' => &[(0.72, 1.0, 0.72, 0.0), (0.72, 0.0, 0.1, 0.66), (0.1, 0.66, 0.92, 0.66)],
        '6' => &[
            (0.78, 0.08, 0.45, 0.0),
            (0.45, 0.0, 0.12, 0.38),
            (0.12, 0.38, 0.14, 0.82),
            (0.14, 0.82, 0.5, 1.0),
            (0.5, 1.0, 0.86, 0.82),
            (0.86, 0.82, 0.82, 0.54),
            (0.82, 0.54, 0.48, 0.46),
            (0.48, 0.46, 0.14, 0.58),
        ],
        '7' => &[(0.12, 0.0, 0.88, 0.0), (0.88, 0.0, 0.36, 1.0)],
        '8' => &[
            (0.5, 0.0, 0.82, 0.18),
            (0.82, 0.18, 0.5, 0.48),
            (0.5, 0.48, 0.18, 0.18),
            (0.18, 0.18, 0.5, 0.0),
            (0.5, 0.48, 0.88, 0.76),
            (0.88, 0.76, 0.5, 1.0),
            (0.5, 1.0, 0.12, 0.76),
            (0.12, 0.76, 0.5, 0.48),
        ],
        '9' => &[
            (0.22, 0.92, 0.56, 1.0),
            (0.56, 1.0, 0.88, 0.62),
            (0.88, 0.62, 0.86, 0.18),
            (0.86, 0.18, 0.5, 0.0),
            (0.5, 0.0, 0.14, 0.18),
            (0.14, 0.18, 0.18, 0.46),
            (0.18, 0.46, 0.54, 0.52),
            (0.54, 0.52, 0.86, 0.4),
        ],
        _ => &[
            (0.18, 0.22, 0.5, 0.0),
            (0.5, 0.0, 0.82, 0.22),
            (0.82, 0.22, 0.5, 0.56),
            (0.5, 0.56, 0.5, 0.72),
            (0.5, 0.94, 0.5, 0.97),
        ],
    };

    let mut min_d = f32::MAX;
    for &(ax, ay, bx, by) in segs {
        let d = seg_dist(u, v, ax, ay, bx, by);
        if d < min_d {
            min_d = d;
        }
    }
    min_d
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn make_test_png(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba(rgba));
        let mut buf = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut buf), ImageFormat::Png)
            .unwrap();
        buf
    }

    #[test]
    fn decodes_png_to_straight_rgba8() {
        let png = make_test_png(4, 3, [20, 140, 240, 128]);
        let decoded = decode_png_bytes(&png, None).expect("png decode");
        assert_eq!(decoded.width, 4);
        assert_eq!(decoded.height, 3);
        assert_eq!(decoded.pixels.len(), 4 * 3 * 4);
        assert_eq!(&decoded.pixels[0..4], &[20, 140, 240, 128]);
    }

    #[test]
    fn decodes_svg_to_straight_rgba8_demultiplied() {
        // 50% opacity pure red rectangle should demultiply back to ~(255, 0, 0, 128).
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="32" viewBox="0 0 64 32">
            <rect x="0" y="0" width="64" height="32" fill="#ff0000" fill-opacity="0.5"/>
        </svg>"##;
        let decoded = decode_svg_bytes(svg, 64, None).expect("svg decode");
        assert_eq!(decoded.width, 64);
        assert_eq!(decoded.height, 64);
        assert_eq!(decoded.pixels.len(), 64 * 64 * 4);

        // Top row is transparent letterbox padding (non-square 64x32 centered in 64x64).
        assert_eq!(decoded.pixels[3], 0);

        // Center pixel should be demultiplied straight red at ~50% alpha.
        let center_idx = (32 * 64 + 32) * 4;
        let r = decoded.pixels[center_idx];
        let g = decoded.pixels[center_idx + 1];
        let b = decoded.pixels[center_idx + 2];
        let a = decoded.pixels[center_idx + 3];
        assert!(a > 120 && a < 136, "unexpected alpha: {a}");
        assert!(r > 245, "expected straight red near 255, got {r}");
        assert!(g < 4 && b < 4, "expected near-zero g/b, got {g}/{b}");
    }

    #[test]
    fn synthesizes_deterministic_monogram_rgba8() {
        let mono = monogram_for_app_id("mystery-app");
        let a = render_monogram_rgba8(&mono, 64);
        let b = render_monogram_rgba8(&mono, 64);
        assert_eq!(a, b);
        assert_eq!(a.width, 64);
        assert_eq!(a.height, 64);
        assert_eq!(a.pixels.len(), 64 * 64 * 4);
        assert!(a.source_path.is_none());
        // Corner pixel outside squircle should be transparent; center band has opaque pixels.
        assert_eq!(a.pixels[3], 0);
        assert!(a.pixels[(32 * 64 + 32) * 4 + 3] > 250);
    }

    #[test]
    fn resolves_svg_and_largest_png_in_theme_hierarchy() {
        let base = std::env::temp_dir().join(format!("dock_xdg_icon_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("icons");
        let pixmaps = base.join("pixmaps");

        // Create theme "child" inheriting "hicolor".
        let child = root.join("child");
        fs::create_dir_all(child.join("48x48/apps")).unwrap();
        fs::create_dir_all(child.join("128x128/apps")).unwrap();
        fs::create_dir_all(child.join("256x256/apps")).unwrap();
        fs::write(
            child.join("index.theme"),
            "[Icon Theme]\nName=Child\nInherits=hicolor\n\n[48x48/apps]\nSize=48\nContext=Applications\nType=Fixed\n\n[128x128/apps]\nSize=128\nContext=Applications\nType=Fixed\n\n[256x256/apps]\nSize=256\nContext=Applications\nType=Fixed\n",
        )
        .unwrap();
        let png = make_test_png(2, 2, [0, 255, 0, 255]);
        fs::write(child.join("48x48/apps/sample.png"), &png).unwrap();
        fs::write(child.join("128x128/apps/sample.png"), &png).unwrap();
        fs::write(child.join("256x256/apps/sample.png"), &png).unwrap();

        let hicolor = root.join("hicolor");
        fs::create_dir_all(hicolor.join("scalable/apps")).unwrap();
        fs::write(
            hicolor.join("scalable/apps/vec-app.svg"),
            b"<svg xmlns='http://www.w3.org/2000/svg' width='16' height='16'/>",
        )
        .unwrap();
        fs::create_dir_all(&pixmaps).unwrap();
        fs::write(pixmaps.join("pix-only.png"), &png).unwrap();

        let themes = vec!["child".to_string()];
        // Largest clean PNG >= 64 should be 256x256.
        let found_png = resolve_icon_path_in("sample", 64, &themes, &[root.clone()], &[pixmaps.clone()]);
        assert_eq!(found_png.as_deref(), Some(child.join("256x256/apps/sample.png").as_path()));

        // Inherited SVG resolves cleanly.
        let found_svg = resolve_icon_path_in("vec-app", 64, &themes, &[root.clone()], &[pixmaps.clone()]);
        assert_eq!(
            found_svg.as_deref(),
            Some(hicolor.join("scalable/apps/vec-app.svg").as_path())
        );

        // Pixmaps fallback works.
        let found_pix = resolve_icon_path_in("pix-only", 64, &themes, &[root], &[pixmaps]);
        assert_eq!(found_pix.as_deref(), Some(base.join("pixmaps/pix-only.png").as_path()));

        // Missing icon falls back to deterministic monogram in resolve_and_decode_icon.
        let fallback = resolve_and_decode_icon(Some("definitely-no-such-icon-xyz"), "no-such-app", 48);
        assert_eq!(fallback.width, 48);
        assert_eq!(fallback.height, 48);
        assert!(fallback.source_path.is_none());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn rejects_png_bomb_header_before_allocating() {
        fn push_chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            out.extend_from_slice(tag);
            out.extend_from_slice(data);
            let mut crc: u32 = 0xffff_ffff;
            for &b in tag.iter().chain(data.iter()) {
                crc ^= u32::from(b);
                for _ in 0..8 {
                    let mask = (crc & 1).wrapping_neg();
                    crc = (crc >> 1) ^ (0xedb8_8320 & mask);
                }
            }
            out.extend_from_slice(&(!crc).to_be_bytes());
        }

        // Minimal valid PNG framing claiming 50000x50000 RGBA8 (~9.3 GiB uncompressed).
        let mut bomb = Vec::new();
        bomb.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        let mut ihdr = Vec::with_capacity(13);
        ihdr.extend_from_slice(&50_000u32.to_be_bytes());
        ihdr.extend_from_slice(&50_000u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        push_chunk(&mut bomb, b"IHDR", &ihdr);
        push_chunk(&mut bomb, b"IDAT", &[0x78, 0x9c, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01]);
        push_chunk(&mut bomb, b"IEND", &[]);

        let err = decode_png_bytes(&bomb, None).expect_err("must reject 50000x50000 PNG bomb");
        assert!(
            matches!(
                err,
                IconDecodeError::InvalidDimensions {
                    width: 50_000,
                    height: 50_000
                }
            ),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn rejects_oversized_icon_file() {
        let path = std::env::temp_dir().join(format!("dock_xdg_oversized_{}.png", std::process::id()));
        let file = File::create(&path).unwrap();
        file.set_len(MAX_ICON_FILE_BYTES + 1).unwrap();
        drop(file);

        let err = decode_icon_file(&path, 64).expect_err("must reject oversized file");
        let _ = fs::remove_file(&path);
        assert!(
            matches!(err, IconDecodeError::FileTooLarge { .. }),
            "unexpected error: {err}"
        );
    }
}
