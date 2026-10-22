# ADR-0004: Collaboration model

- **Status:** Accepted
- **Date:** 2026-10-22
- **Related:** [plan.md](../../plan.md) §5.6, §5.7, P8.1, P8.2, P8.4, P8.6 · [ADR-0002](0002-engine-worker-and-offscreen-canvas.md) · [ADR-0005](0005-crash-containment.md)

## Context

- Several users must edit one drawing at the same time with presence (cursors, selections, active command), from browsers that each run the engine locally in a worker ([ADR-0002](0002-engine-worker-and-offscreen-canvas.md)). The server can run the same engine headless (plan §5.7).
- The engine is command-centred. `Session::execute(id, &Value)` runs a command from JSON parameters, restores the drawing on panic and bumps the document `revision` (reference: `crates/engine/src/lib.rs`). Interactive commands are state machines that **mutate the drawing step by step** (the LINE machine calls `Session::add_entity` on each point; reference: `crates/engine/src/cmd/draw.rs`); they do not reduce to one JSON call.
- Inputs to interactive commands are already host-independent: `Input` is `Point(Vec2)` in world coordinates, `Deferred` (a tangent/perpendicular snap that carries the picked curve's geometry), `Keyword`, `Text`, `Pick(Vec<Handle>)`, `Enter`, `Cancel` (reference: `crates/engine/src/prompt.rs`, `crates/engine/src/snap.rs`). It derives `Serialize` only today.
- Entity handles come from a per-drawing counter: `Drawing::new_handle` returns `handseed` and increments it (reference: `crates/doc/src/lib.rs`). The handle a command creates therefore depends on everything that ran before it.
- CAD invariants span entities: associative dimensions and hatches follow geometry, geometric constraints are solved over sets of entities, inserts reference block definitions, entities reference layers, linetypes and styles. Commands compute their results from the current geometry (trimming, offsetting, filleting).
- Measured on the pinned toolchain (rustc 1.99.1, 200,000 inputs per function): the standard library's `sin`, `cos`, `atan2`, `exp`, `ln` and `powf` return results that differ by 1 ulp between the native Linux build and the `wasm32-unknown-unknown` build in about 3 % (`sin`, `cos`) to 20 % (`atan2`) of calls; `sqrt` is identical. Routing the same functions through the `libm` crate (0.2.16, MIT, maintained in the Rust compiler-builtins repository) gave bit-identical finite results on both hosts (only NaN sign bits differed, and the engine refuses non-finite results).

## Decision

**A server-authoritative, totally ordered log of deterministic engine command records, executed optimistically on clients and rebased on conflict; snapshots for fast joins; ephemeral presence on the same socket.**

### 1. Authority
- One **hub per open drawing** in `bidcad-server-core` owns a headless `Session` in a dedicated blocking thread with a bounded command channel (the axum-backend engine rules: time budget per op, panics caught on the native build).
- The hub is the only writer. It assigns a gapless sequence number `seq` per drawing, executes the op, **persists it** (`drawing_ops`: drawing id, `seq`, author, client id, client sequence, op JSON, time; unique on drawing id and `seq`) and only then broadcasts it.

### 2. The op: one completed command record
An op is the record of one **completed** state-changing command, the same record the worker emits in `StateDelta.committed` ([ADR-0002](0002-engine-worker-and-offscreen-canvas.md)) and the journal stores ([ADR-0005](0005-crash-containment.md)):
- `execute`: `{ id, params }` for the JSON form of a command;
- `interactive`: `{ name, pickfirst: [handles], inputs: [Input...] }`, the command's name, the selection it started with and its **resolved** inputs (snapped world points, picked handles, keywords, text) in order;
- `entity`: entity creation, modification or deletion made by LISP entity functions, encoded through the engine's DXF group codec (the LISP source itself is never replayed by the hub).

Envelope: `{ clientId, clientSeq, baseSeq, handleBase, context, op }`.
- `context` carries the author's per-user settings that commands read (current layer, colour, linetype, lineweight, text and dimension style, current space and layout, command defaults such as fillet radius or offset distance). In a shared session these are per user, not shared drawing state; every replica applies them for the duration of the op. The exact inventory is part of P8.1.
- Commands in progress, previews, view changes and selection never travel as ops (selection and active command travel as presence).

### 3. Determinism contract (engine-wide)
Executing the same op on the same state produces bit-identical state on every host (native hub, wasm clients, journal replay):
- no wall clock, no randomness, no hash-map iteration order in results (sorted or ordered collections), no dependence on thread scheduling;
- **one portable implementation of transcendental functions on every target** (`libm` or equivalent, wrapped by `bidcad-geom`), never the platform's math library, because native and wasm results differ as measured above; `+ - * /` and `sqrt` are IEEE-754 correctly rounded on both and may stay native; no implicit fused multiply-add (explicit `mul_add` only where deliberate);
- non-finite results are refused (as `Session::refuse_non_finite` does), so NaN payloads never enter state.

### 4. Stable handles: per-client handle leases
The hub leases each connected client a disjoint, large handle range. Each op carries `handleBase`, the next free handle of its author's lease; every replica sets the drawing's handle cursor to `handleBase` before executing it. A handle created by a pending op is then the same on every replica whatever the interleaving, so later pending ops of the same user that pick it stay correct after a rebase. A client takes a new lease before an op could exhaust the current one (an op's maximum object count is bounded by the engine's caps). Leases stay below the DXF reader's handle cap (`MAX_HANDLE = 1 << 48`, reference: `crates/io/src/dxf_raw.rs`), so snapshots read back. `$HANDSEED` is written as one past the highest handle in use.

### 5. Client: optimistic apply and rebase
- The client keeps `confirmed` (an `Arc<Drawing>` at the last applied `seq`; a clone is cheap because the entity store is copy-on-write) and a queue of `pending` ops already applied locally, so the author sees results immediately.
- Own op acknowledged with no remote op in between: move it from `pending` to `confirmed` (reusing the local result).
- Remote op arrives: reset to `confirmed`, apply the remote ops in `seq` order, take the result as the new `confirmed`, re-execute `pending` on top. A pending op that now fails (for example its picked entity was deleted) is dropped and reported in the command log; nothing is merged silently.
- The hub executes each op against its current state (its `baseSeq` is informational), which is exactly what every client does after rebasing, so all replicas converge (total order plus determinism).
- **Divergence detection:** every broadcast op carries the hub's post-op state digest, computed incrementally (per-chunk hashes cached by chunk identity, plus tables and header). A client whose digest differs discards its state, loads the latest snapshot and the op tail, then re-applies `pending`.

### 6. Undo in shared sessions
Snapshot-based undo would revert other users' work. In a shared session UNDO and REDO become requests to the hub to undo or redo **the requesting user's own** most recent op. The hub keeps, for a bounded number of each user's recent ops, the handles that op changed and their previous versions; it applies the inverse only if no later op touched those entities, otherwise it refuses with a message naming the conflict.

### 7. Snapshots, joins, durability
- The hub writes a snapshot (DXF bytes from `bidcad-io`, stored as a content-addressed blob) every N ops, when it goes idle and when the last client leaves; drawing versions (plan P7.5) are made from snapshots.
- A joining or reconnecting client loads the latest snapshot over REST, then receives the ops after it over the socket. A snapshot is only valid if DXF round-trips the engine state exactly; that identity is a tested precondition (`read(write(d))` equals `d` on the synthetic corpus). If it does not hold for some content, snapshots use a versioned native serialization instead.
- Ops older than the latest version snapshot may be compacted after a retention period.

### 8. Presence
Cursor position (world coordinates), selection (handles, capped), active command name and user colour travel as ephemeral messages on the same WebSocket, rate-limited per client, latest-wins under backpressure, never persisted.

### 9. Transport and security
- WebSocket `/ws/drawings/{id}`, same-origin session cookie, `Origin` header checked on upgrade (WebSockets are not covered by CORS), role checked per message: editors send ops, viewers and commenters receive only.
- Messages are JSON with types exported from Rust (ts-rs), with size caps and per-connection rate limits. Bounded per-client queues; a consumer that falls too far behind is disconnected and resyncs from a snapshot.
- Ops are commands, not state: the hub validates every op by executing it in the never-crash engine with a time budget, so a hostile client cannot inject model state that no command could produce.
- MCP and API automation on a drawing with an open hub submit ops through the hub, so there is still one writer.

### 10. Offline
A disconnected client keeps working; its pending ops live in the journal ([ADR-0005](0005-crash-containment.md)). On reconnect it receives the ops it missed and rebases; ops that no longer apply are reported, not merged.

## Alternatives considered

| Alternative | Why rejected |
|---|---|
| CRDT on the drawing model (Yjs, or its Rust port `yrs`, MIT) | Merges field values, not intents: concurrent edits can produce states no command could produce (an associative dimension that no longer matches stretched geometry, an unsatisfied constraint set, a reference to a layer deleted concurrently). The engine's `Drawing` would need a second representation kept in sync both ways, with all ~400 commands mapped to CRDT updates. An authenticated cloud product needs a validating server anyway, which removes the main CRDT advantage (no authority). Yjs documents that CRDTs for collaborative editing only grow and keep deleted structs for ordering, which matters at 100k entities with long histories. CRDT undo works on fields, not commands. What a CRDT would give and this design does not: automatic merging after long offline divergence and server-less peer-to-peer editing. |
| Entity-state patches with per-entity versions (optimistic concurrency) | Simple to apply, but rebasing loses intent (a pending MOVE becomes stale coordinates that overwrite a concurrent edit, or a conflict), the hub must validate arbitrary entity data instead of running a command, and the format would differ from the journal, scripts and MCP. Used internally only for shared-session undo (decision 6). |
| Exclusive edit lock (one editor, others watch live) | Robust and simple but not real-time co-editing. The hub can still offer it as a mode through roles. |
| Peer-to-peer without an authority (WebRTC) | No validation, no durable order, no persistence, NAT traversal and a larger attack surface. |
| Classical operational transformation | Transformation functions for ~400 command types are not feasible; server ordering plus deterministic re-execution gives convergence without them. |
| Handles remapped during rebase instead of leases | Every op that references handles would need rewriting through a mapping computed per rebase, including handles inside parameters and LISP data; leases make handles stable by construction. |

## Consequences

- Determinism (decision 3) becomes a hard engine contract shared with journal recovery; it needs an engine audit (time sources, hash-map iteration, platform math) and a cross-host test.
- Engine work for P8.1: `Input`, `Deferred` and `SnapCurve` gain `Deserialize`; the worker records completed commands as records; a host-settable handle cursor; the per-user `context` inventory; LISP entity functions emit `entity` records.
- Every remote op is executed by every connected client as well as by the hub; heavy commands (large hatches, region booleans) cost CPU everywhere and rely on the engine's cooperative budgets.
- Authors see their own edits at local speed; others see them after one round trip plus execution.
- Shared-session undo is selective and can be refused; this differs from single-user undo and is explained in the UI.
- Long offline work can come back with ops that no longer apply; they are listed to the user rather than merged.

## Verification

- P8.6 property tests: random interleavings of ops from simulated clients (including disconnects, reconnects, rejected ops and lease renewals) converge to identical digests on the hub and every client.
- Cross-host determinism test: a recorded op sequence replayed natively and in wasm (headless browser) yields identical state digests; it includes trigonometric commands (rotate, polar arrays, arcs, fillets).
- Unit tests for leases (two clients creating entities concurrently keep their handles after rebase), selective undo (refused on conflict, applied otherwise), snapshot round-trip identity, and `Origin` and role checks on the socket.
- Load test: N simulated editors on a 100k-entity drawing; hub op latency and per-client queue depth stay bounded (budgets set in P8.1).

## References

- Reference repository (read-only): `crates/engine/src/lib.rs` (`Session::execute`), `crates/engine/src/cmd/draw.rs` (LINE machine), `crates/engine/src/prompt.rs` (`Input`, `Step`, `Interactive`), `crates/engine/src/snap.rs` (`Deferred`), `crates/doc/src/lib.rs` (`new_handle`, `handseed`).
- Measurement (2026-10-22, rustc 1.99.1): a probe evaluating `sin`, `cos`, `atan2`, `exp`, `ln`, `powf`, `sqrt` on 200,000 deterministic inputs, built for `x86_64-unknown-linux-gnu` and for `wasm32-unknown-unknown` (run in Node.js 24), compared bit by bit; repeated with `libm` 0.2.16.
- crates.io, 2026-10-22: `libm` 0.2.16 (MIT), `yrs` 0.28.0 (MIT).
- Yjs README (licence and CRDT algorithm notes): `https://github.com/yjs/yjs`.
