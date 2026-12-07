#!/usr/bin/env bash
set -euo pipefail

REPO_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"

usage() {
  cat <<EOF
Usage: $(basename "$0") [OPTION]

Options:
  --all         Restore /etc repos, install apt & snap packages, and deploy dotfiles
  --etc         Install /etc/apt/{sources.list.d,keyrings} and /etc/modules-load.d (requires sudo)
  --packages    Install packages from packages/apt-manual.txt and packages/snap.txt (requires sudo)
  --configs     Back up existing configs and deploy config/, home/, and local/ into \$HOME
  -h, --help    Show this help message

With no arguments, runs an interactive menu.
EOF
}

install_etc() {
  echo "==> Installing /etc apt sources, keyrings, and modules-load.d..."
  if [ -d "$REPO_DIR/etc/apt/keyrings" ]; then
    sudo mkdir -p /etc/apt/keyrings
    sudo cp -a "$REPO_DIR/etc/apt/keyrings/." /etc/apt/keyrings/
  fi
  if [ -d "$REPO_DIR/etc/apt/sources.list.d" ]; then
    sudo mkdir -p /etc/apt/sources.list.d
    sudo cp -a "$REPO_DIR/etc/apt/sources.list.d/." /etc/apt/sources.list.d/
  fi
  if [ -d "$REPO_DIR/etc/modules-load.d" ]; then
    sudo mkdir -p /etc/modules-load.d
    sudo cp -a "$REPO_DIR/etc/modules-load.d/." /etc/modules-load.d/
    if [ -f /etc/modules-load.d/i2c-dev.conf ]; then
      sudo modprobe i2c-dev || true
    fi
  fi
  sudo apt-get update
}

install_packages() {
  echo "==> Installing apt packages from packages/apt-manual.txt..."
  if [ -s "$REPO_DIR/packages/apt-manual.txt" ]; then
    sudo apt-get update
    # Install available packages; skip any missing/obsolete ones cleanly with warning
    mapfile -t pkgs < <(grep -vE '^\s*(#|$)' "$REPO_DIR/packages/apt-manual.txt")
    if [ "${#pkgs[@]}" -gt 0 ]; then
      sudo apt-get install -y --ignore-missing "${pkgs[@]}" || {
        echo "Warning: batch apt install hit an unavailable package; retrying individually..."
        for p in "${pkgs[@]}"; do
          sudo apt-get install -y "$p" || echo "Skipped unavailable apt package: $p"
        done
      }
    fi
  fi

  if [ -s "$REPO_DIR/packages/snap.txt" ] && command -v snap >/dev/null 2>&1; then
    echo "==> Installing snap packages from packages/snap.txt..."
    while IFS= read -r line; do
      [ -z "$line" ] && continue
      # shellcheck disable=SC2086
      sudo snap install $line || echo "Skipped snap package: $line"
    done < "$REPO_DIR/packages/snap.txt"
  fi
}

install_configs() {
  local ts backup_dir
  ts="$(date '+%Y-%m-%d_%H-%M-%S')"
  backup_dir="$HOME/.config/backup_hyprlithic_${ts}"
  echo "==> Backing up any existing target configs to $backup_dir"
  mkdir -p "$backup_dir" "$HOME/.config" "$HOME/.local/bin" "$HOME/.local/share" "$HOME/.local/state/quickshell"

  if [ -d "$REPO_DIR/config" ]; then
    for entry in "$REPO_DIR/config"/*; do
      [ -e "$entry" ] || continue
      name="$(basename "$entry")"
      if [ -e "$HOME/.config/$name" ]; then
        cp -a "$HOME/.config/$name" "$backup_dir/"
      fi
      if [ -d "$entry" ]; then
        if [ "$name" = "quickshell" ]; then
          mkdir -p "$HOME/.config/quickshell"
          for qs_sub in "$entry"/*; do
            [ -e "$qs_sub" ] || continue
            qs_name="$(basename "$qs_sub")"
            rsync -a --delete "$qs_sub/" "$HOME/.config/quickshell/$qs_name/"
          done
        else
          rsync -a --delete "$entry/" "$HOME/.config/$name/"
        fi
      else
        cp -f "$entry" "$HOME/.config/$name"
      fi
    done
  fi

  if [ -d "$REPO_DIR/home" ]; then
    for rc in "$REPO_DIR/home"/.*; do
      name="$(basename "$rc")"
      [[ "$name" == "." || "$name" == ".." ]] && continue
      [ -f "$rc" ] || continue
      if [ -f "$HOME/$name" ]; then
        cp -a "$HOME/$name" "$backup_dir/"
      fi
      cp -f "$rc" "$HOME/$name"
    done
  fi

  if [ -f "$REPO_DIR/local/bin/config-snapshot" ]; then
    cp -f "$REPO_DIR/local/bin/config-snapshot" "$HOME/.local/bin/config-snapshot"
    chmod +x "$HOME/.local/bin/config-snapshot"
  fi

  for share_sub in themes icons; do
    if [ -d "$REPO_DIR/local/share/$share_sub" ]; then
      rsync -a "$REPO_DIR/local/share/$share_sub/" "$HOME/.local/share/$share_sub/"
    fi
  done

  if [ -d "$REPO_DIR/local/state/quickshell/user" ]; then
    rsync -a "$REPO_DIR/local/state/quickshell/user/" "$HOME/.local/state/quickshell/user/"
  fi
  if [ -f "$REPO_DIR/local/state/quickshell/.firstrun" ]; then
    cp -f "$REPO_DIR/local/state/quickshell/.firstrun" "$HOME/.local/state/quickshell/.firstrun"
  fi

  # Keep config.json owner-only readable/writable
  if [ -f "$HOME/.config/hyprlithic/config.json" ]; then
    chmod 600 "$HOME/.config/hyprlithic/config.json"
  fi

  # Reload systemd user units if available
  if command -v systemctl >/dev/null 2>&1; then
    systemctl --user daemon-reload || true
  fi

  # Reload Hyprland if running
  if command -v hyprctl >/dev/null 2>&1 && [ -n "${HYPRLAND_INSTANCE_SIGNATURE:-}" ]; then
    hyprctl reload || true
  fi

  echo "==> Configs deployed. Backup saved at: $backup_dir"
}

if [ $# -eq 0 ]; then
  echo "Select installation mode:"
  echo "  1) Full setup (/etc + packages + dotfiles)"
  echo "  2) Dotfiles only (--configs)"
  echo "  3) Packages only (--etc + --packages)"
  echo "  4) Quit"
  read -rp "Choice [1-4]: " choice
  case "$choice" in
    1) set -- --all ;;
    2) set -- --configs ;;
    3) set -- --etc --packages ;;
    *) exit 0 ;;
  esac
fi

do_etc=false
do_packages=false
do_configs=false

for arg in "$@"; do
  case "$arg" in
    --all) do_etc=true; do_packages=true; do_configs=true ;;
    --etc) do_etc=true ;;
    --packages) do_packages=true ;;
    --configs) do_configs=true ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown option: $arg" >&2; usage; exit 1 ;;
  esac
done

$do_etc && install_etc
$do_packages && install_packages
$do_configs && install_configs

echo "==> Done!"
