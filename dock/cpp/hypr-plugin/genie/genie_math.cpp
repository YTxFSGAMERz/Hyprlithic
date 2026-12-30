#include "genie_math.hpp"

#include <algorithm>
#include <cmath>

namespace genie {

namespace {

constexpr double kMinExtent = 1e-4;
constexpr std::size_t kMinStrips = 1;
constexpr std::size_t kMaxStrips = 256;

[[nodiscard]] double finite_or(double v, double fallback) noexcept {
    return std::isfinite(v) ? v : fallback;
}

[[nodiscard]] double clamp01(double v) noexcept {
    if (!std::isfinite(v)) {
        return 0.0;
    }
    return std::clamp(v, 0.0, 1.0);
}

[[nodiscard]] double lerp(double a, double b, double t) noexcept {
    return a + (b - a) * t;
}

[[nodiscard]] Rect sanitize_rect(const Rect& r) noexcept {
    Rect out;
    out.x = finite_or(r.x, 0.0);
    out.y = finite_or(r.y, 0.0);
    out.w = std::max(finite_or(r.w, kMinExtent), kMinExtent);
    out.h = std::max(finite_or(r.h, kMinExtent), kMinExtent);
    return out;
}

// Canonical frame:
//   u is the cross-axis (strip width axis).
//   p is the signed flow axis oriented so that moving toward the dock edge INCREASES p.
struct CanonicalRect {
    double u0 = 0.0;
    double u1 = 0.0;
    double p0 = 0.0; // Edge furthest from dock
    double p1 = 0.0; // Edge closest to dock (p1 > p0)
};

[[nodiscard]] CanonicalRect to_canonical(const Rect& r, DockEdge edge) noexcept {
    switch (edge) {
        case DockEdge::Bottom:
            return {r.x, r.x + r.w, r.y, r.y + r.h};
        case DockEdge::Top:
            return {r.x, r.x + r.w, -(r.y + r.h), -r.y};
        case DockEdge::Right:
            return {r.y, r.y + r.h, r.x, r.x + r.w};
        case DockEdge::Left:
            return {r.y, r.y + r.h, -(r.x + r.w), -r.x};
    }
    return {r.x, r.x + r.w, r.y, r.y + r.h};
}

[[nodiscard]] double flow_to_screen(double p, DockEdge edge) noexcept {
    switch (edge) {
        case DockEdge::Bottom:
        case DockEdge::Right:
            return p;
        case DockEdge::Top:
        case DockEdge::Left:
            return -p;
    }
    return p;
}

// Source UV coordinate corresponding to canonical strip parameter s in [0, 1].
// s = 0 is the edge furthest from the dock; s = 1 is closest to the dock.
[[nodiscard]] double s_to_uv(double s, DockEdge edge) noexcept {
    switch (edge) {
        case DockEdge::Bottom:
        case DockEdge::Right:
            return s;
        case DockEdge::Top:
        case DockEdge::Left:
            return 1.0 - s;
    }
    return s;
}

[[nodiscard]] MeshVertex make_vertex(double cross_coord, double flow_coord, double cross_uv, double flow_uv, DockEdge edge) noexcept {
    switch (edge) {
        case DockEdge::Bottom:
        case DockEdge::Top:
            return {
                static_cast<float>(cross_coord),
                static_cast<float>(flow_coord),
                static_cast<float>(cross_uv),
                static_cast<float>(flow_uv),
            };
        case DockEdge::Left:
        case DockEdge::Right:
            return {
                static_cast<float>(flow_coord),
                static_cast<float>(cross_coord),
                static_cast<float>(flow_uv),
                static_cast<float>(cross_uv),
            };
    }
    return {};
}

} // namespace

bool Rect::is_finite() const noexcept {
    return std::isfinite(x) && std::isfinite(y) && std::isfinite(w) && std::isfinite(h);
}

double smootherstep(double z) noexcept {
    const double c = clamp01(z);
    return c * c * c * (c * (c * 6.0 - 15.0) + 10.0);
}

double smootherstep_deriv(double z) noexcept {
    if (!std::isfinite(z) || z <= 0.0 || z >= 1.0) {
        return 0.0;
    }
    return 30.0 * z * z * (z - 1.0) * (z - 1.0);
}

double sanitize_t(double t) noexcept {
    return clamp01(t);
}

Rect union_rect(const Rect& a, const Rect& b) noexcept {
    const Rect ra = sanitize_rect(a);
    const Rect rb = sanitize_rect(b);
    const double x0 = std::min(ra.x, rb.x);
    const double y0 = std::min(ra.y, rb.y);
    const double x1 = std::max(ra.right(), rb.right());
    const double y1 = std::max(ra.bottom(), rb.bottom());
    return {x0, y0, std::max(x1 - x0, kMinExtent), std::max(y1 - y0, kMinExtent)};
}

Rect fallback_icon_rect(const Rect& monitor, DockEdge edge, double icon_size, double margin) noexcept {
    const Rect mon = sanitize_rect(monitor);
    const double sz = std::clamp(finite_or(icon_size, 48.0), 8.0, std::min(mon.w, mon.h));
    const double m  = std::max(finite_or(margin, 12.0), 0.0);

    switch (edge) {
        case DockEdge::Bottom:
            return {mon.x + (mon.w - sz) * 0.5, mon.y + mon.h - sz - m, sz, sz};
        case DockEdge::Top:
            return {mon.x + (mon.w - sz) * 0.5, mon.y + m, sz, sz};
        case DockEdge::Left:
            return {mon.x + m, mon.y + (mon.h - sz) * 0.5, sz, sz};
        case DockEdge::Right:
            return {mon.x + mon.w - sz - m, mon.y + (mon.h - sz) * 0.5, sz, sz};
    }
    return {mon.x + (mon.w - sz) * 0.5, mon.y + mon.h - sz - m, sz, sz};
}

GenieMesh evaluate_genie_mesh(const GenieParams& params, double t_raw, std::size_t strip_count) {
    const double t = sanitize_t(t_raw);
    const std::size_t strips = std::clamp(strip_count, kMinStrips, kMaxStrips);

    const Rect win  = sanitize_rect(params.window);
    const Rect icon = sanitize_rect(params.icon);

    const CanonicalRect cw = to_canonical(win, params.edge);
    const CanonicalRect ci = to_canonical(icon, params.edge);

    const double phase1_end  = std::clamp(finite_or(params.phase1_end, 0.55), 0.15, 0.90);
    const double slide_start = std::clamp(finite_or(params.slide_start, 0.28), 0.05, 0.75);
    const double near_end    = std::clamp(finite_or(params.near_end, 0.58), 0.20, 0.95);

    // Phase 1/2 cross-axis funnel weights:
    //   g_pinch(t) drives the dock-facing end inward during phase 1.
    //   g_slide(t) pulls the far end into the funnel neck during phase 2.
    const double g_pinch = smootherstep(t / phase1_end);
    const double g_slide = smootherstep((t - slide_start) / (1.0 - slide_start));

    // Flow-axis near/far endpoint progress:
    // When icon's near edge is at or beyond window's far edge (normal dock layout),
    // the staggered C2 curves guarantee p_bot - p_top > 0 for every t in [0, 1].
    // Otherwise (icon placed completely behind window), fall back to synchronized
    // C2 interpolation so strips never invert or collapse to zero height.
    double t_far  = 0.0;
    double t_near = 0.0;
    if (ci.p1 >= cw.p0 && near_end <= 1.0 && slide_start >= 0.0) {
        t_near = smootherstep(t / near_end);
        t_far  = smootherstep((t - slide_start) / (1.0 - slide_start));
        // Enforce t_near >= t_far numerically in case caller customized near_end > slide_start aggressively.
        if (t_near < t_far) {
            const double sync = smootherstep(t);
            t_near            = sync;
            t_far             = sync;
        }
    } else {
        const double sync = smootherstep(t);
        t_near            = sync;
        t_far             = sync;
    }

    const double p_far  = lerp(cw.p0, ci.p0, t_far);
    double       p_near = lerp(cw.p1, ci.p1, t_near);
    if (p_near < p_far + kMinExtent) {
        p_near = p_far + kMinExtent;
    }

    GenieMesh mesh;
    mesh.t = t;
    mesh.strips.reserve(strips + 1);
    mesh.vertices.reserve(strips * 6);

    double min_x = 0.0;
    double min_y = 0.0;
    double max_x = 0.0;
    double max_y = 0.0;
    bool   first = true;

    auto expand_bounds = [&](const MeshVertex& v) noexcept {
        const double vx = static_cast<double>(v.x);
        const double vy = static_cast<double>(v.y);
        if (first) {
            min_x = max_x = vx;
            min_y = max_y = vy;
            first         = false;
        } else {
            min_x = std::min(min_x, vx);
            min_y = std::min(min_y, vy);
            max_x = std::max(max_x, vx);
            max_y = std::max(max_y, vy);
        }
    };

    for (std::size_t i = 0; i <= strips; ++i) {
        const double s = static_cast<double>(i) / static_cast<double>(strips);

        // S-curve spatial weighting: 0 at far edge, 1 at dock-facing edge.
        const double curve = smootherstep(s);
        // Convex combination of g_pinch and g_slide guarantees alpha in [0, 1],
        // exact 0 at t = 0, exact 1 at t = 1, and C2 continuity in both s and t.
        const double alpha = clamp01(g_pinch * curve + g_slide * (1.0 - curve));

        const double u0   = lerp(cw.u0, ci.u0, alpha);
        double       u1   = lerp(cw.u1, ci.u1, alpha);
        const double span = std::max(u1 - u0, kMinExtent);
        u1                = u0 + span;

        const double p          = lerp(p_far, p_near, s);
        const double flow_coord = flow_to_screen(p, params.edge);

        mesh.strips.push_back(StripSample{
            .s          = s,
            .flow_pos   = flow_coord,
            .cross_min  = u0,
            .cross_max  = u1,
            .cross_span = span,
        });
    }

    for (std::size_t i = 0; i < strips; ++i) {
        const StripSample& a = mesh.strips[i];
        const StripSample& b = mesh.strips[i + 1];

        const double uv_a = s_to_uv(a.s, params.edge);
        const double uv_b = s_to_uv(b.s, params.edge);

        const MeshVertex a0 = make_vertex(a.cross_min, a.flow_pos, 0.0, uv_a, params.edge);
        const MeshVertex a1 = make_vertex(a.cross_max, a.flow_pos, 1.0, uv_a, params.edge);
        const MeshVertex b0 = make_vertex(b.cross_min, b.flow_pos, 0.0, uv_b, params.edge);
        const MeshVertex b1 = make_vertex(b.cross_max, b.flow_pos, 1.0, uv_b, params.edge);

        // Two triangles per strip (GL_TRIANGLES).
        mesh.vertices.push_back(a0);
        mesh.vertices.push_back(a1);
        mesh.vertices.push_back(b1);

        mesh.vertices.push_back(a0);
        mesh.vertices.push_back(b1);
        mesh.vertices.push_back(b0);

        expand_bounds(a0);
        expand_bounds(a1);
        expand_bounds(b0);
        expand_bounds(b1);
    }

    if (!first) {
        mesh.bounds = {min_x, min_y, std::max(max_x - min_x, kMinExtent), std::max(max_y - min_y, kMinExtent)};
    } else {
        mesh.bounds = win;
    }

    return mesh;
}

} // namespace genie
