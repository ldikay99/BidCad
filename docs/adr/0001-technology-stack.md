# ADR-0001: Technology stack

- **Status:** Accepted
- **Date:** 2026-10-22
- **Related:** [plan.md](../../plan.md) §1, §2, §3, §4.1 · [REGLAS.md](../../REGLAS.md) R-01, R-04, R-05, R-19, R-22 · [ADR-0002](0002-engine-worker-and-offscreen-canvas.md) · [ADR-0005](0005-crash-containment.md)

## Context

- BidCad must be a complete web application that replaces industry-standard desktop CAD (R-01), chosen for speed and robustness (R-05), on the latest stable libraries (R-19). Next.js and PHP are forbidden (R-04).
- The reference repository provides about 190k lines of Rust (plan §2.1): the engine (`Session`, about 400 commands, prompt state machines, snapping, undo, a LISP interpreter), the document model, DXF/DWG I/O, the display-list renderer, constraints and an MCP layer. Its user interface is egui; its browser build ran the egui application and the engine together on the page's main thread through the eframe web runner and was bundled with Trunk (reference: workspace `Cargo.toml` pins `egui`/`eframe` 0.36, the browser runner has a `Trunk.toml`). The egui UI polled the session every frame (plan §2.2).
- Success criteria (plan §1): cursor to snapped crosshair or preview within one frame (16 ms) at 100k entities; a 20 MB DXF opens in 3 s or less; never crash, never lose work. The server must run the same engine headless for DWG conversion, plotting, the collaboration authority and MCP (plan §5.7, §5.8).
- Versions below were checked against crates.io, the npm registry and postgresql.org on 2026-10-22.

## Decision

| Concern | Choice | Version on 2026-10-22 |
|---|---|---|
| CAD core | Rust, edition 2024; the reference engine crates, renamed `bidcad-*` and layered L0 to L6 (plan §4.1) | rustc 1.99.1 (`58cf8f9c3 2026-10-13`) |
| Browser engine | The core compiled to `wasm32-unknown-unknown` behind a `wasm-bindgen` facade, running in a dedicated Web Worker ([ADR-0002](0002-engine-worker-and-offscreen-canvas.md)) | `wasm-bindgen` 0.2.129 (crate and CLI identical), `wasm-opt` 133 |
| GPU | `wgpu`, WebGPU first with a WebGL2 fallback, drawing into an `OffscreenCanvas` | 30.0.1 |
| User interface | React with the React Compiler, TypeScript (native compiler, `strict`), Vite (Rolldown) as a client-side SPA served as static files | React 19.3.1, TypeScript 7.0.2, Vite 8.3.5, `@vitejs/plugin-react` 6.1.2 |
| Server | Axum on Tokio with `tower-http` | 0.8.9 / 1.54.1 / 0.7.1 |
| Database | PostgreSQL with `sqlx` (compile-time checked queries, migrations) | PostgreSQL 18 (18.7 is the current minor), `sqlx` 0.9 |
| Contracts across languages | `ts-rs` for the worker protocol; OpenAPI 3.1 (`utoipa`) for REST | per plan §3.2 |

Principles that follow from the table:

1. **One engine, every host.** The browser worker, the server and the CLI link the same crates. The engine never knows its host; all I/O is injected through host hooks (plan §2.2, §4.1).
2. **The UI is the DOM.** Menus, palettes, dialogs, the command line and the status bar are React components. The drawing is one `<canvas>` drawn by the engine worker ([ADR-0002](0002-engine-worker-and-offscreen-canvas.md)); React never sits on the pointer-to-pixel path.
3. **No server-side rendering.** The web app is static files; the API is a separate Rust service.
4. **Direct wasm build pipeline.** `cargo xtask wasm` runs `cargo build --target wasm32-unknown-unknown`, then the `wasm-bindgen` CLI (`--target web`; the CLI version must equal the crate version in `Cargo.lock`, and the xtask fails otherwise), then `wasm-opt` (`-O3` for the engine worker, `-Oz` for the export worker), writing into `packages/engine-client/dist`, which Vite consumes as a module worker plus a hashed asset.
5. **TypeScript 7 for type-checking; the compiler API only where a tool needs it.** `typescript@7.0.2` exports no stable compiler JavaScript API (its package exports are `lib/version.cjs`, `package.json` and `./unstable/*` entry points), while `openapi-typescript@7.13.0` (latest) declares the peer dependency `typescript ^5.x`. The generator therefore runs with its own peer-compatible `typescript@5.9.3` as a development-only dependency of `packages/api-client`, isolated by pnpm; type-checking, editors and every other package use TypeScript 7. This is a recorded lagging-dependency exception: it is re-checked on every dependency pass and removed once the generator supports TypeScript 7.

## Alternatives considered

| Alternative | Why rejected |
|---|---|
| Next.js | Owner rule R-04. |
| Remix or any other SSR framework | Server rendering adds nothing to an authenticated canvas workbench whose content comes from a wasm worker; it adds a Node server runtime, hydration cost and a second deployable unit. |
| PHP back end | Owner rule R-04; it also cannot run the Rust engine in-process, which the server needs for DWG, plotting, collaboration and MCP. |
| Node.js or Go back end | Every engine operation would cross an FFI or process boundary, and domain logic would live in two languages. |
| Electron | Success criterion 1 is "in the browser, no install"; Electron ships a browser per install. Installability, offline use and file handling come from the PWA (plan P6.5). |
| egui / eframe for the UI (the reference's UI) | An immediate-mode UI painted into the canvas: text input, IME composition, the accessibility tree, browser zoom and font settings must be bridged rather than inherited; in the reference's browser build the engine and the UI shared the main thread and the UI polled the engine every frame. Its pure parts (WGSL shader, `MeshData`) are ported instead (plan §2.3). |
| Other canvas-drawn UI toolkits | Same structural cost: controls drawn as pixels re-implement what the DOM provides (accessibility tree, IME, text selection, autofill, find in page, zoom) and usually add a large runtime download. |
| Other DOM libraries (Solid, Svelte, Vue) | Technically capable and sometimes lighter, but the workbench needs the accessible-primitive, routing, query and virtualization ecosystem chosen in plan §3.3, and the hot path is in the worker, so the framework's own rendering cost is not on the critical path. |
| `wasm-pack` | Rejected for control, not for maintenance (the earlier "unmaintained" rationale in plan §3.5 is no longer accurate: 0.14.0 was released on 2026-01-20 and 0.15.0 on 2026-05-15 under the `wasm-bindgen` GitHub organisation). In its default mode it installs the `wasm-bindgen` CLI itself, writes an npm package (`package.json`, a generated `.gitignore`) into its output, and its unwinding mode switches the build to nightly with `-Zbuild-std`. BidCad needs exact CLI/crate lockstep checked by the gate, two artifacts with different `wasm-opt` levels and its own output layout; three direct tool calls in `cargo xtask wasm` do that with nothing extra to version or audit. |
| Trunk | A bundler for Rust-first web apps with its own HTML pipeline (the reference's browser build used it). BidCad's bundler is Vite and the wasm module is a library loaded by a TypeScript worker, so Trunk would be a second bundler. |
| Rewriting the engine in TypeScript | Discards the tested Rust core and its never-crash discipline; slower numerics and garbage-collection pauses on the hot path. |

## Consequences

- One codebase serves the browser, the server and the CLI; the layering rules (`cargo xtask layers`) keep browser and server crates out of the engine.
- The wasm module is large; size budgets per artifact are enforced by the gate (plan P12.1) and fonts and samples are fetched lazily, never embedded.
- Two type-export paths exist (ts-rs for the worker protocol, OpenAPI for REST); each has a drift check in the gate (`cargo xtask types --check`, the API contract test of plan P7.8).
- The browser build uses `panic = "abort"`; containment is described in [ADR-0005](0005-crash-containment.md).
- `packages/api-client` carries a second `typescript` version for code generation only (principle 5).
- PostgreSQL 19 is at release candidate (`postgres:19rc1-alpine` was published on 2026-10-22). The move to 19 happens once it is released as stable, as a dedicated dependency change; a major upgrade of the development volume needs a dump and restore (or `pg_upgrade`).
- Proposed plan change: correct the `wasm-pack` rationale in plan §3.5 (see the architect's report to the orchestrator).

## Verification

- Gate stages (plan §7.1): format, clippy and tests; `cargo check --target wasm32-unknown-unknown` plus `cargo xtask wasm` (which verifies the `wasm-bindgen` CLI equals the crate version); `cargo xtask layers` (no UI toolkit crate anywhere; browser crates only in `bidcad-wasm`; server crates only in `bidcad-server-core` and the apps); `cargo deny`, `cargo audit`, `cargo machete`; frozen pnpm install, Biome, `tsc` 7 type-check, Vitest, `pnpm audit`; web build within its bundle budget; Playwright end-to-end.
- Every dependency pass re-checks each version in plan §3 against the registries and records any lagging dependency with its reason (as in principle 5).
- The end-to-end smoke suite (plan P4.12) proves the SPA, the engine worker and, from Phase 7, the server working together on one origin.

## References

- Reference repository (read-only): workspace `Cargo.toml` (`egui`, `eframe`, `egui-wgpu` 0.36); the browser runner's `Trunk.toml`; `Cargo.lock` (`wgpu` 30.0.1, `wasm-bindgen` 0.2.129).
- crates.io API, 2026-10-22: `wgpu` 30.0.1, `wasm-bindgen` 0.2.129, `axum` 0.8.9, `tokio` 1.54.1, `tower-http` 0.7.1, `wasm-pack` versions 0.14.0 (2026-01-20) and 0.15.0 (2026-05-15).
- npm registry, 2026-10-22: `react` 19.3.1, `typescript` 7.0.2 (published 2026-07-08; package exports), `vite` 8.3.5, `@vitejs/plugin-react` 6.1.2, `openapi-typescript` 7.13.0 (peer `typescript ^5.x`), `typescript` 5.9.3.
- PostgreSQL versions feed (`https://www.postgresql.org/versions.json`): 18.7 current; release notes of 18.0 (2025-09-25): `https://www.postgresql.org/docs/release/18.0/`.
- `wasm-pack build` documentation: `https://github.com/wasm-bindgen/wasm-pack/blob/master/docs/src/commands/build.md`.
- Local toolchain: `rustc --version`, `wasm-bindgen --version`, `wasm-opt --version` on the development machine.
