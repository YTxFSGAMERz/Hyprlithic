#!/usr/bin/env bash
set -euo pipefail

# Verify Hyprlithic Dock steady-state idle resource usage, Wayland layer
# registration, AMD iGPU binding (without waking RTX 3050), and clean SIGTERM exit.

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
DOCK_DIR="$(cd -- "${SCRIPT_DIR}/.." && pwd)"
DEFAULT_BIN="${HOME}/.local/bin/hyprlithic-dock"
if [[ ! -x "${DEFAULT_BIN}" && -x "${DOCK_DIR}/target/release/hyprlithic-dock" ]]; then
    DEFAULT_BIN="${DOCK_DIR}/target/release/hyprlithic-dock"
elif [[ ! -x "${DEFAULT_BIN}" && -x "${DOCK_DIR}/target/debug/hyprlithic-dock" ]]; then
    DEFAULT_BIN="${DOCK_DIR}/target/debug/hyprlithic-dock"
fi

BIN="${DOCK_BIN:-${DEFAULT_BIN}}"
SAMPLE_SECONDS="${SAMPLE_SECONDS:-3}"
PID=""
SPAWNED_PID=""
FAILURES=0

usage() {
    cat <<'EOF'
Usage: verify-idle.sh [--bin PATH] [--seconds N]

Checks:
  1. Steady-state idle CPU delta ticks over N seconds (default: 3).
  2. /proc/<pid>/smaps_rollup RSS, PSS, Pss_Anon, Private_Dirty.
  3. Thread count from /proc/<pid>/status.
  4. Wayland layer surface presence via `hyprctl layers`.
  5. AMD iGPU binding via `--smoke-test` (checks RTX 3050 / 0x10de is not woken).
  6. Clean SIGTERM exit (spawns a temporary instance if none is running).
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --bin)
            BIN="$2"
            shift 2
            ;;
        --seconds)
            SAMPLE_SECONDS="$2"
            shift 2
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

cleanup() {
    if [[ -n "${SPAWNED_PID}" ]] && kill -0 "${SPAWNED_PID}" 2>/dev/null; then
        kill -TERM "${SPAWNED_PID}" 2>/dev/null || true
        wait "${SPAWNED_PID}" 2>/dev/null || true
    fi
}
trap cleanup EXIT

fail() {
    echo "FAIL: $*" >&2
    FAILURES=$((FAILURES + 1))
}

read_cpu_ticks() {
    local p="$1"
    awk '{
        line = $0
        sub(/^.*\) /, "", line)
        split(line, f, " ")
        # After comm+"): f[1]=state ... f[12]=utime (field 14), f[13]=stime (field 15)
        print f[12] + f[13]
    }' "/proc/${p}/stat"
}

nvidia_runtime_statuses() {
    local found=0
    for vendor_file in /sys/class/drm/card*/device/vendor; do
        [[ -r "${vendor_file}" ]] || continue
        local vendor
        vendor="$(<"${vendor_file}")"
        if [[ "${vendor}" == "0x10de" ]]; then
            found=1
            local dev_dir status_file status card_name
            dev_dir="$(dirname "${vendor_file}")"
            status_file="${dev_dir}/power/runtime_status"
            card_name="$(basename "$(dirname "${dev_dir}")")"
            if [[ -r "${status_file}" ]]; then
                status="$(<"${status_file}")"
            else
                status="unknown"
            fi
            echo "${card_name}:${status}"
        fi
    done
    if [[ "${found}" -eq 0 ]]; then
        echo "none"
    fi
}

echo "=== Hyprlithic Dock Idle Verification ==="
echo "Binary: ${BIN}"
if [[ ! -x "${BIN}" ]]; then
    fail "dock binary not found or not executable: ${BIN}"
    exit 1
fi

# 1. Check AMD iGPU binding via --smoke-test and ensure RTX 3050 is not woken.
echo ""
echo "[1/5] GPU binding & RTX 3050 runtime PM check (--smoke-test)"
nv_before="$(nvidia_runtime_statuses)"
smoke_out=""
if smoke_out="$(env -u __NV_PRIME_RENDER_OFFLOAD -u __GLX_VENDOR_LIBRARY_NAME -u __VK_LAYER_NV_optimus -u VK_DRIVER_FILES -u __EGL_VENDOR_LIBRARY_FILENAMES "${BIN}" --smoke-test 2>&1)"; then
    echo "  ${smoke_out}"
    if grep -qiE "nvidia|geforce|rtx" <<<"${smoke_out}"; then
        fail "--smoke-test bound to NVIDIA GPU instead of AMD iGPU"
    elif grep -qiE "gpu=.*(amd|radeon|raphael|phoenix|rembrandt|vega|navi|mesa)" <<<"${smoke_out}"; then
        echo "  PASS: bound to integrated/AMD Mesa renderer"
    else
        echo "  WARN: could not positively identify AMD string in gpu= field"
    fi
else
    fail "--smoke-test failed: ${smoke_out}"
fi
nv_after="$(nvidia_runtime_statuses)"
echo "  NVIDIA runtime_status: before=${nv_before} after=${nv_after}"
if [[ "${nv_before}" == *":suspended"* && "${nv_after}" == *":active"* ]]; then
    fail "NVIDIA dGPU transitioned suspended -> active during --smoke-test"
elif [[ "${nv_before}" == "none" ]]; then
    echo "  INFO: no NVIDIA DRM device present"
elif [[ "${nv_before}" == *":active"* ]]; then
    echo "  INFO: NVIDIA dGPU was already active before test (not woken by dock)"
fi

# 2. Attach to existing running dock or spawn a temporary probe instance.
echo ""
echo "[2/5] Process acquisition"
if existing="$(pgrep -xo hyprlithic-dock 2>/dev/null)"; then
    PID="${existing}"
    echo "  Attached to running hyprlithic-dock PID=${PID}"
else
    env -u __NV_PRIME_RENDER_OFFLOAD -u __GLX_VENDOR_LIBRARY_NAME -u __VK_LAYER_NV_optimus -u VK_DRIVER_FILES -u __EGL_VENDOR_LIBRARY_FILENAMES \
        "${BIN}" >/dev/null 2>&1 &
    SPAWNED_PID=$!
    PID="${SPAWNED_PID}"
    echo "  Spawned temporary hyprlithic-dock PID=${PID}; waiting 1.0s to settle..."
    sleep 1.0
    if ! kill -0 "${PID}" 2>/dev/null; then
        fail "temporary hyprlithic-dock exited prematurely"
        exit 1
    fi
fi

# 3. Steady-state idle CPU delta ticks over SAMPLE_SECONDS.
echo ""
echo "[3/5] Idle CPU delta (${SAMPLE_SECONDS}s window), memory, and threads"
ticks_start="$(read_cpu_ticks "${PID}")"
sleep "${SAMPLE_SECONDS}"
if ! kill -0 "${PID}" 2>/dev/null; then
    fail "process ${PID} died during idle sampling window"
    exit 1
fi
ticks_end="$(read_cpu_ticks "${PID}")"
ticks_delta=$((ticks_end - ticks_start))
clk_tck="$(getconf CLK_TCK 2>/dev/null || echo 100)"
cpu_pct="$(awk -v d="${ticks_delta}" -v hz="${clk_tck}" -v s="${SAMPLE_SECONDS}" 'BEGIN { printf "%.2f", (d / (hz * s)) * 100.0 }')"
echo "  CPU ticks: start=${ticks_start} end=${ticks_end} delta=${ticks_delta} (${cpu_pct}% of one core, CLK_TCK=${clk_tck})"

if [[ -r "/proc/${PID}/smaps_rollup" ]]; then
    awk '/^(Rss|Pss|Pss_Anon|Private_Dirty):/ { printf "  %s %s %s\n", $1, $2, $3 }' "/proc/${PID}/smaps_rollup"
else
    fail "cannot read /proc/${PID}/smaps_rollup"
fi

if [[ -r "/proc/${PID}/status" ]]; then
    threads="$(awk '/^Threads:/ { print $2 }' "/proc/${PID}/status")"
    echo "  Threads: ${threads}"
else
    fail "cannot read /proc/${PID}/status"
fi

# 4. Wayland layer surface check.
echo ""
echo "[4/5] Wayland layer check (hyprctl layers)"
if command -v hyprctl >/dev/null 2>&1; then
    if layers_out="$(hyprctl layers 2>&1)"; then
        if grep -q "hyprlithic-dock" <<<"${layers_out}"; then
            echo "  PASS: hyprlithic-dock layer surface registered"
            grep -n -C 1 "hyprlithic-dock" <<<"${layers_out}" | sed 's/^/  /'
        else
            fail "hyprlithic-dock not found in hyprctl layers output"
        fi
    else
        echo "  INFO: hyprctl layers unavailable (no active Hyprland session?)"
    fi
else
    echo "  INFO: hyprctl not installed"
fi

# 5. Clean SIGTERM exit verification.
echo ""
echo "[5/5] Clean SIGTERM exit check"
if [[ -n "${SPAWNED_PID}" ]]; then
    kill -TERM "${SPAWNED_PID}"
    set +e
    wait "${SPAWNED_PID}"
    rc=$?
    set -e
    SPAWNED_PID=""
    if [[ "${rc}" -eq 0 || "${rc}" -eq 143 ]]; then
        echo "  PASS: clean SIGTERM exit (code=${rc})"
    else
        fail "unexpected exit code after SIGTERM: ${rc}"
    fi
else
    echo "  SKIP: attached to live process PID=${PID}; stop it first to test SIGTERM exit"
fi

echo ""
if [[ "${FAILURES}" -gt 0 ]]; then
    echo "RESULT: FAILED (${FAILURES} check(s) failed)" >&2
    exit 1
fi
echo "RESULT: PASS"
