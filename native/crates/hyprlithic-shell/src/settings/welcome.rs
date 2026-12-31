//! `FirstRunExperience` and welcome onboarding wizard.
//!
//! Mirrors `services/FirstRunExperience.qml` and `welcome.qml`.

use super::{ConfigValue, DrawNode, SettingsAction};
use super::pages_desktop::{BarCornerStyle, BarPosition, GlassParams};

pub const FIRST_RUN_FILE_CONTENT: &str =
    "This file is just here to confirm you've been greeted :>";
pub const FIRST_RUN_NOTIF_SUMMARY: &str = "Welcome!";
pub const FIRST_RUN_NOTIF_BODY: &str = "Hit Super+/ for a list of keybinds";

/// Onboarding wizard steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum WelcomeStep {
    Language = 0,
    Bar = 1,
    ThemeAndWallpaper = 2,
    Policies = 3,
    Finish = 4,
}

impl WelcomeStep {
    pub const ALL: [Self; 5] = [
        Self::Language,
        Self::Bar,
        Self::ThemeAndWallpaper,
        Self::Policies,
        Self::Finish,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Language => "Language",
            Self::Bar => "Bar",
            Self::ThemeAndWallpaper => "Style & Wallpaper",
            Self::Policies => "Policies",
            Self::Finish => "Ready",
        }
    }

    pub const fn from_index(idx: usize) -> Self {
        match idx {
            0 => Self::Language,
            1 => Self::Bar,
            2 => Self::ThemeAndWallpaper,
            3 => Self::Policies,
            _ => Self::Finish,
        }
    }
}

/// Theme preset offered during onboarding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemePreset {
    Dark,
    Light,
    GlassDark,
    GlassLight,
}

impl ThemePreset {
    pub const fn is_dark(self) -> bool {
        matches!(self, Self::Dark | Self::GlassDark)
    }

    pub const fn uses_glass(self) -> bool {
        matches!(self, Self::GlassDark | Self::GlassLight)
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::GlassDark => "glass_dark",
            Self::GlassLight => "glass_light",
        }
    }
}

/// Bar preset offered during onboarding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarPreset {
    TopHug,
    BottomFloat,
    TopM3,
    LeftPanel,
    TopSplitHug,
}

impl BarPreset {
    pub const fn position(self) -> BarPosition {
        match self {
            Self::BottomFloat => BarPosition::Bottom,
            Self::LeftPanel => BarPosition::Left,
            Self::TopHug | Self::TopM3 | Self::TopSplitHug => BarPosition::Top,
        }
    }

    pub const fn corner_style(self) -> BarCornerStyle {
        match self {
            Self::TopHug => BarCornerStyle::Hug,
            Self::BottomFloat => BarCornerStyle::Float,
            Self::TopM3 => BarCornerStyle::M3,
            Self::LeftPanel => BarCornerStyle::Panel,
            Self::TopSplitHug => BarCornerStyle::SplitHug,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TopHug => "top_hug",
            Self::BottomFloat => "bottom_float",
            Self::TopM3 => "top_m3",
            Self::LeftPanel => "left_panel",
            Self::TopSplitHug => "top_split_hug",
        }
    }
}

/// Liquid Glass preset offered during onboarding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlassPreset {
    Off,
    Subtle,
    Liquid,
    Frosted,
}

impl GlassPreset {
    pub fn to_params(self) -> GlassParams {
        match self {
            Self::Off => GlassParams {
                enable: false,
                ..GlassParams::default()
            },
            Self::Subtle => GlassParams {
                enable: true,
                tint_strength: 0.06,
                rim_width: 10.0,
                pull: 14.0,
                split: 0.03,
                haze: 1.0,
                vividness: 1.15,
                sheen: 0.4,
                tint: "transparent".to_string(),
            },
            Self::Liquid => GlassParams::default(),
            Self::Frosted => GlassParams {
                enable: true,
                tint_strength: 0.18,
                rim_width: 20.0,
                pull: 24.0,
                split: 0.05,
                haze: 8.0,
                vividness: 1.2,
                sheen: 0.55,
                tint: "transparent".to_string(),
            },
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Subtle => "subtle",
            Self::Liquid => "liquid",
            Self::Frosted => "frosted",
        }
    }
}

/// Policy enum for `policies.weeb` (0: No, 1: Yes, 2: Closet).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i64)]
pub enum WeebPolicy {
    No = 0,
    Yes = 1,
    Closet = 2,
}

/// Policy enum for `policies.ai` (0: No, 1: Yes, 2: Local only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i64)]
pub enum AiPolicy {
    No = 0,
    Yes = 1,
    LocalOnly = 2,
}

/// State of `services/FirstRunExperience.qml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstRunExperience {
    pub first_run_file_path: String,
    pub first_run_file_content: String,
    pub default_wallpaper_path: String,
    pub completed: bool,
    pub show_next_time: bool,
}

impl Default for FirstRunExperience {
    fn default() -> Self {
        Self {
            first_run_file_path: "~/.local/state/hyprlithic/user/first_run.txt".to_string(),
            first_run_file_content: FIRST_RUN_FILE_CONTENT.to_string(),
            default_wallpaper_path: "assets/images/default_wallpaper.png".to_string(),
            completed: false,
            show_next_time: false,
        }
    }
}

/// Complete welcome onboarding wizard state machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WelcomeState {
    pub open: bool,
    pub step: WelcomeStep,
    pub language: String,
    pub locale_input: String,
    pub theme_preset: ThemePreset,
    pub bar_preset: BarPreset,
    pub glass_preset: GlassPreset,
    pub weeb_policy: WeebPolicy,
    pub ai_policy: AiPolicy,
    pub first_run: FirstRunExperience,
}

impl Default for WelcomeState {
    fn default() -> Self {
        Self {
            open: false,
            step: WelcomeStep::Language,
            language: "auto".to_string(),
            locale_input: "en_US".to_string(),
            theme_preset: ThemePreset::GlassDark,
            bar_preset: BarPreset::TopHug,
            glass_preset: GlassPreset::Liquid,
            weeb_policy: WeebPolicy::No,
            ai_policy: AiPolicy::Yes,
            first_run: FirstRunExperience::default(),
        }
    }
}

impl WelcomeState {
    pub fn open(&mut self) {
        self.open = true;
        self.step = WelcomeStep::Language;
    }

    pub fn can_go_back(&self) -> bool {
        self.step.index() > 0
    }

    pub fn can_go_next(&self) -> bool {
        self.step.index() + 1 < WelcomeStep::ALL.len()
    }

    pub fn next_step(&mut self) -> bool {
        if !self.can_go_next() {
            return false;
        }
        self.step = WelcomeStep::from_index(self.step.index() + 1);
        true
    }

    pub fn prev_step(&mut self) -> bool {
        if !self.can_go_back() {
            return false;
        }
        self.step = WelcomeStep::from_index(self.step.index() - 1);
        true
    }

    pub fn go_to_step(&mut self, step: WelcomeStep) {
        self.step = step;
    }

    pub fn select_theme_preset(&mut self, preset: ThemePreset) -> Vec<SettingsAction> {
        self.theme_preset = preset;
        let mut actions = vec![SettingsAction::SetThemeMode {
            dark: preset.is_dark(),
        }];
        if !preset.uses_glass() {
            self.glass_preset = GlassPreset::Off;
            actions.push(SettingsAction::SetConfig {
                path: "background.widgets.glass.enable".to_string(),
                value: ConfigValue::Bool(false),
            });
        } else if self.glass_preset == GlassPreset::Off {
            self.glass_preset = GlassPreset::Liquid;
            actions.push(SettingsAction::SetConfig {
                path: "background.widgets.glass.enable".to_string(),
                value: ConfigValue::Bool(true),
            });
        }
        actions
    }

    pub fn select_bar_preset(&mut self, preset: BarPreset) -> Vec<SettingsAction> {
        self.bar_preset = preset;
        let (bottom, vertical) = preset.position().to_flags();
        vec![
            SettingsAction::SetConfig {
                path: "bar.bottom".to_string(),
                value: ConfigValue::Bool(bottom),
            },
            SettingsAction::SetConfig {
                path: "bar.vertical".to_string(),
                value: ConfigValue::Bool(vertical),
            },
            SettingsAction::SetConfig {
                path: "bar.cornerStyle".to_string(),
                value: ConfigValue::Int(preset.corner_style() as i64),
            },
        ]
    }

    pub fn select_glass_preset(&mut self, preset: GlassPreset) -> Vec<SettingsAction> {
        self.glass_preset = preset;
        let p = preset.to_params();
        vec![
            SettingsAction::SetConfig {
                path: "background.widgets.glass.enable".to_string(),
                value: ConfigValue::Bool(p.enable),
            },
            SettingsAction::SetConfig {
                path: "background.widgets.glass.tintStrength".to_string(),
                value: ConfigValue::Float(p.tint_strength as f64),
            },
            SettingsAction::SetConfig {
                path: "background.widgets.glass.rimWidth".to_string(),
                value: ConfigValue::Float(p.rim_width as f64),
            },
            SettingsAction::SetConfig {
                path: "background.widgets.glass.pull".to_string(),
                value: ConfigValue::Float(p.pull as f64),
            },
            SettingsAction::SetConfig {
                path: "background.widgets.glass.haze".to_string(),
                value: ConfigValue::Float(p.haze as f64),
            },
        ]
    }

    pub fn complete(&mut self) -> Vec<SettingsAction> {
        self.first_run.completed = true;
        self.open = false;
        let mut actions = vec![
            SettingsAction::SetConfig {
                path: "language.ui".to_string(),
                value: ConfigValue::Str(self.language.clone()),
            },
            SettingsAction::SetConfig {
                path: "policies.weeb".to_string(),
                value: ConfigValue::Int(self.weeb_policy as i64),
            },
            SettingsAction::SetConfig {
                path: "policies.ai".to_string(),
                value: ConfigValue::Int(self.ai_policy as i64),
            },
        ];
        actions.extend(self.select_theme_preset(self.theme_preset));
        actions.extend(self.select_bar_preset(self.bar_preset));
        actions.extend(self.select_glass_preset(self.glass_preset));
        actions.push(SettingsAction::CompleteWelcome {
            show_next_time: self.first_run.show_next_time,
        });
        actions
    }

    pub fn build_view(&self) -> Vec<DrawNode> {
        let mut nodes = vec![DrawNode::ProgressStep {
            current: self.step.index(),
            total: WelcomeStep::ALL.len(),
            label: self.step.title().to_string(),
        }];

        match self.step {
            WelcomeStep::Language => {
                nodes.push(DrawNode::Section {
                    title: "Language".to_string(),
                    icon: "language".to_string(),
                });
                nodes.push(DrawNode::Select {
                    label: "Select language".to_string(),
                    config_path: "language.ui".to_string(),
                    selected: self.language.clone(),
                    options: vec!["auto".to_string(), "en_US".to_string(), "fr_FR".to_string(), "de_DE".to_string(), "zh_CN".to_string()],
                });
                nodes.push(DrawNode::Button {
                    label: "Generate translation with Gemini".to_string(),
                    icon: "auto_awesome".to_string(),
                    action: SettingsAction::GenerateTranslation {
                        locale: self.locale_input.clone(),
                    },
                });
            }
            WelcomeStep::Bar => {
                nodes.push(DrawNode::Section {
                    title: "Bar Preset".to_string(),
                    icon: "screenshot_monitor".to_string(),
                });
                nodes.push(DrawNode::Select {
                    label: "Bar layout preset".to_string(),
                    config_path: "bar.cornerStyle".to_string(),
                    selected: self.bar_preset.as_str().to_string(),
                    options: vec![
                        "top_hug".to_string(),
                        "bottom_float".to_string(),
                        "top_m3".to_string(),
                        "left_panel".to_string(),
                        "top_split_hug".to_string(),
                    ],
                });
            }
            WelcomeStep::ThemeAndWallpaper => {
                nodes.push(DrawNode::Section {
                    title: "Style & Glass".to_string(),
                    icon: "format_paint".to_string(),
                });
                nodes.push(DrawNode::Select {
                    label: "Theme preset".to_string(),
                    config_path: "appearance.themeMode".to_string(),
                    selected: self.theme_preset.as_str().to_string(),
                    options: vec![
                        "dark".to_string(),
                        "light".to_string(),
                        "glass_dark".to_string(),
                        "glass_light".to_string(),
                    ],
                });
                nodes.push(DrawNode::Select {
                    label: "Glass preset".to_string(),
                    config_path: "background.widgets.glass.enable".to_string(),
                    selected: self.glass_preset.as_str().to_string(),
                    options: vec![
                        "off".to_string(),
                        "subtle".to_string(),
                        "liquid".to_string(),
                        "frosted".to_string(),
                    ],
                });
                nodes.push(DrawNode::Button {
                    label: "Choose wallpaper".to_string(),
                    icon: "wallpaper".to_string(),
                    action: SettingsAction::PickWallpaper,
                });
            }
            WelcomeStep::Policies => {
                nodes.push(DrawNode::Section {
                    title: "Policies".to_string(),
                    icon: "rule".to_string(),
                });
                nodes.push(DrawNode::Select {
                    label: "Weeb".to_string(),
                    config_path: "policies.weeb".to_string(),
                    selected: (self.weeb_policy as i64).to_string(),
                    options: vec!["0".to_string(), "1".to_string(), "2".to_string()],
                });
                nodes.push(DrawNode::Select {
                    label: "AI".to_string(),
                    config_path: "policies.ai".to_string(),
                    selected: (self.ai_policy as i64).to_string(),
                    options: vec!["0".to_string(), "1".to_string(), "2".to_string()],
                });
            }
            WelcomeStep::Finish => {
                nodes.push(DrawNode::Section {
                    title: "All set!".to_string(),
                    icon: "check_circle".to_string(),
                });
                nodes.push(DrawNode::Toggle {
                    label: "Show next time".to_string(),
                    config_path: "firstRun.showNextTime".to_string(),
                    value: self.first_run.show_next_time,
                });
                nodes.push(DrawNode::Button {
                    label: "Keybinds (Super+/)".to_string(),
                    icon: "keyboard_alt".to_string(),
                    action: SettingsAction::OpenCheatsheet,
                });
                nodes.push(DrawNode::Button {
                    label: "Finish".to_string(),
                    icon: "done".to_string(),
                    action: SettingsAction::CompleteWelcome {
                        show_next_time: self.first_run.show_next_time,
                    },
                });
            }
        }
        nodes
    }
}
