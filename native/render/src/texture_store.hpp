#pragma once

#include <GLES3/gl32.h>
#include <cstddef>
#include <cstdint>
#include <unordered_map>

namespace hyprlithic::render {

struct TextureEntry {
    GLuint gl_tex = 0;
    uint32_t width = 0;
    uint32_t height = 0;
    bool premultiplied = false;
    bool has_mipmaps = false;
};

class TextureStore {
public:
    TextureStore() = default;
    ~TextureStore();

    TextureStore(const TextureStore&) = delete;
    TextureStore& operator=(const TextureStore&) = delete;

    uint32_t create_rgba(const uint8_t* rgba,
                         uint32_t width,
                         uint32_t height,
                         uint32_t stride_bytes,
                         bool generate_mipmaps,
                         bool premultiplied = false);

    bool update_rgba(uint32_t handle,
                     const uint8_t* rgba,
                     uint32_t width,
                     uint32_t height,
                     uint32_t stride_bytes,
                     bool generate_mipmaps);

    uint32_t load_file(const char* path,
                       uint32_t target_w,
                       uint32_t target_h,
                       uint32_t* out_w,
                       uint32_t* out_h);

    uint32_t load_svg_data(const uint8_t* svg_bytes,
                           size_t len,
                           uint32_t target_w,
                           uint32_t target_h,
                           uint32_t* out_w,
                           uint32_t* out_h);

    [[nodiscard]] const TextureEntry* lookup(uint32_t handle) const noexcept;
    void destroy(uint32_t handle) noexcept;
    void clear() noexcept;

private:
    uint32_t next_handle_ = 1;
    std::unordered_map<uint32_t, TextureEntry> textures_;
};

} // namespace hyprlithic::render
