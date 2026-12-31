//! Anime/Booru panel state (tag search, provider selector, NSFW filter, paginated card grid).

use super::{
    Corners, DrawNode, HitRegion, KeyModifiers, Rect, SidebarLeftAction, SidebarLeftKey,
    SidebarTheme, TextAlign,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BooruProvider {
    Danbooru,
    Gelbooru,
    Konachan,
    Yandere,
    Safebooru,
}

impl BooruProvider {
    pub const ALL: &'static [BooruProvider] = &[
        Self::Danbooru,
        Self::Gelbooru,
        Self::Konachan,
        Self::Yandere,
        Self::Safebooru,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Danbooru => "danbooru",
            Self::Gelbooru => "gelbooru",
            Self::Konachan => "konachan",
            Self::Yandere => "yandere",
            Self::Safebooru => "safebooru",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Danbooru => "Danbooru",
            Self::Gelbooru => "Gelbooru",
            Self::Konachan => "Konachan",
            Self::Yandere => "Yande.re",
            Self::Safebooru => "Safebooru",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "danbooru" => Some(Self::Danbooru),
            "gelbooru" => Some(Self::Gelbooru),
            "konachan" => Some(Self::Konachan),
            "yandere" | "yande.re" => Some(Self::Yandere),
            "safebooru" => Some(Self::Safebooru),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BooruRating {
    Safe,
    Questionable,
    Explicit,
}

impl BooruRating {
    pub fn is_nsfw(self) -> bool {
        !matches!(self, Self::Safe)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BooruItem {
    pub id: u64,
    pub provider: BooruProvider,
    pub tags: Vec<String>,
    pub preview_url: String,
    pub file_url: String,
    pub width: u32,
    pub height: u32,
    pub rating: BooruRating,
    pub score: i32,
    pub artist: String,
    pub saved_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BooruResponsePage {
    pub provider: BooruProvider,
    pub tags: Vec<String>,
    pub page: u32,
    pub items: Vec<BooruItem>,
    pub system_message: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AnimeBooruState {
    pub provider: BooruProvider,
    pub provider_dropdown_open: bool,
    pub allow_nsfw: bool,
    pub query: String,
    pub tag_suggestions: Vec<String>,
    pub current_page: u32,
    pub page_size: usize,
    pub responses: Vec<BooruResponsePage>,
    pub preview_item_id: Option<u64>,
    pub loading: bool,
}

impl Default for AnimeBooruState {
    fn default() -> Self {
        Self {
            provider: BooruProvider::Danbooru,
            provider_dropdown_open: false,
            allow_nsfw: false,
            query: String::new(),
            tag_suggestions: Vec::new(),
            current_page: 1,
            page_size: 20,
            responses: Vec::new(),
            preview_item_id: None,
            loading: false,
        }
    }
}

impl AnimeBooruState {
    pub fn set_provider(&mut self, provider: BooruProvider) {
        self.provider = provider;
        self.provider_dropdown_open = false;
        if provider == BooruProvider::Safebooru {
            self.allow_nsfw = false;
        }
    }

    pub fn toggle_nsfw(&mut self) {
        if self.provider == BooruProvider::Safebooru {
            self.allow_nsfw = false;
        } else {
            self.allow_nsfw = !self.allow_nsfw;
        }
    }

    pub fn clear_results(&mut self) {
        self.responses.clear();
        self.current_page = 1;
        self.preview_item_id = None;
    }

    pub fn visible_items(&self) -> Vec<&BooruItem> {
        let Some(page) = self.responses.last() else {
            return Vec::new();
        };
        page.items
            .iter()
            .filter(|item| self.allow_nsfw || !item.rating.is_nsfw())
            .collect()
    }

    pub fn handle_input(&mut self, input: &str) -> Vec<SidebarLeftAction> {
        let trimmed = input.trim();
        if let Some(cmd_line) = trimmed.strip_prefix('/') {
            let mut parts = cmd_line.split_whitespace();
            let Some(cmd) = parts.next() else {
                return Vec::new();
            };
            match cmd {
                "mode" => {
                    if let Some(name) = parts.next()
                        && let Some(p) = BooruProvider::parse(name)
                    {
                        self.set_provider(p);
                        return vec![SidebarLeftAction::BooruSetProvider(p)];
                    }
                    return Vec::new();
                }
                "clear" => {
                    self.clear_results();
                    return vec![SidebarLeftAction::BooruClearResults];
                }
                "next" => return self.next_page().into_iter().collect(),
                "safe" => {
                    self.allow_nsfw = false;
                    return Vec::new();
                }
                "lewd" => {
                    if self.provider != BooruProvider::Safebooru {
                        self.allow_nsfw = true;
                    }
                    return Vec::new();
                }
                _ => return Vec::new(),
            }
        }
        if trimmed == "+" {
            return self.next_page().into_iter().collect();
        }

        let mut tags: Vec<String> = Vec::new();
        let mut page: u32 = 1;
        let mut saw_page = false;
        for tok in trimmed.split_whitespace() {
            if !saw_page && tok.chars().all(|c| c.is_ascii_digit()) {
                if let Ok(p) = tok.parse::<u32>() {
                    page = p.max(1);
                    saw_page = true;
                    continue;
                }
            }
            tags.push(tok.to_string());
        }
        self.current_page = page;
        self.loading = true;
        vec![SidebarLeftAction::BooruSearch {
            tags,
            page,
            allow_nsfw: self.allow_nsfw,
            provider: self.provider,
        }]
    }

    pub fn next_page(&mut self) -> Option<SidebarLeftAction> {
        let tags = self
            .responses
            .last()
            .map(|r| r.tags.clone())
            .unwrap_or_else(|| self.query.split_whitespace().map(str::to_string).collect());
        self.current_page = self.current_page.saturating_add(1);
        self.loading = true;
        Some(SidebarLeftAction::BooruSearch {
            tags,
            page: self.current_page,
            allow_nsfw: self.allow_nsfw,
            provider: self.provider,
        })
    }

    pub fn prev_page(&mut self) -> Option<SidebarLeftAction> {
        if self.current_page <= 1 {
            return None;
        }
        let tags = self
            .responses
            .last()
            .map(|r| r.tags.clone())
            .unwrap_or_else(|| self.query.split_whitespace().map(str::to_string).collect());
        self.current_page -= 1;
        self.loading = true;
        Some(SidebarLeftAction::BooruSearch {
            tags,
            page: self.current_page,
            allow_nsfw: self.allow_nsfw,
            provider: self.provider,
        })
    }

    pub fn push_response(&mut self, response: BooruResponsePage) {
        self.current_page = response.page.max(1);
        self.loading = false;
        self.responses.push(response);
    }

    pub fn handle_key(&mut self, key: SidebarLeftKey, mods: KeyModifiers) -> Vec<SidebarLeftAction> {
        if mods.ctrl && mods.shift && matches!(key, SidebarLeftKey::Char('O' | 'o')) {
            self.clear_results();
            return vec![SidebarLeftAction::BooruClearResults];
        }
        match key {
            SidebarLeftKey::Enter => {
                let q = self.query.clone();
                self.handle_input(&q)
            }
            SidebarLeftKey::Backspace => {
                self.query.pop();
                Vec::new()
            }
            SidebarLeftKey::Char(c) if !mods.ctrl && !mods.alt => {
                self.query.push(c);
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    pub fn build_nodes(&self, rect: Rect, theme: &SidebarTheme) -> (Vec<DrawNode>, Vec<HitRegion>) {
        let mut nodes = Vec::new();
        let mut hits = Vec::new();

        // Top controls: Provider dropdown + NSFW toggle
        let bar_h = 32.0;
        let gap = 6.0;
        let nsfw_w = 68.0;
        let prov_w = (rect.w - nsfw_w - gap).max(80.0);
        let prov_rect = Rect::new(rect.x, rect.y, prov_w, bar_h);
        let nsfw_rect = Rect::new(prov_rect.right() + gap, rect.y, nsfw_w, bar_h);

        nodes.push(DrawNode::RoundedRect {
            rect: prov_rect,
            corners: Corners::all(10.0),
            fill: theme.layer2,
            border: Some((1.0, theme.outline)),
        });
        nodes.push(DrawNode::Text {
            rect: Rect::new(prov_rect.x + 10.0, prov_rect.y + 6.0, prov_w - 28.0, 20.0),
            text: self.provider.label().to_string(),
            size_px: 12.0,
            color: theme.on_layer,
            align: TextAlign::Left,
            bold: true,
            monospace: false,
        });
        hits.push(HitRegion {
            id: "booru.provider_selector".to_string(),
            rect: prov_rect,
            action: SidebarLeftAction::BooruToggleProviderDropdown,
        });

        nodes.push(DrawNode::RoundedRect {
            rect: nsfw_rect,
            corners: Corners::all(10.0),
            fill: if self.allow_nsfw {
                theme.error.with_alpha(0.28)
            } else {
                theme.secondary_container
            },
            border: None,
        });
        nodes.push(DrawNode::Text {
            rect: nsfw_rect,
            text: if self.allow_nsfw { "NSFW" } else { "Safe" }.to_string(),
            size_px: 11.5,
            color: if self.allow_nsfw {
                theme.error
            } else {
                theme.on_secondary_container
            },
            align: TextAlign::Center,
            bold: true,
            monospace: false,
        });
        hits.push(HitRegion {
            id: "booru.nsfw_toggle".to_string(),
            rect: nsfw_rect,
            action: SidebarLeftAction::BooruToggleNsfw,
        });

        // Search bar
        let search_y = rect.y + bar_h + gap;
        let search_h = 38.0;
        let search_rect = Rect::new(rect.x, search_y, rect.w, search_h);
        nodes.push(DrawNode::RoundedRect {
            rect: search_rect,
            corners: Corners::all(12.0),
            fill: theme.layer2,
            border: Some((1.0, theme.outline)),
        });
        nodes.push(DrawNode::Text {
            rect: Rect::new(search_rect.x + 12.0, search_rect.y + 9.0, (search_rect.w - 50.0).max(0.0), 20.0),
            text: if self.query.is_empty() {
                "Search tags or /mode, /safe...".to_string()
            } else {
                self.query.clone()
            },
            size_px: 12.0,
            color: if self.query.is_empty() {
                theme.subtext
            } else {
                theme.on_layer
            },
            align: TextAlign::Left,
            bold: false,
            monospace: false,
        });
        let go_rect = Rect::new(search_rect.right() - 32.0, search_rect.y + 5.0, 28.0, 28.0);
        nodes.push(DrawNode::RoundedRect {
            rect: go_rect,
            corners: Corners::all(14.0),
            fill: theme.primary,
            border: None,
        });
        nodes.push(DrawNode::Icon {
            rect: go_rect,
            name: "search".to_string(),
            size_px: 16.0,
            color: theme.on_primary,
            filled: false,
        });
        hits.push(HitRegion {
            id: "booru.search_submit".to_string(),
            rect: go_rect,
            action: SidebarLeftAction::BooruSearch {
                tags: self.query.split_whitespace().map(str::to_string).collect(),
                page: self.current_page,
                allow_nsfw: self.allow_nsfw,
                provider: self.provider,
            },
        });

        // Pagination footer
        let footer_h = 32.0;
        let footer_y = rect.bottom() - footer_h;
        let prev_rect = Rect::new(rect.x, footer_y, 64.0, footer_h);
        let next_rect = Rect::new(rect.right() - 64.0, footer_y, 64.0, footer_h);
        for (id, r, label, action) in [
            ("booru.prev", prev_rect, "Prev", SidebarLeftAction::BooruPrevPage),
            ("booru.next", next_rect, "Next", SidebarLeftAction::BooruNextPage),
        ] {
            nodes.push(DrawNode::RoundedRect {
                rect: r,
                corners: Corners::all(10.0),
                fill: theme.layer2,
                border: None,
            });
            nodes.push(DrawNode::Text {
                rect: r,
                text: label.to_string(),
                size_px: 11.5,
                color: theme.on_layer,
                align: TextAlign::Center,
                bold: true,
                monospace: false,
            });
            hits.push(HitRegion { id: id.to_string(), rect: r, action });
        }
        nodes.push(DrawNode::Text {
            rect: Rect::new(prev_rect.right(), footer_y, (next_rect.x - prev_rect.right()).max(0.0), footer_h),
            text: format!("Page {}", self.current_page),
            size_px: 12.0,
            color: theme.subtext,
            align: TextAlign::Center,
            bold: false,
            monospace: false,
        });

        // 2-column card grid
        let grid_y = search_rect.bottom() + 8.0;
        let grid_h = (footer_y - grid_y - 8.0).max(0.0);
        let cols = 2usize;
        let card_w = ((rect.w - gap) / cols as f32).max(60.0);
        let card_h = 132.0;
        let items = self.visible_items();
        for (idx, item) in items.iter().enumerate() {
            let row = idx / cols;
            let col = idx % cols;
            let cy = grid_y + row as f32 * (card_h + gap);
            if cy + card_h > grid_y + grid_h + 1.0 {
                break;
            }
            let cx = rect.x + col as f32 * (card_w + gap);
            let card_rect = Rect::new(cx, cy, card_w, card_h);
            nodes.push(DrawNode::RoundedRect {
                rect: card_rect,
                corners: Corners::all(10.0),
                fill: theme.layer2,
                border: None,
            });
            nodes.push(DrawNode::Image {
                rect: Rect::new(cx + 4.0, cy + 4.0, card_w - 8.0, card_h - 32.0),
                uri: item.preview_url.clone(),
                corners: Corners::all(8.0),
            });
            hits.push(HitRegion {
                id: format!("booru.preview.{}", item.id),
                rect: Rect::new(cx + 4.0, cy + 4.0, card_w - 8.0, card_h - 32.0),
                action: SidebarLeftAction::BooruPreviewItem(item.id),
            });

            // Save & Wallpaper buttons
            let act_w = ((card_w - 14.0) * 0.5).max(24.0);
            let save_rect = Rect::new(cx + 4.0, card_rect.bottom() - 24.0, act_w, 20.0);
            let wall_rect = Rect::new(save_rect.right() + 6.0, save_rect.y, act_w, 20.0);
            for (id, r, label, action) in [
                (
                    format!("booru.save.{}", item.id),
                    save_rect,
                    "Save",
                    SidebarLeftAction::BooruSaveItem {
                        id: item.id,
                        url: item.file_url.clone(),
                        nsfw: item.rating.is_nsfw(),
                    },
                ),
                (
                    format!("booru.wall.{}", item.id),
                    wall_rect,
                    "Wall",
                    SidebarLeftAction::BooruSetWallpaper {
                        id: item.id,
                        url: item.file_url.clone(),
                    },
                ),
            ] {
                nodes.push(DrawNode::RoundedRect {
                    rect: r,
                    corners: Corners::all(6.0),
                    fill: theme.primary.with_alpha(0.22),
                    border: None,
                });
                nodes.push(DrawNode::Text {
                    rect: r,
                    text: label.to_string(),
                    size_px: 10.0,
                    color: theme.primary,
                    align: TextAlign::Center,
                    bold: true,
                    monospace: false,
                });
                hits.push(HitRegion { id, rect: r, action });
            }
        }

        // Provider dropdown overlay
        if self.provider_dropdown_open {
            let item_h = 28.0;
            let drop_h = BooruProvider::ALL.len() as f32 * item_h + 8.0;
            let drop_rect = Rect::new(prov_rect.x, prov_rect.bottom() + 4.0, prov_rect.w, drop_h);
            nodes.push(DrawNode::RoundedRect {
                rect: drop_rect,
                corners: Corners::all(10.0),
                fill: theme.layer0,
                border: Some((1.0, theme.outline)),
            });
            for (i, p) in BooruProvider::ALL.iter().enumerate() {
                let r = Rect::new(drop_rect.x + 4.0, drop_rect.y + 4.0 + i as f32 * item_h, drop_rect.w - 8.0, item_h - 2.0);
                nodes.push(DrawNode::Text {
                    rect: Rect::new(r.x + 8.0, r.y + 4.0, r.w - 16.0, 18.0),
                    text: p.label().to_string(),
                    size_px: 12.0,
                    color: if *p == self.provider { theme.primary } else { theme.on_layer },
                    align: TextAlign::Left,
                    bold: *p == self.provider,
                    monospace: false,
                });
                hits.push(HitRegion {
                    id: format!("booru.provider.{}", p.key()),
                    rect: r,
                    action: SidebarLeftAction::BooruSetProvider(*p),
                });
            }
        }

        (nodes, hits)
    }
}
