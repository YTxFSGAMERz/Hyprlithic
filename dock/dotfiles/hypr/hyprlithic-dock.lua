-- Hyprlithic Dock layer rules for Hyprland 0.55–0.57+ (Lua config API).
-- Source this from your custom rules (e.g. ~/.config/hypr/custom/rules.lua):
--   dofile(os.getenv("HOME") .. "/.config/hypr/hyprlithic-dock.lua")

-- Match both the dock bar layer surface and its context-menu / stack popups.
local dock_ns = "^(hyprlithic-dock|hyprlithic-dock-popup)$"

hl.layer_rule({
    match = { namespace = dock_ns },
    blur = true,
    ignore_alpha = 0,
    no_anim = true,
    xray = false,
})

-- Optional Tier 1 compatibility block when the `hyprglass` plugin is loaded.
-- Neutral tone-mapping note: keep saturation/contrast/brightness at 1.0 and
-- disable extra dimming/tint inside hyprglass so Hyprlithic Dock's own
-- optics shader (IOR 1.50, Cauchy dispersion, dark quadratic backdrop curve)
-- controls final luminance and color accuracy without double tone-mapping.
if hl.plugin and hl.plugin.hyprglass then
    -- Uncomment and tune only if you run hyprglass alongside Hyprlithic Dock:
    -- hl.config({
    --     plugin = {
    --         hyprglass = {
    --             enabled = true,
    --             default_theme = "auto",
    --             brightness = 1.0,
    --             contrast = 1.0,
    --             saturation = 1.0,
    --         },
    --     },
    -- })
end

-- Keybinds note:
-- SUPER + M and SUPER + SHIFT + M are intentionally NOT overridden here because
-- Hyprlithic binds them to media controls (quickshell:mediaControlsToggle) and
-- audio output mute (wpctl set-mute @DEFAULT_SINK@ toggle).
-- Uncomment and choose free chords if you want keyboard minimize/restore:
--
-- hl.bind("SUPER + ALT + Down", hl.dsp.exec_cmd("hyprlithic-dock ctl minimize-active"),
--     { description = "Dock: Minimize active window" })
-- hl.bind("SUPER + ALT + Up", hl.dsp.exec_cmd("hyprlithic-dock ctl restore-last"),
--     { description = "Dock: Restore last minimized window" })
