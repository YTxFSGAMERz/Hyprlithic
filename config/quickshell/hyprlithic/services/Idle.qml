pragma Singleton
import qs.modules.common
import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Wayland

/**
 * Manages idle inhibition ("Keep system awake") via both Wayland idle-inhibit
 * and systemd-inhibit (--what=idle).
 */
Singleton {
    id: root

    property bool inhibit: false
    property bool waylandSurfaceReady: false

    function load() {}

    function syncFromPersistent() {
        if (Persistent.ready)
            root.inhibit = Persistent.states.idle.inhibit;
    }

    function scheduleWaylandInhibit() {
        if (root.inhibit && inhibitorWindow.visible && inhibitorWindow.width > 0 && inhibitorWindow.height > 0) {
            waylandReadyTimer.restart();
        }
    }

    onInhibitChanged: {
        if (!root.inhibit) {
            waylandReadyTimer.stop();
            root.waylandSurfaceReady = false;
        } else {
            root.scheduleWaylandInhibit();
        }
    }

    Connections {
        target: Persistent
        function onReadyChanged() {
            root.syncFromPersistent();
        }
    }

    Component.onCompleted: {
        root.syncFromPersistent();
    }

    function toggleInhibit(active = null) {
        if (active !== null) {
            root.inhibit = active;
        } else {
            root.inhibit = !root.inhibit;
        }
        Persistent.states.idle.inhibit = root.inhibit;
    }

    Timer {
        id: waylandReadyTimer
        interval: 100
        repeat: false
        onTriggered: {
            if (root.inhibit && inhibitorWindow.visible && inhibitorWindow.width > 0 && inhibitorWindow.height > 0) {
                root.waylandSurfaceReady = true;
            }
        }
    }

    Process {
        id: systemdInhibitProc
        running: root.inhibit
        command: [
            "systemd-inhibit",
            "--what=idle",
            "--who=Hyprlithic",
            "--why=Keep system awake",
            "--mode=block",
            "sleep",
            "infinity"
        ]
    }

    PanelWindow {
        id: inhibitorWindow
        visible: root.inhibit
        // Inhibitor requires a mapped, non-zero surface under Wayland/Hyprland.
        // Overlay layer prevents fullscreen windows from hiding the surface.
        implicitWidth: 1
        implicitHeight: 1
        color: "transparent"
        exclusionMode: ExclusionMode.Ignore
        WlrLayershell.layer: WlrLayer.Overlay
        WlrLayershell.keyboardFocus: WlrKeyboardFocus.None
        WlrLayershell.namespace: "quickshell:idleInhibitor"
        anchors {
            right: true
            bottom: true
        }
        mask: Region {
            item: null
        }

        onVisibleChanged: root.scheduleWaylandInhibit()
        onWidthChanged: root.scheduleWaylandInhibit()
        onHeightChanged: root.scheduleWaylandInhibit()
    }

    IdleInhibitor {
        id: idleInhibitor
        enabled: root.inhibit && root.waylandSurfaceReady
        window: inhibitorWindow
    }
}