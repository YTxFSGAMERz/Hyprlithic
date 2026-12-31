#![allow(dead_code, unused_imports)]
//! Left Sidebar state, input routing, layout descriptors, and action enum.
//!
//! Pure `std` implementation mirroring `modules/ii/sidebarLeft/` (`SidebarLeft.qml`,
//! `SidebarLeftContent.qml`, `AiChat.qml`, `Translator.qml`, `Anime.qml`).

pub mod ai_chat;
pub mod anime_booru;
pub mod translator;

#[cfg(test)]
mod tests;

pub use ai_chat::{
    AiChatState, ChatAttachment, ChatCodeBlock, ChatCommand, ChatMessage, ChatModelOption,
    ChatRole,
};
pub use anime_booru::{
    AnimeBooruState, BooruItem, BooruProvider, BooruRating, BooruResponsePage,
};
pub use translator::{LanguageOption, TranslatorState};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        self.w > 0.0
            && self.h > 0.0
            && px >= self.x
            && px <= self.x + self.w
            && py >= self.y
            && py <= self.y + self.h
    }

    pub fn inset(self, pad: f32) -> Self {
        Self {
            x: self.x + pad,
            y: self.y + pad,
            w: (self.w - pad * 2.0).max(0.0),
            h: (self.h - pad * 2.0).max(0.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Corners {
    pub tl: f32,
    pub tr: f32,
    pub br: f32,
    pub bl: f32,
}

impl Corners {
    pub const fn all(r: f32) -> Self {
        Self {
            tl: r,
            tr: r,
            br: r,
            bl: r,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

/// Self-contained draw descriptors ready for `w1-integrator` to map into `hyprlithic_ui::Scene`.
#[derive(Debug, Clone, PartialEq)]
pub enum DrawNode {
    RoundedRect {
        rect: Rect,
        corners: Corners,
        fill: Rgba,
        border: Option<(f32, Rgba)>,
    },
    Text {
        rect: Rect,
        text: String,
        size_px: f32,
        color: Rgba,
        align: TextAlign,
        bold: bool,
        monospace: bool,
    },
    Icon {
        rect: Rect,
        name: String,
        size_px: f32,
        color: Rgba,
        filled: bool,
    },
    Image {
        rect: Rect,
        uri: String,
        corners: Corners,
    },
    ProgressSpinner {
        center_x: f32,
        center_y: f32,
        radius: f32,
        color: Rgba,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct HitRegion {
    pub id: String,
    pub rect: Rect,
    pub action: SidebarLeftAction,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SidebarTheme {
    pub layer0: Rgba,
    pub layer1: Rgba,
    pub layer2: Rgba,
    pub primary: Rgba,
    pub on_primary: Rgba,
    pub secondary_container: Rgba,
    pub on_secondary_container: Rgba,
    pub on_layer: Rgba,
    pub subtext: Rgba,
    pub outline: Rgba,
    pub error: Rgba,
}

impl Default for SidebarTheme {
    fn default() -> Self {
        Self {
            layer0: Rgba::new(0.08, 0.09, 0.12, 0.94),
            layer1: Rgba::new(0.12, 0.13, 0.17, 0.96),
            layer2: Rgba::new(0.17, 0.18, 0.23, 1.0),
            primary: Rgba::new(0.62, 0.74, 0.98, 1.0),
            on_primary: Rgba::new(0.06, 0.10, 0.20, 1.0),
            secondary_container: Rgba::new(0.22, 0.25, 0.34, 1.0),
            on_secondary_container: Rgba::new(0.86, 0.89, 0.97, 1.0),
            on_layer: Rgba::new(0.92, 0.93, 0.97, 1.0),
            subtext: Rgba::new(0.65, 0.68, 0.76, 1.0),
            outline: Rgba::new(0.32, 0.35, 0.44, 0.8),
            error: Rgba::new(0.95, 0.44, 0.48, 1.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SidebarLeftTab {
    Home,
    AiChat,
    Translator,
    Media,
    Sports,
    Anime,
}

impl SidebarLeftTab {
    pub fn key(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::AiChat => "ai",
            Self::Translator => "translator",
            Self::Media => "media",
            Self::Sports => "sports",
            Self::Anime => "anime",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "home" => Some(Self::Home),
            "ai" => Some(Self::AiChat),
            "translator" => Some(Self::Translator),
            "media" => Some(Self::Media),
            "sports" => Some(Self::Sports),
            "anime" => Some(Self::Anime),
            _ => None,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::AiChat => "Intelligence",
            Self::Translator => "Translator",
            Self::Media => "Media",
            Self::Sports => "Sports",
            Self::Anime => "Anime",
        }
    }

    pub fn short_title(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::AiChat => "AI",
            Self::Translator => "Lang",
            Self::Media => "Media",
            Self::Sports => "Sports",
            Self::Anime => "Anime",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::AiChat => "neurology",
            Self::Translator => "translate",
            Self::Media => "music_note",
            Self::Sports => "sports",
            Self::Anime => "bookmark_heart",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FocusTarget {
    #[default]
    None,
    TabBar,
    AiInput,
    TranslatorInput,
    AnimeSearch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyModifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarLeftKey {
    Escape,
    Enter,
    Backspace,
    Tab,
    PageUp,
    PageDown,
    Up,
    Down,
    Left,
    Right,
    Char(char),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SidebarLeftConfig {
    pub ai_chat_enabled: bool,
    pub translator_enabled: bool,
    pub media_enabled: bool,
    pub sports_enabled: bool,
    pub anime_enabled: bool,
    pub anime_closet: bool,
    pub remember_page: bool,
    pub last_page: String,
    pub width: f32,
    pub width_extended: f32,
    pub padding: f32,
}

impl Default for SidebarLeftConfig {
    fn default() -> Self {
        Self {
            ai_chat_enabled: true,
            translator_enabled: true,
            media_enabled: true,
            sports_enabled: true,
            anime_enabled: true,
            anime_closet: false,
            remember_page: true,
            last_page: "home".to_string(),
            width: 420.0,
            width_extended: 620.0,
            padding: 10.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SidebarLeftAction {
    Toggle,
    ToggleDetach,
    TogglePin,
    ToggleExtend,
    Close,
    SelectTab(SidebarLeftTab),
    StepTab(i32),

    // AI Chat
    AiSelectModel(String),
    AiToggleModelDropdown,
    AiSubmitPrompt(String),
    AiClearMessages,
    AiExportMarkdown,
    AiExportJson,
    AiAttachFile(String),
    AiRemoveAttachment(usize),
    AiCopyCodeBlock { message_id: u64, block_index: usize },
    AiCopyMessage(u64),
    AiToggleThinkBlock(u64),
    AiCancelStream,
    AiRefreshLocalModels,

    // Translator
    TranslatorSetSource(String),
    TranslatorSetTarget(String),
    TranslatorToggleSourceDropdown,
    TranslatorToggleTargetDropdown,
    TranslatorSwapLanguages,
    TranslatorRequestTranslate {
        text: String,
        source: String,
        target: String,
        engine: String,
    },
    TranslatorPasteInput,
    TranslatorClearInput,
    TranslatorCopyOutput(String),

    // Anime / Booru
    BooruSearch {
        tags: Vec<String>,
        page: u32,
        allow_nsfw: bool,
        provider: BooruProvider,
    },
    BooruSetProvider(BooruProvider),
    BooruToggleProviderDropdown,
    BooruToggleNsfw,
    BooruNextPage,
    BooruPrevPage,
    BooruClearResults,
    BooruPreviewItem(u64),
    BooruSaveItem { id: u64, url: String, nsfw: bool },
    BooruSetWallpaper { id: u64, url: String },
    BooruCopyUrl(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SidebarLeftView {
    pub visible: bool,
    pub detached: bool,
    pub pinned: bool,
    pub bounds: Rect,
    pub nodes: Vec<DrawNode>,
    pub hits: Vec<HitRegion>,
}

#[derive(Debug, Clone)]
pub struct SidebarLeftState {
    pub config: SidebarLeftConfig,
    pub theme: SidebarTheme,
    pub open: bool,
    pub detached: bool,
    pub pinned: bool,
    pub extended: bool,
    pub active_tab: SidebarLeftTab,
    pub direction: i8,
    pub focus: FocusTarget,
    pub ai_chat: AiChatState,
    pub translator: TranslatorState,
    pub anime_booru: AnimeBooruState,
}

impl Default for SidebarLeftState {
    fn default() -> Self {
        Self::new(SidebarLeftConfig::default(), SidebarTheme::default())
    }
}

impl SidebarLeftState {
    pub fn new(config: SidebarLeftConfig, theme: SidebarTheme) -> Self {
        let mut state = Self {
            config,
            theme,
            open: false,
            detached: false,
            pinned: false,
            extended: false,
            active_tab: SidebarLeftTab::Home,
            direction: 1,
            focus: FocusTarget::None,
            ai_chat: AiChatState::default(),
            translator: TranslatorState::default(),
            anime_booru: AnimeBooruState::default(),
        };
        if state.config.remember_page
            && let Some(tab) = SidebarLeftTab::from_key(&state.config.last_page)
            && state.enabled_tabs().contains(&tab)
        {
            state.active_tab = tab;
        }
        state
    }

    pub fn enabled_tabs(&self) -> Vec<SidebarLeftTab> {
        let mut tabs = vec![SidebarLeftTab::Home];
        if self.config.ai_chat_enabled {
            tabs.push(SidebarLeftTab::AiChat);
        }
        if self.config.translator_enabled {
            tabs.push(SidebarLeftTab::Translator);
        }
        if self.config.media_enabled {
            tabs.push(SidebarLeftTab::Media);
        }
        if self.config.sports_enabled {
            tabs.push(SidebarLeftTab::Sports);
        }
        if self.config.anime_enabled && !self.config.anime_closet {
            tabs.push(SidebarLeftTab::Anime);
        }
        tabs
    }

    pub fn feature_tabs(&self) -> Vec<SidebarLeftTab> {
        self.enabled_tabs()
            .into_iter()
            .filter(|t| *t != SidebarLeftTab::Home)
            .collect()
    }

    pub fn sidebar_left_toggle(&mut self) -> SidebarLeftAction {
        self.open = !self.open;
        if self.open {
            self.focus_active_tab();
        } else {
            self.focus = FocusTarget::None;
        }
        SidebarLeftAction::Toggle
    }

    pub fn sidebar_left_toggle_detach(&mut self) -> SidebarLeftAction {
        self.detached = !self.detached;
        SidebarLeftAction::ToggleDetach
    }

    pub fn toggle_pin(&mut self) -> SidebarLeftAction {
        self.pinned = !self.pinned;
        SidebarLeftAction::TogglePin
    }

    pub fn toggle_extend(&mut self) -> SidebarLeftAction {
        self.extended = !self.extended;
        SidebarLeftAction::ToggleExtend
    }

    pub fn go_to(&mut self, tab: SidebarLeftTab) {
        let enabled = self.enabled_tabs();
        let target = if enabled.contains(&tab) {
            tab
        } else {
            SidebarLeftTab::Home
        };
        let old_idx = enabled
            .iter()
            .position(|t| *t == self.active_tab)
            .unwrap_or(0);
        let new_idx = enabled.iter().position(|t| *t == target).unwrap_or(0);
        self.direction = if new_idx >= old_idx { 1 } else { -1 };
        self.active_tab = target;
        if self.config.remember_page {
            self.config.last_page = target.key().to_string();
        }
        if self.open {
            self.focus_active_tab();
        }
    }

    pub fn step_tab(&mut self, delta: i32) {
        let enabled = self.enabled_tabs();
        if enabled.is_empty() {
            return;
        }
        let cur = enabled
            .iter()
            .position(|t| *t == self.active_tab)
            .unwrap_or(0) as i32;
        let len = enabled.len() as i32;
        let next = (cur + delta).rem_euclid(len) as usize;
        self.go_to(enabled[next]);
    }

    pub fn focus_active_tab(&mut self) {
        self.focus = match self.active_tab {
            SidebarLeftTab::AiChat => FocusTarget::AiInput,
            SidebarLeftTab::Translator => FocusTarget::TranslatorInput,
            SidebarLeftTab::Anime => FocusTarget::AnimeSearch,
            _ => FocusTarget::TabBar,
        };
    }

    pub fn current_width(&self) -> f32 {
        if self.extended {
            self.config.width_extended
        } else {
            self.config.width
        }
    }

    pub fn handle_key(&mut self, key: SidebarLeftKey, mods: KeyModifiers) -> Vec<SidebarLeftAction> {
        if !self.open {
            return Vec::new();
        }

        if mods.ctrl && matches!(key, SidebarLeftKey::PageDown) {
            self.step_tab(1);
            return vec![SidebarLeftAction::SelectTab(self.active_tab)];
        }
        if mods.ctrl && matches!(key, SidebarLeftKey::PageUp) {
            self.step_tab(-1);
            return vec![SidebarLeftAction::SelectTab(self.active_tab)];
        }

        if key == SidebarLeftKey::Escape {
            // Close active dropdowns before closing the sidebar.
            if self.ai_chat.model_dropdown_open {
                self.ai_chat.model_dropdown_open = false;
                return Vec::new();
            }
            if self.translator.source_dropdown_open || self.translator.target_dropdown_open {
                self.translator.source_dropdown_open = false;
                self.translator.target_dropdown_open = false;
                return Vec::new();
            }
            if self.anime_booru.provider_dropdown_open || self.anime_booru.preview_item_id.is_some()
            {
                self.anime_booru.provider_dropdown_open = false;
                self.anime_booru.preview_item_id = None;
                return Vec::new();
            }
            self.open = false;
            self.focus = FocusTarget::None;
            return vec![SidebarLeftAction::Close];
        }

        match self.active_tab {
            SidebarLeftTab::AiChat => self.ai_chat.handle_key(key, mods),
            SidebarLeftTab::Translator => self.translator.handle_key(key, mods),
            SidebarLeftTab::Anime => self.anime_booru.handle_key(key, mods),
            _ => Vec::new(),
        }
    }

    pub fn handle_action(&mut self, action: &SidebarLeftAction) -> Vec<SidebarLeftAction> {
        match action {
            SidebarLeftAction::Toggle => {
                self.sidebar_left_toggle();
                Vec::new()
            }
            SidebarLeftAction::ToggleDetach => {
                self.sidebar_left_toggle_detach();
                Vec::new()
            }
            SidebarLeftAction::TogglePin => {
                self.toggle_pin();
                Vec::new()
            }
            SidebarLeftAction::ToggleExtend => {
                self.toggle_extend();
                Vec::new()
            }
            SidebarLeftAction::Close => {
                self.open = false;
                self.focus = FocusTarget::None;
                Vec::new()
            }
            SidebarLeftAction::SelectTab(tab) => {
                self.go_to(*tab);
                Vec::new()
            }
            SidebarLeftAction::StepTab(delta) => {
                self.step_tab(*delta);
                Vec::new()
            }
            SidebarLeftAction::AiSelectModel(id) => {
                self.ai_chat.select_model(id);
                Vec::new()
            }
            SidebarLeftAction::AiToggleModelDropdown => {
                self.ai_chat.model_dropdown_open = !self.ai_chat.model_dropdown_open;
                Vec::new()
            }
            SidebarLeftAction::AiSubmitPrompt(text) => self.ai_chat.submit_prompt(text),
            SidebarLeftAction::AiClearMessages => {
                self.ai_chat.clear_messages();
                Vec::new()
            }
            SidebarLeftAction::AiAttachFile(path) => {
                self.ai_chat.attach_file(path);
                Vec::new()
            }
            SidebarLeftAction::AiRemoveAttachment(idx) => {
                self.ai_chat.remove_attachment(*idx);
                Vec::new()
            }
            SidebarLeftAction::AiToggleThinkBlock(id) => {
                self.ai_chat.toggle_think_block(*id);
                Vec::new()
            }
            SidebarLeftAction::AiCancelStream => {
                self.ai_chat.finish_stream();
                Vec::new()
            }
            SidebarLeftAction::TranslatorSetSource(code) => {
                self.translator.set_source_language(code);
                self.translator.build_translate_action().into_iter().collect()
            }
            SidebarLeftAction::TranslatorSetTarget(code) => {
                self.translator.set_target_language(code);
                self.translator.build_translate_action().into_iter().collect()
            }
            SidebarLeftAction::TranslatorToggleSourceDropdown => {
                self.translator.toggle_source_dropdown();
                Vec::new()
            }
            SidebarLeftAction::TranslatorToggleTargetDropdown => {
                self.translator.toggle_target_dropdown();
                Vec::new()
            }
            SidebarLeftAction::TranslatorSwapLanguages => {
                self.translator.swap_languages();
                self.translator.build_translate_action().into_iter().collect()
            }
            SidebarLeftAction::TranslatorClearInput => {
                self.translator.clear_input();
                Vec::new()
            }
            SidebarLeftAction::BooruSetProvider(provider) => {
                self.anime_booru.set_provider(*provider);
                Vec::new()
            }
            SidebarLeftAction::BooruToggleProviderDropdown => {
                self.anime_booru.provider_dropdown_open =
                    !self.anime_booru.provider_dropdown_open;
                Vec::new()
            }
            SidebarLeftAction::BooruToggleNsfw => {
                self.anime_booru.toggle_nsfw();
                Vec::new()
            }
            SidebarLeftAction::BooruNextPage => self.anime_booru.next_page().into_iter().collect(),
            SidebarLeftAction::BooruPrevPage => self.anime_booru.prev_page().into_iter().collect(),
            SidebarLeftAction::BooruClearResults => {
                self.anime_booru.clear_results();
                Vec::new()
            }
            SidebarLeftAction::BooruPreviewItem(id) => {
                self.anime_booru.preview_item_id = Some(*id);
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    pub fn build_view(&self, _viewport_w: f32, viewport_h: f32) -> SidebarLeftView {
        let w = self.current_width();
        let bounds = if self.detached {
            Rect::new(48.0, 48.0, w, (viewport_h - 96.0).max(320.0))
        } else {
            Rect::new(0.0, 0.0, w, viewport_h.max(320.0))
        };
        if !self.open {
            return SidebarLeftView {
                visible: false,
                detached: self.detached,
                pinned: self.pinned,
                bounds,
                nodes: Vec::new(),
                hits: Vec::new(),
            };
        }

        let mut nodes = Vec::new();
        let mut hits = Vec::new();

        // Outer sidebar shell
        nodes.push(DrawNode::RoundedRect {
            rect: bounds,
            corners: Corners::all(if self.detached { 18.0 } else { 16.0 }),
            fill: self.theme.layer0,
            border: Some((1.0, self.theme.outline)),
        });

        let inner = bounds.inset(self.config.padding);
        let header_h = 40.0;
        let header_rect = Rect::new(inner.x, inner.y, inner.w, header_h);

        // Header controls (back button when on subpage, title, tab pills, detach/pin buttons)
        let mut cursor_x = header_rect.x;
        if self.active_tab != SidebarLeftTab::Home {
            let back_rect = Rect::new(cursor_x, header_rect.y, 34.0, 34.0);
            nodes.push(DrawNode::RoundedRect {
                rect: back_rect,
                corners: Corners::all(17.0),
                fill: self.theme.secondary_container,
                border: None,
            });
            nodes.push(DrawNode::Icon {
                rect: back_rect,
                name: "arrow_back".to_string(),
                size_px: 18.0,
                color: self.theme.on_secondary_container,
                filled: false,
            });
            hits.push(HitRegion {
                id: "sidebar_left.back".to_string(),
                rect: back_rect,
                action: SidebarLeftAction::SelectTab(SidebarLeftTab::Home),
            });
            cursor_x += 40.0;
        }

        nodes.push(DrawNode::Text {
            rect: Rect::new(cursor_x, header_rect.y + 4.0, 140.0, 28.0),
            text: self.active_tab.title().to_string(),
            size_px: 16.0,
            color: self.theme.on_layer,
            align: TextAlign::Left,
            bold: true,
            monospace: false,
        });

        // Right-aligned window controls: Detach + Pin + Close
        let close_rect = Rect::new(header_rect.right() - 32.0, header_rect.y + 2.0, 30.0, 30.0);
        let detach_rect = Rect::new(close_rect.x - 34.0, header_rect.y + 2.0, 30.0, 30.0);
        let pin_rect = Rect::new(detach_rect.x - 34.0, header_rect.y + 2.0, 30.0, 30.0);
        for (id, r, icon, active, action) in [
            (
                "sidebar_left.pin",
                pin_rect,
                "push_pin",
                self.pinned,
                SidebarLeftAction::TogglePin,
            ),
            (
                "sidebar_left.detach",
                detach_rect,
                if self.detached {
                    "dock_to_left"
                } else {
                    "open_in_new"
                },
                self.detached,
                SidebarLeftAction::ToggleDetach,
            ),
            (
                "sidebar_left.close",
                close_rect,
                "close",
                false,
                SidebarLeftAction::Close,
            ),
        ] {
            nodes.push(DrawNode::RoundedRect {
                rect: r,
                corners: Corners::all(15.0),
                fill: if active {
                    self.theme.primary.with_alpha(0.22)
                } else {
                    self.theme.layer2
                },
                border: None,
            });
            nodes.push(DrawNode::Icon {
                rect: r,
                name: icon.to_string(),
                size_px: 16.0,
                color: if active {
                    self.theme.primary
                } else {
                    self.theme.subtext
                },
                filled: active,
            });
            hits.push(HitRegion {
                id: id.to_string(),
                rect: r,
                action,
            });
        }

        // Compact tab switcher row
        let tabs_y = header_rect.bottom() + 6.0;
        let tabs = self.feature_tabs();
        let tab_h = 32.0;
        let gap = 6.0;
        if !tabs.is_empty() {
            let tw = ((inner.w - gap * (tabs.len() as f32 - 1.0)) / tabs.len() as f32).max(40.0);
            for (idx, tab) in tabs.iter().enumerate() {
                let r = Rect::new(inner.x + idx as f32 * (tw + gap), tabs_y, tw, tab_h);
                let active = *tab == self.active_tab;
                nodes.push(DrawNode::RoundedRect {
                    rect: r,
                    corners: Corners::all(10.0),
                    fill: if active {
                        self.theme.primary
                    } else {
                        self.theme.layer1
                    },
                    border: None,
                });
                nodes.push(DrawNode::Icon {
                    rect: Rect::new(r.x + 5.0, r.y + 8.0, 16.0, 16.0),
                    name: tab.icon().to_string(),
                    size_px: 14.5,
                    color: if active {
                        self.theme.on_primary
                    } else {
                        self.theme.subtext
                    },
                    filled: active,
                });
                nodes.push(DrawNode::Text {
                    rect: Rect::new(r.x + 23.0, r.y + 6.0, (r.w - 27.0).max(0.0), 20.0),
                    text: tab.short_title().to_string(),
                    size_px: 10.5,
                    color: if active {
                        self.theme.on_primary
                    } else {
                        self.theme.on_layer
                    },
                    align: TextAlign::Left,
                    bold: active,
                    monospace: false,
                });
                hits.push(HitRegion {
                    id: format!("sidebar_left.tab.{}", tab.key()),
                    rect: r,
                    action: SidebarLeftAction::SelectTab(*tab),
                });
            }
        }

        // Active page body
        let body_y = tabs_y + tab_h + 8.0;
        let body_rect = Rect::new(inner.x, body_y, inner.w, (inner.bottom() - body_y).max(0.0));
        nodes.push(DrawNode::RoundedRect {
            rect: body_rect,
            corners: Corners::all(12.0),
            fill: self.theme.layer1,
            border: None,
        });

        let content_rect = body_rect.inset(8.0);
        match self.active_tab {
            SidebarLeftTab::AiChat => {
                let (n, h) = self.ai_chat.build_nodes(content_rect, &self.theme);
                nodes.extend(n);
                hits.extend(h);
            }
            SidebarLeftTab::Translator => {
                let (n, h) = self.translator.build_nodes(content_rect, &self.theme);
                nodes.extend(n);
                hits.extend(h);
            }
            SidebarLeftTab::Anime => {
                let (n, h) = self.anime_booru.build_nodes(content_rect, &self.theme);
                nodes.extend(n);
                hits.extend(h);
            }
            SidebarLeftTab::Home => {
                let card_h = 56.0;
                for (i, tab) in tabs.iter().enumerate() {
                    let r = Rect::new(
                        content_rect.x,
                        content_rect.y + i as f32 * (card_h + 8.0),
                        content_rect.w,
                        card_h,
                    );
                    nodes.push(DrawNode::RoundedRect {
                        rect: r,
                        corners: Corners::all(12.0),
                        fill: self.theme.layer2,
                        border: None,
                    });
                    nodes.push(DrawNode::Icon {
                        rect: Rect::new(r.x + 12.0, r.y + 16.0, 24.0, 24.0),
                        name: tab.icon().to_string(),
                        size_px: 20.0,
                        color: self.theme.primary,
                        filled: true,
                    });
                    nodes.push(DrawNode::Text {
                        rect: Rect::new(r.x + 44.0, r.y + 16.0, (r.w - 56.0).max(0.0), 24.0),
                        text: tab.title().to_string(),
                        size_px: 14.0,
                        color: self.theme.on_layer,
                        align: TextAlign::Left,
                        bold: true,
                        monospace: false,
                    });
                    hits.push(HitRegion {
                        id: format!("sidebar_left.home_card.{}", tab.key()),
                        rect: r,
                        action: SidebarLeftAction::SelectTab(*tab),
                    });
                }
            }
            SidebarLeftTab::Media | SidebarLeftTab::Sports => {
                nodes.push(DrawNode::Text {
                    rect: content_rect,
                    text: format!("{} panel", self.active_tab.title()),
                    size_px: 13.0,
                    color: self.theme.subtext,
                    align: TextAlign::Center,
                    bold: false,
                    monospace: false,
                });
            }
        }

        SidebarLeftView {
            visible: true,
            detached: self.detached,
            pinned: self.pinned,
            bounds,
            nodes,
            hits,
        }
    }
}
