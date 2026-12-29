pragma ComponentBehavior: Bound

import qs
import qs.services
import qs.modules.common
import qs.modules.common.widgets
import qs.modules.common.functions
import QtQuick
import QtQuick.Layouts
import QtQuick.Window

Item {
    id: root
    implicitHeight: col.implicitHeight + 16

    readonly property var widgetList: DesktopWidgets.menuItems
    readonly property color fgColor: Wallpapers.isLightGlass ? "#111111" : Appearance.colors.colOnSecondaryContainer

    property bool resourcesSubmenuOpen: false
    property bool resourcesRowHovered: false
    readonly property bool submenuHovered: resourcesRowHovered || flyoutHoverHandler.hovered
    property real resourcesRowY: 0

    readonly property var resourceItems: [
        { key: "showCpu", icon: "planner_review", name: Translation.tr("CPU") },
        { key: "showCpuTemp", icon: "thermostat", name: Translation.tr("CPU Temperature") },
        { key: "showRam", icon: "memory", name: Translation.tr("RAM") },
        { key: "showSwap", icon: "swap_horiz", name: Translation.tr("Swap") },
        { key: "showDisk", icon: "hard_drive", name: Translation.tr("Disk") },
        { key: "showIgpu", icon: "developer_board", name: Translation.tr("iGPU") },
        { key: "showDgpu", icon: "videogame_asset", name: Translation.tr("dGPU") },
        { key: "showBattery", icon: "battery_full", name: Translation.tr("Battery") },
        { key: "showNetwork", icon: "speed", name: Translation.tr("Network Speed") },
    ]

    Timer {
        id: closeSubmenuTimer
        interval: 280
        onTriggered: {
            if (!root.resourcesRowHovered && !flyoutHoverHandler.hovered) {
                root.resourcesSubmenuOpen = false
            }
        }
    }

    Rectangle {
        id: bg
        anchors.fill: parent
        radius: Appearance.rounding.normal
        color: Config.options.background.widgets.glass.enable ? "transparent" : Appearance.colors.colUiBackground
        border.width: 1
        border.color: ColorUtils.transparentize(Appearance.colors.colLayer0Border, 0.72)

        WindowGlass {
            anchors.fill: parent
            glassEnabled: Config.options.background.widgets.glass.enable
            cardRadius: parent.radius
            tint: Appearance.colors.colUiBackground
        }
    }

    ColumnLayout {
        id: col
        anchors { fill: parent; margins: 8 }
        spacing: 2

        ConfigSwitch {
            Layout.fillWidth: true
            buttonIcon: "lock"
            colText: root.fgColor
            text: Translation.tr("Lock widget positions")
            checked: Config.options.background.widgetsLocked
            onCheckedChanged: Config.options.background.widgetsLocked = checked
        }
        ConfigSwitch {
            Layout.fillWidth: true
            buttonIcon: "shadow"
            colText: root.fgColor
            text: Translation.tr("Shadow")
            checked: Config.options.background.widgets.shadow 
            onCheckedChanged: Config.options.background.widgets.shadow = checked
        }
        ConfigSwitch {
            Layout.fillWidth: true
            buttonIcon: "blur_on"
            colText: root.fgColor
            text: Translation.tr("Blur widgets")
            checked: Config.options.background.widgets.blurWidgets 
            onCheckedChanged: Config.options.background.widgets.blurWidgets = checked
        }

        ConfigSlider {
            Layout.fillWidth: true
            showLabel: false
            visible: Config.options.background.widgets.blurWidgets
            value: Config.options.background.widgets.blurRadius ?? 32
            usePercentTooltip: false
            buttonIcon: "aspect_ratio"
            from: 1
            to: 64
            stopIndicatorValues: [32]
            onValueChanged: Config.options.background.widgets.blurRadius = value
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.topMargin: 4
            Layout.bottomMargin: 4
            implicitHeight: 1
            color: Appearance.colors.colOutlineVariant
            opacity: 0.4
        }

        Repeater {
            model: root.widgetList
            delegate: Item {
                id: widgetRow
                required property var modelData
                readonly property bool isResources: modelData.key === "resources"
                Layout.fillWidth: true
                implicitHeight: rowSwitch.implicitHeight

                HoverHandler {
                    enabled: widgetRow.isResources
                    onHoveredChanged: {
                        root.resourcesRowHovered = hovered
                        if (hovered) {
                            closeSubmenuTimer.stop()
                            root.resourcesRowY = widgetRow.mapToItem(root, 0, 0).y
                            root.resourcesSubmenuOpen = true
                        } else {
                            closeSubmenuTimer.restart()
                        }
                    }
                }

                RowLayout {
                    anchors.fill: parent
                    spacing: 2

                    ConfigSwitch {
                        id: rowSwitch
                        Layout.fillWidth: true
                        buttonIcon: widgetRow.modelData.icon
                        colText: root.fgColor
                        text: widgetRow.modelData.name
                        checked: Config.options.background.widgets[widgetRow.modelData.key].enable
                        onCheckedChanged: Config.options.background.widgets[widgetRow.modelData.key].enable = checked
                    }

                    Item {
                        visible: widgetRow.isResources
                        implicitWidth: 20
                        implicitHeight: rowSwitch.implicitHeight

                        MaterialSymbol {
                            anchors.centerIn: parent
                            text: "chevron_right"
                            iconSize: Appearance.font.pixelSize.large
                            color: root.resourcesSubmenuOpen ? Appearance.colors.colPrimary : root.fgColor
                            opacity: root.resourcesSubmenuOpen ? 1.0 : 0.7
                        }

                        MouseArea {
                            anchors.fill: parent
                            cursorShape: Qt.PointingHandCursor
                            onClicked: {
                                root.resourcesRowY = widgetRow.mapToItem(root, 0, 0).y
                                root.resourcesSubmenuOpen = !root.resourcesSubmenuOpen
                            }
                        }
                    }
                }
            }
        }
    }

    // Side flyout submenu for choosing which resource tiles to display
    Item {
        id: resourcesFlyout
        z: 10
        width: 230
        height: flyoutCol.implicitHeight + 16
        readonly property bool openLeft: {
            const globalX = root.mapToItem(null, root.width + 6 + width, 0).x
            const winW = root.Window.window?.width ?? 1920
            return globalX > winW - 8
        }
        x: openLeft ? (-width - 6) : (root.width + 6)
        y: {
            const desired = Math.max(0, root.resourcesRowY - 12)
            const maxY = Math.max(0, root.height - height)
            return Math.min(desired, maxY)
        }

        visible: opacity > 0.01
        opacity: root.resourcesSubmenuOpen ? 1.0 : 0.0
        scale: root.resourcesSubmenuOpen ? 1.0 : 0.94
        transformOrigin: openLeft ? Item.TopRight : Item.TopLeft

        Behavior on scale {
            animation: Appearance.animation.elementMoveEnter.numberAnimation.createObject(this)
        }
        Behavior on opacity {
            animation: Appearance.animation.elementMoveFast.numberAnimation.createObject(this)
        }

        HoverHandler {
            id: flyoutHoverHandler
            onHoveredChanged: {
                if (hovered) {
                    closeSubmenuTimer.stop()
                } else {
                    closeSubmenuTimer.restart()
                }
            }
        }

        Rectangle {
            anchors.fill: parent
            radius: Appearance.rounding.normal
            color: Config.options.background.widgets.glass.enable ? "transparent" : Appearance.colors.colUiBackground
            border.width: 1
            border.color: ColorUtils.transparentize(Appearance.colors.colLayer0Border, 0.72)

            WindowGlass {
                anchors.fill: parent
                glassEnabled: Config.options.background.widgets.glass.enable
                cardRadius: parent.radius
                tint: Appearance.colors.colUiBackground
            }
        }

        ColumnLayout {
            id: flyoutCol
            anchors { fill: parent; margins: 8 }
            spacing: 2

            StyledText {
                Layout.fillWidth: true
                Layout.leftMargin: 8
                Layout.topMargin: 2
                Layout.bottomMargin: 4
                text: Translation.tr("Resources tiles")
                font.pixelSize: Appearance.font.pixelSize.small
                font.weight: Font.DemiBold
                color: root.fgColor
                opacity: 0.75
            }

            Repeater {
                model: root.resourceItems
                delegate: ConfigSwitch {
                    required property var modelData
                    Layout.fillWidth: true
                    buttonIcon: modelData.icon
                    colText: root.fgColor
                    text: modelData.name
                    checked: Config.options.background.widgets.resources[modelData.key] ?? false
                    onCheckedChanged: Config.options.background.widgets.resources[modelData.key] = checked
                }
            }
        }
    }
}
