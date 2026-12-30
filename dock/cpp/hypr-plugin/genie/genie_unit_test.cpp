#include "genie_math.hpp"

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <limits>
#include <string_view>

namespace {

int g_failures = 0;

void check(bool cond, std::string_view msg) {
    if (!cond) {
        std::fprintf(stderr, "FAIL: %.*s\n", static_cast<int>(msg.size()), msg.data());
        ++g_failures;
    }
}

bool approx(double a, double b, double eps = 1e-3) {
    return std::fabs(a - b) <= eps;
}

bool rect_approx(const genie::Rect& a, const genie::Rect& b, double eps = 1e-2) {
    return approx(a.x, b.x, eps) && approx(a.y, b.y, eps) && approx(a.w, b.w, eps) && approx(a.h, b.h, eps);
}

void validate_mesh_invariants(const genie::GenieParams& params, const genie::GenieMesh& mesh, const genie::Rect& union_box, const char* label) {
    check(!mesh.strips.empty(), label);
    check(mesh.vertices.size() == (mesh.strips.size() - 1) * 6, "vertex count matches 6*strip_count");
    check(mesh.bounds.is_finite(), "bounds finite");

    constexpr double kBoundTol = 0.5;
    for (std::size_t i = 0; i < mesh.strips.size(); ++i) {
        const auto& s = mesh.strips[i];
        check(std::isfinite(s.flow_pos) && std::isfinite(s.cross_min) && std::isfinite(s.cross_max) && std::isfinite(s.cross_span),
              "strip sample finite");
        check(s.cross_span > 0.0, "strip width strictly positive");
        check(approx(s.cross_max - s.cross_min, s.cross_span, 1e-6), "cross_span matches cross_max - cross_min");

        if (i > 0) {
            const auto& prev = mesh.strips[i - 1];
            switch (params.edge) {
                case genie::DockEdge::Bottom:
                case genie::DockEdge::Right:
                    check(s.flow_pos > prev.flow_pos, "flow axis strictly increasing");
                    break;
                case genie::DockEdge::Top:
                case genie::DockEdge::Left:
                    check(s.flow_pos < prev.flow_pos, "flow axis strictly decreasing");
                    break;
            }
        }
    }

    for (const auto& v : mesh.vertices) {
        check(std::isfinite(v.x) && std::isfinite(v.y) && std::isfinite(v.u) && std::isfinite(v.v), "vertex finite");
        check(v.x >= union_box.x - kBoundTol && v.x <= union_box.right() + kBoundTol, "vertex x inside union bounds");
        check(v.y >= union_box.y - kBoundTol && v.y <= union_box.bottom() + kBoundTol, "vertex y inside union bounds");
        check(v.u >= -1e-6F && v.u <= 1.0F + 1e-6F, "vertex u in [0,1]");
        check(v.v >= -1e-6F && v.v <= 1.0F + 1e-6F, "vertex v in [0,1]");
    }
}

void test_edge(genie::DockEdge edge, const char* name) {
    const genie::Rect monitor{0.0, 0.0, 1920.0, 1080.0};
    const genie::Rect win{260.0, 180.0, 960.0, 620.0};
    const genie::Rect icon = genie::fallback_icon_rect(monitor, edge, 56.0, 14.0);
    const genie::GenieParams params{
        .window = win,
        .icon   = icon,
        .edge   = edge,
    };
    const genie::Rect ubox = genie::union_rect(win, icon);

    // Exact endpoints for minimize (0 -> 1)
    const auto m0 = genie::evaluate_minimize(params, 0.0, 48);
    const auto m1 = genie::evaluate_minimize(params, 1.0, 48);
    check(rect_approx(m0.bounds, win), "minimize t=0 matches window rect");
    check(rect_approx(m1.bounds, icon), "minimize t=1 matches icon rect");

    // Exact endpoints for restore (0 -> 1 maps icon -> window)
    const auto r0 = genie::evaluate_restore(params, 0.0, 48);
    const auto r1 = genie::evaluate_restore(params, 1.0, 48);
    check(rect_approx(r0.bounds, icon), "restore t=0 matches icon rect");
    check(rect_approx(r1.bounds, win), "restore t=1 matches window rect");

    // Sweep t in [0, 1] checking monotonicity, bounds, zero NaN, and smoothness (bounded step deltas).
    constexpr int kSteps = 100;
    genie::GenieMesh prev = genie::evaluate_minimize(params, 0.0, 48);
    for (int i = 0; i <= kSteps; ++i) {
        const double t    = static_cast<double>(i) / static_cast<double>(kSteps);
        const auto   mesh = genie::evaluate_minimize(params, t, 48);
        validate_mesh_invariants(params, mesh, ubox, name);

        // Exact reversibility with restore(1 - t)
        const auto rev = genie::evaluate_restore(params, 1.0 - t, 48);
        check(rect_approx(mesh.bounds, rev.bounds, 1e-3), "minimize(t) == restore(1 - t)");

        if (i > 0) {
            // Derivative continuity proxy: bounded per-step movement across all strips.
            double max_delta = 0.0;
            for (std::size_t k = 0; k < mesh.strips.size(); ++k) {
                max_delta = std::max(max_delta, std::fabs(mesh.strips[k].flow_pos - prev.strips[k].flow_pos));
                max_delta = std::max(max_delta, std::fabs(mesh.strips[k].cross_min - prev.strips[k].cross_min));
                max_delta = std::max(max_delta, std::fabs(mesh.strips[k].cross_max - prev.strips[k].cross_max));
            }
            check(max_delta < 80.0, "no jump discontinuity across adjacent t samples");
        }
        prev = mesh;
    }

    // Verify S-curve funnel actually pinches dock-facing edge strictly narrower than far edge at mid-animation.
    const auto mid = genie::evaluate_minimize(params, 0.45, 48);
    check(mid.strips.back().cross_span < mid.strips.front().cross_span,
          "mid-animation dock-facing strip is narrower than far strip");
}

void test_smoothstep_derivatives() {
    check(approx(genie::smootherstep(0.0), 0.0, 1e-12), "smootherstep(0) == 0");
    check(approx(genie::smootherstep(1.0), 1.0, 1e-12), "smootherstep(1) == 1");
    check(approx(genie::smootherstep(0.5), 0.5, 1e-12), "smootherstep(0.5) == 0.5");
    check(approx(genie::smootherstep_deriv(0.0), 0.0, 1e-12), "smootherstep'(0) == 0");
    check(approx(genie::smootherstep_deriv(1.0), 0.0, 1e-12), "smootherstep'(1) == 0");
    check(approx(genie::smootherstep_deriv(0.5), 1.875, 1e-12), "smootherstep'(0.5) == 1.875");

    // Finite-difference check against analytical derivative.
    constexpr double eps = 1e-6;
    for (int i = 1; i < 100; ++i) {
        const double z  = static_cast<double>(i) / 100.0;
        const double fd = (genie::smootherstep(z + eps) - genie::smootherstep(z - eps)) / (2.0 * eps);
        check(approx(fd, genie::smootherstep_deriv(z), 1e-5), "smootherstep derivative matches finite diff");
    }
}

void test_degenerate_and_nan_inputs() {
    const double nan = std::numeric_limits<double>::quiet_NaN();
    const double inf = std::numeric_limits<double>::infinity();

    const genie::GenieParams bad{
        .window = {nan, 100.0, -50.0, 0.0},
        .icon   = {inf, -inf, -10.0, nan},
        .edge   = genie::DockEdge::Bottom,
    };
    for (double t : {nan, -inf, inf, -2.0, 0.0, 0.5, 1.0, 3.0}) {
        const auto m = genie::evaluate_genie_mesh(bad, t, 24);
        check(m.bounds.is_finite(), "degenerate/NaN input yields finite bounds");
        for (const auto& s : m.strips) {
            check(std::isfinite(s.flow_pos) && std::isfinite(s.cross_span) && s.cross_span > 0.0,
                  "degenerate/NaN input yields strictly positive finite strips");
        }
        for (const auto& v : m.vertices) {
            check(std::isfinite(v.x) && std::isfinite(v.y) && std::isfinite(v.u) && std::isfinite(v.v),
                  "degenerate/NaN input yields finite vertices");
        }
    }

    // Icon placed behind window (inverted relative layout) must still stay monotonic and positive.
    const genie::GenieParams inverted{
        .window = {400.0, 700.0, 600.0, 300.0},
        .icon   = {680.0, 40.0, 48.0, 48.0},
        .edge   = genie::DockEdge::Bottom,
    };
    const auto ubox = genie::union_rect(inverted.window, inverted.icon);
    for (int i = 0; i <= 20; ++i) {
        const auto m = genie::evaluate_minimize(inverted, static_cast<double>(i) / 20.0, 32);
        validate_mesh_invariants(inverted, m, ubox, "inverted");
    }
}

void test_endpoint_exact_with_zero_strip_count() {
    const genie::GenieParams params{
        .window = {100.0, 100.0, 800.0, 500.0},
        .icon   = {900.0, 1020.0, 48.0, 48.0},
        .edge   = genie::DockEdge::Bottom,
    };
    const auto m = genie::evaluate_genie_mesh(params, 0.5, 0);
    check(m.strips.size() == 2 && m.vertices.size() == 6, "strip_count=0 clamps cleanly to 1 strip");
}

} // namespace

int main() {
    test_smoothstep_derivatives();
    test_edge(genie::DockEdge::Bottom, "bottom");
    test_edge(genie::DockEdge::Top, "top");
    test_edge(genie::DockEdge::Left, "left");
    test_edge(genie::DockEdge::Right, "right");
    test_degenerate_and_nan_inputs();
    test_endpoint_exact_with_zero_strip_count();

    if (g_failures != 0) {
        std::fprintf(stderr, "genie_unit_test FAILED (%d failures)\n", g_failures);
        return EXIT_FAILURE;
    }

    std::printf("genie_unit_test PASSED (all 4 edges, endpoints, monotonicity, derivatives, NaN-safety)\n");
    return EXIT_SUCCESS;
}
