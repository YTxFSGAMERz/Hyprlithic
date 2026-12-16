import QtQuick
import qs.modules.common

Rectangle {
    id: root
    required property var widget
    property bool blurred: Config.options.background.widgets.blurWidgets
    property bool shadowed: Config.options.background.widgets.shadow
    property color tint: Appearance.colors.colLayer1
    property real tintOpacity: 0.55
    property bool glass: true
    readonly property bool glassOn: root.glass && Config.options.background.widgets.glass.enable
    readonly property bool blurOn: root.blurred && !glassOn
    readonly property bool backdropActive: (glassOn || blurOn) && (root.widget?.wallpaperItem ?? null) !== null

    radius: Appearance.rounding?.verylarge ?? 30
    color: glassOn ? "transparent" : Appearance.colors.colPrimaryContainer

    StyledRectangularShadow {
        target: root
        z: -2
        visible: root.shadowed
    }

    WidgetBackdrop {
        id: cardBackdrop
        readonly property real margin: root.blurOn ? fastBlurred.oversample : 0
        x: -margin
        y: -margin
        width: root.width + margin * 2
        height: root.height + margin * 2
        baseBackdrop: root.widget?.wallpaperItem ?? null
        widgetCanvas: root.widget?.widgetCanvas ?? null
        ownerWidget: root.widget ?? null
        overscan: margin
        active: root.backdropActive
        trackX: (root.widget?.x ?? 0) + root.x
        trackY: (root.widget?.y ?? 0) + root.y
        visible: root.backdropActive
    }

    FrostedGlass {
        anchors.fill: parent
        blurSource: cardBackdrop
        hideSource: true
        cardRadius: root.radius
        tint: Appearance.colors.colPrimaryContainer
        trackX: root.widget.x + root.x
        trackY: root.widget.y + root.y
        visible: root.glassOn
    }

    FastBlurred {
        id: fastBlurred
        anchors.fill: parent
        anchors.margins: root.blurred ? -1 : 0
        blurSource: cardBackdrop
        hideSource: true
        cardRadius: root.radius + (root.blurred ? 1 : 0)
        tint: root.tint
        tintOpacity: root.tintOpacity
        trackX: root.widget.x + root.x
        trackY: root.widget.y + root.y
        visible: root.blurOn
    }
}
