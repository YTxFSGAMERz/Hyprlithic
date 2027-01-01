//@ pragma UseQApplication
//@ pragma Env QS_NO_RELOAD_POPUP=1
//@ pragma Env QT_QUICK_CONTROLS_STYLE=Basic
//@ pragma Env QT_QUICK_FLICKABLE_WHEEL_DECELERATION=10000
//@ pragma Env QT_LOGGING_RULES=qt.text.font.db.info=false
import "modules/common"
import "services"
import "panelFamilies"
import "modules/ii/background"
import "modules/ii/desktopMenu"
import "modules/ii/wallpaperSelector"
import QtQuick
import Quickshell

ShellRoot {
    id: root

    Component.onCompleted: {
        MaterialThemeLoader.reapplyTheme()
        Wallpapers.load()
    }

    PanelLoader { component: Background {} }
    PanelLoader { extraCondition: WM.compositor === "niri"; component: NiriBackdrop {} }
    PanelLoader { component: DesktopMenu {} }
    PanelLoader { component: WallpaperSelector {} }
}
