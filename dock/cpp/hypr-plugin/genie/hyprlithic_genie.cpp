#include "genie_math.hpp"

#include <GLES3/gl32.h>
#include <algorithm>
#include <array>
#include <cctype>
#include <chrono>
#include <cmath>
#include <cstdlib>
#include <format>
#include <fstream>
#include <optional>
#include <sstream>
#include <string>
#include <string_view>
#include <unordered_map>
#include <vector>

#include <src/desktop/view/window/Window.hpp>
#include <src/desktop/view/window/WindowEffectsController.hpp>
#include <src/desktop/view/window/WindowMetadata.hpp>
#include <src/event/EventBus.hpp>
#include <src/helpers/Color.hpp>
#include <src/helpers/time/Time.hpp>
#include <src/output/Monitor.hpp>
#include <src/plugins/HookSystem.hpp>
#include <src/plugins/PluginAPI.hpp>
#include <src/render/OpenGL.hpp>
#include <src/render/Renderer.hpp>
#include <src/render/gl/GLFramebuffer.hpp>
#include <src/render/transformer/Transformer.hpp>
#include <src/render/transformer/TransformerList.hpp>

namespace {

constexpr std::size_t kGenieStrips        = 48;
constexpr double      kDefaultDurationSec = 0.34;
constexpr double      kExtentsPadPx       = 2.0;

constexpr const char* kGenieVertShader = R"(#version 300 es
precision highp float;
layout(location = 0) in vec2 a_pos;
layout(location = 1) in vec2 a_uv;
out vec2 v_uv;
void main() {
    v_uv = a_uv;
    gl_Position = vec4(a_pos, 0.0, 1.0);
}
)";

constexpr const char* kGenieFragShader = R"(#version 300 es
precision highp float;
in vec2 v_uv;
uniform sampler2D u_tex;
uniform float u_alpha;
out vec4 frag_color;
void main() {
    frag_color = texture(u_tex, v_uv) * u_alpha;
}
)";

// ---------------------------------------------------------------------------
// Minimal dependency-free JSON icon rect map reader
// Supports:
//   1. {"edge":"bottom","icons":{"app_id":{"x":..,"y":..,"w":..,"h":..}}}
//   2. {"edge":"bottom","icons":[{"id":"app_id","x":..,"y":..,"w":..,"h":..}]}
//   3. {"app_id":{"x":..,"y":..,"w":..,"h":..}}
// ---------------------------------------------------------------------------

struct IconMapData {
    genie::DockEdge                              edge = genie::DockEdge::Bottom;
    std::unordered_map<std::string, genie::Rect> icons;
};

std::string to_lower_ascii(std::string_view s) {
    std::string out;
    out.reserve(s.size());
    for (unsigned char c : s) {
        out.push_back(static_cast<char>(std::tolower(c)));
    }
    return out;
}

std::optional<genie::DockEdge> parse_edge(std::string_view raw) {
    const std::string lower = to_lower_ascii(raw);
    if (lower == "bottom")
        return genie::DockEdge::Bottom;
    if (lower == "top")
        return genie::DockEdge::Top;
    if (lower == "left")
        return genie::DockEdge::Left;
    if (lower == "right")
        return genie::DockEdge::Right;
    return std::nullopt;
}

class MiniJson {
  public:
    explicit MiniJson(std::string_view input) : m_s(input) {}

    void skip_ws() noexcept {
        while (m_pos < m_s.size() && std::isspace(static_cast<unsigned char>(m_s[m_pos]))) {
            ++m_pos;
        }
    }

    char peek() noexcept {
        skip_ws();
        return m_pos < m_s.size() ? m_s[m_pos] : '\0';
    }

    bool consume(char ch) noexcept {
        if (peek() != ch) {
            return false;
        }
        ++m_pos;
        return true;
    }

    std::optional<std::string> parse_string() {
        skip_ws();
        if (m_pos >= m_s.size() || m_s[m_pos] != '"') {
            return std::nullopt;
        }
        ++m_pos;
        std::string out;
        while (m_pos < m_s.size()) {
            const char c = m_s[m_pos++];
            if (c == '"') {
                return out;
            }
            if (c == '\\') {
                if (m_pos >= m_s.size()) {
                    return std::nullopt;
                }
                const char esc = m_s[m_pos++];
                switch (esc) {
                    case '"':
                    case '\\':
                    case '/': out.push_back(esc); break;
                    case 'b': out.push_back('\b'); break;
                    case 'f': out.push_back('\f'); break;
                    case 'n': out.push_back('\n'); break;
                    case 'r': out.push_back('\r'); break;
                    case 't': out.push_back('\t'); break;
                    case 'u':
                        if (m_pos + 4 > m_s.size()) {
                            return std::nullopt;
                        }
                        m_pos += 4;
                        out.push_back('?');
                        break;
                    default: return std::nullopt;
                }
            } else {
                out.push_back(c);
            }
        }
        return std::nullopt;
    }

    std::optional<double> parse_number() noexcept {
        skip_ws();
        const std::size_t start = m_pos;
        if (m_pos < m_s.size() && (m_s[m_pos] == '-' || m_s[m_pos] == '+')) {
            ++m_pos;
        }
        bool has_digit = false;
        while (m_pos < m_s.size() && std::isdigit(static_cast<unsigned char>(m_s[m_pos]))) {
            has_digit = true;
            ++m_pos;
        }
        if (m_pos < m_s.size() && m_s[m_pos] == '.') {
            ++m_pos;
            while (m_pos < m_s.size() && std::isdigit(static_cast<unsigned char>(m_s[m_pos]))) {
                has_digit = true;
                ++m_pos;
            }
        }
        if (!has_digit) {
            m_pos = start;
            return std::nullopt;
        }
        if (m_pos < m_s.size() && (m_s[m_pos] == 'e' || m_s[m_pos] == 'E')) {
            ++m_pos;
            if (m_pos < m_s.size() && (m_s[m_pos] == '-' || m_s[m_pos] == '+')) {
                ++m_pos;
            }
            bool exp_digits = false;
            while (m_pos < m_s.size() && std::isdigit(static_cast<unsigned char>(m_s[m_pos]))) {
                exp_digits = true;
                ++m_pos;
            }
            if (!exp_digits) {
                return std::nullopt;
            }
        }

        const std::string token(m_s.substr(start, m_pos - start));
        char*             end_ptr = nullptr;
        const double      val     = std::strtod(token.c_str(), &end_ptr);
        if (end_ptr == token.c_str() || !std::isfinite(val)) {
            return std::nullopt;
        }
        return val;
    }

    bool skip_value(int depth = 0) {
        if (depth > 16) {
            return false;
        }
        const char ch = peek();
        if (ch == '"') {
            return parse_string().has_value();
        }
        if (ch == '{') {
            ++m_pos;
            if (consume('}')) {
                return true;
            }
            while (true) {
                if (!parse_string() || !consume(':') || !skip_value(depth + 1)) {
                    return false;
                }
                if (consume('}')) {
                    return true;
                }
                if (!consume(',')) {
                    return false;
                }
            }
        }
        if (ch == '[') {
            ++m_pos;
            if (consume(']')) {
                return true;
            }
            while (true) {
                if (!skip_value(depth + 1)) {
                    return false;
                }
                if (consume(']')) {
                    return true;
                }
                if (!consume(',')) {
                    return false;
                }
            }
        }
        if (ch == '-' || ch == '+' || std::isdigit(static_cast<unsigned char>(ch))) {
            return parse_number().has_value();
        }
        if (m_s.substr(m_pos, 4) == "true") {
            m_pos += 4;
            return true;
        }
        if (m_s.substr(m_pos, 5) == "false") {
            m_pos += 5;
            return true;
        }
        if (m_s.substr(m_pos, 4) == "null") {
            m_pos += 4;
            return true;
        }
        return false;
    }

    std::optional<std::pair<std::string, genie::Rect>> parse_icon_object(bool capture_id) {
        if (!consume('{')) {
            return std::nullopt;
        }
        std::string key;
        double      x = 0.0, y = 0.0, w = 0.0, h = 0.0;
        bool        hx = false, hy = false, hw = false, hh = false;

        if (consume('}')) {
            return std::nullopt;
        }
        while (true) {
            const auto field = parse_string();
            if (!field || !consume(':')) {
                return std::nullopt;
            }
            if (*field == "x") {
                const auto v = parse_number();
                if (!v)
                    return std::nullopt;
                x  = *v;
                hx = true;
            } else if (*field == "y") {
                const auto v = parse_number();
                if (!v)
                    return std::nullopt;
                y  = *v;
                hy = true;
            } else if (*field == "w" || *field == "width") {
                const auto v = parse_number();
                if (!v)
                    return std::nullopt;
                w  = *v;
                hw = true;
            } else if (*field == "h" || *field == "height") {
                const auto v = parse_number();
                if (!v)
                    return std::nullopt;
                h  = *v;
                hh = true;
            } else if (capture_id && (*field == "id" || *field == "app_id" || *field == "class" || *field == "address")) {
                const auto s = parse_string();
                if (!s)
                    return std::nullopt;
                if (key.empty() || *field == "app_id" || *field == "id") {
                    key = *s;
                }
            } else {
                if (!skip_value()) {
                    return std::nullopt;
                }
            }

            if (consume('}')) {
                break;
            }
            if (!consume(',')) {
                return std::nullopt;
            }
        }

        if (!(hx && hy && hw && hh) || !(w > 0.0 && h > 0.0)) {
            return std::nullopt;
        }
        return std::make_pair(key, genie::Rect{x, y, w, h});
    }

  private:
    std::string_view m_s;
    std::size_t      m_pos = 0;
};

IconMapData load_icon_map() {
    IconMapData data;
    const char* xdg_runtime = std::getenv("XDG_RUNTIME_DIR");
    if (!xdg_runtime || xdg_runtime[0] == '\0') {
        return data;
    }

    const std::string path = std::string(xdg_runtime) + "/hyprlithic-dock-icons.json";
    std::ifstream     file(path);
    if (!file.is_open()) {
        return data;
    }

    std::ostringstream buf;
    buf << file.rdbuf();
    const std::string content = buf.str();
    if (content.empty() || content.size() > 1024U * 1024U) {
        return data;
    }

    MiniJson json(content);
    if (!json.consume('{') || json.consume('}')) {
        return data;
    }

    auto insert_icon = [&](const std::string& key, const genie::Rect& rect) {
        if (!key.empty() && rect.is_finite() && rect.w > 0.0 && rect.h > 0.0) {
            data.icons[key]                 = rect;
            data.icons[to_lower_ascii(key)] = rect;
        }
    };

    while (true) {
        const auto field = json.parse_string();
        if (!field || !json.consume(':')) {
            return data;
        }

        if (*field == "edge") {
            if (const auto s = json.parse_string()) {
                if (const auto parsed = parse_edge(*s)) {
                    data.edge = *parsed;
                }
            } else {
                return data;
            }
        } else if (*field == "icons") {
            const char next = json.peek();
            if (next == '{') {
                json.consume('{');
                if (!json.consume('}')) {
                    while (true) {
                        const auto k = json.parse_string();
                        if (!k || !json.consume(':')) {
                            return data;
                        }
                        if (const auto item = json.parse_icon_object(false)) {
                            insert_icon(*k, item->second);
                        } else {
                            return data;
                        }
                        if (json.consume('}')) {
                            break;
                        }
                        if (!json.consume(',')) {
                            return data;
                        }
                    }
                }
            } else if (next == '[') {
                json.consume('[');
                if (!json.consume(']')) {
                    while (true) {
                        if (const auto item = json.parse_icon_object(true)) {
                            insert_icon(item->first, item->second);
                        } else {
                            return data;
                        }
                        if (json.consume(']')) {
                            break;
                        }
                        if (!json.consume(',')) {
                            return data;
                        }
                    }
                }
            } else {
                if (!json.skip_value()) {
                    return data;
                }
            }
        } else if (json.peek() == '{') {
            if (const auto item = json.parse_icon_object(false)) {
                insert_icon(*field, item->second);
            } else {
                return data;
            }
        } else {
            if (!json.skip_value()) {
                return data;
            }
        }

        if (json.consume('}')) {
            break;
        }
        if (!json.consume(',')) {
            break;
        }
    }

    return data;
}

std::pair<genie::Rect, genie::DockEdge> resolve_icon_target(const PHLWINDOW& window, const genie::Rect& monitor_logical) {
    const IconMapData map = load_icon_map();
    if (!window) {
        return {genie::fallback_icon_rect(monitor_logical, map.edge), map.edge};
    }

    const auto&                       meta     = window->metadata();
    const uint64_t                    stable   = meta.stableID();
    const std::string                 hex_id   = std::format("0x{:x}", stable);
    const std::string                 dec_id   = std::to_string(stable);
    const std::string&                app_id   = meta.appID();
    const std::string&                init_id  = meta.initialAppID();
    const std::array<std::string, 6>  candidates = {
        hex_id,
        dec_id,
        app_id,
        to_lower_ascii(app_id),
        init_id,
        to_lower_ascii(init_id),
    };

    for (const auto& key : candidates) {
        if (key.empty()) {
            continue;
        }
        if (const auto it = map.icons.find(key); it != map.icons.end()) {
            return {it->second, map.edge};
        }
    }

    return {genie::fallback_icon_rect(monitor_logical, map.edge), map.edge};
}

// ---------------------------------------------------------------------------
// RAII GL state saver and lazy GLES 3.00 strip mesh shader
// ---------------------------------------------------------------------------

struct GlStateGuard {
    GLint     program       = 0;
    GLint     vao           = 0;
    GLint     vbo           = 0;
    GLint     active_tex    = GL_TEXTURE0;
    GLint     tex_2d        = 0;
    GLint     blend_src_rgb = GL_ONE;
    GLint     blend_dst_rgb = GL_ZERO;
    GLint     blend_src_a   = GL_ONE;
    GLint     blend_dst_a   = GL_ZERO;
    GLboolean blend_on      = GL_FALSE;
    GLboolean scissor_on    = GL_FALSE;
    GLboolean cull_on       = GL_FALSE;
    GLboolean depth_on      = GL_FALSE;
    std::array<GLfloat, 4> clear_col{};

    GlStateGuard() noexcept {
        glGetIntegerv(GL_CURRENT_PROGRAM, &program);
        glGetIntegerv(GL_VERTEX_ARRAY_BINDING, &vao);
        glGetIntegerv(GL_ARRAY_BUFFER_BINDING, &vbo);
        glGetIntegerv(GL_ACTIVE_TEXTURE, &active_tex);
        glGetIntegerv(GL_TEXTURE_BINDING_2D, &tex_2d);
        glGetIntegerv(GL_BLEND_SRC_RGB, &blend_src_rgb);
        glGetIntegerv(GL_BLEND_DST_RGB, &blend_dst_rgb);
        glGetIntegerv(GL_BLEND_SRC_ALPHA, &blend_src_a);
        glGetIntegerv(GL_BLEND_DST_ALPHA, &blend_dst_a);
        glGetFloatv(GL_COLOR_CLEAR_VALUE, clear_col.data());
        blend_on   = glIsEnabled(GL_BLEND);
        scissor_on = glIsEnabled(GL_SCISSOR_TEST);
        cull_on    = glIsEnabled(GL_CULL_FACE);
        depth_on   = glIsEnabled(GL_DEPTH_TEST);
    }

    ~GlStateGuard() noexcept {
        glClearColor(clear_col[0], clear_col[1], clear_col[2], clear_col[3]);
        if (depth_on)
            glEnable(GL_DEPTH_TEST);
        else
            glDisable(GL_DEPTH_TEST);
        if (cull_on)
            glEnable(GL_CULL_FACE);
        else
            glDisable(GL_CULL_FACE);
        if (scissor_on)
            glEnable(GL_SCISSOR_TEST);
        else
            glDisable(GL_SCISSOR_TEST);
        if (blend_on)
            glEnable(GL_BLEND);
        else
            glDisable(GL_BLEND);
        glBlendFuncSeparate(static_cast<GLenum>(blend_src_rgb), static_cast<GLenum>(blend_dst_rgb),
                            static_cast<GLenum>(blend_src_a), static_cast<GLenum>(blend_dst_a));
        glActiveTexture(static_cast<GLenum>(active_tex));
        glBindTexture(GL_TEXTURE_2D, static_cast<GLuint>(tex_2d));
        glBindBuffer(GL_ARRAY_BUFFER, static_cast<GLuint>(vbo));
        glBindVertexArray(static_cast<GLuint>(vao));
        glUseProgram(static_cast<GLuint>(program));
    }

    GlStateGuard(const GlStateGuard&)            = delete;
    GlStateGuard& operator=(const GlStateGuard&) = delete;
};

GLuint compile_shader(GLenum type, const char* src) noexcept {
    const GLuint sh = glCreateShader(type);
    if (sh == 0) {
        return 0;
    }
    glShaderSource(sh, 1, &src, nullptr);
    glCompileShader(sh);
    GLint ok = GL_FALSE;
    glGetShaderiv(sh, GL_COMPILE_STATUS, &ok);
    if (ok != GL_TRUE) {
        glDeleteShader(sh);
        return 0;
    }
    return sh;
}

struct GenieGlPipeline {
    GLuint program   = 0;
    GLuint vao       = 0;
    GLuint vbo       = 0;
    GLint  u_tex_loc = -1;
    GLint  u_a_loc   = -1;

    bool ensure_initialized() noexcept {
        if (program != 0 && vao != 0 && vbo != 0) {
            return true;
        }
        if (eglGetCurrentContext() == EGL_NO_CONTEXT) {
            return false;
        }

        const GLuint vs = compile_shader(GL_VERTEX_SHADER, kGenieVertShader);
        const GLuint fs = compile_shader(GL_FRAGMENT_SHADER, kGenieFragShader);
        if (vs == 0 || fs == 0) {
            if (vs != 0)
                glDeleteShader(vs);
            if (fs != 0)
                glDeleteShader(fs);
            return false;
        }

        const GLuint prog = glCreateProgram();
        glAttachShader(prog, vs);
        glAttachShader(prog, fs);
        glLinkProgram(prog);
        glDeleteShader(vs);
        glDeleteShader(fs);

        GLint linked = GL_FALSE;
        glGetProgramiv(prog, GL_LINK_STATUS, &linked);
        if (linked != GL_TRUE) {
            glDeleteProgram(prog);
            return false;
        }

        program   = prog;
        u_tex_loc = glGetUniformLocation(program, "u_tex");
        u_a_loc   = glGetUniformLocation(program, "u_alpha");

        GlStateGuard state;
        glGenVertexArrays(1, &vao);
        glGenBuffers(1, &vbo);
        glBindVertexArray(vao);
        glBindBuffer(GL_ARRAY_BUFFER, vbo);
        glEnableVertexAttribArray(0);
        glVertexAttribPointer(0, 2, GL_FLOAT, GL_FALSE, sizeof(genie::MeshVertex), nullptr);
        glEnableVertexAttribArray(1);
        glVertexAttribPointer(1, 2, GL_FLOAT, GL_FALSE, sizeof(genie::MeshVertex),
                              reinterpret_cast<const void*>(offsetof(genie::MeshVertex, u)));
        return true;
    }

    void destroy() noexcept {
        if (eglGetCurrentContext() != EGL_NO_CONTEXT) {
            if (vbo != 0)
                glDeleteBuffers(1, &vbo);
            if (vao != 0)
                glDeleteVertexArrays(1, &vao);
            if (program != 0)
                glDeleteProgram(program);
        }
        vbo       = 0;
        vao       = 0;
        program   = 0;
        u_tex_loc = -1;
        u_a_loc   = -1;
    }
};

// ---------------------------------------------------------------------------
// Hyprland 0.57.2 IWindowTransformer implementation
// ---------------------------------------------------------------------------

genie::Rect cbox_to_rect(const CBox& b) noexcept {
    return {b.x, b.y, b.width, b.height};
}

GenieGlPipeline       g_pipeline;
Render::IHyprRenderer* g_renderer        = nullptr;
CFunctionHook*         g_renderLayerHook = nullptr;

class CGenieTransformer final : public Render::IWindowTransformer {
  public:
    CGenieTransformer(PHLWINDOWREF window, const genie::GenieParams& params, bool minimizing, double duration_sec)
        : m_window(window), m_params(params), m_start(Time::steadyNow()), m_duration_sec(duration_sec), m_minimizing(minimizing), m_active(true) {}

    ~CGenieTransformer() override {
        release_fb();
    }

    void restart(const genie::GenieParams& params, bool minimizing) noexcept {
        m_params     = params;
        m_start      = Time::steadyNow();
        m_minimizing = minimizing;
        m_active     = true;
    }

    void cancel() noexcept {
        m_active = false;
        release_fb();
    }

    void release_fb() noexcept {
        if (m_out_fb) {
            m_out_fb->release();
            m_out_fb.reset();
        }
    }

    int priority() const override {
        return 50;
    }

    bool active() const override {
        return m_active;
    }

    bool blocksDirectScanout() const override {
        return m_active;
    }

    bool allocatesOutputBuffer() const override {
        return true;
    }

    CBox transformedExtents(const CBox& currentBox) const override {
        if (!m_active) {
            return currentBox;
        }
        const genie::Rect u = genie::union_rect(cbox_to_rect(currentBox), m_params.icon);
        return {u.x - kExtentsPadPx, u.y - kExtentsPadPx, u.w + kExtentsPadPx * 2.0, u.h + kExtentsPadPx * 2.0};
    }

    CBox transformBoxForDamage(const CBox& currentBox) const override {
        return transformedExtents(currentBox);
    }

    CBox sourceBoxForOutput(const CBox&, const CBox& inputBox) const override {
        return inputBox;
    }

    Render::SWindowTransformBuffer transform(Render::CRenderContext& ctx, const Render::SWindowTransformBuffer& in,
                                             const Render::SWindowTransformContext& context) override {
        if (!m_active || !in.success || !in.framebuffer || !g_renderer) {
            return in;
        }

        const auto src_tex = in.framebuffer->getTexture();
        if (!src_tex || src_tex->m_texID == 0) {
            return in;
        }

        const CBox out_box = context.outputBox.empty() ? transformedExtents(context.currentBox) : context.outputBox;
        const int  out_w   = std::max(1, static_cast<int>(std::ceil(out_box.width)));
        const int  out_h   = std::max(1, static_cast<int>(std::ceil(out_box.height)));

        if (!m_out_fb) {
            m_out_fb = makeShared<Render::GL::CGLFramebuffer>("hyprlithic-genie-out");
        }
        if (!m_out_fb->isAllocated() || static_cast<int>(m_out_fb->m_size.x) != out_w || static_cast<int>(m_out_fb->m_size.y) != out_h) {
            m_out_fb->release();
            if (!m_out_fb->alloc(out_w, out_h, in.framebuffer->m_drmFormat != DRM_FORMAT_INVALID ? in.framebuffer->m_drmFormat : DRM_FORMAT_ARGB8888)) {
                return in;
            }
        }

        if (!g_pipeline.ensure_initialized()) {
            return in;
        }

        const double elapsed  = std::chrono::duration<double>(Time::steadyNow() - m_start).count();
        const double progress = std::clamp(elapsed / std::max(m_duration_sec, 0.05), 0.0, 1.0);

        genie::GenieParams eval_params = m_params;
        if (!in.box.empty()) {
            eval_params.window = cbox_to_rect(in.box);
        }

        const genie::GenieMesh mesh = m_minimizing ? genie::evaluate_minimize(eval_params, progress, kGenieStrips)
                                                   : genie::evaluate_restore(eval_params, progress, kGenieStrips);

        std::vector<genie::MeshVertex> ndc_verts;
        ndc_verts.reserve(mesh.vertices.size());
        const double inv_w = 2.0 / static_cast<double>(out_w);
        const double inv_h = 2.0 / static_cast<double>(out_h);
        for (const auto& v : mesh.vertices) {
            const float nx = static_cast<float>((static_cast<double>(v.x) - out_box.x) * inv_w - 1.0);
            const float ny = static_cast<float>((static_cast<double>(v.y) - out_box.y) * inv_h - 1.0);
            ndc_verts.push_back({nx, ny, v.u, v.v});
        }

        // Fade gently only during the final 15% of minimize (or initial 15% of restore).
        const double t_norm = m_minimizing ? progress : (1.0 - progress);
        const float  alpha  = static_cast<float>(1.0 - genie::smootherstep((t_norm - 0.85) / 0.15));

        {
            const auto fb_scope = g_renderer->bindTempFB(ctx, m_out_fb);
            GlStateGuard state;

            glViewport(0, 0, out_w, out_h);
            glDisable(GL_SCISSOR_TEST);
            glDisable(GL_CULL_FACE);
            glDisable(GL_DEPTH_TEST);
            glClearColor(0.0F, 0.0F, 0.0F, 0.0F);
            glClear(GL_COLOR_BUFFER_BIT);

            glEnable(GL_BLEND);
            glBlendFuncSeparate(GL_ONE, GL_ONE_MINUS_SRC_ALPHA, GL_ONE, GL_ONE_MINUS_SRC_ALPHA);

            glUseProgram(g_pipeline.program);
            glUniform1i(g_pipeline.u_tex_loc, 0);
            glUniform1f(g_pipeline.u_a_loc, alpha);

            glActiveTexture(GL_TEXTURE0);
            glBindTexture(GL_TEXTURE_2D, src_tex->m_texID);

            glBindVertexArray(g_pipeline.vao);
            glBindBuffer(GL_ARRAY_BUFFER, g_pipeline.vbo);
            glBufferData(GL_ARRAY_BUFFER,
                         static_cast<GLsizeiptr>(ndc_verts.size() * sizeof(genie::MeshVertex)),
                         ndc_verts.data(),
                         GL_STREAM_DRAW);
            glDrawArrays(GL_TRIANGLES, 0, static_cast<GLsizei>(ndc_verts.size()));
        }

        if (progress >= 1.0) {
            m_active = false;
        }

        return Render::SWindowTransformBuffer{
            .framebuffer = m_out_fb,
            .box         = out_box,
            .success     = true,
        };
    }

    bool expired() const noexcept {
        if (!m_active) {
            return true;
        }
        const double elapsed = std::chrono::duration<double>(Time::steadyNow() - m_start).count();
        return elapsed >= m_duration_sec;
    }

    void damage_and_schedule() const {
        if (!g_renderer) {
            return;
        }
        const auto win = m_window.lock();
        if (!win) {
            return;
        }
        const auto mon = win->m_monitor.lock();
        if (!mon) {
            return;
        }
        const double scale = mon->m_scale > 0.0 ? static_cast<double>(mon->m_scale) : 1.0;
        const genie::Rect u = genie::union_rect(m_params.window, m_params.icon);
        const CBox logical_dmg{
            mon->m_position.x + u.x / scale - kExtentsPadPx,
            mon->m_position.y + u.y / scale - kExtentsPadPx,
            u.w / scale + kExtentsPadPx * 2.0,
            u.h / scale + kExtentsPadPx * 2.0,
        };
        g_renderer->damageBox(logical_dmg, false);
        mon->scheduleFrame(Aquamarine::IOutput::AQ_SCHEDULE_CLIENT_UNKNOWN);
    }

  private:
    PHLWINDOWREF                       m_window;
    genie::GenieParams                 m_params;
    Time::steady_tp                    m_start;
    double                             m_duration_sec = kDefaultDurationSec;
    bool                               m_minimizing   = true;
    bool                               m_active       = false;
    SP<Render::GL::CGLFramebuffer>     m_out_fb;
};

// ---------------------------------------------------------------------------
// Global plugin state with strict RAII teardown
// ---------------------------------------------------------------------------

struct PluginState {
    HANDLE                           handle = nullptr;
    bool                             active = false;
    std::vector<CHyprSignalListener> listeners;
    std::vector<PHLWINDOWREF>        tracked_windows;

    void track_window(const PHLWINDOW& win) {
        const auto already = std::any_of(tracked_windows.begin(), tracked_windows.end(), [&](const PHLWINDOWREF& ref) {
            return ref.lock() == win;
        });
        if (!already) {
            tracked_windows.emplace_back(win);
        }
    }

    void detach_window(const PHLWINDOW& win) noexcept {
        if (!win) {
            return;
        }
        const auto& list = win->effects().transformers();
        if (!list) {
            return;
        }
        if (auto* tr = list->get<CGenieTransformer>()) {
            tr->cancel();
        }
        list->removeInactive();
    }

    void teardown() noexcept {
        active = false;
        // 1. Remove function hook and disconnect all event listeners first so no callbacks re-enter.
        if (g_renderLayerHook && handle) {
            HyprlandAPI::removeFunctionHook(handle, g_renderLayerHook);
            g_renderLayerHook = nullptr;
        }
        listeners.clear();
        // 2. Cancel and destroy every attached CGenieTransformer before dlclose.
        for (const auto& ref : tracked_windows) {
            if (const auto win = ref.lock()) {
                detach_window(win);
            }
        }
        tracked_windows.clear();
        // 3. Release GL pipeline objects if context is current.
        g_pipeline.destroy();
        g_renderer = nullptr;
        handle     = nullptr;
    }
};

PluginState g_state;

genie::Rect to_monitor_local_pixels(const genie::Rect& logical, const PHLMONITOR& mon) noexcept {
    const double scale = mon->m_scale > 0.0 ? static_cast<double>(mon->m_scale) : 1.0;
    return {
        (logical.x - mon->m_position.x) * scale,
        (logical.y - mon->m_position.y) * scale,
        logical.w * scale,
        logical.h * scale,
    };
}

void on_window_minimize(const PHLWINDOW& window, bool minimized) {
    if (!g_state.active || !window) {
        return;
    }
    const auto mon = window->m_monitor.lock();
    if (!mon) {
        return;
    }

    const auto win_box_opt = window->logicalBox();
    if (!win_box_opt || win_box_opt->empty()) {
        return;
    }

    const genie::Rect mon_logical = cbox_to_rect(mon->logicalBox());
    const auto [icon_logical, edge] = resolve_icon_target(window, mon_logical);

    const genie::GenieParams params{
        .window = to_monitor_local_pixels(cbox_to_rect(*win_box_opt), mon),
        .icon   = to_monitor_local_pixels(icon_logical, mon),
        .edge   = edge,
    };

    const auto& list = window->effects().transformers();
    if (!list) {
        return;
    }
    if (auto* existing = list->get<CGenieTransformer>()) {
        existing->restart(params, minimized);
        existing->damage_and_schedule();
    } else {
        auto* added = list->emplace<CGenieTransformer>(window, params, minimized, kDefaultDurationSec);
        g_state.track_window(window);
        if (added) {
            added->damage_and_schedule();
        }
    }
}

void on_window_destroy(const PHLWINDOWREF& ref) {
    const auto win = ref.lock();
    if (win) {
        g_state.detach_window(win);
    }
    std::erase_if(g_state.tracked_windows, [&](const PHLWINDOWREF& entry) {
        return entry.expired() || entry.lock() == win;
    });
}

void on_render_pre(const PHLMONITOR& mon) {
    if (!g_state.active) {
        return;
    }
    std::erase_if(g_state.tracked_windows, [&](const PHLWINDOWREF& ref) {
        const auto win = ref.lock();
        if (!win) {
            return true;
        }
        const auto& list = win->effects().transformers();
        if (!list) {
            return true;
        }
        auto* tr = list->get<CGenieTransformer>();
        if (!tr) {
            return true;
        }
        if (tr->expired()) {
            tr->cancel();
            list->removeInactive();
            return true;
        }
        if (!mon || win->m_monitor.lock() == mon) {
            tr->damage_and_schedule();
        }
        return false;
    });
}

using RenderLayerFn = void (*)(Render::IHyprRenderer*,
                               Render::CRenderContext&,
                               PHLLS,
                               PHLMONITOR,
                               const Time::steady_tp&,
                               bool,
                               bool,
                               bool);

void hkRenderLayer(Render::IHyprRenderer* thisptr,
                   Render::CRenderContext& ctx,
                   PHLLS layer,
                   PHLMONITOR monitor,
                   const Time::steady_tp& time,
                   bool popups,
                   bool lockscreen,
                   bool workspaceScene) {
    if (thisptr) {
        g_renderer = thisptr;
    }
    if (g_renderLayerHook && g_renderLayerHook->m_original) {
        reinterpret_cast<RenderLayerFn>(g_renderLayerHook->m_original)(
            thisptr, ctx, layer, monitor, time, popups, lockscreen, workspaceScene);
    }
}

// Anchor the inline header symbol so GCC -O3 keeps `__hyprland_api_get_client_hash` exported in `.dynsym`.
[[gnu::used]] const char* (*volatile g_client_hash_export)() = &__hyprland_api_get_client_hash;

} // namespace

APICALL EXPORT std::string PLUGIN_API_VERSION() {
    return HYPRLAND_API_VERSION;
}

APICALL EXPORT PLUGIN_DESCRIPTION_INFO PLUGIN_INIT(HANDLE handle) {
    g_state.handle = handle;
    g_state.active = false;

    const auto        version     = HyprlandAPI::getHyprlandVersion(handle);
    const char*       server_raw  = __hyprland_api_get_hash();
    const char*       client_raw  = g_client_hash_export ? g_client_hash_export() : __hyprland_api_get_client_hash();
    const std::string server_hash = server_raw ? server_raw : "";
    const std::string client_hash = client_raw ? client_raw : "";

    if (server_hash.empty() || server_hash != client_hash || version.hash != GIT_COMMIT_HASH) {
        HyprlandAPI::addNotification(
            handle,
            std::format("[hyprlithic-genie] ABI/version mismatch (server={} vs plugin={}); plugin paused safely.",
                        version.hash, GIT_COMMIT_HASH),
            CHyprColor{1.0F, 0.72F, 0.25F, 1.0F},
            7000.0F);
        return {
            "hyprlithic-genie",
            "Two-phase S-curve genie minimize/restore transformer (paused: Hyprland ABI mismatch)",
            "Hyprlithic",
            "0.1.0",
        };
    }

    const auto matches = HyprlandAPI::findFunctionsByName(handle, "renderLayer");
    void*      render_layer_addr = nullptr;
    for (const auto& m : matches) {
        if (m.address != nullptr && m.demangled.contains("IHyprRenderer::renderLayer(")) {
            render_layer_addr = m.address;
            break;
        }
    }

    if (!render_layer_addr) {
        HyprlandAPI::addNotification(
            handle,
            "[hyprlithic-genie] Failed to locate Render::IHyprRenderer::renderLayer; plugin paused safely.",
            CHyprColor{1.0F, 0.45F, 0.35F, 1.0F},
            6000.0F);
        return {
            "hyprlithic-genie",
            "Two-phase S-curve genie minimize/restore transformer (paused: symbol not found)",
            "Hyprlithic",
            "0.1.0",
        };
    }

    g_renderLayerHook = HyprlandAPI::createFunctionHook(
        handle,
        render_layer_addr,
        reinterpret_cast<void*>(&hkRenderLayer));
    if (!g_renderLayerHook || !g_renderLayerHook->hook()) {
        if (g_renderLayerHook) {
            HyprlandAPI::removeFunctionHook(handle, g_renderLayerHook);
            g_renderLayerHook = nullptr;
        }
        HyprlandAPI::addNotification(
            handle,
            "[hyprlithic-genie] Failed to install renderLayer hook; plugin paused safely.",
            CHyprColor{1.0F, 0.45F, 0.35F, 1.0F},
            6000.0F);
        return {
            "hyprlithic-genie",
            "Two-phase S-curve genie minimize/restore transformer (paused: hook failed)",
            "Hyprlithic",
            "0.1.0",
        };
    }

    auto& bus = Event::bus();
    if (bus) {
        g_state.listeners.push_back(bus->m_events.window.minimize.listen(
            [](PHLWINDOW window, bool minimized) { on_window_minimize(window, minimized); }));
        g_state.listeners.push_back(bus->m_events.window.destroy.listen(
            [](PHLWINDOWREF ref) { on_window_destroy(ref); }));
        g_state.listeners.push_back(bus->m_events.render.pre.listen(
            [](PHLMONITOR mon) { on_render_pre(mon); }));
    }

    g_state.active = true;
    HyprlandAPI::addNotification(
        handle,
        "[hyprlithic-genie] Loaded (reading $XDG_RUNTIME_DIR/hyprlithic-dock-icons.json with edge-center fallback).",
        CHyprColor{0.45F, 0.85F, 0.55F, 1.0F},
        3000.0F);

    return {
        "hyprlithic-genie",
        "Two-phase S-curve genie minimize/restore transformer for Hyprlithic Dock",
        "Hyprlithic",
        "0.1.0",
    };
}

APICALL EXPORT void PLUGIN_EXIT() {
    g_state.teardown();
}
