//! Desktop Clock widget family (`CookieClock`, `DigitalClock`, `PixelClock`, `DailyClock`,
//! hands, marks, date indicator, `CookieQuote`, and `StatusRow`).
//!
//! Mirrors `modules/ii/background/widgets/clock/*`.

/// Active clock style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockStyle {
    Cookie,
    Digital,
    Daily,
    Pixel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialNumberStyle {
    Dots,
    Numbers,
    Full,
    Hide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HourHandStyle {
    Fill,
    Hollow,
    Classic,
    Hide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MinuteHandStyle {
    Bold,
    Medium,
    Thin,
    Classic,
    Hide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecondHandStyle {
    Line,
    Dot,
    Classic,
    Hide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateIndicatorStyle {
    Bubble,
    Rect,
    Border,
    Hide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DailyVariant {
    Badge,
    Morning,
    Script,
    Bold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelOrientation {
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HorizontalAlign {
    Left,
    Center,
    Right,
}

/// Resolved CookieClock AI styling preset from `CookieClock.qml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CookieAiPreset {
    pub sides: u8,
    pub dial: DialNumberStyle,
    pub hour_hand: HourHandStyle,
    pub minute_hand: MinuteHandStyle,
    pub second_hand: SecondHandStyle,
    pub date: DateIndicatorStyle,
}

/// Maps generated wallpaper category to exact `CookieClock.qml` preset.
pub fn cookie_preset_for_category(category: &str) -> Option<CookieAiPreset> {
    match category.trim().to_ascii_lowercase().as_str() {
        "abstract" => Some(CookieAiPreset {
            sides: 9,
            dial: DialNumberStyle::Hide,
            hour_hand: HourHandStyle::Fill,
            minute_hand: MinuteHandStyle::Medium,
            second_hand: SecondHandStyle::Dot,
            date: DateIndicatorStyle::Bubble,
        }),
        "anime" => Some(CookieAiPreset {
            sides: 7,
            dial: DialNumberStyle::Hide,
            hour_hand: HourHandStyle::Fill,
            minute_hand: MinuteHandStyle::Bold,
            second_hand: SecondHandStyle::Dot,
            date: DateIndicatorStyle::Bubble,
        }),
        "city" | "space" => Some(CookieAiPreset {
            sides: 23,
            dial: DialNumberStyle::Full,
            hour_hand: HourHandStyle::Hollow,
            minute_hand: MinuteHandStyle::Thin,
            second_hand: SecondHandStyle::Classic,
            date: DateIndicatorStyle::Bubble,
        }),
        "minimalist" => Some(CookieAiPreset {
            sides: 6,
            dial: DialNumberStyle::Hide,
            hour_hand: HourHandStyle::Fill,
            minute_hand: MinuteHandStyle::Bold,
            second_hand: SecondHandStyle::Dot,
            date: DateIndicatorStyle::Hide,
        }),
        "landscape" => Some(CookieAiPreset {
            sides: 14,
            dial: DialNumberStyle::Full,
            hour_hand: HourHandStyle::Hollow,
            minute_hand: MinuteHandStyle::Medium,
            second_hand: SecondHandStyle::Classic,
            date: DateIndicatorStyle::Bubble,
        }),
        "plants" => Some(CookieAiPreset {
            sides: 9,
            dial: DialNumberStyle::Dots,
            hour_hand: HourHandStyle::Fill,
            minute_hand: MinuteHandStyle::Bold,
            second_hand: SecondHandStyle::Dot,
            date: DateIndicatorStyle::Border,
        }),
        "person" => Some(CookieAiPreset {
            sides: 14,
            dial: DialNumberStyle::Full,
            hour_hand: HourHandStyle::Classic,
            minute_hand: MinuteHandStyle::Classic,
            second_hand: SecondHandStyle::Classic,
            date: DateIndicatorStyle::Rect,
        }),
        _ => None,
    }
}

/// Clock hand angles in degrees clockwise from 12 o'clock.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClockHandAngles {
    pub hour_deg: f32,
    pub minute_deg: f32,
    pub second_deg: f32,
}

pub fn hand_angles(hour24: u8, minute: u8, second: u8) -> ClockHandAngles {
    let h = (hour24 % 12) as f32;
    let m = (minute % 60) as f32;
    let s = (second % 60) as f32;
    ClockHandAngles {
        hour_deg: (h + m / 60.0) * 30.0,
        minute_deg: (m + s / 60.0) * 6.0,
        second_deg: s * 6.0,
    }
}

/// `CookieClock` settings (`230x230`).
#[derive(Debug, Clone, PartialEq)]
pub struct CookieClockConfig {
    pub size_px: f32,
    pub use_sine_cookie: bool,
    pub sides: u8,
    pub constantly_rotate: bool,
    pub dial_style: DialNumberStyle,
    pub hour_marks: bool,
    pub time_indicators: bool,
    pub hour_hand: HourHandStyle,
    pub minute_hand: MinuteHandStyle,
    pub second_hand: SecondHandStyle,
    pub second_precision: bool,
    pub date_style: DateIndicatorStyle,
    pub ai_styling: bool,
}

impl Default for CookieClockConfig {
    fn default() -> Self {
        Self {
            size_px: 230.0,
            use_sine_cookie: false,
            sides: 24,
            constantly_rotate: false,
            dial_style: DialNumberStyle::Full,
            hour_marks: false,
            time_indicators: true,
            hour_hand: HourHandStyle::Fill,
            minute_hand: MinuteHandStyle::Medium,
            second_hand: SecondHandStyle::Line,
            second_precision: true,
            date_style: DateIndicatorStyle::Bubble,
            ai_styling: false,
        }
    }
}

/// `DigitalClock` variable font configuration.
#[derive(Debug, Clone, PartialEq)]
pub struct DigitalClockConfig {
    pub vertical: bool,
    pub adaptive_alignment: bool,
    pub show_date: bool,
    pub font_family: String,
    pub font_size: f32,
    pub font_weight: u16,
    pub font_width: u16,
    pub font_roundness: f32,
}

impl Default for DigitalClockConfig {
    fn default() -> Self {
        Self {
            vertical: false,
            adaptive_alignment: true,
            show_date: true,
            font_family: "Google Sans Flex".to_string(),
            font_size: 90.0,
            font_weight: 350,
            font_width: 100,
            font_roundness: 0.0,
        }
    }
}

/// Greeting string matching `DailyClock.qml`.
pub const fn daily_greeting(hour24: u8) -> &'static str {
    if hour24 < 6 {
        "Good night"
    } else if hour24 < 12 {
        "Good morning"
    } else if hour24 < 19 {
        "Good afternoon"
    } else {
        "Good evening"
    }
}

/// Complete desktop Clock widget state.
#[derive(Debug, Clone)]
pub struct ClockWidgetState {
    pub style: ClockStyle,
    pub style_locked: ClockStyle,
    pub show_only_when_locked: bool,
    pub lock_center_clock: bool,
    pub lock_show_locked_text: bool,
    pub wallpaper_safety_triggered: bool,
    pub quote_enable: bool,
    pub quote_text: String,
    pub cookie: CookieClockConfig,
    pub digital: DigitalClockConfig,
    pub daily_variant: DailyVariant,
    pub pixel_orientation: PixelOrientation,
}

impl Default for ClockWidgetState {
    fn default() -> Self {
        Self {
            style: ClockStyle::Cookie,
            style_locked: ClockStyle::Cookie,
            show_only_when_locked: false,
            lock_center_clock: true,
            lock_show_locked_text: true,
            wallpaper_safety_triggered: false,
            quote_enable: false,
            quote_text: String::new(),
            cookie: CookieClockConfig::default(),
            digital: DigitalClockConfig::default(),
            daily_variant: DailyVariant::Badge,
            pixel_orientation: PixelOrientation::Vertical,
        }
    }
}

impl ClockWidgetState {
    pub const fn active_style(&self, screen_locked: bool) -> ClockStyle {
        if screen_locked {
            self.style_locked
        } else {
            self.style
        }
    }

    pub const fn force_center(&self, screen_locked: bool) -> bool {
        screen_locked && self.lock_center_clock
    }

    pub fn should_show(&self, screen_locked: bool) -> bool {
        !self.show_only_when_locked || screen_locked
    }

    pub fn show_quote(&self, screen_locked: bool) -> bool {
        let style = self.active_style(screen_locked);
        self.quote_enable
            && matches!(style, ClockStyle::Cookie | ClockStyle::Pixel)
            && !self.quote_text.is_empty()
            && self.should_show(screen_locked)
    }

    pub fn apply_ai_category(&mut self, category: &str) -> bool {
        if !self.cookie.ai_styling {
            return false;
        }
        if let Some(p) = cookie_preset_for_category(category) {
            self.cookie.sides = p.sides;
            self.cookie.dial_style = p.dial;
            self.cookie.hour_hand = p.hour_hand;
            self.cookie.minute_hand = p.minute_hand;
            self.cookie.second_hand = p.second_hand;
            self.cookie.date_style = p.date;
            true
        } else {
            false
        }
    }

    /// Adaptive digital alignment matching `ClockWidget.qml`.
    pub fn digital_alignment(&self, x: f32, screen_w: f32, screen_locked: bool) -> HorizontalAlign {
        if !self.digital.adaptive_alignment || self.force_center(screen_locked) || self.digital.vertical {
            return HorizontalAlign::Center;
        }
        if x < screen_w / 3.0 {
            HorizontalAlign::Left
        } else if x > screen_w * 2.0 / 3.0 {
            HorizontalAlign::Right
        } else {
            HorizontalAlign::Center
        }
    }

    /// Nominal widget dimensions for the active clock style.
    pub const fn preferred_size(&self, screen_locked: bool) -> (f32, f32) {
        match self.active_style(screen_locked) {
            ClockStyle::Cookie => (self.cookie.size_px, self.cookie.size_px),
            ClockStyle::Pixel => match self.pixel_orientation {
                PixelOrientation::Vertical => (276.0, 264.0),
                PixelOrientation::Horizontal => (420.0, 150.0),
            },
            ClockStyle::Digital => {
                if self.digital.vertical {
                    (220.0, 240.0)
                } else {
                    (360.0, 140.0)
                }
            }
            ClockStyle::Daily => (320.0, 340.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_presets_and_hand_angles() {
        let mut st = ClockWidgetState::default();
        st.cookie.ai_styling = true;
        assert!(st.apply_ai_category("space"));
        assert_eq!(st.cookie.sides, 23);
        assert_eq!(st.cookie.hour_hand, HourHandStyle::Hollow);

        let ang = hand_angles(3, 30, 15);
        assert!((ang.hour_deg - 105.0).abs() < 0.01);
        assert!((ang.minute_deg - 181.5).abs() < 0.01);
        assert!((ang.second_deg - 90.0).abs() < 0.01);

        assert_eq!(daily_greeting(4), "Good night");
        assert_eq!(daily_greeting(9), "Good morning");
        assert_eq!(daily_greeting(15), "Good afternoon");
        assert_eq!(daily_greeting(21), "Good evening");
    }

    #[test]
    fn pixel_sizes_and_digital_adaptive_align() {
        let mut st = ClockWidgetState::default();
        st.style = ClockStyle::Pixel;
        st.pixel_orientation = PixelOrientation::Horizontal;
        assert_eq!(st.preferred_size(false), (420.0, 150.0));
        st.pixel_orientation = PixelOrientation::Vertical;
        assert_eq!(st.preferred_size(false), (276.0, 264.0));

        assert_eq!(st.digital_alignment(100.0, 1920.0, false), HorizontalAlign::Left);
        assert_eq!(st.digital_alignment(960.0, 1920.0, false), HorizontalAlign::Center);
        assert_eq!(st.digital_alignment(1600.0, 1920.0, false), HorizontalAlign::Right);
        assert_eq!(st.digital_alignment(100.0, 1920.0, true), HorizontalAlign::Center);
    }
}
