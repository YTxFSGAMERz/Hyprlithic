#include "texture_store.hpp"

#include <cairo/cairo.h>
#include <gdk-pixbuf/gdk-pixbuf.h>
#include <librsvg/rsvg.h>

#include <algorithm>
#include <cctype>
#include <cmath>
#include <cstring>
#include <string>
#include <vector>

namespace hyprlithic::render {

namespace {

bool is_svg_path(const char* path) {
    if (path == nullptr) {
        return false;
    }
    std::string s(path);
    for (char& ch : s) {
        ch = static_cast<char>(std::tolower(static_cast<unsigned char>(ch)));
    }
    return (s.size() >= 4 && s.compare(s.size() - 4, 4, ".svg") == 0) ||
           (s.size() >= 5 && s.compare(s.size() - 5, 5, ".svgz") == 0);
}

bool render_rsvg_handle(RsvgHandle* handle,
                        uint32_t target_w,
                        uint32_t target_h,
                        std::vector<uint8_t>& out_rgba,
                        uint32_t& out_w,
                        uint32_t& out_h) {
    double nat_w = 0.0;
    double nat_h = 0.0;
    if (!rsvg_handle_get_intrinsic_size_in_pixels(handle, &nat_w, &nat_h) || nat_w <= 0.0 || nat_h <= 0.0) {
        gboolean has_w = FALSE;
        gboolean has_h = FALSE;
        gboolean has_vb = FALSE;
        RsvgLength rw{};
        RsvgLength rh{};
        RsvgRectangle vb{};
        rsvg_handle_get_intrinsic_dimensions(handle, &has_w, &rw, &has_h, &rh, &has_vb, &vb);
        if (has_vb && vb.width > 0.0 && vb.height > 0.0) {
            nat_w = vb.width;
            nat_h = vb.height;
        } else {
            nat_w = 64.0;
            nat_h = 64.0;
        }
    }

    const uint32_t w = target_w > 0 ? target_w : std::max<uint32_t>(1u, static_cast<uint32_t>(std::ceil(nat_w)));
    const uint32_t h = target_h > 0 ? target_h : std::max<uint32_t>(1u, static_cast<uint32_t>(std::ceil(nat_h)));
    const int iw = static_cast<int>(w);
    const int ih = static_cast<int>(h);
    const int stride = cairo_format_stride_for_width(CAIRO_FORMAT_ARGB32, iw);
    std::vector<uint8_t> bgra(static_cast<size_t>(stride) * static_cast<size_t>(ih), 0);

    cairo_surface_t* surf = cairo_image_surface_create_for_data(
        bgra.data(), CAIRO_FORMAT_ARGB32, iw, ih, stride);
    if (cairo_surface_status(surf) != CAIRO_STATUS_SUCCESS) {
        cairo_surface_destroy(surf);
        return false;
    }

    cairo_t* cr = cairo_create(surf);
    RsvgRectangle viewport{ 0.0, 0.0, static_cast<double>(w), static_cast<double>(h) };
    GError* gerr = nullptr;
    const gboolean ok = rsvg_handle_render_document(handle, cr, &viewport, &gerr);
    if (gerr != nullptr) {
        g_error_free(gerr);
    }
    cairo_destroy(cr);
    cairo_surface_destroy(surf);
    if (!ok) {
        return false;
    }

    out_rgba.resize(static_cast<size_t>(w) * static_cast<size_t>(h) * 4u);
    for (uint32_t y = 0; y < h; ++y) {
        const uint8_t* sr = bgra.data() + static_cast<size_t>(y) * static_cast<size_t>(stride);
        uint8_t* dr = out_rgba.data() + static_cast<size_t>(y) * static_cast<size_t>(w) * 4u;
        for (uint32_t x = 0; x < w; ++x) {
            const size_t i = static_cast<size_t>(x) * 4u;
            dr[i + 0] = sr[i + 2];
            dr[i + 1] = sr[i + 1];
            dr[i + 2] = sr[i + 0];
            dr[i + 3] = sr[i + 3];
        }
    }
    out_w = w;
    out_h = h;
    return true;
}

void upload_packed_rgba(GLuint tex,
                        const uint8_t* rgba,
                        uint32_t width,
                        uint32_t height,
                        uint32_t stride_bytes,
                        bool generate_mipmaps) {
    glBindTexture(GL_TEXTURE_2D, tex);
    glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
    const uint32_t tight_stride = width * 4u;
    if (stride_bytes == 0 || stride_bytes == tight_stride) {
        glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8,
                     static_cast<GLsizei>(width), static_cast<GLsizei>(height),
                     0, GL_RGBA, GL_UNSIGNED_BYTE, rgba);
    } else {
        std::vector<uint8_t> packed(static_cast<size_t>(tight_stride) * static_cast<size_t>(height));
        for (uint32_t y = 0; y < height; ++y) {
            std::memcpy(packed.data() + static_cast<size_t>(y) * tight_stride,
                        rgba + static_cast<size_t>(y) * stride_bytes,
                        tight_stride);
        }
        glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8,
                     static_cast<GLsizei>(width), static_cast<GLsizei>(height),
                     0, GL_RGBA, GL_UNSIGNED_BYTE, packed.data());
    }
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    if (generate_mipmaps) {
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR_MIPMAP_LINEAR);
        glGenerateMipmap(GL_TEXTURE_2D);
    } else {
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
    }
}

} // namespace

TextureStore::~TextureStore() {
    clear();
}

void TextureStore::clear() noexcept {
    for (auto& kv : textures_) {
        if (kv.second.gl_tex != 0) {
            glDeleteTextures(1, &kv.second.gl_tex);
        }
    }
    textures_.clear();
}

uint32_t TextureStore::create_rgba(const uint8_t* rgba,
                                   uint32_t width,
                                   uint32_t height,
                                   uint32_t stride_bytes,
                                   bool generate_mipmaps,
                                   bool premultiplied) {
    if (rgba == nullptr || width == 0 || height == 0) {
        return 0;
    }
    GLuint tex = 0;
    glGenTextures(1, &tex);
    if (tex == 0) {
        return 0;
    }
    upload_packed_rgba(tex, rgba, width, height, stride_bytes, generate_mipmaps);
    const uint32_t handle = next_handle_++;
    if (next_handle_ == 0) {
        next_handle_ = 1;
    }
    textures_[handle] = TextureEntry{ tex, width, height, premultiplied, generate_mipmaps };
    return handle;
}

bool TextureStore::update_rgba(uint32_t handle,
                               const uint8_t* rgba,
                               uint32_t width,
                               uint32_t height,
                               uint32_t stride_bytes,
                               bool generate_mipmaps) {
    if (rgba == nullptr || width == 0 || height == 0) {
        return false;
    }
    auto it = textures_.find(handle);
    if (it == textures_.end()) {
        return false;
    }
    upload_packed_rgba(it->second.gl_tex, rgba, width, height, stride_bytes, generate_mipmaps);
    it->second.width = width;
    it->second.height = height;
    it->second.has_mipmaps = generate_mipmaps;
    return true;
}

uint32_t TextureStore::load_file(const char* path,
                                 uint32_t target_w,
                                 uint32_t target_h,
                                 uint32_t* out_w,
                                 uint32_t* out_h) {
    if (path == nullptr || path[0] == '\0') {
        return 0;
    }
    if (is_svg_path(path)) {
        GError* gerr = nullptr;
        RsvgHandle* handle = rsvg_handle_new_from_file(path, &gerr);
        if (gerr != nullptr) {
            g_error_free(gerr);
        }
        if (handle == nullptr) {
            return 0;
        }
        std::vector<uint8_t> rgba;
        uint32_t w = 0;
        uint32_t h = 0;
        const bool ok = render_rsvg_handle(handle, target_w, target_h, rgba, w, h);
        g_object_unref(handle);
        if (!ok) {
            return 0;
        }
        if (out_w != nullptr) *out_w = w;
        if (out_h != nullptr) *out_h = h;
        return create_rgba(rgba.data(), w, h, w * 4u, false, true);
    }

    GError* gerr = nullptr;
    GdkPixbuf* pb = nullptr;
    if (target_w > 0 || target_h > 0) {
        pb = gdk_pixbuf_new_from_file_at_scale(
            path,
            target_w > 0 ? static_cast<int>(target_w) : -1,
            target_h > 0 ? static_cast<int>(target_h) : -1,
            TRUE,
            &gerr);
    } else {
        pb = gdk_pixbuf_new_from_file(path, &gerr);
    }
    if (gerr != nullptr) {
        g_error_free(gerr);
    }
    if (pb == nullptr) {
        return 0;
    }
    const int iw = gdk_pixbuf_get_width(pb);
    const int ih = gdk_pixbuf_get_height(pb);
    const int n_ch = gdk_pixbuf_get_n_channels(pb);
    const int rowstride = gdk_pixbuf_get_rowstride(pb);
    const guchar* pixels = gdk_pixbuf_get_pixels(pb);
    if (iw <= 0 || ih <= 0 || pixels == nullptr || (n_ch != 3 && n_ch != 4)) {
        g_object_unref(pb);
        return 0;
    }
    const uint32_t w = static_cast<uint32_t>(iw);
    const uint32_t h = static_cast<uint32_t>(ih);
    std::vector<uint8_t> rgba(static_cast<size_t>(w) * static_cast<size_t>(h) * 4u);
    for (uint32_t y = 0; y < h; ++y) {
        const guchar* sr = pixels + static_cast<size_t>(y) * static_cast<size_t>(rowstride);
        uint8_t* dr = rgba.data() + static_cast<size_t>(y) * static_cast<size_t>(w) * 4u;
        for (uint32_t x = 0; x < w; ++x) {
            const size_t si = static_cast<size_t>(x) * static_cast<size_t>(n_ch);
            const size_t di = static_cast<size_t>(x) * 4u;
            dr[di + 0] = sr[si + 0];
            dr[di + 1] = sr[si + 1];
            dr[di + 2] = sr[si + 2];
            dr[di + 3] = n_ch == 4 ? sr[si + 3] : 255u;
        }
    }
    g_object_unref(pb);
    if (out_w != nullptr) *out_w = w;
    if (out_h != nullptr) *out_h = h;
    return create_rgba(rgba.data(), w, h, w * 4u, false, false);
}

uint32_t TextureStore::load_svg_data(const uint8_t* svg_bytes,
                                     size_t len,
                                     uint32_t target_w,
                                     uint32_t target_h,
                                     uint32_t* out_w,
                                     uint32_t* out_h) {
    if (svg_bytes == nullptr || len == 0) {
        return 0;
    }
    GError* gerr = nullptr;
    RsvgHandle* handle = rsvg_handle_new_from_data(svg_bytes, len, &gerr);
    if (gerr != nullptr) {
        g_error_free(gerr);
    }
    if (handle == nullptr) {
        return 0;
    }
    std::vector<uint8_t> rgba;
    uint32_t w = 0;
    uint32_t h = 0;
    const bool ok = render_rsvg_handle(handle, target_w, target_h, rgba, w, h);
    g_object_unref(handle);
    if (!ok) {
        return 0;
    }
    if (out_w != nullptr) *out_w = w;
    if (out_h != nullptr) *out_h = h;
    return create_rgba(rgba.data(), w, h, w * 4u, false, true);
}

const TextureEntry* TextureStore::lookup(uint32_t handle) const noexcept {
    auto it = textures_.find(handle);
    return it == textures_.end() ? nullptr : &it->second;
}

void TextureStore::destroy(uint32_t handle) noexcept {
    auto it = textures_.find(handle);
    if (it != textures_.end()) {
        if (it->second.gl_tex != 0) {
            glDeleteTextures(1, &it->second.gl_tex);
        }
        textures_.erase(it);
    }
}

} // namespace hyprlithic::render
