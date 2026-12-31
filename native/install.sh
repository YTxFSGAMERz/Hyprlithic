#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

DRY_RUN=0
DO_BUILD=0
DO_SWITCH_NATIVE=0
DO_ROLLBACK_QS=0

SYSTEMD_USER_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
LOCAL_BIN_DIR="${HOME}/.local/bin"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/hyprlithic"

NATIVE_SERVICE_SRC="$SCRIPT_DIR/dotfiles/systemd/hyprlithic-native-shell.service"
NATIVE_SERVICE_NAME="hyprlithic-native-shell.service"
QS_SERVICE_NAME="hyprlithic-shell.service"
QS_SERVICE_SRC="$REPO_ROOT/config/systemd/user/$QS_SERVICE_NAME"

NATIVE_SHELL_BIN_SRC="$SCRIPT_DIR/target/release/hyprlithic-shell"
NATIVE_CTL_BIN_SRC="$SCRIPT_DIR/target/release/hyprlithic-ctl"
NATIVE_DAEMON_BIN_SRC="$SCRIPT_DIR/target/release/hyprlithic-daemon"

usage() {
  cat <<'USAGE'
Usage: ./native/install.sh [OPTIONS]

Options:
  --dry-run                Print actions without modifying files, building, or calling systemctl.
  --build                  Build native Rust workspace and C++26 render/plugin artifacts.
  --switch-to-native       Install native binaries & unit, disable qs service, enable & start native shell.
  --rollback-to-quickshell Disable/stop native shell and restore/start Quickshell (qs -c hyprlithic).
  -h, --help               Show this help message.

Notes:
  - Never deletes user configuration files (e.g. config.json, dock.toml).
  - Preserves instant rollback to hyprlithic-shell.service (qs -c hyprlithic).
USAGE
}

log() {
  printf '[hyprlithic-native] %s\n' "$*"
}

run_cmd() {
  if [[ "$DRY_RUN" -eq 1 ]]; then
    printf '[dry-run]'
    printf ' %q' "$@"
    printf '\n'
  else
    "$@"
  fi
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run)
      DRY_RUN=1
      ;;
    --build)
      DO_BUILD=1
      ;;
    --switch-to-native)
      DO_SWITCH_NATIVE=1
      ;;
    --rollback-to-quickshell)
      DO_ROLLBACK_QS=1
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      printf 'Error: unknown option: %s\n\n' "$1" >&2
      usage >&2
      exit 2
      ;;
  esac
  shift
done

if [[ "$DO_SWITCH_NATIVE" -eq 1 && "$DO_ROLLBACK_QS" -eq 1 ]]; then
  printf 'Error: --switch-to-native and --rollback-to-quickshell are mutually exclusive.\n' >&2
  exit 2
fi

if [[ "$DO_BUILD" -eq 0 && "$DO_SWITCH_NATIVE" -eq 0 && "$DO_ROLLBACK_QS" -eq 0 ]]; then
  log "No action flag provided (use --build, --switch-to-native, or --rollback-to-quickshell)."
  log "Running read-only layout check (dry-run mode)."
  DRY_RUN=1
  log "Would preserve user configs under: $CONFIG_DIR (config.json, dock.toml untouched)"
  log "Native service source: $NATIVE_SERVICE_SRC"
  log "Quickshell fallback service: $QS_SERVICE_SRC (ExecStart=/usr/bin/qs -c hyprlithic)"
  log "Target systemd user dir: $SYSTEMD_USER_DIR"
  log "Target binary dir: $LOCAL_BIN_DIR"
  exit 0
fi

do_build() {
  log "Building C++26 genie plugin..."
  run_cmd cmake -S "$REPO_ROOT/dock/cpp/hypr-plugin/genie" \
                -B "$REPO_ROOT/dock/build-cpp/hypr-plugin-genie" \
                -DCMAKE_BUILD_TYPE=Release
  run_cmd cmake --build "$REPO_ROOT/dock/build-cpp/hypr-plugin-genie" -j"$(nproc)"
  run_cmd ctest --test-dir "$REPO_ROOT/dock/build-cpp/hypr-plugin-genie" --output-on-failure

  if [[ -f "$SCRIPT_DIR/render/CMakeLists.txt" ]]; then
    log "Building C++26 native render library..."
    run_cmd cmake -S "$SCRIPT_DIR/render" -B "$SCRIPT_DIR/build-render" -DCMAKE_BUILD_TYPE=Release
    run_cmd cmake --build "$SCRIPT_DIR/build-render" -j"$(nproc)"
  fi

  log "Building native Rust workspace (release)..."
  run_cmd cargo build --release --manifest-path "$SCRIPT_DIR/Cargo.toml"
}

install_native_artifacts() {
  log "Ensuring target directories exist (never deletes config.json or dock.toml)..."
  run_cmd mkdir -p "$LOCAL_BIN_DIR" "$SYSTEMD_USER_DIR" "$CONFIG_DIR"

  if [[ -f "$NATIVE_SHELL_BIN_SRC" || "$DRY_RUN" -eq 1 ]]; then
    run_cmd install -m 0755 "$NATIVE_SHELL_BIN_SRC" "$LOCAL_BIN_DIR/hyprlithic-shell"
  else
    printf 'Error: missing binary %s (run with --build first).\n' "$NATIVE_SHELL_BIN_SRC" >&2
    exit 1
  fi

  if [[ -f "$NATIVE_CTL_BIN_SRC" ]]; then
    run_cmd install -m 0755 "$NATIVE_CTL_BIN_SRC" "$LOCAL_BIN_DIR/hyprlithic-ctl"
  elif [[ "$DRY_RUN" -eq 1 ]]; then
    log "Optional binary (if built): $NATIVE_CTL_BIN_SRC -> $LOCAL_BIN_DIR/hyprlithic-ctl"
  fi

  if [[ -f "$NATIVE_DAEMON_BIN_SRC" ]]; then
    run_cmd install -m 0755 "$NATIVE_DAEMON_BIN_SRC" "$LOCAL_BIN_DIR/hyprlithic-daemon"
  elif [[ "$DRY_RUN" -eq 1 ]]; then
    log "Optional binary (if built): $NATIVE_DAEMON_BIN_SRC -> $LOCAL_BIN_DIR/hyprlithic-daemon"
  fi

  if [[ ! -f "$NATIVE_SERVICE_SRC" ]]; then
    printf 'Error: missing unit file %s\n' "$NATIVE_SERVICE_SRC" >&2
    exit 1
  fi
  run_cmd install -m 0644 "$NATIVE_SERVICE_SRC" "$SYSTEMD_USER_DIR/$NATIVE_SERVICE_NAME"

  # Keep the Quickshell unit installed so rollback to `qs -c hyprlithic` stays instant.
  if [[ -f "$QS_SERVICE_SRC" && ! -f "$SYSTEMD_USER_DIR/$QS_SERVICE_NAME" ]]; then
    run_cmd install -m 0644 "$QS_SERVICE_SRC" "$SYSTEMD_USER_DIR/$QS_SERVICE_NAME"
  fi
}

do_switch_to_native() {
  log "Switching session shell to native ($NATIVE_SERVICE_NAME)..."
  log "User configs ($CONFIG_DIR/config.json, $CONFIG_DIR/dock.toml) will NOT be deleted or overwritten."
  install_native_artifacts
  run_cmd systemctl --user daemon-reload
  run_cmd systemctl --user disable --now "$QS_SERVICE_NAME"
  run_cmd systemctl --user enable --now "$NATIVE_SERVICE_NAME"
  log "Switched to native shell. Instant rollback: ./native/install.sh --rollback-to-quickshell"
}

do_rollback_to_quickshell() {
  log "Rolling back session shell to Quickshell ($QS_SERVICE_NAME / qs -c hyprlithic)..."
  log "User configs ($CONFIG_DIR/config.json, $CONFIG_DIR/dock.toml) will NOT be deleted or overwritten."
  run_cmd mkdir -p "$SYSTEMD_USER_DIR"
  if [[ -f "$QS_SERVICE_SRC" && ! -f "$SYSTEMD_USER_DIR/$QS_SERVICE_NAME" ]]; then
    run_cmd install -m 0644 "$QS_SERVICE_SRC" "$SYSTEMD_USER_DIR/$QS_SERVICE_NAME"
  fi
  run_cmd systemctl --user daemon-reload
  run_cmd systemctl --user disable --now "$NATIVE_SERVICE_NAME"
  run_cmd systemctl --user enable --now "$QS_SERVICE_NAME"
  log "Rolled back to Quickshell (qs -c hyprlithic)."
}

if [[ "$DO_BUILD" -eq 1 ]]; then
  do_build
fi

if [[ "$DO_SWITCH_NATIVE" -eq 1 ]]; then
  do_switch_to_native
fi

if [[ "$DO_ROLLBACK_QS" -eq 1 ]]; then
  do_rollback_to_quickshell
fi
