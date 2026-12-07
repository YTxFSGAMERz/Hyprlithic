pragma Singleton

import qs
import QtQuick
import Quickshell

Singleton {
    id: root

    function runSystemUpdate() {
        Quickshell.execDetached([
            "kitty", "--hold",
            "fish", "-i", "-l", "-c",
            "if type -q apt-get; sudo apt-get update && sudo apt-get upgrade; else if type -q yay; yay -Syu --combinedupgrade=false; else if type -q paru; paru -Syu; else; sudo pacman -Syu; end"
        ])
        Qt.callLater(() => GlobalStates.settingsOpen = false)
    }

    function runUpdateDots() {
        const updateScript = `
            set -e
            REPO="$HOME/Documents/GitHub/Hyprlithic"
            if [ -d "$REPO/.git" ]; then
                git -C "$REPO" pull --ff-only
            else
                mkdir -p "$(dirname "$REPO")"
                git clone https://github.com/YTxFSGAMERz/Hyprlithic.git "$REPO"
            fi
            "$REPO/install.sh" --configs

            killall qs 2>/dev/null || true
            sleep 0.5
            setsid qs -c hyprlithic >/tmp/qs.log 2>&1 < /dev/null &
            disown
        `

        Quickshell.execDetached(["kitty", "--hold", "bash", "-c", updateScript])
        Qt.callLater(() => GlobalStates.settingsOpen = false)
    }
}
