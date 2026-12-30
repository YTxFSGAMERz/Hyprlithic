import qs
import qs.modules.common
import qs.modules.common.widgets
import qs.services
import QtQuick
import QtQuick.Layouts
import Quickshell.Io

StyledPopup {
    id: root

    function formatKB(kb) {
        return (kb / (1024 * 1024)).toFixed(1) + " GB"
    }

    function formatDuration(sec) {
        if (!sec || sec <= 0) return ""
        const h = Math.floor(sec / 3600)
        const m = Math.round((sec % 3600) / 60)
        if (h > 0) return h + "h " + m + "m"
        return m + "m"
    }

    function batterySublabel() {
        if (!Battery.available) return Translation.tr("No battery")
        const wattsVal = Math.abs(Battery.energyRate)
        const hasWatts = wattsVal > 0.05
        if (Battery.isCharging) {
            const timeStr = root.formatDuration(Battery.timeToFull)
            const timePart = timeStr !== "" ? Translation.tr("Full in %1").arg(timeStr) : Translation.tr("Charging")
            const wattPart = hasWatts ? "+" + wattsVal.toFixed(1) + "W in" : ""
            if (wattPart !== "") return timePart + " · " + wattPart
            return timePart
        }
        if (Battery.isFullyCharged || Battery.isFull) {
            return Battery.isPluggedIn ? Translation.tr("Full · Plugged in") : Translation.tr("Full")
        }
        if (Battery.isPluggedIn) {
            const wattPart = hasWatts ? "+" + wattsVal.toFixed(1) + "W in" : ""
            return wattPart !== "" ? Translation.tr("Plugged in") + " · " + wattPart : Translation.tr("Plugged in")
        }
        const timeStr = root.formatDuration(Battery.timeToEmpty)
        const timePart = timeStr !== "" ? Translation.tr("%1 left").arg(timeStr) : Translation.tr("Discharging")
        const wattPart = hasWatts ? wattsVal.toFixed(1) + "W out" : ""
        if (wattPart !== "") return timePart + " · " + wattPart
        return timePart
    }

    function cpuSublabel() {
        const ghz = ResourceUsage.cpuGhz > 0 ? ResourceUsage.cpuGhz.toFixed(1) + " GHz" : ""
        const temp = ResourceUsage.cpuTemp > 0 ? Math.round(ResourceUsage.cpuTemp) + "°C" : ""
        if (ghz !== "" && temp !== "") return ghz + " · " + temp
        return ghz || temp || "--"
    }

    function igpuSublabel() {
        if (!ResourceUsage.igpuAvailable) return Translation.tr("Unavailable")
        const vram = ResourceUsage.igpuMemTotal > 0
            ? (ResourceUsage.igpuMemTotal < 1024
                ? Math.round(ResourceUsage.igpuMemUsed) + " / " + Math.round(ResourceUsage.igpuMemTotal) + " MB"
                : (ResourceUsage.igpuMemUsed / 1024).toFixed(1) + " / " + (ResourceUsage.igpuMemTotal / 1024).toFixed(1) + " GB")
            : ""
        const temp = ResourceUsage.igpuTemp > 0 ? Math.round(ResourceUsage.igpuTemp) + "°C" : ""
        if (vram !== "" && temp !== "") return vram + " · " + temp
        return vram || temp || "AMD"
    }

    function dgpuSublabel() {
        if (!ResourceUsage.dgpuAvailable) return Translation.tr("Unavailable")
        if (ResourceUsage.dgpuSuspended) return Translation.tr("Sleeping")
        const vram = ResourceUsage.dgpuMemTotal > 0
            ? (ResourceUsage.dgpuMemUsed / 1024).toFixed(1) + " / " + (ResourceUsage.dgpuMemTotal / 1024).toFixed(1) + " GB"
            : ""
        const temp = ResourceUsage.dgpuTemp > 0 ? Math.round(ResourceUsage.dgpuTemp) + "°C" : ""
        if (vram !== "" && temp !== "") return vram + " · " + temp
        return vram || temp || "--"
    }

    ColumnLayout {
        spacing: 6

        Process {
            id: reclaimProcess
            command: ["bash", "-lc", "\"$HOME/.local/bin/hyprlithic-mem-reclaim\" --force 2G"]
        }

        Row {
            spacing: 5

            Column {
                spacing: 5

                ResourceCard {
                    label: "RAM"
                    iconText: "memory"
                    iconShape: MaterialShape.Shape.Clover4Leaf
                    value: ResourceUsage.memoryUsed / ResourceUsage.memoryTotal
                    sublabel: root.formatKB(ResourceUsage.memoryUsed) + " / " + root.formatKB(ResourceUsage.memoryTotal)
                }

                ResourceCard {
                    label: "CPU"
                    iconText: "planner_review"
                    iconShape: MaterialShape.Shape.Gem
                    value: ResourceUsage.cpuUsage
                    sublabel: root.cpuSublabel()
                    sublabelColor: ResourceUsage.cpuTemp > 80 ? Appearance.colors.colError
                        : ResourceUsage.cpuTemp > 60 ? Appearance.m3colors.m3tertiary
                        : root.fgColor
                }

                ResourceCard {
                    label: "iGPU"
                    iconText: "developer_board"
                    iconShape: MaterialShape.Shape.Pill
                    value: ResourceUsage.igpuUsage
                    valueText: ResourceUsage.igpuAvailable ? "" : "--"
                    sublabel: root.igpuSublabel()
                    sublabelColor: ResourceUsage.igpuTemp > 85 ? Appearance.colors.colError
                        : ResourceUsage.igpuTemp > 70 ? Appearance.m3colors.m3tertiary
                        : root.fgColor
                }

                ResourceCard {
                    label: "Battery"
                    iconText: Battery.isCharging ? "battery_charging_full"
                        : Battery.percentage <= 0.30 ? "battery_alert"
                        : "battery_full"
                    iconShape: MaterialShape.Shape.Square
                    value: Battery.available ? Battery.percentage : 0
                    valueText: Battery.available ? "" : "--"
                    invertThresholds: Battery.available
                    sublabel: root.batterySublabel()
                }
            }

            Column {
                spacing: 5

                ResourceCard {
                    label: "Swap"
                    iconText: "swap_horiz"
                    iconShape: MaterialShape.Shape.Bun
                    value: ResourceUsage.swapUsedPercentage
                    sublabel: root.formatKB(ResourceUsage.swapUsed) + " / " + root.formatKB(ResourceUsage.swapTotal)
                }

                ResourceCard {
                    label: "Disk"
                    iconText: "hard_drive"
                    iconShape: MaterialShape.Shape.Circle
                    value: ResourceUsage.diskUsedPercentage
                    sublabel: root.formatKB(ResourceUsage.diskUsed) + " / " + root.formatKB(ResourceUsage.diskTotal)
                }

                ResourceCard {
                    label: "dGPU"
                    iconText: "videogame_asset"
                    iconShape: MaterialShape.Shape.Cookie4Sided
                    value: ResourceUsage.dgpuUsage
                    valueText: !ResourceUsage.dgpuAvailable ? "--"
                        : ResourceUsage.dgpuSuspended ? "zzz"
                        : ""
                    sublabel: root.dgpuSublabel()
                    sublabelColor: !ResourceUsage.dgpuSuspended && ResourceUsage.dgpuTemp > 85 ? Appearance.colors.colError
                        : !ResourceUsage.dgpuSuspended && ResourceUsage.dgpuTemp > 70 ? Appearance.m3colors.m3tertiary
                        : root.fgColor
                }

                ResourceCard {
                    label: "Network"
                    iconText: "speed"
                    iconShape: MaterialShape.Shape.Slanted
                    value: ResourceUsage.netUsagePercentage
                    valueText: ResourceUsage.formatSpeed(ResourceUsage.netTotalSpeed)
                    neutralColor: true
                    sublabel: "↓ " + ResourceUsage.formatSpeed(ResourceUsage.netDownSpeed) + " · ↑ " + ResourceUsage.formatSpeed(ResourceUsage.netUpSpeed)
                }
            }
        }

        RippleButtonWithIcon {
            Layout.fillWidth: true
            implicitHeight: 32
            materialIcon: "swap_horiz"
            mainText: reclaimProcess.running ? Translation.tr("Shifting to swap...") : Translation.tr("Free RAM → Swap")
            enabled: !reclaimProcess.running && ResourceUsage.swapTotal > 0
            onClicked: reclaimProcess.running = true
        }
    }
}