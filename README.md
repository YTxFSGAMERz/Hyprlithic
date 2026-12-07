# Hyprlithic

Custom Hyprland + Quickshell desktop environment, Liquid Glass shell, themes, Kitty/Nautilus defaults, `/etc` apt sources/keyrings, and automated installer scripts.

## Highlights
- **Live-Window Liquid Glass (`WindowGlass` + `FrostedGlass`)**: Composites live workspace windows (`ScreencopyView` + `Hyprland.monitorFor`) over the wallpaper so the Top Bar, Search Bar, Left/Right Sidebars, and Desktop Menu blur and refract actual open apps in real time.
- **macOS-Style Desktop Right-Click Menu (`DesktopMenu.qml`)**: Compact Liquid Glass context menu with New Folder, Open Desktop in Files, Open Terminal, DropShelf, Widgets submenu, Light/Dark toggle, Region Screenshot, Settings, Lock Screen, and Power Menu.
- **Search-Only Launcher**: Top Search opens cleanly without the workspace windows grid, matching the Liquid Glass theme.
- **Single-Click Wallpaper Selection**: Clicking a wallpaper in the top Wallpaper Selector applies it, updates Material You colors & Liquid Glass, and closes cleanly.
- **Kitty & Files (Nautilus) Defaults**: Configured across Hyprland (`Super+Q`, `Super+Return`, `Super+T`, `Ctrl+Alt+T` → `kitty -1`; `Super+E` → `nautilus`), XDG/GNOME (`xdg-terminal-exec`), MIME (`inode/directory`), and environment variables, plus conditional right-click in Kitty (`right_click.py`: copy if selected, paste & execute if not).

## Repository Layout

```text
Hyprlithic/
├── config/          # Applied ~/.config entries (hypr, quickshell, hyprlithic, kitty, etc.)
├── home/            # Home rc files (.bashrc, .zshrc, .profile)
├── local/           # ~/.local/{bin/config-snapshot, share/{themes,icons}, state/quickshell/user}
├── etc/             # /etc/{apt/sources.list.d, apt/keyrings, modules-load.d}
├── packages/        # apt-manual.txt, apt-all.txt, snap.txt, snap-all.txt
├── sync.sh          # Sync live system configs & package manifests into Hyprlithic
└── install.sh       # Install /etc repos, apt/snap packages, and deploy dotfiles on fresh Ubuntu
```

> **Note:** Private app data (`Antigravity/`, `dconf/`, `evolution/`, `goa-1.0/`, AI chat logs, `.ssh/`, `.gnupg/`, and caches) is excluded. Full private backups are stored locally via `~/.local/bin/config-snapshot`.

## Usage

### Sync live changes into Hyprlithic
```bash
./sync.sh
git status
git commit -am "Update dotfiles"
```

### Install on a fresh Ubuntu system
```bash
./install.sh --all        # Restore /etc repos + install apt/snap packages + deploy dotfiles
./install.sh --configs    # Deploy only user dotfiles (backs up existing configs first)
./install.sh --packages   # Install apt-manual.txt and snap.txt packages
./install.sh --etc        # Restore /etc apt sources, keyrings, and modules-load.d
./install.sh              # Interactive menu
```

## License
- Licensed under **GPL-3.0** (`config/quickshell/hyprlithic/LICENSE`).

