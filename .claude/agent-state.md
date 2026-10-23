# Agent state (orchestrator resume file)

Updated by the orchestrator whenever an agent is dispatched, merged or abandoned. If the session is interrupted
(usage limit, restart), resume from here: first try `SendMessage` to the agent id (resumes it from its own
transcript); if the id no longer resolves, dispatch a new agent of the same type and model with the same brief,
pointing it at the existing worktree/branch below so it continues from the committed and uncommitted work there
instead of starting over.

Last update: 2026-10-22 19:40 -05 · main = `0fd04cc` (pushed)

| Agent id | Type (model) | Task | Worktree / branch | Status |
|---|---|---|---|---|
| aeb5257dbd570c389 | wasm-bridge-engineer (opus) | P2.8 browser fonts (OFL, lazy), engine-client ext methods, journal VFS, per-instance journal, frame/gpu events, docs/protocol.md | `.claude/worktrees/agent-aeb5257dbd570c389` | running |
| a60fcc59ec666e4da | frontend-engineer (sonnet) | UI follow-ups (layer.apply, rgb, Help menu, font picker), P4.9 recent files + start page, P6.5 PWA | `.claude/worktrees/agent-a60fcc59ec666e4da` | running |

## Queue (next, in order)
**OWNER INSTRUCTION 2026-10-22 20:40: do not launch new agents. Let the running ones finish, validate, push, then report visually and wait for the owner's go-ahead.**
- Also found: metric drawings (`--metric` / metric template) get mm-sized dimension styles while geometry is in metres → huge arrows/text; metric template needs a metre-based dimstyle or the template should pick units consistently.
0. TOP PRIORITY (owner feedback 2026-10-22: "many errors, I don't understand how to use it"): (a) exploratory QA pass as a drafter → prioritized bug list → fixes; (b) onboarding: start page with sample drawings (floor plan, part), interactive "first drawing" tutorial, command hints/tooltips, metric default for es locale; (c) UX found by the orchestrator demo: command line overlays the canvas (dock it below / collapsible), tool-set tabs not translated (Annotate, Blocks, Utilities), new drawings default to inches, layers dock too narrow (truncated columns), HATCH main prompt treats typed numbers as pattern names, 4-decimal dimension default.
1. Phase 6 files/output: export worker (PDF/SVG/PNG), Plot + Page Setup dialogs (P5.7 rest), print, plot styles (file-formats-engineer + frontend-engineer).
2. Engine follow-ups C3: hatch.patterns with lines, blocks.list preview, find {handles}, rename/delete table+mleader styles, attedit text options (rust-core-engineer).
3. MText in-place editor (P5.6 rest, cad-interaction-engineer); ViewCube/navigation (P3.7 rest); P3.6 incremental rebuilds + P3.9 perf (performance-engineer).
4. Phase 7 backend (headless, host context, schema `bidcad`), DWG conversion endpoint, workspace browser; Phase 8 collaboration + MCP; Phases 9–12.

## Live services
- Orchestrator logging: `python3 -I scripts/logbook.py <entry.json>` (entry files in `~/.cache/bidcad/work/orchestrator/`).
- Live dev server for the owner: `pnpm --filter web dev` on http://127.0.0.1:47310 (started from the main tree, log `~/.cache/bidcad/logs/live-web.log`). Restart after interruptions.
- Priority governor: `nohup setsid bash scripts/governor.sh >/dev/null 2>&1 &` — restart after interruptions.
