hl.bind("CTRL+SUPER+ALT+Slash", hl.dsp.exec_cmd("xdg-open ~/.config/hypr/custom/keybinds.lua"), {description = "Edit user keybinds"} )

hl.bind("SUPER + Escape", hl.dsp.global("quickshell:settingsToggle"), {description = "Toggle settings"})

-- Override Super+C from launching codeEditor to closing the active/hovered window
hl.unbind("SUPER + C")
hl.bind("SUPER + C", hl.dsp.window.close(), {description = "Window: Close"})

-- Launch Kitty with Super+Q and Ctrl+Alt+T
hl.unbind("SUPER + Q")
hl.bind("SUPER + Q", hl.dsp.exec_cmd("kitty -1"), {description = "App: Terminal (Kitty)"})
hl.unbind("CTRL + ALT + T")
hl.bind("CTRL + ALT + T", hl.dsp.exec_cmd("kitty -1"), {description = "App: Terminal (Kitty)"})

-- Kitty Ctrl + scroll wheel zoom (only bound while Kitty is the active window)
local kitty_zoom_bound = false

local function update_kitty_zoom_binds()
    local active = hl.get_active_window()
    local is_kitty = active ~= nil and active.class == "kitty"
    if is_kitty == kitty_zoom_bound then
        return
    end
    kitty_zoom_bound = is_kitty
    if is_kitty then
        hl.bind("CTRL + mouse_up", hl.dsp.send_shortcut({ mods = "CTRL", key = "equal", window = "activewindow" }), { description = "Kitty: Zoom in" })
        hl.bind("CTRL + mouse_down", hl.dsp.send_shortcut({ mods = "CTRL", key = "minus", window = "activewindow" }), { description = "Kitty: Zoom out" })
    else
        hl.unbind("CTRL + mouse_up")
        hl.unbind("CTRL + mouse_down")
    end
end

hl.on("window.active", update_kitty_zoom_binds)
update_kitty_zoom_binds()
