//! All 16 desktop background widget types and shared `AbstractBackgroundWidget` base layout.
//!
//! Mirrors `modules/ii/background/widgets/*` and `WidgetsLoader.qml`.

pub mod cards;
pub mod clock;
pub mod images;
pub mod interactive;
pub mod visualizer;

/// Shared card grid metrics used by resizable desktop widgets.
pub const SINGLE_WIDTH_PX: f32 = 132.0;
pub const CARD_HEIGHT_PX: f32 = 120.0;
pub const CARD_SPACING_PX: f32 = 12.0;
pub const PRESSED_SCALE: f32 = 1.05;

/// Standard card grid sizes (`1x1`..`2x3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CardSize {
    Size1x1,
    Size1x2,
    Size1x3,
    Size2x2,
    Size2x3,
}

impl CardSize {
    pub const fn dimensions(self) -> (f32, f32) {
        let w1 = SINGLE_WIDTH_PX;
        let w2 = SINGLE_WIDTH_PX * 2.0 + CARD_SPACING_PX; // 276
        let w3 = SINGLE_WIDTH_PX * 3.0 + CARD_SPACING_PX * 2.0; // 420
        let h1 = CARD_HEIGHT_PX;
        let h2 = CARD_HEIGHT_PX * 2.0 + CARD_SPACING_PX; // 252
        match self {
            Self::Size1x1 => (w1, h1),
            Self::Size1x2 => (w2, h1),
            Self::Size1x3 => (w3, h1),
            Self::Size2x2 => (w2, h2),
            Self::Size2x3 => (w3, h2),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Size1x1 => "1x1",
            Self::Size1x2 => "1x2",
            Self::Size1x3 => "1x3",
            Self::Size2x2 => "2x2",
            Self::Size2x3 => "2x3",
        }
    }
}

/// Widget placement strategy from `AbstractBackgroundWidget.qml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlacementStrategy {
    Free,
    LeastBusy,
    MostBusy,
}

/// Exact catalog of all 16 desktop widget types from `spec-sys.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WidgetKind {
    Clock,
    Weather,
    UserCard,
    Resources,
    Media,
    Calendar,
    WorldClock,
    Timers,
    Todo,
    Notes,
    CustomText,
    CustomImage,
    ImageCard,
    ImageConverter,
    Sticker,
    Visualizer,
}

impl WidgetKind {
    pub const ALL: [Self; 16] = [
        Self::Clock,
        Self::Weather,
        Self::UserCard,
        Self::Resources,
        Self::Media,
        Self::Calendar,
        Self::WorldClock,
        Self::Timers,
        Self::Todo,
        Self::Notes,
        Self::CustomText,
        Self::CustomImage,
        Self::ImageCard,
        Self::ImageConverter,
        Self::Sticker,
        Self::Visualizer,
    ];

    pub const fn config_key(self) -> &'static str {
        match self {
            Self::Clock => "clock",
            Self::Weather => "weather",
            Self::UserCard => "userCard",
            Self::Resources => "resources",
            Self::Media => "media",
            Self::Calendar => "calendar",
            Self::WorldClock => "worldClock",
            Self::Timers => "timers",
            Self::Todo => "todo",
            Self::Notes => "notes",
            Self::CustomText => "customText",
            Self::CustomImage => "customImage",
            Self::ImageCard => "imageCard",
            Self::ImageConverter => "images",
            Self::Sticker => "sticker",
            Self::Visualizer => "visualizer",
        }
    }
}

/// Base placement/visibility properties shared by all desktop widgets.
#[derive(Debug, Clone, PartialEq)]
pub struct WidgetFrame {
    pub kind: WidgetKind,
    pub enable: bool,
    pub screen_list: Vec<String>,
    pub strategy: PlacementStrategy,
    pub x: f32,
    pub y: f32,
    pub z: i32,
    pub pressed: bool,
}

impl WidgetFrame {
    pub fn new(kind: WidgetKind, enable: bool, x: f32, y: f32) -> Self {
        Self {
            kind,
            enable,
            screen_list: Vec::new(),
            strategy: PlacementStrategy::Free,
            x,
            y,
            z: 0,
            pressed: false,
        }
    }

    /// Gates visibility per `WidgetsLoader.qml` (clock overrides enable & lock visibility).
    pub fn is_visible(&self, screen_name: &str, screen_locked: bool, lock_show_widgets: bool) -> bool {
        let on_screen = self.screen_list.is_empty()
            || self.screen_list.iter().any(|s| s == screen_name);
        if !on_screen {
            return false;
        }
        if screen_locked {
            if self.kind == WidgetKind::Clock {
                true
            } else {
                self.enable && lock_show_widgets
            }
        } else {
            self.enable
        }
    }

    pub fn is_draggable(&self, widgets_locked: bool) -> bool {
        self.strategy == PlacementStrategy::Free && !widgets_locked
    }

    pub fn scale(&self) -> f32 {
        if self.pressed { PRESSED_SCALE } else { 1.0 }
    }

    /// Clamps widget top-left coordinates strictly inside screen bounds.
    pub fn clamped_pos(&self, width: f32, height: f32, screen_w: f32, screen_h: f32) -> (f32, f32) {
        let max_x = (screen_w - width).max(0.0);
        let max_y = (screen_h - height).max(0.0);
        (self.x.clamp(0.0, max_x), self.y.clamp(0.0, max_y))
    }
}

/// Container holding state for all 16 desktop widgets.
#[derive(Debug, Clone, Default)]
pub struct DesktopWidgetsState {
    pub clock: clock::ClockWidgetState,
    pub weather: cards::WeatherWidgetState,
    pub user_card: cards::UserCardWidgetState,
    pub resources: cards::ResourcesWidgetState,
    pub media: cards::MediaWidgetState,
    pub calendar: cards::CalendarWidgetState,
    pub world_clock: cards::WorldClockWidgetState,
    pub timers: cards::TimerWidgetState,
    pub todo: interactive::TodoWidgetState,
    pub notes: interactive::NotesWidgetState,
    pub custom_text: interactive::CustomTextWidgetState,
    pub custom_image: images::CustomImageState,
    pub image_card: images::ImageCardState,
    pub image_converter: images::ImageConverterState,
    pub sticker: images::StickerState,
    pub visualizer: visualizer::VisualizerWidgetState,
}

impl DesktopWidgetsState {
    /// Returns true if any inline editor / search back-face requires keyboard focus.
    pub fn wants_keyboard_focus(&self) -> bool {
        self.world_clock.showing_settings
            || self.todo.editing
            || self.notes.editing
            || self.custom_text.editing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_sizes_and_16_widgets_match_spec() {
        assert_eq!(WidgetKind::ALL.len(), 16);
        assert_eq!(CardSize::Size1x1.dimensions(), (132.0, 120.0));
        assert_eq!(CardSize::Size1x2.dimensions(), (276.0, 120.0));
        assert_eq!(CardSize::Size1x3.dimensions(), (420.0, 120.0));
        assert_eq!(CardSize::Size2x2.dimensions(), (276.0, 252.0));
        assert_eq!(CardSize::Size2x3.dimensions(), (420.0, 252.0));
    }

    #[test]
    fn widget_frame_visibility_and_clamp() {
        let clock_f = WidgetFrame::new(WidgetKind::Clock, false, 2000.0, -50.0);
        assert!(clock_f.is_visible("eDP-1", true, false));
        assert_eq!(clock_f.clamped_pos(230.0, 230.0, 1920.0, 1080.0), (1690.0, 0.0));

        let weather_f = WidgetFrame::new(WidgetKind::Weather, true, 10.0, 10.0);
        assert!(!weather_f.is_visible("eDP-1", true, false));
        assert!(weather_f.is_visible("eDP-1", true, true));
    }
}
