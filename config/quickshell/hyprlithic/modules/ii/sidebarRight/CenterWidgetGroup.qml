import qs.modules.common
import qs.modules.common.widgets
import qs.modules.common.functions
import qs.services
import qs.modules.ii.sidebarRight.notifications
import Qt5Compat.GraphicalEffects
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Rectangle {
    id: root
    property Item glassBackdrop: null
    WindowGlass {
        anchors.fill: parent
        glassEnabled: !Config.options.background.widgets.glass.enable && (parent?.color.a ?? 0) > 0
        cardRadius: parent?.radius ?? 0
        tint: parent?.color ?? 'transparent'
    }
    radius: Appearance.rounding.normal
    color: Config.options.background.widgets.glass.enable ? ColorUtils.transparentize(Appearance.colors.colLayer1Base, 0.65) : Appearance.colors.colLayer1
    border.width: Config.options.background.widgets.glass.enable ? 1 : 0
    border.color: ColorUtils.transparentize(Appearance.colors.colLayer0Border, 0.78)

    NotificationList {
        anchors.fill: parent
        anchors.margins: 5
        glassBackdrop: root.glassBackdrop
    }
}
