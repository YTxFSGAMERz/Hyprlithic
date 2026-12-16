#!/usr/bin/env bash
set -euo pipefail

REPO_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"

echo "==> Syncing dotfiles from $HOME into $REPO_DIR"

mkdir -p \
  "$REPO_DIR/config" \
  "$REPO_DIR/home" \
  "$REPO_DIR/local/bin" \
  "$REPO_DIR/local/share" \
  "$REPO_DIR/local/state/quickshell" \
  "$REPO_DIR/etc" \
  "$REPO_DIR/packages"

RSYNC_COMMON=(
  -a --delete
  --exclude='.git'
  --exclude='.git/'
  --exclude='Cache*'
  --exclude='Code Cache*'
  --exclude='GPUCache*'
  --exclude='Service Worker'
  --exclude='__pycache__'
  --exclude='.venv'
)

# 1. Applied ~/.config entries (curated desktop, shell, terminal, and theme configs)
CONFIG_ITEMS=(
  quickshell/hyprlithic
  hypr
  hyprlithic
  kitty
  foot
  fish
  fuzzel
  wlogout
  cava
  mpv
  Kvantum
  matugen
  kde-material-you-colors
  fontconfig
  gtk-3.0
  gtk-4.0
  environment.d
  menus
  systemd
  xdg-desktop-portal
  zshrc.d
  starship.toml
  darklyrc
  kdeglobals
  dolphinrc
  konsolerc
  QtProject.conf
  mimeapps.list
  user-dirs.dirs
  user-dirs.locale
  xdg-terminals.list
  hyprland-xdg-terminals.list
  GNOME-xdg-terminals.list
  chrome-flags.conf
  code-flags.conf
  thorium-flags.conf
)

for item in "${CONFIG_ITEMS[@]}"; do
  src="$HOME/.config/$item"
  if [ -d "$src" ]; then
    mkdir -p "$REPO_DIR/config/$item"
    rsync "${RSYNC_COMMON[@]}" "$src/" "$REPO_DIR/config/$item/"
  elif [ -f "$src" ]; then
    mkdir -p "$REPO_DIR/config/$(dirname "$item")"
    cp -f "$src" "$REPO_DIR/config/$item"
  fi
done

# 2. Home rc files
for rc in .bashrc .zshrc .profile; do
  if [ -f "$HOME/$rc" ]; then
    cp -f "$HOME/$rc" "$REPO_DIR/home/$rc"
  fi
done

# 3. ~/.local/bin, themes, icons, curated app overrides, and quickshell user state (excluding transient chat history)
for bin_name in config-snapshot hyprlithic-mem-reclaim nvidia-offload wine-launcher kitty antigravity google-chrome google-chrome-stable brave firefox blender; do
  if [ -f "$HOME/.local/bin/$bin_name" ]; then
    cp -f "$HOME/.local/bin/$bin_name" "$REPO_DIR/local/bin/$bin_name"
    chmod +x "$REPO_DIR/local/bin/$bin_name"
  fi
done

for share_sub in themes icons; do
  if [ -d "$HOME/.local/share/$share_sub" ]; then
    rsync "${RSYNC_COMMON[@]}" "$HOME/.local/share/$share_sub/" "$REPO_DIR/local/share/$share_sub/"
  fi
done

for desktop_name in antigravity.desktop google-chrome.desktop brave_brave.desktop firefox_firefox.desktop blender_blender.desktop; do
  if [ -f "$HOME/.local/share/applications/$desktop_name" ]; then
    mkdir -p "$REPO_DIR/local/share/applications"
    cp -f "$HOME/.local/share/applications/$desktop_name" "$REPO_DIR/local/share/applications/$desktop_name"
  fi
done

if [ -d "$HOME/.local/state/quickshell/user" ]; then
  rsync "${RSYNC_COMMON[@]}" \
    --exclude='ai/chats' \
    --exclude='ai/chats/' \
    "$HOME/.local/state/quickshell/user/" \
    "$REPO_DIR/local/state/quickshell/user/"
fi
if [ -f "$HOME/.local/state/quickshell/.firstrun" ]; then
  cp -f "$HOME/.local/state/quickshell/.firstrun" "$REPO_DIR/local/state/quickshell/.firstrun"
fi

# 4. System /etc snippets (apt repos, keyrings, kernel modules, sysctl)
rm -rf "$REPO_DIR/etc/apt" "$REPO_DIR/etc/modules-load.d" "$REPO_DIR/etc/sysctl.d"
for etc_sub in apt/sources.list.d apt/keyrings modules-load.d sysctl.d; do
  if [ -e "/etc/$etc_sub" ]; then
    mkdir -p "$REPO_DIR/etc/$(dirname "$etc_sub")"
    cp -rL "/etc/$etc_sub" "$REPO_DIR/etc/$(dirname "$etc_sub")/" 2>/dev/null || true
  fi
done

# 5. Package manifests
if command -v apt-mark >/dev/null 2>&1; then
  apt-mark showmanual | sort -u > "$REPO_DIR/packages/apt-manual.txt"
fi
if command -v dpkg-query >/dev/null 2>&1; then
  dpkg-query -f '${binary:Package}\n' -W | sort -u > "$REPO_DIR/packages/apt-all.txt"
fi
if command -v snap >/dev/null 2>&1; then
  snap list > "$REPO_DIR/packages/snap-all.txt"
  awk '
    NR == 1 { next }
    $1 ~ /^(bare|canonical-livepatch|core[0-9]*|desktop-security-center|firmware-updater|gnome-.*|gtk-common-themes|mesa-.*|prompting-client|snap-store|snapd|snapd-desktop-integration)$/ { next }
    {
      if ($6 == "classic") print $1 " --classic";
      else print $1;
    }
  ' "$REPO_DIR/packages/snap-all.txt" | sort -u > "$REPO_DIR/packages/snap.txt"
fi

echo "==> Sync complete."
if [ -d "$REPO_DIR/.git" ]; then
  git -C "$REPO_DIR" status --short
fi
