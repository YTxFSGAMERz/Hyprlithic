pragma ComponentBehavior: Bound

import QtCore
import QtQuick
import QtQuick.Layouts
import Quickshell
import Quickshell.Wayland
import Quickshell.Hyprland
import Quickshell.Io
import qs
import qs.services
import qs.modules.common
import qs.modules.common.widgets
import qs.modules.common.functions

Scope {
    id: root

    readonly property string desktopDir: FileUtils.trimFileProtocol(
        StandardPaths.writableLocation(StandardPaths.DesktopLocation)
    ).replace(/\/$/, "")

    function openCentered(shouldOpen) {
        if (!shouldOpen) {
            GlobalStates.desktopMenuOpen = false
            return
        }
        const focusedName = Hyprland.focusedMonitor?.name
        const screen = Quickshell.screens.find(s => s.name === focusedName) ?? Quickshell.screens[0]
        GlobalStates.desktopMenuScreen = screen
        GlobalStates.desktopMenuX = screen.width / 2
        GlobalStates.desktopMenuY = screen.height / 2
        GlobalStates.desktopMenuOpen = true
    }

    IpcHandler {
        target: "desktopMenu"
        function open(): void {
            root.openCentered(true)
        }
        function close(): void {
            root.openCentered(false)
        }
        function toggle(): void {
            root.openCentered(!GlobalStates.desktopMenuOpen)
        }
    }

    function createNewFolder() {
        const dir = root.desktopDir
        const cmd = `mkdir -p '${StringUtils.shellSingleQuoteEscape(dir)}' && base='${StringUtils.shellSingleQuoteEscape(dir)}/Untitled Folder'; target="$base"; i=2; while [ -e "$target" ]; do target="$base $i"; i=$((i+1)); done; mkdir -p "$target" && notify-send "New Folder" "Created $(basename "$target") on Desktop" -a "Desktop" -i "folder-new"`
        Quickshell.execDetached(["bash", "-c", cmd])
    }

    Timer {
        id: screenshotDelay
        interval: 180
        repeat: false
        onTriggered: Quickshell.execDetached(["qs", "-p", Quickshell.shellPath(""), "ipc", "call", "region", "screenshot"])
    }

    function closeAndRun(fn) {
        Qt.callLater(() => {
            GlobalStates.desktopMenuOpen = false
            if (fn) fn()
        })
    }

    // Menu window
    Loader {
        active: GlobalStates.desktopMenuOpen
        sourceComponent: PanelWindow {
            id: menuWindow

            screen: GlobalStates.desktopMenuScreen ?? Quickshell.screens[0]

            color: "transparent"
            exclusionMode: ExclusionMode.Ignore
            exclusiveZone: 0
            WlrLayershell.namespace: "quickshell:desktopMenu"
            WlrLayershell.layer: WlrLayer.Overlay
            WlrLayershell.keyboardFocus: GlobalStates.desktopMenuOpen ? WlrKeyboardFocus.OnDemand : WlrKeyboardFocus.None

            anchors {
                top: true
                bottom: true
                left: true
                right: true
            }

            property Component openSubmenuComponent: null
            property real submenuAnchorY: 0
            property real submenuWidth: 284

            Timer {
                id: submenuCloseTimer
                interval: 280
                onTriggered: {
                    if (!(submenuLoader.item?.submenuHovered ?? false)) {
                        menuWindow.openSubmenuComponent = null
                    }
                }
            }

            MouseArea {
                anchors.fill: parent
                acceptedButtons: Qt.LeftButton | Qt.RightButton
                onClicked: GlobalStates.desktopMenuOpen = false
            }

            StyledRectangularShadow {
                target: menuCard
                radius: menuCard.radius
            }

            // macOS-style unified Liquid Glass context menu card
            Rectangle {
                id: menuCard
                readonly property color fgColor: Wallpapers.isLightGlass ? "#111111" : Appearance.colors.colOnLayer1
                width: 278
                implicitHeight: menuCol.implicitHeight + 12
                x: Math.min(Math.max(GlobalStates.desktopMenuX, 8), menuWindow.width - width - 8)
                y: Math.min(Math.max(GlobalStates.desktopMenuY, 8), menuWindow.height - implicitHeight - 8)
                radius: Appearance.rounding.normal
                color: Config.options.background.widgets.glass.enable ? "transparent" : Appearance.colors.colUiBackground
                border.width: 1
                border.color: ColorUtils.transparentize(Appearance.colors.colLayer0Border, 0.72)

                scale: 0.92
                opacity: 0
                transformOrigin: Item.TopLeft

                Component.onCompleted: {
                    scale = 1.0
                    opacity = 1.0
                    menuCard.forceActiveFocus()
                }

                Keys.onEscapePressed: GlobalStates.desktopMenuOpen = false

                Behavior on scale {
                    animation: Appearance.animation.elementMoveEnter.numberAnimation.createObject(this)
                }
                Behavior on opacity {
                    animation: Appearance.animation.elementMoveFast.numberAnimation.createObject(this)
                }

                WindowGlass {
                    anchors.fill: parent
                    glassEnabled: Config.options.background.widgets.glass.enable
                    cardRadius: menuCard.radius
                    tint: Appearance.colors.colUiBackground
                }

                MouseArea {
                    anchors.fill: parent
                    acceptedButtons: Qt.AllButtons
                }

                Component {
                    id: widgetsSubmenu
                    WidgetsSubmenu {}
                }

                ColumnLayout {
                    id: menuCol
                    anchors { fill: parent; margins: 6 }
                    spacing: 2

                    Repeater {
                        model: [
                            { type: "item", icon: "create_new_folder", label: Translation.tr("New Folder"), kind: "newFolder", shortcut: "" },
                            { type: "item", icon: "folder_open", label: Translation.tr("Open Desktop in Files"), kind: "files", shortcut: "" },
                            { type: "item", icon: "terminal", label: Translation.tr("Open Terminal"), kind: "terminal", shortcut: "Super+Enter" },
                            { type: "item", icon: "stacks", label: Translation.tr("DropShelf"), kind: "dropshelf", shortcut: "" },
                            { type: "divider" },
                            { type: "item", icon: "widgets", label: Translation.tr("Widgets"), kind: "widgets", shortcut: "" },
                            {
                                type: "item",
                                icon: Appearance.m3colors.darkmode ? "light_mode" : "dark_mode",
                                label: Appearance.m3colors.darkmode ? Translation.tr("Switch to Light Mode") : Translation.tr("Switch to Dark Mode"),
                                kind: "toggleTheme",
                                shortcut: ""
                            },
                            { type: "divider" },
                            { type: "item", icon: "screenshot_region", label: Translation.tr("Take Screenshot"), kind: "screenshot", shortcut: "Super+Shift+S" },
                            { type: "item", icon: "settings", label: Translation.tr("Settings..."), kind: "settings", shortcut: "Super+Esc" },
                            { type: "divider" },
                            { type: "item", icon: "lock", label: Translation.tr("Lock Screen"), kind: "lock", shortcut: "" },
                            { type: "item", icon: "power_settings_new", label: Translation.tr("Power Menu..."), kind: "power", shortcut: "Ctrl+Alt+Del" }
                        ]

                        delegate: Item {
                            id: entryRoot
                            required property var modelData
                            readonly property bool isDivider: modelData.type === "divider"

                            Layout.fillWidth: true
                            implicitHeight: isDivider ? 7 : 34

                            Rectangle {
                                visible: entryRoot.isDivider
                                anchors.verticalCenter: parent.verticalCenter
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.leftMargin: 8
                                anchors.rightMargin: 8
                                height: 1
                                color: ColorUtils.transparentize(Appearance.colors.colOutlineVariant, 0.45)
                            }

                            RippleButton {
                                id: rowButton
                                visible: !entryRoot.isDivider
                                anchors.fill: parent
                                buttonRadius: Appearance.rounding.small
                                colBackground: "transparent"
                                colBackgroundHover: ColorUtils.transparentize(menuCard.fgColor, 0.88)
                                colRipple: ColorUtils.transparentize(menuCard.fgColor, 0.8)

                                contentItem: RowLayout {
                                    anchors { fill: parent; leftMargin: 10; rightMargin: 10 }
                                    spacing: 10

                                    MaterialSymbol {
                                        text: entryRoot.modelData.icon ?? ""
                                        iconSize: 17
                                        color: menuCard.fgColor
                                    }

                                    StyledText {
                                        Layout.fillWidth: true
                                        text: entryRoot.modelData.label ?? ""
                                        font.pixelSize: Appearance.font.pixelSize.small
                                        color: menuCard.fgColor
                                        elide: Text.ElideRight
                                    }

                                    Rectangle {
                                        visible: entryRoot.modelData.kind === "dropshelf" && DropShelf.items.length > 0
                                        implicitWidth: countText.implicitWidth + 10
                                        implicitHeight: 18
                                        radius: 9
                                        color: ColorUtils.transparentize(Appearance.colors.colPrimary, 0.75)
                                        StyledText {
                                            id: countText
                                            anchors.centerIn: parent
                                            text: DropShelf.items.length
                                            font.pixelSize: Appearance.font.pixelSize.smaller
                                            color: menuCard.fgColor
                                        }
                                    }

                                    StyledText {
                                        visible: (entryRoot.modelData.shortcut ?? "") !== "" && entryRoot.modelData.kind !== "widgets"
                                        text: entryRoot.modelData.shortcut ?? ""
                                        font.pixelSize: Appearance.font.pixelSize.smaller
                                        color: menuCard.fgColor
                                        opacity: 0.55
                                    }

                                    MaterialSymbol {
                                        visible: entryRoot.modelData.kind === "widgets"
                                        text: "chevron_right"
                                        iconSize: 16
                                        color: menuCard.fgColor
                                        opacity: 0.65
                                    }
                                }

                                HoverHandler {
                                    onHoveredChanged: {
                                        if (entryRoot.modelData.kind === "widgets") {
                                            if (hovered) {
                                                submenuCloseTimer.stop()
                                                menuWindow.submenuAnchorY = menuCard.y + entryRoot.mapToItem(menuCard, 0, 0).y - 6
                                                menuWindow.openSubmenuComponent = widgetsSubmenu
                                            } else {
                                                submenuCloseTimer.restart()
                                            }
                                        } else if (hovered && menuWindow.openSubmenuComponent !== null) {
                                            submenuCloseTimer.restart()
                                        }
                                    }
                                }

                                onClicked: {
                                    switch (entryRoot.modelData.kind) {
                                    case "newFolder":
                                        root.closeAndRun(() => root.createNewFolder())
                                        break
                                    case "files":
                                        root.closeAndRun(() => Quickshell.execDetached(["nautilus", root.desktopDir]))
                                        break
                                    case "terminal":
                                        root.closeAndRun(() => Quickshell.execDetached(["kitty", "-1", "--directory", root.desktopDir]))
                                        break
                                    case "dropshelf":
                                        root.closeAndRun(() => {
                                            GlobalStates.dropShelfX = GlobalStates.desktopMenuX
                                            GlobalStates.dropShelfY = GlobalStates.desktopMenuY
                                            GlobalStates.dropShelfOpen = true
                                        })
                                        break
                                    case "widgets":
                                        submenuCloseTimer.stop()
                                        menuWindow.submenuAnchorY = menuCard.y + entryRoot.mapToItem(menuCard, 0, 0).y - 6
                                        menuWindow.openSubmenuComponent = menuWindow.openSubmenuComponent === null ? widgetsSubmenu : null
                                        break
                                    case "toggleTheme":
                                        root.closeAndRun(() => Quickshell.execDetached([
                                            Directories.wallpaperSwitchScriptPath,
                                            "--mode",
                                            Appearance.m3colors.darkmode ? "light" : "dark",
                                            "--noswitch"
                                        ]))
                                        break
                                    case "screenshot":
                                        root.closeAndRun(() => screenshotDelay.restart())
                                        break
                                    case "settings":
                                        root.closeAndRun(() => { GlobalStates.settingsOpen = true })
                                        break
                                    case "lock":
                                        root.closeAndRun(() => { GlobalStates.screenLocked = true })
                                        break
                                    case "power":
                                        root.closeAndRun(() => { GlobalStates.sessionOpen = true })
                                        break
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // SubMenu
            Loader {
                id: submenuLoader
                readonly property bool isOpen: menuWindow.openSubmenuComponent !== null
                readonly property bool childHovered: item?.submenuHovered ?? false
                active: isOpen || opacity > 0.01
                visible: active
                width: menuWindow.submenuWidth
                sourceComponent: menuWindow.openSubmenuComponent !== null ? menuWindow.openSubmenuComponent : lastSubmenuComponent

                property Component lastSubmenuComponent: null
                onSourceComponentChanged: {
                    if (menuWindow.openSubmenuComponent !== null) {
                        lastSubmenuComponent = menuWindow.openSubmenuComponent
                    }
                }

                onChildHoveredChanged: {
                    if (childHovered) submenuCloseTimer.stop()
                    else if (!submenuHoverHandler.hovered) submenuCloseTimer.restart()
                }

                x: (menuCard.x + menuCard.width + 6 + menuWindow.submenuWidth > menuWindow.width)
                    ? menuCard.x - menuWindow.submenuWidth - 6
                    : menuCard.x + menuCard.width + 6

                y: Math.min(
                    Math.max(menuWindow.submenuAnchorY, 8),
                    menuWindow.height - (item?.implicitHeight ?? 0) - 8
                )

                scale: isOpen ? 1.0 : 0.94
                opacity: isOpen ? 1.0 : 0.0
                transformOrigin: Item.TopLeft

                Behavior on scale {
                    animation: Appearance.animation.elementMoveEnter.numberAnimation.createObject(this)
                }
                Behavior on opacity {
                    animation: Appearance.animation.elementMoveFast.numberAnimation.createObject(this)
                }

                HoverHandler {
                    id: submenuHoverHandler
                    onHoveredChanged: {
                        if (hovered || submenuLoader.childHovered) submenuCloseTimer.stop()
                        else submenuCloseTimer.restart()
                    }
                }
            }
        }
    }
}
