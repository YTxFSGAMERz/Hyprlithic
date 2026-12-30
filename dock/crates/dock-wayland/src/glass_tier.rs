use std::process::Command;

/// Runtime glass compositing tier exposed via `ctl status` and `--smoke-test`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlassTier {
    /// Tier 1: Compositor plugin (`hyprlithic-glass` or `hyprglass`) loaded in Hyprland.
    Tier1Compositor,
    /// Tier 2: Native Wayland blur region via `ext-background-effect-v1`.
    Tier2NativeBlur,
    /// Tier 3: Opaque high-legibility surface (`reduce_transparency` or no blur available).
    Tier3Solid,
}

impl GlassTier {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Tier1Compositor => "tier1-compositor",
            Self::Tier2NativeBlur => "tier2-native-blur",
            Self::Tier3Solid => "tier3-solid",
        }
    }

    pub fn resolve(reduce_transparency: bool, has_bg_effect: bool, plugins_output: &str) -> Self {
        if reduce_transparency {
            return Self::Tier3Solid;
        }
        let lower = plugins_output.to_ascii_lowercase();
        if lower.contains("hyprlithic-glass") || lower.contains("hyprglass") {
            return Self::Tier1Compositor;
        }
        if has_bg_effect {
            Self::Tier2NativeBlur
        } else {
            Self::Tier3Solid
        }
    }

    pub fn detect(reduce_transparency: bool, has_bg_effect: bool) -> Self {
        if reduce_transparency {
            return Self::Tier3Solid;
        }
        let output = Command::new("hyprctl")
            .args(["plugins", "list"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default();
        Self::resolve(false, has_bg_effect, &output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_all_three_glass_tiers() {
        assert_eq!(
            GlassTier::resolve(true, true, "Plugin hyprlithic-glass"),
            GlassTier::Tier3Solid
        );
        assert_eq!(
            GlassTier::resolve(false, true, "Plugin hyprlithic-glass by Farhan"),
            GlassTier::Tier1Compositor
        );
        assert_eq!(
            GlassTier::resolve(false, false, "Plugin hyprglass by community"),
            GlassTier::Tier1Compositor
        );
        assert_eq!(
            GlassTier::resolve(false, true, "no plugins loaded"),
            GlassTier::Tier2NativeBlur
        );
        assert_eq!(
            GlassTier::resolve(false, false, "no plugins loaded"),
            GlassTier::Tier3Solid
        );
    }
}
