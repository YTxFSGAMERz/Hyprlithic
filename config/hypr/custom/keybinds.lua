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
