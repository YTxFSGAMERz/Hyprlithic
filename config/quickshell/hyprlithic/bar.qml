//@ pragma UseQApplication
//@ pragma Env QS_NO_RELOAD_POPUP=1
//@ pragma Env QT_QUICK_CONTROLS_STYLE=Basic
//@ pragma Env QT_QUICK_FLICKABLE_WHEEL_DECELERATION=10000
//@ pragma Env QT_LOGGING_RULES=qt.text.font.db.info=false
import "modules/common"
import "services"
import "panelFamilies"
import "modules/ii/bar"
import "modules/ii/verticalBar"
import "modules/ii/equalizer"
import "modules/ii/screenCorners"
import "modules/ii/frame"
import QtQuick
import Quickshell

ShellRoot {
    id: root

    Component.onCompleted: {
        MaterialThemeLoader.reapplyTheme()
    }

    PanelLoader { extraCondition: !Config.options.bar.vertical; component: Bar {} }
    PanelLoader { extraCondition: Config.options.bar.vertical; component: VerticalBar {} }
    PanelLoader { extraCondition: GlobalStates.equalizerOpen; component: EqualizerPopup {} }
    PanelLoader { component: ScreenCorners {} }
    PanelLoader { component: ScreenFrame {} }
}
