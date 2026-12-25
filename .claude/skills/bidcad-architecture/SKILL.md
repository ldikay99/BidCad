---
name: bidcad-architecture
description: Use at the start of any BidCad task, and whenever you must decide where new code belongs, which crate may depend on which, how the browser worker/engine/renderer/server fit together, or how one user action flows through the system. The system map of crates (L0-L6), runtime topology, data flow, and the layering rules enforced by `cargo xtask layers`.
---

# BidCad architecture map

Authority: `plan.md` §4 (structure), §5 (architecture), §8 (agents). `REGLAS.md` overrides everything.
Architecture decisions live in `docs/adr/`; the living description is
`docs/architecture/` (start at its `README.md`; one name for each thing: `glossary.md`). If code and
this map disagree, the code wins: fix the map (report it) rather than bending the code.

The product is the Rust CAD core of the source repository (`/media/dikay/Disco F/cadcraft`, read-only,
renamed `bidcad-*`) compiled to WebAssembly and run in a Web Worker, drawing through wgpu onto an
`OffscreenCanvas`, with a TypeScript/React UI. The Axum server keeps accounts and drawings and passes on the calls of
an AI. **It does nothing in 2D or 3D and contains no engine (R-90, ADR-0009 §8.5).** On 2026-12-25 it is an empty frame with a finished
database (`crates/server-core/migrations`, rules in its `README.md`).

## 1. Crates and layers

A crate may depend only on **strictly lower** layers (plus external crates). Same-layer dependencies are
allowed only where `xtask/src/layers.rs` declares an intra-layer order.

| Layer | Crate | Source crate it comes from | Role |
|---|---|---|---|
| L0 | `bidcad-geom` | `geom` | `Vec2/Vec3`, `Mat3/Mat4`, `Bounds2`, arcs, polylines (`PolyVertex`, bulge), splines/NURBS, intersections, fillet/tangent circles, regions. Pure f64 maths, `serde` only |
| L0 | `bidcad-dxf` | `dxf` | DXF **tag** reader/writer: ASCII + binary, `Version` R2000-R2018, code pages (`encoding_rs`), `MAX_TAGS`. Knows nothing about drawings. Standalone (no workspace deps) |
| L0 | `bidcad-mesh` | new | triangle meshes: solids, booleans, sections |
| L0 | `bidcad-web-protocol` | new | messages of `/ws/place` and types of the web API. Standalone: the only crate of ours the server may use |
| L1 | `bidcad-color` | `color` | ACI palette, true colour, `display_rgb` (colour 7 inversion) |
| L1 | `bidcad-doc` | `doc` | `Drawing`, ~30 `EntityKind`s, tables (layers, linetypes, styles, dimstyles), blocks, layouts, header vars, `foreign` (unmodelled DXF data), persistent chunked copy-on-write `EntityStore` (`Arc<Chunk>`, so `Drawing` clones are cheap undo snapshots), `MAX_BLOCK_DEPTH`, `entity_bounds` |
| L2 | `bidcad-fonts` | `fonts` | own stroke font ("BidCad Stroke"), TrueType via `skrifa` + `harfrust` shaping, bidi, **runtime font registry** (`ttf::register(name, bytes)`) |
| L2 | `bidcad-render` | `render` | `build(&Drawing, &Space, &Options) -> DisplayList { prims, verts, tris, texts, bounds, sheet, pens }`; CPU linetype expansion, hatch/text/dimension tessellation; `tiny-skia` raster (`raster::render`, `render_png`). `rayon` only on native |
| L2 | `bidcad-constraints` | `constraints` | geometric/dimensional constraints, LM solver, expressions |
| L2 | `bidcad-scene` | new | the 3D scene: meshes, materials, lights, cameras |
| L3 | `bidcad-dwg` | `dwg` | DWG <-> DXF **byte** bridge over `acadrust` (MPL-2.0, unmodified). In `main`: CLI and tests, stubs on wasm32. **On the web DWG is read and written in the browser**, in a module and a worker of its own (in progress, P15.14a); never on the server |
| L3 | `bidcad-io` | `io` | DXF/DWG/SVG read; DXF/DWG/SVG/PNG/PDF write; plotter; `dxf_raw` preserves unmodelled data |
| L3 | `bidcad-pick`, `bidcad-raytrace`, `bidcad-pdf` | new | spatial index, selection, snaps · path tracer on the processor · reader of PDF plans |
| L4 | `bidcad-engine` | `engine` | `Session` (multi-document), about 590 commands (`CommandSpec`), prompt state machines, snaps/tracking, selection, undo, LISP, sysvars, `docpath` (virtual project filesystem rules, replaces the external docpath dependency) |
| L5 | `bidcad-protocol` | new | worker RPC envelopes, `StateDelta`, input events, DTOs; `serde` + `ts-rs` -> `packages/protocol` |
| L5 | `bidcad-render-gpu` | `ui-egui/src/gpu.rs`, `canvas.rs`, `canvas/rebuild.rs` | `MeshData`, `build_mesh`, WGSL, wgpu pipelines, overlays, rebuild scheduler. No UI toolkit |
| L5 | `bidcad-raytrace-gpu` | new | path tracer on the graphics card |
| L6 | `bidcad-wasm` | new (ideas from the source repository's browser app, `apps/*-web`) | `wasm-bindgen` facade (`cdylib`) + worker entry; installs host hooks |
| L6 | `bidcad-wasm-render`, `-wasm-trace`, `-wasm-pdf` | new | small modules of their own for the render workers, the card worker and the PDF worker |
| L6 | `bidcad-mcp`, `bidcad-film` | `mcp`, new | tools for an AI over stdio, for one's own computer; `web-tools.json` is the list of what an AI may use on the web · films without a window |
| L6 | `bidcad-server-core` | new | accounts, places, workspaces, drawings, companies, subscriptions, AI connection. No HTTP, no engine: of our crates only `web-protocol` |
| apps | `apps/server` (`bidcad-server`), `apps/cli` (`bidcad-cli`), `xtask` | | exempt from layer rules |
| TS | `apps/web`, `packages/{workbench,protocol,engine-client,ui-kit,i18n}`, `e2e/` | | the browser product. `packages/api-client`, the door to the server, comes with P15.2b |

Note the fixed point of the design: `bidcad-engine` is a pure library. It never knows whether it runs in a
browser worker or in the CLI. All I/O is injected through **host hooks** (section 4).

### Forbidden dependencies (the rules `cargo xtask layers` must enforce)

| Rule | Detail |
|---|---|
| Upward / sideways | L(n) may not depend on L(n) or higher unless `INTRA_LAYER_ORDER` lists it (e.g. `fonts` before `render`; `dwg` before `io`) |
| Standalone | `bidcad-dxf` and `bidcad-web-protocol` have **no** workspace dependencies |
| No engine on the server | `server-core` and `apps/server` use no crate of ours but `web-protocol` (and `server-core`). The test `server_has_no_engine` and the rule in `layers.rs` come with P15.2b |
| GPU | `wgpu` (and `naga`, `lyon_tessellation` if used for GPU) only in L5 and above |
| Browser | `wasm-bindgen`, `web-sys`, `js-sys`, `wasm-bindgen-futures`, `console_error_panic_hook`, `serde-wasm-bindgen` only in the `wasm*` crates (L6) and `bidcad-render-gpu` |
| Server | `axum`, `tokio`, `tower*`, `sqlx`, `argon2`, `rmcp` only in `bidcad-server-core` and `apps/server` (`rmcp` in `bidcad-mcp` too). Files go through our own `FileStore`, not `object_store` (R-96) |
| UI toolkits | none anywhere in Rust (egui/eframe/winit/rfd are rejected, plan §3.5) |
| Test kit | a `testkit` crate, if one exists, is a dev-dependency only |
| Native-only | `bidcad-dwg`, `rayon`, `std::fs`, threads: gated `cfg(not(target_arch = "wasm32"))`; wasm crates (L0-L5 + wasm) must pass `cargo check --target wasm32-unknown-unknown` |
| Unregistered crate | every workspace crate must be listed in the layer table; a new crate = a table row in the same commit |

### How `cargo xtask layers` enforces it
Source: `xtask/src/layers.rs` + `cmd_layers` in `xtask/src/main.rs`.
1. `cargo metadata --format-version 1 --no-deps` -> `layers::from_metadata` builds `Crate { name, deps }` with
   `Dep { name, kind: Normal|Dev|Build, workspace }`.
2. `TABLE: &[(&str, Class)]` maps the short name (prefix `bidcad-` stripped by `short_name`) to
   `Class::Layer(n) | Standalone | Testkit | Exempt`. `INTRA_LAYER_ORDER: &[&[&str]]` lists chains inside a layer
   (earlier may be used by later). `RESTRICTED` lists the external crates that only some layers or crates may use.
3. `check()` returns sorted `Violation`s: `Unregistered`, `Upward { from, to, kind }`,
   `StandaloneHasWorkspaceDep`, `TestkitAsNormalDep`, `Restricted` (an external crate where it may not be). **Dev and
   build dependencies count too.** Self dev-dependencies are ignored.
4. It prints a table (crate, layer, workspace deps) and exits non-zero on any violation. `cargo xtask layers` is
   stage 5 of the full gate; agents run it for a crate they touched via `scripts/test-scope.sh` or directly
   (it is cheap: metadata only).
5. `cargo xtask wasm --check` runs `cargo check --target wasm32-unknown-unknown -p <crate>` for every crate whose
   layer is <= L5 plus `bidcad-wasm` (`bidcad-dwg` is included: it compiles to stubs on wasm32 so the check proves nothing native-only leaks).
If you need a dependency the rules forbid, the design is wrong: move the code down (shared types), inject a
callback/hook, or add a trait in the lower layer. Changing the table needs an ADR.

## 2. Runtime topology

```
Browser tab
 Main thread (React, TS)                       Engine Worker (bidcad-wasm, wasm32, panic=abort)
  menus, palettes, dialogs, cmdline  --RPC-->   Session (bidcad-engine)  +  render-gpu (wgpu)
  zustand mirror of engine state    <-delta--   OffscreenCanvas (transferred once from <canvas>)
  pointer/keyboard capture, ResizeObserver      rAF loop: lisp_tick, dwell timers, redraw if dirty
  IndexedDB journal (recovery)                Export worker: the same module, run a second time
        |                                     Render, card, darkroom, video and PDF workers
        | designed: HTTPS /api/v1 + socket /ws/place (carries no drawing data)
Server (apps/server, Axum; an empty frame today): accounts, one place at a time, records and versions as
   bytes, companies, subscriptions; /mcp passes the calls of an AI to the open tab. PostgreSQL + FileStore.
```
- **The server never opens, draws, converts, renders or exports a drawing.** No engine, no `/convert`, no `/plot`, no
  collaboration hub: one person writes a drawing at a time (the pen, ADR-0009 §3.3). ADR-0004 is for later.
- One engine worker per tab hosts one `Session` with many documents (file tabs).
- Cross-origin isolation headers (COOP/COEP `require-corp`) are set by the server program and the Vite dev server.
- The main thread **never** runs CAD code, tessellation or snapping. React renders from the zustand mirror.
- wasm is single-threaded: no `rayon`, no `std::thread`, no `Instant::now()`. Long work is sliced and
  cooperative; time is a parameter.
- Crash containment: worker isolation + journal recovery (`rust-never-crash` section 4, `wasm-bridge`).

## 3. Data flow of one user action

### 3.1 Pointer move (hot path, target <= 16 ms, entirely inside the worker)
1. Main thread: `pointermove` events are coalesced once per animation frame and posted as
   `input.pointer {x, y, buttons, mods, kind}` (device pixels in the canvas; no React state update).
2. Worker: converts screen -> world with the current `View { center, height }`, and builds a
   `CursorQuery { base, deferred, corner, aperture, tol, now, shift }` from the current prompt
   (`Session::current_prompt()`): `aperture`/`tol` are pixel sizes converted to world units by the host.
3. `Session::snap_cursor(raw, &q) -> CursorSnap { point, snap, track, wait }` (engine
   `snap/tracking.rs`): running object snaps through the R-tree (`spatial::index`), grid snap, polar/object
   tracking, ortho. All snapping lives in the engine, none in the UI.
4. `Session::preview(cursor)` -> rubber-band entities, or `Session::drag(cursor)` -> `(Drag{handles, matrix, ..},
   entities)` for single-transform previews (MOVE/COPY/ROTATE/SCALE: uploaded once, drawn under a matrix).
5. Overlays (crosshair + pickbox, snap marker, tracking vectors, grips, selection highlight, grid) are
   rebuilt by `bidcad-render-gpu` from engine state; the drawing itself is a cached mesh keyed by
   `(doc uid, revision, zoom band, lod band, lwdisplay, ...)`; per frame only a small uniform changes.
6. Present to the `OffscreenCanvas`. Only when the status bar needs it, a `delta` event carries the cursor
   world coordinates (rate-limited) to the main thread.

### 3.2 A click that advances a command
`input.pointer {kind: "down"}` -> worker applies the same snap -> `Session::input_snapped(hit)` (or
`Input::Point`) -> `Interactive::input` -> maybe `Step::Done` (undo snapshot pushed, `after_command` passes:
groups, constraints, associativity) -> `revision` bumps.

### 3.3 A typed line or menu command
Command line text -> `cmd.line {text}` (`Session::cmdline`); menu/toolbar -> `cmd.start {name}` or, from a
dialog, `cmd.execute {id, params}` (JSON form, never prompts). Everything is a command.

### 3.4 Response and state mirror
Every RPC response (and every unsolicited event) carries a `StateDelta`:
`revision`, `prompt` (if changed), `logAppend` (new history lines only), `selection` (if changed),
`activeDoc`, `docs` (title, dirty, space), `tablesChanged` flags (layers, styles, blocks, layouts),
`cursor`, `running` (command name), `errors`. `packages/engine-client` applies it to the zustand stores
(`state/` slices): UI components subscribe with selectors. If a component needs more detail (layer list,
properties) it issues `query.tables` / `query.entities` when `tablesChanged`/selection says so; the delta
never ships the whole drawing. There is no per-frame polling of the engine (the egui UI did that; the web UI
must not). Worker-initiated events: `frame` (stats), `delta` (timers, LISP), `crash`, `log`.

### 3.5 Journal
After each committed revision the worker appends `{revision, command, params}` to the IndexedDB op log and
writes a DXF snapshot every N ops / T seconds (SAVETIME). Recovery = last snapshot + deterministic replay.
Therefore every state-changing path must be expressible as a recorded command (JSON form).
This is the recovery of today. What is saved on the server is another kind of record: the **result** of a step, never a
command (ADR-0009 §3.1; in progress, P15.5a).

## 4. Host hooks and injected I/O (installed at engine init by the host)

`bidcad_engine::cmd::file::{set_io(IoHooks{read, write, plot}), set_write_as, set_entity_codec, set_deliver}`
(first call wins: `OnceLock`). The engine itself does no file I/O. Hosts: `bidcad-wasm` (worker: bytes in/out
through transferables, `deliver` = message to the main thread -> browser download / File System Access),
`bidcad-cli` (native `std::fs`, `bidcad-dwg`). The server is no host: it has no engine. Details and the exact code in `wasm-bridge`.
Fonts: the host registers font bytes with `bidcad_fonts::ttf::register`. Virtual filesystem for xrefs,
scripts, LISP files, plot configs: `bidcad-engine::docpath` + a host-fed in-memory map.

## 5. Where does new code go?

| You are adding... | Put it in | Skill to load |
|---|---|---|
| geometry maths (intersection, offset, fit) | `bidcad-geom` (+ property tests) | `rust-never-crash` |
| a new entity kind / table / header var | `bidcad-doc` first, then `bidcad-io` (DXF read+write+round trip), `bidcad-render` (display list), engine snaps/grips | `cad-file-formats`, `cad-command-authoring` |
| DXF group handling, versions, code pages | `bidcad-dxf` (tags) / `bidcad-io` (mapping to the model) | `cad-file-formats` |
| a command, prompt, option, sysvar, snap mode | `bidcad-engine` (`cmd/<module>.rs`, `sysvars/`, `snap/`) | `cad-command-authoring` |
| display-list generation (hatch, linetype, text, dim) | `bidcad-render` | `webgpu-renderer` |
| GPU meshes, shaders, overlays, rebuild policy | `bidcad-render-gpu` | `webgpu-renderer` |
| a worker RPC method, `StateDelta` field, input event | `bidcad-protocol` + `bidcad-wasm` + `packages/engine-client` | `wasm-bridge` |
| browser-only glue (web-sys, file pickers, fonts fetch) | `bidcad-wasm` or `packages/engine-client` / `apps/web` | `wasm-bridge`, `react-ui-conventions` |
| a React component, dialog, palette, store | `packages/workbench/src/...` (embeddable UI), `packages/ui-kit`; `apps/web` is only the standalone shell | `react-ui-conventions`, `frontend-design` |
| an HTTP endpoint, DB table, auth rule | `apps/server` routes + `crates/server-core` services, sqlx migration; who may do it: `permissions.json`; its messages: `crates/web-protocol` | `axum-backend` |
| MCP tool | `bidcad-mcp`, and a line in `web-tools.json` that says whether an AI may use it on the web | `mcp-builder` |
| a CI/gate/xtask change | `xtask/`, `scripts/` (devops) | `parallel-agent-protocol` |
| shared types between Rust and TS | Rust DTO in `bidcad-protocol` with `#[derive(TS)]`, then `cargo xtask types` | `wasm-bridge` |

Decision rules:
1. **UI never implements CAD behaviour.** If React needs a calculation about the drawing, add a query or a
   command in the engine.
2. **Lowest layer that can own it.** Types used by more than one crate sink to the lowest common layer.
3. **Programmatic calls never open dialogs**; interactive prompts are Rust state machines, dialogs are React
   forms that call the JSON form.
4. **Determinism**: engine results depend only on session state + inputs (journal replay).
5. **No branding, no vendor assets** (`cargo xtask branding`, `cargo xtask assets`).
6. **Bounded, hostile-safe** by default (`rust-never-crash`); caps are named constants next to the reader.

## 6. Engine surface (what the facade must expose)

`Session::new/empty`, `new_drawing(metric)`, `open_drawing(..)`, `finish_open(ReadFile)`; `execute(id, &Value)`,
`start(name)`, `cmdline(text)`, `script(text)`, `input(Input)`, `input_snapped(SnapHit)`, `cancel()`;
`current_prompt()`, `prompt_text()`, `log`; `preview(cursor)`, `drag(cursor)`, `editing_mtext()`;
`snap_cursor(raw, &CursorQuery)`; `selection()/set_selection()`, `idle_click(p, shift)`, `begin_window(corner)`,
`pick_candidates`, `cycling_candidates`, `pick_cycled`; `DocState::view()/set_view(View)`, `zoom_extents()`,
`zoom_about(factor, about)`, `model_tiles()`; `command_specs()`, `CommandSpec::info(&Session)`;
`lisp_tick()`/`lisp_busy()` (pumped once per frame by the worker loop); `undo()/redo()`.
Per-document state is `DocState { doc: Arc<Drawing>, undo, redo, selection, path, title, saved, revision, space,
views, uid, ... }`; `is_dirty()` compares `Arc` pointers with `saved`. `revision` bumps whenever the drawing
changes: it is the cache key for renderer, journal and delta.

## 7. Repository and process map

- `plan.md` (what/why), `TAREAS.md` (tasks), `REGLAS.md` (owner rules), `BITACORA.md` (log): only the
  orchestrator edits the last three.
- `scripts/gate.sh` (full gate, orchestrator only), `scripts/test-scope.sh rust <crate> [filter] | ts <pkg> [file] |
  e2e <spec>` (what specialists run), `scripts/cleanup.sh`, `scripts/new-worktree.sh`.
- Specialists work in their own worktree with a private `CARGO_TARGET_DIR`; they touch only the files their
  brief owns; they clean up (see `resource-hygiene`) and return a handoff report (see `parallel-agent-protocol`).
- Model per task: research = haiku, standard implementation = sonnet, engine/wasm/GPU/geometry/formats/security
  = opus. Never inherit the orchestrator's model.

## 8. Quick orientation recipes

- "Where is X implemented?" Find the command id with `bidcad-cli commands | grep`, then
  `grep -rn '"<id>"' crates/engine/src/cmd`; the machine is a `struct <Name>M` next to its `specs()`.
- "Why does the drawing not redraw?" Did `revision` change? The renderer key is `(uid, revision, band, ..)`.
- "Why is a value stale in the UI?" Was the matching `tablesChanged`/`selection` flag set in the delta?
- "Is this crate allowed to import that?" `cargo xtask layers`.
- "Does this compile for the browser?" `cargo check --target wasm32-unknown-unknown -p <crate>`.

## 9. Pitfalls

- Importing `web_sys` or `wgpu` in `bidcad-engine`/`doc`/`render`: forbidden; inject a hook or a trait.
- Adding a second source of truth for engine state in React (copying prompts/selection into component state).
- Per-frame RPC from the main thread (pointer data must be coalesced; the hot path stays in the worker).
- Sending whole drawings or entity lists in every delta.
- Storing time (`SystemTime`) or randomness inside engine state used by commands.
- Forgetting that `Drawing` is `Arc`-shared: clone is cheap, but holding old `Arc`s in caches pins memory.
- Treating `bidcad-protocol` as a place for logic: it is data and (de)serialisation only.
