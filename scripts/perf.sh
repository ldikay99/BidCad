#!/usr/bin/env bash
# BidCad performance suite (REGLAS R-42, docs/performance.md). Builds the production bundle with the release
# engine, checks the deterministic size budgets, then — only on a quiet machine — measures the runtime budgets
# (Playwright on the production build, criterion on the engine hot paths) and judges every metric in
# perf/budgets.json as PASS, FAIL or SKIP-LOADED.
#
# Usage: bash scripts/perf.sh [options]
#   --no-build        use the existing apps/web/dist and engine wasm (no cargo xtask wasm / web build)
#   --sizes-only      only the size budgets (what the gate runs)
#   --no-e2e          skip the Playwright measurements
#   --no-bench        skip the criterion benchmarks
#   --wait <minutes>  wait at most this long for the load average to drop below the limit (default 20)
#   --record          store the measured values as the new baselines in perf/budgets.json (budgets unchanged)
#   --keep            keep the scratch directory (results, criterion output) for inspection
#   -h, --help        this help
# Exit code: 0 when nothing failed (SKIP-LOADED is not a failure), 1 when a budget failed, 2 on usage errors.
set -Eeuo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

usage() { sed -n '2,16p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; }

BUILD=1 SIZES_ONLY=0 E2E=1 BENCH=1 WAIT_MIN=20 RECORD=0 KEEP=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --no-build) BUILD=0; shift ;;
    --sizes-only) SIZES_ONLY=1; shift ;;
    --no-e2e) E2E=0; shift ;;
    --no-bench) BENCH=0; shift ;;
    --wait) WAIT_MIN="${2:?--wait needs minutes}"; shift 2 ;;
    --record) RECORD=1; shift ;;
    --keep) KEEP=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "unknown argument: $1" >&2; usage; exit 2 ;;
  esac
done
[[ "$WAIT_MIN" =~ ^[0-9]+$ ]] || { echo "--wait needs whole minutes" >&2; exit 2; }

# shellcheck disable=SC1091
[[ -f "$HOME/.cargo/env" ]] && source "$HOME/.cargo/env"
export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/.cache/bidcad/targets/perf}"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
export CARGO_INCREMENTAL=0
# Ports of the perf preview server (outside the gate's 47311/47313).
export BIDCAD_PREVIEW_PORT="${BIDCAD_PREVIEW_PORT:-47318}"
# REGLAS R-35: builds never take over the machine. The measurements themselves run at normal priority
# (renicing them would measure the scheduler, not BidCad); they only start on a quiet machine.
LOW=(nice -n 19 ionice -c3)

WORK="$HOME/.cache/bidcad/work/perf-$$"
RESULTS="$WORK/results"
mkdir -p "$RESULTS"
cleanup() {
  local code=$?
  # Playwright stops its preview server itself; remove what this run wrote.
  rm -rf "$ROOT/e2e/perf/test-results"
  if [[ $KEEP -eq 1 ]]; then echo "kept: $WORK"; else rm -rf "$WORK"; fi
  exit "$code"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

step() { printf '\n\033[1m== %s\033[0m\n' "$*"; }
max_load() { node -e 'process.stdout.write(String(JSON.parse(require("fs").readFileSync("perf/budgets.json","utf8")).maxLoad))'; }
load1() { awk '{print $1}' /proc/loadavg; }
quiet() { awk -v l="$(load1)" -v m="$1" 'BEGIN { exit !(l < m) }'; }

# Waits (bounded) for the one-minute load average to drop below the budget file's limit.
wait_quiet() {
  local limit deadline
  limit="$(max_load)"
  deadline=$(( $(date +%s) + WAIT_MIN * 60 ))
  while ! quiet "$limit"; do
    if (( $(date +%s) >= deadline )); then
      echo "load $(load1) >= $limit after waiting ${WAIT_MIN} min: timings are SKIP-LOADED"
      return 1
    fi
    echo "load $(load1) >= $limit: waiting for a quiet machine ($(( (deadline - $(date +%s)) / 60 )) min left)"
    sleep 30
  done
  echo "load $(load1) < $limit: measuring"
}

FAILED=0

if [[ $BUILD -eq 1 ]]; then
  step "build: release engine (cargo xtask wasm) and production bundle"
  "${LOW[@]}" cargo xtask wasm
  "${LOW[@]}" pnpm --filter web build
fi

step "size budgets (deterministic)"
SIZE_ARGS=(--quiet)
[[ $RECORD -eq 1 ]] && SIZE_ARGS+=(--record)
node perf/sizes.ts "${SIZE_ARGS[@]}" || FAILED=1
[[ $SIZES_ONLY -eq 1 ]] && exit "$FAILED"

if [[ $BENCH -eq 1 ]]; then
  step "build: engine benchmarks"
  "${LOW[@]}" cargo bench -p bidcad-engine --bench hot_paths --locked --no-run
  "${LOW[@]}" cargo bench -p bidcad-render-gpu --bench scene --locked --no-run
fi

LOADED=0
step "load check (limit $(max_load), waiting at most ${WAIT_MIN} min)"
wait_quiet || LOADED=1

if [[ $LOADED -eq 0 && $E2E -eq 1 ]]; then
  step "runtime measurements: production build in Chromium (e2e/perf)"
  BIDCAD_PERF_OUT="$RESULTS" pnpm --filter e2e exec playwright test -c perf/perf.config.ts --workers 1 || {
    echo "the perf specs failed (see above): missing metrics fail below"
  }
fi

CRIT_ARGS=()
if [[ $LOADED -eq 0 && $BENCH -eq 1 ]]; then
  step "engine hot paths (criterion)"
  export CRITERION_HOME="$WORK/criterion"
  # The browser run just raised the load: wait for quiet again (bounded by --wait) before timing.
  BENCH_QUIET=1
  quiet "$(max_load)" || wait_quiet || BENCH_QUIET=0
  BIDCAD_BENCH_LOAD="$(load1)"
  export BIDCAD_BENCH_LOAD
  if [[ $BENCH_QUIET -eq 1 ]]; then
    cargo bench -p bidcad-engine --bench hot_paths --locked -- --noplot
    # The renderer's frame work (bench.scene_* rows), on one thread as the engine worker runs it.
    RAYON_NUM_THREADS=1 cargo bench -p bidcad-render-gpu --bench scene --locked -- --noplot
  else
    echo "load $BIDCAD_BENCH_LOAD: benchmarks SKIP-LOADED"
  fi
  CRIT_ARGS=(--criterion "$CRITERION_HOME")
fi

step "runtime budgets"
SKIP=()
[[ $E2E -eq 0 ]] && SKIP+=("startup." "open." "memory." "zoom." "pan." "cmd." "layer." "ui.")
[[ $BENCH -eq 0 ]] && SKIP+=("bench.")
COMPARE=(--results "$RESULTS" "${CRIT_ARGS[@]}")
[[ ${#SKIP[@]} -gt 0 ]] && COMPARE+=(--skip "$(IFS=,; echo "${SKIP[*]}")")
[[ $LOADED -eq 1 ]] && COMPARE+=(--loaded)
[[ $RECORD -eq 1 && $LOADED -eq 0 ]] && COMPARE+=(--record)
node perf/compare.ts "${COMPARE[@]}" || FAILED=1

if [[ $FAILED -eq 1 ]]; then printf '\n\033[31mPERF: FAIL\033[0m\n'; else printf '\n\033[32mPERF: PASS\033[0m\n'; fi
exit "$FAILED"
