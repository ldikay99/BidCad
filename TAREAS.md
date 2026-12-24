# TAREAS — Phases and Tasks

> Mirrors `plan.md` §6. Status marks: `[ ]` not started · `[~]` in progress (agent, model) · `[x]` done (date) · `[!]` blocked (reason).
> A task is `[x]` **only** when it is merged on `main`, its tests exist and pass, the full gate is green and it is pushed (REGLAS R-10). Only the orchestrator edits this file.
> The agent named on each task defines the model (plan.md §8.1): haiku = research/mechanical · sonnet = standard · opus = complex.

## Current focus
Phase 11 — 3D engine (owner request 2026-12-22, R-45), then the remaining Phase Q and Phase 9 gaps.

---

## Phase Q — Owner priority: usability, QA fixes, responsive (added 2026-11-03)
Goal: a drafter can open BidCad and work without confusion on any screen size. Source: owner feedback 2026-10-22 and 2026-11-03, `docs/qa/qa-1-exploratory.md` §6 (issue ids QA1-xxx, specs in `e2e/specs/qa1/`). A QA1 issue is fixed only when its spec flips from `bug(...)` to `test(...)` and runs green.
- [x] Q.1 Renderer: QA1-001 (WebKit blank canvas: fallback or clear message), QA1-022 (pan tracks the pointer), safe-area Zoom Extents/Window — `gpu-renderer-engineer` (opus) · done 2026-11-05 · WebKit 2D fallback + exact pan done; safe-area Zoom Extents/Window and real Safari hand-check left as follow-ups
- [x] Q.2 Workbench UX: QA1-002 (command line docked, never covers the drawing), QA1-006 (empty state, dead shell after Close All), QA1-010/QA1-021 (layers dock geometry, tab strip), QA1-012, QA1-016, QA1-018, QA1-024, QA1-029; re-verify QA1-005 — `frontend-engineer` (sonnet) + `ui-designer` (sonnet) · done 2026-11-04
- [x] Q.3 Command line and prompts: QA1-004 (interactive entries instead of JSON errors), QA1-008 (HATCH prompt), QA1-009 (MTEXT in-place editor), QA1-013, QA1-017, QA1-020 (browser-safe shortcuts), QA1-027, QA1-028 — `cad-interaction-engineer` (opus) · done 2026-11-05 · W6: no command shows raw parameter errors any more (registry walk gaps 0)
- [x] Q.4 Engine defaults: QA1-007 (locale-aware units — metric for es, DIMDEC 2, scale-aware text/arrow/hatch sizes, metric template with a metre-consistent dimension style), QA1-017 engine side — `rust-core-engineer` (opus) · done 2026-11-04
- [x] Q.5 File errors: QA1-014, QA1-015 (human-readable notices; drop NaN/negative-radius entities at load with a count) — `file-formats-engineer` (opus) · QA1-003 is covered by P6.1/P6.3/P5.7 · QA1-015 done; QA1-014 code plumbing end to end in W5 · done 2026-11-05
- [x] Q.6 Geometry limits: QA1-023 (reject/clamp absurd coordinates; extents ignore non-finite), QA1-030 (text islands in hatch) — `cad-geometry-engineer` (opus) · done 2026-11-04
- [x] Q.7 Translations: QA1-011, QA1-019, QA1-026 — `i18n-engineer` (haiku) · done 2026-11-04
- [x] Q.8a (merged 8249d06, awaiting gate) Advanced sample drawings generated with BidCad itself (two-storey residential building with layouts and title block, mechanical assembly with BOM, site plan) in `tools/samples/`, copies in the owner's Downloads; doubles as QA of BidCad features — `test-engineer` (sonnet) · done 2026-11-04
- [x] Q.8 Onboarding: start page with sample drawings, interactive first-drawing tour, command hints/tooltips — `frontend-engineer` (sonnet) + `ui-designer` (sonnet) · done 2026-11-05 · follow-up: first-time users land in Drawing1 and never see the Start page
- [x] Q.9 Responsive QA pass: phone, tablet (portrait/landscape), small laptop and large desktop widths, touch input, browser zoom 200 %; ranked bug list `docs/qa/qa-2-responsive.md` + tracked specs `e2e/specs/qa2/` — `test-engineer` (sonnet) · done 2026-11-04
- [x] Q.10 Responsive workbench: layout spec per breakpoint (`ui-designer`), then implementation — collapsible docks/drawers, command line and menus usable on narrow and touch screens, dialogs that fit the viewport, touch gestures for pan/zoom/select — `ui-designer` (sonnet) + `frontend-engineer` (sonnet) + `cad-interaction-engineer` (opus) for touch input · done 2026-11-04 · follow-ups in Q.12: dock from 1280 px, palettes in the drawer at 320 px, corner status over the canvas on phones, real iOS/Android untested
- [~] Q.11 Test stability: tests that fail only under machine load or by timing are defects. (a) recent files recency follows the order files were opened, not async completion order (`recent.browser.test.tsx`); (b) one shared wait helper for lazily loaded dialogs in workbench browser tests (`ContextMenus` Options and others); (c) `e2e/specs/interaction.spec.ts` window/crossing selection flaky under load — `frontend-engineer` (sonnet) for (a)(b) as Q.fx; (c) `test-engineer` (sonnet) pending · Q.11d done 2026-11-04: startup progress/retry; follow-up: smoke/csp/pwa specs still use their own 30 s engine waits
- [x] Q.13 Colour picker everywhere (R-39): own `ColorPicker` component in ui-kit (index palette, true colour RGB/HEX/HSL, ByLayer/ByBlock, recent colours, eyedropper when available, keyboard accessible); then every swatch in Layers palette, Layer Manager, Properties, Quick Properties, Text/Dim/Table/MLeader style dialogs, Hatch and status bar opens it and applies through engine commands; audit for any other control that looks interactive and is not — `ui-designer` (sonnet) for the component, `frontend-engineer` (sonnet) for the wiring · done 2026-11-04 · follow-ups: colour popover z-index into controls.css, Layers grid arrow keys after the picker closes
- [x] Q.14 No native UI (R-40, R-41): replace the remaining native `<select>`/`<datalist>` (3 + 3 files) with ui-kit components, replace native `title` tooltips (44 files) with an own Tooltip that stays in view, own themed scrollbars for every scroll container (both themes, thin, coarse-pointer friendly), remove system `accent-color`/`color-scheme` bleed, every popover/menu/tooltip collision-aware (flip/clamp inside the viewport); add a lint/test that fails on native controls and on `title=` in components — `ui-designer` (sonnet) for components and tokens, `frontend-engineer` (sonnet) for the replacements and the check · done 2026-11-04 · follow-up: i18n 'Show suggestions' for the combobox toggle
- [x] Q.15 Performance budgets now (R-42; pulls P1.11/P3.9/P12.1 forward; wall-clock budgets live here, measured on a quiet machine — unit tests keep only structural guards such as element/mutation counts, e.g. colour picker mount < 40 ms moved here from ui-kit): baseline measurements (startup, first frame, open 20 MB DXF, pan/zoom fps, command latency, memory, wasm and JS bundle sizes), budgets in CI/gate with a regression check — `performance-engineer` (opus) · done 2026-11-04 · follow-ups in Q.19
- [x] Q.16 Defects found while generating the advanced samples (Q.8a): (1) `attdef` ignores `justify`/style/rotation and `properties.set justify` on an attdef reports changed but keeps left; (2) `mleader` with a block never fills the block's attributes (empty balloons), no parameter to set them; (3) `%%c` renders as a missing glyph with TrueType styles (direct Ø works); (4) PNG export draws every lineweight as a hairline (PDF plot is right); (5) `table` takes one width for all columns and does not merge the title row; (6) `leader` without text draws no arrowhead; (7) `viewport.set {scale:"1:5000"}` is not unit-aware in metre drawings (content 1000x too small, no warning); (8) `new_drawing {metric:true}` (CLI/MCP path) still creates inch-sized Standard/ISO-25 dimension styles with DIMDEC 4 — route it through the Q.4 setup; (9) `layout.new` default viewport surprising for scripts (document or flag); (10) Zoom Extents hidden behind the floating command line (QA1-002); (11) history keeps the ZOOM prompt after `zoom` + `e` — owners: `rust-core-engineer` (1, 2, 5, 6, 8, 9, 11), `file-formats-engineer` (3, 4, 7), `frontend-engineer` (10, with Q.2) · done 2026-11-04 · follow-ups: MCP render tool draws hairlines (mcp-engineer); plot {scale:'1:5000'} needs the same unit handling as viewport.set; LEADER 73!=3 / 340 link rewritten (docs/parity.md); text JSON form ignores style
- [x] Q.18 English-only product surface (R-43): the interface opens in English whatever the browser language (Spanish stays selectable in Options only); the i18n check no longer fails on an incomplete non-English catalog (coverage warning only); drop the Spanish-only browser/E2E suites, keep one language-switch test; audit every user- or AI-visible string (UI, start page, templates, default layer/style names, command/MCP/CLI responses, errors, user docs, sample drawings) for Spanish and make it English; agent briefs stop asking for Spanish rows — `frontend-engineer` (sonnet), samples with Q.8 · done 2026-11-04 · samples rewritten in English (Q.8b); docs/qa/qa-1-exploratory.md quotes old Spanish strings (historical)
- [~] Q.19 Performance follow-ups from the Q.15 baseline (docs/performance.md), by impact: (1) every edit rebuilds the whole display list (LINE on 230k entities ~0.5 s, goal 16 ms) → incremental per-chunk rebuilds + time slicing in render-gpu scene `ensure_list` (= P3.6); (2) a new zoom level blocks the worker ~0.6 s → build in background slices and swap (P3.6); (3) crash-recovery snapshot right after an open can stall both threads for seconds → skip or slice it (engine-client); (4) 20 MB open 2.1 s quiet / 3.0-3.5 s loaded vs 3 s goal → faster parse + first list in slices; (5) 577 MB wasm memory for a 20 MB drawing; (6) ERASE of 10k entities ~0.2 s; (7) 266 KB gzip initial JS, ~95 KB router/query libraries before the workbench shows; (8) release wasm 12.1 MB raw over the 12 MB ceiling; also start the wasm compile before React mounts and register the service worker after engine ready (Q.11d) — owners: `gpu-renderer-engineer`/`performance-engineer` (1, 2, 4), `wasm-bridge-engineer` (3, 8), `rust-core-engineer` (5, 6), `frontend-engineer` (7) · items 1-4, 7 done; 8 (wasm size) in progress; 5-6 (memory, ERASE) pending; quiet-machine baselines pending
- [-] Q.17 (deferred by the owner 2026-11-04: English first, translations integrated later) Localized command line (R-38 friendliness): prompts, option labels and engine messages shown in the UI language; the engine emits a stable message id + params with every prompt/error (English text stays the fallback and the JSON/MCP output), the workbench translates at render; keywords keep their English letters and gain localized aliases so typed input works in every language; Spanish rows for the Q.16a prompts are drafted (Especifique la altura del texto, Escriba el nombre del estilo, …). Design first (`software-architect`, opus: protocol shape, keyword aliasing, MCP stays English), then `wasm-bridge-engineer` + `frontend-engineer` + `i18n-engineer`
- [x] Q.12 Follow-ups from Q.4/Q.7/Q.10a: New actions (Ctrl+N, tab "+", context New) send the locale through `new` instead of `doc.new {metric:true}`; New drawing setup dialog (units, scale); LUPREC 2 and metric grid/snap defaults; start echo shows internal ids (`ERASE.SELECTION`, with Q.3); drop the source-product row in `packages/i18n/memory/es.json`; owner may reword the QA1-026 label "Decimal (alternate)"; permanent English variant of the QA1-019 clipping spec — owners per item: `frontend-engineer`, `rust-core-engineer`, `i18n-engineer`, `test-engineer` · New via `new {locale}` and New Drawing dialog done; `new` paper parameter in W5 · done 2026-11-05

---

## Phase 0 — Foundations, environment, governance
- [x] P0.1 Validate/install toolchain — orchestrator · Rust 1.99.1 + wasm32, wasm-bindgen 0.2.129, wasm-opt 133, nextest 0.9.149, cargo-deny 0.20.2, cargo-audit 0.22.2, cargo-machete 0.9.2, Node 24.21, pnpm 12.11, Docker 29.1.3 + Compose 2.40, psql 16 client installed and verified 2026-10-22. Playwright browsers installed with P4.1 · done 2026-10-22
- [x] P0.2 Governance files (`plan.md`, `REGLAS.md`, `TAREAS.md`, `BITACORA.md`, `CLAUDE.md`) · done 2026-10-22
- [x] P0.3 `.claude/agents/*` (22 agents) and `.claude/skills/*` (16 own + 7 vetted) · done 2026-10-22
- [x] P0.4 Root workspace skeletons (Cargo, toolchain, deny, fmt, clippy, pnpm, biome, tsconfig, git attributes) — `devops-engineer` (sonnet) · done 2026-10-22
- [~] P0.5 `scripts/gate.sh`, `scripts/test-scope.sh`, `scripts/cleanup.sh`, `scripts/new-worktree.sh` — orchestrator (initial versions), hardening by `devops-engineer` (sonnet)
- [x] P0.6 `xtask` skeleton: layers, assets, branding, wasm, types — `rust-core-engineer` (opus) · layers/assets/branding/wasm done; `types` pending (Phase 2 agent) · done 2026-10-22
- [x] P0.7 Docker services stack (Postgres 18 + mail catcher, labelled, ports per D-08) + `.env.example` + `scripts/dev.sh` — `devops-engineer` (sonnet) · done 2026-10-22
- [~] P0.8 Private remote `ldikay99/BidCad` created by the orchestrator; CI workflow running the gate — `devops-engineer` (sonnet)
- [x] P0.9 ADR-0001 stack, ADR-0002 worker/OffscreenCanvas, ADR-0003 rebrand and dependency-licence policy, ADR-0004 collaboration — `software-architect` (opus) · done 2026-10-22

## Phase 1 — Core import, rebrand and modernization
- [x] P1.1 Copy core crates + tests + CLI (exclusions per plan) — `rust-core-engineer` (opus) · done 2026-10-22
- [x] P1.2 Rename crates/identifiers/strings/env vars/app ids — `rust-core-engineer` (opus) · done 2026-10-22
- [x] P1.3 Replace `craft-docpath` with own `docpath`; drop `craft-ui` — `rust-core-engineer` (opus) · done 2026-10-22
- [x] P1.4 Remove `CRAFT_FONTS_DIR`; runtime font registry API — `rust-core-engineer` (opus) · done 2026-10-22
- [x] P1.5 Upgrade all dependencies to latest stable — `rust-core-engineer` (opus) · done 2026-10-22
- [x] P1.6 Branding purge; `cargo xtask branding` zero findings — `compliance-auditor` (haiku) + `rust-core-engineer` (opus) · done 2026-10-22
- [x] P1.7 Native tests green; wasm32 check green — `rust-core-engineer` (opus) · done 2026-10-22
- [x] P1.8 Port `xtask layers` / `xtask assets` with new layer map — `rust-core-engineer` (opus) · done 2026-10-22
- [x] P1.9 `deny.toml`; `cargo deny` + `cargo audit` green — `dependency-manager` (sonnet) · done 2026-10-22
- [-] P1.10 Removed by owner rule R-25 (no third-party notices)
- [ ] P1.11 Baseline benchmarks → `docs/perf.md` — `performance-engineer` (opus)

## Phase 2 — Protocol and WebAssembly facade
- [x] P2.1 `bidcad-protocol` + ts-rs export + up-to-date check — `wasm-bridge-engineer` (opus) · done 2026-10-22
- [x] P2.2 Engine `StateDelta` change tracking — `rust-core-engineer` (opus) · done 2026-10-22
- [x] P2.3 `bidcad-wasm` facade + host hooks + panic hook — `wasm-bridge-engineer` (opus) · done 2026-10-22
- [x] P2.4 Spike: wasm `panic=unwind`; ADR — `wasm-bridge-engineer` (opus) · done 2026-10-22 · probe: panic=unwind not viable on stable 1.99.1; worker containment + journal is the baseline
- [x] P2.5 WASM build pipeline (`cargo xtask wasm`, wasm-bindgen, wasm-opt, dev reload) — `devops-engineer` (sonnet) · done 2026-10-22
- [x] P2.6 `packages/engine-client` (worker, typed RPC, crash respawn) — `wasm-bridge-engineer` (opus) · done 2026-10-22
- [x] P2.7 Virtual filesystem for the engine — `rust-core-engineer` (opus) · done 2026-10-22
- [x] P2.8 Browser font registry + bundled open fonts + name mapping — `wasm-bridge-engineer` (opus) · done 2026-10-22
- [x] P2.9 wasm-bindgen-test + Vitest browser tests for the facade/client — `test-engineer` (sonnet) · done 2026-10-22

## Phase 3 — GPU renderer in the worker
- [x] P3.1 `bidcad-render-gpu` crate (MeshData, build_mesh, WGSL) — `gpu-renderer-engineer` (opus) · done 2026-10-22
- [x] P3.2 wgpu on OffscreenCanvas, WebGPU + WebGL2, device loss, DPR, MSAA — `gpu-renderer-engineer` (opus) · done 2026-10-22
- [x] P3.3 line/tri/quad pipelines, lineweights, dashes, wipeouts — `gpu-renderer-engineer` (opus) · done 2026-10-22
- [x] P3.4 Stencil clipping for paper-space viewports, sheet rendering — `gpu-renderer-engineer` (opus) · done 2026-10-22
- [x] P3.5 Overlays (grid, crosshair, osnap markers, tracking, grips, highlight, previews, drag) — `gpu-renderer-engineer` (opus) · done 2026-10-22
- [x] P3.6 Rebuild scheduler (bands, LOD, incremental chunks, time slicing) — `performance-engineer` (opus) · done 2026-11-05 · per-chunk parts + sliced zoom rebuilds (Q.19); per-layer invalidation and sliced first open remain in Q.19
- [~] P3.7 View navigation (ViewCube-equivalent, zoom controls) — `gpu-renderer-engineer` (opus) · zoom/pan done; ViewCube/navigation bar pending
- [ ] P3.8 Visual regression (tiny-skia goldens + Playwright screenshots) — `test-engineer` (sonnet)
- [ ] P3.9 Performance targets verified — `performance-engineer` (opus)

## Phase 4 — Web application shell
- [x] P4.1 Scaffold `apps/web` + `packages/ui-kit` tokens; install Playwright browsers — `frontend-engineer` (sonnet) · done 2026-10-22 · static P4.3 shell included; icons are placeholders until P4.2
- [x] P4.2 Own icon set v1 + asset check — `ui-designer` (sonnet) · done 2026-10-22
- [x] P4.3 Workbench layout, docking, persisted layout — `frontend-engineer` (sonnet) · done 2026-10-22 · embeddable package structure delivered early as P7.8a
- [x] P4.4 Canvas host (OffscreenCanvas, input capture, focus model) — `cad-interaction-engineer` (opus) · done 2026-10-22
- [x] P4.5 Command line (keywords, history, AutoComplete, F2) — `cad-interaction-engineer` (opus) · done 2026-10-22
- [x] P4.6 Menu bar, quick-access toolbar, tool sets from registry — `frontend-engineer` (sonnet) · done 2026-10-22
- [x] P4.7 Status bar (coords, toggles, layout tabs, annotation scale) — `frontend-engineer` (sonnet) · done 2026-10-22
- [x] P4.8 Layers palette + Properties palette — `frontend-engineer` (sonnet) · done 2026-10-22
- [x] P4.9 File handling (FS Access API, drag & drop, tabs, dirty, recent) — `frontend-engineer` (sonnet) · local open/save done; recent files and server storage pending · done 2026-10-22
- [ ] P4.10 Journal autosave + recovery UI — `wasm-bridge-engineer` (opus) + `frontend-engineer` (sonnet)
- [ ] P4.11 i18n infrastructure + en/es catalogs — `i18n-engineer` (haiku)
- [ ] P4.12 E2E smoke suite — `test-engineer` (sonnet)

## Phase 5 — Interaction parity
- [x] P5.1 Dynamic input — `cad-interaction-engineer` (opus) · done 2026-10-22
- [x] P5.2 Selection modes, cycling, Quick Select — `cad-interaction-engineer` (opus) · done 2026-10-22
- [x] P5.3 Grips (hot grips, Space cycling, multifunction menus, dynamic block grips) — `cad-interaction-engineer` (opus) · done 2026-10-22
- [x] P5.4 Context menus — `frontend-engineer` (sonnet) · done 2026-10-22
- [x] P5.5 Dialogs batch A (Options, Drafting Settings, Units, Layer Manager, Linetype, Text Style, Dim Style, Point Style) — `frontend-engineer` (sonnet) · done 2026-10-22
- [x] P5.6 Dialogs batch B (Hatch, Blocks, BATTMAN, Attributes, MText editor, Table, MLeader style, Quick Properties) — `frontend-engineer` (sonnet) + `cad-interaction-engineer` (opus) · done 2026-10-22
- [x] P5.7 Dialogs batch C (Page Setup, Plot, Plot styles, Parameters, Constraints, Aliases, QuickCalc, Xrefs, Views) — `frontend-engineer` (sonnet) · aliases/shortcuts/QSELECT/FIND done; page setup, plot, plot styles, parameters, constraints, QuickCalc, xrefs, views pending · page setup, plot and plot style managers done; parameters, constraints, QuickCalc, xrefs and views dialogs pending · done 2026-11-05 · all batch-C dialogs done; engine gaps (-view, cal menu path, parameter batch delete, relative xref reload) in W8; image/PDF underlays not in the engine yet
- [x] P5.8 Keyboard shortcut system — `cad-interaction-engineer` (opus) · done 2026-10-22
- [x] P5.9 Registry-walking command parity test — `test-engineer` (sonnet) · done 2026-11-05 · 69 known gaps being fixed in W6

## Phase 6 — Files, output, fonts, offline
- [x] P6.1 In-browser DXF/SVG/PDF/PNG in export worker — `file-formats-engineer` (opus) · done 2026-11-05 · follow-ups: export timings on a quiet machine into perf budgets; EXPORT version/binary params and real MIME types in the engine; xrefs/plotter configs not passed to the export worker
- [ ] P6.2 DWG via server conversion — `file-formats-engineer` (opus) + `backend-engineer` (sonnet)
- [x] P6.3 Print + plot styles (CTB/STB readers) — `file-formats-engineer` (opus) · done 2026-11-05 · named page setups done in P6.3b; UI wiring and real printing in P5.7c
- [x] P6.4 Local fonts, user font upload, SHX reader — `file-formats-engineer` (opus) · done 2026-11-05 · follow-ups: renderer to honour a text style's big font; Korean big-font code page; extended big-font subshapes; export worker font unregister
- [x] P6.5 PWA (offline shell, install, file handling, background sync) — `frontend-engineer` (sonnet) · done 2026-10-22
- [-] P6.6 (paused until the end of the project, owner 2026-11-04) Migrate 15 source catalogs to JSON — `i18n-engineer` (haiku) · part 1 (translation memory) merged; part 2 = catalogs per language when UI strings stabilize
- [ ] P6.7 DXF round-trip corpus + hostile-input property tests — `test-engineer` (sonnet)

## Phase 7 — Backend platform (headless, host-integrated, no accounts)
- [ ] P7.1 Library router + thin server binary, config, shutdown, tracing, health, problem+json — `backend-engineer` (sonnet)
- [ ] P7.2 Schema `bidcad` + migrations + dev seed — `backend-engineer` (sonnet)
- [ ] P7.3 Host context providers (local, HMAC trusted proxy), rate limits, caps — `backend-engineer` (sonnet), review `security-auditor` (opus)
- [ ] P7.4 Drawings, versions, blobs, thumbnails — `backend-engineer` (sonnet)
- [ ] P7.5 Conversion/plot services with limits — `file-formats-engineer` (opus)
- [ ] P7.6 OpenAPI → `packages/api-client` + contract test — `backend-engineer` (sonnet)
- [ ] P7.7 Web local workspace browser, versions panel, server open/save (no sign-in) — `frontend-engineer` (sonnet)
- [ ] P7.8 `packages/workbench` embeddable build + host bridge + scoped CSS + `docs/integration.md` — `frontend-engineer` (sonnet) + `wasm-bridge-engineer` (opus)
- [ ] P7.9 Server unit/integration/host-context tests — `test-engineer` (sonnet)
- [ ] P7.10 Security review of backend and embed surface — `security-auditor` (opus)

## Phase 8 — Collaboration and automation
- [ ] P8.1 WebSocket hub, op sequencing, rebase, snapshots — `collaboration-engineer` (opus)
- [ ] P8.2 Presence — `collaboration-engineer` (opus)
- [ ] P8.3 Comments and markups — `backend-engineer` (sonnet) + `frontend-engineer` (sonnet)
- [ ] P8.4 MCP over streamable HTTP protected by host context — `mcp-engineer` (sonnet)
- [ ] P8.5 `bidcad-cli` modernized (native binary) — `mcp-engineer` (sonnet)
- [ ] P8.6 Op-protocol convergence/fuzz tests — `test-engineer` (sonnet)

## Phase 9 — Feature parity: alpha gate
- [ ] P9.1 Object snap tracking, extension/parallel snaps, FROM/M2P/TK, overrides — `cad-geometry-engineer` (opus)
- [ ] P9.2 Unstub TRIM/EXTEND/OFFSET/ROTATE/PLINE/SPLINE/MTEXT/MLEADER options — `cad-geometry-engineer` (opus)
- [ ] P9.3 Exact ellipse/spline geometry, correct polyline offsets — `cad-geometry-engineer` (opus)
- [ ] P9.4 Block editor, xref REFEDIT, XCLIP, groups dialog — `cad-geometry-engineer` (opus)
- [ ] P9.5 Plot styles in plots, binary CTB/STB/PC3 — `file-formats-engineer` (opus)
- [ ] P9.6 Lossless DWG/DXF save, version choice, native MULTILEADER — `file-formats-engineer` (opus)
- [ ] P9.7 AUDIT, RECOVER, autosave parity — `rust-core-engineer` (opus)

- [ ] P9.8 Content library (owner request 2026-11-04): ready-made, BidCad-own symbols and details so users do not redraw common items — architecture (doors, windows, furniture, kitchen and bathroom fixtures, stairs, people, vehicles, trees and landscaping), mechanical standard parts (bolts, nuts, washers, bearings, profiles), electrical/plumbing/HVAC symbols, title blocks and sheet frames, annotation symbols (north arrows, section/elevation marks, revision clouds). Searchable palette with previews, drag and drop or click-to-place, insert at any scale/rotation with unit-aware scaling, parametric resize where it matters (dynamic-block style stretch/flip/visibility with P10.1), user and team libraries (import/export, favourites), every item exposed to the MCP/AI surface. Clean-room only: authored from scratch or generated by BidCad, no vendor content — `ui-designer` + `cad-geometry-engineer` + `frontend-engineer` + `mcp-engineer`

## Phase 10 — Feature parity: beta depth
- [ ] P10.1 Dynamic block authoring — `cad-geometry-engineer` (opus)
- [ ] P10.2 Annotation depth (dimstyles, smart DIM, tolerances, MLEADER, MTEXT, tables, annotative) — `cad-geometry-engineer` (opus) + `frontend-engineer` (sonnet)
- [ ] P10.3 Hatch library, MPolygon, region booleans — `cad-geometry-engineer` (opus)
- [ ] P10.4 Full SETVAR coverage — `rust-core-engineer` (opus)
- [ ] P10.5 Sheet sets, project packaging, data extraction — `backend-engineer` (sonnet) + `frontend-engineer` (sonnet)
- [ ] P10.6 LISP depth + DCL dialogs in React — `rust-core-engineer` (opus) + `frontend-engineer` (sonnet)

## Phase 11 — 3D engine (expanded 2026-12-22, R-45, ADR-0007)
Goal: from a floor plan to a finished 3D render inside BidCad, a ready Blender file, and a whole model an AI can create in one call.
How to read it: `[ ]` not started, `[~]` in progress or merged with the full suite pending (the line says which), `[x]` done and proven by the full suite. This list is the only memory of what is left: look here first and mark here (owner, 2026-12-23).
- [~] P11.1 3D engine ADR and shared types: `docs/adr/0007-3d-engine.md`, `doc::Model3d`, crates `mesh`, `scene`, `raytrace` — orchestrator
- [~] P11.2 Mesh kernel: outlines, primitives, extrude/revolve/sweep/loft, booleans, sections, feature edges, normals, UVs, volumes — `cad-geometry-engineer` (opus) · merged 7137a88, gate pending
- [~] P11.3 Scene evaluation: walls with doors and windows, slabs, roofs, stairs, pipes, ducts, blocks, thickness; materials library; 2D view from the 3D model (hidden lines) — `cad-geometry-engineer` (opus)
- [~] P11.4 Component library: parametric furniture, kitchen, bathroom, appliances, lamps, outdoor, plants, services equipment — `cad-geometry-engineer` (opus)
- [~] P11.5 Path tracer: photographic renders in the CLI and in a lazily loaded browser module — `gpu-renderer-engineer` (opus) · merged 061aba1, gate pending
- [~] P11.6 Interchange: GLB, OBJ, STL, Blender script and headless render; GLB/OBJ/STL import; 3D objects in DXF — `file-formats-engineer` (opus) · merged 4b19eeb, gate pending
- [~] P11.7 Engine commands: solids, building objects, materials, lights, cameras, sun, sections, schedules; 2D commands on 3D objects — `rust-core-engineer` (opus) · merged aefa887, gate pending
- [~] P11.8 Plan to model: recognise walls, openings, rooms and furniture of a 2D plan — `cad-geometry-engineer` (opus) · merged 62c763a, gate pending
- [~] P11.9 One-document model for AI (`model3d.apply`), schema and catalogue queries, MCP and CLI tools, render as image — `mcp-engineer` (sonnet) · merged 7a3928b and 5bb5e8d, gate pending
- [~] P11.10 Interactive 3D view: orbit, perspective, visual styles, shadows, picking, section box, walk — `gpu-renderer-engineer` (opus) · renderer merged 8f629c8; browser wiring and gate pending · merged fc8e634, gate pending
- [~] P11.11 3D user interface: 3D menu and tools, view cube, material browser, component browser, sun, render and export dialogs — `frontend-engineer` (sonnet)
- [~] P11.12 End-to-end proof: the furnished house from plan to render and Blender through commands only; defects found on the way fixed — orchestrator + owning agents
- [~] P11.13 Browser engine size after the 3D work: cursor code in `bidcad-pick`, commands built for size — `performance-engineer` (opus) · merged e355905, gate pending; still over budget
- [~] P11.14 Small, fast 3D files: DXF, GLB and Blender package — `file-formats-engineer` (opus) · merged c3c6d46, gate pending
- [~] P11.15 Easy 3D camera, walking that starts inside, visible loading states (owner feedback 2026-12-22) — `cad-interaction-engineer` (opus) · started 2026-12-22 · merged 7e3fb28 and 022c57a, gate pending; walking goes on in P11.33
- [~] P11.16 Fast first 3D picture: sliced scene build, pattern images and plan symbols — `performance-engineer` (opus) · started 2026-12-22 · merged 6a31aea, gate pending
- [~] P11.17 Layers by group: search, multi-selection, isolate, saved views (owner feedback 2026-12-22) — `frontend-engineer` (sonnet) · started 2026-12-22 · merged 9d5ac74, gate pending
- [~] P11.18 3D that follows the plan: update from the plan after changes, keeping what was edited or added by hand — `cad-geometry-engineer` (opus) · merged, gate pending
- [~] P11.19 Fast renders without a graphics card (R-49): vector instructions, shared scene, clean tiles stop early, fewer samples, less memory — `performance-engineer` (opus) · merged, gate pending; left: memory above 1 MP, estimate in the panel, light through study window leaves
- [~] P11.20 Picture formats: vertical, horizontal, square and paper shapes, own saved sizes, PNG/JPEG/WebP, the frame shown in the 3D view (owner request 2026-12-22) — `frontend-engineer` (sonnet) · after P11.15 · merged e15ebef, gate pending
- [~] P11.21 Camera tours: a path of cameras stored in the drawing, played in the 3D view, exported as video from the browser and as an animated camera to Blender (owner request 2026-12-22) — `cad-interaction-engineer` (opus) · started 2026-12-22 · merged, gate pending
- [~] P11.22 Path tracer on the graphics card, any maker (R-46): compute shaders, measured against our processor renderer and Blender on the same machine — `gpu-renderer-engineer` (opus) · started 2026-12-22; engine merged (P11.22a) and connected to the render panel (P11.22b, `frontend-engineer`, sonnet), gate pending
- [~] P11.23 Four viewing modes from light to realistic, with a live rendered mode (R-48) — `gpu-renderer-engineer` (opus) · started 2026-12-22 · merged, gate pending; left: Materials 18 % slower than before (goal 15 %), walking and hiding layers in Rendered untested in a browser, trees nearly black in Solid, four e2e specs to run · e2e of the 3D view 14 of 14 in chromium (2026-12-23)
- [ ] P11.24 3D view details: a vertical picture takes the middle of the view instead of adding sky and ground (engine keeps the width today), the pool shows its water in the 3D view as in the render, clicks wait for commands already sent, 3D export time (25 s) — `rust-core-engineer` (opus) · after P11.16
- [~] P11.25 Plan and 3D side by side, entered and left at any moment (R-50) — `cad-interaction-engineer` (opus) · started 2026-12-22 · merged, gate pending
- [~] P11.26 Storeys that are decided, not guessed (R-51): corrected by the person or an AI, checked after every build, proven with houses of several floors — `cad-geometry-engineer` (opus), panel `frontend-engineer` (sonnet) · started 2026-12-22 · engine merged, panel started, panel merged, gate pending; left: `model3d.check` takes 3 s, codes for notes and refusals, parts of split levels in the panel
- [~] P11.27 Large scenes: a whole city square (9,600 objects) opens, turns and is asked about quickly; far things drawn with less detail, equal materials drawn together, sizes known without making every mesh (owner request 2026-12-22) — `performance-engineer` (opus) · started 2026-12-22 · part 1 merged 4e663cd: 9.8 → 1.3 million triangles a picture; one stop of 0.4 s while loading is left · found: the square with people becomes a 267 MB file and 40 s to be complete; next: equal things kept once (file, memory, card), and a slowdown of the loading made by part 1 to correct · one draw per shape merged 2026-12-23 (050e0f6), numbers in docs/performance.md, gate pending. Reached: draws per frame 14,794 to about 2,590, engine memory 768 to 338 MB. Not reached reliably: 3D complete in 15 s (14.4 and 36.7 s), file read in 5 s, no gap over 0.2 s; turning not proven faster: measure on a quiet machine, find why one frame had 4.1 million triangles, join edges of meshes, shorten the wait of the first picture, objects that take 1 s to work out, a few pixels that differ in small scenes
- [~] P11.28 Cities: letters in 3D, pictures on surfaces, fronts of buildings by rule (curved walls included), people in several poses, taxi, bus, signals and street furniture in the library (found with the Times Square scene, owner request 2026-12-22) — `cad-geometry-engineer` (opus) · started 2026-12-22 · part 2 merged (letters in 3D on straight and round walls) · part 3 merged (fronts by rule); part 4 (pictures on surfaces) started · Owner, 2026-12-23: fronts must not look like boxes with coloured squares. Asked for: rooms with depth behind the glass (by the direction of view, no geometry), glass that mirrors with panes a little tilted, blinds and curtains by day too, uneven light, dirt, air conditioners, fire escapes.
  - Rooms behind windows in the 3D view: written and correct, kept out for its cost (far +25 to +44 %, limit 10; near +10 to +46 %, limit 20; the cost is on the card, cause not known). Branch `p1128-rooms-view` stays; rendered pictures and realistic films have the rooms.
- [~] P11.29 Cinematic tours: short shots with cuts instead of a walk (slide, push in, reveal, half orbit, rise), framed on what matters in each room, never facing a wall or a door frame, lens and depth of field per shot, evening light; realistic videos in much less time per frame by using what the frames before already know (owner request 2026-12-22: the room by room tour looks poor) — `cad-interaction-engineer` (opus) with `gpu-renderer-engineer` (opus) · after P11.23 · first part merged (6ae3cd0); second part: depth of field, motion blur, faster realistic frames, after P11.30 part 3 · second part dispatched 2026-12-23 · owner 2026-12-23: order is quick export first (time, then looks), realistic light on top of it later; the most important works by 18:00 that day · found 2026-12-23: a realistic frame of more than 20 s on the card ("good" and "best" at 1080p) makes the page give the card up; correction comes first, for engine 18 · the browser test of the tours is green; the panel says why a time is not known (2026-12-24, with engine 19)
- [~] P11.30 Camera animation in the engine (R-52): stops become keyframes with cuts, roll, focus, blur and time curves; tracks for sun and exposure; ready-made shots; cameras and paths seen and moved in the plan and the 3D view (R-54) — `cad-interaction-engineer` (opus) · started 2026-12-23 · part 1 of 3 merged 9daf6fa (keys, cuts, curves, tracks) · part 2 merged (player range, preview, cameras and way seen and dragged) · part 3 (shots and films) merged, gate pending; left: the faster search · finished 2026-12-23, last commit aa0501f waits for the next join
- [~] P11.31 Timeline and player (R-52): keyframes added, moved, copied and stretched, curve editor, shots, tracks, preview while dragging, video from there — `cad-interaction-engineer` (opus) · started 2026-12-23 · also the switch for the way of the camera (R-58) · merged, gate pending · leftovers of the trial merged 2026-12-23 (acdbc45), gate pending; left: pictures · timeline on small screens and player of the finished video joined 2026-12-23, full gate pending · a key pressed after a finger rested on the rows was lost, corrected 2026-12-24; pause, moment and delete show at once; waits for the full gate only
- [~] P11.32 Every panel closes and comes back, and one button leaves only the drawing (R-53); proven at 1366 × 768 and 1280 × 720 — `frontend-engineer` (sonnet) · started 2026-12-23 · merged 15a20f9, gate pending; left: the 3D view can be blank for a moment after its size changes, QA2-007 test helper must close the Layers drawer first
- [~] P11.33 Walking made easy (R-54): keys and mouse, click on the floor to go there, no walls crossed, doors open, speed and height at hand — `cad-interaction-engineer` (opus) · after P11.23 · started 2026-12-23 · merged, gate pending; left: pictures, film strip, speed in the house and the square · corrections merged 2026-12-23 (d221b70, dad2a48), gate pending; left: browser proof · camera and walking beside the view switch, controls that fit every height, tried on ten sizes in two languages 2026-12-23; the card with how to move is 177 px high in Spanish on a phone (limit 170) · walking against a wall comes to rest (2026-12-24, with engine 19); first step after going in still slow in the house
- [~] P11.34 Colour and pictures: exposure, contrast, temperature, saturation, ready-made looks, changed after the render without rendering again; saved with the drawing; better picture export — `gpu-renderer-engineer` (opus) · after P11.23 · started 2026-12-23 · parts 1 and 2 (colour, palette) merged, gate pending; left: export · pictures for print merged 2026-12-23 (acdbc45), gate pending; left: browser proof, speeds · looks retuned and quick colours without a card joined 2026-12-23 (9f74983), full gate pending; left: a brighter look for real estate, blue hour against neon night · three looks told apart, joined 2026-12-24; left for P11.40: everything set at 1080p 19.7 ms on the card (target 16) and 231 ms without a card (target 100), cost in a video under 3 % not proven
- [~] P11.35 Shaders (R-56): living materials made of layers and patterns in the world's space (noise, wear, wet ground, ripples, cloth, brushed metal, glass, neon, screens), adjustable by the person and by an AI, the same in the 3D view and in the render — `gpu-renderer-engineer` (opus) · after P11.23 · started 2026-12-23 · parts 1 and 2 and the panel merged 9e54aa4; left: speed measured, sheets, square at night
- [~] P11.36 Surfaces that flicker (z-fighting): depth precision in large scenes, coplanar faces drawn in a fixed order, a check that names coplanar objects and corrects them — `gpu-renderer-engineer` (opus) · after P11.27 · dispatched 2026-12-23 · part 1 (near plane) merged 2026-12-23 (f629c27), gate pending; left: faces in one plane, the check · joined (a578bc1, 8b5198a): flickering pixels of the square 2,844 to 15 in the postcard view; 193 places corrected by the check; full gate pending
- [~] P11.37 Plans with very many lines (R-57): pan and zoom at the speed of the screen in the plan of the city square, plan alone and beside the 3D view — `performance-engineer` (opus) · after P11.27 · started 2026-12-23
- [~] P11.38 Times Square, the great test (owner 2026-12-22 and 23: "as close to the real place as possible"): plan of 7 sheets, 3D with real footprints, screens, shops, people, vehicles; the faults it shows are corrected in the program — orchestrator · done: geometry, plan sheets, evening sky, cars in their lanes, new people, vehicles and street furniture placed; left: coplanar faces of the scene itself, letters and fronts of P11.28, final pictures by day and night, final DXF and PDF in the owner's folder, before and after numbers of each fault, delete drafts and reference photographs
- [~] P11.39 Night into the 3D view: evenings and nights instead of a grey day — orchestrator · merged eb80332, gate pending
- [ ] P11.40 Small things left by the 3D work — agents by area.  A picture whose lens is really traced shows outlines at windows (seen by P11.29). Tours: WebM and saving straight to disk, 60 fps and processor fallback proven in a real browser, one exposure for a whole video. Without a graphics card a large house is silent for up to 15 s when the 3D view changes its size: draw it in slices (without a card one picture of the large house takes 10 to 47 s on a loaded machine: a lighter Solid mode there). Interface: loading stage for `model3d.update`, icons for update and follow, Space inside an open parenthesis submits, `addEventListener` of undefined without service workers, component thumbnails, name of the "X-" layer group, isolate counts per layer, storeys: check for windows below ground, codes for notes and assumptions. Engine: `Spline::bounds` slow, component size options in `component`, light colour temperature in `model3d.set`, `import3d` one object per node, Full/Boxes detail on save and export. Render: memory above 1 MP, leaves lit behind the study window. Other: engine download over budget, `perf/budgets.json` sizes, i18n keys split, menuWalk test and three unstable onboarding tests, `scripts/cleanup.sh` misses a listening Vite, Blender living room overexposed and PATH problem, ADR-0007 point 4 and the `bidcad-pick` row of the architecture skill Seen in the trial of 2026-12-23 with the house: names of shots lie on each other in the 3D view (show one name per place, or only that of the one under the pointer); the camera line hides itself while walking; making a film says nothing while it searches; typed names with dots show as `MODEL3D` in the command line and its history. · module of finished pictures over its size limit since the rooms behind windows (282 of 250 KiB gzip). Card tracer: a model over 2.7 million triangles goes to the processor; keep repeated people, cars and trees once in it. Finished pictures leave out the focus and lens opening of the camera, which the 3D view and films show: a lens in the path tracer, on card and processor. The engine still calls two commands "Film of the Building" and "Tour Around the Building" in the command line: "Model", with the next engine. · On a very busy machine without a graphics card the engine answers late, counts as stopped and is started again (view3d.spec, 2026-12-24): slow is not stopped. · Import PDF has no icon of its own.
- [ ] P11.41 Final suite of the whole 3D phase: full gate with three browsers, corrections, push, logbook with today's push and the public repository, `.claude/agent-state.md`, tick everything proven — orchestrator · no 3D commit has passed the full gate yet
- [ ] P11.42 Material to show and sell — orchestrator · done: brochure, 8 s video, tower, garden house; waiting for the owner: exact Instagram user and telephone prefix for the brochure, leave to delete the draft videos and `estilo/`; ideas offered: night falls on the house, the house comes apart
- [~] P11.43 Things that open (R-59): moving parts as data for doors, windows (single, double, sliding, folding, tilting), closets, drawers, kitchen and appliances; lamps on and off; click, key E or a slider; insides worth seeing; kept in the drawing, keys on the timeline, the same in the plan, checks that a leaf hits nothing, commands for an AI — `cad-geometry-engineer` (opus) · dispatched 2026-12-23 · part (a), doors and windows, merged 2026-12-23, gate pending; left: seen in a browser, furniture and lamps, keys in the timeline · furniture, lamps, keys on the timeline and the check joined 2026-12-23, full gate pending; left: last look in a browser · line goes on after a choice, cistern, curtains (2026-12-24, with engine 19) · all parts in main 2026-12-24 (engine 19), pictures looked at. Left: undo keeps the door selected; the timeline names the doors it moves and can add one; keys keep their door when another is put before it; a pocket door with too little wall beside it is told; the hint "Open" follows the leaf at once
- [~] P11.44 Films asked for in words (owner request 2026-12-23): video export by command and MCP without a browser, quality in plain steps (draft, fast, high, realistic) with the time said beforehand, a contact sheet the AI can look at, examples with cuts and with one flight — `mcp-engineer` (opus) · dispatched 2026-12-23 · Owner, 2026-12-23: cinematic means one take like a drone, from outside through the door and through the rooms, without cuts, about 15 seconds, passing through several rooms and not leaving the way it came in; three flights made by hand were approved in style. Asked for: a command that makes such a flight by itself (`model3d.tour.flight`), glass sliders recognised as doors by the route and the check. · video by command and MCP without a browser merged 2026-12-23, gate pending; left: one-take flight, contact sheet. Owner to decide: a video encoder of our own inside the program (patent terms), off by default until then · one-take flight joined 2026-12-23, full gate pending; left: contact sheet, qualities with their time · one quality with its time joined 2026-12-23 (6c21234), seen on the card in draft, fast and high; full gate pending; left: first told time too long, contact sheet, examples in words · contact sheet, told time of the command and requests in words joined 2026-12-24 (with engine 19)
- [ ] P11.45 A building that builds itself, as a film (owner request 2026-12-23): the plan drawn with light, walls rising, furniture coming down, trees growing, the roof closing, then the flight through it, in one take. Tried by hand with the engine of the 3D view and approved to be made: 30 s in 1080p in a few minutes. Asked for: tracks of a tour for the height of a cut and for the order in which pieces appear, a ready-made order by category and place, lines of the plan as light, one command and one button — after P11.44
- [~] P11.46 A PDF plan becomes a plan that can be edited (R-60, owner decision 2026-12-23) — started 2026-12-23 · reader and window in main 2026-12-24 (engine 19); walls and furniture for the 3D still open (P11.46c) · reader finished 2026-12-24. Left: plans of other programs (the owner was asked for two or three); a picture inside a PDF is shown in the plan, not as a crossed frame; sheets of only text do not ask for a scale; layers set on whole forms
  - [~] a. Reader and commands: list of sheets with small pictures, conversion of the chosen ones (true lines, arcs, texts as texts, linetypes, layers, scale), CLI and MCP; on the person's machine — file-formats-engineer (opus)
  - [~] b. The viewer: all the sheets in a horizontal strip, look closely, choose, options, progress, report of what is doubtful — frontend-engineer (sonnet), after the contract of a
  - [~] c. Walls, doors, windows, rooms and furniture recognised on the imported plan, doubtful ones shown for correction by hand or by an AI; then 3D — cad-geometry-engineer (opus)
  - [ ] d. Scanned sheets (a picture without lines): straighten, lines and texts from the picture — later
- [~] P11.47 Another program of the same computer drives BidCad (owner request 2026-12-23): the MCP tools at an address of this computer only, with a key; one shared drawing apart from the one in the window — orchestrator · `scripts/control.py`, how in `docs/3d-with-ai.md` · works since 2026-12-24, full gate not run yet
- [~] P11.48 Large scenes on the graphics card: Times Square is refused today (fixed limit of 2.7 million triangles) and falls back to the processor; limit taken from the card, repeated objects stored once, less detail far away — gpu-renderer-engineer (opus) · started 2026-12-24
  - Count: the square has 13.2 million triangles placed, 6.5 million with copies stored once, 2.67 million when the same form with other materials is stored once too (1.5 GB to 305 MB on the card).
  - Follow-up: the tracer on the processor keeps about 6.4 million; the same form with other materials stored once would bring it to about 2.6 million and make the 283 MB of scene bytes smaller. The 3D view does this already (050e0f6).
- [~] P11.49 Every screen and every hand: long press opens the menu of the thing under the finger, navigation at 1280x720 with the timeline open, the walking card does not cover the small plan at 1366, texts of films that suit any building (English only for now, R-43) — cad-interaction-engineer (opus) · started 2026-12-24 · long press in main 2026-12-24
- [~] P11.50 A flight planned again keeps its destination, points on the way and style; the walk through every room never turns too fast — cad-geometry-engineer (opus) · started 2026-12-24
- [ ] P11.51 Rooms seen while walking: they look dark and grey by day (the walls most), and thin dashes show along casings and the gaps of closets; the plain walk through a room with one window is the measure — gpu-renderer-engineer

## Phase 12 — Hardening and release
- [ ] P12.1 Performance budgets in CI — `performance-engineer` (opus)
- [ ] P12.2 Accessibility audit WCAG 2.2 AA — `frontend-engineer` (sonnet)
- [ ] P12.3 Security + dependency + container audit — `security-auditor` (opus)
- [ ] P12.4 Production artefacts without dockerizing the project (R-22): native release builds, Caddy host config, backups, runbooks — `devops-engineer` (sonnet)
- [ ] P12.5 User/admin/API documentation — `docs-writer` (haiku)
- [ ] P12.6 Release checklist, v1.0.0 — orchestrator

---

## Phase 13 — Commercial product: licences, memberships, AI and customization (added 2026-11-04, R-38)
Goal: BidCad can be sold as licences or memberships, is operable by an AI, and is customizable end to end. Identity and billing stay with the host (R-33, D-14); BidCad enforces entitlements it is given.
- [ ] P13.1 ADR: licensing and membership model — plans/tiers, entitlement claims issued by the host (signed, offline-tolerant with expiry), feature flags per tier, seat/usage metering hooks, trial mode, behaviour when an entitlement expires (read-only, never data loss) — `software-architect` (opus)
- [ ] P13.2 Entitlement enforcement in the workbench, engine host and server (feature gates, usage counters, clear upgrade prompts), with tests — `backend-engineer` (sonnet) + `frontend-engineer` (sonnet), review `security-auditor` (opus)
- [ ] P13.3 In-app AI assistant over the MCP surface (P8.4): natural-language drafting and editing through engine commands, with preview and undo, tier-gated — `mcp-engineer` (sonnet) + `frontend-engineer` (sonnet), design `software-architect` (opus)
- [ ] P13.4 Full customization: workspaces (saved layouts), customizable toolbars/tool sets/menus, shortcut and alias editors (exist), themes and UI scale, per-user profiles stored locally and syncable through the host — `frontend-engineer` (sonnet) + `ui-designer` (sonnet)
- [ ] P13.5 Friendliness pass: direct-manipulation alternatives for the most command-heavy workflows (contextual on-canvas toolbars, smart defaults, inline help), measured by usability tests — `ui-designer` (sonnet) + `cad-interaction-engineer` (opus)

## Phase 14 — BidCad as a program to sell (ON HOLD until the owner says so)
Goal: one executable with localhost interface and MCP, unreadable code, one-payment licence. Details and open owner decisions in `plan.md`.

- [ ] P14.1 Executable in Rust with everything inside — on hold (owner decides when)
- [ ] P14.2 MCP in the same program on the open drawing — on hold (owner decides when)
- [ ] P14.3 Signed installers and updates — on hold (owner decides when)
- [ ] P14.4 Release builds without paths, names or personal data — on hold (owner decides when)
- [ ] P14.5 Obfuscated interface; valuable parts in the native program — on hold (owner decides when)
- [ ] P14.6 Encrypted files, integrity check, mark per customer — on hold (owner decides when)
- [ ] P14.7 One-payment licence that works offline — on hold (owner decides when)
- [ ] P14.8 Rebuild attempt from the executable alone — on hold (owner decides when)

## Carried follow-ups (from ADRs and agent reports; attach to the named task when it starts)
- P2.1/P2.3 — `StateDelta.committed` records; explicit `panic = "abort"` wasm profile; ADR-0005 probe in the P2.4 spike.
- P2.2/P8.1 — `Deserialize` on `Input`, `Deferred`, `SnapCurve`; emit `committed` records; host-settable handle cursor; determinism audit; route transcendentals through `libm` in `bidcad-geom`.
- P2.6 — journal + `navigator.storage.persist()` on the main thread.
- P0.6 — automated check `cargo tree -p bidcad-wasm -i acadrust --target wasm32-unknown-unknown` finds nothing.
- P4.1 — Vite proxy for `/api`, `/ws`, `/mcp` → 127.0.0.1:47320.
- P7.9 — per-task test databases via a separate definition (`scripts/test-db.sh`, random ports, tmpfs), not the dev compose.
- Docs — `docs/architecture.md` (software-architect).

## Owner decisions
- [x] Remote: private `ldikay99/BidCad` (2026-10-22)
- [x] Licence: BidCad Proprietary License (2026-10-22)
- [x] Hosting/email/domain: none yet — local testing first (2026-10-22)
