# ADR-0005: Crash containment and the wasm panic strategy

- **Status:** Accepted. Re-evaluated on every toolchain bump and by the P2.4 spike, which records its measurements as an amendment to this ADR.
- **Date:** 2026-10-22
- **Related:** [plan.md](../../plan.md) §1 (criterion 4), §2.4, §5.6, §10.1, P2.3, P2.4, P2.6, P4.10 · [ADR-0002](0002-engine-worker-and-offscreen-canvas.md) · [ADR-0004](0004-collaboration-model.md)

## Context

- Success criterion 4: never crash, never lose work; any engine failure is contained and the drawing is recovered (plan §1).
- The reference engine already contains panics on native builds: `Session::execute` wraps each command in `catch_unwind` and restores the drawing and selection on panic, and `guard::Guarded` wraps every interactive machine's factory, `begin`, `input`, `prompt`, `preview` and `drag` (reference: `crates/engine/src/lib.rs`, `crates/engine/src/guard.rs`); the DWG bridge guards each call into `acadrust` (`crates/dwg/src/lib.rs`). All of this needs unwinding.
- Status of unwinding on `wasm32-unknown-unknown`, verified on 2026-10-22:
  - The rustc platform documentation: the target compiles with `-Cpanic=abort` by default; the standard library shipped through rustup is compiled with `-Cpanic=abort`, so unwinding requires Cargo's `-Zbuild-std`, a nightly-only feature; LLVM still emitted the legacy exception instructions by default when that page was written, and there are no plans for targets with unwinding enabled by default.
  - The wasm-bindgen guide ("Catching Panics"): catching panics needs `panic=unwind`, nightly Rust and `-Zbuild-std=std,panic_unwind`; "this feature requires a nightly Rust compiler and will not work on stable Rust". Hard aborts (`unreachable`, stack overflow, out of memory) are never catchable; the instance is then poisoned and later export calls throw.
  - Local check with the pinned stable toolchain (rustc 1.99.1): `RUSTFLAGS=-Cpanic=unwind cargo build --target wasm32-unknown-unknown` fails with "the crate `panic_unwind` does not have the panic strategy `unwind`". A Cargo profile with `panic = "unwind"` builds without error but silently links the abort runtime: the module's `__rust_start_panic` calls `__rust_abort`, and the module contains no exception-handling instructions.
  - rust-lang/rust issue #156469 (opened 2026-05-11, still open when checked): an LLVM crash (`WebAssemblyLateEHPrepare`) when building with `panic=unwind` and `-Zbuild-std` on recent nightlies; fixed upstream in LLVM but not confirmed in a Rust nightly.
  - Browser support is not the obstacle: exception handling with `exnref` ships in Chrome 137, Firefox 131, Safari 18.4 and Node.js 24.15 (legacy exception instructions: Chrome 95, Firefox 100, Safari 15.2).
- Therefore, on the browser build a panic is a trap: `catch_unwind` compiles but never catches, and the instance is unusable afterwards.
- Hangs are crashes too: a worker stuck in a loop never answers. Wasm memory only grows; out-of-memory is a trap.
- Browser storage is best-effort by default and can be evicted under storage pressure; `navigator.storage.persist()` exempts an origin from that eviction; Safari with tracking prevention deletes script-written data of an origin with no user interaction in the last seven days of browser use (MDN, storage quotas and eviction criteria).

## Decision

### 1. Prevention first (all builds)
The never-crash rules are mandatory in production Rust (plan §5.6, §10.1): crate-root `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]` and `#![forbid(unsafe_code)]`; hostile-input discipline for files, JSON parameters, protocol messages and collaboration ops (finite checks, named caps before allocation, bounded recursion, checked arithmetic, `get` instead of indexing); cooperative budgets for long work; a regression test for every crash fix. On the browser build prevention is the only in-process defence.

### 2. Browser build: `panic = "abort"`, explicitly
- The wasm build profile states `panic = "abort"` explicitly (writing `"unwind"` there would silently mean abort, as measured above). Native profiles keep the default `unwind`; no workspace-wide profile sets `abort`.
- The `catch_unwind` guards stay in the engine unchanged (they protect native builds); no `cfg` branches remove them.
- At init, `bidcad-wasm` installs a panic hook that posts a `crash` event with the panic message to the main thread before the trap (best effort).

### 3. Browser containment: the worker is the blast radius
`packages/engine-client` marks the engine worker dead on any of: `error` or `messageerror` on the worker, a `crash` event, a thrown value that is not a typed protocol error, or a **watchdog** timeout (a per-request deadline, longer for open, save and export, reset by progress and `frame` events). It then:
1. rejects every pending request with `EngineCrashed` and keeps the UI alive;
2. `terminate()`s the worker, replaces the `<canvas>` element (a canvas can transfer its control only once) and spawns a new worker;
3. restores from the journal (decision 4) and shows the Drawing Recovery panel.

The client may also recycle a healthy worker the same way when its reported wasm heap passes a threshold, because wasm memory never shrinks; the journal makes that safe.

### 4. Journal (IndexedDB), owned by `engine-client`
- For each open document: a DXF snapshot (bytes produced by the worker, transferred to the main thread) every N committed ops or every SAVETIME interval, plus the ordered list of committed records since that snapshot (the `StateDelta.committed` records of [ADR-0002](0002-engine-worker-and-offscreen-canvas.md), the same format as collaboration ops in [ADR-0004](0004-collaboration-model.md)) and the document lifecycle requests (`doc.*`, `fs.put`).
- Recovery = load the snapshot into the fresh worker, replay the records in order. The engine is deterministic, so replay reproduces the state.
- Poison-pill rule: if the same record crashes the worker twice during replay, it is skipped, recovery continues without it, and the recovery panel names the command that was dropped.
- A command that was in progress at the moment of the crash was never committed and is lost; the user re-enters only that command.
- The client requests persistent storage (`navigator.storage.persist()`, which is secure-context only and not available in workers, one more reason the journal lives on the main thread) and tells the user when it is not granted. The journal is a recovery store, not the system of record: saving to a file or to the server is.

### 5. Server and CLI: native unwinding, per-request containment
- Native builds use `panic = "unwind"`. Engine work runs in `tokio::task::spawn_blocking` behind a semaphore; a panic surfaces as a `JoinError` with `is_panic()` and becomes a `500` problem response logged with the request id; `tower-http`'s `CatchPanicLayer` (feature `catch-panic`) turns a panic in a handler into the same generic `500`. The process stays up.
- A started `spawn_blocking` task cannot be aborted (tokio documentation), so time limits are cooperative (cancel flags checked by the engine), and **untrusted conversions and plots run in a child process** (`bidcad-cli`) with address-space and CPU limits, killed on timeout. In-process execution is reserved for trusted, already validated data.
- Collaboration hubs ([ADR-0004](0004-collaboration-model.md)) execute each op inside the engine's guards with a time budget; a failed or panicking op is rejected and the hub's drawing is left as it was.

### 6. Adopting wasm exception handling later
Unwinding in the browser build (so that the engine's own guards also work there) is adopted only when **all** of these hold:
1. it builds on **stable** Rust without `-Zbuild-std` (a shipped standard library with unwinding for this target, or another stable mechanism);
2. `wasm-bindgen` supports catching panics on stable;
3. it emits the standard `exnref` instructions and the browser floor of [ADR-0002](0002-engine-worker-and-offscreen-canvas.md) is raised to engines that run them (today Chrome 137, Firefox 131, Safari 18.4);
4. the P2.4 spike measures module size and hot-path speed within the budgets of plan P12.1.

Even then, decisions 3 and 4 remain: hard aborts (out of memory, stack overflow, `unreachable`) are never catchable.

## Alternatives considered

| Alternative | Why rejected |
|---|---|
| Nightly toolchain with `-Zbuild-std` and `panic=unwind` now | Violates "latest stable" (R-19) for the whole project or forks the toolchain per artifact; the documented path is nightly-only and an open compiler crash (#156469) affects it. |
| Relying on `catch_unwind` in the browser | It compiles but never catches on this target (measured). |
| Reinitialising the same wasm instance after an abort (`wasm-bindgen` abort hooks and reset options) | Recovers the instance but not the engine state; the drawing must be rebuilt from the journal anyway, and a fresh worker is a cleaner reset (no leaked JS-side handles, new GPU surface). Can be reconsidered as an optimisation. |
| Running the engine on the main thread with try/catch around exports | A trap still destroys all engine state, and the UI freezes during long work. |
| Journal of full snapshots only | Simple, but losing up to one snapshot interval of work, and writing large DXF blobs after every command, is too costly; snapshot plus records keeps both the loss window and the write cost small. |
| Native `panic = "abort"` everywhere for smaller binaries | One bad file would take down the whole server process. |

## Consequences

- Prevention rules and hostile-input tests are not optional anywhere; a panic in the browser is a crash plus a recovery, never silent.
- Engine determinism becomes a contract shared with collaboration ([ADR-0004](0004-collaboration-model.md), decision 3).
- Every state-changing path must be recordable as a committed record; host-only state (view, selection) is restored separately and best-effort.
- Two panic strategies coexist: `abort` for wasm, `unwind` for native; the profile names make the difference explicit.
- Server conversions of untrusted files pay a process start for isolation.

## Verification

- Native: the reference's guard tests keep passing in `bidcad-engine`; a hostile-parameters test runs every registered command with hostile JSON (plan §10.5).
- Browser (Vitest browser mode and end-to-end): a test-only crash hook traps the worker; the client rejects pending requests with `EngineCrashed`, respawns, restores, and the restored drawing's digest equals the pre-crash one; a looping test hook trips the watchdog; a poison record crashing twice is skipped and named in the recovery panel.
- Server: a test handler that panics returns a `500` problem response and the next request succeeds; a conversion that exceeds its limits is killed and reported without affecting other requests.
- Toolchain watch: every Rust or `wasm-bindgen` bump re-runs the probe of this ADR (build with `RUSTFLAGS=-Cpanic=unwind`, then look for exception-handling instructions in the module) and re-checks conditions 1-3 of decision 6.

## References

- rustc platform support, `wasm32-unknown-unknown` (unwinding, `-Zbuild-std`, default features): `https://doc.rust-lang.org/rustc/platform-support/wasm32-unknown-unknown.html`.
- wasm-bindgen guide, "Catching Panics": `https://wasm-bindgen.github.io/wasm-bindgen/reference/catch-unwind.html`.
- rust-lang/rust issue #156469: `https://github.com/rust-lang/rust/issues/156469`.
- WebAssembly feature support data (`exceptions`, `exceptionsFinal`): `https://github.com/WebAssembly/website/blob/main/features.json`.
- tokio 1.54.1: `JoinError::is_panic`, `task::spawn_blocking` (cannot be aborted once started): `https://docs.rs/tokio/1.54.1/tokio/task/`.
- crates.io, 2026-10-22: `tower-http` 0.7.1 (feature `catch-panic`).
- MDN, storage quotas and eviction criteria: `https://developer.mozilla.org/en-US/docs/Web/API/Storage_API/Storage_quotas_and_eviction_criteria`; `StorageManager.persist()` (secure context, not in workers).
- Reference repository (read-only): `crates/engine/src/guard.rs`, `crates/engine/src/lib.rs` (`Session::execute`), `crates/dwg/src/lib.rs`.
- Local probe (2026-10-22, rustc 1.99.1, `wasm-opt` 133 text dump of the module).
