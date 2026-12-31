//! Font family tokens, variable axes, pixel sizes, and bundled font asset discovery.

use hyprlithic_config::AppearanceFontsConfig;
use std::env;
use std::path::{Path, PathBuf};

pub const ICON_MATERIAL_FAMILY: &str = "Material Symbols Lite";

pub const HANDWRITING_FAMILIES: &[(&str, &str)] = &[
    ("Caveat", "Caveat.ttf"),
    ("Dancing Script", "DancingScript.ttf"),
    ("Pacifico", "Pacifico.ttf"),
    ("Indie Flower", "IndieFlower.ttf"),
    ("Great Vibes", "GreatVibes.ttf"),
    ("Permanent Marker", "PermanentMarker.ttf"),
    ("Patrick Hand", "PatrickHand.ttf"),
    ("Kalam", "Kalam.ttf"),
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontPixelSizes {
    pub smallest: f64,
    pub smaller: f64,
    pub smallie: f64,
    pub small: f64,
    pub normal: f64,
    pub large: f64,
    pub larger: f64,
    pub huge: f64,
    pub hugeass: f64,
    pub title: f64,
}

impl Default for FontPixelSizes {
    fn default() -> Self {
        Self {
            smallest: 10.0,
            smaller: 12.0,
            smallie: 13.0,
            small: 15.0,
            normal: 16.0,
            large: 17.0,
            larger: 19.0,
            huge: 22.0,
            hugeass: 23.0,
            title: 22.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FontVariableAxes {
    pub main_wght: f64,
    pub main_wdth: f64,
    pub numbers_wght: f64,
    pub title_wght: f64,
}

impl Default for FontVariableAxes {
    fn default() -> Self {
        Self {
            main_wght: 450.0,
            main_wdth: 100.0,
            numbers_wght: 450.0,
            title_wght: 550.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FontTokens {
    pub main: String,
    pub numbers: String,
    pub title: String,
    pub icon_nerd: String,
    pub icon_material: String,
    pub monospace: String,
    pub reading: String,
    pub expressive: String,
    pub variable_axes: FontVariableAxes,
    pub pixel_size: FontPixelSizes,
}

impl FontTokens {
    pub fn from_config(cfg: &AppearanceFontsConfig) -> Self {
        Self {
            main: cfg.main.clone(),
            numbers: cfg.numbers.clone(),
            title: cfg.title.clone(),
            icon_nerd: cfg.icon_nerd.clone(),
            icon_material: ICON_MATERIAL_FAMILY.to_string(),
            monospace: cfg.monospace.clone(),
            reading: cfg.reading.clone(),
            expressive: cfg.expressive.clone(),
            variable_axes: FontVariableAxes::default(),
            pixel_size: FontPixelSizes::default(),
        }
    }
}

/// Discovers bundled `MaterialSymbols*.ttf` and handwriting TTF font files.
#[derive(Debug, Clone)]
pub struct FontsLoader {
    pub asset_dir: Option<PathBuf>,
    pub icon_material_path: Option<PathBuf>,
    pub icon_material_rounded_path: Option<PathBuf>,
    pub handwriting_paths: Vec<(String, PathBuf)>,
}

impl FontsLoader {
    pub fn discover() -> Self {
        let mut candidates = Vec::new();
        if let Ok(explicit) = env::var("HYPRLITHIC_ASSETS_DIR")
            && !explicit.is_empty()
        {
            candidates.push(PathBuf::from(explicit).join("fonts"));
        }
        if let Ok(home) = env::var("HOME") {
            candidates.push(PathBuf::from(&home).join(".config/quickshell/hyprlithic/assets/fonts"));
            candidates.push(PathBuf::from(&home).join(".local/share/hyprlithic/assets/fonts"));
        }
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        candidates.push(manifest.join("../../../config/quickshell/hyprlithic/assets/fonts"));

        for dir in candidates {
            if dir.is_dir() {
                return Self::from_dir(&dir);
            }
        }
        Self {
            asset_dir: None,
            icon_material_path: None,
            icon_material_rounded_path: None,
            handwriting_paths: Vec::new(),
        }
    }

    pub fn from_dir(dir: &Path) -> Self {
        let lite = dir.join("MaterialSymbolsLite.ttf");
        let rounded = dir.join("MaterialSymbolsRounded.ttf");
        let hw_dir = dir.join("handwriting");
        let mut handwriting_paths = Vec::new();
        for &(family, file) in HANDWRITING_FAMILIES {
            let p = hw_dir.join(file);
            if p.is_file() {
                handwriting_paths.push((family.to_string(), p));
            }
        }
        Self {
            asset_dir: Some(dir.to_path_buf()),
            icon_material_path: lite.is_file().then_some(lite),
            icon_material_rounded_path: rounded.is_file().then_some(rounded),
            handwriting_paths,
        }
    }

    pub fn handwriting_families(&self) -> Vec<&'static str> {
        HANDWRITING_FAMILIES.iter().map(|(f, _)| *f).collect()
    }
}
