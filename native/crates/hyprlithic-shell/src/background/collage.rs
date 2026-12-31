//! Binary-split `Collage` tree JSON engine (max 6 tiles, all 30 presets).
//!
//! Mirrors `services/Collage.qml`, `MultipleWalls.qml`, `MultipleWallsEditor.qml`:
//! - Leaf JSON: `{"t":"leaf","id":<int>,"img":"<abs_path_or_empty>"}`
//! - Split JSON: `{"t":"split","d":"v"|"h","r":<float 0.15..0.85>,"a":<node>,"b":<node>}`
//! - Max 6 tiles, gap default `30`, margin default `30`, radius default `30`.
//! - All 30 built-in presets verbatim from `services/Collage.qml`.

use std::time::{Duration, Instant};

pub const MAX_TILES: usize = 6;
pub const MIN_RATIO: f32 = 0.15;
pub const MAX_RATIO: f32 = 0.85;
pub const DEFAULT_GAP: f32 = 30.0;
pub const DEFAULT_MARGIN: f32 = 30.0;
pub const DEFAULT_RADIUS: f32 = 30.0;
pub const ENTRANCE_ARM_TIMEOUT_MS: u64 = 8000;
pub const ENTRANCE_ACTIVE_TIMEOUT_MS: u64 = 6000;

/// Split axis direction (`"v"` splits left/right, `"h"` splits top/bottom).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitDir {
    Vertical,
    Horizontal,
}

impl SplitDir {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Vertical => "v",
            Self::Horizontal => "h",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "v" | "V" => Some(Self::Vertical),
            "h" | "H" => Some(Self::Horizontal),
            _ => None,
        }
    }
}

/// Binary split tree node representing collage tiles.
#[derive(Debug, Clone, PartialEq)]
pub enum CollageNode {
    Leaf {
        id: u32,
        img: String,
    },
    Split {
        dir: SplitDir,
        ratio: f32,
        a: Box<CollageNode>,
        b: Box<CollageNode>,
    },
}

impl CollageNode {
    pub fn leaf(id: u32, img: impl Into<String>) -> Self {
        Self::Leaf {
            id,
            img: img.into(),
        }
    }

    pub fn split(dir: SplitDir, ratio: f32, a: CollageNode, b: CollageNode) -> Self {
        Self::Split {
            dir,
            ratio: ratio.clamp(MIN_RATIO, MAX_RATIO),
            a: Box::new(a),
            b: Box::new(b),
        }
    }

    pub fn leaf_count(&self) -> usize {
        match self {
            Self::Leaf { .. } => 1,
            Self::Split { a, b, .. } => a.leaf_count() + b.leaf_count(),
        }
    }

    pub fn first_leaf(&self) -> (u32, &str) {
        match self {
            Self::Leaf { id, img } => (*id, img.as_str()),
            Self::Split { a, .. } => a.first_leaf(),
        }
    }

    pub fn find_leaf(&self, target_id: u32) -> Option<&str> {
        match self {
            Self::Leaf { id, img } => (*id == target_id).then_some(img.as_str()),
            Self::Split { a, b, .. } => a.find_leaf(target_id).or_else(|| b.find_leaf(target_id)),
        }
    }

    pub fn collect_leaves(&self, out: &mut Vec<(u32, String)>) {
        match self {
            Self::Leaf { id, img } => out.push((*id, img.clone())),
            Self::Split { a, b, .. } => {
                a.collect_leaves(out);
                b.collect_leaves(out);
            }
        }
    }

    /// Structural signature matching `Collage.signature(node)`.
    pub fn signature(&self) -> String {
        match self {
            Self::Leaf { .. } => "L".to_string(),
            Self::Split { dir, ratio, a, b } => {
                format!(
                    "{}{}({},{})",
                    dir.as_str(),
                    (ratio * 100.0).round() as i32,
                    a.signature(),
                    b.signature()
                )
            }
        }
    }

    /// Serializes to exact QML `Collage` JSON format.
    pub fn to_json(&self) -> String {
        match self {
            Self::Leaf { id, img } => {
                format!(r#"{{"t":"leaf","id":{id},"img":"{}"}}"#, escape_json(img))
            }
            Self::Split { dir, ratio, a, b } => format!(
                r#"{{"t":"split","d":"{}","r":{:.4},"a":{},"b":{}}}"#,
                dir.as_str(),
                ratio.clamp(MIN_RATIO, MAX_RATIO),
                a.to_json(),
                b.to_json()
            ),
        }
    }

    /// Parses QML `Collage` JSON strictly, returning an error message on malformed input.
    pub fn from_json(input: &str) -> Result<Self, String> {
        let mut p = JsonParser::new(input);
        let node = p.parse_node()?;
        p.skip_ws();
        if !p.is_eof() {
            return Err("trailing characters after collage JSON".to_string());
        }
        Ok(node)
    }
}

/// Edge insets reserved for active bar/frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CollageInsets {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

/// Computed rectangle for a single leaf tile.
#[derive(Debug, Clone, PartialEq)]
pub struct LeafRect {
    pub id: u32,
    pub src: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Computed draggable gutter line for an internal split node.
#[derive(Debug, Clone, PartialEq)]
pub struct SplitGutter {
    pub path: String,
    pub dir: SplitDir,
    pub ratio: f32,
    pub fx: f32,
    pub fy: f32,
    pub fw: f32,
    pub fh: f32,
    pub line: f32,
    pub from: f32,
    pub to: f32,
    pub hit_size: f32,
}

/// Output of `CollageEngine::layout`.
#[derive(Debug, Clone, PartialEq)]
pub struct CollageLayout {
    pub leaves: Vec<LeafRect>,
    pub splits: Vec<SplitGutter>,
    pub area: (f32, f32, f32, f32),
}

/// Named collage preset specification.
#[derive(Debug, Clone, Copy)]
pub struct CollagePreset {
    pub name: &'static str,
    pub leaf_count: usize,
    build: fn() -> CollageNode,
}

impl CollagePreset {
    pub fn display_name(&self) -> String {
        let mut out = String::new();
        for (i, ch) in self.name.chars().enumerate() {
            if ch.is_ascii_uppercase() {
                out.push(' ');
                out.push(ch.to_ascii_lowercase());
            } else if i == 0 {
                out.push(ch.to_ascii_uppercase());
            } else {
                out.push(ch);
            }
        }
        format!("{out} ({})", self.leaf_count)
    }

    pub fn tree(&self) -> CollageNode {
        (self.build)()
    }
}

fn l() -> CollageNode {
    CollageNode::leaf(0, "")
}
fn v(r: f32, a: CollageNode, b: CollageNode) -> CollageNode {
    CollageNode::split(SplitDir::Vertical, r, a, b)
}
fn h(r: f32, a: CollageNode, b: CollageNode) -> CollageNode {
    CollageNode::split(SplitDir::Horizontal, r, a, b)
}

/// Exact 30 presets from `services/Collage.qml`.
pub const PRESETS: &[CollagePreset] = &[
    CollagePreset { name: "duo", leaf_count: 2, build: || v(0.5, l(), l()) },
    CollagePreset { name: "stack", leaf_count: 2, build: || h(0.5, l(), l()) },
    CollagePreset { name: "heroLeft", leaf_count: 3, build: || v(0.62, l(), h(0.5, l(), l())) },
    CollagePreset { name: "heroRight", leaf_count: 3, build: || v(0.38, h(0.5, l(), l()), l()) },
    CollagePreset { name: "heroTop", leaf_count: 3, build: || h(0.6, l(), v(0.5, l(), l())) },
    CollagePreset { name: "columns", leaf_count: 3, build: || v(0.333, l(), v(0.5, l(), l())) },
    CollagePreset { name: "grid", leaf_count: 4, build: || v(0.5, h(0.5, l(), l()), h(0.5, l(), l())) },
    CollagePreset { name: "heroThree", leaf_count: 4, build: || v(0.6, l(), h(0.333, l(), h(0.5, l(), l()))) },
    CollagePreset { name: "mosaic", leaf_count: 6, build: || v(0.5, h(0.5, l(), v(0.5, l(), l())), h(0.5, v(0.5, l(), l()), l())) },
    CollagePreset { name: "sixGrid", leaf_count: 6, build: || v(0.333, h(0.5, l(), l()), v(0.5, h(0.5, l(), l()), h(0.5, l(), l()))) },
    CollagePreset { name: "triptychRows", leaf_count: 3, build: || h(0.333, l(), h(0.5, l(), l())) },
    CollagePreset { name: "pillar", leaf_count: 3, build: || v(0.25, l(), v(0.667, l(), l())) },
    CollagePreset { name: "heroBottom", leaf_count: 3, build: || h(0.62, v(0.5, l(), l()), l()) },
    CollagePreset { name: "sidebarStack", leaf_count: 4, build: || v(0.3, h(0.333, l(), h(0.5, l(), l())), l()) },
    CollagePreset { name: "filmstrip", leaf_count: 4, build: || h(0.7, l(), v(0.333, l(), v(0.5, l(), l()))) },
    CollagePreset { name: "twinRail", leaf_count: 6, build: || v(0.7, h(0.5, l(), l()), h(0.25, l(), h(0.333, l(), h(0.5, l(), l())))) },
    CollagePreset { name: "topThree", leaf_count: 5, build: || h(0.5, v(0.333, l(), v(0.5, l(), l())), v(0.5, l(), l())) },
    CollagePreset { name: "bigPlusFour", leaf_count: 5, build: || v(0.5, l(), h(0.5, v(0.5, l(), l()), v(0.5, l(), l()))) },
    CollagePreset { name: "heroFive", leaf_count: 6, build: || v(0.5, l(), h(0.5, v(0.5, l(), l()), v(0.333, l(), v(0.5, l(), l())))) },
    CollagePreset { name: "cornerFour", leaf_count: 4, build: || v(0.5, l(), h(0.5, l(), v(0.5, l(), l()))) },
    CollagePreset { name: "wideBanner", leaf_count: 3, build: || h(0.3, l(), v(0.5, l(), l())) },
    CollagePreset { name: "unevenRight", leaf_count: 3, build: || v(0.5, l(), h(0.7, l(), l())) },
    CollagePreset { name: "unevenLeft", leaf_count: 3, build: || v(0.5, h(0.35, l(), l()), l()) },
    CollagePreset { name: "railThree", leaf_count: 4, build: || v(0.35, l(), h(0.333, l(), h(0.5, l(), l()))) },
    CollagePreset { name: "fourColumns", leaf_count: 4, build: || v(0.5, v(0.5, l(), l()), v(0.5, l(), l())) },
    CollagePreset { name: "fourRows", leaf_count: 4, build: || h(0.5, h(0.5, l(), l()), h(0.5, l(), l())) },
    CollagePreset { name: "centerHero", leaf_count: 5, build: || v(0.25, h(0.5, l(), l()), v(0.667, l(), h(0.5, l(), l()))) },
    CollagePreset { name: "heroTwoRows", leaf_count: 5, build: || h(0.55, l(), h(0.5, v(0.5, l(), l()), v(0.5, l(), l()))) },
    CollagePreset { name: "cornerSix", leaf_count: 6, build: || v(0.6, h(0.6, l(), v(0.5, l(), l())), h(0.333, l(), h(0.5, l(), l()))) },
    CollagePreset { name: "staggered", leaf_count: 5, build: || v(0.5, h(0.333, l(), h(0.5, l(), l())), h(0.5, l(), l())) },
];

/// Stateful Collage manager mirroring `services/Collage.qml`.
#[derive(Debug, Clone)]
pub struct CollageEngine {
    pub enabled: bool,
    pub gap: f32,
    pub margin: f32,
    pub radius: f32,
    pub next_id: u32,
    pub primary_id: u32,
    pub fallback_wallpaper: String,
    pub tree: CollageNode,
    pub dragging: bool,
    pub entrance_serial: u64,
    armed_until: Option<Instant>,
    entrance_until: Option<Instant>,
}

impl Default for CollageEngine {
    fn default() -> Self {
        Self {
            enabled: false,
            gap: DEFAULT_GAP,
            margin: DEFAULT_MARGIN,
            radius: DEFAULT_RADIUS,
            next_id: 2,
            primary_id: 1,
            fallback_wallpaper: String::new(),
            tree: CollageNode::leaf(1, ""),
            dragging: false,
            entrance_serial: 0,
            armed_until: None,
            entrance_until: None,
        }
    }
}

impl CollageEngine {
    pub fn from_json_or_default(tree_json: &str, fallback_wallpaper: impl Into<String>) -> Self {
        let fallback = fallback_wallpaper.into();
        let tree = CollageNode::from_json(tree_json).unwrap_or_else(|_| CollageNode::leaf(1, ""));
        let mut leaves = Vec::new();
        tree.collect_leaves(&mut leaves);
        let max_id = leaves.iter().map(|(id, _)| *id).max().unwrap_or(1);
        let primary_id = leaves.first().map(|(id, _)| *id).unwrap_or(1);
        Self {
            next_id: max_id + 1,
            primary_id,
            fallback_wallpaper: fallback,
            tree,
            ..Self::default()
        }
    }

    pub fn image_for_leaf(&self, img: &str) -> String {
        if img.is_empty() {
            self.fallback_wallpaper.clone()
        } else {
            img.to_string()
        }
    }

    pub fn primary_image(&self) -> String {
        let img = self
            .tree
            .find_leaf(self.primary_id)
            .unwrap_or_else(|| self.tree.first_leaf().1);
        self.image_for_leaf(img)
    }

    pub fn arm_entrance(&mut self, now: Instant) {
        self.armed_until = Some(now + Duration::from_millis(ENTRANCE_ARM_TIMEOUT_MS));
    }

    pub fn start_entrance_if_armed(&mut self, now: Instant) -> bool {
        if !self.enabled {
            return false;
        }
        let armed = self.armed_until.is_some_and(|t| now <= t);
        if !armed {
            self.armed_until = None;
            return false;
        }
        self.armed_until = None;
        self.entrance_serial += 1;
        self.entrance_until = Some(now + Duration::from_millis(ENTRANCE_ACTIVE_TIMEOUT_MS));
        true
    }

    pub fn entrance_active(&self, now: Instant) -> bool {
        self.entrance_until.is_some_and(|t| now < t)
    }

    pub fn split_leaf(&mut self, id: u32, dir: SplitDir) -> bool {
        if self.tree.leaf_count() >= MAX_TILES {
            return false;
        }
        let new_id = self.next_id;
        let fallback = self.fallback_wallpaper.clone();
        let mut did_split = false;
        let next = map_leaf(&self.tree, id, &mut |leaf_id, img| {
            did_split = true;
            let src = if img.is_empty() {
                fallback.clone()
            } else {
                img.to_string()
            };
            CollageNode::split(
                dir,
                0.5,
                CollageNode::leaf(leaf_id, img),
                CollageNode::leaf(new_id, src),
            )
        });
        if did_split {
            self.next_id += 1;
            self.tree = next;
        }
        did_split
    }

    pub fn remove_leaf(&mut self, id: u32) -> bool {
        if self.tree.leaf_count() <= 1 {
            return false;
        }
        let (next, removed) = remove_node(&self.tree, id);
        if removed {
            self.tree = next;
            if self.primary_id == id {
                self.primary_id = self.tree.first_leaf().0;
            }
        }
        removed
    }

    pub fn set_ratio(&mut self, path: &str, ratio: f32) -> bool {
        fn update(node: &mut CollageNode, bytes: &[u8], ratio: f32) -> bool {
            match (node, bytes) {
                (CollageNode::Split { ratio: r, .. }, []) => {
                    *r = ratio.clamp(MIN_RATIO, MAX_RATIO);
                    true
                }
                (CollageNode::Split { a, .. }, [b'a', rest @ ..]) => update(a, rest, ratio),
                (CollageNode::Split { b, .. }, [b'b', rest @ ..]) => update(b, rest, ratio),
                _ => false,
            }
        }
        update(&mut self.tree, path.as_bytes(), ratio)
    }

    pub fn reset_ratio_on_double_click(&mut self, path: &str) -> bool {
        self.set_ratio(path, 0.5)
    }

    pub fn set_image(&mut self, id: u32, path: &str) -> bool {
        let mut changed = false;
        self.tree = map_leaf(&self.tree, id, &mut |leaf_id, _| {
            changed = true;
            CollageNode::leaf(leaf_id, path)
        });
        if changed && id == self.primary_id && !path.is_empty() {
            self.fallback_wallpaper = path.to_string();
        }
        changed
    }

    pub fn set_primary(&mut self, id: u32) -> Option<String> {
        let img = self.tree.find_leaf(id)?.to_string();
        self.primary_id = id;
        if !img.is_empty() {
            self.fallback_wallpaper = img.clone();
            Some(img)
        } else {
            None
        }
    }

    pub fn current_preset(&self) -> Option<&'static str> {
        let sig = self.tree.signature();
        PRESETS
            .iter()
            .find(|p| p.tree().signature() == sig)
            .map(|p| p.name)
    }

    pub fn apply_preset_by_name(&mut self, name: &str) -> bool {
        let Some(preset) = PRESETS.iter().find(|p| p.name == name) else {
            return false;
        };
        let mut current = Vec::new();
        self.tree.collect_leaves(&mut current);
        let primary_img = self.primary_image();
        let mut images = vec![primary_img];
        for (id, img) in current {
            if id != self.primary_id {
                images.push(self.image_for_leaf(&img));
            }
        }
        let mut next_id = 1u32;
        fn assign(node: &CollageNode, next_id: &mut u32, images: &[String]) -> CollageNode {
            match node {
                CollageNode::Leaf { .. } => {
                    let id = *next_id;
                    *next_id += 1;
                    let img = images
                        .get(((id - 1) as usize) % images.len().max(1))
                        .cloned()
                        .unwrap_or_default();
                    CollageNode::leaf(id, img)
                }
                CollageNode::Split { dir, ratio, a, b } => CollageNode::split(
                    *dir,
                    *ratio,
                    assign(a, next_id, images),
                    assign(b, next_id, images),
                ),
            }
        }
        self.tree = assign(&preset.tree(), &mut next_id, &images);
        self.next_id = next_id;
        self.primary_id = 1;
        true
    }

    pub fn reset(&mut self) {
        self.next_id = 2;
        self.primary_id = 1;
        self.tree = CollageNode::leaf(1, self.fallback_wallpaper.clone());
    }

    pub fn is_supported_image_path(path: &str) -> bool {
        let lower = path.to_ascii_lowercase();
        [".png", ".jpg", ".jpeg", ".webp", ".bmp", ".gif"]
            .iter()
            .any(|ext| lower.ends_with(ext))
    }

    /// Computes reserved bar/frame edge insets matching `Collage.barInsets(screenName)`.
    #[allow(clippy::too_many_arguments)]
    pub fn bar_insets(
        show_frame: bool,
        frame_thickness: f32,
        bar_open: bool,
        screen_locked: bool,
        bar_on_screen: bool,
        bar_auto_hide: bool,
        bar_vertical: bool,
        bar_bottom: bool,
        bar_thickness: f32,
    ) -> CollageInsets {
        let base = if show_frame { frame_thickness.max(0.0) } else { 0.0 };
        let mut insets = CollageInsets {
            left: base,
            right: base,
            top: base,
            bottom: base,
        };
        if bar_open && !screen_locked && bar_on_screen && !bar_auto_hide {
            let t = bar_thickness.max(base);
            match (bar_vertical, bar_bottom) {
                (true, false) => insets.left = t,
                (true, true) => insets.right = t,
                (false, false) => insets.top = t,
                (false, true) => insets.bottom = t,
            }
        }
        insets
    }

    /// Computes clamped split ratio (`0.15..=0.85`) when dragging `gutter` to `(px, py)`.
    pub fn drag_ratio_from_pointer(
        gutter: &SplitGutter,
        area: (f32, f32, f32, f32),
        px: f32,
        py: f32,
    ) -> f32 {
        let (x0, y0, area_w, area_h) = area;
        let raw = match gutter.dir {
            SplitDir::Vertical => {
                let start = x0 + gutter.fx * area_w;
                let span = (gutter.fw * area_w).max(1.0);
                (px - start) / span
            }
            SplitDir::Horizontal => {
                let start = y0 + gutter.fy * area_h;
                let span = (gutter.fh * area_h).max(1.0);
                (py - start) / span
            }
        };
        raw.clamp(MIN_RATIO, MAX_RATIO)
    }

    /// Handles a single-image URI drop onto tile `id` matching `Collage.dropImage`.
    pub fn drop_image(&mut self, id: u32, uris: &[String]) -> bool {
        if uris.len() != 1 {
            return false;
        }
        let path = uris[0].trim().strip_prefix("file://").unwrap_or(uris[0].trim());
        if !Self::is_supported_image_path(path) {
            return false;
        }
        self.set_image(id, path)
    }

    /// Computes tile rectangles and draggable split gutters for `width x height`.
    pub fn layout(&self, width: f32, height: f32, insets: CollageInsets) -> CollageLayout {
        let eps = 0.0005f32;
        let x0 = self.margin + insets.left;
        let y0 = self.margin + insets.top;
        let area_w = (width - x0 - self.margin - insets.right).max(1.0);
        let area_h = (height - y0 - self.margin - insets.bottom).max(1.0);
        let gap = self.gap;
        let mut leaves = Vec::new();
        let mut splits = Vec::new();

        #[allow(clippy::too_many_arguments)]
        fn walk(
            engine: &CollageEngine,
            node: &CollageNode,
            fx: f32,
            fy: f32,
            fw: f32,
            fh: f32,
            path: &str,
            x0: f32,
            y0: f32,
            area_w: f32,
            area_h: f32,
            gap: f32,
            eps: f32,
            leaves: &mut Vec<LeafRect>,
            splits: &mut Vec<SplitGutter>,
        ) {
            match node {
                CollageNode::Leaf { id, img } => {
                    let left = if fx < eps { 0.0 } else { gap * 0.5 };
                    let right = if fx + fw > 1.0 - eps { 0.0 } else { gap * 0.5 };
                    let top = if fy < eps { 0.0 } else { gap * 0.5 };
                    let bottom = if fy + fh > 1.0 - eps { 0.0 } else { gap * 0.5 };
                    leaves.push(LeafRect {
                        id: *id,
                        src: engine.image_for_leaf(img),
                        x: x0 + fx * area_w + left,
                        y: y0 + fy * area_h + top,
                        w: (fw * area_w - left - right).max(1.0),
                        h: (fh * area_h - top - bottom).max(1.0),
                    });
                }
                CollageNode::Split { dir, ratio, a, b } => {
                    let vertical = *dir == SplitDir::Vertical;
                    let edge_start = if vertical {
                        if fy < eps { 0.0 } else { gap * 0.5 }
                    } else if fx < eps {
                        0.0
                    } else {
                        gap * 0.5
                    };
                    let edge_end = if vertical {
                        if fy + fh > 1.0 - eps { 0.0 } else { gap * 0.5 }
                    } else if fx + fw > 1.0 - eps {
                        0.0
                    } else {
                        gap * 0.5
                    };
                    splits.push(SplitGutter {
                        path: path.to_string(),
                        dir: *dir,
                        ratio: *ratio,
                        fx,
                        fy,
                        fw,
                        fh,
                        line: if vertical {
                            x0 + (fx + fw * ratio) * area_w
                        } else {
                            y0 + (fy + fh * ratio) * area_h
                        },
                        from: if vertical {
                            y0 + fy * area_h + edge_start
                        } else {
                            x0 + fx * area_w + edge_start
                        },
                        to: if vertical {
                            y0 + (fy + fh) * area_h - edge_end
                        } else {
                            x0 + (fx + fw) * area_w - edge_end
                        },
                        hit_size: gap.max(20.0),
                    });
                    let path_a = format!("{path}a");
                    let path_b = format!("{path}b");
                    if vertical {
                        walk(engine, a, fx, fy, fw * ratio, fh, &path_a, x0, y0, area_w, area_h, gap, eps, leaves, splits);
                        walk(engine, b, fx + fw * ratio, fy, fw * (1.0 - ratio), fh, &path_b, x0, y0, area_w, area_h, gap, eps, leaves, splits);
                    } else {
                        walk(engine, a, fx, fy, fw, fh * ratio, &path_a, x0, y0, area_w, area_h, gap, eps, leaves, splits);
                        walk(engine, b, fx, fy + fh * ratio, fw, fh * (1.0 - ratio), &path_b, x0, y0, area_w, area_h, gap, eps, leaves, splits);
                    }
                }
            }
        }

        walk(self, &self.tree, 0.0, 0.0, 1.0, 1.0, "", x0, y0, area_w, area_h, gap, eps, &mut leaves, &mut splits);
        CollageLayout {
            leaves,
            splits,
            area: (x0, y0, area_w, area_h),
        }
    }
}

fn map_leaf<F>(node: &CollageNode, target_id: u32, f: &mut F) -> CollageNode
where
    F: FnMut(u32, &str) -> CollageNode,
{
    match node {
        CollageNode::Leaf { id, img } => {
            if *id == target_id {
                f(*id, img)
            } else {
                node.clone()
            }
        }
        CollageNode::Split { dir, ratio, a, b } => CollageNode::split(
            *dir,
            *ratio,
            map_leaf(a, target_id, f),
            map_leaf(b, target_id, f),
        ),
    }
}

fn remove_node(node: &CollageNode, target_id: u32) -> (CollageNode, bool) {
    match node {
        CollageNode::Leaf { .. } => (node.clone(), false),
        CollageNode::Split { dir, ratio, a, b } => {
            if let CollageNode::Leaf { id, .. } = a.as_ref()
                && *id == target_id
            {
                return ((**b).clone(), true);
            }
            if let CollageNode::Leaf { id, .. } = b.as_ref()
                && *id == target_id
            {
                return ((**a).clone(), true);
            }
            let (na, ra) = remove_node(a, target_id);
            if ra {
                return (CollageNode::split(*dir, *ratio, na, (**b).clone()), true);
            }
            let (nb, rb) = remove_node(b, target_id);
            (CollageNode::split(*dir, *ratio, (**a).clone(), nb), rb)
        }
    }
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn expect_byte(&mut self, b: u8) -> Result<(), String> {
        self.skip_ws();
        if self.bytes.get(self.pos) == Some(&b) {
            self.pos += 1;
            Ok(())
        } else {
            Err(format!("expected '{}' at offset {}", b as char, self.pos))
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.skip_ws();
        self.expect_byte(b'"')?;
        let mut buf: Vec<u8> = Vec::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            if b == b'"' {
                return String::from_utf8(buf)
                    .map_err(|_| "invalid UTF-8 in collage JSON string".to_string());
            }
            if b == b'\\' {
                let esc = *self
                    .bytes
                    .get(self.pos)
                    .ok_or_else(|| "unterminated escape".to_string())?;
                self.pos += 1;
                match esc {
                    b'"' => buf.push(b'"'),
                    b'\\' => buf.push(b'\\'),
                    b'/' => buf.push(b'/'),
                    b'b' => buf.push(0x08),
                    b'f' => buf.push(0x0c),
                    b'n' => buf.push(b'\n'),
                    b'r' => buf.push(b'\r'),
                    b't' => buf.push(b'\t'),
                    b'u' => {
                        let cp = self.parse_hex4()?;
                        let code = if (0xD800..=0xDBFF).contains(&cp)
                            && self.bytes.get(self.pos) == Some(&b'\\')
                            && self.bytes.get(self.pos + 1) == Some(&b'u')
                        {
                            self.pos += 2;
                            let low = self.parse_hex4()?;
                            if !(0xDC00..=0xDFFF).contains(&low) {
                                return Err("invalid low UTF-16 surrogate".to_string());
                            }
                            0x10000 + (((cp as u32 - 0xD800) << 10) | (low as u32 - 0xDC00))
                        } else {
                            cp as u32
                        };
                        let ch = char::from_u32(code)
                            .ok_or_else(|| "invalid unicode scalar in collage JSON".to_string())?;
                        let mut tmp = [0u8; 4];
                        buf.extend_from_slice(ch.encode_utf8(&mut tmp).as_bytes());
                    }
                    _ => return Err("unsupported JSON escape".to_string()),
                }
            } else {
                buf.push(b);
            }
        }
        Err("unterminated JSON string".to_string())
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        let slice = self
            .bytes
            .get(self.pos..self.pos + 4)
            .ok_or_else(|| "truncated \\u escape".to_string())?;
        self.pos += 4;
        let s = std::str::from_utf8(slice).map_err(|_| "invalid hex escape".to_string())?;
        u16::from_str_radix(s, 16).map_err(|_| format!("bad hex escape '{s}'"))
    }

    fn parse_number(&mut self) -> Result<f64, String> {
        self.skip_ws();
        let start = self.pos;
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')
        {
            self.pos += 1;
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| "invalid UTF-8 number".to_string())?;
        s.parse::<f64>()
            .map_err(|_| format!("invalid number '{s}'"))
    }

    fn parse_node(&mut self) -> Result<CollageNode, String> {
        self.expect_byte(b'{')?;
        let mut kind: Option<String> = None;
        let mut id: Option<u32> = None;
        let mut img = String::new();
        let mut dir: Option<SplitDir> = None;
        let mut ratio: Option<f32> = None;
        let mut a: Option<CollageNode> = None;
        let mut b: Option<CollageNode> = None;

        loop {
            self.skip_ws();
            if self.bytes.get(self.pos) == Some(&b'}') {
                self.pos += 1;
                break;
            }
            let key = self.parse_string()?;
            self.expect_byte(b':')?;
            match key.as_str() {
                "t" => kind = Some(self.parse_string()?),
                "id" => id = Some(self.parse_number()?.max(0.0) as u32),
                "img" => img = self.parse_string()?,
                "d" => {
                    let s = self.parse_string()?;
                    dir = Some(SplitDir::parse(&s).ok_or_else(|| format!("bad split dir '{s}'"))?);
                }
                "r" => ratio = Some(self.parse_number()? as f32),
                "a" => a = Some(self.parse_node()?),
                "b" => b = Some(self.parse_node()?),
                _ => return Err(format!("unexpected collage key '{key}'")),
            }
            self.skip_ws();
            if self.bytes.get(self.pos) == Some(&b',') {
                self.pos += 1;
            }
        }

        match kind.as_deref() {
            Some("leaf") => Ok(CollageNode::leaf(id.ok_or("leaf missing id")?, img)),
            Some("split") => Ok(CollageNode::split(
                dir.ok_or("split missing d")?,
                ratio.ok_or("split missing r")?,
                a.ok_or("split missing a")?,
                b.ok_or("split missing b")?,
            )),
            _ => Err("collage node missing valid 't'".to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_config_sample_and_round_trips() {
        let sample = r#"{"t":"leaf","id":2,"img":"/home/fsociety/Pictures/Wallpapers/wallhaven_3q6m6y.png"}"#;
        let node = CollageNode::from_json(sample).unwrap();
        assert_eq!(node.leaf_count(), 1);
        assert_eq!(node.first_leaf().0, 2);
        let serialized = node.to_json();
        assert_eq!(CollageNode::from_json(&serialized).unwrap(), node);
    }

    #[test]
    fn has_all_30_presets_within_max_tiles() {
        assert_eq!(PRESETS.len(), 30);
        for p in PRESETS {
            let t = p.tree();
            assert_eq!(t.leaf_count(), p.leaf_count, "preset {}", p.name);
            assert!(t.leaf_count() <= MAX_TILES, "preset {} exceeds maxTiles", p.name);
        }
    }

    #[test]
    fn split_remove_ratio_clamp_and_layout_math() {
        let mut eng = CollageEngine::from_json_or_default(
            r#"{"t":"leaf","id":2,"img":"/a.png"}"#,
            "/fallback.png",
        );
        assert!(eng.split_leaf(2, SplitDir::Vertical));
        assert!(eng.set_ratio("", 0.05)); // clamped to 0.15
        let lay = eng.layout(
            1920.0,
            1080.0,
            CollageInsets {
                top: 44.0,
                left: 0.0,
                right: 0.0,
                bottom: 0.0,
            },
        );
        assert_eq!(lay.leaves.len(), 2);
        assert_eq!(lay.splits.len(), 1);
        assert!((lay.splits[0].ratio - 0.15).abs() < 0.001);
        assert_eq!(lay.splits[0].hit_size, 30.0);
        assert!(eng.reset_ratio_on_double_click(""));
        assert!(eng.apply_preset_by_name("sixGrid"));
        assert_eq!(eng.tree.leaf_count(), 6);
        assert!(!eng.split_leaf(1, SplitDir::Horizontal)); // capped at 6
        assert_eq!(eng.current_preset(), Some("sixGrid"));
        assert!(eng.remove_leaf(1));
        assert_eq!(eng.tree.leaf_count(), 5);
    }

    #[test]
    fn handles_utf8_paths_bar_insets_and_gutter_drag() {
        let sample = r#"{"t":"leaf","id":1,"img":"/home/user/Pictures/café_\u2605.png"}"#;
        let parsed = CollageNode::from_json(sample).unwrap();
        assert_eq!(parsed.first_leaf().1, "/home/user/Pictures/café_★.png");

        let insets = CollageEngine::bar_insets(true, 10.0, true, false, true, false, false, false, 44.0);
        assert_eq!(insets.top, 44.0);
        assert_eq!(insets.left, 10.0);

        let gutter = SplitGutter {
            path: String::new(),
            dir: SplitDir::Vertical,
            ratio: 0.5,
            fx: 0.0,
            fy: 0.0,
            fw: 1.0,
            fh: 1.0,
            line: 500.0,
            from: 0.0,
            to: 1000.0,
            hit_size: 30.0,
        };
        assert!((CollageEngine::drag_ratio_from_pointer(&gutter, (0.0, 0.0, 1000.0, 800.0), 750.0, 0.0) - 0.75).abs() < 0.001);
        assert_eq!(CollageEngine::drag_ratio_from_pointer(&gutter, (0.0, 0.0, 1000.0, 800.0), 10.0, 0.0), MIN_RATIO);
    }
}
