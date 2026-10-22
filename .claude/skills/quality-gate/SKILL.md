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
scripts/test-scope.sh rust <crate> [filter]     # cargo nextest run -p <crate> [filter]
scripts/test-scope.sh ts   <package> [file]     # vitest run in packages/<package> or apps/<package>
scripts/test-scope.sh e2e  <spec>               # playwright test e2e/<spec>, Chromium only
```
Examples:
```
scripts/test-scope.sh rust bidcad-geom
scripts/test-scope.sh rust bidcad-engine cmd::trim            # name filter
scripts/test-scope.sh rust bidcad-server-core authz
scripts/test-scope.sh ts web src/workbench/cmdline/CommandLine.browser.test.tsx
scripts/test-scope.sh ts engine-client
scripts/test-scope.sh e2e draw-line.spec.ts
```
Behaviour you can rely on:
- Honours `CARGO_TARGET_DIR` (set to your private `$HOME/.cache/bidcad/targets/<task-id>`), caps `CARGO_BUILD_JOBS` at 4, `--locked`, never touches other crates' tests.
- `rust`: also runs `cargo clippy -p <crate> --all-targets --locked -- -D warnings` and `cargo fmt -p <crate> -- --check` unless `--no-lint` is given (use it only while iterating).
- `ts`: runs Vitest for that package/file, plus `tsc --noEmit` (TypeScript 7) and `biome ci` for the package.
- `e2e`: starts the dev/preview server itself on a free port, runs the spec, then stops the server and deletes `test-results/`/traces unless `--keep` is passed; see the `playwright-e2e` skill.
- Exit code is the test result; the script prints the exact failing command at the end so you can repeat it.
- Add tests first when practical; a bug fix is incomplete without a regression test that fails before the fix.

Which scope to run: touched `crates/geom` → `rust bidcad-geom` **and** every direct dependent crate whose behaviour you changed (`rust bidcad-engine <filter>`); touched `packages/protocol` types → regenerate (`cargo xtask types`) then `ts engine-client`; touched `apps/web/src/...` → `ts web <file>`; touched UI flow → also the affected `e2e` spec.

## 3. The full gate: `scripts/gate.sh` (orchestrator only)

Preconditions: clean working tree on the merge candidate, no agent writing to the main tree, no leftover processes (`scripts/cleanup.sh --check`). Runs the stages **in this order and stops at the first failure**. Stages whose project parts do not exist yet print `SKIP (not present yet)` — never a silent pass; a SKIP for something that does exist is a gate bug, fix the script.

| # | Stage | Command(s) |
|---|---|---|
| 1 | Format | `cargo fmt --all -- --check` |
| 2 | Lint | `cargo clippy --workspace --all-targets --locked -- -D warnings` |
| 3 | Rust tests | `cargo nextest run --workspace --locked` |
| 4 | WASM | `cargo check --target wasm32-unknown-unknown` for wasm-safe crates + `cargo xtask wasm` build |
| 5 | Repo rules | `cargo xtask layers` · `cargo xtask assets` · `cargo xtask branding` · `cargo xtask types --check` |
| 6 | Supply chain | `cargo deny check` · `cargo audit` · `cargo machete` |
| 7 | TypeScript | `pnpm install --frozen-lockfile` · `pnpm biome ci` · `pnpm -r typecheck` · `pnpm -r test` (Vitest) · `pnpm audit --prod` |
| 8 | Build + budget | `pnpm --filter web build` (bundle size budget) |
| 9 | E2E | `pnpm e2e` (Playwright, built app, + server when Phase 7 exists) |
| 10 | Cleanup | `scripts/cleanup.sh --gate` |

Output convention: each stage prints `== [n/10] <name>`, then `PASS`, `FAIL`, or `SKIP (reason)`, and a final summary table with durations. Logs go to `target/gate/<stage>.log` (outside git, deleted by stage 10 on success; kept on failure for the report).

## 4. Reading failures and usual fixes, stage by stage

**1 `cargo fmt`** — the diff is printed. Fix: `cargo fmt --all` (per crate: `cargo fmt -p <crate>`). Never hand-align; edit `rustfmt.toml` only through the orchestrator. Common cause: generated code (ts-rs) committed unformatted — format the generator output.

**2 `clippy -D warnings`** — every warning is an error. Read the lint name (`clippy::unwrap_used`, `needless_borrow`, `too_many_arguments`). Fix the code; `#[allow]` only with a one-line justification comment and only for stylistic lints (never for `unwrap_used`, `expect_used`, `panic`, `indexing_slicing` in production code; use `get()`, `?`, `let … else`). Tests may use crate-level `#![allow(clippy::unwrap_used)]` in `tests/` and `#[cfg(test)]` modules. Warnings in `--all-targets` include benches/examples.

**3 `cargo nextest`** — find the first `FAIL` and its captured stdout; flaky = bug (reproduce with `--retries 0 -j1`, fix the race/time dependency; never add retries). Snapshot (`insta`) failures: inspect `*.snap.new`; accept (`cargo insta accept -p <crate>`) only if the change is intended and reviewed. Proptest failures print a seed and persist a regression file under `proptest-regressions/` — commit it. Timeouts usually mean unbounded loops on hostile input: fix the algorithm.

**4 wasm** — `cargo check --target wasm32-unknown-unknown` errors mean a native-only dependency leaked into a wasm-safe crate (`std::fs`, `std::time::SystemTime::now`, `rayon`, `memmap`, `std::thread`, `wgpu` native features). Fix with `cfg(target_arch = "wasm32")` gates or by moving the code up a layer (`io` host hooks). `cargo xtask wasm` failures: wrong `wasm-bindgen` CLI version (must equal the crate version in `Cargo.lock`), missing `wasm-opt` (binaryen 133), size over budget (check `wasm_opt -Oz` flags, feature flags, `lto`, `opt-level`).

**5 repo rules**
- `layers` — "crate X (Lk) depends on Y (Lm)": violates §4.1. Move the code or extract an interface downward; never edit the layer map to make it pass.
- `assets` — a non-code asset (icon, font, pattern, image) is missing from `docs/assets.md` or has no licence. Add it with provenance (original / OFL / CC0) or remove it.
- `branding` — a forbidden third-party name/URL/identifier was found; the output lists `file:line`. Rename or delete it; also check test fixtures, i18n JSON and comments. Legal notices live only in `LICENSES/THIRD_PARTY_NOTICES.md`.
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

**8 build + budget** — `pnpm --filter web build` fails on TS/Rolldown errors or when `build-budget.json` is exceeded (initial JS gzip, per-chunk, wasm size). Find the cause with the build's chunk report: a heavy import moved into the main chunk, a duplicated dependency, a forbidden library. Fix by lazy-loading or removing; never raise a budget without orchestrator approval. Also verifies `__bidcad` is absent from the production bundle.

**9 Playwright E2E** — read the first failing test's error + trace summary (`pnpm exec playwright show-trace` only if needed, then delete traces). Typical causes: waiting by time instead of revision, selector depends on text that changed, WebKit/Firefox-specific difference (COOP/COEP headers, missing `SharedArrayBuffer`), screenshot tolerance. Re-run the single spec with `scripts/test-scope.sh e2e <spec>` on your branch. Do not retry-until-green; flaky E2E is a bug.

**10 cleanup** — `scripts/cleanup.sh --gate` kills leftover processes, deletes temp/results/targets created by the gate, and `docker compose down -v` for labelled resources only. A non-zero exit means something was left behind: investigate before declaring green.

## 5. Orchestrator procedure (merge → gate → decide)

1. Verify no agent is modifying the main working tree (`git status` clean, no active worktree merging into main, `scripts/cleanup.sh --check`).
2. Merge **one** agent branch (`agent/<task-id>`) into `main` locally (no push yet), `--no-ff`.
3. Run `scripts/gate.sh` (set `CARGO_BUILD_JOBS=4`, nothing else running).
4. **Gate green**: commit/finish merge with a Conventional Commit message (English, e.g. `feat(engine): add TRIM fence option`; `deps:` prefix for dependency bumps) → `git push` (when the remote exists) → append a dated entry to `BITACORA.md` (`YYYY-MM-DD HH:MM TZ` — what, who, task id, gate result) → tick the task in `TAREAS.md` only if every acceptance criterion is verifiably met → delete the agent's private target dir and worktree.
5. **Gate red**: `git reset --hard ORIG_HEAD` / `git revert -m 1 <merge>` so `main` is back to the last green commit; send the failing stage, exact command and the relevant log excerpt back to the **same** agent via `SendMessage` with precise instructions (what to fix, which scoped test to run, not to run the gate); wait; re-merge; re-gate. Never fix the agent's failure in the main tree yourself, never skip or weaken a stage, never `--no-verify`.
6. Ordering: merge independent branches sequentially; after each green gate, rebase the next agent's branch on the new `main` if it conflicts (the agent resolves).
7. Escalate: three consecutive red gates on the same task → re-dispatch to the next model tier (haiku → sonnet → opus) with the history.

## 6. Handoff report an agent must send (so the gate usually passes)

- Task id, branch, files changed (grouped by owned area).
- Scoped commands run and results (copy exit status and test counts).
- Generated artefacts refreshed (`.sqlx`, OpenAPI, `packages/protocol`, notices, snapshots) — or "none".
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

## 10. Quick reference

- Agent: `scripts/test-scope.sh rust|ts|e2e …` only. Orchestrator: `scripts/gate.sh` only when the main tree is idle.
- Green: commit, push, `BITACORA.md` entry, `TAREAS.md` tick, remove worktree and private target dir.
- Red: revert the merge, send stage + command + log excerpt back to the same agent, re-merge after the fix.
- Never weaken a stage, add retries, use `--no-verify`, or treat SKIP as PASS for parts that already exist.
- Generated outputs (`.sqlx`, OpenAPI, `packages/protocol`, notices, snapshots) are refreshed by the owning agent, reviewed, and committed with the change.
