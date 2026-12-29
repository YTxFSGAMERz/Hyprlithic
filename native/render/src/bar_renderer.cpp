#include "bar_renderer.hpp"

#include <cairo/cairo.h>
#include <fontconfig/fontconfig.h>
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

Rgba from_rgb(const float rgb[3], double a = 1.0) {
    return { rgb[0], rgb[1], rgb[2], a };
}

Rgba usage_color(float ratio, const HyprlithicThemeColors& t, bool reversed = false) {
    const Rgba primary = from_rgb(t.primary, 1.0);
    const Rgba tertiary = from_rgb(t.tertiary, 1.0);
    const Rgba err = from_rgb(t.error, 1.0);
    if (reversed) {
        if (ratio <= 0.30f) return err;
        if (ratio <= 0.60f) return tertiary;
        return primary;
    }
    if (ratio > 0.90f) return err;
    if (ratio > 0.60f) return tertiary;
    return primary;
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

// Expressive Material 3 scalloped badge shape around each Material Symbol icon
void draw_m3_shape(cairo_t* cr, double cx, double cy, double r, int lobes, double wobble, const Rgba& fill) {
    cairo_save(cr);
    cairo_new_path(cr);
    const int steps = 48;
    for (int i = 0; i <= steps; ++i) {
        double a = (2.0 * kPi * i) / steps;
        double rad = r * (1.0 + wobble * std::cos(lobes * a));
        double px = cx + rad * std::cos(a);
        double py = cy + rad * std::sin(a);
        if (i == 0) cairo_move_to(cr, px, py);
        else cairo_line_to(cr, px, py);
    }
    cairo_close_path(cr);
    cairo_set_source_rgba(cr, fill.r, fill.g, fill.b, fill.a);
    cairo_fill(cr);
    cairo_restore(cr);
}

void draw_text(cairo_t* cr, const char* text, const char* font_desc, double x, double y,
               const Rgba& col, bool align_right = false, bool center_xy = false, double max_width = -1.0) {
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
    double dx = center_xy ? (x - tw * 0.5) : (align_right ? (x - tw) : x);
    double dy = center_xy ? (y - th * 0.5) : y;
    cairo_move_to(cr, dx, dy);
    cairo_set_source_rgba(cr, col.r, col.g, col.b, col.a);
    pango_cairo_show_layout(cr, layout);
    g_object_unref(layout);
}

// Draws crisp Material Symbols ligature glyph inside a circular/scalloped progress ring
void draw_bar_chip(cairo_t* cr, double cx, double cy, float pct, const Rgba& col, const char* icon_ligature, const char* val_text) {
    const double r = 9.5;
    // Translucent dark-tinted disc
    cairo_new_sub_path(cr);
    cairo_arc(cr, cx, cy, r, 0.0, 2.0 * kPi);
    cairo_set_source_rgba(cr, 1.0, 1.0, 1.0, 0.14);
    cairo_fill(cr);

    // Clipped progress fill arc
    float c = std::clamp(pct, 0.0f, 1.0f);
    if (c > 0.01f) {
        cairo_new_sub_path(cr);
        cairo_arc(cr, cx, cy, r - 0.5, -kPi * 0.5, -kPi * 0.5 + c * 2.0 * kPi);
        cairo_set_source_rgba(cr, col.r, col.g, col.b, 0.92);
        cairo_set_line_width(cr, 2.1);
        cairo_stroke(cr);
    }

    // Real Material Symbol glyph
    draw_text(cr, icon_ligature, "Material Symbols Rounded 11", cx, cy + 0.5,
              { 1.0, 1.0, 1.0, 0.96 }, false, true);

    // Crisp tabular value right next to icon
    draw_text(cr, val_text, "Google Sans Flex,Sans Medium 9.5", cx + 13.0, cy - 7.5,
              { 1.0, 1.0, 1.0, 0.96 });
}

void draw_resource_card(cairo_t* cr, double x, double y, double w, double h,
                        const char* label, const char* icon_ligature, int shape_lobes, double shape_wobble,
                        const char* value_text, const char* sublabel,
                        float progress, const Rgba& accent, const HyprlithicThemeColors& t, bool critical, double alpha) {
    // Soft M3 SurfaceContainerLow frosted inner tile (keeps glass refraction visible behind!)
    cairo_save(cr);
    rounded_rect(cr, x, y, w, h, 16.0);
    cairo_set_source_rgba(cr, t.surface_low[0] * 0.35, t.surface_low[1] * 0.35, t.surface_low[2] * 0.35, 0.46 * alpha);
    cairo_fill_preserve(cr);
    if (critical) {
        cairo_set_source_rgba(cr, t.error[0], t.error[1], t.error[2], 0.92 * alpha);
        cairo_set_line_width(cr, 1.6);
    } else {
        cairo_set_source_rgba(cr, 1.0, 1.0, 1.0, 0.14 * alpha);
        cairo_set_line_width(cr, 1.0);
    }
    cairo_stroke(cr);
    cairo_restore(cr);

    // M3 Expressive shape + real Material Symbol icon top-left
    const Rgba badge_bg{ accent.r, accent.g, accent.b, 0.22 * alpha };
    draw_m3_shape(cr, x + 26.0, y + 23.0, 13.0, shape_lobes, shape_wobble, badge_bg);
    draw_text(cr, icon_ligature, "Material Symbols Rounded 14", x + 26.0, y + 23.5,
              { accent.r, accent.g, accent.b, alpha }, false, true);

    // Big bold headline value top-right
    draw_text(cr, value_text, "Google Sans Flex,Sans Bold 13.5", x + w - 12.0, y + 11.0,
              { t.on_surface[0], t.on_surface[1], t.on_surface[2], alpha }, true);

    // Label + sublabel
    draw_text(cr, label, "Google Sans Flex,Sans Medium 10", x + 12.0, y + 43.0,
              { t.on_surface[0], t.on_surface[1], t.on_surface[2], alpha }, false, false, w - 24.0);
    draw_text(cr, sublabel, "Google Sans Flex,Sans 8", x + 12.0, y + 59.0,
              { t.on_surface_variant[0], t.on_surface_variant[1], t.on_surface_variant[2], 0.88 * alpha }, false, false, w - 24.0);

    // Smooth rounded progress bar
    const double bx = x + 12.0;
    const double by = y + h - 15.0;
    const double bw = w - 24.0;
    const double bh = 6.0;
    rounded_rect(cr, bx, by, bw, bh, 3.0);
    cairo_set_source_rgba(cr, accent.r, accent.g, accent.b, 0.22 * alpha);
    cairo_fill(cr);

    float clamped = std::clamp(progress, 0.0f, 1.0f);
    double fill_w = clamped > 0.005f ? std::max(6.0, bw * clamped) : 0.0;
    if (fill_w > 0.0) {
        rounded_rect(cr, bx, by, fill_w, bh, 3.0);
        cairo_set_source_rgba(cr, accent.r, accent.g, accent.b, 0.96 * alpha);
        cairo_fill(cr);
    }
}

double ease_out_cubic(double t) {
    double u = 1.0 - std::clamp(t, 0.0, 1.0);
    return 1.0 - u * u * u;
}

} // namespace

bool render_resources_ui_rgba(
    const HyprlithicTelemetryView& v,
    uint32_t width,
    uint32_t height,
    std::vector<uint8_t>& out_rgba,
    ResourcesLayoutResult& out_layout
) {
    if (width == 0 || height == 0) return false;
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

    out_layout = {};
    const auto& t = v.theme;

    // 1. Top Bar Liquid Glass Pill (actual glass refraction is drawn underneath by liquidLens.frag!)
    const double pill_h = 36.0;
    const double pill_w = std::min(static_cast<double>(iw) - 16.0, 520.0);
    const double pill_x = static_cast<double>(iw) - pill_w - 8.0;
    const double pill_y = 6.0;
    out_layout.pill_rect = { static_cast<int>(pill_x), static_cast<int>(pill_y),
                             static_cast<int>(pill_w), static_cast<int>(pill_h) };
    out_layout.pill_glass = { static_cast<float>(pill_x), static_cast<float>(pill_y),
                              static_cast<float>(pill_w), static_cast<float>(pill_h),
                              18.0f, 1.0f };

    struct Chip {
        float pct;
        Rgba col;
        const char* icon;
        char text[32];
    };
    Chip chips[9]{};
    int n_chips = 0;
    auto push = [&](float pct, bool rev, const char* icon, const char* txt) {
        if (n_chips >= 9) return;
        chips[n_chips].pct = pct;
        chips[n_chips].col = usage_color(pct, t, rev);
        chips[n_chips].icon = icon;
        std::snprintf(chips[n_chips].text, sizeof(chips[n_chips].text), "%s", txt);
        n_chips++;
    };

    char b[32];
    std::snprintf(b, sizeof(b), "%.0f", v.ram_ratio * 100.0f);
    push(v.ram_ratio, false, "memory", b);
    std::snprintf(b, sizeof(b), "%.0f", v.cpu_ratio * 100.0f);
    push(v.cpu_ratio, false, "planner_review", b);
    std::snprintf(b, sizeof(b), "%.0f", v.cpu_temp_c);
    push(std::clamp(v.cpu_temp_c / 100.0f, 0.0f, 1.0f), false, "thermostat", b);
    std::snprintf(b, sizeof(b), "%.0f", v.disk_ratio * 100.0f);
    push(v.disk_ratio, false, "hard_drive", b);
    std::snprintf(b, sizeof(b), "%.0f", v.swap_ratio * 100.0f);
    push(v.swap_ratio, false, "swap_horiz", b);
    if (v.igpu_available) {
        std::snprintf(b, sizeof(b), "%.0f", v.igpu_ratio * 100.0f);
        push(v.igpu_ratio, false, "developer_board", b);
    }
    if (v.dgpu_available) {
        if (v.dgpu_suspended) push(0.0f, false, "videogame_asset", "zzz");
        else {
            std::snprintf(b, sizeof(b), "%.0f", v.dgpu_ratio * 100.0f);
            push(v.dgpu_ratio, false, "videogame_asset", b);
        }
    }
    if (v.bat_available) {
        std::snprintf(b, sizeof(b), "%.0f", v.bat_ratio * 100.0f);
        push(v.bat_ratio, true, v.bat_ratio <= 0.30f ? "battery_alert" : "battery_full", b);
    }
    push(v.net_ratio, false, "speed", v.net_compact[0] ? v.net_compact : "0 Kb");

    double cx = pill_x + 20.0;
    const double cy = pill_y + pill_h * 0.5;
    for (int i = 0; i < n_chips; ++i) {
        draw_bar_chip(cr, cx, cy, chips[i].pct, chips[i].col, chips[i].icon, chips[i].text);
        cx += (i == n_chips - 1) ? 62.0 : 52.0;
    }

    // 2. Animated 2x4 Resources Popup
    const double anim = ease_out_cubic(v.popup_anim);
    if (anim > 0.01 && ih >= 460) {
        const double card_w = 152.0;
        const double card_h = 92.0;
        const double gap = 6.0;
        const double pad = 10.0;
        const double btn_h = 34.0;
        const double pop_w = pad * 2.0 + card_w * 2.0 + gap;
        const double pop_h = pad * 2.0 + card_h * 4.0 + gap * 4.0 + btn_h;
        const double pop_x = std::max(8.0, static_cast<double>(iw) - pop_w - 8.0);
        const double pop_y = pill_y + pill_h + 10.0 - (1.0 - anim) * 10.0;

        out_layout.has_popup_glass = true;
        out_layout.popup_glass = { static_cast<float>(pop_x), static_cast<float>(pop_y),
                                   static_cast<float>(pop_w), static_cast<float>(pop_h),
                                   22.0f, static_cast<float>(anim) };

        cairo_save(cr);
        const double scale = 0.94 + 0.06 * anim;
        const double pivot_x = pop_x + pop_w * 0.5;
        const double pivot_y = pop_y;
        cairo_translate(cr, pivot_x, pivot_y);
        cairo_scale(cr, scale, scale);
        cairo_translate(cr, -pivot_x, -pivot_y);

        const double col0 = pop_x + pad;
        const double col1 = col0 + card_w + gap;
        const double r0 = pop_y + pad;
        const double r1 = r0 + card_h + gap;
        const double r2 = r1 + card_h + gap;
        const double r3 = r2 + card_h + gap;

        char val[48], sub[80];

        std::snprintf(val, sizeof(val), "%.0f%%", v.ram_ratio * 100.0f);
        std::snprintf(sub, sizeof(sub), "%.1f GB / %.1f GB", v.ram_used_gb, v.ram_total_gb);
        draw_resource_card(cr, col0, r0, card_w, card_h, "RAM", "memory", 4, 0.16, val, sub,
                           v.ram_ratio, usage_color(v.ram_ratio, t), t, v.ram_ratio > 0.90f, anim);

        std::snprintf(val, sizeof(val), "%.0f%%", v.swap_ratio * 100.0f);
        std::snprintf(sub, sizeof(sub), "%.1f GB / %.1f GB", v.swap_used_gb, v.swap_total_gb);
        draw_resource_card(cr, col1, r0, card_w, card_h, "Swap", "swap_horiz", 2, 0.12, val, sub,
                           v.swap_ratio, usage_color(v.swap_ratio, t), t, v.swap_ratio > 0.90f, anim);

        std::snprintf(val, sizeof(val), "%.0f%%", v.cpu_ratio * 100.0f);
        std::snprintf(sub, sizeof(sub), "%.0f°C", v.cpu_temp_c);
        draw_resource_card(cr, col0, r1, card_w, card_h, "CPU", "planner_review", 6, 0.10, val, sub,
                           v.cpu_ratio, usage_color(v.cpu_ratio, t), t, v.cpu_ratio > 0.90f, anim);

        std::snprintf(val, sizeof(val), "%.0f%%", v.disk_ratio * 100.0f);
        std::snprintf(sub, sizeof(sub), "%.1f GB / %.1f GB", v.disk_used_gb, v.disk_total_gb);
        draw_resource_card(cr, col1, r1, card_w, card_h, "Disk", "hard_drive", 12, 0.0, val, sub,
                           v.disk_ratio, usage_color(v.disk_ratio, t), t, v.disk_ratio > 0.90f, anim);

        if (v.igpu_available) {
            std::snprintf(val, sizeof(val), "%.0f%%", v.igpu_ratio * 100.0f);
            std::snprintf(sub, sizeof(sub), "%.0f°C", v.igpu_temp_c);
        } else {
            std::snprintf(val, sizeof(val), "--");
            std::snprintf(sub, sizeof(sub), "Unavailable");
        }
        draw_resource_card(cr, col0, r2, card_w, card_h, "iGPU", "developer_board", 2, 0.18, val, sub,
                           v.igpu_ratio, usage_color(v.igpu_ratio, t), t, v.igpu_available && v.igpu_ratio > 0.90f, anim);

        if (!v.dgpu_available) std::snprintf(val, sizeof(val), "--");
        else if (v.dgpu_suspended) std::snprintf(val, sizeof(val), "zzz");
        else std::snprintf(val, sizeof(val), "%.0f%%", v.dgpu_ratio * 100.0f);
        draw_resource_card(cr, col1, r2, card_w, card_h, "dGPU", "videogame_asset", 4, 0.14, val,
                           v.dgpu_sublabel[0] ? v.dgpu_sublabel : "--",
                           v.dgpu_ratio, usage_color(v.dgpu_ratio, t), t,
                           v.dgpu_available && !v.dgpu_suspended && v.dgpu_ratio > 0.90f, anim);

        if (v.bat_available) std::snprintf(val, sizeof(val), "%.0f%%", v.bat_ratio * 100.0f);
        else std::snprintf(val, sizeof(val), "--");
        draw_resource_card(cr, col0, r3, card_w, card_h, "Battery",
                           v.bat_ratio <= 0.30f ? "battery_alert" : "battery_full",
                           12, 0.08, val, v.bat_sublabel[0] ? v.bat_sublabel : "--",
                           v.bat_available ? v.bat_ratio : 0.0f,
                           usage_color(v.bat_ratio, t, true), t,
                           v.bat_available && v.bat_ratio <= 0.30f, anim);

        draw_resource_card(cr, col1, r3, card_w, card_h, "Network", "speed", 4, 0.06,
                           v.net_total[0] ? v.net_total : "0 Kbps",
                           v.net_sublabel[0] ? v.net_sublabel : "↓ 0 Kbps · ↑ 0 Kbps",
                           v.net_ratio, from_rgb(t.primary), t, false, anim);

        // Animated hoverable Free RAM -> Swap button
        const double bx = pop_x + pad;
        const double by = r3 + card_h + gap;
        const double bw = pop_w - pad * 2.0;
        const double h_amt = std::clamp(static_cast<double>(v.reclaim_hover), 0.0, 1.0);
        rounded_rect(cr, bx, by, bw, btn_h, 12.0);
        cairo_set_source_rgba(cr,
            t.primary[0] * (0.14 + 0.16 * h_amt),
            t.primary[1] * (0.14 + 0.16 * h_amt),
            t.primary[2] * (0.14 + 0.16 * h_amt),
            (0.42 + 0.25 * h_amt) * anim);
        cairo_fill_preserve(cr);
        cairo_set_source_rgba(cr, t.primary[0], t.primary[1], t.primary[2], (0.28 + 0.35 * h_amt) * anim);
        cairo_set_line_width(cr, 1.0);
        cairo_stroke(cr);

        draw_text(cr, "swap_horiz", "Material Symbols Rounded 13", bx + 20.0, by + btn_h * 0.5 + 0.5,
                  { t.primary[0], t.primary[1], t.primary[2], anim }, false, true);
        draw_text(cr, v.reclaim_label[0] ? v.reclaim_label : "Free RAM → Swap",
                  "Google Sans Flex,Sans Medium 10", bx + 36.0, by + 9.0,
                  { t.on_surface[0], t.on_surface[1], t.on_surface[2], anim });

        cairo_restore(cr);

        out_layout.reclaim_btn = { static_cast<int>(bx), static_cast<int>(by),
                                   static_cast<int>(bw), static_cast<int>(btn_h) };
    }

    cairo_destroy(cr);
    cairo_surface_destroy(surf);

    out_rgba.resize(static_cast<size_t>(iw) * static_cast<size_t>(ih) * 4u);
    for (int y = 0; y < ih; ++y) {
        const uint8_t* src_row = bgra.data() + static_cast<size_t>(y) * static_cast<size_t>(stride);
        uint8_t* dst_row = out_rgba.data() + static_cast<size_t>(y) * static_cast<size_t>(iw) * 4u;
        for (int x = 0; x < iw; ++x) {
            dst_row[x * 4 + 0] = src_row[x * 4 + 2];
            dst_row[x * 4 + 1] = src_row[x * 4 + 1];
            dst_row[x * 4 + 2] = src_row[x * 4 + 0];
            dst_row[x * 4 + 3] = src_row[x * 4 + 3];
        }
    }
    return true;
}

} // namespace hyprlithic::render
