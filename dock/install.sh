#!/usr/bin/env bash
set -euo pipefail

# Idempotent installer for Hyprlithic Liquid Glass Dock.
# Never overwrites an existing ~/.config/hyprlithic/dock.toml or modifies
# Hyprlithic's existing SUPER+M / SUPER+SHIFT+M keybinds.

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
XDG_CONFIG_HOME="${XDG_CONFIG_HOME:-${HOME}/.config}"
XDG_DATA_HOME="${XDG_DATA_HOME:-${HOME}/.local/share}"
BIN_DIR="${HOME}/.local/bin"
SYSTEMD_USER_DIR="${XDG_CONFIG_HOME}/systemd/user"
HYPR_DIR="${XDG_CONFIG_HOME}/hypr"
DOCK_CONFIG_DIR="${XDG_CONFIG_HOME}/hyprlithic"
DOCK_CONFIG_FILE="${DOCK_CONFIG_DIR}/dock.toml"
PLUGIN_DIR="${XDG_DATA_HOME}/hyprlithic/plugins"

DRY_RUN=0
UNINSTALL=0
WITH_PLUGINS=0

usage() {
    cat <<'EOF'
Usage: install.sh [options]

Options:
  --dry-run       Print actions without making any filesystem or service changes
  --uninstall     Remove installed binary, systemd unit, Hyprland rule file, and plugins
                  (preserves ~/.config/hyprlithic/dock.toml)
  --with-plugins  Build and install optional hyprlithic-glass.so / hyprlithic-genie.so
                  (never calls `hyprctl plugin load` automatically)
  -h, --help      Show this help
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --dry-run)
            DRY_RUN=1
            shift
            ;;
        --uninstall)
            UNINSTALL=1
            shift
            ;;
        --with-plugins)
            WITH_PLUGINS=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "Unknown option: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

run() {
    if [[ "${DRY_RUN}" -eq 1 ]]; then
        printf '[dry-run]'
        for arg in "$@"; do
            printf ' %q' "${arg}"
        done
        printf '\n'
    else
        "$@"
    fi
}

detect_hyprland_version() {
    local raw=""
    if command -v hyprctl >/dev/null 2>&1; then
        raw="$(hyprctl version 2>/dev/null || true)"
    fi
    if [[ -z "${raw}" ]] && command -v Hyprland >/dev/null 2>&1; then
        raw="$(Hyprland --version 2>/dev/null || true)"
    fi
    local ver
    ver="$(sed -nE 's/.*Hyprland ([0-9]+\.[0-9]+(\.[0-9]+)?).*/\1/p' <<<"${raw}" | head -n 1)"
    echo "${ver:-unknown}"
}

version_is_at_least_0_55() {
    local ver="$1"
    if [[ ! "${ver}" =~ ^([0-9]+)\.([0-9]+) ]]; then
        return 1
    fi
    local major="${BASH_REMATCH[1]}"
    local minor="${BASH_REMATCH[2]}"
    if (( major > 0 )); then
        return 0
    fi
    (( minor >= 55 ))
}

HYPR_VERSION="$(detect_hyprland_version)"
if version_is_at_least_0_55 "${HYPR_VERSION}"; then
    RULE_SRC="${SCRIPT_DIR}/dotfiles/hypr/hyprlithic-dock.lua"
    RULE_DST="${HYPR_DIR}/hyprlithic-dock.lua"
    RULE_MODE="lua (>= 0.55)"
else
    RULE_SRC="${SCRIPT_DIR}/dotfiles/hypr/hyprlithic-dock.conf"
    RULE_DST="${HYPR_DIR}/hyprlithic-dock.conf"
    RULE_MODE="conf (<= 0.54 or undetected)"
fi

echo "Detected Hyprland version: ${HYPR_VERSION} -> selecting ${RULE_MODE}"

if [[ "${UNINSTALL}" -eq 1 ]]; then
    echo "Uninstalling Hyprlithic Dock..."
    if command -v systemctl >/dev/null 2>&1; then
        if [[ "${DRY_RUN}" -eq 1 ]]; then
            echo "[dry-run] systemctl --user disable --now hyprlithic-dock.service (if active)"
        else
            systemctl --user disable --now hyprlithic-dock.service 2>/dev/null || true
        fi
    fi

    run rm -f "${BIN_DIR}/hyprlithic-dock"
    run rm -f "${SYSTEMD_USER_DIR}/hyprlithic-dock.service"
    run rm -f "${HYPR_DIR}/hyprlithic-dock.lua" "${HYPR_DIR}/hyprlithic-dock.conf"
    run rm -f "${PLUGIN_DIR}/hyprlithic-glass.so" "${PLUGIN_DIR}/hyprlithic-genie.so"

    if command -v systemctl >/dev/null 2>&1; then
        run systemctl --user daemon-reload
    fi

    if [[ -e "${DOCK_CONFIG_FILE}" ]]; then
        echo "Preserved existing user config: ${DOCK_CONFIG_FILE}"
    fi
    echo "Uninstall complete."
    exit 0
fi

# Ensure release binary exists (build if missing).
RELEASE_BIN="${SCRIPT_DIR}/target/release/hyprlithic-dock"
if [[ ! -x "${RELEASE_BIN}" ]]; then
    echo "Release binary not found at ${RELEASE_BIN}; building..."
    run cargo build --release --manifest-path "${SCRIPT_DIR}/Cargo.toml" -p hyprlithic-dock
fi

# Install binary, systemd unit, and Hyprland rule file idempotently.
run install -d "${BIN_DIR}" "${SYSTEMD_USER_DIR}" "${HYPR_DIR}" "${DOCK_CONFIG_DIR}"
run install -m 0755 "${RELEASE_BIN}" "${BIN_DIR}/hyprlithic-dock"
run install -m 0644 "${SCRIPT_DIR}/dotfiles/systemd/hyprlithic-dock.service" "${SYSTEMD_USER_DIR}/hyprlithic-dock.service"
run install -m 0644 "${RULE_SRC}" "${RULE_DST}"

# Never overwrite existing dock.toml.
if [[ -e "${DOCK_CONFIG_FILE}" ]]; then
    echo "Keeping existing config (not overwritten): ${DOCK_CONFIG_FILE}"
else
    echo "No existing ${DOCK_CONFIG_FILE}; dock will generate/use built-in defaults on first run."
fi

# Optional C++26 Hyprland plugins.
if [[ "${WITH_PLUGINS}" -eq 1 ]]; then
    run install -d "${PLUGIN_DIR}"
    for plugin in glass genie; do
        src_dir="${SCRIPT_DIR}/cpp/hypr-plugin/${plugin}"
        build_dir="${SCRIPT_DIR}/build-cpp/hypr-plugin-${plugin}"
        if [[ -f "${src_dir}/CMakeLists.txt" ]]; then
            echo "Building optional plugin: hyprlithic-${plugin}"
            run cmake -S "${src_dir}" -B "${build_dir}" -DCMAKE_BUILD_TYPE=Release
            run cmake --build "${build_dir}" --parallel
            so_path="${build_dir}/hyprlithic-${plugin}.so"
            if [[ "${DRY_RUN}" -eq 1 || -f "${so_path}" ]]; then
                run install -m 0755 "${so_path}" "${PLUGIN_DIR}/hyprlithic-${plugin}.so"
            else
                echo "WARN: expected plugin artifact not found: ${so_path}" >&2
            fi
        else
            echo "Skipping plugin '${plugin}': ${src_dir}/CMakeLists.txt not present"
        fi
    done
    echo "Note: plugins are NOT auto-loaded into the live compositor."
    echo "      Load manually only after review with: hyprctl plugin load ${PLUGIN_DIR}/hyprlithic-<name>.so"
fi

if command -v systemctl >/dev/null 2>&1; then
    run systemctl --user daemon-reload
fi

echo ""
echo "Install complete. Next steps (existing SUPER+M / SUPER+SHIFT+M binds untouched):"
if version_is_at_least_0_55 "${HYPR_VERSION}"; then
    echo "  1. Source the Lua layer rule in ~/.config/hypr/custom/rules.lua:"
    echo "       dofile(\"${RULE_DST}\")"
else
    echo "  1. Source the Hyprlang layer rule in ~/.config/hypr/hyprland.conf:"
    echo "       source = ${RULE_DST}"
fi
echo "  2. Enable and start the dock service:"
echo "       systemctl --user enable --now hyprlithic-dock.service"
echo "  3. Optionally verify idle resource usage:"
echo "       ${SCRIPT_DIR}/scripts/verify-idle.sh"
