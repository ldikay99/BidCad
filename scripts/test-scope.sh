#!/usr/bin/env bash
# Scoped tests for ONE crate / package / spec — what specialist agents run (never the full gate).
#
# Usage:
#   bash scripts/test-scope.sh rust <crate> [filter]   # nextest for one crate (+ clippy + fmt for that crate)
#   bash scripts/test-scope.sh wasm <crate>            # cargo check of one crate for wasm32-unknown-unknown
#   bash scripts/test-scope.sh ts <package> [file]     # biome + typecheck + vitest for one pnpm package
#   bash scripts/test-scope.sh e2e <spec> [--project chromium]
#   bash scripts/test-scope.sh scripts                 # shellcheck + --help smoke test of scripts/
#   bash scripts/test-scope.sh docs                    # markdown link sanity for docs/
# Env: CARGO_TARGET_DIR defaults to $HOME/.cache/bidcad/targets/${BIDCAD_TASK:-scope}
set -Eeuo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
# shellcheck disable=SC1091
[[ -f "$HOME/.cargo/env" ]] && source "$HOME/.cargo/env"
export PATH="$HOME/.local/bin:$PATH"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/.cache/bidcad/targets/${BIDCAD_TASK:-scope}}"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
# REGLAS R-35: never take over the machine — lowest CPU/IO priority for everything below.
renice -n 19 -p $$ >/dev/null 2>&1 || true; ionice -c 3 -p $$ >/dev/null 2>&1 || true

usage() { sed -n '2,11p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; }
step() { printf '\n\033[1m▶ %s\033[0m\n' "$*"; }

kind="${1:-}"; shift || true
case "$kind" in
  rust)
    crate="${1:?crate name required (e.g. bidcad-engine)}"; filter="${2:-}"
    step "fmt ($crate)";    cargo fmt -p "$crate" -- --check
    step "clippy ($crate)"; cargo clippy -p "$crate" --all-targets -- -D warnings
    step "nextest ($crate${filter:+, filter: $filter})"
    if [[ -n "$filter" ]]; then cargo nextest run -p "$crate" --test-threads 2 "$filter"; else cargo nextest run -p "$crate" --test-threads 2; fi
    ;;
  wasm)
    crate="${1:?crate name required}"
    step "wasm32 check ($crate)"; cargo check -p "$crate" --target wasm32-unknown-unknown
    ;;
  ts)
    pkg="${1:?package name required (e.g. web, engine-client)}"; file="${2:-}"
    dir="$(pnpm -r ls --depth -1 --json 2>/dev/null | python3 -I -c 'import json,sys; [print(p["path"]) for p in json.load(sys.stdin) if p.get("name","").split("/")[-1]==sys.argv[1]]' "$pkg" | head -1)"
    [[ -n "$dir" ]] || { echo "package not found: $pkg" >&2; exit 2; }
    step "biome ($pkg)";     pnpm exec biome check "$dir"
    step "typecheck ($pkg)"; pnpm --dir "$dir" --if-present run typecheck
    step "vitest ($pkg${file:+, $file})"
    if [[ -n "$file" ]]; then pnpm --dir "$dir" exec vitest run "$file"; else pnpm --dir "$dir" --if-present run test; fi
    ;;
  e2e)
    spec="${1:?spec path required}"; shift || true
    step "playwright ($spec)"
    pnpm --filter e2e exec playwright test --workers 1 "$spec" "$@"
    echo "Reminder: delete e2e/test-results and e2e/playwright-report after reading them."
    ;;
  scripts)
    if command -v shellcheck >/dev/null; then step "shellcheck"; shellcheck scripts/*.sh
    else echo "shellcheck not installed — install it (apt: shellcheck) or via 'uv tool install shellcheck-py'"; fi
    for s in scripts/*.sh; do step "--help $s"; bash "$s" --help >/dev/null; done
    ;;
  docs)
    step "markdown relative links"
    python3 -I - <<'PY'
import pathlib, re, sys
bad = 0
for md in [p for p in pathlib.Path(".").rglob("*.md") if not any(x in p.parts for x in ("node_modules", ".git", "target"))]:
    for link in re.findall(r"\]\(([^)#\s]+)", md.read_text(encoding="utf-8", errors="replace")):
        if "://" in link or link.startswith("mailto:"):
            continue
        if not (md.parent / link).exists():
            print(f"{md}: broken link -> {link}"); bad += 1
sys.exit(1 if bad else 0)
PY
    ;;
  -h|--help|"") usage ;;
  *) echo "unknown kind: $kind" >&2; usage; exit 2 ;;
esac
