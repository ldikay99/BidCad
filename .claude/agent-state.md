# Agent state (orchestrator resume file)

Updated by the orchestrator whenever an agent is dispatched, merged or abandoned. If the session is interrupted
(usage limit, restart), resume from here: first try `SendMessage` to the agent id (resumes it from its own
transcript); if the id no longer resolves, dispatch a new agent of the same type and model with the same brief,
pointing it at the existing worktree/branch below so it continues from the committed and uncommitted work there
instead of starting over.

Last update: 2026-11-04 01:50 -05 · main has unpushed merges (Q.7, Q.4, Q.9, Q.4b, Q.10a, Q.10a-fix, Q.10c, Q.fx, Q.8a) · last full gate red only at 2 e2e robustness specs

| Agent id | Type (model) | Task | Worktree / branch | Status |
|---|---|---|---|---|
| ae1cd8dac143fa54b | test-engineer (sonnet) | Q.11c e2e robustness (qa2-dialogs loading wait, fonts 304, interaction dragFrom) | harness worktree | running |
| — | ui-designer (sonnet) | Q.13a/Q.14a ui-kit ColorPicker, Tooltip, Combobox, scrollbars, no-native checks | merged ce6cdec | done, awaiting gate |
| af072e0281ebce0b4 | frontend-engineer (sonnet) | Q.10b responsive workbench shell + QA1-002 + title= in shell dirs | harness worktree | running |

Queued: after Q.11c merge → gate --from ts → push. Next dispatch when a slot frees: Q.13b/Q.14b (frontend-engineer, sonnet) — wire ColorSwatchButton into palettes/dialogs/quickprops swatches, replace native select/datalist (SaveAsDialog, AliasesDialog, CommandReferenceDialog, TextStyleDialog, KeyboardShortcutsDialog, palettes/properties/fields) and title= in dialogs/palettes/contextmenu; i18n ColorPicker labels (i18n-engineer, haiku). Then Q.10b shell restructure + Q.13b swatch wiring + Q.14 replacements (frontend-engineer, sonnet); Q.15 performance budgets (performance-engineer, opus); then Q.1, Q.3, Q.2 rest, Q.5, Q.6, Q.8, Q.12, Phase 6. Rules to brief every agent with: R-37..R-42 (responsive, vision, interactive swatches, no native UI, fits the view, performance).
Next after Q.fx: gate --from ts (wait for load < 9), push, tick Q.4/Q.7/Q.9; then Q.10b shell restructure (frontend-engineer, sonnet) using ui-kit Drawer/Sheet/useBreakpoint per docs/design/responsive.md.

Follow-ups collected: frontend — New actions (Ctrl+N, tab +, context New) must send {locale} via `new` instead of doc.new {metric:true}; locale should come from the UI language setting, not only navigator.language; New drawing setup dialog (units, scale). rust-core — LUPREC 4 → 2; metric grid/snap 0.5 mm at 1:1. Q.3 — start echo shows dotted ids (ERASE.SELECTION). test — interaction.spec window-select flaky under load. i18n — memory/es.json source-product row. Owner may reword QA1-026 label "Decimal (alternate)".

Disk note: 2026-11-03 the owner approved growing the root filesystem into the SSD's unallocated space: / is now 440 GB with ~240 GB free. Rust targets go back to $HOME/.cache/bidcad/targets/<task-id> (D-16); up to 2 build-heavy agents (D-09). The gate target on the data disk (/media/dikay/Disco F/.bidcad-targets/gate) is used until the pending gate finishes, then deleted.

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
