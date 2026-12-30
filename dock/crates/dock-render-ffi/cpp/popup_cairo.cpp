#include "popup_cairo.hpp"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <string>
#include <vector>

#include <cairo/cairo.h>
#include <pango/pangocairo.h>

#include "dock-render-ffi/src/lib.rs.h"

namespace hyprlithic::dock {
namespace {

void rounded_rect_path(cairo_t* cr, double x, double y, double w, double h, double r) {
    const double rad = std::min({r, w * 0.5, h * 0.5});
    constexpr double kPi = 3.14159265358979323846;
    cairo_new_sub_path(cr);
    cairo_arc(cr, x + w - rad, y + rad, rad, -kPi * 0.5, 0.0);
    cairo_arc(cr, x + w - rad, y + h - rad, rad, 0.0, kPi * 0.5);
    cairo_arc(cr, x + rad, y + h - rad, rad, kPi * 0.5, kPi);
    cairo_arc(cr, x + rad, y + rad, rad, kPi, kPi * 1.5);
    cairo_close_path(cr);
}

void draw_pango_text(
    cairo_t* cr,
    const std::string& utf8,
    double x,
    double y,
    double max_w,
    double font_pt,
    bool bold,
    double r,
    double g,
    double b,
    double a,
    PangoAlignment align = PANGO_ALIGN_LEFT,
    bool center_v = false,
    double box_h = 0.0) {
    if (utf8.empty() || max_w <= 2.0) {
        return;
    }
    PangoLayout* layout = pango_cairo_create_layout(cr);
    PangoFontDescription* desc = pango_font_description_new();
    pango_font_description_set_family(desc, "Sans");
    pango_font_description_set_absolute_size(desc, font_pt * PANGO_SCALE);
    pango_font_description_set_weight(desc, bold ? PANGO_WEIGHT_SEMIBOLD : PANGO_WEIGHT_NORMAL);
    pango_layout_set_font_description(layout, desc);
    pango_font_description_free(desc);

    pango_layout_set_text(layout, utf8.c_str(), static_cast<int>(utf8.size()));
    pango_layout_set_width(layout, static_cast<int>(std::max(max_w, 1.0) * PANGO_SCALE));
    pango_layout_set_ellipsize(layout, PANGO_ELLIPSIZE_END);
    pango_layout_set_alignment(layout, align);
    pango_layout_set_single_paragraph_mode(layout, TRUE);

    int tw = 0;
    int th = 0;
    pango_layout_get_pixel_size(layout, &tw, &th);
    double draw_y = y;
    if (center_v && box_h > 0.0) {
        draw_y = y + (box_h - static_cast<double>(th)) * 0.5;
    }

    cairo_set_source_rgba(cr, r, g, b, a);
    cairo_move_to(cr, x, draw_y);
    pango_cairo_show_layout(cr, layout);
    g_object_unref(layout);
}

void draw_file_glyph(
    cairo_t* cr,
    double x,
    double y,
    double size,
    bool is_dir,
    bool is_dark) {
    if (is_dir) {
        rounded_rect_path(cr, x + size * 0.08, y + size * 0.16, size * 0.36, size * 0.24, size * 0.08);
        cairo_set_source_rgb(cr, 0.24, 0.62, 0.98);
        cairo_fill(cr);
        rounded_rect_path(cr, x + size * 0.06, y + size * 0.26, size * 0.88, size * 0.60, size * 0.12);
        cairo_pattern_t* pat = cairo_pattern_create_linear(0.0, y + size * 0.26, 0.0, y + size * 0.86);
        cairo_pattern_add_color_stop_rgb(pat, 0.0, 0.36, 0.72, 1.0);
        cairo_pattern_add_color_stop_rgb(pat, 1.0, 0.13, 0.49, 0.94);
        cairo_set_source(cr, pat);
        cairo_fill(cr);
        cairo_pattern_destroy(pat);
    } else {
        rounded_rect_path(cr, x + size * 0.18, y + size * 0.10, size * 0.64, size * 0.80, size * 0.10);
        if (is_dark) {
            cairo_set_source_rgba(cr, 0.92, 0.94, 0.98, 0.95);
        } else {
            cairo_set_source_rgba(cr, 0.98, 0.99, 1.0, 0.98);
        }
        cairo_fill_preserve(cr);
        cairo_set_source_rgba(cr, 0.0, 0.0, 0.0, 0.18);
        cairo_set_line_width(cr, std::max(size * 0.04, 0.8));
        cairo_stroke(cr);

        cairo_set_source_rgba(cr, 0.40, 0.46, 0.56, 0.55);
        cairo_set_line_width(cr, std::max(size * 0.06, 1.0));
        cairo_move_to(cr, x + size * 0.32, y + size * 0.42);
        cairo_line_to(cr, x + size * 0.68, y + size * 0.42);
        cairo_move_to(cr, x + size * 0.32, y + size * 0.58);
        cairo_line_to(cr, x + size * 0.68, y + size * 0.58);
        cairo_move_to(cr, x + size * 0.32, y + size * 0.74);
        cairo_line_to(cr, x + size * 0.56, y + size * 0.74);
        cairo_stroke(cr);
    }
}

void draw_glass_card(
    cairo_t* cr,
    double x,
    double y,
    double w,
    double h,
    double radius,
    bool is_dark,
    bool solid,
    bool contrast,
    bool coral_accent) {
    rounded_rect_path(cr, x, y, w, h, radius);
    if (coral_accent) {
        cairo_set_source_rgba(cr, is_dark ? 0.95 : 0.92, 0.24, 0.22, 0.94);
    } else if (solid) {
        if (is_dark) {
            cairo_set_source_rgba(cr, 0.12, 0.12, 0.13, 0.98);
        } else {
            cairo_set_source_rgba(cr, 0.97, 0.97, 0.98, 0.98);
        }
    } else {
        if (is_dark) {
            cairo_set_source_rgba(cr, 0.11, 0.11, 0.13, 0.86);
        } else {
            cairo_set_source_rgba(cr, 0.97, 0.97, 0.99, 0.88);
        }
    }
    cairo_fill_preserve(cr);

    if (contrast) {
        cairo_set_source_rgba(cr, is_dark ? 1.0 : 0.0, is_dark ? 1.0 : 0.0, is_dark ? 1.0 : 0.0, 0.62);
        cairo_set_line_width(cr, 1.4);
    } else if (is_dark) {
        cairo_set_source_rgba(cr, 1.0, 1.0, 1.0, 0.24);
        cairo_set_line_width(cr, 1.0);
    } else {
        cairo_set_source_rgba(cr, 0.0, 0.0, 0.0, 0.14);
        cairo_set_line_width(cr, 1.0);
    }
    cairo_stroke(cr);
}

}  // namespace

bool paint_popup_argb32(
    const PopupPaintPod& spec,
    rust::Slice<const PopupRowPod> rows,
    rust::Slice<const uint8_t> preview_rgba,
    rust::Slice<uint8_t> out_argb) {
    if (spec.width_px <= 0 || spec.height_px <= 0 || spec.logical_w <= 0.0F || spec.logical_h <= 0.0F) {
        return false;
    }
    const std::size_t expected =
        static_cast<std::size_t>(spec.width_px) * static_cast<std::size_t>(spec.height_px) * 4U;
    if (out_argb.size() < expected) {
        return false;
    }

    std::memset(out_argb.data(), 0, expected);
    cairo_surface_t* surf = cairo_image_surface_create_for_data(
        out_argb.data(),
        CAIRO_FORMAT_ARGB32,
        spec.width_px,
        spec.height_px,
        spec.width_px * 4);
    if (cairo_surface_status(surf) != CAIRO_STATUS_SUCCESS) {
        cairo_surface_destroy(surf);
        return false;
    }

    cairo_t* cr = cairo_create(surf);
    const double scale = std::max(static_cast<double>(spec.scale), 0.5);
    cairo_scale(cr, scale, scale);

    const double lw = static_cast<double>(spec.logical_w);
    const double lh = static_cast<double>(spec.logical_h);
    const bool is_dark = (spec.appearance != 0);
    const bool solid = spec.reduce_transparency;
    const bool contrast = spec.increase_contrast;
    const double fg = is_dark ? 0.96 : 0.10;
    const double fg_dim = is_dark ? 0.64 : 0.44;
    const std::string title(spec.title.data(), spec.title.size());

    if (spec.kind == 0 || spec.kind == 1) {
        // Tooltip pill (kind=0) or drag-off "Remove" tag (kind=1).
        const double notch = (spec.kind == 0) ? 5.0 : 0.0;
        const double pad = 2.0;
        const double card_h = std::max(lh - notch - pad * 2.0, 20.0);
        const double card_y = (spec.edge == 3) ? (pad + notch) : pad;
        draw_glass_card(
            cr,
            pad,
            card_y,
            lw - pad * 2.0,
            card_h,
            card_h * 0.5,
            is_dark,
            solid,
            contrast,
            spec.kind == 1);

        if (spec.kind == 0) {
            const double cx = lw * 0.5;
            cairo_new_path(cr);
            if (spec.edge == 3) {
                cairo_move_to(cr, cx - 5.0, card_y + 0.5);
                cairo_line_to(cr, cx, card_y - notch + 0.5);
                cairo_line_to(cr, cx + 5.0, card_y + 0.5);
            } else {
                cairo_move_to(cr, cx - 5.0, card_y + card_h - 0.5);
                cairo_line_to(cr, cx, card_y + card_h + notch - 0.5);
                cairo_line_to(cr, cx + 5.0, card_y + card_h - 0.5);
            }
            cairo_close_path(cr);
            if (solid) {
                cairo_set_source_rgba(cr, is_dark ? 0.12 : 0.97, is_dark ? 0.12 : 0.97, is_dark ? 0.13 : 0.98, 0.98);
            } else {
                cairo_set_source_rgba(cr, is_dark ? 0.11 : 0.97, is_dark ? 0.11 : 0.97, is_dark ? 0.13 : 0.99, 0.88);
            }
            cairo_fill(cr);
        }

        const double tr = (spec.kind == 1) ? 1.0 : fg;
        const double tg = (spec.kind == 1) ? 1.0 : fg;
        const double tb = (spec.kind == 1) ? 1.0 : fg;
        draw_pango_text(
            cr, title, pad + 10.0, card_y, lw - pad * 2.0 - 20.0, 12.5, true,
            tr, tg, tb, 1.0, PANGO_ALIGN_CENTER, true, card_h);
    } else if (spec.kind == 2 || spec.kind == 5 || spec.kind == 3) {
        // ContextMenu (2), StackList (5), or StackFan (3).
        const double pad = 2.0;
        draw_glass_card(cr, pad, pad, lw - pad * 2.0, lh - pad * 2.0, 13.0, is_dark, solid, contrast, false);

        for (std::size_t i = 0; i < rows.size(); ++i) {
            const PopupRowPod& row = rows[i];
            const double rx = static_cast<double>(row.x);
            const double ry = static_cast<double>(row.y);
            const double rw = static_cast<double>(row.w);
            const double rh = static_cast<double>(row.h);
            const std::string label(row.label.data(), row.label.size());
            const std::string hint(row.hint.data(), row.hint.size());

            if (row.kind == 1) {
                cairo_set_source_rgba(cr, is_dark ? 1.0 : 0.0, is_dark ? 1.0 : 0.0, is_dark ? 1.0 : 0.0, contrast ? 0.24 : 0.12);
                cairo_rectangle(cr, rx + 8.0, ry + rh * 0.5, std::max(rw - 16.0, 0.0), 1.0);
                cairo_fill(cr);
                continue;
            }
            if (row.hovered && row.kind != 2) {
                rounded_rect_path(cr, rx, ry, rw, rh, 7.0);
                cairo_set_source_rgba(cr, 0.04, 0.52, 1.0, 0.92);
                cairo_fill(cr);
            }
            const bool hi = row.hovered && row.kind != 2;
            const double tr = hi ? 1.0 : ((row.kind == 2) ? fg_dim : fg);
            const double tg = hi ? 1.0 : ((row.kind == 2) ? fg_dim : fg);
            const double tb = hi ? 1.0 : ((row.kind == 2) ? fg_dim : fg);
            double text_x = rx + 10.0;
            if (row.checked) {
                draw_pango_text(
                    cr, "\xE2\x9C\x93", rx + 6.0, ry, 14.0, 11.5, true,
                    tr, tg, tb, 1.0, PANGO_ALIGN_CENTER, true, rh);
                text_x = rx + 22.0;
            } else if (spec.kind == 5 || spec.kind == 3) {
                if (row.kind == 4 || row.kind == 5) {
                    draw_file_glyph(cr, rx + 8.0, ry + (rh - 18.0) * 0.5, 18.0, row.kind == 4, is_dark);
                    text_x = rx + 32.0;
                }
            }
            const double hint_reserve = hint.empty() ? 0.0 : 52.0;
            draw_pango_text(
                cr, label, text_x, ry, std::max(rw - (text_x - rx) - 10.0 - hint_reserve, 10.0),
                row.kind == 2 ? 10.5 : 12.5,
                row.kind == 2 || spec.kind == 3,
                tr, tg, tb, 1.0, PANGO_ALIGN_LEFT, true, rh);
            if (!hint.empty()) {
                draw_pango_text(
                    cr, hint, rx + rw - 56.0, ry, 46.0, 10.5, false,
                    hi ? 1.0 : fg_dim, hi ? 1.0 : fg_dim, hi ? 1.0 : fg_dim, 0.9,
                    PANGO_ALIGN_RIGHT, true, rh);
            }
        }
    } else if (spec.kind == 4) {
        // StackGrid layout.
        const double pad = 2.0;
        draw_glass_card(cr, pad, pad, lw - pad * 2.0, lh - pad * 2.0, 16.0, is_dark, solid, contrast, false);
        for (std::size_t i = 0; i < rows.size(); ++i) {
            const PopupRowPod& row = rows[i];
            const double rx = static_cast<double>(row.x);
            const double ry = static_cast<double>(row.y);
            const double rw = static_cast<double>(row.w);
            const double rh = static_cast<double>(row.h);
            const std::string label(row.label.data(), row.label.size());

            if (row.kind == 1) {
                cairo_set_source_rgba(cr, is_dark ? 1.0 : 0.0, is_dark ? 1.0 : 0.0, is_dark ? 1.0 : 0.0, contrast ? 0.24 : 0.12);
                cairo_rectangle(cr, rx + 8.0, ry + rh * 0.5, std::max(rw - 16.0, 0.0), 1.0);
                cairo_fill(cr);
                continue;
            }
            if (row.kind == 4 || row.kind == 5) {
                if (row.hovered) {
                    rounded_rect_path(cr, rx, ry, rw, rh, 10.0);
                    cairo_set_source_rgba(cr, 0.04, 0.52, 1.0, 0.28);
                    cairo_fill(cr);
                }
                const double icon_s = std::clamp(std::min(rw, rh) * 0.54, 24.0, 56.0);
                draw_file_glyph(cr, rx + (rw - icon_s) * 0.5, ry + 6.0, icon_s, row.kind == 4, is_dark);
                draw_pango_text(
                    cr, label, rx + 4.0, ry + icon_s + 10.0, rw - 8.0, 11.0, false,
                    fg, fg, fg, 1.0, PANGO_ALIGN_CENTER, false, 0.0);
            } else {
                if (row.hovered && row.kind != 2) {
                    rounded_rect_path(cr, rx, ry, rw, rh, 7.0);
                    cairo_set_source_rgba(cr, 0.04, 0.52, 1.0, 0.90);
                    cairo_fill(cr);
                }
                const bool hi = row.hovered && row.kind != 2;
                draw_pango_text(
                    cr, label, rx + 8.0, ry, rw - 16.0, row.kind == 2 ? 12.0 : 12.0,
                    row.kind == 2 || row.checked,
                    hi ? 1.0 : fg, hi ? 1.0 : fg, hi ? 1.0 : fg, 1.0,
                    row.checked ? PANGO_ALIGN_CENTER : PANGO_ALIGN_LEFT, true, rh);
            }
        }
    } else if (spec.kind == 6) {
        // Window preview card with optional RGBA8 thumbnail.
        const double pad = 2.0;
        draw_glass_card(cr, pad, pad, lw - pad * 2.0, lh - pad * 2.0, 14.0, is_dark, solid, contrast, false);
        draw_pango_text(cr, title, pad + 12.0, pad + 8.0, lw - pad * 2.0 - 24.0, 12.0, true, fg, fg, fg, 1.0);

        const double img_x = pad + 12.0;
        const double img_y = pad + 30.0;
        const double img_w = std::max(lw - pad * 2.0 - 24.0, 16.0);
        const double img_h = std::max(lh - pad * 2.0 - 42.0, 16.0);
        rounded_rect_path(cr, img_x, img_y, img_w, img_h, 8.0);
        if (spec.preview_w > 0 && spec.preview_h > 0 &&
            preview_rgba.size() >= static_cast<std::size_t>(spec.preview_w) * static_cast<std::size_t>(spec.preview_h) * 4U) {
            const std::size_t count =
                static_cast<std::size_t>(spec.preview_w) * static_cast<std::size_t>(spec.preview_h);
            std::vector<uint8_t> premul_bgra(count * 4U);
            for (std::size_t i = 0; i < count; ++i) {
                const float a = static_cast<float>(preview_rgba[i * 4U + 3U]) / 255.0F;
                premul_bgra[i * 4U + 0U] = static_cast<uint8_t>(std::lround(static_cast<float>(preview_rgba[i * 4U + 2U]) * a));
                premul_bgra[i * 4U + 1U] = static_cast<uint8_t>(std::lround(static_cast<float>(preview_rgba[i * 4U + 1U]) * a));
                premul_bgra[i * 4U + 2U] = static_cast<uint8_t>(std::lround(static_cast<float>(preview_rgba[i * 4U + 0U]) * a));
                premul_bgra[i * 4U + 3U] = preview_rgba[i * 4U + 3U];
            }
            cairo_surface_t* img_surf = cairo_image_surface_create_for_data(
                premul_bgra.data(),
                CAIRO_FORMAT_ARGB32,
                spec.preview_w,
                spec.preview_h,
                spec.preview_w * 4);
            cairo_save(cr);
            cairo_clip(cr);
            const double sx = img_w / static_cast<double>(spec.preview_w);
            const double sy = img_h / static_cast<double>(spec.preview_h);
            const double fit = std::min(sx, sy);
            const double dw = static_cast<double>(spec.preview_w) * fit;
            const double dh = static_cast<double>(spec.preview_h) * fit;
            cairo_translate(cr, img_x + (img_w - dw) * 0.5, img_y + (img_h - dh) * 0.5);
            cairo_scale(cr, fit, fit);
            cairo_set_source_surface(cr, img_surf, 0.0, 0.0);
            cairo_paint(cr);
            cairo_restore(cr);
            cairo_surface_destroy(img_surf);
        } else {
            cairo_set_source_rgba(cr, is_dark ? 0.18 : 0.90, is_dark ? 0.19 : 0.92, is_dark ? 0.22 : 0.95, 0.9);
            cairo_fill(cr);
        }
    }

    cairo_destroy(cr);
    cairo_surface_flush(surf);
    cairo_surface_destroy(surf);
    return true;
}

}  // namespace hyprlithic::dock