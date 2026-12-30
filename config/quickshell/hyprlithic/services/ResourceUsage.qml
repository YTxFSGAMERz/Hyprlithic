pragma Singleton
pragma ComponentBehavior: Bound

import qs.modules.common
import QtQuick
import Quickshell
import Quickshell.Io

/**
 * Lightweight telemetry service backed by the native Rust hyprlithic-daemon
 * (~2.7 MiB RSS, 0.0% CPU, zero subprocess spawns when dGPU is suspended).
 */
Singleton {
    id: root
    property real memoryTotal: 1
    property real memoryFree: 0
    property real memoryUsed: memoryTotal - memoryFree
    property real memoryUsedPercentage: memoryTotal > 0 ? memoryUsed / memoryTotal : 0
    property real swapTotal: 1
    property real swapFree: 0
    property real swapUsed: swapTotal - swapFree
    property real swapUsedPercentage: swapTotal > 0 ? (swapUsed / swapTotal) : 0
    property real cpuUsage: 0

    property string maxAvailableMemoryString: kbToGbString(ResourceUsage.memoryTotal)
    property string maxAvailableSwapString: kbToGbString(ResourceUsage.swapTotal)
    property string maxAvailableCpuString: "--"

    readonly property int historyLength: Config?.options.resources.historyLength ?? 60
    property list<real> cpuUsageHistory: []
    property list<real> memoryUsageHistory: []
    property list<real> swapUsageHistory: []

    property real cpuTemp: 0
    property real cpuGhz: 0
    property int consumers: 0
    property real diskTotal: 1
    property real diskUsed: 0
    property real diskFree: 0
    property real diskUsedPercentage: diskTotal > 0 ? diskUsed / diskTotal : 0
    property list<real> diskUsageHistory: []
    property string maxAvailableDiskString: kbToGbString(diskTotal)

    // iGPU (AMD)
    property bool igpuAvailable: false
    property real igpuUsage: 0
    property real igpuTemp: 0
    property real igpuMemUsed: 0
    property real igpuMemTotal: 0
    property list<real> igpuUsageHistory: []
    property string maxAvailableIgpuString: "AMD iGPU"

    // dGPU (NVIDIA — runtime_status guarded in daemon so suspended GPU stays asleep)
    property bool dgpuAvailable: false
    property bool dgpuSuspended: false
    property real dgpuUsage: 0
    property real dgpuTemp: 0
    property real dgpuMemUsed: 0
    property real dgpuMemTotal: 0
    property real dgpuPower: 0
    property list<real> dgpuUsageHistory: []
    property string maxAvailableDgpuString: dgpuMemTotal > 0 ? (dgpuMemTotal / 1024).toFixed(1) + " GB VRAM" : "NVIDIA dGPU"

    // Battery history (live state from Battery singleton)
    property list<real> batteryUsageHistory: []
    property string maxAvailableBatteryString: "100%"

    // Network speed (strictly Kbps/Mbps & compact Kb/Mb from daemon)
    property real netDownSpeed: 0
    property real netUpSpeed: 0
    property real netTotalSpeed: 0
    property real netPeakSpeed: 1024 * 100
    property real netUsagePercentage: 0
    property list<real> netUsageHistory: []
    property string maxAvailableNetString: formatSpeed(netPeakSpeed) + " peak"

    function kbToGbString(kb) {
        return (kb / (1024 * 1024)).toFixed(1) + " GB"
    }

    function formatSpeed(bytesPerSec) {
        const kbps = (Math.max(0, bytesPerSec) * 8) / 1000
        if (kbps >= 1000) return (kbps / 1000).toFixed(1) + " Mbps"
        return Math.round(kbps) + " Kbps"
    }

    function formatSpeedCompact(bytesPerSec) {
        const kbps = (Math.max(0, bytesPerSec) * 8) / 1000
        if (kbps >= 1000) return (kbps / 1000).toFixed(1) + " Mb"
        return Math.round(kbps) + " Kb"
    }

    function pushHistory(arr, value) {
        const next = [...arr, value]
        if (next.length > historyLength) next.shift()
        return next
    }

    function applySnapshot(data) {
        if (!data || !data.memory || !data.cpu) return

        memoryTotal = data.memory.totalKb ?? 1
        memoryFree = data.memory.availableKb ?? 0
        swapTotal = data.memory.swapTotalKb ?? 0
        swapFree = data.memory.swapFreeKb ?? 0

        cpuUsage = data.cpu.usageRatio ?? 0
        cpuTemp = data.cpu.tempC ?? 0
        cpuGhz = data.cpu.curGhz ?? 0
        if (data.cpu.maxGhz > 0) {
            maxAvailableCpuString = Math.round(data.cpu.maxGhz) + " GHz"
        }

        if (data.disk) {
            diskTotal = data.disk.totalKb ?? 1
            diskUsed = data.disk.usedKb ?? 0
            diskFree = data.disk.freeKb ?? 0
        }

        if (data.igpu) {
            igpuAvailable = !!data.igpu.available
            igpuUsage = data.igpu.usageRatio ?? 0
            igpuTemp = data.igpu.tempC ?? 0
            igpuMemUsed = data.igpu.memUsedMib ?? 0
            igpuMemTotal = data.igpu.memTotalMib ?? 0
            if (data.igpu.label) maxAvailableIgpuString = data.igpu.label
        }

        if (data.dgpu) {
            dgpuAvailable = !!data.dgpu.available
            dgpuSuspended = !!data.dgpu.suspended
            dgpuUsage = data.dgpu.usageRatio ?? 0
            dgpuTemp = data.dgpu.tempC ?? 0
            dgpuMemUsed = data.dgpu.memUsedMib ?? 0
            dgpuMemTotal = data.dgpu.memTotalMib ?? 0
            dgpuPower = data.dgpu.powerW ?? 0
        }

        if (data.network) {
            netDownSpeed = data.network.downBps ?? 0
            netUpSpeed = data.network.upBps ?? 0
            netTotalSpeed = data.network.totalBps ?? 0
            netPeakSpeed = data.network.peakBps ?? (1024 * 100)
            netUsagePercentage = data.network.usageRatio ?? 0
        }

        memoryUsageHistory = pushHistory(memoryUsageHistory, memoryUsedPercentage)
        swapUsageHistory = pushHistory(swapUsageHistory, swapUsedPercentage)
        cpuUsageHistory = pushHistory(cpuUsageHistory, cpuUsage)
        diskUsageHistory = pushHistory(diskUsageHistory, diskUsedPercentage)
        igpuUsageHistory = pushHistory(igpuUsageHistory, igpuUsage)
        dgpuUsageHistory = pushHistory(dgpuUsageHistory, dgpuUsage)
        batteryUsageHistory = pushHistory(batteryUsageHistory, Battery.available ? Battery.percentage : 0)
        netUsageHistory = pushHistory(netUsageHistory, netUsagePercentage)
    }

    Process {
        id: daemonPollProc
        command: ["/home/fsociety/.local/bin/hyprlithic-ctl", "sys", "json"]
        stdout: StdioCollector {
            onStreamFinished: {
                const raw = text.trim()
                if (!raw) return
                try {
                    root.applySnapshot(JSON.parse(raw))
                } catch (e) {
                    // Ignore transient partial read
                }
            }
        }
    }

    Timer {
        interval: 200
        running: root.consumers > 0
        repeat: true
        onTriggered: {
            if (!daemonPollProc.running) {
                daemonPollProc.running = true
            }
            interval = Config.options?.resources?.updateInterval ?? 3000
        }
    }
}
