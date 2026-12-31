use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::weather::url_encode_component;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BooruProvider {
    Danbooru,
    Gelbooru,
    Konachan,
    Yandere,
}

impl BooruProvider {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Danbooru => "danbooru",
            Self::Gelbooru => "gelbooru",
            Self::Konachan => "konachan",
            Self::Yandere => "yandere",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "danbooru" => Some(Self::Danbooru),
            "gelbooru" => Some(Self::Gelbooru),
            "konachan" => Some(Self::Konachan),
            "yandere" => Some(Self::Yandere),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BooruPost {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub aspect_ratio: f64,
    pub tags: String,
    pub rating: String,
    pub is_nsfw: bool,
    pub md5: String,
    pub preview_url: String,
    pub sample_url: String,
    pub file_url: String,
    pub file_ext: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BooruTagSuggestion {
    pub name: String,
    pub count: u64,
}

/// Converts Pixiv `pximg.net` direct image URLs to artwork links (matching `Booru.qml`).
pub fn working_image_source(url: &str) -> String {
    if url.contains("pximg.net")
        && let Some(fname) = url.rsplit('/').next()
    {
        let id = fname
            .split("_p")
            .next()
            .unwrap_or(fname)
            .split('.')
            .next()
            .unwrap_or(fname);
        return format!("https://www.pixiv.net/en/artworks/{id}");
    }
    url.to_string()
}

/// Constructs a search URL matching `Booru.qml::constructRequestUrl`.
pub fn build_request_url(
    provider: BooruProvider,
    tags: &[&str],
    nsfw: bool,
    limit: u32,
    page: u32,
) -> String {
    let mut tag_list: Vec<String> = tags
        .iter()
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect();
    if !nsfw {
        if provider == BooruProvider::Gelbooru {
            tag_list.push("rating:general".to_string());
        } else {
            tag_list.push("rating:safe".to_string());
        }
    }
    let tag_str = url_encode_component(&tag_list.join(" "));
    match provider {
        BooruProvider::Danbooru => format!(
            "https://danbooru.donmai.us/posts.json?tags={tag_str}&limit={limit}&page={page}"
        ),
        BooruProvider::Gelbooru => format!(
            "https://gelbooru.com/index.php?page=dapi&s=post&q=index&json=1&tags={tag_str}&limit={limit}&pid={page}"
        ),
        BooruProvider::Konachan => format!(
            "https://konachan.net/post.json?tags={tag_str}&limit={limit}&page={page}"
        ),
        BooruProvider::Yandere => format!(
            "https://yande.re/post.json?tags={tag_str}&limit={limit}&page={page}"
        ),
    }
}

/// Constructs a tag autocomplete URL matching `Booru.qml`.
pub fn build_tag_search_url(provider: BooruProvider, query: &str) -> String {
    let q = url_encode_component(query.trim());
    match provider {
        BooruProvider::Danbooru => {
            format!("https://danbooru.donmai.us/tags.json?limit=10&search[name_matches]={q}*")
        }
        BooruProvider::Gelbooru => format!(
            "https://gelbooru.com/index.php?page=dapi&s=tag&q=index&json=1&orderby=count&limit=10&name_pattern={q}%"
        ),
        BooruProvider::Konachan => {
            format!("https://konachan.net/tag.json?order=count&limit=10&name={q}*")
        }
        BooruProvider::Yandere => {
            format!("https://yande.re/tag.json?order=count&limit=10&name={q}*")
        }
    }
}

/// Parses post responses for Danbooru, Gelbooru, Konachan, and Yande.re.
pub fn parse_posts_response(provider: BooruProvider, raw: &str) -> Result<Vec<BooruPost>, String> {
    let v: Value = serde_json::from_str(raw).map_err(|e| format!("invalid booru JSON: {e}"))?;
    let items: &[Value] = match provider {
        BooruProvider::Gelbooru => v
            .get("post")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]),
        BooruProvider::Danbooru | BooruProvider::Konachan | BooruProvider::Yandere => {
            v.as_array().map(Vec::as_slice).unwrap_or(&[])
        }
    };

    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let post = match provider {
            BooruProvider::Danbooru => {
                let w = val_u32(item, "image_width");
                let h = val_u32(item, "image_height");
                let rating = val_str(item, "rating");
                let file_url = val_str(item, "large_file_url");
                let sample_url = first_non_empty(&[val_str(item, "file_url"), file_url.clone()]);
                let source = first_non_empty(&[
                    working_image_source(&val_str(item, "source")),
                    val_str(item, "file_url"),
                ]);
                BooruPost {
                    id: val_id(item),
                    width: w,
                    height: h,
                    aspect_ratio: aspect(w, h),
                    tags: val_str(item, "tag_string"),
                    is_nsfw: rating != "s" && rating != "g",
                    rating,
                    md5: val_str(item, "md5"),
                    preview_url: val_str(item, "preview_file_url"),
                    sample_url,
                    file_url,
                    file_ext: val_str(item, "file_ext"),
                    source,
                }
            }
            BooruProvider::Gelbooru => {
                let w = val_u32(item, "width");
                let h = val_u32(item, "height");
                let raw_rating = val_str(item, "rating");
                let rating = raw_rating
                    .replace("general", "s")
                    .chars()
                    .next()
                    .map(|c| c.to_string())
                    .unwrap_or_default();
                let file_url = val_str(item, "file_url");
                let sample_url = first_non_empty(&[val_str(item, "sample_url"), file_url.clone()]);
                let file_ext = file_url.rsplit('.').next().unwrap_or("").to_string();
                let source = first_non_empty(&[
                    working_image_source(&val_str(item, "source")),
                    file_url.clone(),
                ]);
                BooruPost {
                    id: val_id(item),
                    width: w,
                    height: h,
                    aspect_ratio: aspect(w, h),
                    tags: val_str(item, "tags"),
                    is_nsfw: rating != "s",
                    rating,
                    md5: val_str(item, "md5"),
                    preview_url: val_str(item, "preview_url"),
                    sample_url,
                    file_url,
                    file_ext,
                    source,
                }
            }
            BooruProvider::Konachan | BooruProvider::Yandere => {
                let w = val_u32(item, "width");
                let h = val_u32(item, "height");
                let rating = val_str(item, "rating");
                let file_url = val_str(item, "file_url");
                let sample_url = first_non_empty(&[val_str(item, "sample_url"), file_url.clone()]);
                let source = first_non_empty(&[
                    working_image_source(&val_str(item, "source")),
                    file_url.clone(),
                ]);
                BooruPost {
                    id: val_id(item),
                    width: w,
                    height: h,
                    aspect_ratio: aspect(w, h),
                    tags: val_str(item, "tags"),
                    is_nsfw: rating != "s",
                    rating,
                    md5: val_str(item, "md5"),
                    preview_url: val_str(item, "preview_url"),
                    sample_url,
                    file_url,
                    file_ext: val_str(item, "file_ext"),
                    source,
                }
            }
        };
        out.push(post);
    }
    Ok(out)
}

pub fn parse_tag_suggestions(
    provider: BooruProvider,
    raw: &str,
) -> Result<Vec<BooruTagSuggestion>, String> {
    let v: Value = serde_json::from_str(raw).map_err(|e| format!("invalid tag JSON: {e}"))?;
    let items: &[Value] = match provider {
        BooruProvider::Gelbooru => v
            .get("tag")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]),
        _ => v.as_array().map(Vec::as_slice).unwrap_or(&[]),
    };
    let count_key = if provider == BooruProvider::Danbooru {
        "post_count"
    } else {
        "count"
    };
    Ok(items
        .iter()
        .map(|it| BooruTagSuggestion {
            name: val_str(it, "name"),
            count: it.get(count_key).and_then(Value::as_u64).unwrap_or(0),
        })
        .collect())
}

fn val_str(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn val_u32(v: &Value, key: &str) -> u32 {
    v.get(key).and_then(Value::as_u64).unwrap_or(0) as u32
}

fn val_id(v: &Value) -> String {
    match v.get("id") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn aspect(w: u32, h: u32) -> f64 {
    if h == 0 { 1.0 } else { w as f64 / h as f64 }
}

fn first_non_empty(candidates: &[String]) -> String {
    candidates
        .iter()
        .find(|s| !s.is_empty())
        .cloned()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_urls_with_safe_rating() {
        let u = build_request_url(BooruProvider::Danbooru, &["landscape"], false, 20, 1);
        assert!(u.contains("danbooru.donmai.us/posts.json"));
        assert!(u.contains("rating%3Asafe"));

        let g = build_request_url(BooruProvider::Gelbooru, &["sky"], false, 10, 2);
        assert!(g.contains("pid=2"));
        assert!(g.contains("rating%3Ageneral"));
    }

    #[test]
    fn parses_danbooru_gelbooru_and_konachan() {
        let dan = r#"[{"id":1,"image_width":1920,"image_height":1080,"tag_string":"sky","rating":"s","md5":"abc","preview_file_url":"p","file_url":"f","large_file_url":"lf","file_ext":"png","source":"https://i.pximg.net/img/123456_p0.jpg"}]"#;
        let posts = parse_posts_response(BooruProvider::Danbooru, dan).unwrap();
        assert_eq!(posts.len(), 1);
        assert!(!posts[0].is_nsfw);
        assert_eq!(posts[0].source, "https://www.pixiv.net/en/artworks/123456");

        let gel = r#"{"post":[{"id":2,"width":800,"height":600,"tags":"ocean","rating":"general","md5":"def","preview_url":"gp","file_url":"https://x/a.webp","source":""}]}"#;
        let gposts = parse_posts_response(BooruProvider::Gelbooru, gel).unwrap();
        assert_eq!(gposts[0].rating, "s");
        assert_eq!(gposts[0].file_ext, "webp");

        let kon = r#"[{"id":3,"width":2560,"height":1440,"tags":"night","rating":"q","md5":"ghi","preview_url":"kp","file_url":"kf","file_ext":"jpg","source":""}]"#;
        let kposts = parse_posts_response(BooruProvider::Konachan, kon).unwrap();
        assert!(kposts[0].is_nsfw);
    }
}
