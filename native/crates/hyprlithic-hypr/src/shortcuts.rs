//! Complete mapping of every `quickshell:*` global shortcut documented in `spec-sys.md` §6.
//!
//! Explicitly tags each action with its rewrite wave (`Wave1`/`Wave2`/`Wave3`) and flags
//! the 3 legacy keybinds from `keybinds.lua` that have no active QML handler.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Wave {
    Wave1,
    Wave2,
    Wave3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShortcutStatus {
    /// Bound and handled in QML / native shell.
    Active,
    /// Present in `config/hypr/hyprland/keybinds.lua` but missing a QML handler (`spec-sys.md` §6).
    LegacyUnboundInQml,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ShortcutEvent {
    pub action: ShortcutAction,
    pub pressed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShortcutAction {
    // --- Wave 1 (11) ---
    WorkspaceNumber,
    CenteredWallpaperToggle,
    Lock,
    LockFocus,
    OsdVolumeTrigger,
    OsdVolumeHide,
    BrightnessIncrease,
    BrightnessDecrease,
    SessionToggle,
    SessionOpen,
    SessionClose,

    // --- Wave 2 (17, incl. 1 legacy dead QML bind) ---
    BarToggle,
    BarOpen,
    BarClose,
    SidebarLeftToggle,
    SidebarLeftOpen,
    SidebarLeftClose,
    SidebarLeftToggleDetach,
    SidebarRightToggle,
    SidebarRightOpen,
    SidebarRightClose,
    MediaControlsToggle,
    MediaControlsOpen,
    MediaControlsClose,
    WallpaperSelectorToggle,
    WallpaperSelectorRandom,
    SettingsToggle,
    ToggleLightDark,

    // --- Wave 3 (21, incl. 2 legacy dead QML binds) ---
    OverviewWorkspacesToggle,
    OverviewWorkspacesClose,
    OverviewClipboardToggle,
    OverviewEmojiToggle,
    OverviewSymbolsToggle,
    SearchToggle,
    SearchToggleRelease,
    SearchToggleReleaseInterrupt,
    OverlayToggle,
    OskToggle,
    OskOpen,
    OskClose,
    RegionScreenshot,
    RegionSearch,
    RegionOcr,
    RegionQr,
    RegionRecord,
    RegionRecordWithSound,
    ScreenTranslate,
    CheatsheetToggle,
    PanelFamilyCycle,
}

impl ShortcutAction {
    pub const ALL: &'static [ShortcutAction] = &[
        // Wave 1
        Self::WorkspaceNumber,
        Self::CenteredWallpaperToggle,
        Self::Lock,
        Self::LockFocus,
        Self::OsdVolumeTrigger,
        Self::OsdVolumeHide,
        Self::BrightnessIncrease,
        Self::BrightnessDecrease,
        Self::SessionToggle,
        Self::SessionOpen,
        Self::SessionClose,
        // Wave 2
        Self::BarToggle,
        Self::BarOpen,
        Self::BarClose,
        Self::SidebarLeftToggle,
        Self::SidebarLeftOpen,
        Self::SidebarLeftClose,
        Self::SidebarLeftToggleDetach,
        Self::SidebarRightToggle,
        Self::SidebarRightOpen,
        Self::SidebarRightClose,
        Self::MediaControlsToggle,
        Self::MediaControlsOpen,
        Self::MediaControlsClose,
        Self::WallpaperSelectorToggle,
        Self::WallpaperSelectorRandom,
        Self::SettingsToggle,
        Self::ToggleLightDark,
        // Wave 3
        Self::OverviewWorkspacesToggle,
        Self::OverviewWorkspacesClose,
        Self::OverviewClipboardToggle,
        Self::OverviewEmojiToggle,
        Self::OverviewSymbolsToggle,
        Self::SearchToggle,
        Self::SearchToggleRelease,
        Self::SearchToggleReleaseInterrupt,
        Self::OverlayToggle,
        Self::OskToggle,
        Self::OskOpen,
        Self::OskClose,
        Self::RegionScreenshot,
        Self::RegionSearch,
        Self::RegionOcr,
        Self::RegionQr,
        Self::RegionRecord,
        Self::RegionRecordWithSound,
        Self::ScreenTranslate,
        Self::CheatsheetToggle,
        Self::PanelFamilyCycle,
    ];

    /// Parses either `"quickshell:<name>"` or `"<name>"`.
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        let name = trimmed.strip_prefix("quickshell:").unwrap_or(trimmed);
        Some(match name {
            "workspaceNumber" => Self::WorkspaceNumber,
            "centeredWallpaperToggle" => Self::CenteredWallpaperToggle,
            "lock" => Self::Lock,
            "lockFocus" => Self::LockFocus,
            "osdVolumeTrigger" => Self::OsdVolumeTrigger,
            "osdVolumeHide" => Self::OsdVolumeHide,
            "brightnessIncrease" => Self::BrightnessIncrease,
            "brightnessDecrease" => Self::BrightnessDecrease,
            "sessionToggle" => Self::SessionToggle,
            "sessionOpen" => Self::SessionOpen,
            "sessionClose" => Self::SessionClose,
            "barToggle" => Self::BarToggle,
            "barOpen" => Self::BarOpen,
            "barClose" => Self::BarClose,
            "sidebarLeftToggle" => Self::SidebarLeftToggle,
            "sidebarLeftOpen" => Self::SidebarLeftOpen,
            "sidebarLeftClose" => Self::SidebarLeftClose,
            "sidebarLeftToggleDetach" => Self::SidebarLeftToggleDetach,
            "sidebarRightToggle" => Self::SidebarRightToggle,
            "sidebarRightOpen" => Self::SidebarRightOpen,
            "sidebarRightClose" => Self::SidebarRightClose,
            "mediaControlsToggle" => Self::MediaControlsToggle,
            "mediaControlsOpen" => Self::MediaControlsOpen,
            "mediaControlsClose" => Self::MediaControlsClose,
            "wallpaperSelectorToggle" => Self::WallpaperSelectorToggle,
            "wallpaperSelectorRandom" => Self::WallpaperSelectorRandom,
            "settingsToggle" => Self::SettingsToggle,
            "toggleLightDark" => Self::ToggleLightDark,
            "overviewWorkspacesToggle" => Self::OverviewWorkspacesToggle,
            "overviewWorkspacesClose" => Self::OverviewWorkspacesClose,
            "overviewClipboardToggle" => Self::OverviewClipboardToggle,
            "overviewEmojiToggle" => Self::OverviewEmojiToggle,
            "overviewSymbolsToggle" => Self::OverviewSymbolsToggle,
            "searchToggle" => Self::SearchToggle,
            "searchToggleRelease" => Self::SearchToggleRelease,
            "searchToggleReleaseInterrupt" => Self::SearchToggleReleaseInterrupt,
            "overlayToggle" => Self::OverlayToggle,
            "oskToggle" => Self::OskToggle,
            "oskOpen" => Self::OskOpen,
            "oskClose" => Self::OskClose,
            "regionScreenshot" => Self::RegionScreenshot,
            "regionSearch" => Self::RegionSearch,
            "regionOcr" => Self::RegionOcr,
            "regionQr" => Self::RegionQr,
            "regionRecord" => Self::RegionRecord,
            "regionRecordWithSound" => Self::RegionRecordWithSound,
            "screenTranslate" => Self::ScreenTranslate,
            "cheatsheetToggle" => Self::CheatsheetToggle,
            "panelFamilyCycle" => Self::PanelFamilyCycle,
            _ => return None,
        })
    }

    pub const fn as_name(self) -> &'static str {
        match self {
            Self::WorkspaceNumber => "workspaceNumber",
            Self::CenteredWallpaperToggle => "centeredWallpaperToggle",
            Self::Lock => "lock",
            Self::LockFocus => "lockFocus",
            Self::OsdVolumeTrigger => "osdVolumeTrigger",
            Self::OsdVolumeHide => "osdVolumeHide",
            Self::BrightnessIncrease => "brightnessIncrease",
            Self::BrightnessDecrease => "brightnessDecrease",
            Self::SessionToggle => "sessionToggle",
            Self::SessionOpen => "sessionOpen",
            Self::SessionClose => "sessionClose",
            Self::BarToggle => "barToggle",
            Self::BarOpen => "barOpen",
            Self::BarClose => "barClose",
            Self::SidebarLeftToggle => "sidebarLeftToggle",
            Self::SidebarLeftOpen => "sidebarLeftOpen",
            Self::SidebarLeftClose => "sidebarLeftClose",
            Self::SidebarLeftToggleDetach => "sidebarLeftToggleDetach",
            Self::SidebarRightToggle => "sidebarRightToggle",
            Self::SidebarRightOpen => "sidebarRightOpen",
            Self::SidebarRightClose => "sidebarRightClose",
            Self::MediaControlsToggle => "mediaControlsToggle",
            Self::MediaControlsOpen => "mediaControlsOpen",
            Self::MediaControlsClose => "mediaControlsClose",
            Self::WallpaperSelectorToggle => "wallpaperSelectorToggle",
            Self::WallpaperSelectorRandom => "wallpaperSelectorRandom",
            Self::SettingsToggle => "settingsToggle",
            Self::ToggleLightDark => "toggleLightDark",
            Self::OverviewWorkspacesToggle => "overviewWorkspacesToggle",
            Self::OverviewWorkspacesClose => "overviewWorkspacesClose",
            Self::OverviewClipboardToggle => "overviewClipboardToggle",
            Self::OverviewEmojiToggle => "overviewEmojiToggle",
            Self::OverviewSymbolsToggle => "overviewSymbolsToggle",
            Self::SearchToggle => "searchToggle",
            Self::SearchToggleRelease => "searchToggleRelease",
            Self::SearchToggleReleaseInterrupt => "searchToggleReleaseInterrupt",
            Self::OverlayToggle => "overlayToggle",
            Self::OskToggle => "oskToggle",
            Self::OskOpen => "oskOpen",
            Self::OskClose => "oskClose",
            Self::RegionScreenshot => "regionScreenshot",
            Self::RegionSearch => "regionSearch",
            Self::RegionOcr => "regionOcr",
            Self::RegionQr => "regionQr",
            Self::RegionRecord => "regionRecord",
            Self::RegionRecordWithSound => "regionRecordWithSound",
            Self::ScreenTranslate => "screenTranslate",
            Self::CheatsheetToggle => "cheatsheetToggle",
            Self::PanelFamilyCycle => "panelFamilyCycle",
        }
    }

    pub fn as_global_name(self) -> String {
        format!("quickshell:{}", self.as_name())
    }

    pub const fn wave(self) -> Wave {
        match self {
            Self::WorkspaceNumber
            | Self::CenteredWallpaperToggle
            | Self::Lock
            | Self::LockFocus
            | Self::OsdVolumeTrigger
            | Self::OsdVolumeHide
            | Self::BrightnessIncrease
            | Self::BrightnessDecrease
            | Self::SessionToggle
            | Self::SessionOpen
            | Self::SessionClose => Wave::Wave1,

            Self::BarToggle
            | Self::BarOpen
            | Self::BarClose
            | Self::SidebarLeftToggle
            | Self::SidebarLeftOpen
            | Self::SidebarLeftClose
            | Self::SidebarLeftToggleDetach
            | Self::SidebarRightToggle
            | Self::SidebarRightOpen
            | Self::SidebarRightClose
            | Self::MediaControlsToggle
            | Self::MediaControlsOpen
            | Self::MediaControlsClose
            | Self::WallpaperSelectorToggle
            | Self::WallpaperSelectorRandom
            | Self::SettingsToggle
            | Self::ToggleLightDark => Wave::Wave2,

            Self::OverviewWorkspacesToggle
            | Self::OverviewWorkspacesClose
            | Self::OverviewClipboardToggle
            | Self::OverviewEmojiToggle
            | Self::OverviewSymbolsToggle
            | Self::SearchToggle
            | Self::SearchToggleRelease
            | Self::SearchToggleReleaseInterrupt
            | Self::OverlayToggle
            | Self::OskToggle
            | Self::OskOpen
            | Self::OskClose
            | Self::RegionScreenshot
            | Self::RegionSearch
            | Self::RegionOcr
            | Self::RegionQr
            | Self::RegionRecord
            | Self::RegionRecordWithSound
            | Self::ScreenTranslate
            | Self::CheatsheetToggle
            | Self::PanelFamilyCycle => Wave::Wave3,
        }
    }

    pub const fn status(self) -> ShortcutStatus {
        match self {
            Self::CheatsheetToggle | Self::ToggleLightDark | Self::PanelFamilyCycle => {
                ShortcutStatus::LegacyUnboundInQml
            }
            _ => ShortcutStatus::Active,
        }
    }

    pub const fn is_legacy_dead_qml_bind(self) -> bool {
        matches!(self.status(), ShortcutStatus::LegacyUnboundInQml)
    }

    pub const fn default_keybind(self) -> Option<&'static str> {
        match self {
            Self::WorkspaceNumber => Some("SUPER_L / SUPER_R"),
            Self::SessionToggle => Some("CTRL + ALT + Delete"),
            Self::BarToggle => Some("SUPER + J"),
            Self::SidebarLeftToggle => Some("SUPER + A / B / O"),
            Self::SidebarLeftToggleDetach => Some("SUPER + ALT + A"),
            Self::SidebarRightToggle => Some("SUPER + N"),
            Self::MediaControlsToggle => Some("SUPER + M"),
            Self::WallpaperSelectorToggle => Some("CTRL + SUPER + T"),
            Self::WallpaperSelectorRandom => Some("CTRL + SUPER + ALT + T"),
            Self::ToggleLightDark => Some("CTRL + SUPER + SHIFT + D"),
            Self::OverviewWorkspacesToggle => Some("SUPER + Tab"),
            Self::OverviewClipboardToggle => Some("SUPER + V"),
            Self::OverviewEmojiToggle => Some("SUPER + Period"),
            Self::OverlayToggle => Some("SUPER + G"),
            Self::OskToggle => Some("SUPER + K"),
            Self::RegionScreenshot => Some("SUPER + SHIFT + S"),
            Self::RegionSearch => Some("SUPER + SHIFT + A"),
            Self::RegionOcr => Some("SUPER + SHIFT + X"),
            Self::RegionRecord => Some("SUPER + SHIFT + R / SUPER + ALT + R"),
            Self::ScreenTranslate => Some("SUPER + SHIFT + T"),
            Self::CheatsheetToggle => Some("SUPER + Slash"),
            Self::PanelFamilyCycle => Some("CTRL + SUPER + P"),
            _ => None,
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::WorkspaceNumber => "Show/hide workspace numbers while holding Super",
            Self::CenteredWallpaperToggle => "Toggle centered wallpaper shape",
            Self::Lock => "Lock session",
            Self::LockFocus => "Refocus lock screen password input",
            Self::OsdVolumeTrigger => "Show volume OSD and restart timeout",
            Self::OsdVolumeHide => "Hide volume OSD",
            Self::BrightnessIncrease => "Increase display brightness",
            Self::BrightnessDecrease => "Decrease display brightness",
            Self::SessionToggle => "Toggle session menu (or Dynamic Island session)",
            Self::SessionOpen => "Open session menu",
            Self::SessionClose => "Close session menu",
            Self::BarToggle => "Toggle bar visibility",
            Self::BarOpen => "Show bar",
            Self::BarClose => "Hide bar",
            Self::SidebarLeftToggle => "Toggle left sidebar",
            Self::SidebarLeftOpen => "Open left sidebar",
            Self::SidebarLeftClose => "Close left sidebar",
            Self::SidebarLeftToggleDetach => "Detach or re-attach left sidebar",
            Self::SidebarRightToggle => "Toggle right sidebar",
            Self::SidebarRightOpen => "Open right sidebar",
            Self::SidebarRightClose => "Close right sidebar",
            Self::MediaControlsToggle => "Toggle media controls",
            Self::MediaControlsOpen => "Open media controls",
            Self::MediaControlsClose => "Close media controls",
            Self::WallpaperSelectorToggle => "Toggle wallpaper selector",
            Self::WallpaperSelectorRandom => "Pick random wallpaper from current folder",
            Self::SettingsToggle => "Toggle settings window",
            Self::ToggleLightDark => "Legacy keybind (no QML handler): toggle light/dark mode",
            Self::OverviewWorkspacesToggle => "Toggle workspace overview",
            Self::OverviewWorkspacesClose => "Close workspace overview",
            Self::OverviewClipboardToggle => "Toggle clipboard search in overview",
            Self::OverviewEmojiToggle => "Toggle emoji search in overview",
            Self::OverviewSymbolsToggle => "Toggle Material Symbols search in overview",
            Self::SearchToggle => "Toggle search",
            Self::SearchToggleRelease => "Toggle search on release",
            Self::SearchToggleReleaseInterrupt => "Interrupt release-toggle search",
            Self::OverlayToggle => "Toggle widget overlay",
            Self::OskToggle => "Toggle on-screen keyboard",
            Self::OskOpen => "Open on-screen keyboard",
            Self::OskClose => "Close on-screen keyboard",
            Self::RegionScreenshot => "Take region screenshot",
            Self::RegionSearch => "Region search (Google Lens)",
            Self::RegionOcr => "Region OCR",
            Self::RegionQr => "Region QR code scan",
            Self::RegionRecord => "Toggle region recording",
            Self::RegionRecordWithSound => "Toggle region recording with sound",
            Self::ScreenTranslate => "Translate selected screen region",
            Self::CheatsheetToggle => "Legacy keybind (no QML handler): toggle cheatsheet",
            Self::PanelFamilyCycle => "Legacy keybind (no QML handler): cycle panel family",
        }
    }
}
