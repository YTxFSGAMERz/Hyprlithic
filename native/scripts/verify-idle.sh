#!/usr/bin/env bash
set -euo pipefail

PROC_NAME="hyprlithic-shell"
SAMPLE_SEC=5

usage() {
  cat <<'USAGE'
Usage: ./native/scripts/verify-idle.sh [OPTIONS]

Measures idle CPU ticks, PSS/RSS memory, and DRM power_state (confirming AMD iGPU
usage and RTX 3050 state) for hyprlithic-shell. Read-only; never modifies system state.

Options:
  -p, --process NAME   Target process name (default: hyprlithic-shell).
  -s, --seconds SEC    Sampling window in seconds for idle CPU ticks (default: 5).
  -h, --help           Show this help message.
USAGE
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    -p|--process)
      if [[ $# -lt 2 ]]; then
        printf 'Error: %s requires an argument.\n' "$1" >&2
        exit 2
      fi
      PROC_NAME="$2"
      shift
      ;;
    -s|--seconds)
      if [[ $# -lt 2 ]]; then
        printf 'Error: %s requires an argument.\n' "$1" >&2
        exit 2
      fi
      SAMPLE_SEC="$2"
      shift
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

if ! [[ "$SAMPLE_SEC" =~ ^[0-9]+([.][0-9]+)?$ ]]; then
  printf 'Error: --seconds must be a positive number, got: %s\n' "$SAMPLE_SEC" >&2
  exit 2
fi

read_cpu_ticks() {
  local pid="$1"
  awk '{
    close_paren = index($0, ")")
    rest = substr($0, close_paren + 2)
    split(rest, f, " ")
    # f[12]=utime, f[13]=stime after ") "
    print f[12] + f[13]
  }' "/proc/$pid/stat" 2>/dev/null || echo "0"
}

printf '=== DRM GPU power_state ===\n'
amd_card=""
nv_card=""
for card in /sys/class/drm/card[0-9]; do
  [[ -e "$card/device" ]] || continue
  card_name="$(basename "$card")"
  vendor="$(cat "$card/device/vendor" 2>/dev/null || echo "unknown")"
  device="$(cat "$card/device/device" 2>/dev/null || echo "unknown")"
  pstate="$(cat "$card/device/power_state" 2>/dev/null || echo "unknown")"
  rstatus="$(cat "$card/device/power/runtime_status" 2>/dev/null || echo "unknown")"
  driver="unknown"
  if [[ -L "$card/device/driver" ]]; then
    driver="$(basename "$(readlink -f "$card/device/driver")")"
  fi
  printf '  %s: driver=%s vendor=%s device=%s power_state=%s runtime_status=%s\n' \
    "$card_name" "$driver" "$vendor" "$device" "$pstate" "$rstatus"
  if [[ "$vendor" == "0x1002" || "$driver" == "amdgpu" ]]; then
    amd_card="$card_name"
  elif [[ "$vendor" == "0x10de" || "$driver" == "nvidia" ]]; then
    nv_card="$card_name"
  fi
done

if [[ -n "$amd_card" ]]; then
  printf '  AMD iGPU detected: %s\n' "$amd_card"
else
  printf '  AMD iGPU: not detected in /sys/class/drm/card[0-9]\n'
fi
if [[ -n "$nv_card" ]]; then
  nv_state="$(cat "/sys/class/drm/$nv_card/device/power_state" 2>/dev/null || echo "unknown")"
  printf '  NVIDIA dGPU (RTX 3050) detected: %s (power_state=%s)\n' "$nv_card" "$nv_state"
else
  printf '  NVIDIA dGPU: not detected in /sys/class/drm/card[0-9]\n'
fi

printf '\n=== Process check (%s) ===\n' "$PROC_NAME"
pid="$(pgrep -f "(^|/)${PROC_NAME}([[:space:]]|$)" | head -n 1 || true)"
if [[ -z "$pid" ]]; then
  printf '  Process "%s" is not currently running.\n' "$PROC_NAME"
  exit 0
fi

clk_tck="$(getconf CLK_TCK 2>/dev/null || echo 100)"
t0="$(read_cpu_ticks "$pid")"
sleep "$SAMPLE_SEC"
if [[ ! -d "/proc/$pid" ]]; then
  printf '  Process %s (pid %s) exited during sampling.\n' "$PROC_NAME" "$pid"
  exit 1
fi
t1="$(read_cpu_ticks "$pid")"
dt=$((t1 - t0))
cpu_pct="$(awk -v dt="$dt" -v hz="$clk_tck" -v s="$SAMPLE_SEC" 'BEGIN { if (s > 0 && hz > 0) printf "%.2f", (dt / hz) / s * 100; else print "0.00" }')"

rss_kb="$(awk '/^VmRSS:/ { print $2 }' "/proc/$pid/status" 2>/dev/null || echo "unknown")"
pss_kb="unavailable"
if [[ -r "/proc/$pid/smaps_rollup" ]]; then
  pss_kb="$(awk '/^Pss:/ { print $2 }' "/proc/$pid/smaps_rollup" 2>/dev/null || echo "unavailable")"
fi

printf '  PID: %s\n' "$pid"
printf '  Idle CPU ticks over %ss: %d (CLK_TCK=%s, avg=%s%%)\n' "$SAMPLE_SEC" "$dt" "$clk_tck" "$cpu_pct"
printf '  RSS: %s kB\n' "$rss_kb"
printf '  PSS: %s kB\n' "$pss_kb"

printf '\n=== Open DRM devices for PID %s ===\n' "$pid"
found_drm=0
if [[ -r "/proc/$pid/fd" ]]; then
  for fd in "/proc/$pid/fd"/*; do
    target="$(readlink "$fd" 2>/dev/null || true)"
    case "$target" in
      /dev/dri/*|/dev/nvidia*)
        printf '  %s\n' "$target"
        found_drm=1
        ;;
    esac
  done
  if [[ "$found_drm" -eq 0 ]]; then
    printf '  (no /dev/dri or /dev/nvidia descriptors open)\n'
  fi
else
  printf '  (cannot read /proc/%s/fd)\n' "$pid"
fi
