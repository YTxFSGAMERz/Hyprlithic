pragma Singleton

import QtQuick
import qs.modules.common
import qs.services
import Quickshell
import Quickshell.Io
import Quickshell.Hyprland

Singleton {
    id: root
    signal gammaChangeAttempt()

    readonly property real gammaLowerLimit: 25
    readonly property bool isNiri: WM.compositor === "niri"

    property string from: Config.options?.light?.night?.from ?? "19:00"
    property string to: Config.options?.light?.night?.to ?? "06:30"
    property bool automatic: (Config.options?.light?.night?.automatic ?? false) && (Config?.ready ?? true)
    property int colorTemperature: Config.options?.light?.night?.colorTemperature ?? 5000
    property int gamma: 100
    property bool shouldBeOn
    property bool firstEvaluation: true
    property bool temperatureActive: false

    property int fromHour: Number(from.split(":")[0])
    property int fromMinute: Number(from.split(":")[1])
    property int toHour: Number(to.split(":")[0])
    property int toMinute: Number(to.split(":")[1])

    property int clockHour: DateTime.clock.hours
    property int clockMinute: DateTime.clock.minutes

    property var manualActive
    property int manualActiveHour
    property int manualActiveMinute
    property bool syncingFromGnome: false

    onClockMinuteChanged: reEvaluate()
    onAutomaticChanged: {
        root.manualActive = undefined;
        root.firstEvaluation = true;
        reEvaluate();
    }

    function inBetween(t, from, to) {
        if (from < to) {
            return (t >= from && t <= to);
        } else {
            return (t >= from || t <= to);
        }
    }

    function reEvaluate() {
        const t = clockHour * 60 + clockMinute;
        const from = fromHour * 60 + fromMinute;
        const to = toHour * 60 + toMinute;
        const manualActive = manualActiveHour * 60 + manualActiveMinute;

        if (root.manualActive !== undefined && (inBetween(from, manualActive, t) || inBetween(to, manualActive, t))) {
            root.manualActive = undefined;
        }
        root.shouldBeOn = inBetween(t, from, to);

        if (firstEvaluation) {
            firstEvaluation = false;
            return;
        }
        root.ensureState();
    }

    onShouldBeOnChanged: {
        if (!root.firstEvaluation)
            root.ensureState();
    }

    function ensureState() {
        if (!root.automatic || root.manualActive !== undefined)
            return;
        if (root.shouldBeOn) {
            root.enableTemperature();
        } else {
            root.disableTemperature();
        }
    }

    function startHyprsunset() {
        if (root.isNiri) return;
        Quickshell.execDetached(["bash", "-c", `pidof hyprsunset || hyprsunset`]);
    }

    function load() {
        if (root.isNiri) {
            root.disableTemperature();
            return;
        }
        Quickshell.execDetached(["bash", "-c", `pidof hyprsunset || hyprsunset & disown; sleep 0.3; hyprctl hyprsunset identity`]);
        root.temperatureActive = false;
        gnomeSyncProc.running = true;
        gnomeWatchProc.running = true;
    }

    function floatToTimeStr(hoursFloat) {
        const totalMins = Math.round(hoursFloat * 60) % (24 * 60);
        const h = Math.floor(totalMins / 60);
        const m = totalMins % 60;
        return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}`;
    }

    Process {
        id: gnomeSyncProc
        running: false
        command: ["bash", "-c",
            "echo $(gsettings get org.gnome.settings-daemon.plugins.color night-light-enabled) " +
            "$(gsettings get org.gnome.settings-daemon.plugins.color night-light-temperature | awk '{print $NF}') " +
            "$(gsettings get org.gnome.settings-daemon.plugins.color night-light-schedule-automatic) " +
            "$(gsettings get org.gnome.settings-daemon.plugins.color night-light-schedule-from) " +
            "$(gsettings get org.gnome.settings-daemon.plugins.color night-light-schedule-to)"
        ]
        stdout: StdioCollector {
            onStreamFinished: {
                const parts = this.text.trim().split(/\s+/);
                if (parts.length < 5) return;
                const enabled = parts[0] === "true";
                const temp = parseInt(parts[1], 10);
                const schedAuto = parts[2] === "true";
                const fromF = parseFloat(parts[3]);
                const toF = parseFloat(parts[4]);

                root.syncingFromGnome = true;
                if (!isNaN(temp) && temp >= 1000 && temp <= 10000) {
                    Config.setNestedValue("light.night.colorTemperature", temp);
                }
                if (!isNaN(fromF)) {
                    Config.setNestedValue("light.night.from", root.floatToTimeStr(fromF));
                }
                if (!isNaN(toF)) {
                    Config.setNestedValue("light.night.to", root.floatToTimeStr(toF));
                }
                Config.setNestedValue("light.night.automatic", enabled && !schedAuto);
                if (enabled) {
                    root.manualActive = undefined;
                    root.firstEvaluation = false;
                    root.enableTemperature();
                } else {
                    root.manualActive = undefined;
                    root.disableTemperature();
                }
                root.syncingFromGnome = false;
            }
        }
    }

    Process {
        id: gnomeWatchProc
        running: false
        command: ["dconf", "watch", "/org/gnome/settings-daemon/plugins/color/"]
        stdout: SplitParser {
            onRead: (line) => {
                if (!root.syncingFromGnome && line.trim().length > 0) {
                    gnomeSyncDebounce.restart();
                }
            }
        }
    }

    Timer {
        id: gnomeSyncDebounce
        interval: 150
        onTriggered: {
            gnomeSyncProc.running = false;
            gnomeSyncProc.running = true;
        }
    }

    function enableTemperature() {
        if (root.isNiri) {
            root.startNiriSunset(root.colorTemperature);
        } else {
            root.startHyprsunset();
            Quickshell.execDetached(["bash", "-c", `hyprctl hyprsunset temperature ${root.colorTemperature}`]);
        }
        root.temperatureActive = true;
    }

    function disableTemperature() {
        if (root.isNiri) {
            root.stopNiriSunset();
        } else {
            Quickshell.execDetached(["bash", "-c", "hyprctl hyprsunset temperature 6500; hyprctl hyprsunset identity"]);
        }
        root.temperatureActive = false;
    }

    function setGamma(gamma) {
        root.gamma = Math.max(root.gammaLowerLimit, Math.min(100, gamma));
        root.gammaChangeAttempt();

        if (root.isNiri) {
            return;
        }
        root.startHyprsunset();
        Quickshell.execDetached(["bash", "-c", `hyprctl hyprsunset gamma ${root.gamma}`]);
    }

    function startNiriSunset(temp) {
        const low = temp;
        const high = temp + 50;
        Quickshell.execDetached(["bash", "-c",
            `pkill -x wlsunset; sleep 0.05; wlsunset -T ${high} -t ${low} -S 23:59 -s 00:00 -d 1 & disown`]);
    }

    function stopNiriSunset() {
        Quickshell.execDetached(["bash", "-c", "pkill -x wlsunset"]);
    }

    function fetchState() {
        if (root.isNiri) {
            niriFetchProc.running = true;
        } else {
            fetchProc.running = true;
        }
    }

    Process {
        id: fetchProc
        running: false
        command: ["bash", "-c", "hyprctl hyprsunset temperature"]
        stdout: StdioCollector {
            id: stateCollector
            onStreamFinished: {
                const output = stateCollector.text.trim();
                if (output.length == 0 || output.startsWith("Couldn't"))
                    root.temperatureActive = false;
                else
                    root.temperatureActive = (output != "6500");
            }
        }
    }

    Process {
        id: niriFetchProc
        running: false
        command: ["bash", "-c", "pgrep -x wlsunset"]
        stdout: StdioCollector {
            id: niriStateCollector
            onStreamFinished: {
                root.temperatureActive = niriStateCollector.text.trim().length > 0;
            }
        }
    }

    function toggleTemperature(active = undefined) {
        if (root.manualActive === undefined) {
            root.manualActive = root.temperatureActive;
            root.manualActiveHour = root.clockHour;
            root.manualActiveMinute = root.clockMinute;
        }

        root.manualActive = active !== undefined ? active : !root.manualActive;
        if (root.manualActive) {
            root.enableTemperature();
        } else {
            root.disableTemperature();
        }
        if (!root.syncingFromGnome) {
            Quickshell.execDetached(["gsettings", "set", "org.gnome.settings-daemon.plugins.color", "night-light-enabled", root.manualActive ? "true" : "false"]);
        }
    }

    Connections {
        target: Config.options.light.night
        function onColorTemperatureChanged() {
            if (!root.temperatureActive) return;
            if (root.isNiri) {
                root.startNiriSunset(Config.options.light.night.colorTemperature);
            } else {
                Quickshell.execDetached(["hyprctl", "hyprsunset", "temperature", `${Config.options.light.night.colorTemperature}`]);
            }
        }
    }
}
