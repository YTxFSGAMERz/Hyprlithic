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
            restart_shell() {
                if command -v systemctl >/dev/null 2>&1; then
                    systemctl --user daemon-reload || true
                    systemctl --user reset-failed hyprlithic-shell.service 2>/dev/null || true
                    systemctl --user start hyprlithic-shell.service || true
                else
                    setsid qs -c hyprlithic >/tmp/qs.log 2>&1 < /dev/null &
                fi
            }
            trap restart_shell EXIT

            if command -v systemctl >/dev/null 2>&1; then
                systemctl --user stop hyprlithic-shell.service 2>/dev/null || true
            fi

            if [ -d "$REPO/.git" ]; then
                git -C "$REPO" pull --rebase --autostash
            else
                mkdir -p "$(dirname "$REPO")"
                git clone https://github.com/YTxFSGAMERz/Hyprlithic.git "$REPO"
            fi
            "$REPO/install.sh" --configs
        `

        Quickshell.execDetached([
            "systemd-run", "--user", "--scope", "--quiet",
            "kitty", "--hold", "bash", "-c", updateScript
        ])
        Qt.callLater(() => GlobalStates.settingsOpen = false)
    }
}
