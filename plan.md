# BidCad — Master Plan

> **Status:** Phase 0 (foundations) · **Created:** 2026-10-22 · **Owner:** project owner (product decisions) · **Orchestrator:** the main orchestrating session
>
> This is the single source of truth that every agent follows. `TAREAS.md` tracks progress against it, `REGLAS.md` holds the owner's rules (they override anything here), `BITACORA.md` is the dated log of every change. All project text is in English.

---

## 1. Mission

Build **BidCad**: a complete, production-grade, browser-based 2D/3D computer-aided design and drafting application that fully replaces industry-standard desktop CAD tools — real, functional, fast, with no third-party branding.

BidCad uses the source repository at `/media/dikay/Disco F/cadcraft` (≈190k lines of Rust) as a technical reference and starting point, takes its proven CAD core (geometry, document model, DXF/DWG, rendering, ~400 commands, constraints, LISP), and turns it into a **web-native product**:

- the CAD core compiled to **WebAssembly**, running in a **Web Worker**;
- a **GPU renderer** (WebGPU with WebGL2 fallback) drawing into an **OffscreenCanvas** from that worker;
- a brand-new **TypeScript + React** user interface (no egui, no canvas-drawn UI);
- a **Rust (Axum) backend**, reusable as a library by the host product, for drawing storage, versions, DWG conversion, server-side plotting, real-time collaboration and an MCP automation endpoint;
- packaged with **Docker**, gated by a strict automated **quality gate**.

### Success criteria
1. A user opens BidCad on localhost (standalone, no login) or embedded in the host product, creates or uploads a DXF/DWG drawing, draws and edits with the command line, snaps, grips, layers and properties exactly like the desktop workflow they know, saves versions to the server, plots to PDF — all in the browser, no install.
2. Every command available in the source repository is available in BidCad (same command ids, aliases and prompts), reachable from the command line, menus, toolbars, the JSON API and MCP.
3. Interactive latency: cursor → snapped crosshair/preview on screen in ≤ 1 frame (16 ms) for drawings up to 100k entities; open a 20 MB DXF in ≤ 3 s on a mid-range laptop.
4. Never crash, never lose work: any engine failure is contained, the drawing is recovered from the journal.
5. Zero third-party branding in the product, zero known vulnerabilities in dependencies, all libraries on current stable versions.

---

## 2. Source analysis (what we inherit)

### 2.1 Workspace of the source repository

| Crate | Lines | Role | Fate in BidCad |
|---|---:|---|---|
| `geom` | 5.0k | Vec2/Vec3, Mat3/Mat4, Bounds2, curves, NURBS, intersections, fillet, regions | **Port** → `bidcad-geom` |
| `dxf` | 1.2k | DXF tag reader/writer (ASCII + binary, R2000–R2018 write, code pages) | **Port** → `bidcad-dxf` |
| `dwg` | 0.8k | DWG ⇄ DXF bridge over the `acadrust` crate, native only | **Port** → `bidcad-dwg` (server only) |
| `color` | 0.3k | Color index palette, true color | **Port** → `bidcad-color` |
| `doc` | 10.7k | `Drawing`, 30 entity kinds, tables, blocks, layouts, persistent chunked `EntityStore` | **Port** → `bidcad-doc` |
| `constraints` | 4.3k | Geometric/dimensional constraints, LM solver, expressions | **Port** → `bidcad-constraints` |
| `fonts` | 4.8k | Own stroke font, TrueType via skrifa + harfrust shaping, bidi | **Port** → `bidcad-fonts` (+ browser font registry) |
| `render` | 9.5k | `DisplayList` (flat polylines/triangles, linetypes, hatches, text, dims), tiny-skia raster | **Port** → `bidcad-render` |
| `io` | 23.1k | DXF/DWG/SVG read, DXF/DWG/SVG/PNG/PDF write, plotter | **Port** → `bidcad-io` |
| `engine` | 97.3k | `Session`, ~400 `CommandSpec`s in 35 modules, prompt state machine, snaps/tracking, selection, undo, LISP | **Port** → `bidcad-engine` |
| `mcp` | 1.1k | MCP tools over JSON-RPC stdio | **Port + rework** → `bidcad-mcp` (HTTP transport in server) |
| `ui-egui` | 30.0k | egui desktop/web UI, wgpu canvas, panels, dialogs, i18n catalogs | **Drop** (mine for behaviour, i18n strings, WGSL, `MeshData`) |
| `apps/cadcraft` | 2.8k | Desktop app (eframe) | **Drop** |
| `apps/cadcraft-cli` | 1.2k | Headless CLI: info, convert, run, mcp | **Port** → `apps/cli` (`bidcad-cli`) |
| `apps/cadcraft-web` | 0.5k | eframe web runner, Trunk | **Drop** (reuse upload/download/host-bridge ideas) |
| `xtask` | 1.1k | ci, layers, assets, parity, stats | **Port + extend** → `xtask` |

### 2.2 Engine surface the web facade must expose (verified)
- **Session lifecycle:** `Session::new/empty`, `new_drawing(metric)`, `open_drawing(Drawing, title, path)`, `finish_open(ReadFile)`; multi-document (`docs`, `active`).
- **Commands:** `execute(id, &Value) -> Result<Value>` (JSON form, never opens dialogs), `start(name)` (interactive, aliases, transparent `'cmd`, LISP `c:` commands, bare sysvar names), `cmdline(text)`, `script(text)`, `cancel()`, `input(Input)`, `input_snapped(SnapHit)`.
- **Prompt state:** `current_prompt() -> Prompt { message, keywords, default, accept, base, deferred, corner, grip, picker, raw, distance }`, `prompt_text()`, `log` (command history, capped 5000).
- **Preview:** `preview(cursor) -> Vec<Entity>`, `drag(cursor) -> Option<(Drag, Vec<Entity>)>`, `editing_mtext()`.
- **Cursor/snap:** `snap_cursor(raw, &CursorQuery { base, deferred, corner, aperture, tol, now, shift }) -> CursorSnap { point, snap, track, wait }` — all snapping, grid, polar/osnap tracking and ortho are engine-side; the UI supplies pixel aperture/tolerance and time.
- **Selection:** `selection()/set_selection()`, `idle_click(p, shift)`, `begin_window(corner)`, `click_picks()`, `pick_candidates`, `cycling_candidates`, `pick_cycled`.
- **View:** `DocState::view()/set_view(View{center,height})`, `zoom_extents()`, `zoom_about(factor, about)`, `model_tiles()`.
- **Registry:** `command_specs()`, `CommandSpec::info(&Session) -> CommandInfo` (serde: id, label, menu path, shortcut, aliases, params, interactive, enabled, disabledReason).
- **Host hooks (must be installed at init):** `cmd::file::set_io(IoHooks{read,write,plot})`, `set_write_as`, `set_entity_codec`, `set_deliver`.
- **LISP:** `lisp_tick()` and `lisp_busy()` are pumped once per frame; `lisp_load`.
- **No event bus**: the egui UI polled the session every frame. BidCad replaces polling with a **post-call state delta** (see §5.3).

### 2.3 Rendering pipeline (verified)
`bidcad_render::build(&Drawing, &Space, &Options) -> DisplayList { prims, verts, tris, texts, bounds, sheet, pens }`; linetypes are expanded on the CPU, lineweights travel as `DPrim.lw`, hatches/text/dimensions are tessellated. The egui canvas turned this into `MeshData` (`tris` 12-byte vertices, `lines` hairlines, `quads` 28-byte instances for wide lines/points, `breaks` for wipeout masks, f32 positions relative to a per-build `origin`), drawn by one WGSL shader with three pipelines (`line`, `tri`, `quad`), one 80-byte uniform, premultiplied alpha, stencil clipping for paper-space viewports. Rebuilds are keyed by `(uid, revision, zoom band, lod band, lwdisplay)` with a build window 0.5× larger than the view. **This `DisplayList → MeshData` seam is pure Rust and moves to `bidcad-render-gpu`.**

### 2.4 WebAssembly hazards (verified)
- `rayon` (render) is native-only → single-threaded on wasm; the worker architecture keeps the UI thread free.
- `catch_unwind` cannot recover on `wasm32-unknown-unknown` with `panic=abort` → containment by **worker isolation + journal recovery** (§5.6); evaluate wasm exception-handling `panic=unwind` (Phase 2 spike).
- System fonts are unavailable → browser **font registry** (`ttf::register(name, bytes)`) fed from bundled open-licence fonts and the Local Font Access API.
- DWG (`acadrust`) is native-only (memory maps) → **server-side conversion** endpoint.
- Filesystem paths (xrefs, data links, scripts, plot configs, LISP `open/load`) → virtual project filesystem backed by the server/IndexedDB.
- `craft-docpath` and `craft-ui` are external git dependencies of the source → `craft-ui` disappears with egui; `craft-docpath` is **replaced** by our own `bidcad-engine::docpath` module.

### 2.5 Branding and third-party credits to remove
README/ROADMAP/AGENTS/CLAUDE docs, `docs/brand/**`, `contributors/**`, About-window credits (`credits.rs`, `dialogs.rs`), Discord/website links, app ids (`ai.storyteller.cadcraft`), packaging metadata, i18n strings naming the old product, CI workflows tied to external org actions, `CADCRAFT_*` environment variables, `cadcraft_*` crate names, the "CADCraft Stroke" font name. **No third-party credits or licence notices of any kind** (REGLAS R-25): BidCad is the owner's own product, built by looking at the reference and rewriting/improving it. No AI-tool credits either (R-26). No references to commercial CAD products in code, strings, docs or credits (R-29); a format sentinel that literally contains such a name (the binary DXF header) is stored as a byte array without the readable word.

**Scope of the branding check (`cargo xtask branding`).** It scans every product surface — `crates/`, `apps/`, `packages/`, `e2e/`, `docs/`, `docker/`, `scripts/`, `xtask/` (except its own pattern list `xtask/branding-denylist.txt`), `README.md`, assets, i18n catalogs, package/app metadata — and must report zero findings for: the source project's names, company, sites, chat links, org names, app ids and contributors; commercial CAD product names (`autocad`, `autodesk`); AI-tool credits (`co-authored-by`, `generated with`, `anthropic`, `openai`, `opencode`). It excludes only the internal development-governance files that must name the source repository to direct the migration (`plan.md`, `REGLAS.md`, `TAREAS.md`, `BITACORA.md`, `CLAUDE.md`, `.claude/**`).

### 2.6 Known functional gaps inherited (from the source's own audit)
Object snap tracking / extension / parallel snaps are toggles without behaviour; FROM/M2P/TK incomplete; TRIM/EXTEND/OFFSET options stubbed; no block editor for xrefs, no XCLIP, no dynamic-block authoring; plots ignore binary CTB/STB/PC3; DWG save drops unmodelled content; ellipse/spline geometry tessellated; no autosave on the web; only 23 hatch patterns; SETVAR covers ~150 of ~1,000 variables; 3D ≈ 2%. These become Phase 9–11 work after the web platform is functional.

---

## 3. Technology decisions

All versions below were checked against the registries on 2026-10-22. Rule: **always the latest stable release**, no known vulnerabilities (`cargo deny`, `cargo audit`, `pnpm audit` in the gate). Version bumps follow §10.4.

### 3.1 Why this stack
- **Rust everywhere it matters** (core, renderer, server): the CAD core already exists in Rust; one language for engine and server means the server can run the exact same engine headless (DWG, plotting, MCP, collaboration authority). Memory-safe, no GC pauses, compiles to compact WASM.
- **TypeScript + React for the UI**: the largest, best-understood ecosystem for complex desktop-class web UIs (menus, dialogs, docking, virtualized lists, accessibility). Agents produce reliable React. The hot path (cursor, snapping, rendering) never touches React — it lives in the worker.
- **Vite** (Rolldown-powered) for sub-second dev starts and HMR. **No Next.js, no SSR framework, no PHP.** The app is a client-side SPA served as static files; the API is a separate Rust service.
- **WebGPU first**, WebGL2 fallback through `wgpu`, rendering from a worker → the main thread only handles DOM.

### 3.2 Rust (core, renderer, server)

| Area | Choice | Version |
|---|---|---|
| Toolchain | Rust stable, edition 2024, targets `x86_64-unknown-linux-gnu` + `wasm32-unknown-unknown` | 1.99.1 (pinned in `rust-toolchain.toml`) |
| WASM bindings | `wasm-bindgen` (+ CLI, same version), `js-sys`, `web-sys`, `serde-wasm-bindgen` | 0.2.129 / 0.3.106 / 0.6.5 |
| WASM size | `wasm-opt` (binaryen) `-O3` for speed builds, `-Oz` for the export worker | 133 |
| TS types from Rust | `ts-rs` (protocol + DTO types exported to `packages/protocol`) | 12.0.1 |
| GPU | `wgpu` (WebGPU + WebGL2 backends on wasm; Vulkan/GL on native for tests) | 30.0.1 |
| Tessellation / raster | `lyon_tessellation`, `tiny-skia` | 1.0.23 / 0.12.0 |
| Fonts | `skrifa`, `harfrust`, `unicode-bidi` | 0.49 / 0.15 / 0.3 |
| Spatial index | `rstar` | 0.13.0 |
| DWG | `acadrust` (server only, unmodified) | 0.6.6 |
| HTTP server | `axum` + `tokio` + `tower-http` | 0.8.9 / 1.54.1 / 0.7.1 |
| Database | PostgreSQL + `sqlx` (compile-time checked queries, migrations) | 18 / 0.9.0 |
| Object storage | `FileStore`, a small interface of our own: the folder of the machine now, any S3-compatible service later (ADR-0009 §3.6) | own |
| Host context | No own auth (REGLAS R-33): `HostContextProvider` — local single workspace, or HMAC-signed context from the host's same-origin proxy (`hmac` + `sha2`) |
| API contract | `utoipa` (+ `utoipa-axum`) → OpenAPI 3.1 → generated TS client | 6.0.0 |
| MCP | `rmcp` (streamable HTTP transport) | 3.6.0 |
| Observability | `tracing`, `tracing-subscriber`, OpenTelemetry OTLP exporter | latest |
| Errors | `thiserror` | 2.0.21 |
| IDs / time | `uuid` (v7), `time` | 1.28 / 0.3.55 |
| Testing | `cargo-nextest`, `insta` (snapshots), `proptest` (hostile input), `criterion` (benches), `wasm-bindgen-test` | 0.9.149 / 1.49 / 1.12 / 0.8.2 / 0.3.79 |
| Supply chain | `cargo-deny`, `cargo-audit`, `cargo-machete` | 0.20.2 / 0.22.2 / 0.9.2 |

### 3.3 TypeScript (web UI and packages)

| Area | Choice | Version |
|---|---|---|
| Runtime / PM | Node.js 24 LTS, pnpm workspaces | 24.21 / 12.11 |
| Language | TypeScript (native compiler) `strict`, `noUncheckedIndexedAccess`, `exactOptionalPropertyTypes` | 7.0.2 |
| Bundler / dev server | Vite (Rolldown) + `@vitejs/plugin-react` | 8.3.5 |
| UI | React + React Compiler | 19.3.1 |
| Routing | TanStack Router (type-safe, file-less config) | 1.170.x |
| Server state | TanStack Query | 5.104.x |
| Client state | Zustand (slices + selectors; engine state mirrored from the worker) | 5.0.16 |
| Primitives | Radix UI (menus, dialogs, popovers, tabs, tooltips — accessible) | 1.8.x |
| Styling | Tailwind CSS v4 (Vite plugin) on top of CSS custom-property design tokens | 4.3.x |
| Virtualization | TanStack Virtual (layers list, properties, command history) | 3.14.x |
| Icons | **Own** SVG icon set (`packages/ui-kit/icons`), drawn in-house; no icon libraries | — |
| i18n | Own typed catalog module (keys = English source text, ICU-like placeholders, plural rules via `Intl.PluralRules`) | — |
| Lint/format | Biome | 2.6.x |
| Unit tests | Vitest (+ `@vitest/browser` with Playwright provider for DOM/worker tests) | 5.0.x |
| E2E | Playwright (Chromium + Firefox + WebKit) | 1.64.x |
| API client | `openapi-typescript` + `openapi-fetch` generated from the server's OpenAPI; the generator runs with `typescript@5.9.3` dev-only in `packages/api-client` (TS 7 has no stable compiler API) — ADR-0001 | latest |

### 3.4 Infrastructure

| Area | Choice |
|---|---|
| Containers | Docker 29 + Docker Compose v2 (`docker/compose.yaml`) for **services only** (PostgreSQL, dev mail catcher), every resource labelled `com.bidcad.project=bidcad`. BidCad's apps run natively on localhost (REGLAS R-22). |
| Local ports | web dev 47310 · web preview/E2E 47311 · API 47320 · PostgreSQL 47332 · dev SMTP 47325 · dev mail UI 47326 — all `127.0.0.1` (REGLAS D-08) |
| Reverse proxy / TLS | Caddy (automatic HTTPS, HTTP/3, sets COOP/COEP/CSP headers) |
| Database | `postgres:18-alpine` |
| Object storage (prod) | The folder of the machine through `FileStore`; an S3-compatible service later (R-95) |
| Images | Multi-stage builds; runtime on `gcr.io/distroless/cc-debian13` (server) and Caddy (static web) |
| CI | GitHub Actions (when the remote exists) running `scripts/gate.sh` |
| Observability | OpenTelemetry → any OTLP collector; structured JSON logs |

### 3.5 Explicitly rejected
Next.js, Remix/SSR frameworks, PHP, Electron, egui/eframe for the UI, canvas-drawn UI toolkits, GPL/LGPL/AGPL code (LibreDWG, LibreCAD, QCAD, FreeCAD, SolveSpace, OpenCASCADE — never read their sources), icon/font libraries with attribution requirements in the UI, MinIO (AGPL) as a dependency, `wasm-pack` (maintained, but installs its own wasm-bindgen CLI and writes an npm package; `cargo xtask wasm` calls `wasm-bindgen`/`wasm-opt` directly — ADR-0001), Trunk (not needed with Vite).

---

## 4. Target repository structure

```
BidCad/
├── CLAUDE.md                     # Entry point for every agent session (reads plan, rules, tasks)
├── plan.md                       # This file
├── REGLAS.md                     # Owner rules — highest priority, obeyed literally
├── TAREAS.md                     # Phase/task checklist; ticked only when verifiably done
├── BITACORA.md                   # Dated log (YYYY-MM-DD HH:MM TZ) of every change, merge and push
├── README.md                     # Product README (BidCad only, no third-party branding)
├── Cargo.toml                    # Rust workspace (crates/*, apps/server, apps/cli, xtask)
├── Cargo.lock
├── rust-toolchain.toml           # Pinned toolchain + wasm32 target + rustfmt/clippy
├── .cargo/config.toml            # xtask alias, wasm rustflags, target-dir guidance
├── deny.toml                     # cargo-deny: licences allow-list, advisories, bans, sources
├── rustfmt.toml · clippy.toml
├── package.json                  # pnpm workspace root scripts (dev, build, test, gate helpers)
├── pnpm-workspace.yaml
├── biome.json · tsconfig.base.json
├── crates/
│   ├── geom/                     # L0  bidcad-geom
│   ├── dxf/                      # L0  bidcad-dxf
│   ├── color/                    # L1  bidcad-color
│   ├── doc/                      # L1  bidcad-doc
│   ├── fonts/                    # L2  bidcad-fonts (+ runtime registry for the browser)
│   ├── render/                   # L2  bidcad-render (DisplayList, raster)
│   ├── constraints/              # L2  bidcad-constraints
│   ├── dwg/                      # L3  bidcad-dwg (native only; server)
│   ├── io/                       # L3  bidcad-io
│   ├── engine/                   # L4  bidcad-engine (Session, commands, LISP, snaps)
│   ├── protocol/                 # L5  bidcad-protocol: worker RPC + delta + DTO types (serde + ts-rs)
│   ├── render-gpu/               # L5  bidcad-render-gpu: MeshData, WGSL, wgpu renderer, overlays
│   ├── wasm/                     # L6  bidcad-wasm: wasm-bindgen facade + worker entry (cdylib)
│   ├── mcp/                      # L6  bidcad-mcp: MCP tool layer (transport-agnostic)
│   └── server-core/              # L6  bidcad-server-core: domain services (auth, projects, storage, collab)
├── apps/
│   ├── web/                      # Vite + React SPA (the product UI)
│   │   ├── index.html
│   │   ├── vite.config.ts        # COOP/COEP headers, wasm asset handling, worker bundling
│   │   ├── public/fonts/         # Open-licence fonts for drawings (OFL), lazy loaded
│   │   └── src/
│   │       ├── main.tsx · app/   # router, providers, error boundaries
│   │       ├── workbench/        # the CAD workbench: layout, docking, canvas host
│   │       │   ├── canvas/       # OffscreenCanvas transfer, pointer/keyboard capture, resize
│   │       │   ├── cmdline/      # command line, history, autocomplete, clickable keywords
│   │       │   ├── dyninput/     # dynamic input boxes near the cursor
│   │       │   ├── menus/        # menu bar, context menus, shortcut map
│   │       │   ├── toolbars/     # quick-access bar, tool sets (ribbon-like)
│   │       │   ├── palettes/     # layers, properties, blocks, tool palettes, quickcalc, xrefs
│   │       │   ├── dialogs/      # options, drafting settings, units, layer manager, plot, hatch, …
│   │       │   ├── statusbar/    # mode toggles, coordinates, layout tabs
│   │       │   └── tabs/         # file tabs, start page
│   │       ├── workspace/        # local workspace browser: drawings, versions (no accounts — REGLAS R-33)
│   │       ├── state/            # zustand stores (engine mirror, ui prefs, session)
│   │       ├── i18n/             # catalog loader + hooks
│   │       └── styles/           # tokens.css, tailwind entry
│   ├── server/                   # bidcad-server (Axum binary)
│   └── cli/                      # bidcad-cli (headless convert / run / mcp / perf)
├── packages/
│   ├── protocol/                 # Generated TS types from bidcad-protocol (never hand-edited)
│   ├── engine-client/            # Worker bootstrap, typed RPC, transferables, crash recovery
│   ├── api-client/               # Generated OpenAPI client + TanStack Query hooks
│   ├── ui-kit/                   # Design tokens, primitives on Radix, own icon set (CSS scoped under .bidcad-root)
│   ├── workbench/                # Embeddable workbench: <BidCadWorkbench host={…}/> React 19 component + host bridge (§5.9)
│   └── i18n/                     # Catalogs (en, es first; others migrated from the source TSVs)
├── e2e/                          # Playwright specs, fixtures (synthetic drawings only)
├── docker/
│   └── compose.yaml              # services only (PostgreSQL, dev mail catcher) — the project itself is NOT dockerized (REGLAS R-22)
├── scripts/
│   ├── gate.sh                   # FULL quality gate (orchestrator only)
│   ├── test-scope.sh             # Scoped tests for one crate/package (agents)
│   ├── cleanup.sh                # Resource hygiene: processes, temp files, targets, docker
│   └── new-worktree.sh           # Creates an agent worktree + private CARGO_TARGET_DIR
├── xtask/                        # cargo xtask: layers, assets, branding, wasm, types, parity
├── docs/
│   ├── architecture/             # Living architecture description (README.md, glossary, overview, processes, states)
│   ├── protocol.md               # Worker RPC + delta protocol
│   ├── api.md                    # REST/WebSocket API overview (OpenAPI is canonical)
│   ├── parity.md                 # Command/UI parity checklist (generated + curated)
│   └── adr/                      # Architecture Decision Records (0001-…)
└── .claude/
    ├── settings.json             # Project permissions, env (CARGO_TARGET_DIR guidance)
    ├── agents/                   # Specialized agents (model pinned per agent)
    └── skills/                   # Project skills (own + vetted downloads)
```

### 4.1 Layering (enforced by `cargo xtask layers`)
`L0 geom, dxf → L1 color, doc → L2 fonts, render, constraints → L3 io, dwg → L4 engine → L5 protocol, render-gpu → L6 wasm, mcp, server-core → apps`.
`bidcad-protocol` depends on `bidcad-engine` (it wraps the engine's serde types such as `Prompt`, `Input`, `CommandInfo`, `CursorSnap`); the engine never imports protocol types — it exposes its own change-tracking data that the protocol maps into `StateDelta`.
Nothing below L5 depends on `wgpu`, `web-sys`, `wasm-bindgen`, `axum`, `tokio` or `sqlx`. Browser bindings are used only by `bidcad-wasm` and `bidcad-render-gpu` (its canvas 2D fallback when the worker has no GPU context). The engine never knows whether it runs in a browser worker, the server or the CLI.

---

## 5. Architecture

### 5.1 Runtime topology

```
┌──────────────────────────── Browser tab ───────────────────────────────┐
│  Main thread (React UI)                    Engine Worker (WASM)        │
│  ┌─────────────────────────┐   RPC +       ┌─────────────────────────┐ │
│  │ menus, palettes, dialogs│  transferable │ bidcad-wasm facade      │ │
│  │ command line, statusbar │ ────────────▶ │  Session (engine)       │ │
│  │ zustand mirror of state │ ◀──────────── │  render-gpu (wgpu)      │ │
│  │ pointer/keyboard capture│   StateDelta  │  OffscreenCanvas ◀──────┼─┼── <canvas> transferred once
│  └─────────────────────────┘               └─────────────────────────┘ │
│            │                               ┌─────────────────────────┐ │
│            │                               │ Export Worker (2nd inst)│ │ PDF/PNG/SVG of big drawings
│            │                               └─────────────────────────┘ │
│            │ IndexedDB journal (autosave, recovery) · Cache Storage (PWA)│
└────────────┼───────────────────────────────────────────────────────────┘
             │ HTTPS (REST/JSON, OpenAPI) + WSS (collaboration)
┌────────────▼──────────── bidcad-server (Axum) ─────────────────────────┐
│ auth · projects · drawings · versions · sharing · DWG⇄DXF · plot      │
│ collaboration hub (per-drawing authority runs the same engine)        │
│ MCP endpoint (streamable HTTP) · rate limits · audit log              │
└────────┬─────────────────────────────┬────────────────────────────────┘
         │ PostgreSQL 18               │ FileStore (folder, later S3)     
```

### 5.2 Engine worker
- One dedicated worker per open tab hosts **one `Session`** (multi-document inside it, matching file tabs).
- The main thread transfers the drawing `<canvas>` once (`transferControlToOffscreen`); the worker owns the GPU surface, resizes it on `ResizeObserver` messages (device-pixel-ratio aware).
- **Hot path stays in the worker:** pointer move → `snap_cursor` → preview/drag → overlays → present. The main thread only forwards raw input events (coalesced per animation frame) and receives a compact state delta.
- `requestAnimationFrame` in the worker drives `lisp_tick`, dwell timers (tracking `wait`), and redraws only when something changed (dirty flags).

### 5.3 Protocol (`bidcad-protocol` → `packages/protocol`)
- Requests: `{ id, method, params }`; methods mirror the engine API (`doc.new`, `doc.open {bytes, name}`, `doc.save {format, version}`, `cmd.execute {id, params}`, `cmd.start {name}`, `cmd.line {text}`, `cmd.input {Input}`, `cmd.cancel`, `view.zoomExtents`, `view.set`, `input.pointer {x,y,buttons,mods,kind}`, `input.wheel`, `input.key`, `selection.set`, `query.entities {handles|filter}`, `query.tables`, `registry.commands`, `settings.set`, …).
- Every response carries a **`StateDelta`**: `revision`, `prompt` (if changed), `logAppend` (new history lines only), `selection` (if changed), `activeDoc`, `docs` summary (title, dirty, space), `tablesChanged` flags (layers, styles, blocks, layouts), `cursor` (world coords for the status bar), `running` (command name), `errors`, `committed` (records of completed state-changing commands — JSON form, or interactive commands with their resolved inputs — feeding the journal, collaboration and audit; ADR-0002).
- Unsolicited worker → UI events: `frame` (render stats), `delta` (from timers/LISP), `crash` (see §5.6), `log`.
- Large payloads (file bytes, exports) travel as transferable `ArrayBuffer`s. Types are generated by `ts-rs`; the TS side never hand-writes protocol types.

### 5.4 GPU renderer (`bidcad-render-gpu`)
- Port `MeshData`/`build_mesh`/WGSL from the source canvas into a crate with **no UI dependency**; pipelines `line` (hairlines), `tri` (fills, text), `quad` (instanced wide lines/points with dash discard); 80-byte uniform; premultiplied alpha; MSAA ×4 when the adapter supports it.
- **Stencil clipping for paper-space viewports** (now possible: we own the surface).
- Overlays rendered by the same renderer: grid (adaptive), axes, UCS icon, crosshair + pickbox, osnap markers (per mode glyph), tracking vectors, polar tooltips anchor, grips (cold/hot/hover), selection highlight (dashed), rubber-band previews, window/crossing rectangles, infinite lines (XLINE/RAY clipped to view).
- Rebuild policy as in the source (zoom bands, LOD, build window 1.5× view, cancellation), plus **incremental chunk rebuilds** keyed by `EntityStore` chunk revision so editing one entity in a 100k-entity drawing does not re-tessellate everything.
- Picking stays engine-side (R-tree), not GPU readback.
- Native backend used in tests (headless adapter when available; tiny-skia raster golden images as the deterministic baseline).

### 5.5 Web UI
- **Workbench layout:** menu bar · quick-access toolbar · tool sets (Draw/Modify/Annotate/Layers/Blocks/Properties/Utilities/View) · file tabs · canvas · floating command line · status bar (coordinates, SNAP/GRID/ORTHO/POLAR/OSNAP/OTRACK/DYN/LWT/TPY/QP/SC/AM toggles, model/layout tabs, annotation scale, workspace) · dockable palettes (Layers, Properties, Blocks, Tool Palettes, QuickCalc, External References, Sheet Set later).
- **Everything is a command:** every button/menu item calls `cmd.start(id)` or `cmd.execute(id, params)`; menus and toolbars are generated from `registry.commands` metadata plus a curated layout file; no UI-only business logic.
- **Keyboard:** typing anywhere on the canvas goes to the command line (like the desktop app); Space/Enter repeat; Esc cancels; F-keys toggle modes; configurable shortcuts and aliases (PGP-style editor).
- **Theme:** design tokens (`--bc-*` CSS variables) for dark (default) and light; canvas colours come from the same tokens via the protocol (`settings.set {theme}`).
- **Accessibility:** Radix primitives, focus management, full keyboard operation of menus/dialogs, ARIA live region mirroring the command prompt.
- **i18n:** English source + Spanish at launch; the 15 source catalogs are migrated to JSON in Phase 6.
- **Offline/PWA:** service worker caches the app shell + wasm; drawings work offline from IndexedDB; sync when online.

### 5.6 Never crash, never lose work
1. Engine discipline inherited: no `unwrap/expect/panic!/unreachable!/todo!/unimplemented!` in production code, no `unsafe`, hostile-input rules, bounded recursion, regression test for every crash fix. Enforced by crate-level `#![deny(clippy::unwrap_used, …)]` and the gate.
2. Worker containment: if the engine worker traps (wasm `unreachable`, OOM), the main thread receives `error`/`crash`, keeps the UI alive, spawns a new worker and **restores from the journal**.
3. Journal: after every committed revision the worker appends the `committed` records (ADR-0005) to an IndexedDB op-log and writes a full DXF snapshot every N ops or T seconds (configurable `SAVETIME`). Recovery = last snapshot + replay ops (deterministic engine). *From P15.5c on (ADR-0009 §3):* records hold the result of a step, and recovery is the last version plus the records, applied and not run.
4. Server: it never runs the engine (R-90); panics are caught (`panic=unwind` on native), logged, and turned into 500s without killing the process.

### 5.7 Backend (`apps/server` + `crates/server-core`)
Rewritten 2026-12-24. The decision is ADR-0009 (`docs/adr/0009-web-accounts-sessions-and-ai.md`), the resources are in `docs/architecture/resources.md`. In short:
- BidCad has its own accounts, companies, seats and memberships (R-62 to R-85). One account works at one place at a time.
- **The server never runs the engine (R-90).** No conversion, thumbnail, plot, render, export or replay. It keeps bytes, checks who may read and write them, passes the messages of an AI to the open tab, and handles payments. `server_has_no_engine` proves it.
- `crates/server-core` holds the services and the database access, `apps/server` the routes. PostgreSQL schema `bidcad`, a wall per owner in every query and in the database itself. Files only through `FileStore`.
- Errors as RFC 9457; strict sizes; limits of attempts only for login, sign-up, recovery and mails, never for MCP (R-87); one key per action so that nothing happens twice (R-88).
- Collaboration of several people in one drawing (ADR-0004) is not part of the first version.

### 5.8 Agents and automation surfaces
- `bidcad-cli`: `info`, `convert`, `run --script`, `commands`, `mcp` (stdio), `perf`, `sample`.
- MCP tools (from the source): `command_line`, `script`, `execute`, `list_commands`, `inspect_drawing`, `query_entities`, `render`, `find_text`, `new_drawing`, `open`, `save`, `cancel` — exposed over stdio (CLI) and streamable HTTP (server, per-user tokens, per-drawing sessions).
- Browser automation: a `window.__bidcad` test hook (dev/test builds only) to drive the worker from Playwright.

### 5.9 Integration with the host product (BidFlow) — design constraints
**Since 2026-12-24 BidCad is a product of its own (R-62, R-66).** What follows about embedding the workbench stays true for the interface packages; what it says about identity and the backend no longer applies.
Facts verified on the host repository (2026-10-22): React 19.3.1 + Next.js 16 App Router frontend with plain CSS and a strict nonce CSP (`frame-ancestors 'none'`, `X-Frame-Options: DENY`, no `unsafe-eval`), browser→API traffic through a same-origin proxy carrying the session; FastAPI backend (to be migrated by the owner to a stronger language), PostgreSQL 16, local-disk file storage, `organizations` as the tenancy unit, plans enter as `attachments` of `intakes`; DWG is stored but never previewed. Dev ports 3010 (web) and 8130 (API).
- **Embed as a component, not an iframe:** `packages/workbench` builds to a framework-agnostic ES-module bundle exporting `mountBidCad(element, options)` and a React 19 component `<BidCadWorkbench />`; `apps/web` is just a thin standalone shell around it. No dependency on any meta-framework; works inside a Next.js client component.
- **Host bridge (`options.host`):** `loadDrawing() → {bytes, name, format}`, `saveDrawing({bytes, format, name}) → {versionId}`, `onDirtyChange`, `onSelectionChange`, `onCommand`, `getContext() → HostContext`, `resolveAsset(path)` (xrefs/fonts). Standalone mode uses a local implementation backed by `bidcad-server`.
- **No style leakage:** all CSS scoped under `.bidcad-root` (Tailwind preflight scoped, tokens on the root element, no global selectors), no global `window` state except the dev-only test hook.
- **CSP compatibility:** wasm needs `script-src 'wasm-unsafe-eval'` (not `unsafe-eval`); workers are emitted as same-origin module files (no `blob:` workers), fonts/wasm served same-origin; cross-origin isolation is optional — BidCad must work without SharedArrayBuffer.
- **API through the host proxy:** all BidCad API URLs are relative to a configurable `apiBase`, so the host can proxy them same-origin; no cookies of its own.
- **Backend reuse:** `bidcad-server-core` is a library router so the host's future Rust backend can mount it directly; its DB schema lives in its own PostgreSQL schema `bidcad` to coexist with the host's tables.

---

## 6. Phases and tasks

Conventions: task ids `P<phase>.<n>`; each task lists its **agent** and therefore its **model** (see §8). "Done" means: code merged on `main`, scoped tests written and green, full gate green, `TAREAS.md` ticked, `BITACORA.md` entry written.

### Phase Q — Owner priority: usability, QA fixes, responsive (added 2026-11-03, runs before new feature phases)
Goal: a drafter can open BidCad and work without confusion on any screen size (REGLAS R-37). Input: `docs/qa/qa-1-exploratory.md` §6 and a responsive QA pass.
- Q.1–Q.7 Fix the QA-1 issues by owner agent (renderer, workbench UX, command line/prompts, engine defaults, file errors, geometry limits, translations). Each fix flips its tracked spec in `e2e/specs/qa1/` from `bug` to `test`.
- Q.8 Onboarding: start page with samples, first-drawing tour, command hints.
- Q.9 Responsive QA pass (phone, tablet, small laptop, large desktop, touch, 200 % zoom) → `docs/qa/qa-2-responsive.md` + `e2e/specs/qa2/`.
- Q.10 Responsive workbench: breakpoint layout spec, collapsible docks/drawers, command line and menus usable on narrow/touch screens, dialogs that fit the viewport, touch pan/zoom/select. E2E runs at the phone, tablet and desktop viewports.

### Phase 0 — Foundations, environment, governance
Goal: a clean repository where agents can work safely in parallel and every change is gated.

- P0.1 Validate and install the toolchain (Rust stable + wasm32, wasm-bindgen CLI, wasm-opt, nextest, deny, audit, machete, Node 24, pnpm, Docker, Playwright browsers). — orchestrator
- P0.2 Create governance files: `plan.md`, `REGLAS.md`, `TAREAS.md`, `BITACORA.md`, `CLAUDE.md`. — orchestrator
- P0.3 Create `.claude/agents/*` (specialized agents, pinned models) and `.claude/skills/*` (own + vetted downloads). — orchestrator + `docs-writer`
- P0.4 Root workspace skeletons: `Cargo.toml` (empty workspace), `rust-toolchain.toml`, `.cargo/config.toml`, `deny.toml`, `rustfmt.toml`, `clippy.toml`, `package.json`, `pnpm-workspace.yaml`, `biome.json`, `tsconfig.base.json`, `.gitignore`, `.editorconfig`, `.gitattributes`. — `devops-engineer`
- P0.5 `scripts/gate.sh` (full gate, stage-aware: skips stages whose project parts don't exist yet, never silently), `scripts/test-scope.sh`, `scripts/cleanup.sh`, `scripts/new-worktree.sh`. — `devops-engineer`
- P0.6 `xtask` skeleton: `layers`, `assets`, `branding` (fails on any forbidden name/URL), `wasm`, `types`. — `rust-core-engineer`
- P0.7 Docker **services** stack: `docker/compose.yaml` with Postgres 18 + mail catcher (labelled, named volumes, healthchecks, ports per D-08), `.env.example`, `scripts/dev.sh` (start services, server and web on localhost; checks ports first). — `devops-engineer`
- P0.8 Git remote + branch protection + CI workflow running `scripts/gate.sh` (requires the owner's remote URL). — `devops-engineer`
- P0.9 ADR-0001 (stack), ADR-0002 (worker + OffscreenCanvas architecture), ADR-0003 (licensing and rebrand), ADR-0004 (collaboration model), ADR-0005 (crash containment), ADR-0006 (local runtime and ports). — `software-architect`

### Phase 1 — Core import, rebrand and modernization
Goal: the inherited Rust core builds and passes its tests inside BidCad, renamed, unbranded, on the latest dependencies, wasm-checked.

- P1.1 Copy `crates/{geom,dxf,dwg,color,doc,constraints,fonts,render,io,engine,mcp}` and their tests; copy `apps/cadcraft-cli` → `apps/cli`. Do not copy `.git`, `ui-egui`, desktop/web apps, packaging, contributors, docs/brand, README/ROADMAP/AGENTS/CLAUDE, CI workflows, or any image asset. — `rust-core-engineer`
- P1.2 Rename: crates `cadcraft-*` → `bidcad-*`, identifiers `cadcraft_*` → `bidcad_*`, strings "CADCraft" → "BidCad", env vars `CADCRAFT_*` → `BIDCAD_*`, stroke font name → "BidCad Stroke", app ids → `com.bidcad.app`. — `rust-core-engineer`
- P1.3 Remove external git dependencies: replace `craft-docpath` with `bidcad_engine::docpath` (own implementation: which stored paths may be opened, resolved against a virtual project filesystem); drop `craft-ui`. — `rust-core-engineer`
- P1.4 Remove `CRAFT_FONTS_DIR` build input; introduce the runtime font registry API used by the browser (`fonts::registry::{register, unregister, list}`) and keep native system scan for server/CLI. — `rust-core-engineer`
- P1.5 Upgrade every dependency to the latest stable (`tiny-skia 0.12`, `skrifa 0.49`, `harfrust 0.15`, `rstar 0.13`, `quick-xml`, `acadrust 0.6.6`, `image`, `encoding_rs`, `miniz_oxide`, …) and fix breakages. — `rust-core-engineer`
- P1.6 Branding purge in code and test fixtures (About text, URLs, Discord, product names in messages and i18n strings that live in Rust). `cargo xtask branding` must pass with zero findings. — `compliance-auditor` (scan) + `rust-core-engineer` (fixes)
- P1.7 Make `cargo nextest run --workspace` green natively; make `cargo check --target wasm32-unknown-unknown` green for every wasm-safe crate. — `rust-core-engineer`
- P1.8 Port `xtask layers` / `xtask assets` with the new layer map (§4.1). — `rust-core-engineer`
- P1.9 `deny.toml` licence allow-list (MIT, Apache-2.0, BSD-2/3, ISC, Zlib, Unicode-3.0, MPL-2.0 for the unmodified `acadrust` dependency on the server, OFL for fonts — purpose: keep BidCad free of copyleft obligations) and advisories; `cargo deny check` and `cargo audit` green. — `dependency-manager`
- P1.10 Removed by owner rule R-25 (no third-party notices of any kind).
- P1.11 Baseline benchmarks (open/parse large DXF, `render::build` on 100k entities, snap query) with `criterion`; record numbers in `docs/perf.md`. — `performance-engineer`

### Phase 2 — Protocol and WebAssembly facade
Goal: a browser can create a session in a worker, open/save DXF, run commands and receive state deltas — no UI yet, proven by tests.

- P2.1 `bidcad-protocol` crate: request/response envelopes, `StateDelta`, input events, DTOs for entities/tables/settings/command registry; `ts-rs` export to `packages/protocol` (`cargo xtask types`), CI check that generated files are up to date. — `wasm-bridge-engineer`
- P2.2 Engine change-tracking: compute `StateDelta` after each call (prompt diff, log cursor, selection diff, table-change flags from `Drawing` revisions) without per-frame polling. — `rust-core-engineer`
- P2.3 `bidcad-wasm` facade (`cdylib`): `Engine` handle with all methods of §2.2; install host hooks (`set_io`, `set_write_as`, `set_entity_codec`, `set_deliver`) at init; `console_error_panic_hook`; size-optimized release profile. — `wasm-bridge-engineer`
- P2.4 Spike: wasm exception handling `panic=unwind` on `wasm32-unknown-unknown` with the pinned toolchain; ADR with the decision; fallback is worker containment (§5.6). — `wasm-bridge-engineer`
- P2.5 Build pipeline: `cargo xtask wasm` → `wasm-bindgen --target web` → `wasm-opt` → `packages/engine-client/dist`; dev mode with fast incremental rebuild and Vite reload. — `devops-engineer`
- P2.6 `packages/engine-client`: worker bootstrap, typed RPC (promise per request id, cancellation, transferables), event stream, crash detection + respawn + journal restore hook. — `wasm-bridge-engineer`
- P2.7 Virtual filesystem for the engine (xrefs, scripts, LISP files, plot configs, templates): in-memory map fed from IndexedDB/server. — `rust-core-engineer`
- P2.8 Browser font registry bootstrapping: bundle open-licence fonts (Latin, CJK, Arabic subsets) under `apps/web/public/fonts`, lazy fetch + `register`; map common drawing font names (Arial, Helvetica, Times, Courier, simplex/romans SHX names) to metric-compatible open fonts or the stroke font. — `wasm-bridge-engineer`
- P2.9 Tests: `wasm-bindgen-test` in headless Chromium for facade calls; Vitest browser tests for `engine-client` RPC (open sample, `line` command, undo, save round-trip). — `test-engineer`

### Phase 3 — GPU renderer in the worker
Goal: the drawing renders in the browser at 60 fps with pan/zoom, previews and overlays, matching the source's visual output.

- P3.1 Create `bidcad-render-gpu`: move `MeshData`, `build_mesh`, `choose_origin`, chunking, WGSL from the source canvas code; no egui. — `gpu-renderer-engineer`
- P3.2 wgpu surface from `OffscreenCanvas` (WebGPU, fallback WebGL2), device-loss recovery, resize/DPR handling, MSAA where available. — `gpu-renderer-engineer`
- P3.3 Pipelines `line/tri/quad` + uniforms; wide lineweights; dash discard; premultiplied blending; wipeout breaks. — `gpu-renderer-engineer`
- P3.4 Stencil clipping for paper-space viewports and layouts (paper sheet, shadow, printable area). — `gpu-renderer-engineer`
- P3.5 Overlays: grid/axes/UCS icon, crosshair + pickbox, osnap markers, tracking vectors, grips, selection highlight, window/crossing rectangles, rubber-band previews, drag transforms (uniform matrix, no re-tessellation), infinite lines. — `gpu-renderer-engineer`
- P3.6 Rebuild scheduler: zoom/LOD bands, build window, cancellation, incremental chunk rebuild, time-sliced builds so input stays responsive. — `performance-engineer`
- P3.7 ViewCube / navigation bar equivalent (2D: rotate view/UCS, zoom controls) rendered in the worker or as DOM overlay. — `gpu-renderer-engineer`
- P3.8 Visual regression: golden images from tiny-skia raster for deterministic baselines; Playwright screenshot tests of the GPU canvas with tolerance. — `test-engineer`
- P3.9 Performance targets verified (§1 criteria) on the sample drawings and a generated 100k-entity drawing. — `performance-engineer`

### Phase 4 — Web application shell (first usable product)
Goal: a person can open BidCad in the browser, open a DXF, draw, edit, save — locally, without the backend.

- P4.1 Scaffold `apps/web` (Vite 8, React 19 + Compiler, TS 7 strict, Tailwind 4, Biome, Vitest, Router); `packages/ui-kit` tokens (dark/light), typography, spacing, focus styles. — `frontend-engineer`
- P4.2 Own icon set v1 (draw/modify/annotate/layers/view/file icons) as optimized SVG React components; `cargo xtask assets`-equivalent check for TS assets (every asset original or OFL/CC0 and listed). — `ui-designer`
- P4.3 Workbench layout with resizable/dockable regions and persisted layout. — `frontend-engineer`
- P4.4 Canvas host: OffscreenCanvas transfer, pointer/keyboard/wheel capture, pointer lock rules, touch/pen/trackpad pinch, context-menu suppression, focus model ("typing goes to the command line"). — `cad-interaction-engineer`
- P4.5 Command line: prompt display with clickable keywords, history (virtualized), AutoComplete over commands/aliases/sysvars, Up/Down recall, F2 expanded history, copy. — `cad-interaction-engineer`
- P4.6 Menu bar + quick-access toolbar + tool sets generated from the command registry and a curated layout JSON. — `frontend-engineer`
- P4.7 Status bar: live coordinates, mode toggles bound to sysvars, model/layout tabs, annotation scale. — `frontend-engineer`
- P4.8 Layers palette + Properties palette (multi-selection, varies, per-type fields, edits via commands). — `frontend-engineer`
- P4.9 File handling: new (metric/imperial), open via File System Access API (+ `<input type=file>` fallback), drag & drop, save/save-as DXF (version picker), download fallback, recent files, file tabs, dirty indicators, close prompts. — `frontend-engineer`
- P4.10 Journal autosave + crash recovery UI (Drawing Recovery panel). — `wasm-bridge-engineer` + `frontend-engineer`
- P4.11 i18n infrastructure + English and Spanish catalogs for all shell strings. — `i18n-engineer`
- P4.12 E2E smoke: open sample, draw line/circle via command line, undo/redo, change layer, save DXF and re-open, crash-recovery scenario. — `test-engineer`

### Phase 5 — Interaction parity with the desktop workflow
Goal: drafting feels identical to the desktop experience users know.

- P5.1 Dynamic input (pointer input, dimension input, Tab between fields, relative entry). — `cad-interaction-engineer`
- P5.2 Selection: click, window, crossing, lasso (press-drag), Shift-remove, selection cycling badge, PICKFIRST/PICKADD, Quick Select dialog. — `cad-interaction-engineer`
- P5.3 Grips: hot grips, Space cycling Stretch/Move/Rotate/Scale/Mirror, multifunctional grip menus, dynamic block grips. — `cad-interaction-engineer`
- P5.4 Context menus (canvas idle / with selection / during command, command line, tabs, palettes). — `frontend-engineer`
- P5.5 Dialogs batch A: Options (all tabs), Drafting Settings, Drawing Units, Layer Properties Manager, Linetype Manager, Text Style, Dimension Style manager, Point Style. — `frontend-engineer`
- P5.6 Dialogs batch B: Hatch & Gradient + pattern picker, Insert Block / Blocks palette, Block Attribute Manager, Attribute editor, MText in-place editor (rich text toolbar), Table editor, Multileader style, Quick Properties. — `frontend-engineer` (MText editor: `cad-interaction-engineer`)
- P5.7 Dialogs batch C: Page Setup, Plot + Plot Preview, Plot style editor, Parameters Manager, Constraint Settings, Command Aliases editor, QuickCalc, External References palette, Named Views, View Manager. — `frontend-engineer`
- P5.8 Keyboard shortcut system (F1–F12 toggles, Ctrl combos, customizable, conflicts detection). — `cad-interaction-engineer`
- P5.9 Every command in the registry reachable and its interactive prompts verified by an automated parity test that walks `registry.commands`. — `test-engineer`

### Phase 6 — Files, output, fonts, offline
Goal: complete file exchange in the browser and with the server.

- P6.1 In-browser: DXF read/write (all versions offered), SVG import/export, PDF plot/export, PNG export, executed in the export worker for large drawings. — `file-formats-engineer`
- P6.2 DWG via server (`/api/v1/convert`) with progress, size limits, clear errors; offline message when unavailable. — `file-formats-engineer` + `backend-engineer`
- P6.3 Print: PDF generation + browser print dialog; plot styles (CTB/STB text and binary readers). — `file-formats-engineer`
- P6.4 Fonts: Local Font Access API opt-in, user font upload into the project, SHX font reader (own implementation from public format knowledge). — `file-formats-engineer`
- P6.5 PWA: service worker, offline app shell, installable, file handling (`launch_queue` for `.dxf`), background sync of journals. — `frontend-engineer`
- P6.6 Migrate the 15 source i18n catalogs (TSV) to JSON, re-key, remove strings naming the old product. — `i18n-engineer`
- P6.7 Round-trip test corpus of synthetic drawings (every entity kind, every table) for DXF; property-based hostile-input tests for every reader. — `test-engineer`

### Phase 7 — Backend platform (headless, host-integrated, no accounts)
Goal: drawings, versions, conversion and plotting served by a reusable Rust backend that a host product can mount; standalone localhost mode with no login.

- P7.1 `apps/server` + `crates/server-core` scaffold: library router + thin binary, config from env, graceful shutdown, tracing, health/ready, RFC 9457 problem+json errors. — `backend-engineer`
- P7.2 Schema (own PostgreSQL schema `bidcad`) + sqlx migrations (§5.7 resources), dev seed. — `backend-engineer`
- P7.3 Host context: `HostContextProvider` trait, `LocalProvider`, `TrustedProxyProvider` (HMAC-signed context header), rate limits, input caps. — `backend-engineer` (review: `security-auditor`)
- P7.4 Drawings and versions: upload, content-addressed blobs via `FileStore`, version list/get/restore, thumbnails (server-side PNG render). — `backend-engineer`
- P7.5 Conversion and plot services (DWG⇄DXF, PDF/PNG/SVG) running the engine in bounded blocking tasks with timeouts and memory caps. — `file-formats-engineer`
- P7.6 OpenAPI generation + `packages/api-client` generation + TanStack Query hooks; contract test in the gate. — `backend-engineer`
- P7.7 Web: local workspace browser (drawings list, versions panel, open/save to the server from the workbench) — no sign-in, no accounts. — `frontend-engineer`
- P7.8 `packages/workbench` embeddable build (`mountBidCad`, `<BidCadWorkbench/>`, host bridge, scoped CSS, CSP-compatible workers/wasm) + an integration guide `docs/integration.md` with a minimal host example. — `frontend-engineer` + `wasm-bridge-engineer`
- P7.9 Server tests: unit + integration (labelled Docker PostgreSQL, cleaned), host-context HMAC tests. — `test-engineer`
- P7.10 Security review of the backend and the embed surface. — `security-auditor`

### Phase 8 — Collaboration and automation
- P8.1 WebSocket hub per drawing: authoritative headless `Session`, op sequencing, rebase protocol, snapshots, reconnection. — `collaboration-engineer`
- P8.2 Presence: cursors, selections, active command, user colours (identity from the host context). — `collaboration-engineer`
- P8.3 Comments and markups (pinned to world coordinates / entities), notifications. — `backend-engineer` + `frontend-engineer`
- P8.4 MCP over streamable HTTP (`rmcp`), protected by the host context (local token in standalone mode), per-drawing sessions, audit. — `mcp-engineer`
- P8.5 `bidcad-cli` modernized (convert, run, mcp stdio, perf) as a native binary (no container: REGLAS R-22). — `mcp-engineer`
- P8.6 Concurrency/fuzz tests of the op protocol (random interleavings converge). — `test-engineer`

### Phase 9 — Feature parity: alpha gate (inherited gaps)
- P9.1 Object snap tracking, extension and parallel snaps, FROM/M2P/TK, snap overrides. — `cad-geometry-engineer`
- P9.2 Unstub TRIM/EXTEND, OFFSET, ROTATE, PLINE, SPLINE, MTEXT, MLEADER prompt options. — `cad-geometry-engineer`
- P9.3 Exact ellipse/spline geometry and correct polyline offsets. — `cad-geometry-engineer`
- P9.4 Block editor, REFEDIT for xrefs, XCLIP, groups dialog. — `cad-geometry-engineer`
- P9.5 Plot styles honoured in plots; binary CTB/STB/PC3 readers. — `file-formats-engineer`
- P9.6 Lossless DWG/DXF save (keep unmodelled content), save at a chosen version, native MULTILEADER. — `file-formats-engineer`
- P9.7 AUDIT, RECOVER, autosave parity. — `rust-core-engineer`

### Phase 10 — Feature parity: beta depth
- P10.1 Dynamic block authoring (parameters, actions, visibility states, lookup tables). — `cad-geometry-engineer`
- P10.2 Annotation depth: DIMSTYLE manager completeness, smart DIM, geometric tolerance dialog, MLEADER multiple landings, MTEXT columns/fields/spell check, table formulas, annotative scales. — `cad-geometry-engineer` + `frontend-engineer`
- P10.3 Hatch library expansion (own patterns), MPolygon, region boolean robustness. — `cad-geometry-engineer`
- P10.4 SETVAR coverage to the full documented variable list. — `rust-core-engineer`
- P10.5 Sheet sets, eTransmit-like project packaging, data extraction. — `backend-engineer` + `frontend-engineer`
- P10.6 LISP depth (file functions over the virtual FS, DCL dialogs rendered in React). — `rust-core-engineer` + `frontend-engineer`

### Phase 11 — 3D engine (expanded 2026-12-22, REGLAS R-45, ADR-0007)
Goal: from a floor plan to a finished 3D render inside BidCad, a ready Blender file, and a whole model an AI can create in one call.
- P11.1 3D engine ADR and shared types: `docs/adr/0007-3d-engine.md`, `doc::Model3d`, crates `mesh`, `scene`, `raytrace`. — orchestrator
- P11.2 Mesh kernel: outlines, primitives, extrude/revolve/sweep/loft, booleans, sections, feature edges, normals, UVs, volumes. — `cad-geometry-engineer` (opus)
- P11.3 Scene evaluation: walls with doors and windows, slabs, roofs, stairs, pipes, ducts, blocks, thickness; materials library; 2D view from the 3D model (hidden lines). — `cad-geometry-engineer` (opus)
- P11.4 Component library: parametric furniture, kitchen, bathroom, appliances, lamps, outdoor, plants, services equipment. — `cad-geometry-engineer` (opus)
- P11.5 Path tracer: photographic renders in the CLI and in a lazily loaded browser module. — `gpu-renderer-engineer` (opus)
- P11.6 Interchange: GLB, OBJ, STL, Blender script and headless render; GLB/OBJ/STL import; 3D objects in DXF. — `file-formats-engineer` (opus)
- P11.7 Engine commands: solids, building objects, materials, lights, cameras, sun, sections, schedules; 2D commands on 3D objects. — `rust-core-engineer` (opus)
- P11.8 Plan to model: recognise walls, openings, rooms and furniture of a 2D plan. — `cad-geometry-engineer` (opus)
- P11.9 One-document model for AI (`model3d.apply`), schema and catalogue queries, MCP and CLI tools, render as image. — `mcp-engineer` (sonnet)
- P11.10 Interactive 3D view: orbit, perspective, visual styles, shadows, picking, section box, walk. — `gpu-renderer-engineer` (opus)
- P11.11 3D user interface: 3D menu and tools, view cube, material browser, component browser, sun, render and export dialogs. — `frontend-engineer` (sonnet)
- P11.12 End-to-end proof: the furnished house from plan to render and Blender through commands only; defects found on the way fixed. — orchestrator + owning agents
- P11.13 Browser engine size after the 3D work: cursor code in its own crate, commands built for size, then the 3D code in a module loaded on demand. — `performance-engineer`
- P11.14 Small, fast 3D files: shared blocks and light meshes in DXF, small GLB, Blender pictures that match ours. — `file-formats-engineer`
- P11.15 A 3D camera anyone can move, walking that starts inside a room, and a visible loading state for everything slow. — `cad-interaction-engineer`
- P11.16 The furnished house in 3D in about two seconds: sliced scene build, pattern images and plan symbols. — `performance-engineer`
- P11.17 Layers by group: search, multi-selection, isolate, saved views. — `frontend-engineer`
- P11.18 3D that follows the plan: update from the plan after changes, keeping what was edited or added by hand. — `cad-geometry-engineer`
- P11.19 Fast renders without a graphics card (R-49): vector instructions (the wasm build does not enable them today), one scene shared by all workers instead of a copy each, clean tiles stop early, a denoiser that allows far fewer samples, the prepared scene reused between pictures; less memory. Measured for each quality at 720p and 1080p. — `performance-engineer`
- P11.20 Picture formats: ready-made vertical, horizontal, square and paper shapes, sizes saved by the person, PNG/JPEG/WebP, and the frame of the picture shown in the 3D view before rendering. — `frontend-engineer`
- P11.21 Camera tours: stops with position, target, lens and time, stored in the drawing; made by hand, by recording a walk, or ready-made (orbit, tour of the rooms); smooth and never through walls; played and scrubbed in the 3D view; exported as MP4 or WebM (shape, resolution, frame rate, quality) in slices with progress and cancel, from the 3D view with improved light, or path traced frame by frame; an animated camera in the GLB and Blender files; the same through commands, CLI and MCP. — `cad-interaction-engineer` Default 1080p at 30 fps; 24 and 60 to choose (R-47).
- P11.22 Path tracer on the graphics card, any maker (R-46): WebGPU compute shaders over the same scene and materials as the processor renderer, denoised, with a time limit per slice so that the desktop never freezes; processor renderer when there is no card. Measured against the processor renderer and Blender on the same machine and scene. — `gpu-renderer-engineer`
- P11.23 Four viewing modes: wireframe, solid, materials, and rendered live with the path tracer while the camera rests (R-48). The materials mode has a sky and a horizon, also seen through windows from inside, instead of the background of the program. — `gpu-renderer-engineer`
- P11.24 3D view details: framing of vertical pictures, water in the 3D view, clicks that wait for commands already sent, faster 3D export. — `rust-core-engineer`
- P11.25 Plan and 3D side by side (R-50): one button and one command enter and leave the split; a divider that is dragged (mouse, touch, keys) and remembered; side by side on wide windows, one above the other on narrow ones; both show the same document: a change in the plan is seen in 3D at once (with P11.18), selection and hover are shared, and choosing a wall in one shows it in the other; each half keeps its own camera, cursor and tools, and the command line serves the half in use. One drawing and one mesh cache for both, and a half that did not change is not drawn again. Leaving the split, resizing, losing the graphics device, closing a tab and undo in any state are tested. — `cad-interaction-engineer`
- P11.26 Storeys that are decided, not guessed (R-51): the drawing keeps its storeys (name, order, floor level, floor-to-floor height of each one, the area of its plan on the sheet, the point that lines up with the storey below, whether it is used, repeated typical storeys). The recognition only proposes them, with how sure it is and why; whatever is doubtful is asked before anything is built. A storeys panel shows them stacked in a section and over each other in plan, where the person changes any value, and the same is done by commands, MCP and CLI for an AI. What was corrected is never guessed again. Checks after every build, each with its place, its reason and the command that corrects it: walls and columns with nothing under them, storeys that do not line up, stairs that do not reach the next floor or have no opening or headroom, slabs and roofs that miss or overlap, heights that contradict the level marks, openings above the wall, two plans in one storey, shafts and pipes that do not continue. The findings are for whoever is working: they never appear in a plot, PDF, picture, video, DXF, DWG or 3D export, whose content is only the drawing (a test looks for them in every format). They help to find mistakes; they do not replace the engineer's structural calculation, and BidCad says so. Proof with houses of two and three storeys, one with a basement and one with split levels, from plan to render. — `cad-geometry-engineer`, panel by `frontend-engineer`

### Phase 12 — Hardening and release
- P12.1 Performance budgets enforced in CI (bundle size, wasm size, open/render timings). — `performance-engineer`
- P12.2 Accessibility audit (WCAG 2.2 AA for all non-canvas UI). — `frontend-engineer`
- P12.3 Full security audit + dependency audit + container scan. — `security-auditor`
- P12.4 Production deployment artefacts (deferred: **no dockerization of the project until the owner asks**, REGLAS R-22); meanwhile: native release builds, Caddy config for a host install, backups, migrations runbook. — `devops-engineer`
- P12.5 Documentation: user guide, admin guide, API docs. — `docs-writer`
- P12.6 Release checklist and v1.0.0. — orchestrator

---

### Phase 13 — Commercial product: licences, memberships, AI and customization (added 2026-11-04, REGLAS R-38)
Goal: sell BidCad as licences or memberships; AI-operable; customizable end to end. Identity and billing come from the host (R-33, D-14); BidCad enforces signed entitlements.
- P13.1 Licensing/membership ADR (tiers, host-issued signed entitlements, offline tolerance, feature flags, metering hooks, trial, safe expiry). — `software-architect`
- P13.2 Entitlement enforcement in workbench, engine host and server. — `backend-engineer` + `frontend-engineer`, review `security-auditor`
- P13.3 Cancelled (R-61, 2026-12-24): no AI inside BidCad; everyone uses their own through MCP. Was: in-app AI assistant over MCP. — `mcp-engineer` + `frontend-engineer`
- P13.4 Full customization (workspaces, toolbars, menus, shortcuts, themes, UI scale, profiles). — `frontend-engineer` + `ui-designer`
- P13.5 Friendliness pass: direct manipulation for command-heavy workflows, usability tests. — `ui-designer` + `cad-interaction-engineer`

### Phase 15 — BidCad on the web: accounts, one place at a time, AI connection, companies (added 2026-12-24, REGLAS R-62 to R-70)
Goal: BidCad is hosted and paid per person (R-62 to R-70). Everyone logs in at one place, never loses work, uses their own AI on the drawing that is open, and nobody reaches what belongs to another. Approved by the owner 2026-12-24.
Replaces "no accounts" in §5.7, phase 7 and phase 13. Values the owner can still change: a place is given to another person at most once in 30 days; 7 days after a failed payment before read only.
- P15.1 ADR-0009: accounts, one place at a time, tenancy, saving, MCP on the open drawing, memberships; threat model. — `software-architect`; review `security-auditor` (opus)
- P15.2a Frame and database: empty crates, all tables of ADR-0009 §8.1, roles, policies, `may`, `end_session`, `permissions.json`, SQL tests, `scripts/test-db.sh`. — `backend-engineer`
- P15.2b Server base: configuration, connections, nothing twice (first part of P15.22), errors, messages of the socket, frame of the isolation tests, layer rule, gate stage, `server_has_no_engine`, S14. After the frame of P15.2a. — `backend-engineer`
- P15.3 Accounts: sign up, mail confirmation, log in, recover and change password or mail (current password asked, notice by mail); finding 20 (login), 25 (which browser is new), S6, S7, S18 (mail), S19. — `backend-engineer`
- P15.4 One place at a time: notice with browser and time, confirm or cancel, tabs of one browser are one place, session tied to a key the browser does not hand out; findings 20 (sockets), 26, S3, S5, S7. — `backend-engineer`; review `security-auditor` (opus)
- P15.5 Continuous saving and versions on the server, built on the recovery journal; work done offline comes back as a version of its own and never overwrites newer work. — `wasm-bridge-engineer`
- P15.5a Records that hold the result of a step, versions in the same exact format, digest, undo and redo as ordinary records, one call of an AI one step; one check for records and versions, tested with records changed at random, and every drawing a file gives passes it; every released format stays readable, sample files in the gate. — `rust-core-engineer`
- P15.5b Drawings, one writer each, log and versions on the server; findings 21, 22, 25 (counted at every opening), S1, S2, S4, S11 to S13, S15, S18. — `backend-engineer`
- P15.5c Journal per account and drawing, sealed, storage errors said, uploader, separate versions; finished files sealed (24); recovery after a crash from the same journal. — `wasm-bridge-engineer`
- P15.5d Opening safely: version and records in a worker of its own with the checks of a file; what does not open shows the last good state; the engine keeps to the rights; a download makes a DXF and nothing else. After P15.5a and P15.9a. — `wasm-bridge-engineer`
- P15.5e File storage of our own (R-96, ADR-0009 §3.6): parts that go on after a cut, sum compared before a file counts, never overwritten, on the disk before it is called saved, full or failing disk said and nothing lost, damaged files noticed, a missing disk refused; no known vulnerability, reviewed by the security auditor. Before P15.5b. — `backend-engineer`
- P15.6 Handing over the session without loss: pending work goes up before the other place closes; tests that cut the network, close hard and take the session in the middle of a command. — `test-engineer`
- P15.7 Pages: sign up, log in, "open elsewhere", drawings, versions, account. — `frontend-engineer`
- P15.8 MCP connector: standard sign-in from the AI, permission asked on screen, one connection per account, short permissions that renew, works on the open drawing and stops with the session; finding 20 (open calls). — `mcp-engineer`; review `security-auditor` (opus)
- P15.9 Short list of reviewed MCP tools for the web, no files of the computer; a test fails when another tool shows up; what the AI does is undone in one step; deleting and sharing ask the person. — `mcp-engineer`
- P15.9a File of allowed tools and commands, with the test that fails for a new one. — `mcp-engineer`
- P15.9b Calls of the AI in the open tab, one undo step each. After P15.8; finding 26 (jobs of an AI). — `mcp-engineer`
- P15.10 Companies: owner, administrator, member; places bought, given and taken back; drawings stay with the company. — `backend-engineer`
- P15.11 Memberships: monthly, quarterly, yearly, part of a period, failed payment, read only but always able to open and download; payment provider behind one interface (provider open: owner decides the country); finding 23, S16, S17; can start after P15.2 with a pretended provider. — `backend-engineer`
- P15.12 Final pass over the isolation tests of P15.2: each wall switched off in turn, former members, races. — `test-engineer`; review `security-auditor` (opus)
- P15.13 Load: hundreds of simulated people with an AI; heavy work stays on the customer's computer; Times Square as the heavy file. — `performance-engineer`
- P15.14 Formats: DWG on the web first (P7.5), then DGN, DWF and IFC; Revit and SketchUp files researched, no promise. — `file-formats-engineer`
- P15.14b Objects of other programs (survey points, pipes, architectural walls and the like) are drawn from the picture stored with them in DWG and DXF: seen, printed, snapped to, kept unchanged, and said to be of another program. In one real site map they are 19,669 of 44,461 objects. — `file-formats-engineer`
- P15.14c Sheets and views of files of other programs: the paper starts where the file says (margins, plot origin), on the screen and in print, so that the drawing is not 3 to 20 mm off; a file opens on the view it was saved with, and stray objects far away do not make it open as an empty screen. After P15.14a. — `file-formats-engineer`
- P15.15 README as a product page and the manual in `docs/`, kept up to date with every delivery (R-65). — `docs-writer`
- P15.16 Complete security review before opening to the public (ADR-0009 §9.4), by us (R-98), each part by a reviewer who built none of it. — `security-auditor`
- P15.17 Later: one-time codes and authenticator apps (R-67). — `backend-engineer`
- P15.18 Help > Licenses: one plain list of the libraries that reach the customer, with licence and address, made from the lock files, and a check that fails when one is missing (R-74). — `compliance-auditor` + `frontend-engineer`
- P15.19 Hosting. First on paper (ADR-0011): the seven points of ADR-0009 §8.4, alarms, mail, second address (S8, S9). Then a test system with invented drawings, reachable from outside, sign-up closed (S10), before P15.8. — `software-architect`
- P15.19b Copy outside the server, storage outside for old versions, monthly test of a restore (ADR-0009 §8.7): planned, **not now** (R-95); starts only on the owner's word; S20. — `devops-engineer`
- P15.20a Legal texts written by us (R-98): terms, privacy, agreement on customer data, renewals, leaks. — `general-purpose` (opus)
- P15.20b Export and deletion of an account, invoices, stored consent. — `backend-engineer`
- P15.21 Architecture documents in `docs/architecture/` with diagrams (R-89): overview and parts, hosting, data, processes step by step, states, roles and screens, security, operation, tests; one glossary; a check that every diagram is readable by GitHub. — `software-architect` with `backend-engineer`, `frontend-engineer`, `devops-engineer`, `test-engineer`, `security-auditor`, `docs-writer`
- P15.22 Nothing happens twice (R-88): one key per action of a person, repeated requests answer the same, payment events once, a daily comparison with the payment provider, tests with double clicks and repeated, late and swapped events. — `backend-engineer`
- P15.23 Plan of resources of the server (`docs/architecture/server-baseline.md`): share for BidCad, disk per person and history, where files live, copies, alarms, when to move to a server of its own; a test that proves no 2D, 3D, render or export ever runs on the server (R-90). — orchestrator + `devops-engineer`
- P15.23a Measure the history with real steps (`docs/architecture/resources.md`): size of steps, versions and differences, block size and level of compression, time to open, small to huge drawings; block size at 4 MiB per drawing and 64 MiB per account, on the new records; confirms or corrects the 10 GB of the database. — `performance-engineer`
- P15.23b Simulate 100, 500 and 1,000 people against the server program, use of memory, processor, connections and disk per person; after P15.5b; an AI at the highest speed for hours; the rows of 1,000 people fit the database. — `performance-engineer`
- P15.24 Exports keep what was chosen (R-94): a picture that does not fit in memory is made in parts instead of refused (`render3d.ts` `renderSize`); paper at the best quality no longer goes from 300 to 200 dpi by itself (`renderFormats.ts` `resolutionOf`); no other video container than the one shown and accepted; a render under way counts as activity for the logout of R-82; a render counts as activity only if it began within 12 hours after the person's last touch. — `gpu-renderer-engineer`
- P15.25 A smaller download: the engine is 8.0 MB gzip and 5.1 MB brotli, over its budget of 5.18 MB gzip and 3.5 MB brotli. Find what fills it, load parts such as 3D or LISP only when they are used if that pays, served compressed beforehand; no command and no speed is lost. — `performance-engineer`

### Phase 14 — BidCad as a program to sell (added 2026-12-22, owner request; executable and installer DROPPED by the owner 2026-12-24, R-62)
Goal: one executable the customer opens; it shows BidCad in the browser from localhost and lets an AI drive it over MCP, without the project and without readable code. One payment. Nothing that runs on a customer's computer is impossible to copy: the aim is that copying costs more than buying.
Measured 2026-12-22: the browser engine still holds 196 internal source paths and 333 paths of the build machine's home folder; the interface is minified JavaScript, the easiest part to read; local MCP works with 21 tools, on files and not on the drawing open in the browser.
- P14.1 Executable in Rust with interface, engine, fonts and MCP inside (no Electron): finds a free port, listens on this computer only, opens the browser. — `devops-engineer` + `backend-engineer`
- P14.2 MCP in the same program, with a button to connect an AI and the user's permission; AI and person work on the same open drawing. Priority of this phase. — `mcp-engineer`
- P14.3 Signed installers and updates: Windows first, then Linux and Mac (order to confirm with the owner). — `devops-engineer`
- P14.4 Release builds without source paths, internal names or personal data; a check fails when one comes back. — `devops-engineer`
- P14.5 Own interface code obfuscated, with its speed measured; the most valuable parts (plan to 3D, render, licences) in the native program instead of the browser. — `software-architect` + `wasm-bridge-engineer`
- P14.6 Encrypted internal files, integrity check, and a hidden mark per customer that tells where a leaked copy came from. — `security-auditor` + `backend-engineer`
- P14.7 One-payment licence: signed key that works offline and can move to another computer; whatever happens to the licence, the customer can always open and save their drawings. Builds on P13.1. — `software-architect` + `backend-engineer`
- P14.8 Final test: an agent tries to rebuild the product from the executable alone; what it finds is fixed. — `security-auditor`
Owner decisions before selling: (a) third-party licences: the reference project (MIT/Apache) and the libraries ask for their notices to be included in what is distributed, which R-25 forbids; proposal: a separate file inside the installer, reviewed by us (R-98); (b) trademark, code registration and terms of use; (c) updates included for ever or for one year (proposal: one year); (d) Windows first.
Also pending, noted with it: test on a real phone, lighter engine download, MCP over the internet (P8.4), web API (Phase 7).

Also in Phase Q: Q.13 colour picker for every swatch and an audit of controls that look interactive but are not (REGLAS R-39).

## 7. Quality gate

### 7.1 Full gate (`scripts/gate.sh`) — orchestrator only
Runs in this order and stops at the first failure:
1. `cargo fmt --all -- --check`
2. `cargo clippy --workspace --all-targets --locked -- -D warnings`
3. `cargo nextest run --workspace --locked`
4. `cargo check --target wasm32-unknown-unknown` for wasm crates + `cargo xtask wasm` build
5. `cargo xtask layers` · `cargo xtask assets` · `cargo xtask branding` · `cargo xtask types --check`
6. `cargo deny check` · `cargo audit` · `cargo machete`
7. `pnpm install --frozen-lockfile` · `pnpm biome ci` · `pnpm -r typecheck` · `pnpm -r test` (Vitest) · `pnpm audit --prod`
8. `pnpm --filter web build` (bundle size budget)
9. Playwright E2E (`pnpm e2e`) against the built app (+ server when Phase 7 exists)
10. Cleanup (`scripts/cleanup.sh --gate`)

Stages whose parts do not exist yet print `SKIP (not present yet)`; they never pass silently.

### 7.2 Scoped tests — specialist agents
Agents run **only** the tests for what they touched: `scripts/test-scope.sh rust <crate> [filter]`, `scripts/test-scope.sh ts <package> [file]`, `scripts/test-scope.sh e2e <spec>`. They **never** run `scripts/gate.sh`.

---

## 8. Agent model and orchestration

### 8.1 Model policy (owner rule: never inherit the orchestrator's model)
| Work type | Model | Agents |
|---|---|---|
| Research, lookups, inventories, logs, translations, mechanical edits | **haiku** | `codebase-researcher`, `i18n-engineer`, `compliance-auditor`, `docs-writer` |
| Standard implementation (UI components, endpoints, tests, scripts, configs, dependency bumps, code review) | **sonnet** | `frontend-engineer`, `ui-designer`, `backend-engineer`, `devops-engineer`, `test-engineer`, `dependency-manager`, `code-reviewer`, `mcp-engineer` |
| Complex/critical (engine internals, WASM bridge, GPU, geometry algorithms, file formats, interaction state machines, collaboration, security, performance, architecture) | **opus** | `rust-core-engineer`, `wasm-bridge-engineer`, `gpu-renderer-engineer`, `cad-geometry-engineer`, `file-formats-engineer`, `cad-interaction-engineer`, `collaboration-engineer`, `security-auditor`, `performance-engineer`, `software-architect` |

Every `Agent` call passes an explicit `model` matching this table (or uses an agent whose definition pins it). A task that turns out harder than its class is re-dispatched to the next tier, never silently continued on a weaker model.

### 8.2 Parallel work protocol
1. Orchestrator picks independent tasks from `TAREAS.md` (no shared files), writes the brief (task id, files owned, acceptance criteria, scoped test command).
2. Each agent works in its **own git worktree** (`isolation: "worktree"`, branch `agent/<task-id>`) with a **private `CARGO_TARGET_DIR`** (`$HOME/.cache/bidcad/targets/<task-id>`, on the Linux filesystem, not the NTFS data disk) and touches only the files it owns.
3. The agent writes tests first where practical, runs **only its scoped tests**, cleans its resources (§9), and returns a handoff report: files changed, tests run + results, follow-ups, resources cleaned.
4. The orchestrator merges branches **one at a time** into `main` only when **no agent is modifying the main working tree**, then runs the **full gate**.
5. Gate green → commit + push + `BITACORA.md` entry + tick `TAREAS.md`. Gate red → revert the merge, send the failure output back to the same agent (SendMessage) with precise instructions; repeat.

---

## 9. Resource hygiene (every agent, every time)
- Delete temp files you created (scratch dirs, downloaded archives, test outputs, screenshots) before reporting.
- Kill every process you started (dev servers, watchers, browsers, `cargo` builds, `node`, Playwright) — no orphaned or zombie processes; verify with `scripts/cleanup.sh --check`.
- Delete your private `CARGO_TARGET_DIR` when your task is done; never leave multi-GB targets behind.
- Docker: only resources labelled `com.bidcad.project=bidcad`; `docker compose down -v` for test stacks; prune only labelled images/containers/volumes/networks; never touch unrelated containers.
- Caches: `pnpm store prune`, `cargo cache`-style cleanup of stale registries only when the orchestrator schedules it; Playwright test results and traces removed after reading.
- Memory: run builds with bounded parallelism (`CARGO_BUILD_JOBS` ≤ 4 per agent when several agents run) so the 16 GB machine never swaps.

---

## 10. Engineering standards (summary; details in skills)
1. **Never crash** (see §5.6) — outranks feature work.
2. **Everything is a command** — UI never implements CAD behaviour; it calls commands.
3. **Programmatic calls never open dialogs.**
4. **Dependencies:** latest stable, pinned in lockfiles, audited, licence-checked; no unmaintained crates/packages; upgrades in dedicated commits (`deps:` prefix) with the gate green.
5. **Tests:** every feature lands with tests; every bug fix with a regression test; hostile-input tests for every parser and every JSON command parameter.
6. **Clean-room and assets:** no commercial vendor's icons, fonts, patterns, linetypes, templates, help text or screenshots; every non-code asset original or OFL/CC0/permissive and listed in `docs/assets.md`.
7. **No third-party branding** in product, docs, metadata or UI.
8. **Commits:** Conventional Commits (`feat(engine): …`), small and focused, English.
9. **Docs:** every architectural decision gets an ADR; `docs/architecture/` kept current; `node scripts/check-diagrams.mjs` passes.

---

## 11. Owner decisions (resolved 2026-10-22)
- Remote: private GitHub repository `ldikay99/BidCad` (REGLAS R-32, D-13).
- Licence: BidCad Proprietary License, root `LICENSE` (R-31, D-12).
- Hosting / email provider / domain: not needed — the product is tested locally first (R-30). Email in development goes to the local mail catcher.
