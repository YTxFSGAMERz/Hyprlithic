//! Input routing, hit-testing, hover/press/ripple states, keyboard focus ring,
//! UTF-8 text input editing (with password masking + zeroize), scroll inertia,
//! and `StyledToolTip` morph state machine (fixing the `extraVisibleCondition` trap!).

use crate::ffi::{CursorShape, Edge, Point, RawInputEvent, Rect};
use crate::motion::{MotionPreset, ScalarTween};
use crate::scene::{NodeId, Scene};
use crate::theme::TooltipStyle;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointerButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
    Other(u32),
}

impl PointerButton {
    /// Linux input-event-codes (`BTN_LEFT = 272`, `BTN_RIGHT = 273`, `BTN_MIDDLE = 274`).
    pub const fn from_linux_code(code: u32) -> Self {
        match code {
            272 => Self::Left,
            273 => Self::Right,
            274 => Self::Middle,
            275 => Self::Back,
            276 => Self::Forward,
            other => Self::Other(other),
        }
    }
}

/// High-level input event processed by `hyprlithic-ui`.
#[derive(Debug, Clone, PartialEq)]
pub enum InputEvent {
    PointerEnter { pos: Point },
    PointerLeave,
    PointerMotion { pos: Point },
    PointerButton { pos: Point, button: PointerButton, pressed: bool },
    PointerAxis { pos: Point, dx: f32, dy: f32 },
    TouchDown { id: i32, pos: Point },
    TouchMotion { id: i32, pos: Point },
    TouchUp { id: i32, pos: Point },
    KeyPress { keysym: u32, text: String, mods: Modifiers },
    KeyRelease { keysym: u32, mods: Modifiers },
    Close,
}

impl InputEvent {
    /// Convert a raw `HyprlithicInputEvent` from `hyprlithic_render.h`.
    pub fn from_raw(raw: RawInputEvent) -> Option<Self> {
        let pos = Point::new(raw.x as f32, raw.y as f32);
        match raw.event_type {
            1 => Some(Self::PointerEnter { pos }),
            2 => Some(Self::PointerLeave),
            3 => Some(Self::PointerMotion { pos }),
            4 => Some(Self::PointerButton {
                pos,
                button: PointerButton::from_linux_code(raw.button),
                pressed: raw.pressed != 0,
            }),
            5 => Some(Self::Close),
            _ => None,
        }
    }

    /// Convert an ABI v1 `HyprlithicEvent` (`CEvent`) from `hyprlithic_render.h`.
    pub fn from_cevent(ev: &crate::ffi::CEvent) -> Option<Self> {
        let pos = Point::new(ev.x as f32, ev.y as f32);
        let mods = Modifiers {
            shift: (ev.modifiers & 1) != 0,
            ctrl: (ev.modifiers & 4) != 0,
            alt: (ev.modifiers & 8) != 0,
            super_key: (ev.modifiers & 32) != 0,
        };
        match ev.event_type {
            1 => Some(Self::PointerEnter { pos }),
            2 => Some(Self::PointerLeave),
            3 => Some(Self::PointerMotion { pos }),
            4 => Some(Self::PointerButton {
                pos,
                button: PointerButton::from_linux_code(ev.button),
                pressed: ev.pressed != 0,
            }),
            5 => Some(Self::PointerAxis {
                pos,
                dx: ev.axis_dx as f32,
                dy: ev.axis_dy as f32,
            }),
            6 => Some(Self::TouchDown { id: ev.touch_id, pos }),
            7 => Some(Self::TouchUp { id: ev.touch_id, pos }),
            8 => Some(Self::TouchMotion { id: ev.touch_id, pos }),
            11 => {
                let end = ev.utf8.iter().position(|&b| b == 0).unwrap_or(ev.utf8.len());
                let text = std::str::from_utf8(&ev.utf8[..end]).unwrap_or("").to_string();
                if ev.pressed != 0 {
                    Some(Self::KeyPress { keysym: ev.keysym, text, mods })
                } else {
                    Some(Self::KeyRelease { keysym: ev.keysym, mods })
                }
            }
            14 | 15 => Some(Self::Close),
            _ => None,
        }
    }
}

/// Common XKB keysyms used by focus navigation and `TextInputState`.
pub mod keysym {
    pub const BACKSPACE: u32 = 0xff08;
    pub const TAB: u32 = 0xff09;
    pub const RETURN: u32 = 0xff0d;
    pub const ESCAPE: u32 = 0xff1b;
    pub const DELETE: u32 = 0xffff;
    pub const HOME: u32 = 0xff50;
    pub const LEFT: u32 = 0xff51;
    pub const UP: u32 = 0xff52;
    pub const RIGHT: u32 = 0xff53;
    pub const DOWN: u32 = 0xff54;
    pub const END: u32 = 0xff57;
    pub const ISO_LEFT_TAB: u32 = 0xfe20;
    pub const LOWER_A: u32 = 0x0061;
    pub const LOWER_C: u32 = 0x0063;
    pub const LOWER_X: u32 = 0x0078;
}

/// Hit-test result from front-to-back traversal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitResult {
    pub node_id: NodeId,
    pub local_pos: Point,
    pub cursor: CursorShape,
    pub focusable: bool,
    pub accepts_wheel: bool,
}

/// Front-to-back hit-testing honoring transforms, clip rects, and rounded corners.
pub fn hit_test(scene: &Scene, pos: Point) -> Option<HitResult> {
    for node in scene.iter_hit_order() {
        if !node.visible || node.opacity <= 0.001 {
            continue;
        }
        let Some(hit) = node.hit else { continue };
        if !hit.consumes_pointer {
            continue;
        }
        if let Some(clip) = node.clip
            && !clip.rect.contains_point_rounded(pos.x, pos.y, clip.radii.as_array())
        {
            continue;
        }
        let local = match node.transform.invert() {
            Some(inv) => inv.apply_point(pos),
            None => continue,
        };
        if node.bounds.contains_point_rounded(local.x, local.y, hit.radii.as_array()) {
            return Some(HitResult {
                node_id: hit.id,
                local_pos: Point::new(local.x - node.bounds.x, local.y - node.bounds.y),
                cursor: hit.cursor,
                focusable: hit.focusable,
                accepts_wheel: hit.accepts_wheel,
            });
        }
    }
    None
}

/// Active ripple expansion matching `RippleButton.qml` (1200 ms expand, 2400 ms fade).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RippleState {
    pub origin: Point,
    pub max_radius: f32,
    pub radius: f32,
    pub alpha: f32,
    pub holding: bool,
    expand_elapsed_s: f32,
    fade_elapsed_s: f32,
    pub expand_duration_s: f32,
}

impl RippleState {
    pub fn trigger(origin: Point, bounds: Rect, ripple_duration_ms: u32) -> Self {
        let corners = [
            Point::new(0.0, 0.0),
            Point::new(bounds.w, 0.0),
            Point::new(bounds.w, bounds.h),
            Point::new(0.0, bounds.h),
        ];
        let max_corner = corners
            .iter()
            .map(|c| origin.distance(*c))
            .fold(0.0_f32, f32::max);
        Self {
            origin,
            max_radius: (max_corner * 2.0).max(1.0),
            radius: 0.0,
            alpha: 1.0,
            holding: true,
            expand_elapsed_s: 0.0,
            fade_elapsed_s: 0.0,
            expand_duration_s: (ripple_duration_ms.max(1) as f32) / 1000.0,
        }
    }

    pub fn release(&mut self) {
        self.holding = false;
    }

    /// Returns `true` iff ripple is still visible and animating.
    pub fn advance(&mut self, dt_s: f32, reduce_motion: bool) -> bool {
        if reduce_motion {
            self.alpha = 0.0;
            return false;
        }
        let dt = dt_s.max(0.0);
        self.expand_elapsed_s += dt;
        let t = (self.expand_elapsed_s / self.expand_duration_s).clamp(0.0, 1.0);
        let eased = crate::motion::EasingCurve::STANDARD_DECEL.eval(t);
        self.radius = self.max_radius * eased;

        if !self.holding {
            self.fade_elapsed_s += dt;
            let fade_dur = self.expand_duration_s * 2.0;
            self.alpha = (1.0 - self.fade_elapsed_s / fade_dur).clamp(0.0, 1.0);
        }
        self.alpha > 0.001
    }

    #[inline]
    pub const fn is_active(&self) -> bool {
        self.alpha > 0.001
    }
}

/// Hover, press, ripple, and click dispatcher across a `Scene`.
#[derive(Debug, Default)]
pub struct InteractionTracker {
    pub hovered: Option<NodeId>,
    pub pressed: Option<NodeId>,
    pub pressed_button: Option<PointerButton>,
    pub cursor: CursorShape,
    pub pointer_pos: Point,
    pub ripple: Option<(NodeId, RippleState)>,
    pub focus: FocusManager,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UiAction {
    HoverChanged { from: Option<NodeId>, to: Option<NodeId> },
    Pressed { id: NodeId, button: PointerButton, local_pos: Point },
    Clicked { id: NodeId, button: PointerButton, local_pos: Point },
    Scroll { id: NodeId, dx: f32, dy: f32 },
    FocusChanged(Option<NodeId>),
    CloseRequested,
}

impl InteractionTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn handle_event(&mut self, scene: &Scene, event: &InputEvent) -> Vec<UiAction> {
        let mut actions = Vec::new();
        match event {
            InputEvent::PointerEnter { pos } | InputEvent::PointerMotion { pos } => {
                self.pointer_pos = *pos;
                let hit = hit_test(scene, *pos);
                let next_hover = hit.map(|h| h.node_id);
                self.cursor = hit.map(|h| h.cursor).unwrap_or(CursorShape::Default);
                if next_hover != self.hovered {
                    actions.push(UiAction::HoverChanged {
                        from: self.hovered,
                        to: next_hover,
                    });
                    self.hovered = next_hover;
                }
            }
            InputEvent::PointerLeave => {
                if self.hovered.is_some() {
                    actions.push(UiAction::HoverChanged {
                        from: self.hovered,
                        to: None,
                    });
                    self.hovered = None;
                }
                self.cursor = CursorShape::Default;
            }
            InputEvent::PointerButton {
                pos,
                button,
                pressed,
            } => {
                self.pointer_pos = *pos;
                let hit = hit_test(scene, *pos);
                if *pressed {
                    if let Some(h) = hit {
                        self.pressed = Some(h.node_id);
                        self.pressed_button = Some(*button);
                        if let Some(node) = scene.find(h.node_id) {
                            self.ripple = Some((
                                h.node_id,
                                RippleState::trigger(h.local_pos, node.bounds, 1200),
                            ));
                        }
                        if h.focusable {
                            let prev = self.focus.focused;
                            self.focus.focus_pointer(h.node_id);
                            if prev != self.focus.focused {
                                actions.push(UiAction::FocusChanged(self.focus.focused));
                            }
                        }
                        actions.push(UiAction::Pressed {
                            id: h.node_id,
                            button: *button,
                            local_pos: h.local_pos,
                        });
                    } else if self.focus.focused.is_some() {
                        self.focus.clear();
                        actions.push(UiAction::FocusChanged(None));
                    }
                } else {
                    if let Some((_, ref mut rip)) = self.ripple {
                        rip.release();
                    }
                    if let (Some(pid), Some(pbtn)) = (self.pressed.take(), self.pressed_button.take())
                        && let Some(h) = hit
                        && h.node_id == pid
                        && pbtn == *button
                    {
                        actions.push(UiAction::Clicked {
                            id: pid,
                            button: *button,
                            local_pos: h.local_pos,
                        });
                    }
                }
            }
            InputEvent::PointerAxis { pos, dx, dy } => {
                if let Some(h) = hit_test(scene, *pos)
                    && h.accepts_wheel
                {
                    actions.push(UiAction::Scroll {
                        id: h.node_id,
                        dx: *dx,
                        dy: *dy,
                    });
                }
            }
            InputEvent::KeyPress { keysym: ks, mods, .. } => {
                if *ks == keysym::TAB || *ks == keysym::ISO_LEFT_TAB {
                    let reverse = mods.shift || *ks == keysym::ISO_LEFT_TAB;
                    let prev = self.focus.focused;
                    self.focus.cycle(scene, reverse);
                    if prev != self.focus.focused {
                        actions.push(UiAction::FocusChanged(self.focus.focused));
                    }
                }
            }
            InputEvent::Close => actions.push(UiAction::CloseRequested),
            _ => {}
        }
        actions
    }

    /// Advance active ripple state; returns `true` iff frame callback is still needed.
    pub fn advance(&mut self, dt_s: f32, reduce_motion: bool) -> bool {
        if let Some((_, ref mut rip)) = self.ripple {
            if rip.advance(dt_s, reduce_motion) {
                return true;
            }
            self.ripple = None;
        }
        false
    }
}

/// Keyboard focus ring manager (shows ring only on keyboard navigation, not mouse clicks).
#[derive(Debug, Default)]
pub struct FocusManager {
    pub focused: Option<NodeId>,
    pub ring_visible: bool,
}

impl FocusManager {
    pub fn focus_pointer(&mut self, id: NodeId) {
        self.focused = Some(id);
        self.ring_visible = false;
    }

    pub fn focus_keyboard(&mut self, id: NodeId) {
        self.focused = Some(id);
        self.ring_visible = true;
    }

    pub fn clear(&mut self) {
        self.focused = None;
        self.ring_visible = false;
    }

    pub fn cycle(&mut self, scene: &Scene, reverse: bool) {
        let mut order: Vec<NodeId> = scene
            .iter()
            .filter_map(|n| n.hit.filter(|h| h.focusable).map(|h| h.id))
            .collect();
        if order.is_empty() {
            self.clear();
            return;
        }
        order.dedup();
        let next = match self.focused.and_then(|cur| order.iter().position(|&id| id == cur)) {
            None => {
                if reverse {
                    order[order.len() - 1]
                } else {
                    order[0]
                }
            }
            Some(i) => {
                if reverse {
                    order[(i + order.len() - 1) % order.len()]
                } else {
                    order[(i + 1) % order.len()]
                }
            }
        };
        self.focus_keyboard(next);
    }
}

/// Exponential-decay scroll inertia settling cleanly to 0 velocity (0 idle ticks at rest).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollInertia {
    pub offset: f32,
    pub max_offset: f32,
    pub velocity: f32,
    pub friction: f32,
}

impl Default for ScrollInertia {
    fn default() -> Self {
        Self {
            offset: 0.0,
            max_offset: 0.0,
            velocity: 0.0,
            friction: 8.5,
        }
    }
}

impl ScrollInertia {
    pub fn new(max_offset: f32) -> Self {
        Self {
            max_offset: max_offset.max(0.0),
            ..Self::default()
        }
    }

    pub fn impulse(&mut self, delta_px_per_sec: f32) {
        self.velocity += delta_px_per_sec;
    }

    pub fn scroll_by(&mut self, delta: f32) {
        self.offset = (self.offset + delta).clamp(0.0, self.max_offset);
    }

    /// Returns `true` iff still coasting.
    pub fn advance(&mut self, dt_s: f32) -> bool {
        if self.velocity.abs() < 0.5 {
            self.velocity = 0.0;
            self.offset = self.offset.clamp(0.0, self.max_offset);
            return false;
        }
        let dt = dt_s.clamp(0.0, 0.1);
        self.offset += self.velocity * dt;
        if self.offset < 0.0 {
            self.offset = 0.0;
            self.velocity = 0.0;
            return false;
        }
        if self.offset > self.max_offset {
            self.offset = self.max_offset;
            self.velocity = 0.0;
            return false;
        }
        self.velocity *= (-self.friction * dt).exp();
        if self.velocity.abs() < 0.5 {
            self.velocity = 0.0;
            return false;
        }
        true
    }
}

/// UTF-8 safe single-line text input model with selection, word jumps, password masking,
/// and explicit memory zeroization for lock-screen / Polkit secrets.
#[derive(Debug, Clone)]
pub struct TextInputState {
    buffer: String,
    pub cursor: usize,
    pub anchor: usize,
    pub masked: bool,
    pub focused: bool,
    pub caret_visible: bool,
    blink_elapsed_s: f32,
}

impl Default for TextInputState {
    fn default() -> Self {
        Self::new(false)
    }
}

impl TextInputState {
    pub fn new(masked: bool) -> Self {
        Self {
            buffer: String::new(),
            cursor: 0,
            anchor: 0,
            masked,
            focused: false,
            caret_visible: true,
            blink_elapsed_s: 0.0,
        }
    }

    #[inline]
    pub fn text(&self) -> &str {
        &self.buffer
    }

    /// Display string (replaces every Unicode scalar with `•` when `masked` is true).
    pub fn display_text(&self) -> String {
        if self.masked {
            "•".repeat(self.buffer.chars().count())
        } else {
            self.buffer.clone()
        }
    }

    #[inline]
    pub fn selection_range(&self) -> Option<(usize, usize)> {
        if self.cursor == self.anchor {
            None
        } else {
            Some((self.cursor.min(self.anchor), self.cursor.max(self.anchor)))
        }
    }

    pub fn selected_text(&self) -> &str {
        match self.selection_range() {
            Some((a, b)) => &self.buffer[a..b],
            None => "",
        }
    }

    fn reset_blink(&mut self) {
        self.caret_visible = true;
        self.blink_elapsed_s = 0.0;
    }

    pub fn insert_text(&mut self, s: &str) {
        let filtered: String = s.chars().filter(|c| !c.is_control()).collect();
        if filtered.is_empty() {
            return;
        }
        self.delete_selection();
        self.buffer.insert_str(self.cursor, &filtered);
        self.cursor += filtered.len();
        self.anchor = self.cursor;
        self.reset_blink();
    }

    pub fn delete_selection(&mut self) -> bool {
        if let Some((a, b)) = self.selection_range() {
            self.buffer.drain(a..b);
            self.cursor = a;
            self.anchor = a;
            self.reset_blink();
            true
        } else {
            false
        }
    }

    fn prev_char_boundary(&self, pos: usize) -> usize {
        if pos == 0 {
            return 0;
        }
        self.buffer[..pos]
            .char_indices()
            .next_back()
            .map(|(i, _)| i)
            .unwrap_or(0)
    }

    fn next_char_boundary(&self, pos: usize) -> usize {
        if pos >= self.buffer.len() {
            return self.buffer.len();
        }
        self.buffer[pos..]
            .chars()
            .next()
            .map(|c| pos + c.len_utf8())
            .unwrap_or(self.buffer.len())
    }

    fn prev_word_boundary(&self, pos: usize) -> usize {
        let bytes = &self.buffer[..pos];
        let mut idx = pos;
        let mut seen_non_space = false;
        for (i, ch) in bytes.char_indices().rev() {
            if ch.is_whitespace() {
                if seen_non_space {
                    return idx;
                }
            } else {
                seen_non_space = true;
            }
            idx = i;
        }
        0
    }

    fn next_word_boundary(&self, pos: usize) -> usize {
        let tail = &self.buffer[pos..];
        let mut seen_space = false;
        for (rel, ch) in tail.char_indices() {
            if ch.is_whitespace() {
                seen_space = true;
            } else if seen_space {
                return pos + rel;
            }
        }
        self.buffer.len()
    }

    pub fn backspace(&mut self, by_word: bool) {
        if self.delete_selection() {
            return;
        }
        let target = if by_word {
            self.prev_word_boundary(self.cursor)
        } else {
            self.prev_char_boundary(self.cursor)
        };
        if target < self.cursor {
            self.buffer.drain(target..self.cursor);
            self.cursor = target;
            self.anchor = target;
            self.reset_blink();
        }
    }

    pub fn delete_forward(&mut self, by_word: bool) {
        if self.delete_selection() {
            return;
        }
        let target = if by_word {
            self.next_word_boundary(self.cursor)
        } else {
            self.next_char_boundary(self.cursor)
        };
        if target > self.cursor {
            self.buffer.drain(self.cursor..target);
            self.anchor = self.cursor;
            self.reset_blink();
        }
    }

    pub fn move_left(&mut self, extend: bool, by_word: bool) {
        let next = if by_word {
            self.prev_word_boundary(self.cursor)
        } else {
            self.prev_char_boundary(self.cursor)
        };
        self.cursor = next;
        if !extend {
            self.anchor = self.cursor;
        }
        self.reset_blink();
    }

    pub fn move_right(&mut self, extend: bool, by_word: bool) {
        let next = if by_word {
            self.next_word_boundary(self.cursor)
        } else {
            self.next_char_boundary(self.cursor)
        };
        self.cursor = next;
        if !extend {
            self.anchor = self.cursor;
        }
        self.reset_blink();
    }

    pub fn move_home(&mut self, extend: bool) {
        self.cursor = 0;
        if !extend {
            self.anchor = 0;
        }
        self.reset_blink();
    }

    pub fn move_end(&mut self, extend: bool) {
        self.cursor = self.buffer.len();
        if !extend {
            self.anchor = self.cursor;
        }
        self.reset_blink();
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.cursor = self.buffer.len();
        self.reset_blink();
    }

    /// Handle a key event; returns `true` if Return/Enter submitted the field.
    pub fn handle_key(&mut self, ks: u32, text: &str, mods: Modifiers) -> bool {
        match ks {
            keysym::RETURN => return true,
            keysym::BACKSPACE => self.backspace(mods.ctrl),
            keysym::DELETE => self.delete_forward(mods.ctrl),
            keysym::LEFT => self.move_left(mods.shift, mods.ctrl),
            keysym::RIGHT => self.move_right(mods.shift, mods.ctrl),
            keysym::HOME => self.move_home(mods.shift),
            keysym::END => self.move_end(mods.shift),
            keysym::LOWER_A if mods.ctrl => self.select_all(),
            _ if !mods.ctrl && !mods.alt && !mods.super_key && !text.is_empty() => {
                self.insert_text(text);
            }
            _ => {}
        }
        false
    }

    /// Overwrite underlying UTF-8 bytes with zeros before clearing (for PAM/Polkit passwords).
    pub fn clear_and_zeroize(&mut self) {
        // SAFETY: Writing ASCII NUL bytes (`0u8`) keeps valid UTF-8 invariant.
        unsafe {
            let bytes = self.buffer.as_bytes_mut();
            for b in bytes.iter_mut() {
                std::ptr::write_volatile(b, 0);
            }
        }
        self.buffer.clear();
        self.cursor = 0;
        self.anchor = 0;
    }

    /// Blink timer (returns `true` only while focused — 0 idle ticks when unfocused).
    pub fn advance_blink(&mut self, dt_s: f32) -> bool {
        if !self.focused {
            self.caret_visible = false;
            return false;
        }
        self.blink_elapsed_s += dt_s.max(0.0);
        if self.blink_elapsed_s >= 0.53 {
            self.blink_elapsed_s -= 0.53;
            self.caret_visible = !self.caret_visible;
        }
        true
    }
}

impl Drop for TextInputState {
    fn drop(&mut self) {
        if self.masked && !self.buffer.is_empty() {
            self.clear_and_zeroize();
        }
    }
}

/// Fillet geometry descriptor matching `StyledPopup.qml`'s `filletSpec(isStart)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FilletSpec {
    pub r: f32,
    pub x: f32,
    pub y: f32,
    pub flip_h: bool,
    pub flip_v: bool,
}

/// Computed `tooltips.style: "morph"` geometry connecting a popup card to a `BarGroup`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MorphGeometry {
    pub card_rect: Rect,
    pub start_fillet: FilletSpec,
    pub end_fillet: FilletSpec,
    pub flat_tl: bool,
    pub flat_tr: bool,
    pub flat_bl: bool,
    pub flat_br: bool,
    pub group_morph_edge: Edge,
    pub group_start_flat: bool,
    pub group_end_flat: bool,
}

impl MorphGeometry {
    pub const FILLET_RADIUS: f32 = 10.0;
    pub const SNAP_RANGE: f32 = 10.0 + Self::FILLET_RADIUS * 2.0; // 30 px

    fn clamp_along(center: f32, size: f32, box_start: f32, box_len: f32, screen_len: f32) -> f32 {
        let low = if box_start < Self::SNAP_RANGE {
            box_start
        } else {
            10.0
        };
        let high = if screen_len - box_start - box_len < Self::SNAP_RANGE {
            box_start + box_len - size
        } else {
            screen_len - size - 10.0
        };
        (center - size * 0.5).clamp(low, high.max(low))
    }

    /// Exact port of `StyledPopup.qml`'s morph card + 10 px concave fillet solver.
    pub fn compute(
        bar_edge: Edge,
        group_rect: Rect,
        card_w: f32,
        card_h: f32,
        screen_w: f32,
        screen_h: f32,
        fillet_radius: f32,
    ) -> Self {
        let vertical = bar_edge.is_vertical();
        let card_left = if vertical {
            if bar_edge == Edge::Left {
                group_rect.right()
            } else {
                group_rect.x - card_w
            }
        } else {
            Self::clamp_along(
                group_rect.center_x(),
                card_w,
                group_rect.x,
                group_rect.w,
                screen_w,
            )
        };
        let card_top = if !vertical {
            if bar_edge == Edge::Top {
                group_rect.bottom()
            } else {
                group_rect.y - card_h
            }
        } else {
            Self::clamp_along(
                group_rect.center_y(),
                card_h,
                group_rect.y,
                group_rect.h,
                screen_h,
            )
        };

        let box_start = if vertical {
            group_rect.y - card_top
        } else {
            group_rect.x - card_left
        };
        let box_end = box_start + if vertical { group_rect.h } else { group_rect.w };
        let card_extent = if vertical { card_h } else { card_w };

        let fillet_spec = |is_start: bool| -> FilletSpec {
            let d = if is_start {
                box_start
            } else {
                box_end - card_extent
            };
            let wide = if is_start { d > 0.0 } else { d < 0.0 };
            let r = fillet_radius.min(d.abs());
            let side_dir = if is_start { -1.0 } else { 1.0 };
            let along = if is_start {
                if wide { d } else { 0.0 }
            } else if wide {
                box_end
            } else {
                card_extent
            };
            let (cx, cy, sx, sy) = if !vertical {
                (
                    along,
                    if bar_edge == Edge::Top { 0.0 } else { card_h },
                    side_dir,
                    if bar_edge == Edge::Top {
                        if wide { -1.0 } else { 1.0 }
                    } else if wide {
                        1.0
                    } else {
                        -1.0
                    },
                )
            } else {
                (
                    if bar_edge == Edge::Left { 0.0 } else { card_w },
                    along,
                    if bar_edge == Edge::Left {
                        if wide { -1.0 } else { 1.0 }
                    } else if wide {
                        1.0
                    } else {
                        -1.0
                    },
                    side_dir,
                )
            };
            FilletSpec {
                r,
                x: cx + if sx < 0.0 { -r } else { 0.0 },
                y: cy + if sy < 0.0 { -r } else { 0.0 },
                flip_h: sx > 0.0,
                flip_v: sy > 0.0,
            }
        };

        let flat_tl = (bar_edge == Edge::Top && box_start <= 0.0)
            || (bar_edge == Edge::Left && box_start <= 0.0);
        let flat_tr = (bar_edge == Edge::Top && box_end >= card_extent)
            || (bar_edge == Edge::Right && box_start <= 0.0);
        let flat_bl = (bar_edge == Edge::Bottom && box_start <= 0.0)
            || (bar_edge == Edge::Left && box_end >= card_extent);
        let flat_br = (bar_edge == Edge::Bottom && box_end >= card_extent)
            || (bar_edge == Edge::Right && box_end >= card_extent);

        Self {
            card_rect: Rect::new(card_left, card_top, card_w, card_h),
            start_fillet: fillet_spec(true),
            end_fillet: fillet_spec(false),
            flat_tl,
            flat_tr,
            flat_bl,
            flat_br,
            group_morph_edge: bar_edge.opposite(),
            group_start_flat: box_start >= 0.0,
            group_end_flat: box_end <= card_extent,
        }
    }
}

/// Complete state machine for `StyledToolTip` / `StyledPopup`.
///
/// Explicitly requires `contains_mouse: bool` + `extra_visible_condition: bool`,
/// eliminating the Quickshell trap where `parent.hovered === undefined` kept tooltips
/// permanently open on `MouseArea`s!
#[derive(Debug, Clone)]
pub struct StyledTooltipState {
    pub enable: bool,
    pub style: TooltipStyle,
    pub click_to_show: bool,
    pub bar_style_editor_open: bool,
    pub extra_visible_condition: bool,
    pub contains_mouse: bool,
    pub click_toggled: bool,
    pub fillet_radius: f32,

    pub scale_cross: ScalarTween,
    pub scale_along: ScalarTween,
    pub body_opacity: ScalarTween,
    pub content_opacity: ScalarTween,
    pub content_shift: ScalarTween,
    content_delay_s: f32,
    showing: bool,
    group_sync_elapsed_s: f32,
}

impl Default for StyledTooltipState {
    fn default() -> Self {
        Self::new(TooltipStyle::Morph, true)
    }
}

impl StyledTooltipState {
    pub fn new(style: TooltipStyle, click_to_show: bool) -> Self {
        Self {
            enable: true,
            style,
            click_to_show,
            bar_style_editor_open: false,
            extra_visible_condition: true,
            contains_mouse: false,
            click_toggled: false,
            fillet_radius: MorphGeometry::FILLET_RADIUS,
            scale_cross: ScalarTween::new(
                if style == TooltipStyle::Morph { 0.01 } else { 0.4 },
                MotionPreset::POPUP_OPEN_CROSS,
            ),
            scale_along: ScalarTween::new(
                if style == TooltipStyle::Morph { 1.0 } else { 0.8 },
                MotionPreset::POPUP_OPEN_ALONG,
            ),
            body_opacity: ScalarTween::new(0.0, MotionPreset::EXPRESSIVE_EFFECTS),
            content_opacity: ScalarTween::new(0.0, MotionPreset::EXPRESSIVE_EFFECTS),
            content_shift: ScalarTween::new(16.0, MotionPreset::POPUP_OPEN_CROSS),
            content_delay_s: 0.0,
            showing: false,
            group_sync_elapsed_s: 0.0,
        }
    }

    /// Strict visibility rule fixing the Quickshell `hovered === undefined` trap.
    #[inline]
    pub fn should_show(&self) -> bool {
        if !self.enable || self.bar_style_editor_open || !self.extra_visible_condition {
            return false;
        }
        if self.click_to_show {
            self.click_toggled
        } else {
            self.contains_mouse
        }
    }

    pub fn on_target_hover(&mut self, hovering: bool, reduce_motion: bool) {
        self.contains_mouse = hovering;
        self.sync_animation(reduce_motion);
    }

    pub fn on_target_click(&mut self, reduce_motion: bool) {
        if self.click_to_show {
            self.click_toggled = !self.click_toggled;
            self.sync_animation(reduce_motion);
        }
    }

    pub fn dismiss(&mut self, reduce_motion: bool) {
        self.click_toggled = false;
        self.sync_animation(reduce_motion);
    }

    pub fn set_extra_visible(&mut self, visible: bool, reduce_motion: bool) {
        self.extra_visible_condition = visible;
        self.sync_animation(reduce_motion);
    }

    fn sync_animation(&mut self, reduce_motion: bool) {
        let want = self.should_show();
        if want == self.showing {
            return;
        }
        self.showing = want;
        if want {
            self.group_sync_elapsed_s = if self.style == TooltipStyle::Morph { 0.05 } else { 0.0 };
            self.content_delay_s = 0.09;
            self.scale_cross.set_target(1.0, MotionPreset::POPUP_OPEN_CROSS, reduce_motion);
            self.scale_along.set_target(1.0, MotionPreset::POPUP_OPEN_ALONG, reduce_motion);
            self.body_opacity.set_target(1.0, MotionPreset::EXPRESSIVE_EFFECTS, reduce_motion);
            if reduce_motion {
                self.content_opacity.snap(1.0);
                self.content_shift.snap(0.0);
                self.content_delay_s = 0.0;
                self.group_sync_elapsed_s = 0.0;
            }
        } else {
            self.content_delay_s = 0.0;
            self.group_sync_elapsed_s = 0.0;
            let (close_cross, close_along) = if self.style == TooltipStyle::Morph {
                (0.01, 1.0)
            } else {
                (0.4, 0.85)
            };
            self.scale_cross.set_target(close_cross, MotionPreset::POPUP_CLOSE, reduce_motion);
            self.scale_along.set_target(close_along, MotionPreset::POPUP_CLOSE, reduce_motion);
            self.body_opacity.set_target(0.0, MotionPreset::EXPRESSIVE_EFFECTS, reduce_motion);
            self.content_opacity.set_target(
                0.0,
                MotionPreset {
                    duration_ms: 120,
                    curve: crate::motion::EasingCurve::EXPRESSIVE_EFFECTS,
                },
                reduce_motion,
            );
            self.content_shift.set_target(16.0, MotionPreset::POPUP_CLOSE, reduce_motion);
        }
    }

    /// Advance all open/close animation channels; returns `true` iff frame callback is needed.
    pub fn advance(&mut self, dt_s: f32, reduce_motion: bool) -> bool {
        let mut active = false;
        if self.group_sync_elapsed_s > 0.0 {
            self.group_sync_elapsed_s = (self.group_sync_elapsed_s - dt_s.max(0.0)).max(0.0);
            active = true;
        }
        if self.showing && self.content_delay_s > 0.0 {
            self.content_delay_s = (self.content_delay_s - dt_s.max(0.0)).max(0.0);
            if self.content_delay_s == 0.0 {
                self.content_opacity
                    .set_target(1.0, MotionPreset::EXPRESSIVE_EFFECTS, reduce_motion);
                self.content_shift
                    .set_target(0.0, MotionPreset::POPUP_OPEN_CROSS, reduce_motion);
            }
            active = true;
        }
        active |= self.scale_cross.advance(dt_s);
        active |= self.scale_along.advance(dt_s);
        active |= self.body_opacity.advance(dt_s);
        active |= self.content_opacity.advance(dt_s);
        active |= self.content_shift.advance(dt_s);
        active
    }

    #[inline]
    pub fn is_visible(&self) -> bool {
        self.showing || self.body_opacity.value > 0.001
    }

    #[inline]
    pub fn is_group_synced(&self) -> bool {
        self.group_sync_elapsed_s <= 0.0
    }
}
