# ADR-0002: Engine worker, OffscreenCanvas rendering and the StateDelta protocol

- **Status:** Accepted
- **Date:** 2026-10-22
- **Related:** [plan.md](../../plan.md) §1, §2.2-§2.4, §5.1-§5.4, P2.1-P2.6, P3.2 · [ADR-0001](0001-technology-stack.md) · [ADR-0004](0004-collaboration-model.md) · [ADR-0005](0005-crash-containment.md)

## Context

- The interactive budget is one frame (16 ms) from pointer move to snapped crosshair or preview at 100k entities (plan §1). The work on that path is synchronous Rust: `Session::snap_cursor` (object snaps through the R-tree, grid, polar and object tracking, ortho), `Session::preview` / `Session::drag`, display-list builds (`bidcad_render::build`) and GPU uploads (plan §2.2, §2.3).
- On the page's main thread that work would compete with React rendering, layout and input. The reference's browser build did exactly that (engine and egui UI on the main thread, polling the session every frame).
- The wasm build is single-threaded: `rayon` is native-only (plan §2.4) and `std::thread::spawn` panics on this target. Wasm threads would need shared memory, the `atomics` target feature and a rebuilt standard library on nightly (the shipped standard library only uses the default feature set; see the rustc platform page cited in ADR-0005).
- A panic in the browser build is a trap that leaves the instance unusable ([ADR-0005](0005-crash-containment.md)), so the engine needs an isolation boundary the UI survives.
- The reference's GPU code (`crates/ui-egui/src/gpu.rs`) uses only vertex buffers and one uniform buffer, and its tests validate the WGSL for WebGPU and its GLSL ES 3.0 translation for WebGL2; its browser runner selected WebGL2 with `?webgl` and a CPU path with `?cpu`.

### Browser facts (MDN browser-compat-data and the gpuweb implementation-status wiki, checked 2026-10-22)

| Capability | Chromium | Firefox | Safari |
|---|---|---|---|
| `HTMLCanvasElement.transferControlToOffscreen` | 69 | 105 | 16.4 |
| `OffscreenCanvas` `webgl2` context | 69 | 105 | 17 |
| `OffscreenCanvas` `webgpu` context | 113 (Windows, macOS, ChromeOS); 144 adds Linux on Intel Gen12+; Android 121 | 141, Windows only | 26 |
| `WorkerNavigator.gpu` (WebGPU in workers) | as above | 141 (Windows); Apple-silicon macOS from 145 (macOS 26) and 147 (older macOS); no Linux, no Intel macOS | 26 |
| `requestAnimationFrame` in dedicated workers | 69 (not in nested workers) | 99 | 16.4 |
| Module workers (`type: "module"`) | 80 | 114 | 15 |
| Wasm features Rust enables by default on this target (reference types, bulk memory, non-trapping float-to-int, sign extension, multi-value, mutable globals) | 96 (reference types is the latest) | 79 | 15 |

The gpuweb wiki (edited 2026-10-02) adds: Chromium on Linux ships WebGPU for Intel Gen12+ (144) and NVIDIA on Wayland (147), other Linux configurations are behind a flag; Firefox on Linux is Nightly-only; Safari ships WebGPU in 26 on macOS, iOS, iPadOS and visionOS. MDN marks WebGPU "Limited availability" and secure-context only (`localhost` counts as secure).

## Decision

### 1. Topology
- The main thread runs React only. It creates **one dedicated module worker per tab** (the engine worker) directly, never from another worker (Chromium has no `requestAnimationFrame` in nested workers).
- The engine worker hosts `bidcad-wasm`: **one `Session`** (multi-document, matching file tabs) **and** the `bidcad-render-gpu` renderer. Engine state and renderer live in the same thread so the whole hot path (pointer, snap, preview, overlays, present) runs without crossing a thread boundary.
- An **export worker** runs a second, size-optimized wasm artifact (`-Oz`, interactive code excluded by cargo features) for PDF/PNG/SVG of large drawings and printing. It receives the DXF bytes of the requested revision from the engine worker over a `MessageChannel` whose ports the main thread transfers to both workers, so bytes never pass through the UI thread. Cancelling an export is `terminate()` on that worker; it never affects the engine worker.
  - **Note of 2026-12-25: one module, run twice.** There is no second, smaller artifact. The export worker (`bidcad-export`) loads the same script and the same `bidcad-wasm` as the engine worker and is told at the start that it only exports (`packages/engine-client/src/exporter.ts`). The browser has that module already, so nothing more is downloaded. The rest of this point stands.

### 2. Canvas ownership
- The main thread creates the `<canvas>`, calls `transferControlToOffscreen()` once and posts the `OffscreenCanvas` in the transfer list. The worker creates the surface with `wgpu::SurfaceTarget::OffscreenCanvas`.
- A `ResizeObserver` on the main thread posts `{ cssWidth, cssHeight, dpr }` (device-pixel content box where available); the worker sets the canvas size in device pixels, reconfigures the surface and its depth/stencil and MSAA targets, and skips frames while either dimension is zero.
- A canvas that has transferred its control cannot do so again, so a respawned worker always gets a **new** `<canvas>` element ([ADR-0005](0005-crash-containment.md)).

### 3. GPU backends
- The instance is created with `wgpu::util::new_instance_with_webgpu_detection` and `Backends::BROWSER_WEBGPU | Backends::GL` (wgpu features `webgpu` and `webgl`). WebGPU is used when it is detected and an adapter is returned; otherwise WebGL2. `?gpu=webgl` forces WebGL2 for tests and support.
- Shaders and bind layouts stay within `Limits::downlevel_webgl2_defaults()` (vertex buffers and one uniform per layer; no storage buffers, textures or compute), so both backends share one shader set.
- Device loss is recovered, not just logged: rebuild the device and resources (retry WebGPU once, then WebGL2) and re-upload from CPU-side data.
- Last tier: when neither backend is available, the worker draws with the CPU rasterizer that already exists in `bidcad-render` (tiny-skia) into a 2D context, flagged to the UI as degraded. The drawing stays viewable and editable; the frame budget applies to the GPU tiers only.

### 4. Frame loop and input
- The worker's `requestAnimationFrame` loop pumps `lisp_tick`, dwell timers (`CursorSnap.wait`) and draws only when something is dirty; between rebuilds only uniforms and the small overlay buffers change. Time is passed into the engine as a parameter (`CursorQuery.now`), never read inside it.
- The main thread forwards raw pointer, wheel and key events. Pointer moves are coalesced to at most one message per animation frame (the latest position). Snapping, previews, overlays and presenting happen in the worker. No React state changes per pointer move; the status bar coordinates arrive in a rate-limited `delta`.

### 5. Protocol (`bidcad-protocol` -> `packages/protocol`)
- Request `{ id, method, params }`; every response carries a **`StateDelta`**: `revision`, `prompt` (if changed), `logAppend` (new lines only), `selection` (if changed), `activeDoc`, `docs` summaries, `tablesChanged` flags, `cursor`, `running`, `errors`, and **`committed`**: the records of state-changing commands completed since the previous delta (command id with JSON parameters, or an interactive command's name with its resolved inputs). `committed` is the single source for the journal ([ADR-0005](0005-crash-containment.md)) and for collaboration ops ([ADR-0004](0004-collaboration-model.md)); it is added to the field list of plan §5.3.
- Unsolicited worker events: `frame` (render statistics, heap size), `delta` (timers, LISP), `deliver` (files produced by the engine's deliver hook), `crash`, `log`.
- Deltas carry changes only. Components that need detail (layer list, properties) ask with `query.*` when a flag says so; the engine is never polled per frame.
- Types are Rust (`serde`) and exported to TypeScript by `ts-rs`; generated files are never hand-edited and `cargo xtask types --check` fails on drift. A `PROTOCOL_VERSION` handshake right after the module loads refuses a mismatched cached app shell.
- Large payloads (file bytes, fonts, exports) travel as transferable `ArrayBuffer`s in the transfer list (moved, not copied); views of wasm memory are never posted.

### 6. No shared memory now
No `SharedArrayBuffer` and no wasm threads. Parallelism means more workers exchanging messages (the export worker). This is revisited only with measurements (plan P3.9) showing a single worker cannot meet the budget.

### 7. Cross-origin isolation
- Every response from the BidCad origin (documents, worker scripts, wasm, assets, API) carries `Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Embedder-Policy: require-corp`. They are set by the Vite dev and preview servers (`server.headers`, `preview.headers`), by the Axum security-headers middleware, and later by the production proxy.
- Reasons: `performance.now()` resolution of 5 microseconds instead of 100 in isolated contexts (frame-budget measurement inside the worker); `performance.measureUserAgentSpecificMemory()` where the browser offers it (it requires isolation); `SharedArrayBuffer` stays available to a later decision without a breaking header change; COOP cuts cross-origin window references.
- `require-corp` rather than `credentialless`: Safari does not support `credentialless` (browser-compat-data). All BidCad subresources are same-origin; any future cross-origin resource must send CORP or use CORS. Sign-in flows use full-page redirects, not popups that rely on `window.opener`.

### 8. Browser floor implied by this ADR
Chromium 96, Firefox 114, Safari 17, from the table above. WebGPU is an enhancement on top of that floor. The final support matrix is set in Phase 12.

## Alternatives considered

| Alternative | Why rejected |
|---|---|
| Engine and renderer on the main thread (the reference's browser approach) | Blocks input and React; a trap destroys the page's state; per-frame polling. |
| Engine in a worker, rendering on the main thread | Meshes or display lists of 100k entities would cross threads on every change, GPU work would compete with the UI, and every frame of the hot path would need a round trip (snap in the worker, overlay on the main thread). |
| Separate render worker and engine worker | Snap results, previews, grips and the selection are needed by the renderer in the same frame; splitting means per-frame messages or shared memory and duplicates drawing data in two wasm heaps. |
| Wasm threads with `SharedArrayBuffer` (parallel tessellation) | Needs a rebuilt standard library with atomics on nightly plus shared-memory plumbing; deferred until measurements require it. |
| WebGPU only | Firefox ships WebGPU on Windows and Apple-silicon macOS only, Chromium on Linux only for some GPUs, Safari only from 26. |
| WebGL2 only | WebGPU is the forward path with lower driver overhead; wgpu provides both from one shader set at no extra code cost. |
| CPU raster as the primary renderer | Cannot meet the 100k-entity budget; kept only as the degraded last tier. |
| COEP `credentialless` | Not supported by Safari. |
| No cross-origin isolation for now | Adding COEP later is the breaking step (every cross-origin subresource must then opt in); adding it now costs nothing because everything is same-origin. |

## Consequences

- The main thread never imports the wasm module; all engine access goes through `packages/engine-client`. Every engine capability the UI needs is a command, a query or a protocol method, and the protocol's TypeScript side is always exported from Rust.
- A worker crash requires a canvas replacement and a journal restore ([ADR-0005](0005-crash-containment.md)).
- Two wasm artifacts are built, budgeted and tested.
- Development machines on Linux often get WebGL2 (see the browser facts), so tests must exercise both backends explicitly instead of assuming WebGPU.
- Every server that serves the app must send the isolation headers; a missing header silently disables isolation, so it is tested.
- Plan §5.3 gains the `committed` field (proposed plan change in the architect's report).

## Verification

- Vitest browser tests for `engine-client`: a transferred buffer is detached (`byteLength === 0`), concurrent requests resolve by `id`, a `PROTOCOL_VERSION` mismatch is refused with a typed error.
- End-to-end: `crossOriginIsolated === true` in the page and in the worker; a synthetic drawing renders with the default backend and with `?gpu=webgl`; the device-loss test hook recovers the canvas; resize and DPR changes keep the drawing sharp.
- Main-thread responsiveness: while dragging on a generated 100k-entity drawing, a `PerformanceObserver` for long tasks records no main-thread task over 50 ms; the worker's `frame` events stay within the plan §1 budget (plan P3.9).
- `cargo xtask layers` keeps `wasm-bindgen`/`web-sys` in `bidcad-wasm` only and `wgpu` in L5 and above.
- Crash simulation (test-only hook): the client respawns the worker with a new canvas and restores from the journal.

## References

- MDN browser-compat-data (`https://github.com/mdn/browser-compat-data`): `api/HTMLCanvasElement.json`, `api/OffscreenCanvas.json`, `api/WorkerNavigator.json`, `api/DedicatedWorkerGlobalScope.json`, `api/Worker.json`, `http/headers/Cross-Origin-Embedder-Policy.json`.
- gpuweb implementation status: `https://github.com/gpuweb/gpuweb/wiki/Implementation-Status` (edited 2026-10-02).
- MDN: WebGPU API, `Cross-Origin-Embedder-Policy`, `Performance.now()` (5 vs 100 microseconds), `Performance.measureUserAgentSpecificMemory()` (secure context, cross-origin isolated, available in workers), Secure Contexts (`localhost` and `127.0.0.0/8` are potentially trustworthy).
- WebAssembly feature support data: `https://github.com/WebAssembly/website/blob/main/features.json`; default features of the target: `https://doc.rust-lang.org/rustc/platform-support/wasm32-unknown-unknown.html`.
- wgpu 30.0.1 (wasm32 docs): `SurfaceTarget::OffscreenCanvas`, `util::new_instance_with_webgpu_detection` (`https://docs.rs/wgpu/30.0.1/wasm32-unknown-unknown/wgpu/`).
- Reference repository (read-only): `crates/ui-egui/src/gpu.rs` (vertex buffers and one uniform; WGSL and GLSL ES 3.0 validation test), the browser runner's `src/main.rs` (`?webgl`, `?cpu`).
