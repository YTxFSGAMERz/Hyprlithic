//! Retained-mode scene graph, z-order layers, clip stack, transforms, opacity,
//! damage-rect diffing, and `ext-background-effect-v1` glass region collector.

use crate::ffi::{Color, CursorShape, Edge, GlassParams, GlassTier, M3ShapeId, Point, Rect};

/// Stable widget / node identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct NodeId(pub u64);

/// Painter's-algorithm layer buckets drawn back-to-front.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum ZLayer {
    Background = 0,
    Below = 1,
    #[default]
    Content = 2,
    Overlay = 3,
    Popup = 4,
    Tooltip = 5,
    FocusRing = 6,
    Debug = 7,
}

/// Compositing blend mode for scene primitives.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BlendMode {
    #[default]
    Normal = 0,
    Add = 1,
    Multiply = 2,
}

/// Per-corner border radii `[TL, TR, BR, BL]`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CornerRadii {
    pub tl: f32,
    pub tr: f32,
    pub br: f32,
    pub bl: f32,
}

impl CornerRadii {
    pub const ZERO: Self = Self::uniform(0.0);

    #[inline]
    pub const fn new(tl: f32, tr: f32, br: f32, bl: f32) -> Self {
        Self { tl, tr, br, bl }
    }

    #[inline]
    pub const fn uniform(r: f32) -> Self {
        Self::new(r, r, r, r)
    }

    #[inline]
    pub const fn as_array(self) -> [f32; 4] {
        [self.tl, self.tr, self.br, self.bl]
    }

    /// Flatten corners touching `edge` (used by `BarGroup` when morphing into `StyledPopup`).
    pub fn flatten_edge(mut self, edge: Edge, start_flat: bool, end_flat: bool) -> Self {
        match edge {
            Edge::Top => {
                if start_flat {
                    self.tl = 0.0;
                }
                if end_flat {
                    self.tr = 0.0;
                }
            }
            Edge::Bottom => {
                if start_flat {
                    self.bl = 0.0;
                }
                if end_flat {
                    self.br = 0.0;
                }
            }
            Edge::Left => {
                if start_flat {
                    self.tl = 0.0;
                }
                if end_flat {
                    self.bl = 0.0;
                }
            }
            Edge::Right => {
                if start_flat {
                    self.tr = 0.0;
                }
                if end_flat {
                    self.br = 0.0;
                }
            }
        }
        self
    }

    /// Clamp each radius cleanly to `min(w, h) / 2`.
    pub fn clamp_to_box(self, w: f32, h: f32) -> Self {
        let cap = (w.min(h) * 0.5).max(0.0);
        Self {
            tl: self.tl.clamp(0.0, cap),
            tr: self.tr.clamp(0.0, cap),
            br: self.br.clamp(0.0, cap),
            bl: self.bl.clamp(0.0, cap),
        }
    }
}

/// Concave fillet parameters passed directly to `liquidLens.frag` (e.g. `cornerStyle: 6`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ConcaveFillets {
    pub flares: [f32; 2],
    pub hangs: [f32; 2],
    pub edge: Edge,
}

/// 2D affine transform `[a, b, c, d, tx, ty]`:
/// `x' = a*x + c*y + tx`, `y' = b*x + d*y + ty`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform2D {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Default for Transform2D {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Transform2D {
    pub const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: 0.0,
        ty: 0.0,
    };

    #[inline]
    pub const fn translate(tx: f32, ty: f32) -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            tx,
            ty,
        }
    }

    #[inline]
    pub const fn scale(sx: f32, sy: f32) -> Self {
        Self {
            a: sx,
            b: 0.0,
            c: 0.0,
            d: sy,
            tx: 0.0,
            ty: 0.0,
        }
    }

    /// Scale around a local pivot point `(px, py)` (used by bouncy popup open/close).
    pub fn scale_about(sx: f32, sy: f32, px: f32, py: f32) -> Self {
        Self::translate(px, py)
            .then(Self::scale(sx, sy))
            .then(Self::translate(-px, -py))
    }

    pub fn rotate_rad(angle: f32) -> Self {
        let (s, c) = angle.sin_cos();
        Self {
            a: c,
            b: s,
            c: -s,
            d: c,
            tx: 0.0,
            ty: 0.0,
        }
    }

    /// Compose `self` followed by `other` (`self * other`).
    pub const fn then(self, other: Self) -> Self {
        Self {
            a: self.a * other.a + self.c * other.b,
            b: self.b * other.a + self.d * other.b,
            c: self.a * other.c + self.c * other.d,
            d: self.b * other.c + self.d * other.d,
            tx: self.a * other.tx + self.c * other.ty + self.tx,
            ty: self.b * other.tx + self.d * other.ty + self.ty,
        }
    }

    #[inline]
    pub fn apply_point(self, p: Point) -> Point {
        Point::new(
            self.a * p.x + self.c * p.y + self.tx,
            self.b * p.x + self.d * p.y + self.ty,
        )
    }

    pub fn invert(self) -> Option<Self> {
        let det = self.a * self.d - self.b * self.c;
        if det.abs() < 1e-6 {
            return None;
        }
        let inv = 1.0 / det;
        Some(Self {
            a: self.d * inv,
            b: -self.b * inv,
            c: -self.c * inv,
            d: self.a * inv,
            tx: (self.c * self.ty - self.d * self.tx) * inv,
            ty: (self.b * self.tx - self.a * self.ty) * inv,
        })
    }

    /// Axis-aligned bounding box of a transformed rectangle.
    pub fn transform_rect_aabb(self, r: Rect) -> Rect {
        let corners = [
            self.apply_point(Point::new(r.x, r.y)),
            self.apply_point(Point::new(r.right(), r.y)),
            self.apply_point(Point::new(r.right(), r.bottom())),
            self.apply_point(Point::new(r.x, r.bottom())),
        ];
        let mut min_x = corners[0].x;
        let mut max_x = corners[0].x;
        let mut min_y = corners[0].y;
        let mut max_y = corners[0].y;
        for p in &corners[1..] {
            min_x = min_x.min(p.x);
            max_x = max_x.max(p.x);
            min_y = min_y.min(p.y);
            max_y = max_y.max(p.y);
        }
        Rect::new(min_x, min_y, max_x - min_x, max_y - min_y)
    }
}

/// Gradient stop in `[0.0, 1.0]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GradientStop {
    pub offset: f32,
    pub color: Color,
}

/// Linear or radial gradient fill.
#[derive(Debug, Clone, PartialEq)]
pub enum Gradient {
    Linear {
        start: Point,
        end: Point,
        stops: Vec<GradientStop>,
    },
    Radial {
        center: Point,
        radius: f32,
        stops: Vec<GradientStop>,
    },
}

/// Horizontal text alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TextAlign {
    #[default]
    Start,
    Center,
    End,
}

/// Vertical text alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum VerticalAlign {
    Top,
    #[default]
    Center,
    Bottom,
}

/// Image aspect fit mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ImageFit {
    Stretch = 0,
    Contain = 1,
    #[default]
    Cover = 2,
}

/// Optional clip rect with rounded mask support.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipRect {
    pub rect: Rect,
    pub radii: CornerRadii,
}

/// Hit-testing metadata attached to interactive scene nodes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitMeta {
    pub id: NodeId,
    pub radii: CornerRadii,
    pub cursor: CursorShape,
    pub focusable: bool,
    pub consumes_pointer: bool,
    pub accepts_wheel: bool,
}

/// Backdrop glass region exported to compositor `ext-background-effect-v1` masks.
#[derive(Debug, Clone, PartialEq)]
pub struct GlassRegion {
    pub node_id: NodeId,
    pub namespace: String,
    pub rect: Rect,
    pub radii: CornerRadii,
    pub fillets: ConcaveFillets,
    pub tier: GlassTier,
    pub is_persistent: bool,
}

/// Headless retained-mode draw primitives mapped onto `render-core`'s hybrid engine.
#[derive(Debug, Clone, PartialEq)]
pub enum Primitive {
    SolidRect {
        radii: CornerRadii,
        color: Color,
        border_width: f32,
        border_color: Color,
        fillets: ConcaveFillets,
    },
    GradientRect {
        radii: CornerRadii,
        gradient: Gradient,
        border_width: f32,
        border_color: Color,
    },
    M3Shape {
        shape: M3ShapeId,
        prev_shape: Option<M3ShapeId>,
        morph_progress: f32,
        fill: Color,
        border_width: f32,
        border_color: Color,
    },
    Text {
        text: String,
        font_family: String,
        font_size: f32,
        weight: u16,
        width_axis: f32,
        fill_axis: Option<f32>,
        opsz_axis: Option<f32>,
        color: Color,
        align: TextAlign,
        valign: VerticalAlign,
        max_lines: u32,
        ellipsis: bool,
        tabular_nums: bool,
    },
    Image {
        texture_id: u64,
        tint: Option<Color>,
        radii: CornerRadii,
        fit: ImageFit,
    },
    Shadow {
        radii: CornerRadii,
        blur: f32,
        spread: f32,
        offset: Point,
        color: Color,
    },
    GlassSurface {
        params: GlassParams,
        tier: GlassTier,
        capture_windows: bool,
        is_persistent: bool,
        namespace: String,
    },
    ShaderQuad {
        shader_name: String,
        uniforms: Vec<f32>,
        texture_ids: Vec<u64>,
        radii: CornerRadii,
    },
    /// Concave quarter-circle fillet used by `tooltips.style: "morph"` (10 px) and tabs.
    PathFillet {
        radius: f32,
        flip_h: bool,
        flip_v: bool,
        color: Color,
    },
    ProgressRing {
        progress: f32,
        track_width: f32,
        track_color: Color,
        fill_color: Color,
        start_angle_rad: f32,
        rounded_caps: bool,
        /// `true` draws pie-wedge filled circle (`ClippedFilledCircularProgress`).
        filled_mode: bool,
    },
    Ripple {
        origin: Point,
        radius: f32,
        color: Color,
        alpha: f32,
        clip_radii: CornerRadii,
    },
}

/// Single node in the flattened retained-mode `Scene`.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneNode {
    pub id: NodeId,
    pub z_layer: ZLayer,
    pub order: u32,
    pub bounds: Rect,
    pub transform: Transform2D,
    pub opacity: f32,
    pub blend_mode: BlendMode,
    pub clip: Option<ClipRect>,
    pub primitive: Primitive,
    pub hit: Option<HitMeta>,
    pub visible: bool,
}

impl SceneNode {
    /// World-space AABB after applying `transform`.
    #[inline]
    pub fn world_bounds(&self) -> Rect {
        self.transform.transform_rect_aabb(self.bounds)
    }

    /// World-space bounds intersected with any active clip rect.
    pub fn visible_bounds(&self) -> Option<Rect> {
        if !self.visible || self.opacity <= 0.0005 {
            return None;
        }
        let wb = self.world_bounds();
        if wb.is_empty() {
            return None;
        }
        match self.clip {
            Some(c) => wb.intersect(c.rect),
            None => Some(wb),
        }
    }
}

/// Final immutable z-ordered scene ready for hit-testing, glass masking, and rendering.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
    pub nodes: Vec<SceneNode>,
    pub glass_regions: Vec<GlassRegion>,
    pub viewport: Rect,
}

impl Scene {
    /// Nodes ordered back-to-front (already sorted during `SceneBuilder::build`).
    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = &SceneNode> {
        self.nodes.iter()
    }

    /// Nodes ordered front-to-back for hit-testing.
    #[inline]
    pub fn iter_hit_order(&self) -> impl Iterator<Item = &SceneNode> {
        self.nodes.iter().rev()
    }

    /// Find the first node matching `id`.
    pub fn find(&self, id: NodeId) -> Option<&SceneNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// Export glass region rects rounded outward for compositor `wl_surface.blurRegion`.
    pub fn blur_region_rects(&self) -> Vec<crate::ffi::IntRect> {
        self.glass_regions
            .iter()
            .filter(|r| !r.rect.is_empty())
            .map(|r| r.rect.to_int_rect_outward())
            .collect()
    }

    /// Diff two scenes by `NodeId` and content equality, returning minimal damage rects.
    /// Returns an empty `Vec` when scenes are identical (0 damage -> 0 GPU redraws!).
    pub fn diff_damage(&self, prev: &Self) -> Vec<Rect> {
        if self.nodes == prev.nodes && self.glass_regions == prev.glass_regions {
            return Vec::new();
        }
        let mut damage = Vec::new();
        for node in &self.nodes {
            match prev.nodes.iter().find(|p| p.id == node.id) {
                None => {
                    if let Some(vb) = node.visible_bounds() {
                        damage.push(vb);
                    }
                }
                Some(old) if old != node => {
                    if let Some(vb) = old.visible_bounds() {
                        damage.push(vb);
                    }
                    if let Some(vb) = node.visible_bounds() {
                        damage.push(vb);
                    }
                }
                Some(_) => {}
            }
        }
        for old in &prev.nodes {
            if !self.nodes.iter().any(|n| n.id == old.id)
                && let Some(vb) = old.visible_bounds()
            {
                damage.push(vb);
            }
        }
        damage
    }
}

/// Stateful retained-mode scene builder managing z-layers, clip/transform/opacity stacks,
/// and `ext-background-effect-v1` glass region collection.
#[derive(Debug)]
pub struct SceneBuilder {
    viewport: Rect,
    next_id: u64,
    next_order: u32,
    current_layer: ZLayer,
    clip_stack: Vec<ClipRect>,
    transform_stack: Vec<Transform2D>,
    opacity_stack: Vec<f32>,
    nodes: Vec<SceneNode>,
    glass_regions: Vec<GlassRegion>,
}

impl SceneBuilder {
    pub fn new(viewport: Rect) -> Self {
        Self {
            viewport,
            next_id: 1,
            next_order: 0,
            current_layer: ZLayer::Content,
            clip_stack: Vec::new(),
            transform_stack: Vec::new(),
            opacity_stack: Vec::new(),
            nodes: Vec::new(),
            glass_regions: Vec::new(),
        }
    }

    #[inline]
    pub const fn viewport(&self) -> Rect {
        self.viewport
    }

    pub fn alloc_id(&mut self) -> NodeId {
        let id = NodeId(self.next_id);
        self.next_id += 1;
        id
    }

    #[inline]
    pub fn set_layer(&mut self, layer: ZLayer) {
        self.current_layer = layer;
    }

    #[inline]
    pub fn current_layer(&self) -> ZLayer {
        self.current_layer
    }

    pub fn push_clip(&mut self, rect: Rect, radii: CornerRadii) {
        let world_rect = self.current_transform().transform_rect_aabb(rect);
        let clipped = match self.clip_stack.last() {
            Some(parent) => parent.rect.intersect(world_rect).unwrap_or(Rect::ZERO),
            None => world_rect,
        };
        self.clip_stack.push(ClipRect {
            rect: clipped,
            radii,
        });
    }

    pub fn pop_clip(&mut self) {
        self.clip_stack.pop();
    }

    pub fn push_transform(&mut self, local: Transform2D) {
        let composed = self.current_transform().then(local);
        self.transform_stack.push(composed);
    }

    pub fn pop_transform(&mut self) {
        self.transform_stack.pop();
    }

    pub fn push_opacity(&mut self, factor: f32) {
        let combined = self.current_opacity() * factor.clamp(0.0, 1.0);
        self.opacity_stack.push(combined);
    }

    pub fn pop_opacity(&mut self) {
        self.opacity_stack.pop();
    }

    #[inline]
    pub fn current_transform(&self) -> Transform2D {
        self.transform_stack.last().copied().unwrap_or(Transform2D::IDENTITY)
    }

    #[inline]
    pub fn current_opacity(&self) -> f32 {
        self.opacity_stack.last().copied().unwrap_or(1.0)
    }

    #[inline]
    pub fn current_clip(&self) -> Option<ClipRect> {
        self.clip_stack.last().copied()
    }

    /// Add a draw primitive in the active layer/transform/clip/opacity scope.
    pub fn push_node(
        &mut self,
        id: Option<NodeId>,
        bounds: Rect,
        primitive: Primitive,
        hit: Option<HitMeta>,
    ) -> NodeId {
        let node_id = id.unwrap_or_else(|| self.alloc_id());
        let order = self.next_order;
        self.next_order += 1;
        let transform = self.current_transform();
        let opacity = self.current_opacity();
        let clip = self.current_clip();
        self.nodes.push(SceneNode {
            id: node_id,
            z_layer: self.current_layer,
            order,
            bounds,
            transform,
            opacity,
            blend_mode: BlendMode::Normal,
            clip,
            primitive,
            hit,
            visible: true,
        });
        node_id
    }

    /// Push a glass backdrop surface and automatically register its world-space
    /// `GlassRegion` (clamped by the active clip) for `ext-background-effect-v1`.
    pub fn push_glass(
        &mut self,
        id: Option<NodeId>,
        bounds: Rect,
        params: GlassParams,
        tier: GlassTier,
        capture_windows: bool,
        is_persistent: bool,
        namespace: impl Into<String>,
    ) -> NodeId {
        let ns = namespace.into();
        let fillets = ConcaveFillets {
            flares: params.flares,
            hangs: params.hangs,
            edge: match params.edge.round() as i32 {
                1 => Edge::Bottom,
                2 => Edge::Left,
                3 => Edge::Right,
                _ => Edge::Top,
            },
        };
        let radii = CornerRadii::new(
            params.radii[0],
            params.radii[1],
            params.radii[2],
            params.radii[3],
        );
        let node_id = self.push_node(
            id,
            bounds,
            Primitive::GlassSurface {
                params,
                tier,
                capture_windows,
                is_persistent,
                namespace: ns.clone(),
            },
            None,
        );
        let world = self.current_transform().transform_rect_aabb(bounds);
        let region_rect = match self.current_clip() {
            Some(c) => world.intersect(c.rect).unwrap_or(Rect::ZERO),
            None => world,
        };
        if !region_rect.is_empty() && self.current_opacity() > 0.001 {
            self.glass_regions.push(GlassRegion {
                node_id,
                namespace: ns,
                rect: region_rect,
                radii,
                fillets,
                tier,
                is_persistent,
            });
        }
        node_id
    }

    /// Finalize into a back-to-front sorted `Scene`.
    pub fn build(mut self) -> Scene {
        self.nodes
            .sort_by_key(|n| (n.z_layer, n.order));
        Scene {
            nodes: self.nodes,
            glass_regions: self.glass_regions,
            viewport: self.viewport,
        }
    }
}
