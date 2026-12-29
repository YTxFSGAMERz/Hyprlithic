pragma Singleton
pragma ComponentBehavior: Bound

import QtQuick
import Quickshell

/*
 * Coordinates per-screen snapshots of Background.qml (wallpaper, desktop blur,
 * collage, centered wallpaper, and desktop widgets) so WindowGlass surfaces in
 * separate LayerShell/Popup/Floating windows can refract desktop widgets
 * underneath Hyprland app windows.
 */
Singleton {
    id: root

    property var captureUrls: ({})
    property bool hasActiveConsumers: false

    property var _sources: ({})
    property var _consumers: []
    property var _counts: ({})
    property var _grabResults: ({})
    property var _inFlight: ({})
    property var _pending: ({})
    property var _lastGrabAt: ({})
    property var _dirtyScreens: ({})

    readonly property int transientIntervalMs: 1500
    readonly property int persistentIntervalMs: 30000

    function registerSource(screenName, grabFn, isHiddenFn) {
        if (!screenName) return
        root._sources[screenName] = { grab: grabFn, isHidden: isHiddenFn }
        if (root._hasConsumersFor(screenName)) {
            Qt.callLater(() => root.grabNow(screenName))
        }
    }

    function unregisterSource(screenName) {
        if (!screenName) return
        delete root._sources[screenName]
        delete root._inFlight[screenName]
        delete root._pending[screenName]
        delete root._lastGrabAt[screenName]
        delete root._dirtyScreens[screenName]
        delete root._grabResults[screenName]
        root._setCaptureUrl(screenName, "")
    }

    function registerConsumer(consumer, screenName, isPersistent) {
        if (!consumer || !screenName) return
        const idx = root._consumers.findIndex(entry => entry.consumer === consumer)
        if (idx !== -1) {
            const existing = root._consumers[idx]
            if (existing.screenName === screenName && existing.isPersistent === isPersistent) return
            root._consumers[idx] = { consumer: consumer, screenName: screenName, isPersistent: isPersistent }
        } else {
            root._consumers.push({ consumer: consumer, screenName: screenName, isPersistent: isPersistent })
        }

        root._recomputeCounts()

        if (!isPersistent || !(root.captureUrls[screenName] ?? "")) {
            root.grabNow(screenName)
        }
    }

    function unregisterConsumer(consumer) {
        if (!consumer) return
        const next = root._consumers.filter(entry => entry.consumer !== consumer)
        if (next.length === root._consumers.length) return
        root._consumers = next
        root._recomputeCounts()
    }

    function notifyDirty(screenName) {
        if (!screenName || !root._sources[screenName]) return
        const src = root._sources[screenName]
        if (src.isHidden && src.isHidden()) {
            root._setCaptureUrl(screenName, "")
            delete root._grabResults[screenName]
            return
        }
        if (!root._hasConsumersFor(screenName)) return
        root._dirtyScreens[screenName] = true
        dirtyDebounce.restart()
    }

    function _hasConsumersFor(screenName) {
        const c = root._counts[screenName]
        return !!c && (c.transient > 0 || c.persistent > 0)
    }

    function _recomputeCounts() {
        const nextCounts = {}
        let anyActive = false
        for (let i = 0; i < root._consumers.length; i++) {
            const entry = root._consumers[i]
            let bucket = nextCounts[entry.screenName]
            if (!bucket) {
                bucket = { transient: 0, persistent: 0 }
                nextCounts[entry.screenName] = bucket
            }
            if (entry.isPersistent) bucket.persistent++
            else bucket.transient++
            anyActive = true
        }
        root._counts = nextCounts
        root.hasActiveConsumers = anyActive
    }

    function _setCaptureUrl(screenName, url) {
        const current = root.captureUrls[screenName] ?? ""
        if (current === url) return
        const next = Object.assign({}, root.captureUrls)
        if (url === "") delete next[screenName]
        else next[screenName] = url
        root.captureUrls = next
    }

    function grabNow(screenName) {
        if (!screenName) return
        const source = root._sources[screenName]
        if (!source) return
        if (!root._hasConsumersFor(screenName)) return

        if (source.isHidden && source.isHidden()) {
            root._setCaptureUrl(screenName, "")
            delete root._grabResults[screenName]
            return
        }

        if (root._inFlight[screenName]) {
            root._pending[screenName] = true
            return
        }

        root._inFlight[screenName] = true
        root._lastGrabAt[screenName] = Date.now()

        const started = source.grab(result => {
            root._inFlight[screenName] = false
            const currentSource = root._sources[screenName]
            if (result && currentSource && !(currentSource.isHidden && currentSource.isHidden())) {
                root._grabResults[screenName] = result
                root._setCaptureUrl(screenName, result.url.toString())
            }
            if (root._pending[screenName]) {
                root._pending[screenName] = false
                Qt.callLater(() => root.grabNow(screenName))
            }
        })

        if (!started) {
            root._inFlight[screenName] = false
            root._pending[screenName] = false
        }
    }

    Timer {
        id: dirtyDebounce
        interval: 50
        onTriggered: {
            const screens = Object.keys(root._dirtyScreens)
            root._dirtyScreens = ({})
            for (let i = 0; i < screens.length; i++) {
                root.grabNow(screens[i])
            }
        }
    }

    Timer {
        id: adaptiveTick
        interval: root.transientIntervalMs
        repeat: true
        running: root.hasActiveConsumers
        onTriggered: {
            const now = Date.now()
            const screenNames = Object.keys(root._counts)
            for (let i = 0; i < screenNames.length; i++) {
                const name = screenNames[i]
                const counts = root._counts[name]
                if (!counts) continue
                if (counts.transient > 0) {
                    root.grabNow(name)
                } else if (counts.persistent > 0) {
                    const elapsed = now - (root._lastGrabAt[name] ?? 0)
                    if (elapsed >= root.persistentIntervalMs) {
                        root.grabNow(name)
                    }
                }
            }
        }
    }
}
