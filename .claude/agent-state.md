# Agent state (orchestrator resume file)

Updated by the orchestrator whenever an agent is dispatched, merged or abandoned. If the session is interrupted
(usage limit, restart), resume from here: first try `SendMessage` to the agent id (resumes it from its own
transcript); if the id no longer resolves, dispatch a new agent of the same type and model with the same brief,
pointing it at the existing worktree/branch below so it continues from the committed and uncommitted work there
instead of starting over.

Last update: 2026-12-25 11:05 -05 · RUNNING. Engine 25 is in main, on GitHub and in the owner's BidCad.

GO ON FROM HERE:
1. `git status && git log --oneline -5`, then `REGLAS.md` (last rules first), `TAREAS.md` phases 11 and 15, top of `BITACORA.md`.
2. The owner's BidCad: `systemctl --user start bidcad` (http://127.0.0.1:47310); it serves `main` and the modules in `packages/engine-client/wasm/` (git-ignored, copied from the join worktree at each delivery). It does not start by itself after a restart of the machine.
3. Heavy turns: `~/.cache/bidcad/bin/heavy COMMAND`, the same as `scripts/heavy.sh`. Compile cache: `SCCACHE_DIR=$HOME/.cache/bidcad/sccache sccache --start-server`.
4. Every agent: SendMessage to the id; if it no longer answers, a new one of the same type and model with the task line of `TAREAS.md`, the branch below and `.claude/orchestrator/common-brief.md`.
5. Tools of the orchestrator: `.claude/orchestrator/` (copies of `~/.cache/bidcad/work/orchestrator/tools/`): `e20.sh MODULES` builds the modules, `w20.sh` the page, `j25.sh` affected Rust tests, `b24.sh 1|2` browser tests, `c25.sh` strict policy, types and format, `live25.sh` the owner's running program, `alive.sh` who works, `watch.sh` who hangs.
6. Joining happens in the worktree `.claude/worktrees/join`; then `git merge --ff-only` in main, modules copied, secrets looked for, push, logbook.

Order of work: web and MCP before everything else (R-100). P15.2b is corrected, attacked once more by somebody who has not seen it, joined; then P15.5e the same way; then P15.3, P15.4, P15.5b, P15.8, P15.9, P15.10, P15.11. DWG (P15.14) goes out with an engine of its own. At the end P11.41, the complete final suite, by the orchestrator in the join worktree.

| Agent id | Type (model) | Task | Branch and commit | State |
|---|---|---|---|---|
| aaebdd17947a5c7e9 | backend-engineer (opus) | P15.2b | agent/P15.2b a151ea10 | three corrections of attack-3 written, tests running |
| a8bbafdc36608d81c | backend-engineer (opus) | P15.5e | agent/P15.5e 6ee56610 | corrections of the third look, last runs |
| a7758d457375ae537 | security-auditor (opus) | P15.16d | own copy, changes nothing | attack on MCP, API and page started 11:03 |
| afe70528e463d5d54 | test-engineer (opus) | P15.16c | agent/P15.16c a151ea10 | simulated crowd and raw requests started 11:05 |
| a80f985b2eb581866 | rust-core-engineer (opus) | P15.16b | agent/P15.16b e37579bd | random commands as an AI sends them, then files |
| a337109b0ea4dc2ef | wasm-bridge-engineer (opus) | P15.5c | agent/P15.5c af374446 | piece 1 of 5 ready (0881fc04), joined with piece 2 |
| ac0203d3e8331a706 | file-formats-engineer (opus) | P15.14 | agent/P15.14a 48831ff1 | 81 files saved again and compared |
| ae1fc76453db38ca2 | frontend-engineer (sonnet) | P15.18 | agent/P15.18 1e602d61 | started 10:14 |
| aa87b60ab3a17de2b, a84e71e12d86e44ca | security-auditor (opus) | looks at P15.2b and P15.5e | reports in `.claude/reviews/` | finished; the second one looks once more at P15.5e |

Older notes (2026-11-05):

Last update: 2026-11-05 15:26 -05 · PAUSED for the owner's machine reboot. main = origin/main, final three-browser gate green at 14:35 (715 passed, 0 failed). No agents running, no worktrees.

RESUME AFTER REBOOT:
1. `cd "/media/dikay/Disco F/BidCad" && git status && git log --oneline -3` (expect clean, in sync with origin).
2. Gate helper: ~/.cache/bidcad/work/orchestrator/gate-when-quiet.sh <all|stage> <load> [--browsers all] (bounded; BINARYEN_CORES=2). Last green marker ~/.cache/bidcad/gate-last-green.
3. Optional: live dev server `pnpm --filter web dev` (port 47310) and the governor, only if the owner wants them.
4. Keep a 40-min background heartbeat while agents/gates run (lesson of 2026-11-04).
5. Next work (in order): record quiet-machine perf baselines (scripts/perf.sh --record when load5 < 4); renderer honours text styles' big font; export worker font unregister; snap/selection core crate split then engine built for size (~4.4 MB gzip); hypot/fma cost in snapping (geometry owner decision); Firefox journal-phase startup stall (seen once); image/PDF underlays; P9.8 content library; Phase 9 alpha features; Phase 7 backend when the owner wants BidStimate integration.

Incident 2026-11-04 03:27 → 10:19: the gate's Playwright run finished all 594 tests (0 failed) but never exited (WebKit teardown hang); the orchestrator waits only on notifications, so nothing moved for ~7 h. Fix: gate.sh wraps Playwright in `timeout` (BIDCAD_E2E_TIMEOUT, default 150m), playwright.config has globalTimeout, and every background wait the orchestrator starts is wrapped in `timeout` so a notification always arrives.

| Agent id | Type (model) | Task | Worktree / branch | Status |
|---|---|---|---|---|
| — | — | none running | — | paused for reboot |

Next UI task after P6.3b: wire upsideDown, plot area/window, device, plot style table in one-off plots, named page setups, print (browser print dialog on printDrawing PDF) into the Page Setup / Plot dialogs; PlotDialog uses SHEET_FORMATS directly; EngineClient.printDrawing wrapper.

Merged 01:20 (2026-11-05): Q.8 (d70f722) samples on Start page + 7-step tour + idle hints + Help > Getting Started; W4 (aaa123c) Canvas 2D fallback when no GPU context in the worker + canvas-failed message, exact middle-button pan (pan_to on Up/Leave). Follow-ups: first-time users never see the Start page (auto Drawing1); ?gpu=canvas2d in apps/web canvasOptions; hand-check real Safari 16.4/17/26; safe-area Zoom Extents/Window; Q.19 (1)/(2) design notes in BITACORA; host must compress .dxf samples.
Merged 22:48: W5 (5bdc690) file.* error codes end to end (ErrorInfo.reason), rollback on any failed undoable command, NEW paper/landscape, SYSVARS message, Alt+N/W at source, fallback prompts moved into specs, GETVAR prompt, F5 echo, hatch pattern lines, preview text islands. Dispatched Q.8 onboarding (af9178ef567a23ce9, frontend-engineer sonnet). W4 told to merge main (W5 touched facade.rs) and continue.
Merged 20:55: W3 (b74286c) layers palette columns, plain file-open errors with Details (engine/fileErrors.ts guesses `[dxf.xxx]` codes — must be aligned with W2's `file.*` codes in W5), New Drawing dialog, recovery banner detail, one-row tool sets, page title, Alt+N via `new {locale}`. Follow-ups for W5: sysvars returns a message (flip QA1-005 sysvars spec), `new` paper/landscape params, hatch.patterns lines for ANSI32-38/SQUARE/HONEY/ZIGZAG/AR-CONC/AR-SAND.
Merged 19:03: W2 (3cedd4a) invalid DXF objects dropped with counts, MAX_COORD 1e12 safe range, finite extents, zero-length dims refused, hatch text islands, io read error codes (file.*). Next W5 (after W3): QA1-014 end to end (cmd/file.rs read_bytes -> EngineError with code, ErrorInfo.reason, files.ts maps file.* codes), finite.rs range check for MOVE/SCALE/COPY, Session::execute rollback on any Err, HATCH preview islands, file.rs Cmd+N/W at source, fallback prompts into annotate/modify/utility specs.
Merged 17:50: W1 (862f0b5) commands ask step by step (ask.rs), readable command names, MTEXT in-place edit protocol + minimal editor, Alt+N/Alt+W, toggle echoes. Follow-ups: file.rs Cmd+N/Cmd+W at source; move fallback prompts into annotate/modify/utility specs; GETVAR prompt; F5 feedback; docs/protocol.md rows; richer MTEXT editor; Layer States Manager dialog; QA1-028 (in W3).
Merged 16:45: Q.15 (90e4772) perf budgets + scripts/perf.sh + docs/performance.md + dialog idle preload; gate build stage now runs size budgets (306697d); follow-ups in TAREAS Q.19.

Merged 16:17: Q.11d (7c0158c) progress-aware startup, status card + Retry; root cause = slow wasm compile under load (Firefox 1.5-2.5x Chromium), plus 4 real startup bugs fixed. Follow-ups: smoke/csp/pwa specs still use their own 30 s engine waits (move to waitForEngineReady); Q.15: start the wasm compile earlier, register the service worker after engine ready, shrink the 24 MB dev module.

Next wave (from the 2026-11-04 QA1 audit; dispatch as slots free, max 2 build-heavy, disjoint ownership):
- W1 cad-interaction-engineer (opus): QA1-004 interactive forms (layer.current, laymcur, layiso, limits, base, datalink, import, export), QA1-008 HATCH typed numbers, QA1-009 MTEXT editor engine+protocol, QA1-013 + start echo internal ids, QA1-020 Ctrl+N reserved (keymap/menus/help), QA1-027 toggle feedback. Owns crates/engine/src/{lib.rs,cmd/layer*,cmd/hatch.rs,cmd/draw.rs,cmd/help.rs,cmd/exchange.rs,cmd/blocks.rs,cmd/table/breaks.rs,cmd/inquiry*,mtext_edit.rs}, crates/protocol/**, workbench shortcuts/keymap.ts, menus/model.ts, contextmenu/model.ts, dialogs/runCommand.ts, dialogs/model.ts. Flip qa1-commands specs.
- W2 cad-geometry-engineer (opus): QA1-015 NaN/negative radius dropped with a count, QA1-023 huge values/extents, QA1-029 zero-length dimension guard, QA1-030 text islands in hatch. Owns crates/io/src/dxf_read.rs, crates/dxf/**, crates/doc/src/lib.rs, crates/engine/src/cmd/annotate.rs, crates/engine/src/cmd/hatch/**, crates/geom/**.
- W3 frontend-engineer (sonnet) after Q.11d merges (overlaps engine/ and canvas/): QA1-005 Help items silent + stale spec paths, 006, 010 truncation, 012, 014 copy, 016, 018, 021, 024, 028, page title, New actions via `new {locale}`, New drawing setup dialog.
- W4 gpu-renderer-engineer (opus) after Q.11d merges: QA1-001 WebKit blank canvas (GPU failed state surfaced, fallback or message), QA1-022 pan.
- Q.8 onboarding (start page samples from tools/samples English drawings + first-drawing tour) after W3.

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

## Added 2026-12-25 11:55
- P11.55 services in 3D from the plan: agent `a661c8c08a271486d` (cad-geometry-engineer, opus), branch agent/P11.55; piece 1 (floor levels and heights) is joined as soon as it is green, next engine.
- P11.56 menus and pointer over an open drawing: agent `a8ea034a8f65d1415` (cad-interaction-engineer, opus), branch agent/P11.56.
- P15.16b (`a80f985b2eb581866`) has a second correction: files that a drawing names outside its folder.
- When P11.55 is right: put pipes, ducts and wiring back on the README.
- 12:58: P15.2b ready at f84ea5f1, attacked once more by `a9756373e2ecb512c` (security-auditor, has not seen it), then joined; its author `aaebdd17947a5c7e9` has finished. join18 holds the correction of formulas in tables (233ffd6a); next engine (26) = that + files named by a drawing (P15.16b) + first corrections of P11.55. `tools/later.sh` changes who goes first in the queue.
- 13:27: P15.16d `a7758d457375ae537` finished (report in TAREAS); P15.16f `ade26472ee42baa6c` (security-auditor) attacks the page in a browser; `a9756373e2ecb512c` got the open attacks over the wire. join18 also holds the bounded wait of `scripts/control.py`.
- 13:42: engine 26 is being built in the join worktree (`tools/e20.sh`, tests `tools/j26.sh`): formulas, files of other folders, heights of P11.55. P15.18 `ae1fc76453db38ca2` finished (fb6316f2): join it for engine 27, not while 26 builds.

## PAUSED by the owner on 2026-12-25 (weekly usage nearly used up). Start again only when the owner says so.
Resume each agent with SendMessage to its id (it keeps its context); nothing is cancelled. What each was doing:
- P11.55 `a661c8c08a271486d`: piece 1 joined in join18; next: commit of the real unit (yes given to clipboard, insert_file, dxf_model3d, layout/scale), proof against the old code, then piece 2 (networks that hold together).
- P11.56 `a8ea034a8f65d1415`: one commit with only the two proven faults (pointer, layers) for the orchestrator to join; then the sweep, a submenu under its own menu, 22 native tooltips, card in the split view.
- P15.14a `ac0203d3e8331a706`: turn r4.sh stopped (tests of io and dwg, both modules, web build, the owner's file in the browser): start it again; table with several parts in one cell to be proven.
- P15.16b `a80f985b2eb581866`: two small reruns of 5935d6ed, rule for the local MCP (folders only by the person), then the hunt for faults.
- P15.5c `a337109b0ea4dc2ef`: cost per step measured well, notice when there is no room, open browser tests, then one hash for all pieces.
- P15.5e `a8bbafdc36608d81c` (78c54fd2): rest of the defences, one round on the real disk; attacker `a84e71e12d86e44ca` looks at points 1 to 3.
- P15.2b (f84ea5f1) attacker `a9756373e2ecb512c`: build and live attacks on the wire still to run.
- P15.16c `afe70528e463d5d54`: invented crowd and raw requests. P15.16f `ade26472ee42baa6c`: page in a real browser, just begun.
- Orchestrator: engine 26 stopped while building in the join worktree (branch join18, everything committed): run `tools/e20.sh render trace pdf engine` and `tools/j26.sh` again, then browser tests, then deliver. After it join P15.18 (fb6316f2) for engine 27. The owner's BidCad still runs engine 25.
- Closed at the pause: test database `bidcad-test-db-attack4` (its agent makes a new one), two page servers of P11.56, `backup.sh` of P15.16b. Unsaved edits stay in the working copies of the agents: delete none of them.
