# Agent state (orchestrator resume file)

Updated by the orchestrator whenever an agent is dispatched, merged or abandoned. If the session is interrupted
(usage limit, restart), resume from here: first try `SendMessage` to the agent id (resumes it from its own
transcript); if the id no longer resolves, dispatch a new agent of the same type and model with the same brief,
pointing it at the existing worktree/branch below so it continues from the committed and uncommitted work there
instead of starting over.

Last update: 2026-11-03 19:40 -05 · owner resumed work · wave 1 dispatching (Phase Q)

| Agent id | Type (model) | Task | Worktree / branch | Status |
|---|---|---|---|---|
| (pending) | rust-core-engineer (opus) | Q.4 engine defaults (QA1-007, QA1-017 engine side) | harness worktree | dispatching |
| (pending) | test-engineer (sonnet) | Q.9 responsive QA pass | harness worktree | dispatching |
| (pending) | i18n-engineer (haiku) | Q.7 translations (QA1-011, QA1-019, QA1-026) | harness worktree | dispatching |

Disk note: root filesystem had ~11 GB free on 2026-11-03; only ONE Rust-building agent at a time with its target on the Linux disk. A second Rust agent puts CARGO_TARGET_DIR on the data disk: /media/dikay/Disco F/.bidcad-targets/<task-id> (outside the repo).

## Queue (next, in order)
**2026-11-03: owner resumed work. Order: Phase Q in TAREAS.md (Q.1-Q.10), then Phase 6 output, then Phases 3-5 leftovers, then 7-12.**
- Also found: metric drawings (`--metric` / metric template) get mm-sized dimension styles while geometry is in metres → huge arrows/text; metric template needs a metre-based dimstyle or the template should pick units consistently.
0. TOP PRIORITY (see docs/qa/qa-1-exploratory.md §6 for the fix plan by owner agent) (owner feedback 2026-10-22: "many errors, I don't understand how to use it"): (a) exploratory QA pass as a drafter → prioritized bug list → fixes; (b) onboarding: start page with sample drawings (floor plan, part), interactive "first drawing" tutorial, command hints/tooltips, metric default for es locale; (c) UX found by the orchestrator demo: command line overlays the canvas (dock it below / collapsible), tool-set tabs not translated (Annotate, Blocks, Utilities), new drawings default to inches, layers dock too narrow (truncated columns), HATCH main prompt treats typed numbers as pattern names, 4-decimal dimension default.
1. Phase 6 files/output: export worker (PDF/SVG/PNG), Plot + Page Setup dialogs (P5.7 rest), print, plot styles (file-formats-engineer + frontend-engineer).
2. Engine follow-ups C3: hatch.patterns with lines, blocks.list preview, find {handles}, rename/delete table+mleader styles, attedit text options (rust-core-engineer).
3. MText in-place editor (P5.6 rest, cad-interaction-engineer); ViewCube/navigation (P3.7 rest); P3.6 incremental rebuilds + P3.9 perf (performance-engineer).
4. Phase 7 backend (headless, host context, schema `bidcad`), DWG conversion endpoint, workspace browser; Phase 8 collaboration + MCP; Phases 9–12.

## Live services
- Orchestrator logging: `python3 -I scripts/logbook.py <entry.json>` (entry files in `~/.cache/bidcad/work/orchestrator/`).
- Live dev server for the owner: `pnpm --filter web dev` on http://127.0.0.1:47310 (started from the main tree, log `~/.cache/bidcad/logs/live-web.log`). Restart after interruptions.
- Priority governor: `nohup setsid bash scripts/governor.sh >/dev/null 2>&1 &` — restart after interruptions.
