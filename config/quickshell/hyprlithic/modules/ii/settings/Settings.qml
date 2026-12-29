//@ pragma Env QS_NO_RELOAD_POPUP=1
//@ pragma Env QT_QUICK_CONTROLS_STYLE=Basic
//@ pragma Env QT_QUICK_FLICKABLE_WHEEL_DECELERATION=10000
import Quickshell.Io
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Quickshell
import Quickshell.Wayland
import Quickshell.Hyprland
import qs
import qs.services
import qs.modules.common
import qs.modules.common.widgets
import qs.modules.common.functions as CF

Scope {
    id: root

    readonly property real sizeScale: Config.options.settings.style === "minimal" ? 0.75 : 1.0
    property bool isMinimal: Config.options.settings.style === "minimal"

    Component.onCompleted: {
        GlobalStates.settingsOpen = false;
    }

    Dashboard {}

    PanelWindow {
        id: panelWindow
        readonly property bool wantsOpen: GlobalStates.settingsOpen && Config.options.settings.style !== "dashboard"
        visible: wantsOpen

        function hide() {
            GlobalStates.settingsOpen = false;
        }

        exclusiveZone: 0
        implicitWidth: 980 * root.sizeScale
        implicitHeight: 665 * root.sizeScale
        WlrLayershell.namespace: "quickshell:settings"
        WlrLayershell.layer: WlrLayer.Overlay
        WlrLayershell.keyboardFocus: wantsOpen ? WlrKeyboardFocus.OnDemand : WlrKeyboardFocus.None
        color: "transparent"

        anchors {
            top: true
            bottom: true
            left: true
            right: true
        }

        onVisibleChanged: {
            if (visible) {
                settingsWindow.userMoved = false;
                settingsWindow.opacity = 0;
                settingsWindow.scale = 0.95;
                Qt.callLater(() => {
                    if (panelWindow.visible) {
                        GlobalFocusGrab.addDismissable(panelWindow);
                        settingsWindow.opacity = 1;
                        settingsWindow.scale = 1;
                    }
                });
            } else {
                GlobalFocusGrab.removeDismissable(panelWindow);
                GlobalStates.currentPageInstance = null;
            }
        }

        Component.onDestruction: {
            GlobalFocusGrab.removeDismissable(panelWindow);
            GlobalStates.currentPageInstance = null;
        }

        Connections {
            target: GlobalFocusGrab
            function onDismissed() {
                if (panelWindow.visible) panelWindow.hide();
            }
        }

        Rectangle {
            anchors.fill: parent
            color: "transparent"
            opacity: panelWindow.wantsOpen ? 1 : 0
            z: 0
            Behavior on opacity {
                NumberAnimation { duration: 200; easing.type: Easing.OutCubic }
            }
            MouseArea {
                anchors.fill: parent
                propagateComposedEvents: false
                onClicked: panelWindow.hide()
            }
        }

        Rectangle {
            id: settingsWindow
            width: Math.max(320, Math.min(Math.max(320, panelWindow.width - (root.isMinimal ? 70 : 80)), 980 * root.sizeScale))
            height: Math.max(240, Math.min(Math.max(240, panelWindow.height - 80), 665 * root.sizeScale))
            color: Config.options.background.widgets.glass.enable ? "transparent" : Appearance.colors.colUiBackground
            border.width: Config.options.settings.borderSize
            border.color: CF.ColorUtils.transparentize(Appearance.getColorFromName(Config.options.settings.borderColor), 0.8)
            radius: !root.isMinimal ? Appearance.rounding.screenRounding - Appearance.sizes.hyprlandGapsOut + 5 : Appearance.rounding.screenRounding + 5
            z: 1

            WindowGlass {
                anchors.fill: parent
                glassEnabled: panelWindow.visible && settingsWindow.width > 0 && settingsWindow.height > 0
                cardRadius: parent?.radius ?? 0
                tint: Appearance.colors.colUiBackground
            }

            property bool userMoved: false
            anchors.centerIn: userMoved ? undefined : parent

            opacity: 0
            scale: 0.95

            Behavior on opacity {
                NumberAnimation { duration: 200; easing.type: Easing.OutCubic }
            }
            Behavior on scale {
                NumberAnimation { duration: 200; easing.type: Easing.OutCubic }
            }

            Keys.onTabPressed: (event) => {
                const count = settingsContent.pages.length;
                settingsContent.currentPage = (settingsContent.currentPage + 1) % count;
                settingsContent.showingProfile = false;
                event.accepted = true;
            }

            Keys.onBacktabPressed: (event) => {
                const count = settingsContent.pages.length;
                settingsContent.currentPage = (settingsContent.currentPage - 1 + count) % count;
                settingsContent.showingProfile = false;
                event.accepted = true;
            }

            Keys.onPressed: (event) => {
                if (event.key === Qt.Key_Escape) {
                    if (settingsContent.handleEscape && settingsContent.handleEscape()) {
                        event.accepted = true;
                        return;
                    }
                    panelWindow.hide();
                    event.accepted = true;
                    return;
                }

                if ((event.modifiers & Qt.ControlModifier) && event.key === Qt.Key_F) {
                    if (settingsContent.focusSearch) {
                        settingsContent.focusSearch();
                        event.accepted = true;
                        return;
                    }
                }

                if (event.key === Qt.Key_Down || event.key === Qt.Key_Up) {
                    const instance = GlobalStates.currentPageInstance;
                    if (instance && instance.contentY !== undefined) {
                        const step = 60;
                        const delta = event.key === Qt.Key_Down ? step : -step;
                        const maxY = Math.max(0, (instance.contentHeight ?? 0) - instance.height);
                        instance.contentY = Math.max(0, Math.min(maxY, instance.contentY + delta));
                    }
                    event.accepted = true;
                    return;
                }
            }

            Rectangle {
                id: dragHandle
                anchors.top: parent.top
                anchors.left: parent.left
                anchors.right: parent.right
                height: 32
                color: "transparent"
                z: 2

                MouseArea {
                    anchors.fill: parent
                    cursorShape: Qt.SizeAllCursor
                    drag.target: settingsWindow
                    drag.axis: Drag.XAndYAxis
                    onPressed: settingsWindow.userMoved = true
                    onDoubleClicked: settingsWindow.userMoved = false
                }
            }

            Loader {
                id: settingsContentLoader
                anchors.fill: parent
                active: panelWindow.wantsOpen
                sourceComponent: SettingsContent {
                    anchors.fill: parent
                }
            }
        }
    }

    IpcHandler {
        target: "settings"
        function toggle(): void { GlobalStates.settingsOpen = !GlobalStates.settingsOpen; }
        function open(): void   { GlobalStates.settingsOpen = true; }
        function close(): void  { GlobalStates.settingsOpen = false; }
    }

    CompositorGlobalShortcut {
        name: "settingsToggle"
        description: "Toggles settings panel"
        onPressed: GlobalStates.settingsOpen = !GlobalStates.settingsOpen;
    }
}