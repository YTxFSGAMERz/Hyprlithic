//@ pragma UseQApplication
//@ pragma Env QS_NO_RELOAD_POPUP=1
//@ pragma Env QT_QUICK_CONTROLS_STYLE=Basic
//@ pragma Env QT_QUICK_FLICKABLE_WHEEL_DECELERATION=10000
//@ pragma Env QT_LOGGING_RULES=qt.text.font.db.info=false
import "modules/common"
import "services"
import "panelFamilies"
import "modules/ii/lock"
import "modules/ii/polkit"
import "modules/ii/sessionScreen"
import QtQuick
import Quickshell

ShellRoot {
    id: root

    Component.onCompleted: {
        MaterialThemeLoader.reapplyTheme()
    }

    PanelLoader { component: Lock {} }
    PanelLoader { component: Polkit {} }
    PanelLoader { component: SessionScreen {} }
}
