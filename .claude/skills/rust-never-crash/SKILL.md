---
name: rust-never-crash
description: Use whenever you write, review or fix Rust code in any bidcad-* crate (engine, doc, geom, dxf, io, render, protocol, wasm, server-core), especially parsers, JSON command parameters, geometry numerics or anything that touches untrusted input. Defines the never-crash standard (no unwrap/panic/unsafe, hostile-input rules, containment, regression test per crash fix).
---

# Never crash, never lose work

Plan reference: `plan.md` §5.6 and §10.1. This standard outranks feature work. A user's drawing is
never lost because of a bug: the engine either does the thing, or returns an error and leaves the
drawing exactly as it was. The reference implementation of this discipline is in the source
repository (`/media/dikay/Disco F/cadcraft`, read-only); the paths below are relative to it and
carry over to the renamed `bidcad-*` crates.

## 1. Forbidden constructs in production code

Production code = everything outside `#[cfg(test)]`, `tests/`, `benches/`, `examples/`, `xtask`.

| Forbidden | Use instead |
|---|---|
| `.unwrap()`, `.expect(..)` | `?`, `ok_or_else(..)?`, `let Some(x) = .. else { return Err(..) }`, `unwrap_or(default)` only when the default is semantically correct |
| `panic!`, `unreachable!`, `todo!`, `unimplemented!` | return an error variant; for "cannot happen" branches return `Err(EngineError::Other(..))` or skip the item |
| `assert!`/`assert_eq!`/`debug_assert!` on data that came from outside | validate and return an error. `debug_assert!` is only allowed for invariants of your own pure code that no input can reach |
| `unsafe` | never. Every crate has `#![forbid(unsafe_code)]` and the workspace sets `unsafe_code = "forbid"` |
| `v[i]`, `&s[a..b]`, `slice[..n]` on data derived from a file, JSON, a network message or user text | `v.get(i)`, `s.get(a..b)`, `split_at_checked`, `chunks`, `windows`, `as_chunks::<N>()` |
| `x as usize` / `as u32` / `as i32` of a value from outside | `usize::try_from(x).ok()?`, `u32::try_from(..)`; floats: check `is_finite()` and range first (`as` saturates silently and turns NaN into 0) |
| `a + b`, `a * b`, `a - b` on integers derived from outside | `checked_add/mul/sub`, `saturating_*`; in `usize` index math use `checked_sub` (the classic underflow) |
| `.remove(0)`/`.drain(..n)`/`.truncate` with an outside-derived index | clamp or `get` first; `drain(..n.min(len))` |
| Recursion without a depth bound | thread a `depth` parameter and stop at a named constant (see §4) |
| `Vec::with_capacity(n)` / `vec![x; n]` / `String::with_capacity(n)` with outside `n` | cap `n` (see §4); never trust a count read from a file |
| Division and modulo by a value from outside | check for zero (and `i64::MIN / -1`); for floats check the result is finite |
| `std::process::exit`, `std::thread::spawn` in engine-layer crates | not in L0-L4 (threads do not exist on wasm; see `wasm-bridge`) |
| `println!`/`dbg!` in libraries | `log::debug!`/`tracing` |

### The crate-root line (mandatory, first lines of every `lib.rs`)

```rust
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]
```

This exact line is at the top of every library crate in the source (`crates/geom/src/lib.rs`,
`crates/dxf/src/lib.rs`, `crates/engine/src/lib.rs`, ...). A new `bidcad-*` crate gets it in its
first commit. Crates that parse bytes or text (`bidcad-dxf`, `bidcad-io`, `bidcad-dwg`,
`bidcad-protocol`, `bidcad-wasm`) should also add `#![warn(clippy::indexing_slicing)]` and treat
any hit as a defect in new code. `clippy.toml` (kept from the source) relaxes the rules for tests only:

```toml
allow-unwrap-in-tests = true
allow-expect-in-tests = true
allow-panic-in-tests = true
allow-indexing-slicing-in-tests = true
```

If a lint fires and you believe the code is right, restructure it. `#[allow(clippy::unwrap_used)]`
is accepted only on a test-only helper (the source does it once, on a naga shader-validation test)
and never in code reachable from a command, a reader or the wasm facade. Never `#![allow]` at crate level.

Binaries (`apps/cli`, `apps/server`, `xtask`) may use `expect` for startup configuration only
(missing env var at boot); request handlers and the CLI's per-file processing must not.

## 2. Errors: thiserror and `?`

Every crate that can fail has one public error enum and a `Result` alias. Pattern from the source:

```rust
// crates/dxf/src/lib.rs
#[derive(Debug, thiserror::Error)]
pub enum DxfError {
    #[error("not a DXF file")]
    NotDxf,
    #[error("line {line}: bad group code `{text}`")]
    BadCode { line: usize, text: String },
    #[error("unexpected end of file")]
    Eof,
    #[error("drawing too large: {tags} DXF group codes, more than the {limit} BidCad reads")]
    TooLarge { tags: usize, limit: usize },
}
pub type Result<T> = std::result::Result<T, DxfError>;
```

The engine's error is `EngineError` (`crates/engine/src/lib.rs`): `UnknownCommand`, `Disabled`,
`BadParams { cmd, msg }`, `NoDocument`, `Other`, `Internal(cmd, msg)`. `From<DocError>` lets `?` convert.

Rules:
- Messages are written for the user of the command line: say what was wrong and what the value must be
  ("`radius` must be positive"), not "invalid input".
- Lower layers expose structured variants; upper layers wrap them (`#[from]` or `map_err`). Do not
  stringify errors early (`.map_err(|e| e.to_string())` is only correct at a host-hook boundary such as
  `cmd::file::IoHooks`, whose signature is `Result<_, String>`).
- A failed command must leave **no partial change**. `Session::execute` snapshots the drawing and
  selection before running; a command that mutates and then fails mid-way is restored only for panics
  and non-finite results, so validate **before** you mutate (the `circle` command checks the radius
  before calling `add_entity`).
- Do not use `Option` where the caller needs to know why; do not use `String` as an error type in public
  APIs of L0-L4 crates.
- Interactive commands: invalid user input returns `Err(EngineError::Other(msg))` from
  `Interactive::input`; `Session::feed` echoes it to the log and **re-prompts** (the command stays
  alive). Only `EngineError::Internal` ends the command.

## 3. Hostile input is the default assumption

Everything below is "hostile": file bytes (DXF/DWG/SVG), JSON parameters (UI, MCP, scripts, LISP,
collaboration ops), RPC messages from the worker boundary, text typed at the command line, font bytes,
clipboard, URL parameters, anything over HTTP.

### 3.1 Numbers
- A `f64` from outside may be NaN, +-inf, subnormal, `-0.0`, or 1e308. Check `is_finite()` at the edge.
  The source's helpers show the pattern:
  - `cmd::f64_or` / `cmd::f64_req` / `Value::as_f64` in `crates/dxf` all `.filter(|v| v.is_finite())`.
  - `cmd::size_param(cmd, p, key, zero_ok)` **refuses** a negative or zero size instead of clamping or
    taking `abs` (a clamped bad value silently makes a degenerate object).
  - `cmd::point_value` returns `None` unless both coordinates are finite.
  - `prompt::parse_point_with` ends with `r.is_finite().then_some(r)`.
- Finite inputs can still overflow: `[1e308, 1e308]` moved twice. The engine's last line of defence is
  `finite.rs`: after a command, `Session::refuse_non_finite` scans the objects the command changed
  (`first_non_finite(before, after)`), and if any serialized number or extent is NaN/inf it restores the
  drawing and returns `BadParams`. New commands get this for free; do not bypass `execute`/`finish`.
- Casts: see the table above. Angles from outside: normalize with the geom helpers (`norm_angle`),
  do not loop `while a > TAU { a -= TAU }` (infinite on inf/NaN, 1e300 iterations on large finite).
- Comparisons with NaN are false: write `x.partial_cmp(&0.0) == Some(Ordering::Greater)`
  (as `choose_origin` does) or check `is_finite()` first, never `!(x <= 0.0)` tricks by accident.
- Sorting floats: `sort_by(f64::total_cmp)`, never `partial_cmp().unwrap()`.

### 3.2 Sizes, allocation and loops
Every count that comes from a file or JSON is capped by a named constant, in the module that reads
it. Real caps in the source (copy the style, pick the number for the data):

| Where | Constant |
|---|---|
| `bidcad-dxf` | `MAX_TAGS = 50_000_000` group codes (`parse_with_limit`) -> `DxfError::TooLarge` |
| `bidcad-dwg` | `Limits::DEFAULT { max_dwg_bytes: 512 << 20, max_dxf_bytes: 1 << 30 }`, checked before reading and while writing (`CappedWriter`) |
| `bidcad-io` | `MAX_OBJECTS` (1,000,000), `MAX_XDATA_GROUPS` (16,384), `MAX_DEPTH` (64), `MAX_HANDLE` (1 << 48), `MAX_HATCH_SOURCES`, `MAX_PATTERN_LINES`, `MAX_PATTERN_DASHES`, `MAX_VPORT_TILES`, SVG: `MAX_DECOMPRESSED` (64 MB), `MAX_ELEMENTS`, `MAX_PATH_SEGMENTS`, `MAX_TRANSFORM_DEPTH`; PDF: `MAX_PAGES`, `MAX_SHEET_MM` |
| `bidcad-render` | `MAX_BLOCK_EXPANSION = 2_000_000` primitives; `Options::cancel` (an `AtomicBool`) stops a build early |
| `bidcad-engine` | `MAX_UNDO = 2000` steps, log capped at 5000 lines, `run_copy` count `.clamp(1, 10_000)`, polygon sides `.clamp(3, 1024)`, `MAX_SELECT_HISTORY = 1000` |
| `bidcad-doc` | `MAX_BLOCK_DEPTH = 16` |

Rules:
- Cap **before** allocating: `Vec::with_capacity(n.min(CAP))`; for readers, allocate from what has
  actually been read, not from the declared count (`91\n999999999` in a HATCH is the canonical test).
- A cap hit is an **error or a documented truncation with a note** (`Drawing::read_notes`), never silent
  data loss presented as success: `bidcad-dwg` returns notes saying how many records were skipped so "a
  partial read never passes for a complete one".
- Loops over outside data must have an upper bound that does not depend on the data's own claims
  (`guard < 40` in `canvas::adaptive`, `MAX_CURVE_POINTS` in the SVG reader).
- Quadratic algorithms on user-sized collections need a budget (snap candidates use a `budget` of
  objects; the render builder shares a `shared_budget` across chunks).

### 3.3 Recursion
Anything that follows references recursively (block inserts, xrefs, dictionaries, ownership chains,
SVG groups/transforms, LISP evaluation, JSON nesting) takes a depth and stops at a constant:

```rust
// crates/doc/src/extents.rs
pub const MAX_BLOCK_DEPTH: usize = 16;

fn bounds_of(d: &Drawing, e: &Entity, depth: usize) -> Bounds2 {
    if depth >= MAX_BLOCK_DEPTH {
        return Bounds2::EMPTY; // self-referencing block A -> A ends here
    }
    // ... recurse with depth + 1
}
```

Used by `entity_bounds`, `snap.rs` (`depth >= MAX_BLOCK_DEPTH`), `cmd/array.rs`, the renderer. Include
the depth in any memoisation key (the doc crate does: a depth-cut result must not be reused at depth 0).
`serde_json` already limits nesting to 128; do not raise it. Prefer an explicit work-stack over recursion
for new graph walks.

### 3.4 State consistency
- Mutate through the persistent model. `Drawing` entity collections are copy-on-write (`EntityStore`
  with `Arc<Chunk>`s), a `Drawing` clone is cheap, and undo is an `Arc<Drawing>` snapshot
  (`Snapshot { label, doc, selection }`). Take the `Arc` before a risky edit; restoring is `st.doc = before.clone()`.
- Never hold a `Handle`/index across an operation that can delete the object; re-lookup with
  `doc.entity(h)` and handle `None` (`transform_entities` does `let Some(sp) = d.space_of(*h) else { continue }`).
- Locks: `lock()` on a `Mutex` in library code must not `unwrap` -> `let Ok(mut s) = m.lock() else { return }`
  (poisoned = another panic already happened; degrade, do not cascade).

## 4. Containment model

### 4.1 Native (CLI, server, tests): `catch_unwind` guards
Source: `crates/engine/src/guard.rs`, `Session::execute`, `Session::feed`, `finish_open`, `lisp_tick`,
`crates/dwg/src/lib.rs`.
- `Session::execute` wraps `spec.run` in `catch_unwind(AssertUnwindSafe(..))`; on panic it restores
  `st.doc`/`st.selection` from the pre-command snapshot and returns `EngineError::Internal(id, msg)`.
- `Session::feed` does the same around `Interactive::input`; on `Internal` the drawing is restored to
  `run.before`, the command ends, the log says "Internal error in X: ...".
- `guard::Guarded` wraps every interactive machine (`create`, `begin`, `prompt`, `preview`,
  `preview_objects`, `drag`, `editing_mtext`). A panic in `prompt`/`preview` (called every frame, cannot
  end the command) sets `broken`, hides the preview, shows "Internal error; press Enter to end the
  command", and the next input returns `Internal`.
- `finish_open` truncates `docs` back if adding the file panics; `lisp_tick` guards each slice;
  `bidcad-dwg` guards every call into the third-party DWG crate (`catch_unwind` around
  `DwgReader`/`DxfWriter`/`DwgWriter`).
- On the server, request handlers run the engine in `tokio::task::spawn_blocking` with a timeout and
  convert a panic (`JoinError::is_panic`) into a 500 problem+json; the process stays up. This requires
  `panic = "unwind"` on native targets: never set `panic = "abort"` in the workspace-wide
  `[profile.*]`; set it only in the wasm build profile (see below).
- Guards are a **last resort**. A caught panic is a bug: it is reported to the user as "(a bug: please
  report it)" and you must still fix it with a regression test (section 5).

### 4.2 Browser (wasm32-unknown-unknown): guards do not work
`catch_unwind` needs unwinding. The BidCad wasm build uses `panic = "abort"` (smaller, and the stable
`wasm32-unknown-unknown` target has no unwinding; the exception-handling spike is plan task P2.4). A
panic therefore becomes a wasm `unreachable` trap: `catch_unwind` **compiles but never catches**, the
instance is dead, and every later call into it throws `RuntimeError`.

Consequences for you:
1. Keep all `catch_unwind` code; it protects native builds. Do not add `cfg(wasm)` branches to remove it.
2. Do not rely on it for correctness: on wasm, **prevention is the only defence**. Every item in
   sections 1 and 3 is mandatory for code that ships in `bidcad-wasm`.
3. `bidcad-wasm` installs `console_error_panic_hook` at init so the panic message reaches the console
   and the `crash` event before the trap.
4. Containment is the worker (`packages/engine-client`, plan §5.6): the engine runs in a dedicated
   Worker; on `error`/trap/timeout the main thread keeps the UI alive, spawns a new worker and **restores
   from the journal** (last DXF snapshot + deterministic replay of `{revision, command, params}`).
   Therefore commands must be **deterministic** (no wall clock, no RNG without a seeded value in params,
   no HashMap iteration order leaking into results; use `BTreeMap`/sorted vectors) or replay diverges.
5. A command that can legitimately take long (large hatch, region boolean) needs a cooperative budget
   (`Options::cancel`-style flag or an iteration cap), because a worker stuck in a loop is also a crash
   (the host will terminate it after a watchdog timeout).
6. Never `Vec::reserve` huge amounts: wasm32 has a 4 GB address space and OOM is also a trap.
7. Threads, `rayon`, `std::time::Instant::now()` and `std::fs` do not exist on wasm. `Instant::now()`
   panics; time comes in as a parameter (`CursorQuery::now: f64`). Gate such code with
   `#[cfg(not(target_arch = "wasm32"))]` and give the wasm branch a safe fallback (the source's
   `cmd/audit.rs`, `autosave.rs` and `render::build_parallel` show both branches).

## 5. A regression test for every crash fix (non-negotiable)

Process when a panic, trap, hang, OOM or `Internal` error is reported:
1. Reproduce with the smallest input. Write the failing test first (`test-driven-development` skill).
2. Fix the cause (validate, bound, return an error). Do not "fix" by catching.
3. Keep the test, named after the failure mode, in the same crate (`#[test]` in `tests.rs`, or
   `tests/<topic>.rs` for public-API cases). Put the minimal hostile input inline as a literal.
4. Run only the crate: `scripts/test-scope.sh rust bidcad-<crate> <filter>`. Never run `scripts/gate.sh`.
5. Record the fix in the handoff report (file, cause, test name).

### 5.1 Hostile parameters for every command
Model: `hostile_params_never_panic` in `crates/engine/src/tests.rs`. It iterates **all** registered
commands, so a new command is covered automatically; extend the payload list when you find a new shape.

```rust
#[test]
fn hostile_params_never_panic() {
    let mut s = Session::new();
    for c in command_specs() {
        for p in [
            json!(null),
            json!([]),
            json!("x"),
            json!({"points": [[1e308, -1e308], ["a"]]}),
            json!({"handles": ["zz", 99999]}),
            json!({"radius": -1, "center": [0, 0]}),
            json!({"gradient": {"name": 5, "color1": [1], "angle": "x", "centered": "y"}}),
            json!({"points": [[0, 0]], "handles": ["1"], "gradient": "x", "name": "RAINBOW"}),
        ] {
            let _ = s.execute(c.id, &p); // must return, Ok or Err, never panic
        }
    }
}
```
Note: on native a panic inside `execute` is *caught* and returned as `Err(Internal)`, so this test
alone would pass even with a panicking command. Assert the stronger property for new code:
`assert!(!matches!(r, Err(EngineError::Internal(..))), "{}: {r:?}", c.id)`. BidCad's version of the test
must include that assertion (the wasm build cannot catch).

`every_interactive_command_starts_and_cancels` (same file) starts every interactive command, asks for
`prompt_text()`, `preview(..)`, sends a point, previews again and cancels, asserting `s.running.is_none()`.

### 5.2 Hostile files for every reader
Model: `hostile_dxf_does_not_panic` in `crates/io/src/tests.rs`: tiny synthetic inputs, each aimed at one
failure mode; if the read succeeds the drawing is pushed through the downstream consumers (render
`build`, `extents`) because many crashes happen *after* a "successful" read.

```rust
#[test]
fn hostile_dxf_does_not_panic() {
    for t in [
        // declared counts far above the data
        "0\nSECTION\n2\nENTITIES\n0\nHATCH\n91\n999999999\n92\n2\n93\n99999\n0\nENDSEC\n0\nEOF\n",
        // spline degree out of range, missing knots
        "0\nSECTION\n2\nENTITIES\n0\nSPLINE\n71\n99\n40\n1\n10\n0\n20\n0\n0\nENDSEC\n0\nEOF\n",
        // truncated mid-record
        "0\nSECTION\n2\nENTITIES\n0\nINSERT\n66\n1\n2\nX\n0\nATTRIB\n0\nENDSEC\n",
        // a block that inserts itself
        "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nA\n0\nINSERT\n2\nA\n0\nENDBLK\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nINSERT\n2\nA\n0\nENDSEC\n0\nEOF\n",
        // absurd bulge
        "0\nSECTION\n2\nENTITIES\n0\nLWPOLYLINE\n42\n5\n20\n1\n0\nENDSEC\n0\nEOF\n",
    ] {
        if let Ok(d) = read(t.as_bytes(), "x.dxf") {
            let _ = bidcad_render::build(&d, &Space::Model, &bidcad_render::Options::default());
            let _ = d.extents(&Space::Model);
        }
    }
}
```
Add for every reader (DXF ASCII + binary, DWG bridge on native, SVG/SVGZ, SHX/fonts, CTB/STB, the
`bidcad-protocol` message decoder): empty input, 1 byte, a 1 MB run of one byte, valid prefix + truncation
at every offset (loop `for n in 0..bytes.len()` over a small valid file), random bit flips with a fixed
seed, gzip bomb (SVGZ), deeply nested groups, huge declared counts, NaN/inf/1e308 coordinates, handles
at `u64::MAX`, duplicate handles, dangling references, self/mutual references.

### 5.3 Property tests with proptest
The source's `crates/geom/src/property_tests.rs` uses a hand-rolled xorshift generator. BidCad standardises
on `proptest` (workspace dev-dependency, pinned version in `Cargo.toml`; plan §3.2) because it shrinks failing
cases to a minimal input. Pattern:

```rust
use proptest::prelude::*;

/// Nasty floats on purpose: proptest's `any::<f64>()` alone rarely hits NaN/inf/subnormals.
fn hostile_f64() -> impl Strategy<Value = f64> {
    prop_oneof![
        Just(f64::NAN), Just(f64::INFINITY), Just(f64::NEG_INFINITY),
        Just(f64::MAX), Just(f64::MIN), Just(f64::MIN_POSITIVE), Just(-0.0), Just(0.0),
        -1.0e6..1.0e6f64,
        any::<f64>(),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, ..ProptestConfig::default() })]

    #[test]
    fn fillet_never_panics(r in hostile_f64(), ax in hostile_f64(), ay in hostile_f64()) {
        let c = bidcad_geom::Circle::new(bidcad_geom::Vec2::new(ax, ay), r);
        let _ = c.radius.is_finite();                       // constructors are total: no panic
    }

    #[test]
    fn move_then_move_back_is_identity(dx in -1.0e6..1.0e6f64, dy in -1.0e6..1.0e6f64) {
        let mut s = Session::new();
        s.execute("line", &json!({"points": [[0, 0], [1, 1]]})).unwrap();
        s.execute("selectall", &json!({})).unwrap();
        s.execute("move", &json!({"delta": [dx, dy]})).unwrap();
        s.execute("move", &json!({"delta": [-dx, -dy]})).unwrap();
        // compare with a tolerance appropriate to |dx|
    }
}
```
Rules for property tests:
- Two kinds: "never panics / returns" (hostile generators, assert only termination and invariants such as
  `result.is_finite()`), and "algebraic laws" (round trips, idempotence, commutation) on **sane** ranges
  with explicit tolerances.
- `serde_json::json!(f64::NAN)` is `null`. To test NaN/inf through the JSON layer, send them as strings
  or call the Rust API directly; do not conclude "NaN is handled" from a test that never sent NaN.
- Commit `proptest-regressions/` files (they are the saved shrunk failures) next to the test file.
- Keep CI cases bounded (<= 512 per property); long soak runs are a manual `PROPTEST_CASES=100000`.
- Parser round trips: `read(write(d))` equals `d` for generated synthetic drawings (see `cad-file-formats`).
- Deterministic by default for the gate; failures print the seed.

## 6. Review checklist (run through it before handoff)

- [ ] `#![deny(...)]` + `#![forbid(unsafe_code)]` present; `cargo clippy -p <crate> --all-targets -- -D warnings` clean.
- [ ] No `unwrap/expect/panic/unreachable/todo/unimplemented` outside tests; no `unsafe`.
- [ ] No indexing or slicing on outside-derived data; no `as` casts on outside-derived numbers.
- [ ] Every JSON parameter read through the finite-checking helpers; invalid -> `BadParams`, not clamped.
- [ ] Every count from outside is capped by a named constant; every recursion has a depth bound.
- [ ] Validation happens before mutation; failure leaves the drawing untouched.
- [ ] No `Instant::now`, `std::fs`, threads, `rayon` in wasm-reachable code without a `cfg` fallback.
- [ ] Deterministic: no wall clock, no unseeded RNG, no `HashMap` iteration order in results.
- [ ] A regression test exists for every crash/hang/OOM you fixed; hostile-input tests cover the new
      command/reader (the all-commands test covers commands automatically; readers need their own).
- [ ] Scoped tests green: `scripts/test-scope.sh rust bidcad-<crate>`.

## 7. Pitfalls seen in the source

- Clamping hides bugs: `Circle::new` turns a negative radius positive; the JSON form must reject it
  **before** calling the constructor (`run_circle` checks `size_param` first).
- A `Result` that is `Ok` with a degenerate object (zero radius, collinear 3-point arc) is a crash for the
  renderer later. Return `BadParams` ("points are collinear", "radius must be positive").
- `v.drain(..1000)` on a vector that may be shorter than 1000 panics; guard it as `Session::echo` does
  (`if self.log.len() > 5000 { self.log.drain(..1000) }`) or use `drain(..n.min(len))`.
- Reading a count then looping `for _ in 0..count` pushing default values: cap `count`.
- "It cannot be empty here": the previous branch may have changed; use `let Some(..) = .. else`.
- Hashing `f64` bits in cache keys (`to_bits()`) is fine; hashing after NaN-canonicalisation is not needed.
- Test-only `unwrap()` is fine, but a test helper that is `pub` and used by production code is not.
