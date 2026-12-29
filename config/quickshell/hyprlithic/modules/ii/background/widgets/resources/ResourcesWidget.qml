import QtQuick
import QtQuick.Layouts
import qs
import qs.services
import qs.modules.common
import qs.modules.common.functions
import qs.modules.common.widgets
import qs.modules.common.widgets.widgetCanvas
import qs.modules.ii.background.widgets

AbstractBackgroundWidget {
    Component.onCompleted: ResourceUsage.consumers++
    Component.onDestruction: ResourceUsage.consumers--
    id: root
    configEntryName: "resources"
    hoverEnabled: true

    property real widgetWidth: 420
    property real cardSpacing: 12
    property real cardHeight: 120
    property real cardWidth: (widgetWidth - cardSpacing * 2) / 3
    property bool isVertical: root.configEntry.vertical ?? false
    property bool hasBattery: Battery.available

    readonly property var allCards: {
        const cfg = root.configEntry
        const pct = Battery.percentage
        return [
            {
                key: "cpu",
                shown: cfg.showCpu ?? true,
                icon: "planner_review",
                label: "CPU",
                value: Math.round(ResourceUsage.cpuUsage * 100) + "%",
                shape: MaterialShape.Shape.Gem,
                bgColor: Appearance.colors.colPrimaryContainer,
                shapeColor: ResourceUsage.cpuUsage > 0.9 ? Appearance.colors.colError
                    : ResourceUsage.cpuUsage > 0.6 ? (Appearance.colors.colTertiary || Appearance.m3colors.m3tertiary)
                    : Appearance.colors.colPrimary
            },
            {
                key: "cpuTemp",
                shown: cfg.showCpuTemp ?? false,
                icon: "thermostat",
                label: "Temp",
                value: Math.round(ResourceUsage.cpuTemp) + "°C",
                shape: MaterialShape.Shape.Clover4Leaf,
                bgColor: Appearance.colors.colTertiaryContainer,
                shapeColor: ResourceUsage.cpuTemp > 80 ? Appearance.colors.colError
                    : ResourceUsage.cpuTemp > 60 ? (Appearance.colors.colTertiary || Appearance.m3colors.m3tertiary)
                    : Appearance.colors.colPrimary
            },
            {
                key: "ram",
                shown: cfg.showRam ?? true,
                icon: "memory",
                label: "RAM",
                value: Math.round(ResourceUsage.memoryUsedPercentage * 100) + "%",
                shape: MaterialShape.Shape.Cookie4Sided,
                bgColor: Appearance.colors.colSecondaryContainer,
                shapeColor: ResourceUsage.memoryUsedPercentage > 0.9 ? Appearance.colors.colError
                    : ResourceUsage.memoryUsedPercentage > 0.6 ? (Appearance.colors.colTertiary || Appearance.m3colors.m3tertiary)
                    : Appearance.colors.colSecondary
            },
            {
                key: "swap",
                shown: cfg.showSwap ?? false,
                icon: "swap_horiz",
                label: "Swap",
                value: Math.round(ResourceUsage.swapUsedPercentage * 100) + "%",
                shape: MaterialShape.Shape.Bun,
                bgColor: Appearance.colors.colSecondaryContainer,
                shapeColor: ResourceUsage.swapUsedPercentage > 0.9 ? Appearance.colors.colError
                    : ResourceUsage.swapUsedPercentage > 0.6 ? (Appearance.colors.colTertiary || Appearance.m3colors.m3tertiary)
                    : Appearance.colors.colSecondary
            },
            {
                key: "disk",
                shown: cfg.showDisk ?? false,
                icon: "hard_drive",
                label: "Disk",
                value: Math.round(ResourceUsage.diskUsedPercentage * 100) + "%",
                shape: MaterialShape.Shape.Circle,
                bgColor: Appearance.colors.colPrimaryContainer,
                shapeColor: ResourceUsage.diskUsedPercentage > 0.9 ? Appearance.colors.colError
                    : ResourceUsage.diskUsedPercentage > 0.6 ? (Appearance.colors.colTertiary || Appearance.m3colors.m3tertiary)
                    : Appearance.colors.colPrimary
            },
            {
                key: "igpu",
                shown: (cfg.showIgpu ?? false) && ResourceUsage.igpuAvailable,
                icon: "developer_board",
                label: "iGPU",
                value: Math.round(ResourceUsage.igpuUsage * 100) + "%",
                shape: MaterialShape.Shape.Pill,
                bgColor: Appearance.colors.colPrimaryContainer,
                shapeColor: ResourceUsage.igpuUsage > 0.9 ? Appearance.colors.colError
                    : ResourceUsage.igpuUsage > 0.6 ? (Appearance.colors.colTertiary || Appearance.m3colors.m3tertiary)
                    : Appearance.colors.colPrimary
            },
            {
                key: "dgpu",
                shown: (cfg.showDgpu ?? false) && ResourceUsage.dgpuAvailable,
                icon: "videogame_asset",
                label: "dGPU",
                value: ResourceUsage.dgpuSuspended ? "zzz" : Math.round(ResourceUsage.dgpuUsage * 100) + "%",
                shape: MaterialShape.Shape.Cookie4Sided,
                bgColor: Appearance.colors.colSecondaryContainer,
                shapeColor: !ResourceUsage.dgpuSuspended && ResourceUsage.dgpuUsage > 0.9 ? Appearance.colors.colError
                    : !ResourceUsage.dgpuSuspended && ResourceUsage.dgpuUsage > 0.6 ? (Appearance.colors.colTertiary || Appearance.m3colors.m3tertiary)
                    : Appearance.colors.colSecondary
            },
            {
                key: "battery",
                shown: (cfg.showBattery ?? true) && root.hasBattery,
                icon: Battery.isCharging ? "battery_charging_full"
                    : pct <= 0.30 ? "battery_alert"
                    : "battery_full",
                label: "Battery",
                value: Math.round(pct * 100) + "%",
                shape: MaterialShape.Shape.Cookie12Sided,
                bgColor: Appearance.colors.colTertiaryContainer,
                shapeColor: pct <= 0.30 ? Appearance.colors.colError
                    : pct <= 0.60 ? (Appearance.colors.colTertiary || Appearance.m3colors.m3tertiary)
                    : Appearance.colors.colPrimary
            },
            {
                key: "network",
                shown: cfg.showNetwork ?? false,
                icon: "speed",
                label: "Network",
                value: ResourceUsage.formatSpeedCompact(ResourceUsage.netTotalSpeed),
                shape: MaterialShape.Shape.Slanted,
                bgColor: Appearance.colors.colPrimaryContainer,
                shapeColor: Appearance.colors.colPrimary
            }
        ]
    }

    readonly property int enabledCount: {
        let n = 0
        for (let i = 0; i < allCards.length; i++) {
            if (allCards[i].shown) n++
        }
        return Math.max(1, n)
    }

    implicitWidth: grid.implicitWidth
    implicitHeight: grid.implicitHeight

    component StatCard: WidgetCard {
        id: statCard
        property bool shown: true
        property string icon: ""
        property string value: ""
        property string label: ""
        property int shape: MaterialShape.Shape.Cookie12Sided
        property color bgColor: Appearance.colors.colPrimaryContainer
        property color shapeColor: Appearance.colors.colPrimary

        implicitWidth: root.cardWidth
        implicitHeight: root.cardHeight
        widget: root
        color: statCard.bgColor

        visible: opacity > 0.01
        opacity: shown ? 1.0 : 0.0
        scale: shown ? 1.0 : 0.84

        Behavior on opacity {
            NumberAnimation { duration: 180; easing.type: Easing.OutCubic }
        }
        Behavior on scale {
            NumberAnimation { duration: 220; easing.type: Easing.OutCubic }
        }

        ColumnLayout {
            anchors {
                fill: parent
                margins: 14
            }
            spacing: -4

            MaterialShapeWrappedMaterialSymbol {
                Layout.alignment: Qt.AlignRight
                shape: statCard.shape
                color: statCard.shapeColor
                colSymbol: Appearance.colors.colOnPrimary
                text: statCard.icon
                iconSize: 18
                fill: 1
                padding: 6
                implicitWidth: 34
                implicitHeight: 34
            }

            Item { Layout.fillHeight: true }

            StyledText {
                text: statCard.value
                font.pixelSize: statCard.value.length > 4
                    ? Appearance.font.pixelSize.huge
                    : Appearance.font.pixelSize.hugeass
                font.weight: Font.Bold
                color: Wallpapers.isLightGlass ? "#111111" : Appearance.colors.colOnPrimaryContainer
                elide: Text.ElideRight
                Layout.fillWidth: true
            }

            StyledText {
                text: statCard.label
                font.pixelSize: Appearance.font.pixelSize.small
                color: Wallpapers.isLightGlass ? "#222222" : Appearance.colors.colOnPrimaryContainer
                opacity: Wallpapers.isLightGlass ? 0.85 : 0.6
            }
        }
    }

    Grid {
        id: grid
        readonly property int count: root.enabledCount
        readonly property int verticalRows: Math.min(4, count)
        readonly property int horizontalCols: Math.min(4, count)
        flow: root.isVertical ? Grid.TopToBottom : Grid.LeftToRight
        columns: root.isVertical ? Math.ceil(count / verticalRows) : horizontalCols
        rows: root.isVertical ? verticalRows : Math.ceil(count / horizontalCols)
        spacing: root.cardSpacing

        move: Transition {
            NumberAnimation { properties: "x,y"; duration: 220; easing.type: Easing.OutCubic }
        }

        Repeater {
            model: 9
            delegate: StatCard {
                required property int index
                readonly property var cardData: root.allCards[index]
                shown: cardData.shown
                icon: cardData.icon
                value: cardData.value
                label: cardData.label
                shape: cardData.shape
                bgColor: cardData.bgColor
                shapeColor: cardData.shapeColor
            }
        }
    }
    WidgetFlipHandle {
        anchorItem: root
        hoverActive: root.containsMouse
        locked: Config.options.background.widgetsLocked
        onClicked: {
            root.isVertical = !root.isVertical
            root.configEntry.vertical = root.isVertical
        }
    }
}
