# Agent state (orchestrator resume file)

Updated by the orchestrator whenever an agent is dispatched, merged or abandoned. If the session is interrupted
(usage limit, restart), resume from here: first try `SendMessage` to the agent id (resumes it from its own
transcript); if the id no longer resolves, dispatch a new agent of the same type and model with the same brief,
pointing it at the existing worktree/branch below so it continues from the committed and uncommitted work there
instead of starting over.

Last update: 2026-10-22 09:45 -05 · main = `1349b84` (pushed)

| Agent id | Type (model) | Task | Worktree / branch | Status |
|---|---|---|---|---|
| a59990c14692fada8 | dependency-manager (sonnet) | P1.5 upgrade all deps + P1.9 deny.toml, acadrust-not-in-wasm check | `.claude/worktrees/agent-a59990c14692fada8` / `worktree-agent-a59990c14692fada8` | running |
| ae93f55a9f6984e54 | wasm-bridge-engineer (opus) | Phase 2: P2.1 protocol, P2.2 engine tracking, P2.3 wasm facade, P2.5 build, P2.6 engine-client, P2.4 probe | `.claude/worktrees/agent-ae93f55a9f6984e54` / `worktree-agent-ae93f55a9f6984e54` | running |

## Queue (next, in order)
1. Phase 3 renderer `bidcad-render-gpu` (gpu-renderer-engineer, opus) — after Phase 2 merges.
2. Wire workbench to engine-client: canvas host, command line, status bar, layers/properties (cad-interaction-engineer opus + frontend-engineer sonnet).
3. Rename the LISP dialect's vendor name to a neutral "LISP" in user-facing strings (rust-core-engineer).

## Live services
- Live dev server for the owner: `pnpm --filter web dev` on http://127.0.0.1:47310 (started from the main tree, log `~/.cache/bidcad/logs/live-web.log`). Restart after interruptions.
- Priority governor: `nohup setsid bash scripts/governor.sh >/dev/null 2>&1 &` — restart after interruptions.
