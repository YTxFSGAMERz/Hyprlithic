import qs.modules.common
import qs.services
import QtQuick
import Quickshell
import Quickshell.Hyprland
import Quickshell.Io
pragma Singleton
pragma ComponentBehavior: Bound

Singleton {
    id: root
    signal requestBluetoothDialog()
    property bool barOpen: true
    property bool barStyleEditorOpen: false
    property bool crosshairOpen: false
    property bool equalizerOpen: false
    property bool sidebarLeftOpen: false
    property bool sidebarRightOpen: false
    property bool mediaControlsOpen: false
    property bool osdBrightnessOpen: false
    property bool settingsOpen: false
    property bool osdVolumeOpen: false
    property bool oskOpen: false
    property bool overlayOpen: false
    property bool overviewOpen: false
    property bool regionSelectorOpen: false
    property bool searchOpen: false
    property bool screenLocked: false
    property bool screenLockContainsCharacters: false
    property bool screenUnlockFailed: false
    property bool screenTranslatorOpen: false
    property bool sessionOpen: false
    property bool superDown: false
    property bool superReleaseMightTrigger: true
    property bool wallpaperSelectorOpen: false
    property bool workspaceShowNumbers: false
    property var settingsTarget: null

    function openSettingsAt(pageId, label, section, subsection) {
        if (Config.options.settings.style === "dashboard") {
            const groupMap = {
                general: Translation.tr("General"),
                interface: Translation.tr("Interface"),
                bar: Translation.tr("Bar"),
                desktop: Translation.tr("Desktop"),
                hyprland: Translation.tr("Hyprland"),
                services: Translation.tr("Services"),
            };
            root.dashboardPage = 4;
            if (groupMap[pageId]) root.dashboardGroup = groupMap[pageId];
        }
        root.settingsOpen = true;
        Qt.callLater(() => {
            root.settingsTarget = { page: pageId, label: label ?? "", section: section ?? "", subsection: subsection ?? "" };
        });
    }
    property Item currentPageInstance: null
    property list<real> visualizerPoints: []
    property bool desktopWidgetKeyboardFocus: false
    property bool desktopMenuOpen: false
    property var desktopMenuScreen: null
    property real desktopMenuX: 0
    property real desktopMenuY: 0
    property string wallpaperSelectorTarget: "wallpaper"
    property bool dropShelfOpen: false
    property real dropShelfX: 0
    property real dropShelfY: 0
    property string osdIndicatorType: "volume"
    property bool barCenterOnly: false
    property int dashboardPage: 0
    property string dashboardGroup: ""
    property var frameHover: ({})
    function setFrameHover(screenName, side, hovered) {
        const key = `${screenName}:${side}`;
        if ((root.frameHover[key] ?? false) === hovered) return;
        const next = Object.assign({}, root.frameHover);
        next[key] = hovered;
        root.frameHover = next;
    }
    function isFrameHovered(screenName, side) {
        return root.frameHover[`${screenName}:${side}`] ?? false;
    }
    property bool diSessionOpen: false
    property bool startupLockPending: true

    Timer {
        interval: 3000
        running: true
        onTriggered: root.startupLockPending = false
    }

    readonly property bool dynamicIslandEnabled: Config.options.bar.layouts.leftLayout.includes("dynamicIsland")
        || Config.options.bar.layouts.middleLayout.includes("dynamicIsland")
        || Config.options.bar.layouts.rightLayout.includes("dynamicIsland")

    signal centeredWallpaperThumpRequested()

    // Shared by desktop (Background) and lock screen (LockSurface) scroll-to-cycle
    readonly property var centeredShapeOptions: [
        "Circle", "Square", "Slanted", "Arch", "Arrow", "SemiCircle", "Oval", "Pill",
        "Triangle", "Diamond", "ClamShell", "Pentagon", "Gem", "Sunny", "VerySunny",
        "Cookie4Sided", "Cookie6Sided", "Cookie7Sided", "Cookie9Sided", "Cookie12Sided",
        "Ghostish", "Clover4Leaf", "Clover8Leaf", "Burst", "SoftBurst", "Flower",
        "Puffy", "PuffyDiamond", "PixelCircle", "Bun", "Heart"
    ]
    function cycleCenteredWallpaperShape(direction) {
        const opts = root.centeredShapeOptions
        const i = opts.indexOf(Config.options.background.centeredWallpaperShape)
        Config.options.background.centeredWallpaperShape = opts[(i + direction + opts.length) % opts.length]
    }

    readonly property var hotCornerOptions: [
        { displayName: Translation.tr("None"),                  value: "none" },
        { displayName: Translation.tr("Left Sidebar"),           value: "sidebarLeftOpen" },
        { displayName: Translation.tr("Right Sidebar"),          value: "sidebarRightOpen" },
        { displayName: Translation.tr("Overview Launcher"),               value: "overviewOpen" },
        { displayName: Translation.tr("Wallpaper Selector"),     value: "wallpaperSelectorOpen" },
        { displayName: Translation.tr("Media Controls"),         value: "mediaControlsOpen" },
        { displayName: Translation.tr("Overlay"),                value: "overlayOpen" },
        { displayName: Translation.tr("ScreenShot Region"),        value: "regionSelectorOpen" },
        { displayName: Translation.tr("Screen Translator"),      value: "screenTranslatorOpen" },
        { displayName: Translation.tr("On-screen Keyboard"),     value: "oskOpen" },
        { displayName: Translation.tr("Session Menu"),           value: "sessionOpen" },
        { displayName: Translation.tr("Equalizer"),           value: "equalizerOpen" }
    ]

    readonly property bool splitMode: Quickshell.env("QS_SPLIT_MODE") === "1"
    readonly property string qsRole: Quickshell.env("QS_ROLE") ?? ""

    Process {
        id: ipcCaller
    }

    function remoteCall(target, method) {
        if (!target || !method) return;
        const ipcBin = `${Quickshell.env("HOME")}/.local/bin/hyprlithic-ipc`;
        ipcCaller.exec([ipcBin, target, method]);
    }

    readonly property var _remoteToggleMap: ({
        sidebarLeftOpen: { role: "panels", target: "sidebarLeft", method: "toggle" },
        sidebarRightOpen: { role: "panels", target: "sidebarRight", method: "toggle" },
        overviewOpen: { role: "panels", target: "search", method: "toggle" },
        settingsOpen: { role: "panels", target: "settings", method: "toggle" },
        oskOpen: { role: "panels", target: "osk", method: "toggle" },
        overlayOpen: { role: "panels", target: "overlay", method: "toggle" },
        screenTranslatorOpen: { role: "panels", target: "screenTranslator", method: "toggle" },
        mediaControlsOpen: { role: "notify", target: "mediaControls", method: "toggle" },
        sessionOpen: { role: "security", target: "session", method: "toggle" },
        wallpaperSelectorOpen: { role: "background", target: "wallpaperSelector", method: "toggle" },
        barOpen: { role: "bar", target: "bar", method: "toggle" }
    })

    function toggleState(name) {
        if (!name || name === "none") return;
        const route = root._remoteToggleMap[name];
        if (root.splitMode && route && root.qsRole !== route.role) {
            root.remoteCall(route.target, route.method);
            return;
        }
        root[name] = !root[name];
    }
    
    onSidebarRightOpenChanged: {
        if (GlobalStates.sidebarRightOpen) {
            Notifications.timeoutAll();
            Notifications.markAllRead();
        }
    }

    Timer {
        id: barRefreshTimer
        interval: 200
        repeat: false
        onTriggered: {
            root.barOpen = true
        }
    }

    function refreshBar() {
        if (!root.barOpen) return;
        root.barOpen = false
        barRefreshTimer.restart()
    }

    property var _workspaceNumberShortcut: null
    property var _backgroundIpc: null
    property var _centeredWallpaperShortcut: null

    Component {
        id: workspaceNumberShortcutComponent
        CompositorGlobalShortcut {
            name: "workspaceNumber"
            description: "Hold to show workspace numbers, release to show icons"
            onPressed: { root.superDown = true }
            onReleased: { root.superDown = false }
        }
    }

    Component {
        id: backgroundIpcComponent
        IpcHandler {
            target: "background"
            function toggleCenteredWallpaper(): void {
                Config.options.background.centeredWallpaper = !Config.options.background.centeredWallpaper
            }
        }
    }

    Component {
        id: centeredWallpaperShortcutComponent
        CompositorGlobalShortcut {
            name: "centeredWallpaperToggle"
            description: "Toggles centered wallpaper"
            onPressed: {
                Config.options.background.centeredWallpaper = !Config.options.background.centeredWallpaper
            }
        }
    }

    Component.onCompleted: {
        if (!root.splitMode || root.qsRole === "bar") {
            root._workspaceNumberShortcut = workspaceNumberShortcutComponent.createObject(root);
        }
        if (!root.splitMode || root.qsRole === "background") {
            root._backgroundIpc = backgroundIpcComponent.createObject(root);
            root._centeredWallpaperShortcut = centeredWallpaperShortcutComponent.createObject(root);
        }
    }
}