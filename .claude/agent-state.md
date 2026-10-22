# Agent state (orchestrator resume file)

Updated by the orchestrator whenever an agent is dispatched, merged or abandoned. If the session is interrupted
(usage limit, restart), resume from here: first try `SendMessage` to the agent id (resumes it from its own
transcript); if the id no longer resolves, dispatch a new agent of the same type and model with the same brief,
pointing it at the existing worktree/branch below so it continues from the committed and uncommitted work there
instead of starting over.

Last update: 2026-10-22 · main = `e2e84b1` (pushed)

| Agent id | Type (model) | Task | Worktree / branch | Status |
|---|---|---|---|---|
| a261862302fb0d918 | gpu-renderer-engineer (opus) | Phase 3: render-gpu crate, wgpu on OffscreenCanvas, pipelines, stencil, overlays, Renderer in crates/wasm | `.claude/worktrees/agent-a261862302fb0d918` | running |
| ad4f2535b3da6b830 | cad-interaction-engineer (opus) | P4.4 canvas host, P4.5 command line, P4.7 status bar, P4.9 local open/save; engine provider in workbench | `.claude/worktrees/agent-ad4f2535b3da6b830` | running |

## Queue (next, in order)
1. After both merge: build wasm in main (`cargo xtask wasm --dev`) and restart the live server so the owner sees the engine.
2. P4.6 menus/toolbars/tool sets from the registry + P4.8 Layers/Properties palettes (frontend-engineer).
3. P5.x interaction parity (dynamic input, selection modes, grips, context menus, dialogs A/B/C, shortcuts).
4. Rename the LISP dialect's vendor name to neutral "LISP" in user-facing strings; journal gaps (entmake/entmod, transparent settings); tests leaving /tmp/bidcad-* files (rust-core-engineer).
5. P2.7 virtual filesystem, P2.8 browser fonts.
6. Phase 6 files/output, Phase 7 backend (headless, host context), Phase 8 collaboration/MCP, Phases 9–12.

## Live services
- Live dev server for the owner: `pnpm --filter web dev` on http://127.0.0.1:47310 (started from the main tree, log `~/.cache/bidcad/logs/live-web.log`). Restart after interruptions.
- Priority governor: `nohup setsid bash scripts/governor.sh >/dev/null 2>&1 &` — restart after interruptions.
