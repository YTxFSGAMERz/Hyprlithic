#pragma once

#include <cstddef>
#include <cstdint>
#include <vector>

namespace genie {

enum class DockEdge : uint8_t {
    Bottom = 0,
    Top    = 1,
    Left   = 2,
    Right  = 3,
};

struct Rect {
    double x = 0.0;
    double y = 0.0;
    double w = 0.0;
    double h = 0.0;

    [[nodiscard]] bool is_finite() const noexcept;
    [[nodiscard]] double right() const noexcept { return x + w; }
    [[nodiscard]] double bottom() const noexcept { return y + h; }
};

struct GenieParams {
    Rect     window{};
    Rect     icon{};
    DockEdge edge        = DockEdge::Bottom;
    double   phase1_end  = 0.55; // Cross-axis pinch completes by this normalized t.
    double   slide_start = 0.28; // Far edge begins accelerating toward icon at this t.
    double   near_end    = 0.58; // Near edge arrives at icon edge by this t.
};

struct StripSample {
    double s          = 0.0; // Normalized source coordinate in [0, 1] (0 = far edge, 1 = near edge).
    double flow_pos   = 0.0; // Screen coordinate along flow axis (y for Top/Bottom, x for Left/Right).
    double cross_min  = 0.0; // Minimum screen coordinate along cross axis (x for Top/Bottom, y for Left/Right).
    double cross_max  = 0.0; // Maximum screen coordinate along cross axis.
    double cross_span = 0.0; // Strictly positive width/height = cross_max - cross_min.
};

struct MeshVertex {
    float x = 0.0F;
    float y = 0.0F;
    float u = 0.0F;
    float v = 0.0F;
};

struct GenieMesh {
    std::vector<StripSample> strips;   // strip_count + 1 boundary samples
    std::vector<MeshVertex>  vertices; // strip_count * 6 vertices (GL_TRIANGLES)
    Rect                     bounds{}; // Tight bounding box of evaluated vertices
    double                   t = 0.0;  // Sanitized progress in [0, 1]
};

// Quintic smootherstep on [0, 1] with zero 1st and 2nd derivatives at endpoints.
[[nodiscard]] double smootherstep(double z) noexcept;
[[nodiscard]] double smootherstep_deriv(double z) noexcept;

// Sanitize any float/double progress (NaN/inf/out-of-range) into [0, 1].
[[nodiscard]] double sanitize_t(double t) noexcept;

// Compute union of two rectangles (sanitizing negative/NaN sizes safely).
[[nodiscard]] Rect union_rect(const Rect& a, const Rect& b) noexcept;

// Compute safe edge-center fallback icon rect on a monitor rect.
[[nodiscard]] Rect fallback_icon_rect(const Rect& monitor, DockEdge edge, double icon_size = 48.0, double margin = 12.0) noexcept;

// Core two-phase S-curve horizontal-strip funnel evaluation.
//   t = 0.0 -> exact window rect
//   t = 1.0 -> exact icon rect
[[nodiscard]] GenieMesh evaluate_genie_mesh(const GenieParams& params, double t, std::size_t strip_count = 48);

// Convenience wrappers:
//   minimize: progress 0 -> 1 maps window -> icon
//   restore:  progress 0 -> 1 maps icon -> window (exact time reversal: evaluate(1 - progress))
[[nodiscard]] inline GenieMesh evaluate_minimize(const GenieParams& params, double progress, std::size_t strip_count = 48) {
    return evaluate_genie_mesh(params, sanitize_t(progress), strip_count);
}

[[nodiscard]] inline GenieMesh evaluate_restore(const GenieParams& params, double progress, std::size_t strip_count = 48) {
    return evaluate_genie_mesh(params, 1.0 - sanitize_t(progress), strip_count);
}

} // namespace genie
