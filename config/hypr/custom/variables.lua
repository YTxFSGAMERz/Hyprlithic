-- Super+I opens Ubuntu Settings (GNOME Control Center); Super+Escape toggles Hyprlithic settings
settingsApp = "XDG_CURRENT_DESKTOP=gnome gnome-control-center"
terminal = "kitty -1"
fileManager = "nautilus"
taskManager = "nice -n 15 ionice -c 3 flatpak run io.missioncenter.MissionCenter"
