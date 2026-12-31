#include "text_engine.hpp"

#include <cairo/cairo.h>
#include <fontconfig/fontconfig.h>
#include <hb.h>
#include <pango/pangocairo.h>

#include <algorithm>
#include <cctype>
#include <cmath>
#include <cstring>
#include <filesystem>

namespace hyprlithic::render {

namespace {

uint64_t fnv1a_bytes(uint64_t h, const void* data, size_t len) {
    const auto* p = static_cast<const uint8_t*>(data);
    for (size_t i = 0; i < len; ++i) {
        h ^= static_cast<uint64_t>(p[i]);
        h *= 1099511628211ULL;
    }
    return h;
}

uint64_t text_cache_key(const char* text,
                        size_t text_len,
                        const HyprlithicTextStyle& style,
                        float max_w,
                        float max_h,
                        float scale) {
    uint64_t h = 1469598103934665603ULL;
    h = fnv1a_bytes(h, text, text_len);
    h = fnv1a_bytes(h, &style, sizeof(style));
    h = fnv1a_bytes(h, &max_w, sizeof(max_w));
    h = fnv1a_bytes(h, &max_h, sizeof(max_h));
    h = fnv1a_bytes(h, &scale, sizeof(scale));
    return h;
}

PangoWeight map_weight(int32_t w) {
    if (w <= 0) {
        return PANGO_WEIGHT_NORMAL;
    }
    return static_cast<PangoWeight>(std::clamp(w, 100, 1000));
}

std::string build_variations_string(const HyprlithicTextStyle& style) {
    const uint32_t n = std::min<uint32_t>(style.axis_count, HYPRLITHIC_MAX_FONT_AXES);
    if (n == 0) {
        return {};
    }
    std::string out;
    for (uint32_t i = 0; i < n; ++i) {
        const auto& ax = style.axes[i];
        char tag_buf[5] = { ax.tag[0], ax.tag[1], ax.tag[2], ax.tag[3], '\0' };
        if (tag_buf[0] == '\0') {
            continue;
        }
        hb_variation_t var{};
        var.tag = hb_tag_from_string(tag_buf, 4);
        var.value = ax.value;
        char formatted[64]{};
        hb_variation_to_string(&var, formatted, static_cast<unsigned int>(sizeof(formatted)));
        if (formatted[0] == '\0') {
            continue;
        }
        if (!out.empty()) {
            out.push_back(',');
        }
        out.append(formatted);
    }
    return out;
}

void configure_layout(cairo_t* cr,
                      PangoLayout* layout,
                      const char* text,
                      size_t text_len,
                      const HyprlithicTextStyle& style,
                      float max_width,
                      float max_height) {
    PangoContext* pctx = pango_layout_get_context(layout);

    if ((style.flags & HYPRLITHIC_TEXT_FLAG_NO_HINTING) != 0) {
        cairo_font_options_t* opts = cairo_font_options_create();
        cairo_font_options_set_antialias(opts, CAIRO_ANTIALIAS_GRAY);
        cairo_font_options_set_hint_style(opts, CAIRO_HINT_STYLE_NONE);
        cairo_font_options_set_hint_metrics(opts, CAIRO_HINT_METRICS_OFF);
        cairo_set_font_options(cr, opts);
        pango_cairo_context_set_font_options(pctx, opts);
        cairo_font_options_destroy(opts);
    }

    PangoFontDescription* desc = pango_font_description_new();
    const char* fam = style.family[0] != '\0' ? style.family : "Sans";
    pango_font_description_set_family(desc, fam);
    const float px = style.pixel_size > 0.0f ? style.pixel_size : 14.0f;
    pango_font_description_set_absolute_size(desc, static_cast<double>(px) * static_cast<double>(PANGO_SCALE));
    pango_font_description_set_weight(desc, map_weight(style.weight));
    pango_font_description_set_style(desc, style.italic != 0 ? PANGO_STYLE_ITALIC : PANGO_STYLE_NORMAL);

    const std::string variations = build_variations_string(style);
    if (!variations.empty()) {
        pango_font_description_set_variations(desc, variations.c_str());
    }
    pango_layout_set_font_description(layout, desc);
    pango_font_description_free(desc);

    switch (style.align) {
        case HYPRLITHIC_TEXT_ALIGN_CENTER:
            pango_layout_set_alignment(layout, PANGO_ALIGN_CENTER);
            break;
        case HYPRLITHIC_TEXT_ALIGN_RIGHT:
            pango_layout_set_alignment(layout, PANGO_ALIGN_RIGHT);
            break;
        default:
            pango_layout_set_alignment(layout, PANGO_ALIGN_LEFT);
            break;
    }

    switch (style.bidi_dir) {
        case HYPRLITHIC_BIDI_LTR:
            pango_context_set_base_dir(pctx, PANGO_DIRECTION_LTR);
            pango_layout_set_auto_dir(layout, FALSE);
            break;
        case HYPRLITHIC_BIDI_RTL:
            pango_context_set_base_dir(pctx, PANGO_DIRECTION_RTL);
            pango_layout_set_auto_dir(layout, FALSE);
            break;
        default:
            pango_context_set_base_dir(pctx, PANGO_DIRECTION_NEUTRAL);
            pango_layout_set_auto_dir(layout, TRUE);
            break;
    }

    switch (style.wrap) {
        case HYPRLITHIC_TEXT_WRAP_WORD:
            pango_layout_set_wrap(layout, PANGO_WRAP_WORD);
            break;
        case HYPRLITHIC_TEXT_WRAP_CHAR:
            pango_layout_set_wrap(layout, PANGO_WRAP_CHAR);
            break;
        case HYPRLITHIC_TEXT_WRAP_WORD_CHAR:
            pango_layout_set_wrap(layout, PANGO_WRAP_WORD_CHAR);
            break;
        default:
            pango_layout_set_wrap(layout, PANGO_WRAP_WORD_CHAR);
            break;
    }

    switch (style.ellipsize) {
        case HYPRLITHIC_TEXT_ELLIPSIZE_START:
            pango_layout_set_ellipsize(layout, PANGO_ELLIPSIZE_START);
            break;
        case HYPRLITHIC_TEXT_ELLIPSIZE_MIDDLE:
            pango_layout_set_ellipsize(layout, PANGO_ELLIPSIZE_MIDDLE);
            break;
        case HYPRLITHIC_TEXT_ELLIPSIZE_END:
            pango_layout_set_ellipsize(layout, PANGO_ELLIPSIZE_END);
            break;
        default:
            pango_layout_set_ellipsize(layout, PANGO_ELLIPSIZE_NONE);
            break;
    }

    if (max_width > 0.0f) {
        pango_layout_set_width(layout, static_cast<int>(std::ceil(max_width * static_cast<float>(PANGO_SCALE))));
    } else {
        pango_layout_set_width(layout, -1);
    }
    if (max_height > 0.0f) {
        pango_layout_set_height(layout, static_cast<int>(std::ceil(max_height * static_cast<float>(PANGO_SCALE))));
    }
    if (style.line_height_mult > 0.0f) {
        pango_layout_set_line_spacing(layout, style.line_height_mult);
    }

    PangoAttrList* attrs = pango_attr_list_new();
    if ((style.flags & HYPRLITHIC_TEXT_FLAG_TABULAR_NUMS) != 0) {
        pango_attr_list_insert(attrs, pango_attr_font_features_new("tnum=1"));
    }
    if (std::abs(style.letter_spacing) > 1e-4f) {
        pango_attr_list_insert(
            attrs,
            pango_attr_letter_spacing_new(static_cast<int>(style.letter_spacing * static_cast<float>(PANGO_SCALE))));
    }
    pango_layout_set_attributes(layout, attrs);
    pango_attr_list_unref(attrs);

    if ((style.flags & HYPRLITHIC_TEXT_FLAG_MARKUP) != 0) {
        pango_layout_set_markup(layout, text, static_cast<int>(text_len));
    } else {
        pango_layout_set_text(layout, text, static_cast<int>(text_len));
    }
}

void fill_metrics(PangoLayout* layout, HyprlithicTextMetrics& out) {
    out = {};
    PangoRectangle ink{};
    PangoRectangle logical{};
    pango_layout_get_extents(layout, &ink, &logical);
    constexpr float kInvScale = 1.0f / static_cast<float>(PANGO_SCALE);
    out.width = static_cast<float>(logical.width) * kInvScale;
    out.height = static_cast<float>(logical.height) * kInvScale;
    out.ink_x = static_cast<float>(ink.x) * kInvScale;
    out.ink_y = static_cast<float>(ink.y) * kInvScale;
    out.ink_w = static_cast<float>(ink.width) * kInvScale;
    out.ink_h = static_cast<float>(ink.height) * kInvScale;
    out.baseline = static_cast<float>(pango_layout_get_baseline(layout)) * kInvScale;
    out.line_count = static_cast<uint32_t>(std::max(0, pango_layout_get_line_count(layout)));
    out.truncated = pango_layout_is_ellipsized(layout) ? 1 : 0;

    PangoContext* pctx = pango_layout_get_context(layout);
    const PangoFontDescription* desc = pango_layout_get_font_description(layout);
    if (pctx != nullptr && desc != nullptr) {
        PangoFontMetrics* fm = pango_context_get_metrics(pctx, desc, nullptr);
        if (fm != nullptr) {
            out.ascent = static_cast<float>(pango_font_metrics_get_ascent(fm)) * kInvScale;
            out.descent = static_cast<float>(pango_font_metrics_get_descent(fm)) * kInvScale;
            pango_font_metrics_unref(fm);
        }
    }
}

} // namespace

bool register_font_file(const char* path) {
    if (path == nullptr || path[0] == '\0') {
        return false;
    }
    FcConfig* cfg = FcConfigGetCurrent();
    if (cfg == nullptr) {
        return false;
    }
    return FcConfigAppFontAddFile(cfg, reinterpret_cast<const FcChar8*>(path)) == FcTrue;
}

int32_t register_font_dir(const char* dir_path) {
    if (dir_path == nullptr || dir_path[0] == '\0') {
        return 0;
    }
    namespace fs = std::filesystem;
    std::error_code ec;
    if (!fs::is_directory(dir_path, ec)) {
        return 0;
    }
    int32_t loaded = 0;
    for (const auto& entry : fs::recursive_directory_iterator(dir_path, ec)) {
        if (!entry.is_regular_file(ec)) {
            continue;
        }
        std::string ext = entry.path().extension().string();
        for (char& ch : ext) {
            ch = static_cast<char>(std::tolower(static_cast<unsigned char>(ch)));
        }
        if (ext == ".ttf" || ext == ".otf" || ext == ".ttc" || ext == ".woff2") {
            if (register_font_file(entry.path().c_str())) {
                ++loaded;
            }
        }
    }
    return loaded;
}

bool measure_text_styled(const char* text,
                         size_t text_len,
                         const HyprlithicTextStyle& style,
                         float max_width,
                         float max_height,
                         HyprlithicTextMetrics& out_metrics) {
    if (text == nullptr) {
        return false;
    }
    cairo_surface_t* surf = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, 1, 1);
    if (cairo_surface_status(surf) != CAIRO_STATUS_SUCCESS) {
        cairo_surface_destroy(surf);
        return false;
    }
    cairo_t* cr = cairo_create(surf);
    PangoLayout* layout = pango_cairo_create_layout(cr);
    configure_layout(cr, layout, text, text_len, style, max_width, max_height);
    fill_metrics(layout, out_metrics);
    g_object_unref(layout);
    cairo_destroy(cr);
    cairo_surface_destroy(surf);
    return true;
}

bool rasterize_text_premul_rgba(const char* text,
                                size_t text_len,
                                const HyprlithicTextStyle& style,
                                float max_width,
                                float max_height,
                                float scale,
                                std::vector<uint8_t>& out_rgba,
                                uint32_t& out_w,
                                uint32_t& out_h,
                                HyprlithicTextMetrics& out_metrics) {
    out_w = 0;
    out_h = 0;
    if (text == nullptr) {
        return false;
    }
    const float eff_scale = scale > 0.01f ? scale : 1.0f;

    cairo_surface_t* probe_surf = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, 1, 1);
    if (cairo_surface_status(probe_surf) != CAIRO_STATUS_SUCCESS) {
        cairo_surface_destroy(probe_surf);
        return false;
    }
    cairo_t* probe_cr = cairo_create(probe_surf);
    PangoLayout* layout = pango_cairo_create_layout(probe_cr);
    configure_layout(probe_cr, layout, text, text_len, style, max_width, max_height);
    fill_metrics(layout, out_metrics);

    const float pad = 2.0f;
    const float left_overhang = std::max(0.0f, -out_metrics.ink_x);
    const float top_overhang = std::max(0.0f, -out_metrics.ink_y);
    const bool aligned_in_box = max_width > 0.0f &&
                                (style.align == HYPRLITHIC_TEXT_ALIGN_CENTER ||
                                 style.align == HYPRLITHIC_TEXT_ALIGN_RIGHT);
    const float content_w = std::max({ aligned_in_box ? max_width : 0.0f,
                                       out_metrics.width,
                                       out_metrics.ink_x + out_metrics.ink_w });
    const float log_w = std::max(1.0f, content_w + left_overhang + pad * 2.0f);
    const float log_h = std::max(1.0f, std::max(out_metrics.height, out_metrics.ink_y + out_metrics.ink_h) + top_overhang + pad * 2.0f);
    const int px_w = std::max(1, static_cast<int>(std::ceil(log_w * eff_scale)));
    const int px_h = std::max(1, static_cast<int>(std::ceil(log_h * eff_scale)));

    const int stride = cairo_format_stride_for_width(CAIRO_FORMAT_ARGB32, px_w);
    std::vector<uint8_t> bgra(static_cast<size_t>(stride) * static_cast<size_t>(px_h), 0);
    cairo_surface_t* surf = cairo_image_surface_create_for_data(
        bgra.data(), CAIRO_FORMAT_ARGB32, px_w, px_h, stride);
    if (cairo_surface_status(surf) != CAIRO_STATUS_SUCCESS) {
        cairo_surface_destroy(surf);
        g_object_unref(layout);
        cairo_destroy(probe_cr);
        cairo_surface_destroy(probe_surf);
        return false;
    }

    cairo_t* cr = cairo_create(surf);
    cairo_set_operator(cr, CAIRO_OPERATOR_SOURCE);
    cairo_set_source_rgba(cr, 0.0, 0.0, 0.0, 0.0);
    cairo_paint(cr);
    cairo_set_operator(cr, CAIRO_OPERATOR_OVER);
    cairo_scale(cr, static_cast<double>(eff_scale), static_cast<double>(eff_scale));

    const double draw_x = static_cast<double>(pad - std::min(0.0f, out_metrics.ink_x));
    const double draw_y = static_cast<double>(pad - std::min(0.0f, out_metrics.ink_y));
    cairo_move_to(cr, draw_x, draw_y);
    cairo_set_source_rgba(cr,
                          static_cast<double>(style.color.r),
                          static_cast<double>(style.color.g),
                          static_cast<double>(style.color.b),
                          static_cast<double>(style.color.a));
    pango_cairo_update_layout(cr, layout);
    pango_cairo_show_layout(cr, layout);

    cairo_destroy(cr);
    cairo_surface_destroy(surf);
    g_object_unref(layout);
    cairo_destroy(probe_cr);
    cairo_surface_destroy(probe_surf);

    out_rgba.resize(static_cast<size_t>(px_w) * static_cast<size_t>(px_h) * 4u);
    for (int y = 0; y < px_h; ++y) {
        const uint8_t* src = bgra.data() + static_cast<size_t>(y) * static_cast<size_t>(stride);
        uint8_t* dst = out_rgba.data() + static_cast<size_t>(y) * static_cast<size_t>(px_w) * 4u;
        for (int x = 0; x < px_w; ++x) {
            // Cairo ARGB32 (little-endian premultiplied BGRA) -> premultiplied RGBA8.
            const size_t si = static_cast<size_t>(x) * 4u;
            dst[si + 0] = src[si + 2];
            dst[si + 1] = src[si + 1];
            dst[si + 2] = src[si + 0];
            dst[si + 3] = src[si + 3];
        }
    }

    out_w = static_cast<uint32_t>(px_w);
    out_h = static_cast<uint32_t>(px_h);
    return true;
}

TextTextureCache::TextTextureCache(size_t max_entries, size_t max_bytes)
    : max_entries_(max_entries), max_bytes_(max_bytes) {}

TextTextureCache::~TextTextureCache() {
    clear();
}

void TextTextureCache::clear() noexcept {
    for (auto& kv : lru_) {
        if (kv.second.tex != 0) {
            glDeleteTextures(1, &kv.second.tex);
        }
    }
    lru_.clear();
    index_.clear();
    total_bytes_ = 0;
}

const CachedTextGlyph* TextTextureCache::get_or_rasterize(const char* text,
                                                          size_t text_len,
                                                          const HyprlithicTextStyle& style,
                                                          float max_width,
                                                          float max_height,
                                                          float scale) {
    if (text == nullptr || text_len == 0) {
        return nullptr;
    }
    // Always rasterize white? No — color emoji requires real colors while text carries style.color!
    const uint64_t key = text_cache_key(text, text_len, style, max_width, max_height, scale);
    auto it = index_.find(key);
    if (it != index_.end()) {
        lru_.splice(lru_.begin(), lru_, it->second);
        return &it->second->second;
    }

    std::vector<uint8_t> rgba;
    uint32_t pw = 0;
    uint32_t ph = 0;
    HyprlithicTextMetrics metrics{};
    if (!rasterize_text_premul_rgba(text, text_len, style, max_width, max_height, scale,
                                    rgba, pw, ph, metrics)) {
        return nullptr;
    }

    const size_t entry_bytes = rgba.size();
    while ((!lru_.empty()) &&
           (lru_.size() >= max_entries_ || total_bytes_ + entry_bytes > max_bytes_)) {
        auto& back = lru_.back();
        if (back.second.tex != 0) {
            glDeleteTextures(1, &back.second.tex);
        }
        total_bytes_ = total_bytes_ >= back.second.bytes ? (total_bytes_ - back.second.bytes) : 0;
        index_.erase(back.first);
        lru_.pop_back();
    }

    GLuint tex = 0;
    glGenTextures(1, &tex);
    glBindTexture(GL_TEXTURE_2D, tex);
    glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8,
                 static_cast<GLsizei>(pw), static_cast<GLsizei>(ph),
                 0, GL_RGBA, GL_UNSIGNED_BYTE, rgba.data());

    const float eff_scale = scale > 0.01f ? scale : 1.0f;
    CachedTextGlyph glyph{};
    glyph.tex = tex;
    glyph.w_px = pw;
    glyph.h_px = ph;
    glyph.logical_w = static_cast<float>(pw) / eff_scale;
    glyph.logical_h = static_cast<float>(ph) / eff_scale;
    glyph.origin_x = 2.0f + std::max(0.0f, -metrics.ink_x);
    glyph.origin_y = 2.0f + std::max(0.0f, -metrics.ink_y);
    glyph.metrics = metrics;
    glyph.bytes = entry_bytes;

    lru_.emplace_front(key, glyph);
    index_[key] = lru_.begin();
    total_bytes_ += entry_bytes;
    return &lru_.front().second;
}

} // namespace hyprlithic::render
