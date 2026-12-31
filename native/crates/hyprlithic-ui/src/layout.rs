//! Headless layout solver: Flexbox (row/col, gap, padding, justify, align, grow/shrink, wrap),
//! Stack/Anchor, Grid, ScrollView viewport, and pluggable `TextMeasurer` trait.

use crate::ffi::{Rect, TextMeasureRequest};
use crate::scene::NodeId;
use std::collections::HashMap;

/// 2D size in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Size {
    pub w: f32,
    pub h: f32,
}

impl Size {
    pub const ZERO: Self = Self { w: 0.0, h: 0.0 };

    #[inline]
    pub const fn new(w: f32, h: f32) -> Self {
        Self { w, h }
    }
}

/// Edge insets (padding / margin).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Edges {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Edges {
    pub const ZERO: Self = Self::all(0.0);

    #[inline]
    pub const fn all(v: f32) -> Self {
        Self {
            top: v,
            right: v,
            bottom: v,
            left: v,
        }
    }

    #[inline]
    pub const fn xy(horizontal: f32, vertical: f32) -> Self {
        Self {
            top: vertical,
            right: horizontal,
            bottom: vertical,
            left: horizontal,
        }
    }

    #[inline]
    pub fn h_sum(self) -> f32 {
        self.left + self.right
    }

    #[inline]
    pub fn v_sum(self) -> f32 {
        self.top + self.bottom
    }
}

/// Available layout space bounds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Constraints {
    pub min_w: f32,
    pub max_w: f32,
    pub min_h: f32,
    pub max_h: f32,
}

impl Constraints {
    pub const fn tight(w: f32, h: f32) -> Self {
        Self {
            min_w: w,
            max_w: w,
            min_h: h,
            max_h: h,
        }
    }

    pub const fn loose(max_w: f32, max_h: f32) -> Self {
        Self {
            min_w: 0.0,
            max_w,
            min_h: 0.0,
            max_h,
        }
    }

    #[inline]
    pub fn clamp_size(self, s: Size) -> Size {
        Size::new(
            s.w.clamp(self.min_w, self.max_w.max(self.min_w)),
            s.h.clamp(self.min_h, self.max_h.max(self.min_h)),
        )
    }
}

/// Pluggable text measurement backend (Pango/Cairo/HarfBuzz in `render-core`, mock in unit tests).
pub trait TextMeasurer {
    fn measure(&self, req: &TextMeasureRequest) -> Size;
}

/// Deterministic headless text measurer for unit tests and offline layout verification.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MockTextMeasurer {
    /// Approximate glyph advance relative to font size (default `0.56`).
    pub advance_ratio: f32,
    /// Approximate line height relative to font size (default `1.25`).
    pub line_height_ratio: f32,
}

impl Default for MockTextMeasurer {
    fn default() -> Self {
        Self {
            advance_ratio: 0.56,
            line_height_ratio: 1.25,
        }
    }
}

impl TextMeasurer for MockTextMeasurer {
    fn measure(&self, req: &TextMeasureRequest) -> Size {
        let wdth_scale = (req.width_axis / 100.0).clamp(0.5, 2.0);
        let char_w = req.font_size * self.advance_ratio * wdth_scale;
        let line_h = req.font_size * self.line_height_ratio;
        if req.text.is_empty() {
            return Size::new(0.0, line_h);
        }

        let mut max_line_w = 0.0_f32;
        let mut lines = 0usize;
        for raw_line in req.text.split('\n') {
            let raw_chars = raw_line.chars().count();
            let raw_w = raw_chars as f32 * char_w;
            if let Some(limit) = req.max_width
                && limit > char_w
                && raw_w > limit
            {
                let per_line = (limit / char_w).floor().max(1.0) as usize;
                let wrapped = raw_chars.div_ceil(per_line);
                lines += wrapped.max(1);
                max_line_w = max_line_w.max(per_line as f32 * char_w);
            } else {
                lines += 1;
                max_line_w = max_line_w.max(raw_w);
            }
        }
        Size::new(max_line_w, lines.max(1) as f32 * line_h)
    }
}

/// Callback adapter ready to wrap `render-core`'s `hyprlithic_renderer_measure_text`.
pub struct CallbackTextMeasurer<F>(pub F);

impl<F> TextMeasurer for CallbackTextMeasurer<F>
where
    F: Fn(&TextMeasureRequest) -> Size,
{
    fn measure(&self, req: &TextMeasureRequest) -> Size {
        (self.0)(req)
    }
}

/// Dimension specifier.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Dim {
    #[default]
    Auto,
    Px(f32),
    Percent(f32),
}

impl Dim {
    pub fn resolve(self, available: f32) -> Option<f32> {
        match self {
            Self::Auto => None,
            Self::Px(px) => Some(px.max(0.0)),
            Self::Percent(p) if available.is_finite() => Some((available * p).max(0.0)),
            Self::Percent(_) => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlexDirection {
    #[default]
    Row,
    RowReverse,
    Column,
    ColumnReverse,
}

impl FlexDirection {
    #[inline]
    pub const fn is_row(self) -> bool {
        matches!(self, Self::Row | Self::RowReverse)
    }

    #[inline]
    pub const fn is_reverse(self) -> bool {
        matches!(self, Self::RowReverse | Self::ColumnReverse)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum JustifyContent {
    #[default]
    Start,
    Center,
    End,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AlignItems {
    #[default]
    Start,
    Center,
    End,
    Stretch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlexWrap {
    #[default]
    NoWrap,
    Wrap,
}

/// Flexbox container properties.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FlexStyle {
    pub direction: FlexDirection,
    pub justify: JustifyContent,
    pub align: AlignItems,
    pub wrap: FlexWrap,
    pub gap: f32,
    pub row_gap: f32,
}

/// Anchor rules for `Stack` children.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Anchor {
    pub top: Option<f32>,
    pub bottom: Option<f32>,
    pub left: Option<f32>,
    pub right: Option<f32>,
    pub center_x: bool,
    pub center_y: bool,
}

impl Anchor {
    pub const FILL: Self = Self {
        top: Some(0.0),
        bottom: Some(0.0),
        left: Some(0.0),
        right: Some(0.0),
        center_x: false,
        center_y: false,
    };

    pub const CENTER: Self = Self {
        top: None,
        bottom: None,
        left: None,
        right: None,
        center_x: true,
        center_y: true,
    };
}

/// Uniform-column Grid properties (used by `AvatarPopup` 4-col, `ResourcesPopup` 2x4,
/// `WeatherPopup` 2x3, `SysTray` `ceil(sqrt(N))`-col).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridStyle {
    pub columns: usize,
    pub column_gap: f32,
    pub row_gap: f32,
    pub fixed_row_height: Option<f32>,
}

impl Default for GridStyle {
    fn default() -> Self {
        Self {
            columns: 2,
            column_gap: 8.0,
            row_gap: 8.0,
            fixed_row_height: None,
        }
    }
}

/// ScrollView viewport state.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ScrollViewport {
    pub scroll_x: f32,
    pub scroll_y: f32,
    pub content_size: Size,
    pub viewport_size: Size,
    pub horizontal: bool,
    pub vertical: bool,
}

impl ScrollViewport {
    #[inline]
    pub fn max_scroll_x(self) -> f32 {
        (self.content_size.w - self.viewport_size.w).max(0.0)
    }

    #[inline]
    pub fn max_scroll_y(self) -> f32 {
        (self.content_size.h - self.viewport_size.h).max(0.0)
    }

    pub fn clamp(&mut self) {
        self.scroll_x = if self.horizontal {
            self.scroll_x.clamp(0.0, self.max_scroll_x())
        } else {
            0.0
        };
        self.scroll_y = if self.vertical {
            self.scroll_y.clamp(0.0, self.max_scroll_y())
        } else {
            0.0
        };
    }

    pub fn visible_rect(self) -> Rect {
        Rect::new(
            self.scroll_x,
            self.scroll_y,
            self.viewport_size.w,
            self.viewport_size.h,
        )
    }
}

/// Layout container / leaf kind.
#[derive(Debug, Clone, PartialEq)]
pub enum LayoutKind {
    Leaf,
    Text(TextMeasureRequest),
    Flex(FlexStyle),
    Stack,
    Grid(GridStyle),
    Scroll(ScrollViewport),
}

impl Default for LayoutKind {
    fn default() -> Self {
        Self::Leaf
    }
}

/// Full layout style for a node.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutStyle {
    pub kind: LayoutKind,
    pub width: Dim,
    pub height: Dim,
    pub min_w: f32,
    pub max_w: f32,
    pub min_h: f32,
    pub max_h: f32,
    pub padding: Edges,
    pub margin: Edges,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub flex_basis: Dim,
    pub align_self: Option<AlignItems>,
    pub anchor: Option<Anchor>,
}

impl Default for LayoutStyle {
    fn default() -> Self {
        Self {
            kind: LayoutKind::Leaf,
            width: Dim::Auto,
            height: Dim::Auto,
            min_w: 0.0,
            max_w: f32::INFINITY,
            min_h: 0.0,
            max_h: f32::INFINITY,
            padding: Edges::ZERO,
            margin: Edges::ZERO,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: Dim::Auto,
            align_self: None,
            anchor: None,
        }
    }
}

/// Declarative layout tree node.
#[derive(Debug, Clone)]
pub struct LayoutNode {
    pub id: NodeId,
    pub style: LayoutStyle,
    pub children: Vec<LayoutNode>,
}

impl LayoutNode {
    pub fn new(id: NodeId, style: LayoutStyle, children: Vec<LayoutNode>) -> Self {
        Self {
            id,
            style,
            children,
        }
    }
}

/// Computed absolute layout results.
#[derive(Debug, Clone, Default)]
pub struct LayoutTree {
    pub rects: HashMap<NodeId, Rect>,
    pub scroll_contents: HashMap<NodeId, Size>,
}

impl LayoutTree {
    #[inline]
    pub fn get(&self, id: NodeId) -> Option<Rect> {
        self.rects.get(&id).copied()
    }

    #[inline]
    pub fn content_size(&self, id: NodeId) -> Option<Size> {
        self.scroll_contents.get(&id).copied()
    }
}

/// Solve a `LayoutNode` tree within `constraints` placed at `(origin_x, origin_y)`.
pub fn compute_layout(
    root: &LayoutNode,
    origin_x: f32,
    origin_y: f32,
    constraints: Constraints,
    measurer: &dyn TextMeasurer,
) -> LayoutTree {
    let mut tree = LayoutTree::default();
    let root_size = measure_node(root, constraints, measurer);
    let root_rect = Rect::new(origin_x, origin_y, root_size.w, root_size.h);
    layout_node(root, root_rect, measurer, &mut tree);
    tree
}

fn clamp_with_style(style: &LayoutStyle, s: Size, constraints: Constraints) -> Size {
    let min_w = style.min_w.max(constraints.min_w);
    let max_w = style.max_w.min(constraints.max_w).max(min_w);
    let min_h = style.min_h.max(constraints.min_h);
    let max_h = style.max_h.min(constraints.max_h).max(min_h);
    Size::new(s.w.clamp(min_w, max_w), s.h.clamp(min_h, max_h))
}

/// Measure a node's preferred border-box size under `constraints`.
pub fn measure_node(
    node: &LayoutNode,
    constraints: Constraints,
    measurer: &dyn TextMeasurer,
) -> Size {
    let st = &node.style;
    let explicit_w = st.width.resolve(constraints.max_w);
    let explicit_h = st.height.resolve(constraints.max_h);

    let pad_w = st.padding.h_sum();
    let pad_h = st.padding.v_sum();
    let inner_max_w = (explicit_w.unwrap_or(constraints.max_w) - pad_w).max(0.0);
    let inner_max_h = (explicit_h.unwrap_or(constraints.max_h) - pad_h).max(0.0);

    let inner = match &st.kind {
        LayoutKind::Leaf => Size::ZERO,
        LayoutKind::Text(req) => {
            let mut r = req.clone();
            if r.max_width.is_none() && inner_max_w.is_finite() {
                r.max_width = Some(inner_max_w);
            }
            measurer.measure(&r)
        }
        LayoutKind::Flex(flex) => {
            measure_flex(&node.children, *flex, inner_max_w, inner_max_h, measurer)
        }
        LayoutKind::Stack => {
            let mut max_w = 0.0_f32;
            let mut max_h = 0.0_f32;
            for ch in &node.children {
                let cs = measure_node(
                    ch,
                    Constraints::loose(inner_max_w, inner_max_h),
                    measurer,
                );
                max_w = max_w.max(cs.w + ch.style.margin.h_sum());
                max_h = max_h.max(cs.h + ch.style.margin.v_sum());
            }
            Size::new(max_w, max_h)
        }
        LayoutKind::Grid(grid) => {
            measure_grid(&node.children, *grid, inner_max_w, measurer)
        }
        LayoutKind::Scroll(vp) => {
            let child_max_w = if vp.horizontal { f32::INFINITY } else { inner_max_w };
            let child_max_h = if vp.vertical { f32::INFINITY } else { inner_max_h };
            let mut cw = 0.0_f32;
            let mut ch_sum = 0.0_f32;
            for ch in &node.children {
                let cs = measure_node(ch, Constraints::loose(child_max_w, child_max_h), measurer);
                cw = cw.max(cs.w + ch.style.margin.h_sum());
                ch_sum += cs.h + ch.style.margin.v_sum();
            }
            Size::new(cw.min(inner_max_w), ch_sum.min(inner_max_h))
        }
    };

    let raw = Size::new(
        explicit_w.unwrap_or(inner.w + pad_w),
        explicit_h.unwrap_or(inner.h + pad_h),
    );
    clamp_with_style(st, raw, constraints)
}

fn measure_flex(
    children: &[LayoutNode],
    flex: FlexStyle,
    max_w: f32,
    max_h: f32,
    measurer: &dyn TextMeasurer,
) -> Size {
    let is_row = flex.direction.is_row();
    let main_limit = if is_row { max_w } else { max_h };
    let cross_limit = if is_row { max_h } else { max_w };

    let mut cur_main = 0.0_f32;
    let mut cur_cross = 0.0_f32;
    let mut max_main = 0.0_f32;
    let mut total_cross = 0.0_f32;
    let mut items_in_line = 0usize;

    for ch in children {
        let cs = measure_node(ch, Constraints::loose(max_w, max_h), measurer);
        let item_main = if is_row {
            ch.style.flex_basis.resolve(main_limit).unwrap_or(cs.w) + ch.style.margin.h_sum()
        } else {
            ch.style.flex_basis.resolve(main_limit).unwrap_or(cs.h) + ch.style.margin.v_sum()
        };
        let item_cross = if is_row {
            cs.h + ch.style.margin.v_sum()
        } else {
            cs.w + ch.style.margin.h_sum()
        };
        let needed_gap = if items_in_line > 0 { flex.gap } else { 0.0 };
        if flex.wrap == FlexWrap::Wrap
            && items_in_line > 0
            && main_limit.is_finite()
            && cur_main + needed_gap + item_main > main_limit
        {
            max_main = max_main.max(cur_main);
            total_cross += cur_cross + flex.row_gap;
            cur_main = item_main;
            cur_cross = item_cross;
            items_in_line = 1;
        } else {
            cur_main += needed_gap + item_main;
            cur_cross = cur_cross.max(item_cross);
            items_in_line += 1;
        }
    }
    max_main = max_main.max(cur_main);
    total_cross += cur_cross;
    let _ = cross_limit;
    if is_row {
        Size::new(max_main, total_cross)
    } else {
        Size::new(total_cross, max_main)
    }
}

fn measure_grid(
    children: &[LayoutNode],
    grid: GridStyle,
    max_w: f32,
    measurer: &dyn TextMeasurer,
) -> Size {
    let cols = grid.columns.max(1);
    if children.is_empty() {
        return Size::ZERO;
    }
    let col_w = if max_w.is_finite() {
        ((max_w - grid.column_gap * (cols.saturating_sub(1) as f32)) / cols as f32).max(0.0)
    } else {
        let mut widest = 0.0_f32;
        for ch in children {
            let cs = measure_node(ch, Constraints::loose(f32::INFINITY, f32::INFINITY), measurer);
            widest = widest.max(cs.w + ch.style.margin.h_sum());
        }
        widest
    };
    let rows = children.len().div_ceil(cols);
    let mut total_h = 0.0_f32;
    for r in 0..rows {
        let mut row_h = grid.fixed_row_height.unwrap_or(0.0);
        if grid.fixed_row_height.is_none() {
            for c in 0..cols {
                let idx = r * cols + c;
                if let Some(ch) = children.get(idx) {
                    let cs = measure_node(
                        ch,
                        Constraints::loose(col_w, f32::INFINITY),
                        measurer,
                    );
                    row_h = row_h.max(cs.h + ch.style.margin.v_sum());
                }
            }
        }
        if r > 0 {
            total_h += grid.row_gap;
        }
        total_h += row_h;
    }
    let total_w = col_w * cols as f32 + grid.column_gap * (cols.saturating_sub(1) as f32);
    Size::new(total_w, total_h)
}

fn layout_node(
    node: &LayoutNode,
    rect: Rect,
    measurer: &dyn TextMeasurer,
    tree: &mut LayoutTree,
) {
    tree.rects.insert(node.id, rect);
    let st = &node.style;
    let inner = rect.inset(st.padding.left, st.padding.top, st.padding.right, st.padding.bottom);

    match &st.kind {
        LayoutKind::Leaf | LayoutKind::Text(_) => {}
        LayoutKind::Flex(flex) => {
            layout_flex(&node.children, *flex, inner, measurer, tree);
        }
        LayoutKind::Stack => {
            layout_stack(&node.children, inner, measurer, tree);
        }
        LayoutKind::Grid(grid) => {
            layout_grid(&node.children, *grid, inner, measurer, tree);
        }
        LayoutKind::Scroll(vp) => {
            let mut cursor_y = inner.y - vp.scroll_y;
            let mut max_w = 0.0_f32;
            let mut total_h = 0.0_f32;
            for ch in &node.children {
                let avail_w = if vp.horizontal { f32::INFINITY } else { (inner.w - ch.style.margin.h_sum()).max(0.0) };
                let cs = measure_node(ch, Constraints::loose(avail_w, f32::INFINITY), measurer);
                let cw = ch.style.width.resolve(inner.w).unwrap_or(if vp.horizontal { cs.w } else { avail_w });
                let child_rect = Rect::new(
                    inner.x - vp.scroll_x + ch.style.margin.left,
                    cursor_y + ch.style.margin.top,
                    cw,
                    cs.h,
                );
                layout_node(ch, child_rect, measurer, tree);
                max_w = max_w.max(cw + ch.style.margin.h_sum());
                let step = cs.h + ch.style.margin.v_sum();
                cursor_y += step;
                total_h += step;
            }
            tree.scroll_contents.insert(node.id, Size::new(max_w, total_h));
        }
    }
}

struct FlexItemMeasure {
    idx: usize,
    base_main: f32,
    main_size: f32,
    cross_size: f32,
    grow: f32,
    shrink: f32,
}

fn layout_flex(
    children: &[LayoutNode],
    flex: FlexStyle,
    inner: Rect,
    measurer: &dyn TextMeasurer,
    tree: &mut LayoutTree,
) {
    if children.is_empty() {
        return;
    }
    let is_row = flex.direction.is_row();
    let main_avail = if is_row { inner.w } else { inner.h };
    let cross_avail = if is_row { inner.h } else { inner.w };

    // Partition children into flex lines.
    let mut lines: Vec<Vec<FlexItemMeasure>> = Vec::new();
    let mut cur_line: Vec<FlexItemMeasure> = Vec::new();
    let mut cur_used = 0.0_f32;

    for (idx, ch) in children.iter().enumerate() {
        let cs = measure_node(ch, Constraints::loose(inner.w, inner.h), measurer);
        let m_sum = if is_row {
            ch.style.margin.h_sum()
        } else {
            ch.style.margin.v_sum()
        };
        let c_sum = if is_row {
            ch.style.margin.v_sum()
        } else {
            ch.style.margin.h_sum()
        };
        let base = ch
            .style
            .flex_basis
            .resolve(main_avail)
            .unwrap_or(if is_row { cs.w } else { cs.h });
        let outer_main = base + m_sum;
        let outer_cross = (if is_row { cs.h } else { cs.w }) + c_sum;
        let gap = if cur_line.is_empty() { 0.0 } else { flex.gap };
        if flex.wrap == FlexWrap::Wrap && !cur_line.is_empty() && cur_used + gap + outer_main > main_avail {
            lines.push(cur_line);
            cur_line = Vec::new();
            cur_used = 0.0;
        }
        let g = if cur_line.is_empty() { 0.0 } else { flex.gap };
        cur_used += g + outer_main;
        cur_line.push(FlexItemMeasure {
            idx,
            base_main: base,
            main_size: outer_main,
            cross_size: outer_cross,
            grow: ch.style.flex_grow.max(0.0),
            shrink: ch.style.flex_shrink.max(0.0),
        });
    }
    if !cur_line.is_empty() {
        lines.push(cur_line);
    }

    let multi_line = lines.len() > 1;
    let mut cross_cursor = 0.0_f32;
    for line in &mut lines {
        let gap_total = flex.gap * (line.len().saturating_sub(1) as f32);
        let sum_main: f32 = line.iter().map(|it| it.main_size).sum();
        let remaining = main_avail - sum_main - gap_total;

        // Grow or shrink pass.
        if remaining > 0.0 {
            let total_grow: f32 = line.iter().map(|it| it.grow).sum();
            if total_grow > 0.0 {
                for it in line.iter_mut() {
                    let delta = remaining * (it.grow / total_grow);
                    it.main_size += delta;
                }
            }
        } else if remaining < 0.0 {
            let total_scaled: f32 = line.iter().map(|it| it.shrink * it.base_main.max(1.0)).sum();
            if total_scaled > 0.0 {
                for it in line.iter_mut() {
                    let weight = it.shrink * it.base_main.max(1.0);
                    let delta = remaining * (weight / total_scaled);
                    it.main_size = (it.main_size + delta).max(0.0);
                }
            }
        }

        let used_main: f32 = line.iter().map(|it| it.main_size).sum::<f32>() + gap_total;
        let free = (main_avail - used_main).max(0.0);
        let n = line.len();
        let (mut main_pos, extra_gap) = match flex.justify {
            JustifyContent::Start => (0.0, flex.gap),
            JustifyContent::Center => (free * 0.5, flex.gap),
            JustifyContent::End => (free, flex.gap),
            JustifyContent::SpaceBetween => {
                if n > 1 {
                    (0.0, flex.gap + free / (n - 1) as f32)
                } else {
                    (0.0, flex.gap)
                }
            }
            JustifyContent::SpaceAround => {
                let slice = free / n as f32;
                (slice * 0.5, flex.gap + slice)
            }
            JustifyContent::SpaceEvenly => {
                let slice = free / (n + 1) as f32;
                (slice, flex.gap + slice)
            }
        };

        let line_cross = if multi_line {
            line.iter().map(|it| it.cross_size).fold(0.0_f32, f32::max)
        } else {
            cross_avail
        };

        let iter_order: Vec<usize> = if flex.direction.is_reverse() {
            (0..line.len()).rev().collect()
        } else {
            (0..line.len()).collect()
        };

        for li in iter_order {
            let it = &line[li];
            let ch = &children[it.idx];
            let align = ch.style.align_self.unwrap_or(flex.align);
            let m = ch.style.margin;
            let (m_lead, m_trail, c_lead, c_trail) = if is_row {
                (m.left, m.right, m.top, m.bottom)
            } else {
                (m.top, m.bottom, m.left, m.right)
            };
            let content_main = (it.main_size - m_lead - m_trail).max(0.0);
            let natural_cross = (it.cross_size - c_lead - c_trail).max(0.0);
            let (cross_off, content_cross) = match align {
                AlignItems::Start => (c_lead, natural_cross),
                AlignItems::Center => (
                    (line_cross - it.cross_size) * 0.5 + c_lead,
                    natural_cross,
                ),
                AlignItems::End => (line_cross - it.cross_size + c_lead, natural_cross),
                AlignItems::Stretch => (c_lead, (line_cross - c_lead - c_trail).max(0.0)),
            };
            let child_rect = if is_row {
                Rect::new(
                    inner.x + main_pos + m_lead,
                    inner.y + cross_cursor + cross_off,
                    content_main,
                    content_cross,
                )
            } else {
                Rect::new(
                    inner.x + cross_cursor + cross_off,
                    inner.y + main_pos + m_lead,
                    content_cross,
                    content_main,
                )
            };
            layout_node(ch, child_rect, measurer, tree);
            main_pos += it.main_size + extra_gap;
        }
        cross_cursor += line_cross + flex.row_gap;
    }
}

fn layout_stack(
    children: &[LayoutNode],
    inner: Rect,
    measurer: &dyn TextMeasurer,
    tree: &mut LayoutTree,
) {
    for ch in children {
        let cs = measure_node(ch, Constraints::loose(inner.w, inner.h), measurer);
        let anchor = ch.style.anchor.unwrap_or_default();
        let m = ch.style.margin;

        let (x, w) = match (anchor.left, anchor.right) {
            (Some(l), Some(r)) => (inner.x + l + m.left, (inner.w - l - r - m.h_sum()).max(0.0)),
            (Some(l), None) => (inner.x + l + m.left, cs.w),
            (None, Some(r)) => (inner.right() - r - m.right - cs.w, cs.w),
            (None, None) if anchor.center_x => (inner.x + (inner.w - cs.w) * 0.5, cs.w),
            (None, None) => (inner.x + m.left, cs.w),
        };
        let (y, h) = match (anchor.top, anchor.bottom) {
            (Some(t), Some(b)) => (inner.y + t + m.top, (inner.h - t - b - m.v_sum()).max(0.0)),
            (Some(t), None) => (inner.y + t + m.top, cs.h),
            (None, Some(b)) => (inner.bottom() - b - m.bottom - cs.h, cs.h),
            (None, None) if anchor.center_y => (inner.y + (inner.h - cs.h) * 0.5, cs.h),
            (None, None) => (inner.y + m.top, cs.h),
        };
        layout_node(ch, Rect::new(x, y, w, h), measurer, tree);
    }
}

fn layout_grid(
    children: &[LayoutNode],
    grid: GridStyle,
    inner: Rect,
    measurer: &dyn TextMeasurer,
    tree: &mut LayoutTree,
) {
    if children.is_empty() {
        return;
    }
    let cols = grid.columns.max(1);
    let col_w = ((inner.w - grid.column_gap * (cols.saturating_sub(1) as f32)) / cols as f32).max(0.0);
    let rows = children.len().div_ceil(cols);
    let mut y = inner.y;
    for r in 0..rows {
        let mut row_h = grid.fixed_row_height.unwrap_or(0.0);
        if grid.fixed_row_height.is_none() {
            for c in 0..cols {
                if let Some(ch) = children.get(r * cols + c) {
                    let cs = measure_node(ch, Constraints::loose(col_w, f32::INFINITY), measurer);
                    row_h = row_h.max(cs.h + ch.style.margin.v_sum());
                }
            }
        }
        for c in 0..cols {
            if let Some(ch) = children.get(r * cols + c) {
                let m = ch.style.margin;
                let x = inner.x + c as f32 * (col_w + grid.column_gap) + m.left;
                let rect = Rect::new(
                    x,
                    y + m.top,
                    (col_w - m.h_sum()).max(0.0),
                    (row_h - m.v_sum()).max(0.0),
                );
                layout_node(ch, rect, measurer, tree);
            }
        }
        y += row_h + grid.row_gap;
    }
}
