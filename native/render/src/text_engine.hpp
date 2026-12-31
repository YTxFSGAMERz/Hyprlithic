#pragma once

#include "hyprlithic_render.h"

#include <GLES3/gl32.h>
#include <cstdint>
#include <list>
#include <string>
#include <unordered_map>
#include <vector>

namespace hyprlithic::render {

bool register_font_file(const char* path);
int32_t register_font_dir(const char* dir_path);

bool measure_text_styled(const char* text,
                         size_t text_len,
                         const HyprlithicTextStyle& style,
                         float max_width,
                         float max_height,
                         HyprlithicTextMetrics& out_metrics);

bool rasterize_text_premul_rgba(const char* text,
                                size_t text_len,
                                const HyprlithicTextStyle& style,
                                float max_width,
                                float max_height,
                                float scale,
                                std::vector<uint8_t>& out_rgba,
                                uint32_t& out_w,
                                uint32_t& out_h,
                                HyprlithicTextMetrics& out_metrics);

struct CachedTextGlyph {
    GLuint tex = 0;
    uint32_t w_px = 0;
    uint32_t h_px = 0;
    float logical_w = 0.0f;
    float logical_h = 0.0f;
    float origin_x = 0.0f;
    float origin_y = 0.0f;
    HyprlithicTextMetrics metrics{};
    size_t bytes = 0;
};

class TextTextureCache {
public:
    explicit TextTextureCache(size_t max_entries = 256, size_t max_bytes = 16u * 1024u * 1024u);
    ~TextTextureCache();

    TextTextureCache(const TextTextureCache&) = delete;
    TextTextureCache& operator=(const TextTextureCache&) = delete;

    const CachedTextGlyph* get_or_rasterize(const char* text,
                                            size_t text_len,
                                            const HyprlithicTextStyle& style,
                                            float max_width,
                                            float max_height,
                                            float scale);
    void clear() noexcept;

private:
    size_t max_entries_;
    size_t max_bytes_;
    size_t total_bytes_ = 0;
    using List = std::list<std::pair<uint64_t, CachedTextGlyph>>;
    List lru_;
    std::unordered_map<uint64_t, List::iterator> index_;
};

} // namespace hyprlithic::render
