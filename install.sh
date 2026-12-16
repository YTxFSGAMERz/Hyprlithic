#!/usr/bin/env bash
set -euo pipefail

REPO_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"

usage() {
  cat <<EOF
Usage: $(basename "$0") [OPTION]

Options:
  --all         Restore /etc configs, ensure 8 GiB swap, install packages, and deploy dotfiles
  --etc         Install /etc/apt/{sources.list.d,keyrings}, modules-load.d, and sysctl.d (requires sudo)
  --swap        Safely ensure /swap.img is at least 8 GiB on ext4 (requires sudo)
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
  if [ -d "$REPO_DIR/etc/sysctl.d" ]; then
    echo "==> Installing /etc/sysctl.d configs..."
    sudo mkdir -p /etc/sysctl.d
    sudo cp -a "$REPO_DIR/etc/sysctl.d/." /etc/sysctl.d/
    sudo sysctl --system || true
  fi
  sudo apt-get update
}

install_swap() {
  local target_bytes=8589934592
  local root_fstype swap_line swap_type swap_used cur_size mem_avail_kb mem_avail_bytes disk_avail_bytes needed_bytes

  echo "==> Checking swap configuration..."
  root_fstype="$(findmnt -n -o FSTYPE / 2>/dev/null || true)"
  if [ "$root_fstype" != "ext4" ]; then
    echo "Skipping swap resize: root filesystem is '${root_fstype:-unknown}' (only ext4 /swap.img is auto-resized)."
    return 0
  fi

  swap_line="$(swapon --show=NAME,TYPE,USED --bytes --noheadings 2>/dev/null | awk '$1 == "/swap.img" {print; exit}')"
  if [ -z "$swap_line" ]; then
    echo "Skipping swap resize: /swap.img is not currently active."
    return 0
  fi

  read -r _ swap_type swap_used <<< "$swap_line"
  if [ "$swap_type" != "file" ] || [ ! -f /swap.img ]; then
    echo "Skipping swap resize: /swap.img is not a regular swap file."
    return 0
  fi

  cur_size="$(stat -c %s /swap.img 2>/dev/null || echo 0)"
  if [ "$cur_size" -ge "$target_bytes" ]; then
    echo "==> /swap.img is already >= 8 GiB (${cur_size} bytes); skipping."
    return 0
  fi

  mem_avail_kb="$(awk '/^MemAvailable:/ {print $2; exit}' /proc/meminfo)"
  mem_avail_bytes=$(( mem_avail_kb * 1024 ))
  if [ "$mem_avail_bytes" -le $(( swap_used + 536870912 )) ]; then
    echo "Warning: Insufficient available RAM to safely deactivate /swap.img; skipping swap resize." >&2
    return 0
  fi

  disk_avail_bytes="$(df -B1 --output=avail / | tail -n1 | tr -d ' ')"
  needed_bytes=$(( target_bytes - cur_size + 2147483648 ))
  if [ "$disk_avail_bytes" -lt "$needed_bytes" ]; then
    echo "Warning: Insufficient disk space on / to expand /swap.img safely; skipping swap resize." >&2
    return 0
  fi

  echo "==> Upgrading /swap.img from ${cur_size} bytes to 8 GiB (${target_bytes} bytes)..."
  sudo swapoff /swap.img
  if ! (sudo fallocate -l "$target_bytes" /swap.img && sudo chmod 600 /swap.img && sudo chown root:root /swap.img && sudo mkswap /swap.img && sudo swapon /swap.img); then
    echo "Error: Swap upgrade failed; attempting rollback to ${cur_size} bytes..." >&2
    sudo fallocate -l "$cur_size" /swap.img || true
    sudo chmod 600 /swap.img || true
    sudo chown root:root /swap.img || true
    sudo mkswap /swap.img || true
    sudo swapon /swap.img || true
    return 1
  fi
  echo "==> /swap.img upgraded to 8 GiB successfully."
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

  for bin_file in "$REPO_DIR/local/bin"/*; do
    [ -f "$bin_file" ] || continue
    bin_name="$(basename "$bin_file")"
    cp -f "$bin_file" "$HOME/.local/bin/$bin_name"
    chmod +x "$HOME/.local/bin/$bin_name"
  done

  for share_sub in themes icons applications; do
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
    if [ -f "$HOME/.config/systemd/user/hyprlithic-mem-reclaim.timer" ]; then
      systemctl --user enable --now hyprlithic-mem-reclaim.timer || true
    fi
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
do_swap=false
do_packages=false
do_configs=false

for arg in "$@"; do
  case "$arg" in
    --all) do_etc=true; do_swap=true; do_packages=true; do_configs=true ;;
    --etc) do_etc=true ;;
    --swap) do_swap=true ;;
    --packages) do_packages=true ;;
    --configs) do_configs=true ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown option: $arg" >&2; usage; exit 1 ;;
  esac
done

$do_etc && install_etc
$do_swap && install_swap
$do_packages && install_packages
$do_configs && install_configs

echo "==> Done!"
