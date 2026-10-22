# Agent state (orchestrator resume file)

Updated by the orchestrator whenever an agent is dispatched, merged or abandoned. If the session is interrupted
(usage limit, restart), resume from here: first try `SendMessage` to the agent id (resumes it from its own
transcript); if the id no longer resolves, dispatch a new agent of the same type and model with the same brief,
pointing it at the existing worktree/branch below so it continues from the committed and uncommitted work there
instead of starting over.

Last update: 2026-10-22 · main = `fb685c2` (pushed) · resumed after owner pause

| Agent id | Type (model) | Task | Worktree / branch | Status |
|---|---|---|---|---|
| a8d649b818e03e3f2 | cad-interaction-engineer (opus) | P5.1 dynamic input, P5.2 selection, P5.3 grips, P5.8 shortcuts, snap tooltips, remove UI echo | `.claude/worktrees/agent-a8d649b818e03e3f2` | running |
| a23d0a617d19ccafa | frontend-engineer (sonnet) | P5.4 context menus, P5.5 dialogs batch A | `.claude/worktrees/agent-a23d0a617d19ccafa` | running |

## Queue (next, in order)
1. After each merge touching Rust: `cargo xtask wasm --dev` in main + restart the live server.
2. P5.x interaction parity (dynamic input, selection modes, grips, context menus, dialogs A/B/C, shortcuts).
3. (in C1) Rename the LISP dialect's vendor name to neutral "LISP" in user-facing strings; journal gaps (entmake/entmod, transparent settings); tests leaving /tmp/bidcad-* files (rust-core-engineer).
4. P2.7 virtual filesystem, P2.8 browser fonts.
5. Phase 6 files/output, Phase 7 backend (headless, host context), Phase 8 collaboration/MCP, Phases 9–12.

## Live services
- Orchestrator logging: `python3 -I scripts/logbook.py <entry.json>` (entry files in `~/.cache/bidcad/work/orchestrator/`).
- Live dev server for the owner: `pnpm --filter web dev` on http://127.0.0.1:47310 (started from the main tree, log `~/.cache/bidcad/logs/live-web.log`). Restart after interruptions.
- Priority governor: `nohup setsid bash scripts/governor.sh >/dev/null 2>&1 &` — restart after interruptions.
