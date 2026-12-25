---
name: quality-gate
description: Use whenever you must verify, test, merge or report on BidCad work — to know which command to run (scripts/test-scope.sh for specialist agents, scripts/gate.sh for the orchestrator only), how to interpret a failed gate stage, and what the gate-green / gate-red procedure is.
---

# BidCad quality gate

Authoritative source: `plan.md` §7 and §8.2. `REGLAS.md` overrides. The gate is the single definition of "done".

## 1. Who runs what (hard rules)

| Role | Allowed | Forbidden |
|---|---|---|
| Specialist agent (any `*-engineer`, `test-engineer`, `ui-designer`, …) | `scripts/test-scope.sh …` for what it touched; `cargo fmt`, `cargo clippy -p <crate>`, `pnpm biome check <paths>`, `pnpm --filter <pkg> typecheck` on its own files | **`scripts/gate.sh` in any form**, `cargo test/nextest --workspace`, `pnpm -r test`, `pnpm e2e` for the full suite, `cargo deny/audit/machete` workspace-wide, merging into `main` |
| Orchestrator (main session) | everything, including `scripts/gate.sh` | running the gate while any agent is modifying the main working tree; merging two branches at once |

Reasons: the gate saturates the 16 GB machine (cargo + wasm + browsers); parallel agents use private `CARGO_TARGET_DIR`s and worktrees, and a full gate in the middle of that swaps or races. A specialist that "just wants to be sure" and runs the gate is a protocol violation — report instead and let the orchestrator decide.

If a failure shows up that you cannot attribute to your own change using scoped tests, report it with the exact command and output; do not widen the scope yourself.

## 2. Scoped tests: `scripts/test-scope.sh`

```
scripts/test-scope.sh rust <crate> [filter]   # fmt check, clippy -D warnings, nextest of one crate
scripts/test-scope.sh wasm <crate>            # cargo check of one crate for wasm32
scripts/test-scope.sh ts <package> [file]     # biome, typecheck, vitest of one pnpm package
scripts/test-scope.sh e2e <spec> [--project chromium]
scripts/test-scope.sh scripts | docs          # shellcheck of scripts/ | relative links of Markdown
```
- `ts`: browser tests need `cargo xtask wasm --dev` first. `e2e`: **without `--project` all three browsers run**, and no results are deleted (see `playwright-e2e`).
- Defaults: own `CARGO_TARGET_DIR`, `CARGO_BUILD_JOBS` 2, 2 nextest threads, low priority. No `--locked`, no way to skip the lint.
- Database tests: `scripts/test-db.sh run bash scripts/test-scope.sh rust bidcad-server-core`. Without a database they pass as `NOT TESTED`, as card tests pass without a card: read the output.

**Every run** has an end (`timeout 600` or less) and one that hangs is a finding. Heavy commands go through the shared slots: `scripts/heavy.sh timeout 600 bash scripts/test-scope.sh rust bidcad-engine trim`. Tests press a key once, never inside `waitFor` (a retry presses it again).

Which scope to run: touched `crates/geom` → `rust bidcad-geom` **and** every direct dependent crate whose behaviour you changed (`rust bidcad-engine <filter>`); touched `packages/protocol` types → regenerate (`cargo xtask types`) then `ts engine-client`; touched `apps/web/src/...` → `ts web <file>`; touched UI flow → also its specs, one by one, naming in the report which others could be affected. The whole suite is the orchestrator's (R-44). A bug fix is incomplete without a regression test that fails before the fix.

## 3. The full gate: `scripts/gate.sh` (orchestrator only)

Preconditions: clean working tree on the merge candidate, no agent writing to the main tree, no leftover processes (`scripts/cleanup.sh --check`). Runs the stages **in this order and stops at the first failure**. Stages whose project parts do not exist yet print `SKIP (not present yet)` — never a silent pass; a SKIP for something that does exist is a gate bug, fix the script. Options: `--from`, `--only <stage>`, `--no-e2e`, `--browsers chromium|all` (default `chromium`, D-17), `--full`.

| # | Stage | Command(s) |
|---|---|---|
| 1 | `fmt` | `cargo fmt --all -- --check` |
| 2 | `clippy` | `cargo clippy --workspace --all-targets --locked -- -D warnings` |
| 3 | `test` | `cargo nextest run --workspace --locked --no-fail-fast --test-threads 2` |
| 4 | `wasm` | `cargo xtask wasm --check` |
| 5 | `xtask` | `cargo xtask layers` · `assets` · `branding` · `deny-wasm` · `types --check` |
| 6 | `supply` | `cargo deny check` · `cargo audit` · `cargo machete` · `pnpm audit --prod --audit-level low` |
| 7 | `ts` | `pnpm install --frozen-lockfile` · `cargo xtask wasm --dev` · `biome ci .` · diagrams of the documents (`node scripts/check-diagrams.mjs` and its own tests) · `pnpm -r typecheck` · types of the perf suite · `pnpm -r test` |
| 8 | `build` | workbench library · `pnpm --filter web build` · size budgets (`node perf/sizes.ts`); with `--browsers all` the release engine first |
| 9 | `e2e` | `playwright test --workers 1`, under a 150 minute limit (`BIDCAD_E2E_TIMEOUT`) |
| 10 | `cleanup` | `scripts/cleanup.sh --gate` |

Stages 1 to 3 are skipped when no Rust input changed since the last green gate (`--full` forces them). A failure prints `✗ GATE FAILED at: <step>`; the log is `$HOME/.cache/bidcad/logs/gate-<time>.log`.

## 4. Reading failures and usual fixes, stage by stage

**1 `cargo fmt`** — the diff is printed. Fix: `cargo fmt --all` (per crate: `cargo fmt -p <crate>`). Never hand-align; edit `rustfmt.toml` only through the orchestrator. Common cause: generated code (ts-rs) committed unformatted — format the generator output.

**2 `clippy -D warnings`** — every warning is an error. Read the lint name (`clippy::unwrap_used`, `needless_borrow`, `too_many_arguments`). Fix the code; `#[allow]` only with a one-line justification comment and only for stylistic lints (never for `unwrap_used`, `expect_used`, `panic`, `indexing_slicing` in production code; use `get()`, `?`, `let … else`). Tests may use crate-level `#![allow(clippy::unwrap_used)]` in `tests/` and `#[cfg(test)]` modules. Warnings in `--all-targets` include benches/examples.

**3 `cargo nextest`** — find the first `FAIL` and its captured stdout; flaky = bug (reproduce with `--retries 0 -j1`, fix the race/time dependency; never add retries). Proptest failures print a seed and persist a regression file under `proptest-regressions/` — commit it. Timeouts usually mean unbounded loops on hostile input: fix the algorithm.

**4 wasm** — `cargo check --target wasm32-unknown-unknown` errors mean a native-only dependency leaked into a wasm-safe crate (`std::fs`, `std::time::SystemTime::now`, `rayon`, `memmap`, `std::thread`, `wgpu` native features). Fix with `cfg(target_arch = "wasm32")` gates or by moving the code up a layer (`io` host hooks). `cargo xtask wasm` failures: wrong `wasm-bindgen` CLI version (must equal the crate version in `Cargo.lock`), missing `wasm-opt` (binaryen 133), size over budget (check `wasm_opt -Oz` flags, feature flags, `lto`, `opt-level`).

**5 repo rules**
- `layers` — "crate X (Lk) depends on Y (Lm)": violates §4.1. Move the code or extract an interface downward; never edit the layer map to make it pass.
- `assets` — a non-code asset (icon, font, pattern, image) is missing from `docs/assets.md` or has no licence. Add it with provenance (original / OFL / CC0) or remove it.
- `branding` — a forbidden third-party name/URL/identifier was found; the output lists `file:line`. Rename or delete it; also check test fixtures, i18n JSON and comments. The licences of libraries are mentioned only on the small page made for it (R-74, P15.18), nowhere else.
- `types --check` — generated TS in `packages/protocol` is stale: run `cargo xtask types`, review, commit. Never hand-edit generated files.

**6 supply chain**
- `cargo deny check` — licence not in allow-list, banned crate, duplicate versions, or unknown registry/git source. Prefer another crate; allow-list changes need orchestrator approval (`dependency-manager`).
- `cargo audit` — RUSTSEC advisory: upgrade the crate (`cargo update -p`), or replace it. An `ignore` entry needs a dated justification in `deny.toml`/`audit.toml` approved by the owner.
- `cargo machete` — unused dependency: remove it from `Cargo.toml` (or add `[package.metadata.cargo-machete] ignored = [...]` with a reason for proc-macro-only uses).

**7 TypeScript**
- `pnpm install --frozen-lockfile` fails → lockfile out of date: run `pnpm install`, commit `pnpm-lock.yaml`.
- `biome ci` — formatting/lint/import-order errors; run `pnpm biome check --write <paths>`; real lint errors (`noExplicitAny`, `noConsole`, hooks rules) need code changes. No `biome-ignore` without a reason.
- `typecheck` (TS 7 strict, `noUncheckedIndexedAccess`, `exactOptionalPropertyTypes`) — fix types; never `any`/`@ts-ignore`. After protocol changes regenerate types first.
- `vitest` — read the failing test; browser-mode failures need the Playwright Chromium installed (orchestrator's P0.1); stale mocks after a protocol change are the usual cause.
- `pnpm audit --prod` — upgrade/override the vulnerable dependency; dev-only advisories are listed but don't fail.

**8 build + budget** — `pnpm --filter web build` fails on TS/Rolldown errors; `node perf/sizes.ts` fails when a size limit of `perf/budgets.json` is exceeded (engine sizes show `SKIP-DEV` with the dev engine). Find the cause with the build's chunk report: a heavy import moved into the main chunk, a duplicated dependency, a forbidden library. Fix by lazy-loading or removing; never raise a budget in the change that exceeds it.

**9 Playwright E2E** — read the first failing test's error + trace summary (`pnpm exec playwright show-trace` only if needed, then delete traces). Typical causes: waiting by time instead of by what the page shows, selector depends on text that changed, WebKit/Firefox-specific difference (COOP/COEP headers, missing `SharedArrayBuffer`), a picture compared before it was still. Re-run the single spec with `scripts/test-scope.sh e2e <spec> --project <browser>` on your branch. Do not retry-until-green; flaky E2E is a bug.

**10 cleanup** — `scripts/cleanup.sh --gate` kills leftover processes, deletes temp/results/targets created by the gate, removes labelled Docker resources only, and prunes the pnpm store. A non-zero exit means something was left behind: investigate before declaring green.

## 5. Orchestrator procedure (merge → gate → decide)

1. Verify no agent is modifying the main working tree (`git status` clean, no active worktree merging into main, `scripts/cleanup.sh --check`).
2. Merge **one** agent branch (`agent/<task-id>`) into `main` locally (no push yet), `--no-ff`.
3. Run `scripts/gate.sh` through `scripts/heavy.sh` (`HEAVY_FIRST=1`), nothing else running. A turn ends after `HEAVY_MOST` seconds (5400): raise it when a full gate needs more.
4. **Gate green**: commit/finish merge with a Conventional Commit message (English, e.g. `feat(engine): add TRIM fence option`; `deps:` prefix for dependency bumps) → `git push` (when the remote exists) → append a dated entry to `BITACORA.md` (`YYYY-MM-DD HH:MM TZ` — what, who, task id, gate result) → tick the task in `TAREAS.md` only if every acceptance criterion is verifiably met → delete the agent's private target dir and worktree.
5. **Gate red**: `git reset --hard ORIG_HEAD` / `git revert -m 1 <merge>` so `main` is back to the last green commit; send the failing stage, exact command and the relevant log excerpt back to the **same** agent via `SendMessage` with precise instructions (what to fix, which scoped test to run, not to run the gate); wait; re-merge; re-gate. Never fix the agent's failure in the main tree yourself, never skip or weaken a stage, never `--no-verify`.
6. Ordering: merge independent branches sequentially; after each green gate, rebase the next agent's branch on the new `main` if it conflicts (the agent resolves).
7. Escalate: three consecutive red gates on the same task → re-dispatch to the next model tier (haiku → sonnet → opus) with the history.

## 6. Handoff report an agent must send (so the gate usually passes)

- Task id, branch, files changed (grouped by owned area).
- Scoped commands run and results (copy exit status and test counts).
- Generated artefacts refreshed (`.sqlx`, OpenAPI, `packages/protocol`, snapshots) — or "none".
- New dependencies added (name, version, licence) — or "none".
- Follow-ups / known gaps, resources cleaned (processes, temp dirs, private target dir, Docker labelled resources, Playwright artefacts).

## 7. Pre-handoff self-check (cheap, scoped)

```
cargo fmt -p <crate> -- --check
cargo clippy -p <crate> --all-targets --locked -- -D warnings
scripts/test-scope.sh rust <crate>
pnpm biome check <paths-you-touched>
pnpm --filter <pkg> typecheck
scripts/test-scope.sh ts <pkg> [file]
```
Also grep your diff for: `unwrap(`, `expect(`, `panic!`, `todo!`, `unsafe`, `console.log`, `any`, hard-coded colours, third-party product names, absolute `/media/...` paths, secrets, leftover `dbg!`.

## 8. Pitfalls

- Running `cargo test` instead of nextest: doctests and per-test isolation differ; the gate uses nextest — use `test-scope.sh`.
- Forgetting `--locked`: a changed lockfile in the gate = failure; commit `Cargo.lock`/`pnpm-lock.yaml`.
- Leaving a Vite dev server or Playwright browsers alive: later gate runs fail on ports or memory.
- Treating `SKIP` as green for an area you just created: tell the orchestrator so the stage gets wired.
- Using the shared default `target/` while other agents run: always your private `CARGO_TARGET_DIR`.
- "Fixing" the gate script/config to pass: gate scripts, `deny.toml`, `biome.json`, `clippy.toml`, budgets are orchestrator-owned.

## 9. Done means
- Specialist: scoped tests + self-check green, handoff report sent, resources cleaned, gate **not** run.
- Orchestrator: full gate green on the merge candidate, commit + push done, `BITACORA.md` entry and `TAREAS.md` tick written, working tree clean, no stray processes or Docker resources, per-task target dir removed.
