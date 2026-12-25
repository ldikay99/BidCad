#!/usr/bin/env bash
# BidCad full quality gate (plan.md §7.1). ORCHESTRATOR ONLY — specialist agents use scripts/test-scope.sh.
# Stages run in order and stop at the first failure. Stages whose project parts do not exist yet print
# "SKIP (not present yet)"; nothing passes silently.
#
# Usage: bash scripts/gate.sh [--from <stage>] [--only <stage>] [--no-e2e] [--browsers chromium|all] [--full] [--help]
# Stages: fmt clippy test wasm xtask supply ts build e2e cleanup
# E2E runs Chromium by default; --browsers all (or BIDCAD_GATE_BROWSERS=all) adds Firefox and WebKit (REGLAS D-17).
# fmt/clippy/nextest are skipped when no Rust input changed since the last green gate; --full forces them.
set -Eeuo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

usage() { sed -n '2,9p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; }

FROM="" ONLY="" NO_E2E=0 FULL=0 BROWSERS="${BIDCAD_GATE_BROWSERS:-chromium}"
while [[ $# -gt 0 ]]; do
  case "$1" in
    --from) FROM="${2:?}"; shift 2 ;;
    --only) ONLY="${2:?}"; shift 2 ;;
    --no-e2e) NO_E2E=1; shift ;;
    --browsers) BROWSERS="${2:?}"; shift 2 ;;
    --full) FULL=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "unknown argument: $1" >&2; usage; exit 2 ;;
  esac
done

# shellcheck disable=SC1091
[[ -f "$HOME/.cargo/env" ]] && source "$HOME/.cargo/env"
export PATH="$HOME/.local/bin:$PATH"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/.cache/bidcad/targets/gate}"
export CARGO_TERM_COLOR=always
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
# REGLAS R-35: never take over the machine — lowest CPU/IO priority for everything below.
renice -n 19 -p $$ >/dev/null 2>&1 || true; ionice -c 3 -p $$ >/dev/null 2>&1 || true
LOG_DIR="$HOME/.cache/bidcad/logs"
mkdir -p "$LOG_DIR" "$CARGO_TARGET_DIR"
LOG="$LOG_DIR/gate-$(date '+%Y%m%d-%H%M%S').log"

STAGES=(fmt clippy test wasm xtask supply ts build e2e cleanup)
started=0; [[ -z "$FROM" ]] && started=1
declare -a SUMMARY=()

has_rust()   { [[ -f Cargo.toml ]] && grep -q '^members' Cargo.toml && compgen -G "crates/*/Cargo.toml" >/dev/null; }
has_xtask()  { [[ -f xtask/Cargo.toml ]]; }
has_wasm()   { [[ -f crates/wasm/Cargo.toml ]]; }
has_ts()     { [[ -f package.json && -f pnpm-workspace.yaml ]]; }
has_web()    { [[ -f apps/web/package.json ]]; }
has_e2e()    { [[ -f e2e/playwright.config.ts ]]; }
xtask_has()  { has_xtask && grep -rq "\"$1\"" xtask/src 2>/dev/null; }

run() { # run <label> <cmd...>
  local label="$1"; shift
  printf '\n\033[1m▶ %s\033[0m\n$ %s\n' "$label" "$*" | tee -a "$LOG"
  if "$@" 2>&1 | tee -a "$LOG"; then return 0; else
    printf '\n\033[31m✗ GATE FAILED at: %s\033[0m (log: %s)\n' "$label" "$LOG"; exit 1; fi
}
# Last green gate: "<sha> <browsers>". Rust stages are skipped when no Rust input changed since that commit.
LAST_GREEN_FILE="$HOME/.cache/bidcad/gate-last-green"
RUST_INPUTS=(crates xtask Cargo.toml Cargo.lock deny.toml rust-toolchain.toml .cargo)
rust_unchanged() {
  [[ $FULL -eq 0 && -f "$LAST_GREEN_FILE" ]] || return 1
  local sha; sha="$(awk '{print $1}' "$LAST_GREEN_FILE")"
  git cat-file -e "$sha^{commit}" 2>/dev/null || return 1
  git diff --quiet "$sha" -- "${RUST_INPUTS[@]}" 2>/dev/null
}
skip_unchanged() { printf '\n\033[33m○ SKIP %s (no Rust change since green %s)\033[0m\n' "$1" "$(cut -c1-9 "$LAST_GREEN_FILE")" | tee -a "$LOG"; SUMMARY+=("SKIP  $1 (unchanged since last green)"); }
skip() { printf '\n\033[33m○ SKIP %s (not present yet)\033[0m\n' "$1" | tee -a "$LOG"; SUMMARY+=("SKIP  $1"); }
ok()   { SUMMARY+=("PASS  $1"); }

stage_fmt() {
  if has_rust && rust_unchanged; then skip_unchanged fmt; return; fi
  if has_rust; then run "cargo fmt" cargo fmt --all -- --check; ok fmt; else skip "fmt (no Rust workspace)"; fi
}
stage_clippy() {
  if has_rust && rust_unchanged; then skip_unchanged clippy; return; fi
  if has_rust; then run "cargo clippy" cargo clippy --workspace --all-targets --locked -- -D warnings; ok clippy
  else skip "clippy (no Rust workspace)"; fi
}
stage_test() {
  if has_rust && rust_unchanged; then skip_unchanged test; return; fi
  if has_rust; then run "cargo nextest" cargo nextest run --workspace --locked --no-fail-fast --test-threads 2; ok test
  else skip "test (no Rust workspace)"; fi
}
stage_wasm() {
  if has_rust && xtask_has wasm; then run "xtask wasm" cargo xtask wasm --check; ok wasm
  elif has_wasm; then run "wasm32 check" cargo check -p bidcad-wasm --target wasm32-unknown-unknown --locked; ok wasm
  else skip "wasm (no wasm crate / xtask wasm)"; fi
}
stage_xtask() {
  if ! has_xtask; then skip "xtask checks (no xtask)"; return; fi
  local t
  for t in layers assets branding deny-wasm; do
    if xtask_has "$t"; then run "xtask $t" cargo xtask "$t"; else skip "xtask $t"; fi
  done
  if xtask_has types; then run "xtask types --check" cargo xtask types --check; else skip "xtask types"; fi
  SUMMARY+=("DONE  xtask (see individual lines)")
}
stage_supply() {
  local any=0
  if has_rust; then any=1
    if [[ -f deny.toml ]]; then run "cargo deny" cargo deny check; else skip "cargo deny (no deny.toml)"; fi
    run "cargo audit" cargo audit
    run "cargo machete" cargo machete
  else skip "rust supply chain (no Rust workspace)"; fi
  if has_ts; then any=1; run "pnpm audit" pnpm audit --prod --audit-level low; else skip "pnpm audit (no pnpm workspace)"; fi
  if [[ $any -eq 1 ]]; then ok supply; fi
}
stage_ts() {
  if ! has_ts; then skip "ts (no pnpm workspace)"; return; fi
  run "pnpm install" pnpm install --frozen-lockfile
  if [[ -f packages/engine-client/package.json ]] && xtask_has wasm; then
    run "engine wasm (dev build for client tests)" cargo xtask wasm --dev
  fi
  run "biome ci" pnpm exec biome ci .
  run "diagrams of the documents" node scripts/check-diagrams.mjs
  run "diagrams check, its own tests" node --test scripts/check-diagrams.test.mjs
  run "typecheck" pnpm -r --if-present typecheck
  if [[ -f e2e/perf/tsconfig.json ]]; then run "perf suite typecheck" pnpm exec tsc --noEmit -p e2e/perf; fi
  run "vitest" pnpm -r --if-present test
  ok ts
}
stage_build() {
  if ! has_web; then skip "build (no apps/web)"; return; fi
  run "workbench lib build" pnpm --filter @bidcad/workbench build
  # The three-browser run (D-17) ships and tests the release engine so its size budgets are judged too; the
  # everyday run keeps the dev engine from stage ts, and the wasm size rows report SKIP-DEV.
  if [[ "$BROWSERS" == "all" ]] && xtask_has wasm; then run "engine wasm (release)" cargo xtask wasm; fi
  run "web build" pnpm --filter web build
  if [[ -f perf/sizes.ts ]]; then run "size budgets" node perf/sizes.ts --quiet; else skip "size budgets (no perf/sizes.ts)"; fi
  ok build
}
E2E_PROJECTS=()
case "$BROWSERS" in
  all) ;;
  chromium) E2E_PROJECTS=(--project chromium) ;;
  *) echo "unknown --browsers value: $BROWSERS (chromium|all)" >&2; exit 2 ;;
esac
stage_e2e() {
  if [[ $NO_E2E -eq 1 ]]; then skip "e2e (--no-e2e requested)"; return; fi
  if has_e2e; then # Hard backstop: a browser that never closes must fail the gate, not hang it (seen once in WebKit teardown).
    run "playwright" timeout --kill-after=60s "${BIDCAD_E2E_TIMEOUT:-150m}" pnpm --filter e2e exec playwright test --workers 1 "${E2E_PROJECTS[@]}"; ok "e2e ($BROWSERS)"; else skip "e2e (no e2e/playwright.config.ts)"; fi
}
stage_cleanup() { run "cleanup --gate" bash "$ROOT/scripts/cleanup.sh" --gate; ok cleanup; }

echo "BidCad gate — $(date '+%Y-%m-%d %H:%M %Z') — log: $LOG" | tee "$LOG"
for s in "${STAGES[@]}"; do
  [[ -n "$FROM" && "$s" == "$FROM" ]] && started=1
  [[ $started -eq 1 ]] || continue
  [[ -n "$ONLY" && "$s" != "$ONLY" ]] && continue
  "stage_$s"
done

printf '\n\033[1mGate summary\033[0m\n' | tee -a "$LOG"
printf '  %s\n' "${SUMMARY[@]}" | tee -a "$LOG"
printf '\n\033[32m✓ GATE GREEN\033[0m\n' | tee -a "$LOG"
# Remember this commit as green only for a whole run on a clean tree (a partial run proves less).
if [[ -z "$FROM" && -z "$ONLY" && -z "$(git status --porcelain)" ]]; then
  mkdir -p "$(dirname "$LAST_GREEN_FILE")"; echo "$(git rev-parse HEAD) $BROWSERS" > "$LAST_GREEN_FILE"
fi
