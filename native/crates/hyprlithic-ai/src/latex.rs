//! LaTeX expression render request builder (MicroTeX CLI parity with `LatexRenderer.qml`)
//! plus deterministic Unicode math fallback when MicroTeX is unavailable.

use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq)]
pub struct LatexRenderConfig {
    pub microtex_binary_dir: String,
    pub microtex_binary_name: String,
    pub output_dir: String,
    pub text_size_px: u32,
    pub padding_px: u32,
    pub foreground_hex: String,
    pub max_width_ratio: f32,
}

impl Default for LatexRenderConfig {
    fn default() -> Self {
        Self {
            microtex_binary_dir: "/opt/MicroTeX".to_string(),
            microtex_binary_name: "LaTeX".to_string(),
            output_dir: "/tmp/hyprlithic/latex".to_string(),
            text_size_px: 14,
            padding_px: 4,
            foreground_hex: "#ffffff".to_string(),
            max_width_ratio: 0.85,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LatexRenderRequest {
    pub hash: String,
    pub expression: String,
    pub output_path: String,
    pub binary_path: String,
    pub args: Vec<String>,
    pub fallback_text: String,
    pub is_new: bool,
}

#[derive(Debug, Clone, Default)]
pub struct LatexRendererState {
    pub config: LatexRenderConfig,
    processed_hashes: BTreeSet<String>,
    rendered_paths: BTreeMap<String, String>,
    expressions: BTreeMap<String, String>,
}

impl LatexRendererState {
    pub fn new(config: LatexRenderConfig) -> Self {
        Self {
            config,
            ..Default::default()
        }
    }

    pub fn request_render(&mut self, expression: &str) -> LatexRenderRequest {
        let hash = fnv1a_64_hex(expression);
        let output_path = format!(
            "{}/{hash}.svg",
            self.config.output_dir.trim_end_matches('/')
        );
        let binary_path = format!(
            "{}/{}",
            self.config.microtex_binary_dir.trim_end_matches('/'),
            self.config.microtex_binary_name
        );
        let is_new = self.processed_hashes.insert(hash.clone());
        if is_new {
            self.expressions.insert(hash.clone(), expression.to_string());
        }
        let args = vec![
            "-headless".to_string(),
            format!("-input={}", escape_latex_backslashes(expression)),
            format!("-output={output_path}"),
            format!("-textsize={}", self.config.text_size_px),
            format!("-padding={}", self.config.padding_px),
            format!("-foreground={}", self.config.foreground_hex),
            format!("-maxwidth={:.2}", self.config.max_width_ratio),
        ];
        LatexRenderRequest {
            hash,
            expression: expression.to_string(),
            output_path,
            binary_path,
            args,
            fallback_text: fallback_unicode_math(expression),
            is_new,
        }
    }

    pub fn mark_rendered(&mut self, hash: impl Into<String>, path: impl Into<String>) {
        self.rendered_paths.insert(hash.into(), path.into());
    }

    pub fn rendered_path(&self, hash: &str) -> Option<&str> {
        self.rendered_paths.get(hash).map(String::as_str)
    }

    pub fn is_processed(&self, hash: &str) -> bool {
        self.processed_hashes.contains(hash)
    }
}

pub fn fnv1a_64_hex(input: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in input.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn escape_latex_backslashes(s: &str) -> String {
    s.replace('\\', "\\\\")
}

pub fn fallback_unicode_math(expr: &str) -> String {
    let mut s = expr.trim().to_string();
    while let Some(pos) = s.find("\\frac{") {
        let num_start = pos + 6;
        let Some(num_end) = find_matching_brace(&s, num_start - 1) else {
            break;
        };
        let after_num = num_end + 1;
        if s.as_bytes().get(after_num) != Some(&b'{') {
            break;
        }
        let Some(den_end) = find_matching_brace(&s, after_num) else {
            break;
        };
        let num = &s[num_start..num_end];
        let den = &s[after_num + 1..den_end];
        let repl = format!("({num})/({den})");
        s.replace_range(pos..=den_end, &repl);
    }
    while let Some(pos) = s.find("\\sqrt{") {
        let inner_start = pos + 6;
        let Some(inner_end) = find_matching_brace(&s, inner_start - 1) else {
            break;
        };
        let inner = &s[inner_start..inner_end];
        let repl = format!("√({inner})");
        s.replace_range(pos..=inner_end, &repl);
    }
    let replacements = [
        ("\\alpha", "α"),
        ("\\beta", "β"),
        ("\\gamma", "γ"),
        ("\\delta", "δ"),
        ("\\epsilon", "ε"),
        ("\\theta", "θ"),
        ("\\lambda", "λ"),
        ("\\mu", "μ"),
        ("\\pi", "π"),
        ("\\sigma", "σ"),
        ("\\omega", "ω"),
        ("\\Delta", "Δ"),
        ("\\Sigma", "Σ"),
        ("\\Omega", "Ω"),
        ("\\infty", "∞"),
        ("\\sum", "∑"),
        ("\\prod", "∏"),
        ("\\int", "∫"),
        ("\\partial", "∂"),
        ("\\nabla", "∇"),
        ("\\leq", "≤"),
        ("\\geq", "≥"),
        ("\\neq", "≠"),
        ("\\approx", "≈"),
        ("\\equiv", "≡"),
        ("\\times", "×"),
        ("\\cdot", "·"),
        ("\\div", "÷"),
        ("\\pm", "±"),
        ("\\rightarrow", "→"),
        ("\\leftarrow", "←"),
        ("\\Rightarrow", "⇒"),
        ("\\in", "∈"),
        ("\\notin", "∉"),
        ("\\subset", "⊂"),
        ("\\forall", "∀"),
        ("\\exists", "∃"),
    ];
    for (k, v) in replacements {
        s = s.replace(k, v);
    }
    s
}

fn find_matching_brace(s: &str, open_idx: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    if bytes.get(open_idx) != Some(&b'{') {
        return None;
    }
    let mut depth = 0usize;
    for (i, &b) in bytes.iter().enumerate().skip(open_idx) {
        match b {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}
