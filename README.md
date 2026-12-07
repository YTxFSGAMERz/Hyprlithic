# Hyprlithic

A custom **Hyprland** and **Quickshell** desktop environment featuring a real-time **Liquid Glass** shell, Material You dynamic theming, curated application defaults, and automated deployment scripts for Ubuntu.

---

## Key Features

- **Live-Window Liquid Glass (`WindowGlass` + `FrostedGlass`)**: Composites live workspace windows (`ScreencopyView` + `Hyprland.monitorFor`) over the wallpaper so the Top Bar, Search Bar, Sidebars, and Desktop Menu blur and refract open applications in real time.
- **macOS-Style Desktop Context Menu (`DesktopMenu.qml`)**: Compact Liquid Glass right-click menu with actions for New Folder, Open Desktop in Files, Open Terminal, DropShelf, Widgets submenu, Light/Dark mode toggle, Region Screenshot, Settings, Lock Screen, and Power Menu.
- **Search-Only Launcher**: Minimal top search bar without full-screen workspace clutter, styled to match the Liquid Glass shell.
- **Single-Click Wallpaper Selector**: Clicking a wallpaper in the top selector applies it immediately, regenerates Material You colors and Liquid Glass surfaces, and closes cleanly.
- **Curated Terminal & File Manager Defaults**: Configured consistently across Hyprland keybindings, XDG/GNOME (`xdg-terminal-exec`), MIME associations (`inode/directory`), and environment variables (`TERMINAL=kitty -1`, `FILE_MANAGER=nautilus`), including conditional right-click behavior in Kitty (`right_click.py`: copy on selection, paste & execute otherwise).

## Showcase

### Desktop & Live-Window Liquid Glass

| Desktop Overview | Live-Window Liquid Glass |
| :---: | :---: |
| ![Desktop Overview](docs/screenshots/01-desktop-overview.png) | ![Live-Window Liquid Glass](docs/screenshots/02-liquid-glass-windows.png) |
| Top Bar, Clock, Weather & System Widgets | Real-time window refraction behind Liquid Glass panels |

### Shell Panels & Menus

| Desktop Context Menu | Search-Only Launcher |
| :---: | :---: |
| ![Desktop Context Menu](docs/screenshots/03-desktop-menu.png) | ![Search-Only Launcher](docs/screenshots/04-search-launcher.png) |
| macOS-style Liquid Glass right-click menu | Minimal top search bar (`Super` tap) |

| Left Sidebar | Right Sidebar |
| :---: | :---: |
| ![Left Sidebar](docs/screenshots/06-sidebar-left.png) | ![Right Sidebar](docs/screenshots/07-sidebar-right.png) |
| Weather, Intelligence, Translator, Media & Anime | Quick toggles, sliders, notifications & calendar |

| Widget Overlay | Settings & Material You Colors |
| :---: | :---: |
| ![Widget Overlay](docs/screenshots/08-widget-overlay.png) | ![Hyprlithic Settings](docs/screenshots/10-settings.png) |
| Recorder, Volume Mixer, Crosshair & Resources | Wallpaper & dynamic Material You theming |

<details>
<summary>More Screenshots (Wallpaper Selector, Media Controls, Session Menu)</summary>

| Wallpaper Selector | Media Controls | Session & Power Menu |
| :---: | :---: | :---: |
| ![Wallpaper Selector](docs/screenshots/05-wallpaper-selector.png) | ![Media Controls](docs/screenshots/09-media-controls.png) | ![Session & Power Menu](docs/screenshots/11-session-power.png) |

</details>

## Prerequisites

- **OS**: Ubuntu (uses `apt` and `snap` for package management)
- **Compositor & Shell**: Hyprland and Quickshell (`qs -c hyprlithic`)
- **Permissions**: `sudo` access is required only when restoring `/etc` repositories (`--etc`) or installing system packages (`--packages` / `--all`).

## Installation

Clone the repository and run `install.sh`:

```bash
git clone https://github.com/YTxFSGAMERz/Hyprlithic.git
cd Hyprlithic
./install.sh
```

Running `./install.sh` with no arguments opens an interactive menu. You can also pass a flag directly:

```bash
./install.sh --all        # Restore /etc repos, install apt/snap packages, and deploy dotfiles
./install.sh --configs    # Deploy user dotfiles only (backs up existing configs to ~/.config/backup_hyprlithic_*)
./install.sh --packages   # Install packages from packages/apt-manual.txt and packages/snap.txt
./install.sh --etc        # Restore /etc/apt/{sources.list.d,keyrings} and /etc/modules-load.d
./install.sh --help       # Show usage options
```

## Repository Structure

```text
Hyprlithic/
├── config/          # ~/.config entries (hypr, quickshell/hyprlithic, hyprlithic, kitty, etc.)
├── home/            # Home directory rc files (.bashrc, .zshrc, .profile)
├── local/           # ~/.local/{bin, share/{themes,icons}, state/quickshell/user}
├── etc/             # System /etc/{apt/sources.list.d, apt/keyrings, modules-load.d}
├── packages/        # Package manifests (apt-manual.txt, apt-all.txt, snap.txt, snap-all.txt)
├── sync.sh          # Sync live system configs and package manifests back into the repository
└── install.sh       # Automated installer for system packages and user configurations
```

## Keybindings & Defaults

| Shortcut | Action |
| :--- | :--- |
| `Super` (tap) | Toggle Search Launcher |
| `Super + Q` / `Ctrl + Alt + T` | Open Terminal (`kitty -1`) |
| `Super + E` | Open File Manager (`nautilus`) |
| `Super + C` | Close active window |
| `Super + Escape` | Toggle Hyprlithic Settings |
| `Super + A` / `Super + N` | Toggle Left / Right Sidebar |
| `Super + Tab` | Toggle Workspace Overview |
| `Super + V` / `Super + .` | Toggle Clipboard History / Emoji Picker |
| `Super + M` / `Super + G` | Toggle Media Controls / Widget Overlay |
| `Super + /` | Toggle Keybindings Cheatsheet |

## Syncing Local Changes

To pull updated configurations and package lists from your live environment back into the repository:

```bash
./sync.sh
git status
git commit -am "Update dotfiles"
```

## License

Licensed under **GPL-3.0**. See [config/quickshell/hyprlithic/LICENSE](config/quickshell/hyprlithic/LICENSE) for details.
