# BidCad — instructions for every agent session

BidCad is a complete, production-grade web CAD application that replaces industry-standard desktop CAD: Rust CAD core compiled to WebAssembly running in a Web Worker, a wgpu renderer drawing into an OffscreenCanvas, a React + TypeScript UI built with Vite, and a Rust (Axum) backend with PostgreSQL. It is built from the source repository at `/media/dikay/Disco F/cadcraft` (read-only reference — never modify it).

## Start every session here
1. Read `REGLAS.md` — the owner's rules. They override everything else, including this file.
2. Read `plan.md` — the master plan (architecture, stack, phases, tasks, gate, orchestration).
3. Read `TAREAS.md` — what is done, in progress, blocked, and what comes next.
4. Skim the top of `BITACORA.md` — what happened most recently.
5. Load the skills relevant to your task (`.claude/skills/*`). Always: `bidcad-architecture`, `resource-hygiene`. Orchestrator also: `parallel-agent-protocol`, `quality-gate`, `logbook-and-tasks`.

## Non-negotiables (summary — details in REGLAS.md, plan.md and skills)
- **English only** in everything written to the repository and to agents.
- **Explicit model per task**, never inherited: haiku = research/mechanical, sonnet = standard coding, opus = complex. Use the agents in `.claude/agents/` (each pins its model) or pass `model` explicitly.
- **No Next.js, no PHP, no SSR frameworks, no Electron, no egui.** Latest stable libraries only, zero known vulnerabilities.
- **No third-party branding, credits or licence notices** anywhere (R-25). **No AI credits** anywhere — no `Co-Authored-By`, no "generated with", no AI-tool names in commits, docs or code (R-26). **No references to commercial CAD products** in code, strings, docs or credits (R-29).
- **Commits:** short clear title; body = short description + date and time (`date '+%Y-%m-%d %H:%M %Z'`) (R-28). The repo is fully private; `.claude/` is committed with it (R-27).
- **Clean-room:** no vendor icons, fonts, hatch patterns, linetypes, templates, help text or screenshots; never read or copy GPL/LGPL/AGPL CAD code.
- **Never crash:** no `unwrap/expect/panic!/unreachable!/todo!/unimplemented!/unsafe` in production Rust; hostile-input discipline; every crash fix ships with a regression test.
- **Everything is a command:** UI calls engine commands; it never re-implements CAD behaviour. Programmatic calls never open dialogs.
- **Specialist agents run only scoped tests** (`scripts/test-scope.sh`): the unit tests and the tests affected by what they touch, never a complete suite (R-44, hard rule). **Only the orchestrator** merges, runs `scripts/gate.sh`, commits, pushes, and edits `BITACORA.md` / `TAREAS.md` / `REGLAS.md` — and only when no agent is modifying the main working tree.
- **Clean up after yourself:** temp files, processes (no zombies/orphans), private `CARGO_TARGET_DIR`, labelled Docker resources (`com.bidcad.project=bidcad`), stale caches. Run `scripts/cleanup.sh --check` before reporting.
- **No time or hour estimates** anywhere.

## Machine notes
- The repo lives on an NTFS (`fuseblk`) disk: build outputs go to the Linux filesystem — `export CARGO_TARGET_DIR=$HOME/.cache/bidcad/targets/<task-id-or-main>`. Git uses `core.fileMode=false`.
- 8 cores / 16 GB RAM, shared with the owner's daily work (REGLAS R-35): builds/tests always `nice -n 19 ionice -c3`, `CARGO_BUILD_JOBS=2`, nextest `--test-threads 2`, Vitest `--maxWorkers 2`, Playwright `--workers 1`; max 2 build-heavy agents in parallel.
- Turns for heavy work (R-55): run every build, test run, render and browser run as `scripts/heavy.sh COMMAND...`. Three run at a time, each at full speed; the others wait. It sets priority, cores and `CARGO_BUILD_JOBS`; never add own waiting loops on the load.
- Shared compile cache (R-55): in a new target directory `export RUSTC_WRAPPER=sccache SCCACHE_DIR=$HOME/.cache/bidcad/sccache`; libraries another agent already built are not built again. The orchestrator starts and stops its server.
- Tools: Rust 1.99.1 (+ wasm32), wasm-bindgen 0.2.129, wasm-opt 133 (`~/.local/bin`), cargo-nextest, cargo-deny, cargo-audit, cargo-machete, Node 24, pnpm 12, Docker 29 + Compose v2. Run `source ~/.cargo/env` if `cargo` is not on `PATH`.

## Common commands
- Scoped tests: `scripts/test-scope.sh rust <crate> [filter]` · `scripts/test-scope.sh ts <package> [file]` · `scripts/test-scope.sh e2e <spec>`
- Full gate (orchestrator only): `scripts/gate.sh`
- Cleanup: `scripts/cleanup.sh --check | --agent <task-id> | --gate | --deep`
- New agent worktree: `scripts/new-worktree.sh <task-id>`
- Timestamp for the logbook: `date '+%Y-%m-%d %H:%M %Z'`
