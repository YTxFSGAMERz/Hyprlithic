pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import qs.services
import qs.modules.common
import qs.modules.common.widgets
import qs.modules.common.functions

ComboBox {
    id: root

    property string buttonIcon: ""
    property real buttonRadius: height / 2
    property bool glass: false
    property Item glassBlurSource: null
    property real glassTintOpacity: 0.06
    property Item popupBlurSource: null
    property real popupGlassTintOpacity: 0.12
    readonly property bool glassActive: glass && (Config.options?.background.widgets.glass.enable ?? false)
    property color colBackground: Appearance.colors.colSecondaryContainer
    property color colBackgroundHover: Appearance.colors.colSecondaryContainerHover
    property color colBackgroundActive: Appearance.colors.colSecondaryContainerActive
    property color colText: Appearance.colors.colOnSecondaryContainer

    implicitHeight: 40
    Layout.fillWidth: true

    background: Rectangle {
        radius: root.buttonRadius
        color: root.glassActive ? ((root.down && !root.popup.visible) || root.hovered ? ColorUtils.transparentize(root.colBackgroundHover, 0.6) : "transparent") : (root.down && !root.popup.visible) ? root.colBackgroundActive : root.hovered ? root.colBackgroundHover : root.colBackground

        WindowGlass {
            anchors.fill: parent
            glassEnabled: root.glassActive && root.glassBlurSource === null
            captureWindows: false
            cardRadius: root.buttonRadius
        }

        Loader {
            anchors.fill: parent
            active: root.glassActive && root.glassBlurSource !== null
            sourceComponent: FrostedGlass {
                blurSource: root.glassBlurSource
                cardRadius: root.buttonRadius
                tint: root.colBackground
                tintOpacity: root.glassTintOpacity
            }
        }

        Behavior on color {
            animation: Appearance.animation.elementMoveFast.colorAnimation.createObject(this)
        }

        MouseArea {
            anchors.fill: parent
            acceptedButtons: Qt.NoButton
            cursorShape: Qt.PointingHandCursor
        }
    }

    indicator: MaterialSymbol {
        x: root.width - width - 16
        y: root.height / 2 - height / 2
        text: "keyboard_arrow_down"
        iconSize: Appearance.font.pixelSize.larger
        color: root.colText

        rotation: root.popup.visible ? 180 : 0
        Behavior on rotation {
            animation: Appearance.animation.elementMoveFast.numberAnimation.createObject(this)
        }
    }

    contentItem: Item {
        implicitWidth: buttonLayout.implicitWidth
        implicitHeight: buttonLayout.implicitHeight

        RowLayout {
            id: buttonLayout
            anchors.fill: parent
            spacing: 8
            anchors.leftMargin: 16
            anchors.rightMargin: 16

            Loader {
                Layout.alignment: Qt.AlignVCenter
                active: root.buttonIcon.length > 0 || !!(root.currentIndex >= 0 && typeof root.model[root.currentIndex] === 'object' && root.model[root.currentIndex]?.icon)
                visible: active
                sourceComponent: MaterialSymbol {
                    text: {
                        if (root.currentIndex >= 0 && typeof root.model[root.currentIndex] === 'object' && root.model[root.currentIndex]?.icon) {
                            return root.model[root.currentIndex].icon;
                        }
                        return root.buttonIcon;
                    }
                    iconSize: Appearance.font.pixelSize.larger
                    color: root.colText
                }
            }

            StyledText {
                Layout.fillWidth: true
                Layout.alignment: Qt.AlignVCenter
                color: root.colText
                text: root.displayText
                elide: Text.ElideRight
                verticalAlignment: Text.AlignVCenter
            }
        }
    }

    delegate: ItemDelegate {
        id: itemDelegate
        width: ListView.view ? ListView.view.width : root.width
        implicitHeight: 40

        required property var model
        required property int index
        property color color: {
            if (root.currentIndex === itemDelegate.index) {
                if (itemDelegate.down) return root.glassActive ? Qt.rgba(root.colText.r, root.colText.g, root.colText.b, 0.28) : Appearance.colors.colSecondaryContainerActive;
                if (itemDelegate.hovered) return root.glassActive ? Qt.rgba(root.colText.r, root.colText.g, root.colText.b, 0.22) : Appearance.colors.colSecondaryContainerHover;
                return root.glassActive ? Qt.rgba(root.colText.r, root.colText.g, root.colText.b, 0.16) : Appearance.colors.colSecondaryContainer;
            } else {
                if (itemDelegate.down) return root.glassActive ? ColorUtils.transparentize(Appearance.colors.colLayer3Active, 0.45) : Appearance.colors.colLayer3Active;
                if (itemDelegate.hovered) return root.glassActive ? ColorUtils.transparentize(Appearance.colors.colLayer3Hover, 0.45) : Appearance.colors.colLayer3Hover;
                return ColorUtils.transparentize(Appearance.colors.colLayer3);
            }
        }
        property color colText: (root.currentIndex === itemDelegate.index && !root.glassActive) ? Appearance.colors.colOnSecondaryContainer : root.colText

        background: Rectangle {
            anchors.fill: parent
            radius: Appearance.rounding.small
            color: itemDelegate.color

            Behavior on color {
                animation: Appearance.animation.elementMoveFast.colorAnimation.createObject(this)
            }

            MouseArea {
                anchors.fill: parent
                acceptedButtons: Qt.NoButton
                cursorShape: Qt.PointingHandCursor
            }
        }

        contentItem: RowLayout {
            spacing: 8
            anchors.leftMargin: 12
            anchors.rightMargin: 12

            Loader {
                Layout.alignment: Qt.AlignVCenter
                Layout.preferredHeight: Appearance.font.pixelSize.larger
                active: typeof itemDelegate.model === 'object' && itemDelegate.model?.icon?.length > 0
                visible: active

                sourceComponent: Item {
                    implicitWidth: icon.implicitWidth
                    implicitHeight: Appearance.font.pixelSize.larger

                    MaterialSymbol {
                        id: icon
                        anchors.centerIn: parent
                        text: itemDelegate.model?.icon ?? ""
                        iconSize: Appearance.font.pixelSize.larger
                        color: itemDelegate.colText
                    }
                }
            }

            StyledText {
                Layout.fillWidth: true
                Layout.preferredHeight: Appearance.font.pixelSize.larger
                color: itemDelegate.colText
                text: itemDelegate.model[root.textRole]
                elide: Text.ElideRight
                verticalAlignment: Text.AlignVCenter
            }
        }
    }

    popup: Popup {
        y: root.height + 4
        width: root.width
        height: Math.min(listView.contentHeight + topPadding + bottomPadding, 300)
        padding: 8

        enter: Transition {
            PropertyAnimation {
                properties: "opacity"
                to: 1
                duration: Appearance.animation.elementMoveFast.duration
                easing.type: Easing.BezierSpline
                easing.bezierCurve: Appearance.animation.elementMoveFast.bezierCurve
            }
        }

        exit: Transition {
            PropertyAnimation {
                properties: "opacity"
                to: 0
                duration: Appearance.animation.elementMoveFast.duration
                easing.type: Easing.BezierSpline
                easing.bezierCurve: Appearance.animation.elementMoveFast.bezierCurve
            }
        }

        background: Item {
            StyledRectangularShadow {
                target: popupBackground
            }

            Rectangle {
                id: popupBackground
                anchors.fill: parent
                radius: Appearance.rounding.normal
                color: root.glassActive ? "transparent" : Appearance.m3colors.m3surfaceContainerHigh
                border.width: root.glassActive ? 1 : 0
                border.color: ColorUtils.transparentize(Appearance.colors.colOutlineVariant, 0.55)

                WindowGlass {
                    anchors.fill: parent
                    glassEnabled: root.glassActive && root.popupBlurSource === null
                    captureWindows: true
                    cardRadius: popupBackground.radius
                    tint: (root.colText === "#FFFFFF" || Appearance.m3colors.darkmode) ? "#16161c" : Appearance.m3colors.m3surfaceContainerHigh
                    tintStrength: 0.08
                }

                Loader {
                    anchors.fill: parent
                    active: root.glassActive && root.popupBlurSource !== null
                    sourceComponent: FrostedGlass {
                        blurSource: root.popupBlurSource
                        cardRadius: popupBackground.radius
                        tint: Appearance.m3colors.m3surfaceContainerHigh
                        tintOpacity: root.popupGlassTintOpacity
                    }
                }
            }
        }

        contentItem: StyledListView {
            id: listView
            clip: true
            implicitHeight: contentHeight
            spacing: 2
            model: root.popup.visible ? root.delegateModel : null
            currentIndex: root.highlightedIndex
        }
    }
}
