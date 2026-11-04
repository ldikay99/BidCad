# Agent state (orchestrator resume file)

Updated by the orchestrator whenever an agent is dispatched, merged or abandoned. If the session is interrupted
(usage limit, restart), resume from here: first try `SendMessage` to the agent id (resumes it from its own
transcript); if the id no longer resolves, dispatch a new agent of the same type and model with the same brief,
pointing it at the existing worktree/branch below so it continues from the committed and uncommitted work there
instead of starting over.

Last update: 2026-11-04 13:50 -05 · origin at f92df05; main ahead with Q.16a (9090336) + governance (R-43, Q.17 deferred, Q.18) + test-robustness commits · gate --from ts waits for load5 < 10 (BidStimate saturating CPU at load 24), script in the session scratchpad gate-when-quiet.sh, bounded 8 h

Incident 2026-11-04 03:27 → 10:19: the gate's Playwright run finished all 594 tests (0 failed) but never exited (WebKit teardown hang); the orchestrator waits only on notifications, so nothing moved for ~7 h. Fix: gate.sh wraps Playwright in `timeout` (BIDCAD_E2E_TIMEOUT, default 150m), playwright.config has globalTimeout, and every background wait the orchestrator starts is wrapped in `timeout` so a notification always arrives.

| Agent id | Type (model) | Task | Worktree / branch | Status |
|---|---|---|---|---|
| a618d4135453f51d5 | file-formats-engineer (opus) | Q.16b %%c with TrueType, PNG lineweights, unit-aware viewport scale, LEADER 73/40/41 (branch built on Q.16a) | harness worktree | running |
| aaf3e4d5b0c4e366a | frontend-engineer (sonnet) | Q.18 English-only product surface (default en, i18n check warns on es, drop es-only suites, audit; reports Rust/samples Spanish) | harness worktree | running |

Q.16a branch worktree-agent-a49045786552c4c29 kept until Q.16b merges (Q.16b contains its commit). Q.16a-i18n closed: engine prompts stay English (R-43).
Merged 11:29: Q.14b (2a312e7) and Q.13b (aeac09a). Follow-ups: move the colour popover z-index into controls.css (.bc-color-popover at --bc-z-tooltip; other popovers opened from dialogs may sit below the dialog layer); test/tables.ts serveLayers should convert layer.set colour params like the engine; i18n "Show suggestions" for the Combobox toggle; real-engine browser tests time out at 15 s under load; ColorPicker 40 ms open budget fails under load; Text Style dialog colour not checked; Layers palette grid loses arrow keys after the picker closes until clicked.
Merge plan: Q.13b and Q.14b own disjoint files; each adds its own noNativeControls test (palettes/, dialogs/). Q.10b follow-ups to record: dock from 1280 px (useDesktopWidth), ui-kit may add a 1280 step; QA2-015/016 touch specs can be flipped; palettes in the drawer at 320 px; phone-dialog guard flaked once; corner status overlays canvas bottom-left on phones; real iOS/Android untested.
Next after both merge + gate: Q.15 performance budgets (performance-engineer, opus); then Q.1, Q.3, Q.2 rest, Q.5, Q.6, Q.8 onboarding, Q.12, Q.16, Phase 6.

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
