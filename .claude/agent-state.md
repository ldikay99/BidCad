# Agent state (orchestrator resume file)

Updated by the orchestrator whenever an agent is dispatched, merged or abandoned. If the session is interrupted
(usage limit, restart), resume from here: first try `SendMessage` to the agent id (resumes it from its own
transcript); if the id no longer resolves, dispatch a new agent of the same type and model with the same brief,
pointing it at the existing worktree/branch below so it continues from the committed and uncommitted work there
instead of starting over.

Last update: 2026-10-22 09:40 -05 · main = `dcb95c2` (local; last pushed `598d075`)

| Agent id | Type (model) | Task | Worktree / branch | Status |
|---|---|---|---|---|
| a746d31fe62993cd0 | frontend-engineer (sonnet) | P7.8a embeddable `packages/workbench`, scoped CSS, host bridge, CSP spec | `.claude/worktrees/agent-a746d31fe62993cd0` / `worktree-agent-a746d31fe62993cd0` | running |
| ae93f55a9f6984e54 | wasm-bridge-engineer (opus) | Phase 2: P2.1 protocol, P2.2 engine tracking, P2.3 wasm facade, P2.5 build, P2.6 engine-client, P2.4 probe | `.claude/worktrees/agent-ae93f55a9f6984e54` / `worktree-agent-ae93f55a9f6984e54` | running |
| af1a7177b9d32ae6a | i18n-engineer (haiku) | P6.6 fix: branding findings in packages/i18n memory script/tests (blocks push of `dcb95c2`) | `.claude/worktrees/agent-af1a7177b9d32ae6a` / `worktree-agent-af1a7177b9d32ae6a` | running |
| adc11514ae7843459 | rust-core-engineer (opus) | W1-core (done, merged as `dcb95c2`) | `.claude/worktrees/agent-adc11514ae7843459` | done — remove worktree with `git worktree remove -f -f` |

## Queue (next, in order)
1. After the i18n fix: full gate → push `dcb95c2` + fix.
2. P1.5 dependency upgrades (dependency-manager, sonnet) + P1.9 deny.toml — after the frontend agent finishes (max 2 build-heavy agents).
3. Phase 3 renderer `bidcad-render-gpu` (gpu-renderer-engineer, opus) — after Phase 2 merges.
4. Wire workbench to engine-client: canvas host, command line, status bar, layers/properties (cad-interaction-engineer opus + frontend-engineer sonnet).
5. Rename the LISP dialect's vendor name to a neutral "LISP" in user-facing strings (rust-core-engineer).

## Live services
- Live dev server for the owner: `pnpm --filter web dev` on http://127.0.0.1:47310 (started from the main tree, log `~/.cache/bidcad/logs/live-web.log`). Restart after interruptions.
- Priority governor: `nohup setsid bash scripts/governor.sh >/dev/null 2>&1 &` — restart after interruptions.
