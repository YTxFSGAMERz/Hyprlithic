pragma Singleton
pragma ComponentBehavior: Bound

import qs.modules.common
import qs.modules.common.functions
import qs
import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Services.Notifications

/**
 * Provides extra features not in Quickshell.Services.Notifications:
 *  - Persistent storage
 *  - Popup notifications, with timeout
 *  - Notification groups by app
 */
Singleton {
	id: root
    component Notif: QtObject {
        id: wrapper
        required property int notificationId // Could just be `id` but it conflicts with the default prop in QtObject
        property Notification notification
        property list<var> actions: notification?.actions.map((action) => ({
            "identifier": action.identifier,
            "text": action.text,
        })) ?? []
        property bool popup: false
        property bool isTransient: notification?.hints.transient ?? false
        property string appIcon: notification?.appIcon ?? ""
        property string appName: notification?.appName ?? ""
        property string desktopEntry: notification?.desktopEntry ?? notification?.hints?.["desktop-entry"] ?? ""
        property string body: notification?.body ?? ""
        property string image: notification?.image ?? ""
        property string summary: notification?.summary ?? ""
        property double time
        property string urgency: notification?.urgency.toString() ?? "normal"
        property Timer timer

        onNotificationChanged: {
            if (notification === null) {
                root.discardNotification(notificationId);
            }
        }
    }

    function notifToJSON(notif) {
        return {
            "notificationId": notif.notificationId,
            "actions": notif.actions,
            "appIcon": notif.appIcon,
            "appName": notif.appName,
            "desktopEntry": notif.desktopEntry,
            "body": notif.body,
            "image": notif.image,
            "summary": notif.summary,
            "time": notif.time,
            "urgency": notif.urgency,
        }
    }
    function notifToString(notif) {
        return JSON.stringify(notifToJSON(notif), null, 2);
    }

    component NotifTimer: Timer {
        required property int notificationId
        interval: 7000
        running: true
        onTriggered: () => {
            const index = root.list.findIndex((notif) => notif.notificationId === notificationId);
            // Already dismissed or discarded while the timer was running
            if (index === -1) {
                destroy();
                return;
            }
            const notifObject = root.list[index];
            print("[Notifications] Notification timer triggered for ID: " + notificationId + ", transient: " + notifObject?.isTransient);
            if (notifObject.isTransient) root.discardNotification(notificationId);
            else root.timeoutNotification(notificationId);
            destroy()
        }
    }

    property bool silent: false
    property int unread: 0
    property var filePath: Directories.notificationsPath
    property list<Notif> list: []
    property var popupList: list.filter((notif) => notif.popup);
    property bool popupInhibited: (GlobalStates?.sidebarRightOpen ?? false) || silent
    property var latestTimeForApp: ({})
    Component {
        id: notifComponent
        Notif {}
    }
    Component {
        id: notifTimerComponent
        NotifTimer {}
    }

    function stringifyList(list) {
        return JSON.stringify(list.map((notif) => notifToJSON(notif)), null, 2);
    }
    
    onListChanged: {
        // Update latest time for each app
        root.list.forEach((notif) => {
            if (!root.latestTimeForApp[notif.appName] || notif.time > root.latestTimeForApp[notif.appName]) {
                root.latestTimeForApp[notif.appName] = Math.max(root.latestTimeForApp[notif.appName] || 0, notif.time);
            }
        });
        // Remove apps that no longer have notifications
        Object.keys(root.latestTimeForApp).forEach((appName) => {
            if (!root.list.some((notif) => notif.appName === appName)) {
                delete root.latestTimeForApp[appName];
            }
        });
    }

    function appNameListForGroups(groups) {
        return Object.keys(groups).sort((a, b) => {
            // Sort by time, descending
            return groups[b].time - groups[a].time;
        });
    }

    function groupsForList(list) {
        const groups = {};
        list.forEach((notif) => {
            if (!groups[notif.appName]) {
                groups[notif.appName] = {
                    appName: notif.appName,
                    appIcon: notif.appIcon,
                    notifications: [],
                    time: 0
                };
            }
            groups[notif.appName].notifications.push(notif);
            // Always set to the latest time in the group
            groups[notif.appName].time = latestTimeForApp[notif.appName] || notif.time;
        });
        return groups;
    }

    property var groupsByAppName: groupsForList(root.list)
    property var popupGroupsByAppName: groupsForList(root.popupList)
    property list<string> appNameList: appNameListForGroups(root.groupsByAppName)
    property list<string> popupAppNameList: appNameListForGroups(root.popupGroupsByAppName)

    // Quickshell's notification IDs starts at 1 on each run, while saved notifications
    // can already contain higher IDs. This is for avoiding id collisions
    property int idOffset
    signal initDone();
    signal notify(notification: var);
    signal discard(id: int);
    signal discardAll();
    signal timeout(id: var);

    readonly property bool isServerOwner: Quickshell.env("QS_ENABLE_NOTIFICATIONS") !== "0"
    property var notifServer: null

    Component {
        id: notifServerComponent
        NotificationServer {
            // actionIconsSupported: true
            actionsSupported: true
            bodyHyperlinksSupported: true
            bodyImagesSupported: true
            bodyMarkupSupported: true
            bodySupported: true
            imageSupported: true
            keepOnReload: false
            persistenceSupported: true

            onNotification: (notification) => {
                notification.tracked = true
                const newNotifObject = notifComponent.createObject(root, {
                    "notificationId": notification.id + root.idOffset,
                    "notification": notification,
                    "time": Date.now(),
                });
                root.list = [...root.list, newNotifObject];

                // Popup
                if (!root.popupInhibited) {
                    newNotifObject.popup = true;
                    if (notification.expireTimeout != 0) {
                        newNotifObject.timer = notifTimerComponent.createObject(root, {
                            "notificationId": newNotifObject.notificationId,
                            "interval": notification.expireTimeout < 0 ? (Config?.options.notifications.timeout ?? 7000) : notification.expireTimeout,
                        });
                    }
                    root.unread++;
                }
                root.notify(newNotifObject);
                // console.log(notifToString(newNotifObject));
                root.scheduleSave();
            }
        }
    }

    property var _desktopEntryMap: null

    Connections {
        target: DesktopEntries
        function onApplicationsChanged() {
            root._desktopEntryMap = null;
        }
    }

    Timer {
        id: saveTimer
        interval: 300
        repeat: false
        onTriggered: notifFileView.setText(root.stringifyList(root.list))
    }

    function scheduleSave() {
        saveTimer.restart();
    }

    function markAllRead() {
        root.unread = 0;
    }

    function discardNotification(id) {
        root.discardNotifications([id]);
    }

    function discardNotifications(ids) {
        console.log("[Notifications] Discarding notifications with IDs: " + ids.join(", "));
        const idSet = new Set(ids);
        // Assign a new array instead of splicing: on a list<> property, splice()
        // shifts the following elements one by one and emits listChanged for each,
        // re-running the grouping and every model bound to the list each time.
        const remaining = root.list.filter((notif) => !idSet.has(notif.notificationId));
        if (remaining.length !== root.list.length) {
            root.list = remaining;
            root.scheduleSave();
        }
        notifServer.trackedNotifications.values
            .filter((notif) => idSet.has(notif.id + root.idOffset))
            .forEach((notif) => notif.dismiss());
        ids.forEach((id) => root.discard(id)); // Emit signal
    }

    function discardAllNotifications() {
        root.list = []
        triggerListChange()
        root.scheduleSave();
        notifServer.trackedNotifications.values.forEach((notif) => {
            notif.dismiss()
        })
        root.discardAll();
    }

    function cancelTimeout(id) {
        const index = root.list.findIndex((notif) => notif.notificationId === id);
        if (root.list[index] != null && root.list[index].timer != null)
            root.list[index].timer.stop();
    }

    function timeoutNotification(id) {
        const index = root.list.findIndex((notif) => notif.notificationId === id);
        if (root.list[index] != null)
            root.list[index].popup = false;
        root.timeout(id);
    }

    function timeoutAll() {
        root.popupList.forEach((notif) => {
            root.timeout(notif.notificationId);
        })
        root.popupList.forEach((notif) => {
            notif.popup = false;
        });
    }

    function attemptInvokeAction(id, notifIdentifier) {
        console.log("[Notifications] Attempting to invoke action with identifier: " + notifIdentifier + " for notification ID: " + id);
        const notifServerIndex = notifServer.trackedNotifications.values.findIndex((notif) => notif.id + root.idOffset === id);
        console.log("Notification server index: " + notifServerIndex);
        if (notifServerIndex !== -1) {
            const notifServerNotif = notifServer.trackedNotifications.values[notifServerIndex];
            const action = notifServerNotif.actions.find((action) => action.identifier === notifIdentifier);
            // console.log("Action found: " + JSON.stringify(action));
            if (action) {
                action.invoke();
            } else {
                console.warn("[Notifications] Action not found:", notifIdentifier);
            }
        } 
        else {
            console.log("Notification not found in server: " + id)
        }
        root.discardNotification(id);
    }

    function extractIconCandidates(appIcon) {
        const raw = (appIcon ?? "").trim();
        if (!raw) return [];
        if (!raw.startsWith("/")) return [raw];

        const results = [];
        const snapMatch = raw.match(/^\/snap\/([^/]+)\//);
        if (snapMatch && snapMatch[1]) {
            results.push(snapMatch[1]);
        }
        const fileName = raw.split("/").pop() ?? "";
        const stem = fileName.replace(/\.(png|svg|xpm|ico|jpg|jpeg|webp)$/i, "").trim();
        const generic = new Set(["icon", "app", "logo", "default", "notification", "dialog-question", "application-x-executable"]);
        if (stem && !generic.has(stem.toLowerCase())) {
            results.push(stem);
        }
        return results;
    }

    function getDesktopEntryMap() {
        if (root._desktopEntryMap !== null) return root._desktopEntryMap;
        const map = {};
        for (const e of DesktopEntries.applications.values) {
            if (e.id) {
                const lowerId = e.id.toLowerCase();
                map[lowerId] = e;
                // Snap desktop IDs are often "<snap>_<app>", e.g. "antigravity_antigravity"
                const parts = lowerId.split("_");
                if (parts.length > 1) {
                    if (parts[0] && !map[parts[0]]) map[parts[0]] = e;
                    const last = parts[parts.length - 1];
                    if (last && !map[last]) map[last] = e;
                }
            }
            if (e.name) map[e.name.toLowerCase()] = e;
        }
        root._desktopEntryMap = map;
        return map;
    }

    function resolveDesktopEntry(notif) {
        const candidates = [
            (notif.desktopEntry ?? "").trim(),
            (notif.appName ?? "").trim(),
            ...root.extractIconCandidates(notif.appIcon)
        ].filter((c, i, arr) => c.length > 0 && arr.indexOf(c) === i);

        for (const c of candidates) {
            const direct = DesktopEntries.byId(c);
            if (direct) return direct;
        }
        for (const c of candidates) {
            const heuristic = DesktopEntries.heuristicLookup(c);
            if (heuristic) return heuristic;
        }
        const map = root.getDesktopEntryMap();
        for (const c of candidates) {
            const exact = map[c.toLowerCase()];
            if (exact) return exact;
        }
        return null;
    }

    function findMatchingWindow(windows, rawCandidates) {
        const norm = s => (s ?? "").toLowerCase().replace(/[^a-z0-9]/g, "");
        const candidates = rawCandidates.map(norm).filter((c, i, arr) => c.length > 0 && arr.indexOf(c) === i);
        if (candidates.length === 0) return null;

        return windows.find(w => {
                const appId = norm(w.appId);
                return appId && candidates.some(c => appId === c);
            }) ??
            windows.find(w => {
                const appId = norm(w.appId);
                return appId && candidates.some(c => appId.includes(c) || c.includes(appId));
            }) ??
            windows.find(w => {
                const title = norm(w.title);
                return title && candidates.some(c => title.includes(c));
            });
    }

    function focusNotificationTarget(notif) {
        if (!notif) return;

        const notifId = notif.notificationId;
        const hasDefault = (notif.actions ?? []).some(a => a.identifier === "default");
        notif.popup = false;
        GlobalStates.sidebarRightOpen = false;

        const appNameRaw = (notif.appName ?? "").trim();
        if (appNameRaw.toLowerCase() === "recorder") {
            const saveDir = (Config.options?.screenRecord?.savePath ?? "").trim() || FileUtils.trimFileProtocol(Directories.videos);
            Quickshell.execDetached(["xdg-open", saveDir]);
            Qt.callLater(() => {
                if (hasDefault) root.attemptInvokeAction(notifId, "default");
                else root.discardNotification(notifId);
            });
            return;
        }

        const windows = WM.windowList ?? [];
        const baseCandidates = [
            notif.desktopEntry,
            appNameRaw,
            ...root.extractIconCandidates(notif.appIcon)
        ];
        let match = root.findMatchingWindow(windows, baseCandidates);

        if (match) {
            WM.focusWindow(match.id);
        } else {
            const entry = root.resolveDesktopEntry(notif);
            if (entry) {
                match = root.findMatchingWindow(windows, [entry.id ?? "", entry.name ?? ""]);
                if (match) {
                    WM.focusWindow(match.id);
                } else {
                    Qt.callLater(() => entry.execute());
                }
            }
        }

        Qt.callLater(() => {
            if (hasDefault) root.attemptInvokeAction(notifId, "default");
            else root.discardNotification(notifId);
        });
    }

    function triggerListChange() {
        root.list = root.list.slice(0)
    }

    function refresh() {
        notifFileView.reload()
    }

    Component.onCompleted: {
        if (root.isServerOwner) {
            root.notifServer = notifServerComponent.createObject(root);
        }
        refresh()
    }

    FileView {
        id: notifFileView
        path: Qt.resolvedUrl(filePath)
        onLoaded: {
            try {
                const fileContents = notifFileView.text()
                root.list = JSON.parse(fileContents).map((notif) => {
                    return notifComponent.createObject(root, {
                        "notificationId": notif.notificationId,
                        "actions": [], // Notification actions are meaningless if they're not tracked by the server or the sender is dead
                        "appIcon": notif.appIcon,
                        "appName": notif.appName,
                        "desktopEntry": notif.desktopEntry ?? "",
                        "body": notif.body,
                        "image": notif.image,
                        "summary": notif.summary,
                        "time": notif.time,
                        "urgency": notif.urgency,
                    });
                });
                // Find largest notificationId
                let maxId = 0
                root.list.forEach((notif) => {
                    maxId = Math.max(maxId, notif.notificationId)
                })

                root.idOffset = maxId
                root.initDone()
            } catch (e) {
                console.error("[Notifications] Failed to parse notifications file, resetting:", e)
                root.list = []
                notifFileView.setText(stringifyList(root.list))
                root.idOffset = 0
                root.initDone()
            }
        }
        onLoadFailed: (error) => {
            if(error == FileViewError.FileNotFound) {
                console.log("[Notifications] File not found, creating new file.")
                root.list = []
                notifFileView.setText(stringifyList(root.list));
            } else {
                console.log("[Notifications] Error loading file: " + error)
            }
        }
    }
}
