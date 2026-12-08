import QtQuick
import Quickshell
import qs
import qs.services
import qs.modules.common
import qs.modules.common.functions
import qs.modules.common.widgets

QuickToggleModel {
    name: Translation.tr("Theme Mode")
    statusText: Wallpapers.themeMode === "smart"
        ? Translation.tr("Smart")
        : (Wallpapers.themeMode === "dark" ? Translation.tr("Dark") : Translation.tr("Light"))

    toggled: Wallpapers.themeMode === "smart" || Wallpapers.themeMode === "dark"
    icon: Wallpapers.themeMode === "smart"
        ? "auto_awesome"
        : (Wallpapers.themeMode === "dark" ? "dark_mode" : "light_mode")

    mainAction: () => {
        Wallpapers.cycleThemeMode();
    }

    tooltipText: Translation.tr("Theme Mode: Smart (Colorful) / Light / Dark")
}
