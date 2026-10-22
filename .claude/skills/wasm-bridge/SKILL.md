---
name: wasm-bridge
description: Use when working on bidcad-protocol, bidcad-wasm or packages/engine-client - adding or changing an RPC method, StateDelta field or input event, generating TypeScript types with ts-rs, installing engine host hooks, building/optimising the wasm module, moving file bytes across the worker boundary, crash containment and journal recovery, or testing the facade with wasm-bindgen-test and Vitest browser mode.
---

# The Rust <-> wasm <-> TypeScript bridge

Plan references: §5.2-5.3 (worker, protocol), §5.6 (never crash), P2.1-P2.9. Pinned versions (plan §3.2,
do not change without the `dependency-manager` flow): `wasm-bindgen 0.2.129` **and the CLI of exactly the
same version**, `web-sys`/`js-sys 0.3.106`, `serde-wasm-bindgen 0.6.5`, `ts-rs 12.0.1`, `wasm-opt`
(binaryen) 133, `wasm-bindgen-test 0.3.79`. `wasm-pack` and Trunk are rejected; we call the `wasm-bindgen`
CLI directly.

Pieces and owners:
- `crates/protocol` (`bidcad-protocol`, L5, depends on `bidcad-engine`; the engine never imports it): serde + ts-rs types. Data only, no logic.
- `crates/wasm` (`bidcad-wasm`, L6, `cdylib`): `wasm-bindgen` facade over `bidcad_engine::Session` and
  `bidcad-render-gpu`; the only crate allowed `wasm-bindgen`/`web-sys`/`js-sys`.
- `packages/protocol`: **generated** TS types (never hand-edited).
- `packages/engine-client`: worker bootstrap, typed RPC, transferables, events, crash detection, respawn,
  journal restore hook. The main thread only ever talks to this package.
- Reference in the source repository (`/media/dikay/Disco F/cadcraft`, read-only):
  the browser app under `apps/` whose directory name ends in `-web`: `src/main.rs` (hook installation), `download.rs`, `upload.rs`, `host.rs` (web-sys
  patterns). That app ran the engine on the UI thread through egui; BidCad runs it in a worker, so reuse the
  *ideas*, not the `document`/`window` calls (a worker has no `document`).

## 1. Protocol shape

Request `{ id, method, params }`; every response carries a `StateDelta` (plan §5.3):

```rust
// crates/protocol/src/lib.rs   (#![deny(clippy::unwrap_used, ...)] #![forbid(unsafe_code)])
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(tag = "method", content = "params")]
#[ts(export)]
pub enum Request {
    #[serde(rename = "doc.new")]          DocNew(DocNewParams),
    #[serde(rename = "doc.open")]         DocOpen(DocOpenParams),     // bytes travel separately, see §3
    #[serde(rename = "cmd.execute")]      CmdExecute(CmdExecuteParams),
    #[serde(rename = "cmd.start")]        CmdStart(CmdStartParams),
    #[serde(rename = "cmd.line")]         CmdLine(CmdLineParams),
    #[serde(rename = "cmd.input")]        CmdInput(CmdInputParams),
    #[serde(rename = "cmd.cancel")]       CmdCancel,
    #[serde(rename = "view.zoomExtents")] ViewZoomExtents,
    #[serde(rename = "input.pointer")]    InputPointer(PointerEvent),
    #[serde(rename = "registry.commands")] RegistryCommands,
    // ...
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Envelope { pub id: u32, #[serde(flatten)] pub request: Request }
```

Rules for protocol types:
1. `#[derive(Serialize, Deserialize, TS)]`, `#[serde(rename_all = "camelCase")]` on structs (matches the engine's
   existing serde conventions: `CommandInfo`, `Prompt`, `Accept`, `Input` are already camelCase and
   `Input` is `#[serde(tag = "kind", content = "value")]`). Reuse those engine types as DTOs only through a
   mapping in `bidcad-wasm`/`server-core` or an explicit intra-layer order (see `bidcad-architecture`); the
   protocol crate itself must stay free of engine logic.
2. **64-bit integers**: `ts-rs` maps `u64/i64` to `bigint`, while `serde-wasm-bindgen` produces JS numbers
   (and errors above 2^53). Never expose raw `u64`: entity handles are **hex strings** (`Handle::hex()`,
   `Handle::parse_hex`), `revision` is `#[ts(type = "number")]` and must stay < 2^53; use `u32` where possible.
3. **No `f64` NaN/inf on the wire**: JSON cannot carry them; validate on the Rust side at the boundary.
4. Optional fields: `Option<T>` + `#[serde(default, skip_serializing_if = "Option::is_none")]` and
   `#[ts(optional)]`; with `exactOptionalPropertyTypes` on in TS a missing key and `undefined` differ.
5. Unknown fields: do **not** `deny_unknown_fields` on responses/events (forward compatibility between a
   cached SW app shell and a newer wasm); do on requests only if the TS client is generated from the same commit.
6. Version the protocol: a `PROTOCOL_VERSION: u32` constant exported to TS; `engine-client` checks it right
   after loading the wasm and refuses a mismatch with a clear "reload the page" error.
7. Hostile input applies: the worker boundary is untrusted for the Rust side (a buggy or malicious client). Cap
   array lengths and string sizes in params (e.g. `points` <= 1,000,000), see `rust-never-crash`.
8. Large payloads are not in serde structs; they travel as bytes next to the message (section 3).

`StateDelta` (every response + unsolicited events): `revision`, `prompt?`, `logAppend` (new lines only),
`selection?`, `activeDoc`, `docs` summaries, `tablesChanged { layers, styles, blocks, layouts }`, `cursor?`,
`running?`, `errors`. Adding a field is the most common change; see the checklist below.

## 2. Add an RPC method end to end (checklist)

Example (hypothetical method; the engine call is illustrative): `view.zoomWindow { min: [x,y], max: [x,y] }`.

1. **Engine first** (if the behaviour is new): implement it in `bidcad-engine` with tests (JSON-form
   command preferred: then `cmd.execute` already covers it and you add **no** RPC method; add a method only
   for things that are not commands: input events, queries, lifecycle, registry).
2. **Protocol types** in `crates/protocol`: params struct, result struct (if any), enum arm in `Request` and in
   `Response`/result union. Derive `TS`; `#[ts(export)]`.
3. **Regenerate TS**: `cargo xtask types` (runs the `ts-rs` export tests of `bidcad-protocol` with
   `TS_RS_EXPORT_DIR=packages/protocol/src/generated`, then formats). `cargo xtask types --check` (gate stage 5)
   regenerates into a temp dir and fails if `packages/protocol` differs: commit the generated files together
   with the Rust change, never edit them by hand.
4. **Facade dispatch** in `crates/wasm/src/dispatch.rs`: add the arm that decodes params, calls the engine,
   maps errors to `ErrorDto`, and returns the result. No `unwrap`: a decode failure is a protocol error
   response, never a trap.

```rust
Request::ViewZoomWindow(p) => {
    let (a, b) = (point(p.min)?, point(p.max)?);          // finite-checked helper -> ProtocolError
    session.zoom_window(a, b).map_err(ErrorDto::from)?;   // engine Result
    Ok(ResultDto::None)
}
```
5. **StateDelta**: if the change touches new observable state, add the field to `StateDelta`, to the engine's
   change tracking (`Session` delta computation from revisions/prompt diff/log cursor, task P2.2), and to the
   mapper. A field must be computed **cheaply** (compare revisions/pointers, never diff whole drawings) and
   only emitted when changed.
6. **TS client** in `packages/engine-client/src/api.ts`: a typed facade method
   ```ts
   zoomWindow(min: Point, max: Point): Promise<StateDelta> { return this.rpc({ method: "view.zoomWindow", params: { min, max } }); }
   ```
   `rpc<M extends Request["method"]>(req)` infers params/result from the generated union, so a mismatch is a
   compile error. No `any`, no casts, no hand-written copies of Rust types.
7. **Store mapping**: add the delta field to the zustand slice (`packages/workbench/src/state/`), with a selector. UI
   components never call `engine.rpc` with raw strings.
8. **Tests** (section 7): Rust unit test of the dispatch arm (native, no wasm needed since `dispatch` takes
   plain Rust types), Vitest browser test of the typed call, hostile-params test (wrong types, NaN-as-string,
   huge arrays).
9. **Docs**: one row in `docs/protocol.md`; ADR if the protocol shape changes (new envelope, new encoding).
10. Update `PROTOCOL_VERSION` when a change is not backward compatible.

## 3. Bytes across the boundary: transferable `ArrayBuffer`s

- **Into the worker** (`doc.open`, `fonts.register`, `fs.put`): main thread posts
  `postMessage({ id, method, params }, [buffer])` so the `ArrayBuffer` is **moved**, not copied. In the worker,
  pass a `Uint8Array` view to the facade (`open(bytes: &[u8], name: &str)` or `js_sys::Uint8Array`); wasm-bindgen
  copies it into wasm memory once. Drop the JS reference immediately afterwards; do not keep two copies of a
  20 MB file alive. The `doc.open` params carry only `{ name }`; the bytes are the transfer argument.
- **Out of the worker** (`doc.save`, exports, thumbnails): the facade returns `Vec<u8>` (wasm-bindgen creates a
  JS `Uint8Array` copy); the worker posts `{ id, ok, bytes: u8.buffer }` with `[u8.buffer]` as the transfer
  list. Never post a view of **wasm memory** (`wasm.memory.buffer`): it is detached/grown unpredictably
  and cannot be transferred.
- **The deliver hook** (`set_deliver(name, mime, bytes)`) fires inside the engine during `SAVE`/`PLOT`. In a worker
  it cannot create a download (no DOM). Implementation: a `thread_local!` holding a `js_sys::Function` installed
  by the facade; the hook builds a `Uint8Array`, calls it, and the worker posts a `deliver` event
  `{ name, mime, bytes }` (transferred) to the main thread, which downloads (Blob + `<a download>`, as in the
  source's `download.rs`) or writes through the File System Access API. The hook returns `Ok` only when the
  message was posted; the engine counts the drawing as saved on `Ok`.
- Size limits on the Rust side (cheap check before copying/parsing), error as `ErrorDto` "file too large":
  browser default cap well below the server's 512 MB (wasm32 has a 4 GB address space and parsing multiplies
  the size several times); configurable in settings.
- DXF text encodings (code pages) are decoded in Rust; JS only moves bytes. Never `TextDecoder` a DXF.
- Hot-path inputs (pointer) may use an optimized encoding (fixed numeric arguments instead of a serde object)
  but it must be specified in `protocol`, wrapped by the same typed TS method, and must produce the same
  `StateDelta`. Measure before optimizing; `serde-wasm-bindgen` on a 6-field struct is cheap.

### Encoding with serde-wasm-bindgen
Use one shared `Serializer` configured for JSON-like output: `Serializer::new().serialize_maps_as_objects(true)`
(default is `Map`), `serialize_missing_as_null(false)`. Deserialize with `serde_wasm_bindgen::from_value`.
Return types in `#[wasm_bindgen]` signatures are `JsValue` or `Result<JsValue, JsValue>`; the success/err
payload is the typed `Response`, so TS never has to parse exceptions. A thrown `JsValue` means a bug in the
bridge itself and is treated by `engine-client` as a crash.

## 4. Engine initialisation and host hooks (must run before any command)

The engine is I/O-agnostic: formats, plotting, the DXF entity codec and file delivery are injected. All four
use `OnceLock`, so **the first call wins**; install them exactly once, in one `init_host()`, before the first
`Session` is created (modelled on the source browser app's `src/main.rs`):

```rust
use bidcad_engine::cmd::file::{self, EntityCodec, IoHooks};

fn install_host_hooks() {
    file::set_io(IoHooks {
        read:  |bytes, name| bidcad_io::read(bytes, name).map_err(|e| e.to_string()),
        write: |d, name|     bidcad_io::write(d, name).map_err(|e| e.to_string()),
        plot:  Some(|d, space, opts| bidcad_io::plotter::plot(d, space, opts).map_err(|e| e.to_string())),
    });
    file::set_write_as(|d, name, o| {
        bidcad_io::write_with(d, name, &bidcad_io::SaveOptions { version: o.version, binary: o.binary })
            .map_err(|e| e.to_string())
    });
    // AutoLISP entget/entmake/entmod see entities as DXF groups
    file::set_entity_codec(EntityCodec { groups: bidcad_io::entity_groups, entity: bidcad_io::entity_from_groups });
    file::set_deliver(deliver_to_main_thread);            // see section 3
}
```
- The hook types are plain `fn` pointers (`IoHooks.read: fn(&[u8], &str) -> Result<Drawing, String>`,
  `DeliverHook = fn(&str, &str, &[u8]) -> Result<(), String>`): no captured state. Per-call state goes through a
  `thread_local!` (the wasm worker is single-threaded).
- Also at init: `console_error_panic_hook`-style hook that **posts a `crash` event** with the panic message
  before the trap (`std::panic::set_hook` calling an imported JS function), the font bootstrap, `PROTOCOL_VERSION`
  handshake, and (async) wgpu device creation from the `OffscreenCanvas`.
- `bidcad_dwg` is stubbed on wasm32: `bidcad_io::read` of a DWG returns "DWG files can't be opened in the web
  build yet; save as DXF"; the UI turns that into a call to the server's `/api/v1/convert`
  (plan P6.2). Do not try to compile `acadrust` for wasm.
- `lisp_tick()` is pumped by the worker's `requestAnimationFrame` loop (or a 16 ms timer if no GPU), only while
  `lisp_busy()` or a prompt needs it; the same loop drives dwell timers (`CursorSnap.wait`).
- Multi-document: one `Session` per worker; files open with `Session::finish_open(ReadFile)` (the fast half of
  OPEN; `read_file` is the slow half and needs no session).

## 5. Build flow and size

`cargo xtask wasm` (devops-owned) does, in order:
1. `cargo build -p bidcad-wasm --target wasm32-unknown-unknown --profile wasm-release`
   with a workspace profile (only for wasm; native keeps `panic = "unwind"`):
   ```toml
   [profile.wasm-release]
   inherits = "release"
   opt-level = 3          # engine worker: speed. The export worker uses a second profile with "z"/-Oz
   lto = "fat"
   codegen-units = 1
   panic = "abort"
   strip = "debuginfo"
   ```
2. `wasm-bindgen --target web --out-dir packages/engine-client/dist target/wasm32-unknown-unknown/wasm-release/bidcad_wasm.wasm`: keep the generated `.d.ts`
   for the facade class only; the **protocol** types still come from ts-rs. The CLI version must equal the
   `wasm-bindgen` crate version in `Cargo.lock` (0.2.129); `xtask wasm` verifies `wasm-bindgen --version` and fails
   with both numbers if they differ ("it looks like the Rust project used to create this wasm file was linked
   against a different version of wasm-bindgen" is the symptom otherwise).
3. `wasm-opt -O3` (engine) / `-Oz` (export worker) with the feature flags the compiler emitted
   (`--enable-bulk-memory --enable-sign-ext --enable-nontrapping-float-to-int --enable-mutable-globals`; add
   others only if validation says so). Output `*_bg.wasm` keeps its name so the glue's `new URL(.., import.meta.url)`
   still resolves.
4. Copy to `packages/engine-client/dist`; Vite emits the wasm as a hashed asset and the worker as a module
   worker (`new Worker(new URL("./worker.ts", import.meta.url), { type: "module" })`).

Size and speed budgets:
- Budgets live in `docs/perf.md` (baseline recorded by P1.11/P12.1) and are checked at gate stage 8: raw wasm
  bytes, brotli bytes, JS glue bytes, per module (engine worker, export worker). Provisional ceilings until the
  first measured build is recorded: engine wasm <= 12 MB raw / <= 3.5 MB brotli, export worker <= 6 MB raw.
  Never raise a budget in the same change that exceeds it; justify with an ADR.
- Tools: `twiggy top -n 30 file.wasm` / `twiggy dominators`, `cargo bloat --target wasm32-unknown-unknown`,
  `wasm-opt --print-function-map`. Typical culprits: `format!`-heavy code, `serde_json::Value` monomorphisation,
  big tables (code pages, fonts, hatch patterns - embed compressed or load lazily), `regex`, panics with
  formatted messages (`.expect(..)` is banned anyway), unused `web-sys` features (enable only the ones used).
- The **export worker** builds a second wasm artifact that excludes UI/interactive code paths (features), so it
  stays small: PDF/PNG/SVG of huge drawings must not block the engine worker.
- Fonts and sample data are not in the wasm: fetched lazily (section 6).
- `getrandom`-using dependencies need the wasm-js backend (`--cfg getrandom_backend="wasm_js"` in
  `.cargo/config.toml` + the crate feature); prefer not to depend on randomness in the engine.

## 6. Single-threaded constraints, fonts, virtual filesystem

- **No threads on wasm**: no `rayon` (render uses it only under `cfg(not(target_arch = "wasm32"))` in
  `build_parallel`), no `std::thread::spawn`, no `std::sync::mpsc` waits, no blocking on a `Mutex` another party
  holds, no `Instant::now()`/`SystemTime::now()` (they panic): the host passes time (`CursorQuery::now`).
  No SharedArrayBuffer/wasm threads (would force atomics + nightly `build-std`). Parallelism, if ever
  needed, is multiple workers with message passing (the export worker), never shared memory.
- Keep each call short: the worker processes one request at a time; a 3 s synchronous call blocks pointer
  handling. Long builds must be time-sliced/cancellable (`Options::cancel`) and report progress as events.
- `std::fs` does not exist: all paths (xrefs, data links, LISP `open`/`load`, scripts, plot configs) go through
  `bidcad-engine::docpath` plus an in-memory **virtual filesystem** fed by the host (IndexedDB/server). RPCs:
  `fs.put {path}` (+bytes), `fs.remove`, `fs.list`; the engine reads through the same trait on native
  (`std::fs`) and wasm (map). Never `cfg` in command code; the abstraction is the trait.
- **Fonts**: no system fonts in the browser. `bidcad_fonts::ttf::register(name, bytes)` (source:
  `crates/fonts/src/ttf.rs`: inserts into a global map and clears the resolved-name cache and fallback) is
  fed by JS: `fonts.register { name }` + transferred bytes. Bootstrap: bundled open-licence fonts under
  `apps/web/public/fonts`, fetched lazily by a name map (Arial/Helvetica/Times/Courier/SHX names -> metric
  compatible open fonts or the stroke font), plus user-uploaded and Local Font Access fonts. Register **before**
  opening a drawing that uses them or re-open/regenerate (`Session::touch` + a rebuild) after registering. The
  planned registry API is `fonts::registry::{register, unregister, list}`; return the list in `fonts.list`.
- Memory: wasm memory only grows. After closing a big drawing the process keeps the high-water mark; the
  host may recycle the worker (journal makes it safe) when `memory.buffer.byteLength` passes a threshold.
  Report `heapBytes` in the `frame` event.

## 7. Crash containment and journal recovery

Prevention first (`rust-never-crash`): wasm builds use `panic = "abort"`, so **`catch_unwind` never catches in
the browser**; a panic is a trap and the instance is unusable afterwards.
Containment, owned jointly by `bidcad-wasm` and `packages/engine-client`:
1. Panic hook posts `crash { message, backtrace? }` before the trap (best effort).
2. `engine-client` marks the worker dead on: `worker.onerror`, `onmessageerror`, a `crash` event, an exception
   that is not a typed `Response` error, or a **watchdog timeout** (per-request deadline, e.g. 30 s for
   open/save, 2 s otherwise, reset by `frame`/progress events). It rejects every pending promise with
   `EngineCrashed`, `terminate()`s the worker, spawns a new one, and runs recovery.
3. **Journal** (IndexedDB, written by the client after each committed revision, plan §5.6): DXF snapshot every
   N ops / SAVETIME seconds + the ordered list of state-changing requests since (`doc.*`, `cmd.*`,
   `selection.set`, `fs.put`...). Recovery = load snapshot into the fresh worker, replay the ops; the engine is
   deterministic. Poison-pill protection: if the same op crashes twice during replay, drop it, recover without
   it, and show the Drawing Recovery panel with the offending command named.
4. The main thread keeps the UI alive throughout; the canvas is a transferred `OffscreenCanvas`, which cannot
   be re-transferred: on respawn, replace the `<canvas>` element (new DOM node) and transfer the new one.
5. Contract for facade authors: every export returns a typed error instead of throwing; the facade holds no
   state outside the `Engine` object (so dropping it is a clean reset); `Engine::free()` is called on
   graceful shutdown; no `RefCell` double-borrow paths (a re-entrant call from a JS callback into the engine
   would panic with `BorrowMutError`: hooks must not call back into `Engine`).

## 8. Testing

- **Rust, native**: the dispatch layer is plain Rust: `dispatch(&mut Engine, Request) -> Response` unit tests run
  under `scripts/test-scope.sh rust bidcad-wasm` without a browser. Test every arm with valid, wrong-type and
  hostile params; assert `StateDelta` fields (revision bump, `logAppend`, `tablesChanged`).
- **wasm-bindgen-test** (headless Chromium): `#[wasm_bindgen_test]` in `crates/wasm/tests/web.rs` with
  `wasm_bindgen_test_configure!(run_in_dedicated_worker);` so it runs in the same kind of environment as
  production. Runner: `CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER=wasm-bindgen-test-runner`, test CLI = the pinned
  version, a matching chromedriver/headless Chrome; set `WASM_BINDGEN_TEST_TIMEOUT`. Tests: init installs hooks;
  create session; `doc.new`; `cmd.execute line`; open a synthetic DXF from bytes; save and compare; DWG returns the
  documented error; a hostile DXF returns an error (no trap).
- **Vitest browser mode** (`@vitest/browser` + Playwright provider, real Chromium, module worker):
  `packages/engine-client/test/rpc.browser.test.ts`: spawn the real worker, `await client.open(bytes)`,
  `await client.execute("line", {...})`, undo, `await client.save("dxf")`, byte round trip, transfer detaches
  the sent buffer (`buffer.byteLength === 0` after transfer), unknown method -> typed error, concurrent
  requests resolve by `id`, crash simulation (post a poison message / call a test-only `__crash()` in test
  builds) -> `EngineCrashed` -> respawn -> journal restore yields the same drawing.
- Type tests: `expectTypeOf` on the typed client (params/result inference), and a CI check that
  `packages/protocol` is up to date (`cargo xtask types --check`).
- Run only scoped tests: `scripts/test-scope.sh rust bidcad-protocol`, `... rust bidcad-wasm`,
  `... ts engine-client`. Never `scripts/gate.sh`. Kill the browsers you started and delete test output.

## 9. Pitfalls

- Version skew: CLI != crate version (the most common wasm-bindgen failure); `wasm-opt` older than the emitted
  features.
- `u64` in a DTO (bigint vs number mismatch) -> use hex strings / `u32` / `#[ts(type = "number")]`.
- Calling `window`/`document` in the worker (it is `None`): all browser glue uses `js_sys::global()` and
  `WorkerGlobalScope`, or lives in TS.
- Holding a `&mut Session` borrow across an `.await` (async wgpu init) -> restructure: create the renderer
  first, then the session.
- A hook installed twice or too late (first-wins `OnceLock`): everything silently uses the "not available in
  this build" paths.
- Posting wasm memory views, forgetting the transfer list (silent 20 MB copy), or reading a transferred buffer.
- Emitting a `delta` per pointer move to React (flood): rate-limit cursor deltas to one per animation frame.
- Hand-edited generated TS; forgetting to commit regenerated types; types generated from a dirty tree.
- Panics in `Drop` or in JS callbacks (`Closure`): trap. Keep callbacks trivial and total.
- Non-deterministic engine behaviour (HashMap order, time) breaks journal replay.

Done when: Rust types + dispatch + tests, regenerated TS committed, typed client method + store mapping,
`docs/protocol.md` row, `cargo xtask types --check` and `cargo check --target wasm32-unknown-unknown -p
bidcad-wasm` clean, scoped Rust and Vitest tests green, sizes within budget, no `unwrap/expect/panic`.
