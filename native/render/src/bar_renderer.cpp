#include "bar_renderer.hpp"

#include <cairo/cairo.h>
#include <pango/pangocairo.h>

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstring>

namespace hyprlithic::render {

namespace {

constexpr double kPi = 3.14159265358979323846;

struct Rgba {
    double r;
    double g;
    double b;
    double a;
};

constexpr Rgba kColPrimary{0.53, 0.80, 0.96, 1.0};    // soft sky cyan matching screenshot
constexpr Rgba kColWarning{0.96, 0.78, 0.42, 1.0};    // amber
constexpr Rgba kColError{0.95, 0.50, 0.47, 1.0};      // coral red
constexpr Rgba kColText{0.96, 0.98, 1.00, 1.0};
constexpr Rgba kColSubtext{0.78, 0.85, 0.90, 0.85};

Rgba usage_color(float ratio, bool reversed = false) {
    if (reversed) {
        if (ratio <= 0.30f) return kColError;
        if (ratio <= 0.60f) return kColWarning;
        return kColPrimary;
    }
    if (ratio > 0.90f) return kColError;
    if (ratio > 0.60f) return kColWarning;
    return kColPrimary;
}

void rounded_rect(cairo_t* cr, double x, double y, double w, double h, double r) {
    r = std::min(r, std::min(w, h) * 0.5);
    cairo_new_sub_path(cr);
    cairo_arc(cr, x + w - r, y + r, r, -kPi * 0.5, 0.0);
    cairo_arc(cr, x + w - r, y + h - r, r, 0.0, kPi * 0.5);
    cairo_arc(cr, x + r, y + h - r, r, kPi * 0.5, kPi);
    cairo_arc(cr, x + r, y + r, r, kPi, kPi * 1.5);
    cairo_close_path(cr);
}

void draw_glass_panel(cairo_t* cr, double x, double y, double w, double h, double r,
                      bool critical_border = false, double base_alpha = 0.64) {
    // Subtle outer ambient shadow
    cairo_save(cr);
    rounded_rect(cr, x, y + 3, w, h, r);
    cairo_set_source_rgba(cr, 0.0, 0.0, 0.0, 0.28);
    cairo_fill(cr);
    cairo_restore(cr);

    // Translucent dark-cyan Liquid Glass body gradient
    cairo_save(cr);
    rounded_rect(cr, x, y, w, h, r);
    cairo_pattern_t* bg = cairo_pattern_create_linear(x, y, x, y + h);
    cairo_pattern_add_color_stop_rgba(bg, 0.0, 0.11, 0.17, 0.22, base_alpha + 0.08);
    cairo_pattern_add_color_stop_rgba(bg, 0.45, 0.06, 0.10, 0.14, base_alpha);
    cairo_pattern_add_color_stop_rgba(bg, 1.0, 0.04, 0.08, 0.12, base_alpha + 0.06);
    cairo_set_source(cr, bg);
    cairo_fill_preserve(cr);
    cairo_pattern_destroy(bg);

    // Top-lit specular sheen sweep
    cairo_pattern_t* sheen = cairo_pattern_create_linear(x, y, x, y + h * 0.52);
    cairo_pattern_add_color_stop_rgba(sheen, 0.0, 1.0, 1.0, 1.0, 0.20);
    cairo_pattern_add_color_stop_rgba(sheen, 0.35, 1.0, 1.0, 1.0, 0.05);
    cairo_pattern_add_color_stop_rgba(sheen, 1.0, 1.0, 1.0, 1.0, 0.0);
    cairo_set_source(cr, sheen);
    cairo_fill_preserve(cr);
    cairo_pattern_destroy(sheen);

    // Rim stroke (coral red when critical, frosted specular rim otherwise)
    if (critical_border) {
        cairo_set_source_rgba(cr, kColError.r, kColError.g, kColError.b, 0.92);
        cairo_set_line_width(cr, 1.8);
    } else {
        cairo_pattern_t* rim = cairo_pattern_create_linear(x, y, x + w * 0.2, y + h);
        cairo_pattern_add_color_stop_rgba(rim, 0.0, 0.92, 0.97, 1.0, 0.62);
        cairo_pattern_add_color_stop_rgba(rim, 0.5, 0.72, 0.85, 0.92, 0.22);
        cairo_pattern_add_color_stop_rgba(rim, 1.0, 0.88, 0.95, 1.0, 0.42);
        cairo_set_source(cr, rim);
        cairo_set_line_width(cr, 1.15);
        cairo_stroke_preserve(cr);
        cairo_pattern_destroy(rim);
        cairo_restore(cr);
        return;
    }
    cairo_stroke(cr);
    cairo_restore(cr);
}

void draw_text(cairo_t* cr, const char* text, const char* font_desc, double x, double y,
               const Rgba& col, bool align_right = false, double max_width = -1.0) {
    PangoLayout* layout = pango_cairo_create_layout(cr);
    PangoFontDescription* desc = pango_font_description_from_string(font_desc);
    pango_layout_set_font_description(layout, desc);
    pango_font_description_free(desc);
    pango_layout_set_text(layout, text, -1);
    if (max_width > 0.0) {
        pango_layout_set_width(layout, static_cast<int>(max_width * PANGO_SCALE));
        pango_layout_set_ellipsize(layout, PANGO_ELLIPSIZE_END);
    }
    int tw = 0, th = 0;
    pango_layout_get_pixel_size(layout, &tw, &th);
    double dx = align_right ? (x - tw) : x;
    cairo_move_to(cr, dx, y);
    cairo_set_source_rgba(cr, col.r, col.g, col.b, col.a);
    pango_cairo_show_layout(cr, layout);
    g_object_unref(layout);
}

void draw_pill_gauge(cairo_t* cr, double cx, double cy, double radius, float pct, const Rgba& col) {
    // Track ring
    cairo_new_sub_path(cr);
    cairo_arc(cr, cx, cy, radius, 0.0, 2.0 * kPi);
    cairo_set_source_rgba(cr, 1.0, 1.0, 1.0, 0.16);
    cairo_set_line_width(cr, 2.2);
    cairo_stroke(cr);

    // Value arc
    float clamped = std::clamp(pct, 0.0f, 1.0f);
    if (clamped > 0.01f) {
        cairo_new_sub_path(cr);
        cairo_arc(cr, cx, cy, radius, -kPi * 0.5, -kPi * 0.5 + clamped * 2.0 * kPi);
        cairo_set_source_rgba(cr, col.r, col.g, col.b, 0.95);
        cairo_set_line_width(cr, 2.4);
        cairo_stroke(cr);
    }

    // Center dot
    cairo_new_sub_path(cr);
    cairo_arc(cr, cx, cy, radius * 0.42, 0.0, 2.0 * kPi);
    cairo_set_source_rgba(cr, col.r, col.g, col.b, 0.78);
    cairo_fill(cr);
}

void draw_resource_card(cairo_t* cr, double x, double y, double w, double h,
                        const char* label, const char* value_text, const char* sublabel,
                        float progress, const Rgba& accent, bool critical) {
    draw_glass_panel(cr, x, y, w, h, 16.0, critical, 0.42);

    // Small glowing accent badge on top-left
    cairo_save(cr);
    rounded_rect(cr, x + 12, y + 10, 24, 24, 8.0);
    cairo_set_source_rgba(cr, accent.r, accent.g, accent.b, 0.20);
    cairo_fill(cr);
    draw_pill_gauge(cr, x + 24, y + 22, 6.5, progress, accent);
    cairo_restore(cr);

    // Headline value top-right
    draw_text(cr, value_text, "Sans Bold 13", x + w - 12, y + 10, kColText, true);

    // Label + sublabel
    draw_text(cr, label, "Sans Medium 10", x + 12, y + 42, kColText, false, w - 24);
    draw_text(cr, sublabel, "Sans 8.2", x + 12, y + 59, kColSubtext, false, w - 24);

    // Progress bar track
    double bar_x = x + 12;
    double bar_y = y + h - 16;
    double bar_w = w - 24;
    double bar_h = 6.0;
    rounded_rect(cr, bar_x, bar_y, bar_w, bar_h, 3.0);
    cairo_set_source_rgba(cr, 0.08, 0.14, 0.18, 0.65);
    cairo_fill(cr);

    float clamped = std::clamp(progress, 0.0f, 1.0f);
    double fill_w = std::max(clamped > 0.001f ? 6.0 : 0.0, bar_w * clamped);
    if (fill_w > 0.0) {
        rounded_rect(cr, bar_x, bar_y, fill_w, bar_h, 3.0);
        cairo_set_source_rgba(cr, accent.r, accent.g, accent.b, 0.96);
        cairo_fill(cr);
    }
}

} // namespace

bool render_resources_ui_rgba(
    const HyprlithicTelemetryView& v,
    uint32_t width,
    uint32_t height,
    std::vector<uint8_t>& out_rgba,
    RectI& out_reclaim_btn
) {
    if (width == 0 || height == 0) {
        return false;
    }
    const int iw = static_cast<int>(width);
    const int ih = static_cast<int>(height);
    const int stride = cairo_format_stride_for_width(CAIRO_FORMAT_ARGB32, iw);
    std::vector<uint8_t> bgra(static_cast<size_t>(stride) * static_cast<size_t>(ih), 0);

    cairo_surface_t* surf = cairo_image_surface_create_for_data(
        bgra.data(), CAIRO_FORMAT_ARGB32, iw, ih, stride);
    if (cairo_surface_status(surf) != CAIRO_STATUS_SUCCESS) {
        cairo_surface_destroy(surf);
        return false;
    }

    cairo_t* cr = cairo_create(surf);
    cairo_set_operator(cr, CAIRO_OPERATOR_SOURCE);
    cairo_set_source_rgba(cr, 0.0, 0.0, 0.0, 0.0);
    cairo_paint(cr);
    cairo_set_operator(cr, CAIRO_OPERATOR_OVER);

    // 1. Top Bar Pill (always visible, anchored right)
    const double pill_h = 34.0;
    const double pill_w = std::min(static_cast<double>(iw) - 16.0, 496.0);
    const double pill_x = static_cast<double>(iw) - pill_w - 8.0;
    const double pill_y = 4.0;
    draw_glass_panel(cr, pill_x, pill_y, pill_w, pill_h, 17.0, false, 0.56);

    struct Chip {
        float pct;
        Rgba col;
        char text[32];
    };
    Chip chips[9]{};
    int n_chips = 0;

    auto add_pct = [&](float pct, bool rev, const char* fmt_val) {
        if (n_chips >= 9) return;
        chips[n_chips].pct = pct;
        chips[n_chips].col = usage_color(pct, rev);
        std::snprintf(chips[n_chips].text, sizeof(chips[n_chips].text), "%s", fmt_val);
        n_chips++;
    };

    char buf[32];
    std::snprintf(buf, sizeof(buf), "%.0f", v.ram_ratio * 100.0f);
    add_pct(v.ram_ratio, false, buf);
    std::snprintf(buf, sizeof(buf), "%.0f", v.cpu_ratio * 100.0f);
    add_pct(v.cpu_ratio, false, buf);
    std::snprintf(buf, sizeof(buf), "%.0f", v.cpu_temp_c);
    add_pct(std::clamp(v.cpu_temp_c / 100.0f, 0.0f, 1.0f), false, buf);
    std::snprintf(buf, sizeof(buf), "%.0f", v.disk_ratio * 100.0f);
    add_pct(v.disk_ratio, false, buf);
    std::snprintf(buf, sizeof(buf), "%.0f", v.swap_ratio * 100.0f);
    add_pct(v.swap_ratio, false, buf);
    if (v.igpu_available) {
        std::snprintf(buf, sizeof(buf), "%.0f", v.igpu_ratio * 100.0f);
        add_pct(v.igpu_ratio, false, buf);
    }
    if (v.dgpu_available) {
        if (v.dgpu_suspended) {
            add_pct(0.0f, false, "zzz");
        } else {
            std::snprintf(buf, sizeof(buf), "%.0f", v.dgpu_ratio * 100.0f);
            add_pct(v.dgpu_ratio, false, buf);
        }
    }
    if (v.bat_available) {
        std::snprintf(buf, sizeof(buf), "%.0f", v.bat_ratio * 100.0f);
        add_pct(v.bat_ratio, true, buf);
    }
    add_pct(v.net_ratio, false, v.net_compact[0] != '\0' ? v.net_compact : "0 Kb");

    double cx = pill_x + 16.0;
    const double cy = pill_y + pill_h * 0.5;
    for (int i = 0; i < n_chips; ++i) {
        draw_pill_gauge(cr, cx, cy, 8.0, chips[i].pct, chips[i].col);
        draw_text(cr, chips[i].text, "Sans DemiBold 9", cx + 11.0, cy - 7.5, kColText);
        cx += (i == n_chips - 1) ? 56.0 : 48.0;
    }

    // 2. 2x4 Resources Popup
    out_reclaim_btn = {};
    if (v.popup_open != 0 && ih >= 450) {
        const double card_w = 152.0;
        const double card_h = 92.0;
        const double gap = 6.0;
        const double pad = 10.0;
        const double btn_h = 34.0;
        const double pop_w = pad * 2.0 + card_w * 2.0 + gap;
        const double pop_h = pad * 2.0 + card_h * 4.0 + gap * 4.0 + btn_h;
        const double pop_x = std::max(8.0, static_cast<double>(iw) - pop_w - 8.0);
        const double pop_y = pill_y + pill_h + 8.0;

        draw_glass_panel(cr, pop_x, pop_y, pop_w, pop_h, 22.0, false, 0.58);

        const double col0 = pop_x + pad;
        const double col1 = col0 + card_w + gap;
        const double r0 = pop_y + pad;
        const double r1 = r0 + card_h + gap;
        const double r2 = r1 + card_h + gap;
        const double r3 = r2 + card_h + gap;

        char val[48], sub[80];

        // Row 0: RAM | Swap
        std::snprintf(val, sizeof(val), "%.0f%%", v.ram_ratio * 100.0f);
        std::snprintf(sub, sizeof(sub), "%.1f GB / %.1f GB", v.ram_used_gb, v.ram_total_gb);
        draw_resource_card(cr, col0, r0, card_w, card_h, "RAM", val, sub,
                           v.ram_ratio, usage_color(v.ram_ratio), v.ram_ratio > 0.90f);

        std::snprintf(val, sizeof(val), "%.0f%%", v.swap_ratio * 100.0f);
        std::snprintf(sub, sizeof(sub), "%.1f GB / %.1f GB", v.swap_used_gb, v.swap_total_gb);
        draw_resource_card(cr, col1, r0, card_w, card_h, "Swap", val, sub,
                           v.swap_ratio, usage_color(v.swap_ratio), v.swap_ratio > 0.90f);

        // Row 1: CPU | Disk
        std::snprintf(val, sizeof(val), "%.0f%%", v.cpu_ratio * 100.0f);
        std::snprintf(sub, sizeof(sub), "%.0f°C", v.cpu_temp_c);
        draw_resource_card(cr, col0, r1, card_w, card_h, "CPU", val, sub,
                           v.cpu_ratio, usage_color(v.cpu_ratio), v.cpu_ratio > 0.90f);

        std::snprintf(val, sizeof(val), "%.0f%%", v.disk_ratio * 100.0f);
        std::snprintf(sub, sizeof(sub), "%.1f GB / %.1f GB", v.disk_used_gb, v.disk_total_gb);
        draw_resource_card(cr, col1, r1, card_w, card_h, "Disk", val, sub,
                           v.disk_ratio, usage_color(v.disk_ratio), v.disk_ratio > 0.90f);

        // Row 2: iGPU | dGPU
        if (v.igpu_available) {
            std::snprintf(val, sizeof(val), "%.0f%%", v.igpu_ratio * 100.0f);
            std::snprintf(sub, sizeof(sub), "%.0f°C", v.igpu_temp_c);
        } else {
            std::snprintf(val, sizeof(val), "--");
            std::snprintf(sub, sizeof(sub), "Unavailable");
        }
        draw_resource_card(cr, col0, r2, card_w, card_h, "iGPU", val, sub,
                           v.igpu_ratio, usage_color(v.igpu_ratio), v.igpu_available && v.igpu_ratio > 0.90f);

        if (!v.dgpu_available) {
            std::snprintf(val, sizeof(val), "--");
        } else if (v.dgpu_suspended) {
            std::snprintf(val, sizeof(val), "zzz");
        } else {
            std::snprintf(val, sizeof(val), "%.0f%%", v.dgpu_ratio * 100.0f);
        }
        draw_resource_card(cr, col1, r2, card_w, card_h, "dGPU", val,
                           v.dgpu_sublabel[0] ? v.dgpu_sublabel : "--",
                           v.dgpu_ratio, usage_color(v.dgpu_ratio),
                           v.dgpu_available && !v.dgpu_suspended && v.dgpu_ratio > 0.90f);

        // Row 3: Battery (REVERSED color!) | Network (neutral cyan, strict Kbps/Mbps)
        if (v.bat_available) {
            std::snprintf(val, sizeof(val), "%.0f%%", v.bat_ratio * 100.0f);
        } else {
            std::snprintf(val, sizeof(val), "--");
        }
        bool bat_crit = v.bat_available && v.bat_ratio <= 0.30f;
        draw_resource_card(cr, col0, r3, card_w, card_h, "Battery", val,
                           v.bat_sublabel[0] ? v.bat_sublabel : "--",
                           v.bat_available ? v.bat_ratio : 0.0f,
                           usage_color(v.bat_ratio, true), bat_crit);

        draw_resource_card(cr, col1, r3, card_w, card_h, "Network",
                           v.net_total[0] ? v.net_total : "0 Kbps",
                           v.net_sublabel[0] ? v.net_sublabel : "↓ 0 Kbps · ↑ 0 Kbps",
                           v.net_ratio, kColPrimary, false);

        // Bottom button: Free RAM -> Swap
        const double bx = pop_x + pad;
        const double by = r3 + card_h + gap;
        const double bw = pop_w - pad * 2.0;
        draw_glass_panel(cr, bx, by, bw, btn_h, 12.0, false, v.reclaim_hover ? 0.68 : 0.46);
        draw_text(cr,
                  v.reclaim_label[0] ? v.reclaim_label : "⇄ Free RAM → Swap",
                  "Sans Medium 10",
                  bx + 14.0, by + 8.5, kColText);

        out_reclaim_btn = {
            static_cast<int>(bx),
            static_cast<int>(by),
            static_cast<int>(bw),
            static_cast<int>(btn_h),
        };
    }

    cairo_destroy(cr);
    cairo_surface_destroy(surf);

    // Swizzle Cairo premultiplied BGRA -> GL premultiplied RGBA
    out_rgba.resize(static_cast<size_t>(iw) * static_cast<size_t>(ih) * 4u);
    for (int y = 0; y < ih; ++y) {
        const uint8_t* src_row = bgra.data() + static_cast<size_t>(y) * static_cast<size_t>(stride);
        uint8_t* dst_row = out_rgba.data() + static_cast<size_t>(y) * static_cast<size_t>(iw) * 4u;
        for (int x = 0; x < iw; ++x) {
            dst_row[x * 4 + 0] = src_row[x * 4 + 2]; // R
            dst_row[x * 4 + 1] = src_row[x * 4 + 1]; // G
            dst_row[x * 4 + 2] = src_row[x * 4 + 0]; // B
            dst_row[x * 4 + 3] = src_row[x * 4 + 3]; // A
        }
    }
    return true;
}

} // namespace hyprlithic::render
