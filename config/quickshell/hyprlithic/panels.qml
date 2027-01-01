//@ pragma UseQApplication
//@ pragma Env QS_NO_RELOAD_POPUP=1
//@ pragma Env QT_QUICK_CONTROLS_STYLE=Basic
//@ pragma Env QT_QUICK_FLICKABLE_WHEEL_DECELERATION=10000
//@ pragma Env QT_LOGGING_RULES=qt.text.font.db.info=false
import "modules/common"
import "services"
import "panelFamilies"
import "modules/ii/dock"
import "modules/ii/onScreenKeyboard"
import "modules/ii/overview"
import "modules/ii/overlay"
import "modules/ii/regionSelector"
import "modules/ii/screenTranslator"
import "modules/ii/settings"
import "modules/ii/sidebarLeft"
import "modules/ii/sidebarRight"
import "modules/ii/dropover"
import QtQuick
import Quickshell
import Quickshell.Io

ShellRoot {
    id: root

    ReloadPopup {}

    Process {
        id: autostartProc
        command: ["python3", `${Directories.scriptPath}/hyprland/autostart.py`]
    }

    Connections {
        target: Config
        function onReadyChanged() {
            if (!Config.ready) return

            if (WM.compositor === "niri") {
                Config.options.background.lockWall = ""
                Config.options.overview.enable = false
            }

            if (Config.options.hyprland.autostartApps.enable &&
                Config.options.hyprland.autostartApps.apps.length > 0) {
                autostartProc.running = true
            }
        }
    }

    Component.onCompleted: {
        MaterialThemeLoader.reapplyTheme()
        FirstRunExperience.load()
        ConflictKiller.load()
        Cliphist.refresh()
        Football.load()
        Updates.load()
        LyricsService.restartLyrics()
    }

    PanelLoader { extraCondition: Config.options.dock.enable; component: Dock {} }
    PanelLoader { component: OnScreenKeyboard {} }
    PanelLoader { component: Overlay {} }
    PanelLoader { component: Overview {} }
    PanelLoader { component: RegionSelector {} }
    PanelLoader { component: ScreenTranslator {} }
    PanelLoader { component: Settings {} }
    PanelLoader { component: SidebarLeft {} }
    PanelLoader { component: SidebarRight {} }
    PanelLoader { extraCondition: GlobalStates.dropShelfOpen; component: DropShelfPanel {} }
}
