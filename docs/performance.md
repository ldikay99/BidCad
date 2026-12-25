# Performance

Performance is a top priority (REGLAS R-42): every change keeps or improves interaction latency, frame rate,
load time and memory, and a regression is a defect. This page describes how BidCad measures that, the budgets
it enforces, and the numbers measured so far.

The product goals (plan.md §1) are: cursor to snapped preview on screen within one frame (16 ms) for drawings
up to 100k entities; a 20 MB DXF open in 3 s or less on a mid-range laptop; the UI main thread never blocked
for more than 8 ms.

## What is measured

Every metric lives in [`perf/budgets.json`](../perf/budgets.json) with its budget, the plan goal when it
differs (`target`), and the last recorded baseline with the load average it was measured at.

| Group | Metric | How |
|---|---|---|
| Size (deterministic) | engine wasm raw / gzip / brotli; JavaScript loaded before the app runs (raw, gzip); entry chunk; engine worker module; largest lazy chunk; all JavaScript; all CSS | `perf/sizes.ts` reads `apps/web/dist`: `index.html` names the entry and its modulepreloads ("initial"), the `worker-*` chunk is the engine worker (wasm glue included), everything else is lazy. gzip level 9, brotli quality 11. Every chunk is listed. |
| Start | cold start to an interactive workbench (engine ready); cold start to the first frame the renderer drew | 5 cold loads, each in a fresh browser context without the service worker; median |
| Large drawing | open a generated 20 MB DXF (about 230k entities): to the engine's answer, to the first frame showing it (drawn piece by piece), to the frame that completes it, the longest worker frame task until then, and until it is settled (neither thread busy for 1.5 s: the crash-recovery snapshot and index builds that follow the first frame) | 3 opens in fresh pages; median. The handoff from the main thread to the worker is printed with it |
| Frames | on the settled 20 MB drawing: worker frame time (95th percentile) while wheel-zooming in and out and while panning with the middle button; the longest worker task during each (input waits that long); the share of pan moves that got a frame of their own; the longest main-thread animation frame of 50 ms or more while panning | input paced at one event per displayed page frame (the driver's pace, about 30 per second, so frames per second would measure the driver) |
| Commands | LINE on the 20 MB drawing (Enter of a point to the frame that shows the segment); a layer with 3 objects turned off and on with -LAYER (Enter of the name to the frame); ERASE of 10k entities; UNDO of it | median of 7 segments / 3 runs |
| Interface | colour picker open (click on a layer swatch to painted); Layer Properties Manager first open and later opens | in-page timing, click to the second painted frame after the dialog is in the document with its content |
| Memory | main-thread JS heap (after a forced GC) and engine wasm linear memory, idle and with the 20 MB drawing open | DevTools protocol `Performance.getMetrics`; the engine's own `heapBytes` |
| Engine hot paths | read a ~20 MB DXF written by BidCad; display list of 100k entities at zoom extents; 100 object snap queries on 100k entities; the renderer's frames for an open, a LINE segment and a layer change on 100k entities (`bench.scene_*`) | criterion (`crates/engine/benches/hot_paths.rs`, `crates/render-gpu/benches/scene.rs` on one thread), native release build |

The 10k- and 230k-entity drawings are generated on the fly by [`perf/gen-dxf.ts`](../perf/gen-dxf.ts) from a
fixed seed (same seed and size, byte-identical file): lines, circles, arcs, polylines with bulges, text and
block references over eight layers, at constant density. Nothing large is committed. To write one to disk:
`node perf/gen-dxf.ts --out <file> [--mb 20 | --entities 10000] [--seed n]`.

## How the browser measurements work

The Playwright specs in [`e2e/perf/`](../e2e/perf) run against the production build served by the preview
server, with their own config (`e2e/perf/perf.config.ts`, port 47318 by default) so the gate's E2E run never
sees them. A probe (`e2e/perf/probe.ts`) only observes; nothing in the app changes:

- In the page (init script): canvas-host attribute changes (engine ready, revision, entity count), key
  presses, file-input changes, every message from the engine worker, and long animation frames with the
  scripts that caused them.
- In the engine worker (prepended to the worker module through a route): every task the worker runs
  (animation frame, timer, message) is wrapped; the first WebGL draw/clear or WebGPU submit inside a task
  opens a "drawn frame" record from the task's start to its end. Requests (method, id) and the worker's
  replies are stamped too, so a step is timed from the user's input to the worker starting it, to its
  answer, and to the end of the first frame drawn once the answer was ready.

Both sides stamp `performance.timeOrigin + performance.now()`, so page and worker times compare directly.

The renderer runs on the machine's GPU (Chromium flags `--use-angle=vulkan --enable-features=Vulkan
--ignore-gpu-blocklist`; the first-frame metric prints the adapter in use). Headless Chromium otherwise
rasterises in software, which turns each frame of a large drawing into seconds of CPU work and measures
the emulator instead of BidCad. `BIDCAD_PERF_GPU=software` keeps the software path for machines without a
usable GPU; baselines from such a run are not comparable.

Unit tests keep only **structural** guards (element counts, DOM mutations per action, render counts), never
wall-clock budgets: the colour picker's former "mount < 40 ms" unit assertion is `ui.colorPicker.open.ms`
here, measured on the production build.

## Running it

```bash
bash scripts/perf.sh                 # release engine + web build, sizes, then timings on a quiet machine
bash scripts/perf.sh --sizes-only    # the deterministic size budgets only (what the gate runs)
bash scripts/perf.sh --no-build      # reuse apps/web/dist and the engine wasm already built
bash scripts/perf.sh --record        # store the measured values as the new baselines
```

Other options: `--no-e2e`, `--no-bench`, `--wait <minutes>` (default 20), `--keep` (keep the scratch
directory). Environment: `CARGO_TARGET_DIR` (default `~/.cache/bidcad/targets/perf`),
`BIDCAD_PREVIEW_PORT` (default 47318), `BIDCAD_PERF_RUNS` (fewer repetitions for a quick diagnostic run;
never for baselines), `BIDCAD_PERF_GPU=software`.

Steps: (1) `cargo xtask wasm` (release engine) and `pnpm --filter web build`, at the lowest CPU/IO priority;
(2) `node perf/sizes.ts` — hard PASS/FAIL; (3) build the criterion benchmarks; (4) wait, bounded, for the
one-minute load average to fall below `maxLoad` (4); (5) the Playwright specs, then (waiting for quiet
again) the benchmarks, at normal priority; (6) `node perf/compare.ts` judges every timing and memory
metric. Each metric prints `PASS`, `FAIL` or `SKIP-LOADED` (the machine was busy: neither a pass nor a
failure) with its value, budget, baseline and the load it was measured at. Exit code 1 means a budget
failed. Scratch files go to `~/.cache/bidcad/work/perf-<pid>` and are deleted at the end.

The load rule has two limits. A run only **starts** its timings below `maxLoad` (4). Each measurement then
records the load average when it began and is judged only below `maxLoadDuring` (8): the suite's own
browser (GPU, renderer and worker processes) and preview server add 2-3 to the one-minute average while it
measures, so a single limit of 4 would skip almost every measurement, while a machine that becomes busy
in the middle of a run still yields `SKIP-LOADED` rather than a false failure. Memory metrics do not
depend on the load and are always judged.

Sizes of a development engine (test hooks, no wasm-opt) mean nothing: `perf/sizes.ts` detects it and prints
`SKIP-DEV` for the wasm rows instead of judging them.

## Budgets and how to change them

- `budget` is the regression limit: a ceiling (or a floor for `direction: "min"`, the share of pan moves drawn).
  Sizes have no tolerance; timings have 25 % (`tolerance`) on top of the budget because a shared machine is
  noisy even below the load limit; memory 10 %.
- Timing budgets sit above the baseline with headroom; where the baseline misses the plan goal, `target`
  keeps the goal visible and the gap is a follow-up, not a reason to loosen the budget.
- A budget is never raised in the change that exceeds it. Raising one needs the orchestrator's approval and
  a reason in the commit (and an ADR when it is a design trade-off).
- Baselines are recorded with `--record` from a run that started on a quiet machine (load below 4); the
  load at each measurement (which includes the suite's own processes) is stored next to each value. Record again after a deliberate improvement so the next regression is caught early.

## Gate

The size budgets are deterministic, so the gate checks them as a hard step right after the web build
(`node perf/sizes.ts --quiet`, exit 1 on any size over budget). For the wasm rows to be judged the build
must contain the release engine (`cargo xtask wasm`); with the development engine they print `SKIP-DEV`.
Timings are never part of the gate: they need a quiet machine and run in `scripts/perf.sh`.

## Baseline

Recorded on 2026-11-04 on the reference machine (8 cores, 16 GB RAM, AMD Radeon RX 560 through WebGPU on
Vulkan, Chromium headless shell 1248), production build with the release engine, from a run that started
at load 3.96; the load column is the one-minute load average when each measurement began. Sizes in KB and MB
are 1024 and 1024² bytes. Every metric passed its budget.

| Metric | Baseline | Budget | Goal | Load |
|---|---:|---:|---:|---:|
| `size.wasm.raw` | 12.12 MB | ≤ 13.00 MB |  | n/a |
| `size.wasm.gzip` | 4.76 MB | ≤ 5.00 MB |  | n/a |
| `size.wasm.brotli` | 3.29 MB | ≤ 3.50 MB |  | n/a |
| `size.js.initial.raw` | 829.3 KB | ≤ 870.0 KB |  | n/a |
| `size.js.initial.gzip` | 265.9 KB | ≤ 280.0 KB |  | n/a |
| `size.js.entry.gzip` | 179.4 KB | ≤ 190.0 KB |  | n/a |
| `size.js.worker.gzip` | 16.8 KB | ≤ 20.0 KB |  | n/a |
| `size.js.lazy.max.gzip` | 17.2 KB | ≤ 20.0 KB |  | n/a |
| `size.js.total.gzip` | 409.5 KB | ≤ 440.0 KB |  | n/a |
| `size.css.gzip` | 10.1 KB | ≤ 12.0 KB |  | n/a |
| `startup.interactive.ms` | 378.1 ms | ≤ 600 ms |  | 3.88 |
| `startup.firstFrame.ms` | 448.2 ms | ≤ 700 ms |  | 3.88 |
| `open.large.reply.ms` | 1569 ms | ≤ 2400 ms | 3000 ms | 3.97 |
| `open.large.frame.ms` | 2115 ms | ≤ 3200 ms | 3000 ms | 3.97 |
| `open.large.settled.ms` | 2115 ms | ≤ 3200 ms | 3000 ms | 3.97 |
| `zoom.frame.p95.ms` | 0.6 ms | ≤ 16 ms | 16 ms | 3.28 |
| `pan.frame.p95.ms` | 0.9 ms | ≤ 16 ms | 16 ms | 3.28 |
| `pan.framesPerMove` | 1.00 | ≥ 0.80 | 1.00 | 3.28 |
| `pan.mainThread.longFrame.ms` | 0 ms | ≤ 0 ms | 8 ms | 3.28 |
| `zoom.worker.longestTask.ms` | 0 ms | ≤ 50 ms | 16 ms | 3.28 |
| `pan.worker.longestTask.ms` | 0 ms | ≤ 50 ms | 16 ms | 3.28 |
| `zoom.rest.longestTask.ms` | 594.3 ms | ≤ 900 ms | 16 ms | 3.28 |
| `cmd.line.frame.ms` | 475.4 ms | ≤ 720 ms | 16 ms | 3.28 |
| `cmd.erase10k.frame.ms` | 193.8 ms | ≤ 300 ms |  | 3.01 |
| `cmd.undo10k.frame.ms` | 46.6 ms | ≤ 75 ms |  | 3.01 |
| `ui.colorPicker.open.ms` | 27.4 ms | ≤ 40 ms |  | 3.88 |
| `ui.layerManager.first.ms` | 67.1 ms | ≤ 120 ms |  | 3.88 |
| `ui.layerManager.open.ms` | 47.8 ms | ≤ 80 ms |  | 3.88 |
| `bench.dxf_read_large.ms` | 635.9 ms | ≤ 950 ms |  | 3.81 |
| `bench.render_build_100k.ms` | 47.1 ms | ≤ 75 ms |  | 3.81 |
| `bench.osnap_100k_x100.ms` | 2.6 ms | ≤ 4.5 ms |  | 3.81 |
| `memory.jsHeap.idle.bytes` | 6.64 MB | ≤ 10.00 MB |  | 3.88 |
| `memory.wasm.idle.bytes` | 3.88 MB | ≤ 6.00 MB |  | 3.88 |
| `memory.jsHeap.large.bytes` | 7.35 MB | ≤ 10.00 MB |  | 3.97 |
| `memory.wasm.large.bytes` | 576.63 MB | ≤ 640.00 MB |  | 3.97 |

Read with the goals: interaction on the settled drawing is far inside one frame (worker frames under 1 ms at
the 95th percentile, every pan move drawn, no long task, no long main-thread frame), the open of the 20 MB
drawing meets the 3 s goal on this machine with little margin, and the rows whose goal is 16 ms but whose
baseline is hundreds of milliseconds (`cmd.line.frame.ms`, `zoom.rest.longestTask.ms`) are the work left:
see the findings below.

## Display-list rebuilds

The drawing's display list is kept per entity-store chunk (`crates/render-gpu/src/drawing.rs`). The engine's
`EntityStore` holds entities in copy-on-write chunks of up to 1024: an edit gives the chunks it touched a new
identity and leaves the others shared with the drawing the renderer holds, so

- **an edit** re-tessellates only the parts of the chunks it changed, at once (an edit is never drawn late),
  when nothing else a tessellation reads changed (`bidcad_render::same_context`: tables, styles, blocks, header
  variables other than a command's input memory, hidden objects, the fonts);
- **a layer change** (colour, linetype, lineweight, on/off, freeze, transparency, plot style; or a new layer
  named like objects that were on a missing one) re-tessellates only the chunks whose objects draw on that
  layer, directly, through an attribute, or through a block reference, a dimension block or a multileader
  block at any depth (`bidcad_render::context_change` tells it apart from other changes, `layer_deps` lists
  what a chunk reads, found on first need and kept with its part). Up to `SYNC_LAYER_PARTS` (16) chunks are
  rebuilt at once like an edit; more are rebuilt progressively (below) and the other chunks kept. Locking a
  layer, its description or its plot flag rebuild nothing;
- **the first list after an open, and after a change every part reads** (a block redefinition, a style, a
  header variable, a new font, LWDISPLAY, TRANSPARENCYDISPLAY, another space) is built **progressively**: in
  slices of `OPEN_SLICE_MS` (40 ms) per frame, each stopping before a step its recent cost says would not fit,
  every piece drawn as soon as it is meshed, the pieces with the most objects in view (a cheap sample of 16
  objects per chunk) and those with nothing on screen first. For a change to the drawing on screen the old
  pieces stay drawn until each is replaced (same vertex origin, same chunks), so nothing goes blank. Edits
  meanwhile are followed (unchanged chunks keep their parts, changed ones are built first); a change beyond
  layers starts over. A part built out of drawing order counts the block expansions before it once all are
  built and is rebuilt in the rare case the shared budget (`MAX_BLOCK_EXPANSION`) ran out differently;
- **a rebuild only the view asks for** (a new zoom band, the view leaving the built area, a vertex origin too
  far from the view) starts once the view has rested 120 ms and works within `SLICE_MS` (12 ms) per frame: a part
  is built 64 objects at a time and a piece meshed a part at a time, so no step is long; the old list stays on
  screen, moved and scaled by the uniform, until the new one is complete. An edit meanwhile updates the old list
  at once and the background build keeps every part of an unchanged chunk. Zooming back cancels it. When only the
  built area moved (a pan), the parts that do not depend on it (`DisplayList::windowed`) are kept as they are.

Parts are grouped into **pieces** (runs of about four chunks, boundaries chosen by the chunks' identities so
an edit moves only the boundaries next to it); a piece is one mesh and one set of GPU buffers. The drawing
layer draws its pieces in order with their wipeout breaks merged, which is exactly the mesh of the whole list
(tests compare the bytes); the 2D canvas fallback merges the pieces' draw-order groups the same way.
Highlights are built from the parts holding the selected handles (same bytes as from one list). The vertex
origin of a list is kept across edits (an edit that grows the drawing no longer re-meshes everything) and
replaced by a background rebuild once the view is more than 256 view heights away from it (at once beyond
4096).

**The working layout viewport** (model space seen through a viewport after MSPACE) is kept the same way: one
part per model-space chunk (`bidcad_render::ViewportBuild`, whose parts laid end to end are exactly
`viewport_content`), grouped in pieces drawn from the same piece store as the drawing (its own order, its
own vertex origin at the built area's centre). An edit seen through the viewport rebuilds the chunks it
changed, a layer change the chunks drawing on that layer; a change of the viewport object itself (other than
its view: frozen layers, colour overrides, size, clip) or of anything every part reads rebuilds all of it, as
does a zoom inside the viewport once it rests (as before).

Measured with `crates/render-gpu/benches/scene.rs` (criterion, native release build, one thread as in the
worker: `RAYON_NUM_THREADS=1`), 100k mixed entities at zoom extents on a 1600x900 canvas, the earlier
renderer measured with the same file:

| Frame | Before | After | Load (1 min) |
|---|---:|---:|---:|
| First frame after an open (build and mesh everything) | 232.6 ms | 195.1 ms | 3.6 / 1.7 |
| One LINE segment: the frame after `execute` | 225.9 ms | 2.5 ms | 3.6 / 1.7 |
| Longest frame after a zoom band change once the view rests (the worker's longest task) | 218.9 ms | 9.8 ms | 3.6 / 1.7 |
| Rest to the new list on screen | 213 ms (one frame) | 189 ms (about 22 frames) | 3.6 / 1.7 |

Per-layer invalidation, the progressive first list and the viewport parts (Q.19 follow-ups), measured with the
same bench file (now `scene_open_100k`, `scene_edit_line_100k`, `scene_layer_toggle_100k`: 200 of the 100k
entities on their own layer, drawn one after another) on the renderer before and after, alternated. The
machine was loaded by other builds (one-minute load 8.5-9.5, both runs at `nice 19`), so these are
comparisons, not baselines; `scripts/perf.sh` records the `bench.scene_*` rows on a quiet machine:

| Frame | Before | After | Load (1 min) |
|---|---:|---:|---:|
| Open to the whole drawing on screen (`scene_open_100k`, criterion mean of 3 alternated runs) | 220 / 236 / 270 ms, 1 frame | 239 / 253 / 264 ms, 5-8 frames | 8.5-9.5 |
| Longest frame of the open (the worker's longest task) | 200-305 ms | 39.6-40.1 ms | 8.5-9.5 |
| First frame of the open ends | 200-305 ms (the whole drawing) | 37.7-39.6 ms (the pieces most in view) | 8.5-9.5 |
| A layer with 200 objects changes colour (`scene_layer_toggle_100k`) | 252.3 ms | 9.3 ms | 9.4 |
| One LINE segment (`scene_edit_line_100k`) | 4.4 ms | 4.8 ms | 9.4 |

The open's total stays within the noise of the one-frame build (the work is the same; the slices add a few
per-frame checks); the longest worker task drops from the whole build to one slice.

In the browser (`e2e/perf/drawing.perf.ts`, release engine, WebGPU, the 20 MB / 230k-entity drawing, median of
3 opens per run, 2026-11-05; the machine was busy with other agents, so these compare two builds of the same
tree measured minutes apart, not baselines):

| Metric | Before (load 6.2) | After (load 7.0) | After, earlier run (load 4.7) |
|---|---:|---:|---:|
| `open.large.reply.ms` (the engine's answer; unchanged code) | 2081 ms | 2107 ms | 1837 ms |
| `open.large.frame.ms` (first frame showing the drawing) | 2789 ms | **2153 ms** | **1876 ms** |
| `open.large.complete.ms` (the whole drawing on screen) | 2789 ms | 2786 ms | 2445 ms |
| Reply to complete | 708 ms | 679 ms | 608 ms |
| `open.large.longestTask.ms` (longest worker frame task until complete) | 721 ms | **43 ms** | **45 ms** |
| `layer.toggle.frame.ms` (-LAYER OFF/ON of a layer with 3 objects; reply 1.4-1.6 ms) | 650 ms | **7.1 ms** | 24.5 ms |
| `cmd.line.frame.ms` | 6.9 ms | 7.4 ms | 4.4 ms |
| `memory.wasm.large.bytes` | 576.6 MB | 576.6 MB | 576.8 MB |

The first pixels arrive about 40 ms after the engine's answer instead of 700 ms later, the worker never runs a
frame task over 50 ms while the drawing comes in (15 slices of about 40 ms), and the drawing is complete at
the same moment as before. The engine wasm grows by about 50 KB raw / 20 KB gzip (12.68 MB / 4.96 MB gzip
against budgets of 13.00 / 5.00 MB).

Memory: each part's arrays are trimmed to size once built (one large list kept up to half its size as
growth slack), every part keeps its chunk's handles (8 bytes per entity), and the handle-to-chunk index the
highlights use (about 16 bytes per entity, built on the first highlight and then updated per changed chunk)
replaces the per-list primitive index that was rebuilt after every edit. While a background rebuild runs the
old and new lists coexist, as they did for the moment of a synchronous rebuild.

In the browser (`scripts/perf.sh`, release engine, WebGPU, 20 MB / 230k-entity drawing, 2026-11-05, run
started at load 3.50, measurements at 3.67-3.77): `cmd.line.frame.ms` went from 475.4 ms to **5.9 ms** and
`zoom.rest.longestTask.ms` from 594.3 ms to **0 ms** (no worker task of 20 ms or more once the view rests);
both are recorded as the new baselines. In the same run the open stayed within noise of its baseline
(`open.large.frame.ms` 2301 ms against 2115 ms, with the engine's own reply, which this change does not touch,
up by a similar 10 %: 1722 ms against 1569 ms), pan and zoom frames stayed under 1 ms at the 95th percentile,
and `memory.wasm.large.bytes` was unchanged (576.63 MB).

## Exports (export worker)

DXF, SVG, PDF and PNG exports in the browser (`exportDrawing` in `packages/engine-client/src/export.ts`,
the Export dialog, EXPORT / PLOT / PREVIEW) are made in a second worker so a large export never blocks
editing:

1. The editing engine writes the drawings as DXF (`doc.snapshot`). This is the **only step on the editing
   worker**; its cost is a DXF write of the drawing (no rendering).
2. The snapshot buffer is **moved** (transferred) to the export worker; the export worker gets a view of the
   active drawing's part of it, so the bytes are never copied on the way.
3. The export worker reads the snapshot into its own engine session and runs the engine's own commands
   (`exportpdf`, `plot` with `output: png | svg`; DXF written at the version asked for). The file comes back as a
   transferred buffer and becomes a `Blob`.
4. Cancel terminates the export worker (the work stops at once). After 30 s without an export the worker is
   closed too, so a large drawing's wasm memory (its high-water mark: wasm memory never shrinks) goes back to the
   system instead of staying next to the editing engine's.

**Same module, not an `-Oz` build.** The export worker is the engine worker module started with
`init { role: "export" }`: the same script chunk and the same wasm file. A separate size-optimised (`-Oz`) module
was considered and not built: an export needs the engine (its `plot`/`exportpdf` commands, so a file made in the
browser is the file MCP, the CLI and `cmd.execute` make), the file formats and the CPU renderer, which is nearly
the whole module; only the GPU renderer could be left out, and that needs feature gates through the renderer
and facade modules. A second module would be **an additional download** of several megabytes on the first export
and a second wasm build in every gate, and `-Oz` code runs slower than the `-O3` engine on exactly the large
plots the worker exists for. Reusing the module costs nothing to download (the browser has it cached), adds a
few hundred bytes to the worker chunk (the export message loop, `size.js.worker.gzip`) and no wasm
(`size.wasm.*`); the export worker's compile is served by the browser's compiled-code cache after the first
start. The rest of the JavaScript: the Export dialog is its own lazy chunk (4.3 KB gzip) and the exporter's
client side about 2.5 KB gzip in the engine client's chunk. Loading the exporter lazily was tried and costs more
in total (the modules it shares with the engine client become a chunk of their own). With it,
`size.js.total.gzip` measured 439.9 KB of its 440 KB budget on the gate's development-engine build when it
was added; [JavaScript size](#javascript-size) took it back to 375 KB.

Measured on the 20 MB drawing of `perf/gen-dxf.ts` (230k entities) with the development engine through the
e2e spec `e2e/specs/export.spec.ts` (`a large drawing stays editable…`):

| Step (2026-11-05, development engine) | Value | Load (1 / 5 / 15 min) | Verdict |
|---|---:|---:|---|
| Export pressed to the snapshot in the export worker (editing worker writes the DXF, export worker starts) | 3454 ms | 8.27 / 6.78 / 5.87 | SKIP-LOADED |
| LINE typed while the PDF is being made: typing to the segment committed | 5409 ms | 8.27 / 6.78 / 5.87 | SKIP-LOADED |
| Export pressed to the PDF downloaded | 18893 ms | 8.27 / 6.78 / 5.87 | SKIP-LOADED |

The LINE committed before the PDF was ready in every run (the spec asserts it), so editing is not blocked by
the export; the absolute numbers come from the unoptimised development engine on a machine loaded by another
build and are not a baseline. Record them with the release engine on a quiet machine (load5 below 4).

Not yet in `perf/budgets.json`: timing budgets need a producer in the performance suite (`e2e/perf/`), which
belongs to the performance engineer. The metrics to add there are `export.large.snapshot.ms` (Export pressed to
the snapshot in the export worker: the time the editing worker is busy), `export.large.pdf.ms` (Export pressed
to the PDF downloaded) and `export.large.line.ms` (a LINE typed while the export runs: Enter to the segment
committed); none of them may change `cmd.line.frame.ms`.

## Exports of the 3D

Measured with the furnished garden house (GLB 11.0 MB, Blender package 11.3 MB and its script, OBJ 81.4 MB in 56
files), release engine in chromium. The machine was loaded (load 13 to 18), so the seconds the engine's thread
computed count and not those on the clock. Three runs each, before and after in turns, mean (lowest to highest):

| Export (2026-12-24) | Before | After |
|---|---:|---:|
| GLB | 9.0 s (8.8 to 9.3) | 5.9 s (5.2 to 6.4) |
| Blender package | 8.3 s (7.9 to 8.7) | 5.7 s (4.7 to 6.3) |
| OBJ | 9.0 s (8.6 to 9.6) | 6.9 s (5.7 to 7.6) |

The command line tool's GLB on one core: 5.5 s of processor before, 4.5 s after (three runs in turns).

Every byte of the GLB and OBJ files is the same as before. The time goes to the images of the patterns first,
then to packing them as JPEG and PNG, then to the scene and the lighter meshes. What made the difference:

- `bidcad-scene` is compiled for size in the browser, `bidcad-io` for speed. Code marked `#[inline]` takes the
  level of the crate that calls it, so `bake_pattern` lives in `bidcad-io`.
- An image of few colours was packed as PNG and as JPEG to keep the smaller one. A sample of its rows now says
  when the PNG would be far larger, and it is not made then. In this house every image kept its format.
- JPEG transforms whole columns at a time; numbers of OBJ files are written without the general formatter.

## JavaScript size

Measured on the gate's build (`pnpm --filter web build` with the development engine's glue; sizes in KB are
1024 bytes, gzip -9), same machine and inputs before and after. The deterministic rows of `perf/sizes.ts`:

| Row | Before (Q.19-7 start) | After | Budget now |
|---|---:|---:|---:|
| `size.js.initial.gzip` (entry + modulepreloads) | 278.7 KB | 232.9 KB | ≤ 247.1 KB |
| `size.js.initial.raw` | 865.8 KB | 729.6 KB | ≤ 773.4 KB |
| `size.js.entry.gzip` | 188.6 KB | 143.1 KB | ≤ 151.4 KB |
| `size.js.total.gzip` | 440.0 KB | 375.3 KB | ≤ 400.4 KB |
| `size.js.lazy.max.gzip` (largest dialog) | 17.1 KB (DimStyleDialog) | 16.0 KB (the Spanish catalog; DimStyleDialog is 5.6 KB) | ≤ 20.0 KB |
| `size.js.route.gzip` (new: router and query chunk) | in the entry | 32.5 KB | ≤ 34.7 KB |
| `size.js.worker.gzip`, `size.css.gzip` | 19.0 KB, 10.7 KB | unchanged | unchanged |

Cold start (`e2e/perf/startup.perf.ts`, production build, 5 cold loads per run, run twice per build, the two
builds alternating; the machine was loaded at 6.6 to 8.5, so this is a comparison, not a baseline):
`startup.interactive.ms` median 415 / 487 ms before and 435 / 379 ms after; `startup.firstFrame.ms` 486 / 560
before and 522 / 433 after. No difference outside the noise of the load; less JavaScript to parse and run.

What moved:

1. **The router and the query client load only off the workbench page** (-31 KB initial gzip,
   `apps/web/src/app/Shell.tsx`). The standalone app has one real page; the router decided that before showing
   it, and the query client had no consumer yet. `main.tsx` now renders the workbench page directly for `/` and
   loads `App.tsx` (router, query client, 404 page, and the future project and account pages) as its own chunk
   for every other address. It stays in the total (the service worker precaches it, so the 404 page works
   offline) but out of the first download; it has its own budget (`size.js.route.gzip`) so that
   `size.js.lazy.max.gzip` keeps meaning "the largest dialog".
2. **The React Compiler does not run over code that is shown on demand** (-11 KB initial gzip, about -65 KB total;
   `apps/web/vite/compiler.ts`). The compiler wraps every component and hook in cache checks: with it off
   everywhere the same build is 85 KB gzip smaller in total (initial 218.8 KB, total 356.5 KB), and a form
   dialog compiles to two or three times its size (DimStyleDialog 17.5 KB, 5.8 KB without). It is kept for what
   re-renders while the user works (palettes, canvas host and overlays, command line, status bar, tabs, tool
   sets, shared controls) and skipped for every dialog, the onboarding tour, the start page, pop-up and
   right-click menus, the grip and selection-cycling menus, the in-place text editor, the colour picker and the
   engine's save and recovery prompts. The list is in one file with the reason for each entry; excluded code
   works as written, so a component that needs the compiler for correctness is a bug.
3. **The right-click menu's list is its own chunk** (-3.6 KB initial gzip,
   `packages/workbench/src/workbench/contextmenu/ContextMenuBody.tsx`): the entries of every place, their
   labels and actions load when the menu is first needed. A production build loads it in idle time once the
   engine is up and a secondary click starts the load at once, the same way the dialogs preload.

Evaluated and not done:

- **Small lazy hosts** for the save-as and close prompts, the recovery banner and the selection-cycling list:
  1 KB for four new chunks and four gates over the engine state. Reverted.
- **Dropping the router and query client** for the single page the app has would take another 32 KB from the
  total; kept because the project and account pages need them (stack decision), and they cost the first
  download nothing now.
- **Radix, floating-ui, TanStack Virtual, React DOM** (the bulk of the initial JavaScript) are used by the first
  screen; the build holds one copy of each, and the production bundle has no development-only code (`__bidcad`
  is absent, no React development build).
- **Icons**: the registry's icons are used by the first screen's menus and tool sets and are plain data of about
  12 KB gzip in all; there is no lazy seam in them.

Remaining ideas, by size: the exporter's client side in the engine client (2.5 KB, tried before and costs more
in total today), the pop-up part of the grip menu and the in-place text editor (they hold state of their own
and need a gate on engine state first), the menu labels (3.3 KB gzip of plain data in the entry).

### A tree-shaking ui-kit, a lazy colour picker and three initial files

Measured on the same build before and after (`main` at the Page Setup, Plot and Plot Style Table dialogs, which
had added about 16 KB of lazy JavaScript to the totals above; the first row is that build, not the table's):

| Row | Before | After |
|---|---:|---:|
| `size.js.initial.gzip` | 233.2 KB (4 files) | 221.8 KB (3 files) |
| `size.js.initial.raw` | 730.5 KB | 702.6 KB |
| `size.js.entry.gzip` | 143.5 KB | 107.2 KB (the other two files: `vendor` 114.2 KB and a 0.4 KB runtime) |
| `size.js.total.gzip` | 391.8 KB | 389.0 KB |

1. **`"sideEffects": ["**/*.css"]` in `packages/ui-kit/package.json`** lets the bundler drop what the first
   screen does not use from the barrel. Alone it made things worse: with no side-effect ordering to follow, the
   default chunking split the first screen into 14 files (232.5 KB, total +8 KB), the same trap as the first
   attempt (12 files).
2. **The chunking is stated, not left to the heuristic** (`build.rolldownOptions.output.codeSplitting` in
   `apps/web/vite.config.ts`): the third-party modules the first screen needs form one `vendor` file, the first
   screen's own code stays in the entry (`tags: ["$initial"]`; the lazy dialogs import from these two). The initial load is
   the entry, `vendor` and a 0.4 KB runtime: 3 files. One file for everything would be 226.0 KB but would make
   `size.js.entry.gzip` meaningless, and gzip does better on one file than on fourteen (-6.5 KB for the same code).
3. **The colour picker is its own chunk** (4.1 KB gzip, `packages/ui-kit/src/color/lazyPicker.ts`). The swatch
   is drawn at once; the picker loads on pointer-enter or focus of any swatch, and 1.5 s after the first swatch
   appeared in idle time, so a person opening one finds it loaded (the popover holds an empty frame of the
   picker's width for the moment it is not). The picker was smaller than estimated: 12 KB of "initial" was the
   whole 14-file split, not the picker.
4. **More code left to run without the React Compiler** (`apps/web/vite/compiler.ts`): the shared surfaces that
   open on demand (dialog, sheet, drawer, popover, combobox, radio group, select, overflow menu), the Blocks
   palette (the tab that is not shown at start) and its drop target, the Properties palette and the file tabs.
   They re-render on selection or document changes, a few times a second at most, never at pointer rate.
   That is -3.8 KB initial and -3.9 KB total together, and what takes the first screen under 222 KB.

## Engine wasm size

The release engine had grown to 13.30 MB raw / 4.96 MB gzip, 99 % of its 5.00 MB gzip budget (sizes here are
1024² bytes, measured as `perf/sizes.ts` measures them). It was then **11.86 MB raw / 4.70 MB gzip / 3.29 MB
brotli** (-6.5 % / -5.3 % / -4.0 %) with no slower step, and the budgets were set 5 % above that (12.45 / 4.94 /
3.45 MB).

### What the module is made of

Measured on the release module of 2026-11-05 (wasm-opt output without names; per-crate figures from the same
build's linker output, which keeps the function names):

- **Code is 92 %** (12.2 MB), data 7.5 % (1.0 MB: about 0.55 MB of text such as messages, keywords, names and
  shader snippets, 40 KB of it panic locations; the rest tables for code pages, fonts, Unicode and the shader
  compiler). There is no name or debug section to strip: `wasm-bindgen` drops them already. Nothing large is
  embedded (fonts and samples are fetched).
- **Code by crate**: the engine 4.1 MB (about 80 % of it the command implementations, spread over about 150
  commands; the largest family is under 0.25 MB), the standard library's generic code 2.0 MB (of which 0.48 MB
  are 89 copies of the stable sort, one per sorted element type and comparison), the document model 1.0 MB,
  the shader compiler (WGSL to GLSL for the WebGL2 fallback) 0.9 MB, file formats 0.8 MB, the WebGL2 path of
  the GPU library 0.8 MB, font reading and shaping 1.0 MB, JSON and serialisation 0.7 MB, the raster library
  0.3 MB.
- **Largest functions**: the DXF writer's table and object writer (158 KB, one function), the protocol request
  decoder (71 KB, instantiated in the facade), the DXF entity writer (62 KB) and reader (59 KB), the command
  registry (51 KB).
- Duplicated dependencies: only `miniz_oxide` (two versions, 38 KB together).

### After the 3D module (2026-12-22)

The 3D commands, their scene builder, the mesh kernel, the 3D file formats and the 3D view took the release
module from 11.86 to **16.38 MB raw / 6.42 MB gzip / 4.46 MB brotli**. It is now **14.27 MB raw / 5.72 MB gzip /
4.07 MB brotli**, still over the 4.94 MB gzip budget.

**What changed.** The code that runs with every move of the cursor (spatial index, picking, object snaps,
tracking, the outlines of 3D objects in the plan) is a crate of its own, `bidcad-pick`, at `opt-level = 3`; the
engine is the commands around it and is compiled for size (`z`). The engine re-exports what it had, so
`bidcad_engine::{snap, select, spatial}` are where they were. The lists that commands sort go through one
shared sort (`order.rs`) instead of about 60 copies. To make up for what the engine's own part of a move
loses by being compiled for size, three things that every move did without need are gone (a copy of all
settings, the prompt built twice, a list of document summaries that was thrown away), and each chunk of the
spatial index is a packed tree of boxes in groups of eight (`bidcad-pick`, `boxes.rs`) instead of an R-tree of
the library.

| Step (engine module, gzip) | MB | |
|---|---:|---|
| Before | 6.42 | |
| Engine at `z`, snapping still inside it | 5.71 | -11 % |
| Snapping in `bidcad-pick` at 3, shared sort | 5.70 | **taken** |
| + document model at `s` | 5.65 | no: opening a drawing and every edit run in it |
| + file formats, scene and mesh kernel at `s` | 5.58 | no: opening about 5 % slower, 2 % smaller |
| Root crate at `s` (the link-time pipeline at `s`) | 5.63 | no: 1.4 % for a pipeline that also covers the hot crates |
| JSON readers of the file formats by way of `serde_json::Value` | 5.71 | no gain |
| Without the WebGL2 path (`webgl` feature off) | 5.02 | not alone: see below |

wasm-opt with `-Oz` instead of `-O3` gives -0.1 %, `--merge-similar-functions` +0.2 %.

Speed against the module before, measured as in [How speed was judged](#how-speed-was-judged) but with user
and system CPU time of 9 rounds per step, first quartile, geometric mean of six runs (three in each loading
order). Above 1 is slower. Two copies of one module differed by up to 4 % (window selection 10 %) and single
runs by much more, on a machine under load, so differences of a few percent are not certain either way:

| Step | New / before | |
|---|---:|---|
| Open the 20 MB DXF | 1.01 | |
| Move with object snap, on the 20 MB drawing, zoomed in | 1.04 | slower in five of six runs, about 5 µs a move |
| The same zoomed out | 0.97 | |
| Move with no command running | 1.11 | slower in five of six runs, about 3 µs a move |
| Clicks of LINE | 0.95 | |
| Picking | 0.95 | |
| Window selection | 0.93 | |
| Move preview of a selection | 1.00 | |
| Erase everything in a 10,000-entity drawing | 1.03 | |
| A house of 3D objects and its plan drawing | 0.95 | |
| Move with object snap over that house | 1.02 | |

A move takes well under a millisecond in both. Turning the 3D view was not timed: its code did not change and
keeps its settings.

**What the rest is made of.** gzip that goes away when a part is left out (of 5.2 MB of code, 0.54 MB of data;
parts share patterns, so they do not add up exactly): 3D commands, scene, mesh kernel and 3D files 1.08 MB; the
other commands 1.00 MB; GPU library 0.32 MB and shader compiler 0.24 MB; font reading and shaping 0.39 MB; JSON
readers and writers 0.38 MB; document model 0.24 MB; writers of DXF, PDF and SVG 0.12 MB and the raster
library 0.16 MB. The text that is read on request (guide, examples and parameter help of the 3D documents) is
under 0.03 MB: fetching it apart is not worth a request. Of the data, about 0.11 MB are the tables of the
East Asian code pages, which hardly compress.

**What would reach the budget.** No optimisation setting does; two splits do, each without changing CAD code:

1. **A module without WebGL2 for browsers with WebGPU** (5.02 MB, -0.69 MB): the same source built twice, the
   worker picks one after `requestAdapter`. The WebGL2 path of the GPU library and the shader compiler are
   only for the fallback. Costs a second engine build in the release and a fallback test.
2. **The 3D code in a second module, loaded after start** (about -1.1 MB): the same memory, split by function
   after linking (`wasm-split` of Binaryen, with a list of what the start, opening, drawing and selecting
   call), so the source stays one. The first 3D command waits for it if it has not arrived.

### The furnished house in 3D, without a frozen panel (December 2026)

A furnished house (219 3D objects, about 550,000 triangles) took one long worker task to become a scene, and
one more for every image. Now everything is made in slices of about 28 ms between two frames, the building
first, and the view shows what is ready (`crates/wasm/src/scene3d.rs`).

Measured on the real page with the graphics card, from the click on "Create 3D model"; the versions took turns,
five runs each, median (lowest to highest), on a machine that other builds kept busy (load 8 to 12 on 8
cores). "Parts" is the version between the two, which evaluated the scene in parts of about 120 ms.

| ms | One task | Parts | Slices |
|---|---|---|---|
| Dialog closes | 8022 (7626–10722) | 111 (72–239) | 213 (85–314) |
| First picture of the house | 6986 (5393–7588) | 278 (163–367) | 479 (190–699) |
| Everything stands, plants too | 7403 (5528–7820) | 5508 (3900–7971) | 2203 (1542–2629) |
| Textures: nothing would be missed | 15214 (11761–16404) | 12389 (9792–16068) | 3515 (2543–4136) |
| Last texture at 512 pixels | 15214 (11761–16404) | 12400 (9808–16076) | 6556 (4742–7741) |
| Longest worker task | 3869 (3057–4370) | 450 (311–632) | 71 (60–74) |
| Frames over 50 ms | 4 | 21 | 5 |
| Vertex and index data uploaded, MB | 70 | 143 | 71 |

A saved drawing with these objects, from the click on "3D view": first picture 4047 → 414, everything stands
4301 → 2121, longest task 3619 → 66. The final pictures of "Parts" and "Slices" are the same in 3D, pixel for
pixel, and in 2D within 1 of 255. Opening the plan in 2D costs the worker the same. The module is 28 KB (0.5 %)
larger compressed than "Parts".

**What changed, by what it gave**

- **Lengths of vectors** (`bidcad-geom`, `len`): the root of the sum of squares while the squares are safe
  numbers, `hypot` only outside. `hypot` in wasm is a function of a hundred instructions and was a third of
  the scene build. Results differ in the last digit at most.
- **Normals and texture coordinates** (`bidcad-mesh`, `shade`): edges are put in order by their first point
  (a counting sort and short sorts) instead of one sort over all; vertices of a fan are a chain in one array
  instead of a list each. Same output.
- **`bidcad_scene::Steps`**: the scene one object at a time and large objects one part at a time. Walls,
  floors and roofs come first, then furniture by its size on screen, plants last; furniture that waits is a
  plain box. Finished meshes stay the same `Arc` with the same material numbers from one partial scene to the
  next, so a mesh is uploaded once (with "Parts" they were uploaded twice). After an edit only the
  definitions that changed are evaluated, and a build that takes less than 400 ms never shows parts.
- **Pattern images** (`bidcad_scene::pattern::Baking`): made in rows, so that no image holds up a frame; noise
  keeps the numbers of its lattice, and the sRGB curve is a table that gives the same bytes. Every pattern
  first gets 128 pixels, then 256, or 512 where it shows large, the largest on screen first; in the end, with
  nothing else to do, all in view get the 512 they always had. They are kept by content for the session.
- **Plan symbols** of 3D objects: outlines first, the symbols in slices after the frame (see "Plans with very
  many lines"); none while only the 3D view is shown.
- **Upload** of meshes: by size on screen, 12 ms or 24 MB a frame; the shadow map is renewed at most five
  times a second while meshes arrive.

**A frame must work before it shows.** Partial scenes are shown every 150 ms. When the browser gives frames
further apart than that, a rule of time alone would show again and again and never evaluate anything: that is
why `Run::due` also asks whether there is something new.

**What the page is told** is the state of this work: `Host3d::say` posts `Loading` with the objects that are
ready of all, then the meshes and images that would be missed. The images that only bring every pattern to 512
pixels in the end are not announced.

**Renders use the same scene.** `view3d.scene` takes what the view has (it finishes a build that is under way)
and needs no pattern images: the path tracer evaluates patterns itself. For the house that is about 0.2 s, all
of it writing the scene as bytes.

**What is left.** A build that something needs at once (a render, "Go inside") is finished in one task. With
WebGL2 the first frame in 3D takes about half a second while the driver compiles the shaders. Exports to other
3D programs still build the scene again and make all its images.

### The plan and the 3D view side by side (December 2026)

Both views share the canvas, the device, the scene and its meshes. Each half has a picture of its own that is
drawn again only when something in it changed; one more pass puts the two pictures on the canvas
(`crates/wasm/src/split.rs`, `crates/render-gpu`). An orbit therefore draws the 3D half and copies the plan,
and a pointer over the plan leaves the 3D half as it is.

Measured on the real page with the furnished house (219 3D objects), WebGPU on the graphics card, window of
1440 x 900, headless browser, machine load about 5 on 8 cores. The split was measured after the single view in
the same page.

| | 3D view alone | Side by side |
|---|---|---|
| Orbit, frames per second, three strokes | 60.1, 60.4, 49.1 | 59.7, 60.2, 60.6 |
| Orbit, worker time per frame, median of each stroke (ms) | 1.42, 1.41, 1.45 | 1.53, 1.44, 1.43 |
| A wall moved in the plan until it stands moved in 3D, median of six (ms) | 46 | 42, both halves in one frame |
| Entered again with the scene ready, until nothing is drawn any more, median of five (ms) | 36 | 182 |
| Pointer over the plan, worker time per frame, median (ms) | | 0.73 |

The browser holds the frame rate at 60 per second, so the worker time says more than the frames do; the time
the graphics card itself needs was not measured. Entering the split takes longer because both halves change
size and what each of them showed is brought into its half. The first entry makes the scene, which takes as
long as for the single view: seconds, spread over slices (see above).

Side by side and with nothing happening, nothing is drawn: 0 frames in 3 s after entering, after an orbit, after
the wheel in either half and with the pointer resting over either (a small drawing of four walls).

### Videos of the 3D view (December 2026)

Two films of the furnished house at 1920 x 1080 and 30 images a second, made in the browser of this machine
(WebGPU on a card with 2 GB, headless Chrome, whose H.264 encoder runs on the processor), while other builds
kept the 8 cores busy (load 15 to 20). Each row is one run: runs of the same film differ by about a third with
what else the machine does, so only the large steps mean something.

| | Images | Before (ms per image) | After (ms per image) |
|---|---|---|---|
| Film of the whole house, the sun stands still | 1065 | 78 | 50 |
| Flight through the house in 15 s, the sun moves | 450 | 89 | 52 |

All of it is counted, also the first image, which waits for pipelines, meshes and textures: 5 to 7 s of the time,
the same for a short video and a long one. After it an image of the flight takes 23 ms and one of the house 39 ms.
`VideoResult.spent` tells for every video where its time went.

- **The sky of a moving sun** cost most: 35 ms of processor time in every image of the flight. The colours of the
  sky are now worked out for every half degree of the sun's height and mixed between (`light::Skies`); the sun
  itself stays exact. Handing the 450 images to the card fell from 15.6 s to 1.3 s.
- **Depth first**: what is hidden behind something else is not shaded any more (`view3d/gpu.rs`).
- Images are drawn while up to four before them are still encoded, so drawing and encoding overlap already.
  Shadow maps and the map of roofs are drawn again only when their sun or their area changes.
- Reading the pictures back and giving them to two encoders that take turns was tried apart: 12.6 instead of 19.4 ms
  per image of encoding alone. It is not in use; it would double the memory for waiting images.

Shadows, contact shading, glow, depth of field, motion blur and living materials can each be left out
(`VideoOptions.parts`, `motionBlur`). In these runs that made no difference larger than that between two runs:
the encoder and the first image take most of the time. It counts on slower cards.

**Without a browser** (`crates/film`, `bidcad-cli 3d video`): the same film of the house, 1065 images, 35.5 s long, on
the same card and with the encoder on the processor. Whole command, drawing read and model made included; load 17 to 25:

| Quality | Size | Runs | Seconds |
|---|---|---|---|
| draft | 1280 x 720 | 1 | 17 |
| fast | 1920 x 1080 | 4 | 49, 54, 58, 69 |
| high | 1920 x 1080 | 4 | 27, 40, 50, 67 |

On a busy machine `fast` thus takes one and a half to two times as long as the film plays. What else the machine does
counts for more than the quality: every run used 71 to 74 s of processor time. `fast` was the slower one in all four
pairs although it draws less. In three of them it ran second, while the load was rising; the rest is not explained.

**Realistic videos** (path tracer on the same card, in the browser, `VideoOptions.samples` for each pixel). One run each at a
load of 18 to 21; milliseconds for an image, the middle one of 10 to 24:

| | Size | Before | Samples | After | Samples |
|---|---|---|---|---|---|
| Living room, camera moves | 1920 x 1080 | 6966 | 16 | 1024 | 2 |
| Garden at evening, camera moves | 1920 x 1080 | - | | 792 | 2 |
| Living room with lens and motion blur | 1280 x 720 | - | | 476 | 2 |
| Living room, camera stands still | 1280 x 720 | 3021 | 16 | 588 | 2 |
| City square at night, **reduced** | 1920 x 1080 | - | | 1312 | 2 |

- Images below 64 samples help each other (`shaders/swift.wgsl`), so 2 samples look calmer than 16 did: with a still
  camera a pixel changes by 0.31 to 0.39 of 255 from image to image on average, before by 1.6 falling to 0.61.
- The first image of a take has none before it to help. It is made eight times and the last is shown, 16 samples in all:
  4.4 s in place of 0.9 s in the living room at 1280 x 720, two runs each, one after the other; the images after it take
  464 ms, as before. The told time counts it for every take. An image for which a door or the sun moved is such a first
  one too.
- One sample takes 636 ms in the living room and is not offered: glass gets dark specks. Six samples take 2569 ms.
- The row above is a copy of the drawing without the people and cars more than 30 m from the camera; the whole square
  is below.
- An image of 128 samples with a traced lens takes 22 s at 1280 x 720. The card tells the page that it is at work, so
  such an image is finished.

### Large scenes on the card (December 2026)

The whole city square: 13,214,656 triangles when every copy of a person or car is counted, 13,887 objects. Above
2.7 million triangles (or what the card has room for, if that is less) a form that repeats is stored once with its own
tree, and a second tree holds the boxes of its copies (`accel.rs`, `shaders/copies.wgsl`). The square then takes 2,669,611
triangles, 310 MB on the card. Scenes that fit without it keep the kernels and buffers they had. RX 560 with 2 GB and
a processor of 4 cores, one after the other, load of 9 to 19; 960 x 540, 64 samples, seconds:

| | Card | Processor |
|---|---|---|
| First picture, with the scene opened | 54.1 | 203.4 |
| Each picture after that | 12.1 | 184.5 |
| An image of a video with 64 samples | 12.0 | - |
| An image of a video with 12 samples | 3.3 | - |

- Opening the square takes 41 s, and most of it is spent on finding out which lamps are seen from 61,740 places.
- A test draws the same scene with and without copies, turned, mirrored and pulled out of shape, with lamps, layers and
  pictures in them: on average the two are less than 0.5 % apart.
- A card says how large a buffer may be, not how much memory is left, and it grants more than it has: this one gave 10 GB. So
  there is an upper limit of 5 million stored triangles.

### Plans with very many lines (December 2026)

Four drawings, in Chrome with the release engine (`e2e/perf/plan.perf.ts`: open, pan, zoom from far to near and
back, hover, snap, one line, a window over everything, and the same beside the 3D view):

- **plan**: the plan of a city square, 4,423 objects;
- **square**: the same with its 3D model, 19,635 objects, some 12,000 of them in 3D;
- **new square**: the model with people, cars and street furniture as meshes, 13,897 objects;
- **lines**: a generated plan of 200,000 objects.

Before and after, the two builds one after the other for each drawing. The machine was very busy (one-minute load
20 to 33 on 8 cores; the same steps took a third of the time at a load of 13), so read these as comparisons and the
longest frames as an upper limit. Milliseconds unless it says seconds:

| | plan | square | new square | lines |
|---|---:|---:|---:|---:|
| Frame while panning, 95 % | 3.9 → 2.8 | 617 → **2.7** | 11 → 6.7 | 5.6 → 3.6 |
| Longest frame of that pan | 25 → 8 | 670 → **10** | 122 → 16 | 300 → 58 |
| Frame at rest after zooming in, 95 % | 89 → 55 | 82 → 47 | 519 → **93** | 60 → 26 |
| Longest one | 89 → 68 | 430 → 121 | 2,011 → **112** | 129 → 98 |
| Zoomed in, until all is exact | 0.5 s → 1.3 s | 13.8 s → **2.7 s** | 47.9 s → **3.1 s** | 7.3 s → 8.1 s |
| The same beside the 3D view | 0.3 s → 0.4 s | 21.7 s → **1.5 s** | - | - |
| Longest frame beside the 3D view | 47 → 24 | 721 → **62** | - | - |
| Cursor with object snap, 95 % | 3.6 → 1.6 | 4.1 → 3.7 | 30 → 23 | 3.8 → 11 |
| Engine memory | 22 MB | 418 MB | 2,381 MB | 465 MB |

("Before" of the new square is from a run two hours earlier: in the last one it did not come to rest in two minutes.
The pan in the square ran into outlines that were still being made. The longer rest of the plan and the lines is
smaller steps on a busy machine; the longer snap in the lines is not there without a browser: 1.1 and 1.4 ms.)

The same walk without a browser, one thread, shows the work itself: the first picture of the new square with all its
outlines took 52.6 s and 565 parts built, and takes 4.3 s and 24; a zoom step in it took 5 to 87 s, and takes 0.3 to
2.3 s, but 12 and 19 s in slices for the two steps that first show the people and cars; in the square 1.9 to 4.0 s and 43 to 94 parts, and now 0.4 to 0.8 s and 20. Snapping in the
new square went from 17.9 to 3.3 ms (95 %). In the lines a zoom step is the same work as before, in smaller steps.

What the pictures show at rest is the same to the pixel for the plan and the lines. In the two squares up to 580 of
the 530,000 pixels of the drawing differ faintly, where people and things of less than two pixels stand.

**Where the time went.** Not in moving: a pan only changes a uniform. All of it was spent once the view came to
rest. The outlines of 3D objects seen from above were remembered by number (2,000), and a site has 12,000: every
zoom step worked out all of them again, and every 300 ms all parts of the plan were built again in one frame to
show those that were ready. Then came whole parts and pieces as the smallest step of a rebuild, and the index for
picking, made when the cursor first moved over the drawing.

**What changed**

- **Outlines of 3D objects are remembered by size** (128 MB), and a mesh that the drawing holds anyway does not
  count. Equal objects share one outline wherever they stand and however they are turned in the plan.
- **Only what can be seen is worked out** (`bidcad_scene::Shows`): an object of two pixels is its rectangle, one
  outside the view its outline. A plot shows everything.
- **A piece is drawn again once**, when all of its outlines are ready, and nothing is worked out while the view
  moves.
- **Small steps**: 64 objects, or one part of a mesh, between two looks at the clock.
- **Less detail outside the view**: curves, dashes and texts in the margin around it are built four times coarser.
  What is in view is not touched.
- **A pan keeps the parts** that do not depend on the built area.
- **The index for picking** is made after the first picture, in slices (`bidcad_pick::spatial::Warming`).
- **Boxes of meshes** are found by address (`bidcad_scene::mesh_box`) and not in a list of 4,096, which a site with
  more meshes than that searched, and filled again, at every move of the cursor.

**What protects it**: tests that count work, not time. An outline is worked out once and each piece drawn once
(`symbols_of_3d_objects_are_made_once_and_drawn_once`, `a_site_with_thousands_of_its_own_objects_is_worked_out_once`,
`meshes_of_the_drawing_are_not_forgotten_for_their_size`, `every_large_mesh_is_measured_once`), nothing while the view
moves (`nothing_is_worked_out_while_the_view_moves`), only what shows (`symbols_are_only_worked_out_where_they_show`,
`what_is_outside_the_view_is_drawn_with_less_detail`), and a pan builds nothing again
(`a_pan_keeps_the_parts_that_do_not_depend_on_the_area`).

**What is left.** Reading the file is most of an opening (2 s for the square and 14 to 17 s for the new square, whose people and
cars are stored one by one). The first time an object comes into view at a size that shows, its outline is worked out
(about 3 ms for a person or a car): a new site is exact some seconds after it is on screen. Equal objects cost it once,
which helps when files store them once. In a plan of 200,000 objects every zoom step still builds the whole list
again, about a second of work in slices; keeping the lists of the last few zoom steps would save it. Selecting
everything there takes one frame of 0.2 to 0.3 s for the highlight, and as long again to tell the page and answer its
question about the properties.

To measure a drawing: `BIDCAD_PERF_DRAWING=/path/plan.dxf` (or `generated`) and, for the 3D view beside it,
`BIDCAD_PERF_SPLIT=1`; `BIDCAD_PERF_SHOTS=dir` keeps pictures. It has no budgets, and without a drawing it is skipped.

### The four viewing modes (December 2026)

Wireframe, Solid, Materials and Rendered (`view3d.mode`), with the furnished house, release modules, WebGPU on the
graphics card (RX 560), headless browser. "Before" is the 3D view without modes. The machine was never quiet: four
of its eight cores, the lowest priority and a load of 14 to 39 from other work. Frames per second and worker times
swing by half from one stroke to the next under such a load, so they only show the order of magnitude. The times of
the card come from its own clock (timestamps around every pass), which other work hardly moves.

| Time of the card for a frame of an orbit, window 1920 x 1080 (ms, 10th percentile / median) | Alone | Side by side, median |
|---|---|---|
| Before | 3.72 / 3.78 | 2.33 |
| Materials | 4.53 / 5.25 | 2.35 |
| Materials after the last saving in the shader (fewer reads of images and noise for the lawn) | 4.40 / 5.45 | not measured |

**Alone, Materials costs the card 18 % more than before (10th percentile), over the goal of 15 %.** All of it is in the
main pass (2.58 ms before, 3.48 then, 3.38 now), where most of the picture is lawn. Without asking what stands
under a roof the pass takes 3.05 ms, with the lawn a plain image 3.08 ms: those are the two places to save.

| Window 1440 x 900, three strokes | Alone, fps | Alone, worker ms (median) | Side by side, fps | Side by side, worker ms (median) |
|---|---|---|---|---|
| Before | 31, 37, 47 | 3.98, 3.70, 2.64 | 45, 49, 44 | 3.49, 2.44, 3.98 |
| Wireframe | 51, 52, 48 | 1.73, 1.44, 1.43 | 20, 43, 39 | 5.26, 4.05, 2.23 |
| Solid | 49, 43, 50 | 1.47, 1.52, 1.34 | 37, 40, 34 | 3.75, 5.17, 1.45 |
| Materials | 48, 56, 48 | 1.72, 1.55, 1.80 | 32, 26, 32 | 6.17, 4.60, 6.02 |
| Rendered, while turning | 39, 53, 41 | 2.81, 2.05, 3.94 | 44, 55, 50 | 2.26, 3.53, 4.09 |

The load was 14 for the single view and 18 to 20 side by side.

| Rendered, on the card | Alone (852 x 692) | Side by side |
|---|---|---|
| First picture after choosing the mode (the scene and the kernels go to the card) | 7.1 s | 8.7 s |
| First picture after turning the model | 0.38 s | 0.20 s |
| 64 samples after turning | 4.7 s | under 2.4 s |
| Finished (256 samples) after turning | 5.7 s | 2.4 s |
| Frames drawn in 2.5 s once finished | 0 | 0 |

### Living materials (December 2026)

A material can have up to six layers (stains, streaks of rain, moss, water and so on), worked out at every point by the
same formulas on the processor, on the card and in the 3D view (`crates/scene/src/layer.rs`, `layer.wgsl`). The goals: with
three layers a picture takes at most 15 % longer on the card and 25 % on the processor, the 3D view of the furnished
house stays at the speed of the screen, and a material without layers costs what it did.

**Whole pictures on the card** (RX 560, headless browser, 256 samples, noise removal off). With and without by turns; the
middle of the pairs, lowest and highest in brackets.

| | Without layers, s | Three layers, s | Longer | Goal 15 % |
|---|---:|---:|---:|---|
| Furnished house from the garden, 1280 x 720, layers on its nine materials (4 pairs, load 15 to 22) | 25.3 | 27.9 | 10 % (9 to 11) | met |
| Close-up of walls and balls, all with layers, 1600 x 900 (5 pairs, load 11 to 13) | 19.8 | 24.7 | 27 % (20 to 32) | **missed** |

**Close-ups on the processor**, a stage with one material in most of the picture, 300 x 225, 32 samples (`looks` of
`bidcad-raytrace`). Seconds of processor time, 6 pairs each, load 10 to 16. "Without" is the look with its layers taken off.

| Look | Layers | Without | With | Longer | Goal 25 % |
|---|---:|---:|---:|---:|---|
| `floor.oak.worn` | 3 | 10.4 | 12.2 | 19 % (11 to 24) | met |
| `earth.dry` | 3 | 7.4 | 9.7 | 33 % (21 to 42) | **missed** |
| `steel.rusty` | 4 | 7.7 | 10.2 | 33 % (31 to 38) | **missed** |
| `brick.mossy` | 4 | 9.5 | 12.5 | 37 % (26 to 39) | **missed** |
| `asphalt.puddles` | 3 | 7.1 | 11.7 | 70 % (61 to 75) | **missed** |

A picture of a whole house was not timed on the processor.

**Without layers** nothing was measured against the version before them. The kernels of a scene without living materials are
made without the code of the layers, the 3D view keeps its old program for plain materials, and the processor asks once
at each point whether there are any.

**The 3D view**, an orbit of the furnished house (1.09 million triangles) at 1920 x 1080, WebGPU, not held to the rate of
the screen. Time between frames in ms, three orbits each, load 17 to 24:

| | Without layers | Three layers on nine materials |
|---|---:|---:|
| Before | 10.5, 10.8, 12.4 | 25.3, 26.5, 28.6 |
| Depths first | 8.6, 9.0, 10.3 | 19.9, 21.4, 21.8 |

A screen of 60 Hz gives a frame 16.7 ms: the house as it is stays under it, **with layers on everything it does not** (about
47 frames per second). Without layers both versions draw the same, so that column shows what the machine alone
changes.

**What made it faster**

- **Depths first in the 3D view.** In a scene with living materials the solid objects are drawn once for their depths
  only; layers and light are then worked out for what is seen and not for the rooms behind the walls. The pictures are the
  same to the last pixel (house, glass, water and trees compared), and scenes without such materials do not do it.
- **Faster noise.** It was most of the work at a point near the camera. Nanoseconds for a point, before and after:
  `floor.oak.worn` 1697 and 1136, `earth.dry` 1954 and 1187, `steel.rusty` 2488 and 1179, `asphalt.puddles` 2253 and 1222,
  `brick.mossy` 3979 and 1812. From afar only the coarse part is worked out, 120 to 280 ns as before.

**What is left.** The first point a ray meets gets all of its layers for every sample, although the samples of a pixel
see nearly the same place: keeping them for some samples would save most of the rest. It is not tried.

### A city square in 3D (December 2026)

A square with its streets is what the furnished house is not: many small meshes, and many copies of a few detailed
ones. The first one (a 27 MB DXF) has 7,704 things in view; the new one, with a crowd of modelled people, 11,042. Release
modules, WebGPU on the graphics card (RX 560), headless browser, a scene of more than 1.5 million triangles.

| Counts, which no other work on the machine changes | Before | After |
|---|---:|---:|
| First square, triangles in a frame | 9,783,802 | 1,296,551 |
| New square, triangles in a frame | 12,730,800 | about 2,500,000 |
| New square, draw calls | 14,886 | about 2,590 |
| New square, DXF | 267.0 MB | 60.5 MB |
| New square, engine memory with the 60.5 MB file, before and after the last three points below | 768 MB | 338 MB |

`bidcad info` on the new square (median of 3, load 17 to 20): CPU 4.05 s to 1.18 s, memory 1,237 to 330 MB. "Before" is the
old file read by the new build.

The last three points below by themselves, the 60.5 MB file, two pairs one after the other. The machine was busy, and runs of
the same build differ by a factor of two and more:

| | Before | After | Before | After |
|---|---:|---:|---:|---:|
| Load when the 3D view was opened | 17 | 19 | 18 | 14 |
| File read, tab there (s) | 9.67 | 6.21 | 6.85 | 4.98 |
| Plan at rest (s) | 21.9 | 10.7 | 13.1 | 9.8 |
| Half of the objects on the screen (s) | 30.1 | 8.8 | 23.3 | 15.4 |
| 3D complete (s) | 113.8 | 14.4 | 49.9 | 36.7 |
| CPU until then, all processes (s) | 59.2 | 19.8 | 40.8 | 29.0 |
| Orbit, middle time between frames (ms) | 174 | 106 | 55 | 58 |
| Orbit, CPU for a frame, all processes (ms) | 167 | 90 | 81 | 110 |
| Orbit, frames in 4 s | 14 | 26 | 58 | 11 |

**What this shows, and what not.** Loading takes less CPU in both pairs. **An orbit is not shown to be faster**: one pair says
yes, the other no, although there is a sixth of the draw calls. The reading of the file is the same code in both columns, so its
row shows how much the machine alone changes. Goals: 3D complete in 15 s was reached in one run of two, the file read in 5 s in
one of two (4.98), and no picture later than 0.2 s in none (the longest gaps were 0.46 and 1.06 s). The last frame of the
second run after had 4.1 million triangles instead of 2.5; the reason is not known.

**What changed**

- **Fewer triangles for small things** (`view3d/detail.rs`), only in a large scene. A mesh gets up to five copies in which
  the corners in one cell of a grid are one, and the copy for a size on the screen has cells of a pixel. A copy is kept
  until its size has changed by a quarter, so nothing changes back and forth. The shadow map chooses by its own pixels.
- **What stands on a wall keeps its detail** (`detail::stands_free`). With copies of everything the ribs of a facade grew into
  a plate that hid the windows behind them, and the average difference of the picture was only 0.1 of 255. So pictures are
  compared by their worst square of 12 pixels: 68.6 for that defect.
- **Many meshes in few buffers** (`view3d/pages.rs`), pages of up to 8 MB. Edges are made for a style that shows them.
- **Shadows are drawn again only when a mesh they show has arrived**, and the programs of the card are made two in a frame.
- **Fewer partial pictures where one takes long** (`Making::picture_ms`).
- **People of every size are one figure** (`components::alike`): height, width and side are in the placement of the object.
- **The colours of a shape share its triangles** (`Shared` in `bidcad-scene`): a mesh in other materials has its own list of
  parts and nothing else. `SceneMesh::form` tells which meshes are the same shape; GLB writes it once.
- **Tables for objects and materials** (`view3d/table.rs`): a corner looks up its object, a pixel its material. In a large
  scene all plain materials of a shape, and all its colours, are one draw.
- **Small things that are there once are drawn in runs**: their corners know their object, so neighbours in a buffer are one
  draw. What is out of view between them is drawn as well, up to 1,000 triangles. 4,002 draws of the test became 5.

The path tracer, exports, picking and snapping read the scene, which has no copies.

**How it looks.** Of the 26 test pictures that the build before the last three points makes too, 20 are the same to the byte.
In two of the small house (Flat, XRay) three colour values of 1.3 million pixels differ by 1 of 255. In four of a large scene the same
two pixels differ, by up to 43. The causes were not looked for; two runs of one build give the same bytes.
In a large scene the see-through style (XRay) looks different from before where objects overlap: it lays them over each
other in the order they are drawn, never sorted, and that order is another one now. From straight above, where none is
behind another, it is equal, which `view3d_looked_up_materials_look_the_same` checks.

**Size of the engine**, the last three points: 18,490,768 to 18,559,317 bytes raw (+68,549), gzip +22,944,
brotli 5,081,331 to 5,100,268 (+18,937). It was far over its budget before (gzip 7.33 of 5.18 million bytes) and is a little more so.

**What is left.** Single objects that take 0.8 to 1 s to evaluate, the wait for the card at the first picture, edges (still
one draw for each mesh), and the path tracer on the CPU, which makes a tree for every set of colours of a shape.

### The ring under the pointer while walking (December 2026)

While walking a ring on the floor shows where a click leads. It seemed to hold up the picture: 29 pictures in 2.5 s, up to
0.7 s apart. Nothing was waiting. The engine answers a movement in 0.5 to 1 ms, and one at a time is sent, the
newest. But the ring stood on the grid of 10 cm that ways are looked for on, and the view is only drawn when something
changes: about half of the movements left the ring where it was. Now it stands exactly where one points if there is
0.35 m of room, and the click goes to that very place.

Engines 20 (before) and 21 (after) in turn, release modules, WebGPU on the RX 560, headless browser, load 11 to 21. The
pointer goes to and fro over 300 pixels of floor for 2.5 s, twice in a run; three runs each in the house, two in the square.
Times are median / 95 % / longest in ms.

| | House, before | after | Square, before | after |
|---|---:|---:|---:|---:|
| Movements that changed nothing | 332 of 673 | 197 of 585 | 94 of 295 | 3 of 458 |
| The same in the middle 200 pixels, free floor | 49 of 290 | **0 of 244** | 5 of 117 | **0 of 201** |
| Pictures | 337 | 369 | 173 | 438 |
| Between two pictures | 32 / 175 / 255 | 28 / 170 / 484 | 46 / 109 / 259 | 18 / 36 / 87 |
| From the pointer to the picture drawn | 16 / 23 / 44 | 16 / 27 / 222 | 49 / 142 / 368 | 27 / 56 / 123 |
| Walking by keys, between two pictures | 17 / 23 / 299 | 17 / 41 / 367 | 38 / 147 / 304 | 23 / 59 / 92 |
| Turning, between two pictures | 17 / 23 / 82 | 17 / 27 / 157 | 37 / 101 / 558 | 17 / 52 / 114 |
| First step after going inside, each run | 285 to 2,576 | 60 to 417 | 316, 1,264 | 44, 145 |

**What this shows, and what not.** Over free floor every movement now moves the ring. In the house a third of all movements
still change nothing: they are at the two ends of the path, beside a plant pot and other furniture, where the ring keeps to
the grid (and where the pointer turns and is slow). So the gaps there are hardly shorter. Over a kitchen counter it
is much the same: 288 of 360 movements changed nothing before, 195 of 275 after. The time to the picture is not better in the house.
Walking and turning were quicker in the square as well, which this change does not touch: so not all of the gain in the times
there is its work. The first step (six runs in the house, two in the square; medians there 551 and 93) is not its work
either; the engine before always ran first of a pair, and what else differs between the two was not looked for.

**What protects it**: `walk3d_the_ring_follows_every_move_and_a_click_goes_exactly_there` and
`a_place_is_exactly_where_it_is_asked_for_and_the_way_ends_there`.

### What was tried in November 2026

| Lever | gzip | Speed | Taken |
|---|---:|---|---|
| wasm-opt `-Oz` / `-Os` instead of `-O3` (same input) | -0.2 % / -0.1 % | | no: no gain |
| wasm-opt `--converge` | -0.1 % | three times the optimisation time | no |
| Every crate at `opt-level = "s"` | **-14.8 %** (4.23 MB) | object snap 10-20 % slower | no |
| Cold crates for size, hot crates at 3 (below) | **-5.3 %** (4.70 MB) | no step slower | **yes** |
| The same and the engine for size too | -10.9 % (4.42 MB) | pointer moves with snap about 8 % slower, LINE clicks 3-13 % | no (see below) |

**Per-crate optimisation levels** (`[profile.wasm-release.package.*]` in the workspace `Cargo.toml`). The root
crate stays at 3, so the link-time optimisation of the whole program is the speed pipeline; functions of a
crate compiled for size keep LLVM's size attributes through it, which bounds inlining and unrolling inside
those functions only. Dependencies default to `z` (the shader compiler, the WebGL2 path, JSON, serialisation,
code pages, XML); the document model, geometry, DXF, file formats, both renderers, the engine and the raster,
tessellation, R-tree, hash map and image compression libraries stay at 3; text layout, font reading and the
constraint solver are at `s`. Generic code takes the settings of the crate that instantiates it, so the R-tree
the spatial index uses now lives behind non-generic methods in the geometry crate (`bidcad_geom::BoxTree`):
picking and snapping queries run at 3 whatever the engine is compiled with.

**Why the engine stayed at 3 then.** It would save another 0.28 MB gzip, but object snap, selection and the spatial
index live in the engine crate, and the snap code compiled for size makes a snapped pointer move on the 20 MB
drawing about 8 % slower on average (+2 to +14 % in four comparisons; the method's noise is about 4 %) and a
LINE click 3-13 % slower. Moving the snap and selection core into a crate of its own would let the rest of the
engine (the commands) be compiled for size: that, fewer copies of the sort and smaller cold paths are what
stand between 4.70 MB and the 4.30 MB goal.

Two speed fixes came out of the profiles and offset what the size settings could cost:

- An object snap or pick looked each candidate up twice (its entity, then its bounds, each a binary search over
  the store's chunks); it is now one lookup that remembers the previous chunk, so a query's candidates (in draw
  order) need no search at all.
- Plots and exports pass the file through base64 inside the engine; the encoder built it one `char` at a time
  and the decoder matched each byte. With byte tables the SVG plot of the 20 MB drawing is about 15 % faster.

### How speed was judged

The browser timings need a quiet machine (load below 4), which this shared machine did not offer while the
variants were built, so every variant was compared in Node 24 instead: both release modules loaded in one
process, every step alternating between them, main-thread CPU time (not wall clock), V8's optimising compiler
only (`--no-liftoff`), and each pair run in both loading orders (the module loaded second ran up to 8 % faster
whatever it was). Steps: open of the 20 MB drawing, 360 pointer moves with object snap during LINE, 20 LINE
clicks, ERASE all and UNDO on the 10k drawing, the SVG plot of the 20 MB drawing. Final against the previous
release module (ratio new/old, mean of four runs, two in each order): open 1.01, pointer move 1.04, LINE click
1.01, ERASE 1.00, SVG plot 0.85. Two copies of the same module compared the same way differed by 4 % on
pointer moves, 9 % on ERASE and 20 % on LINE clicks (five rounds), so only the SVG plot moved beyond the noise.
Startup can only gain: 5 % less wasm to download and 6.5 % less to compile.

### Profiles worth acting on

On the 20 MB drawing, **30-40 % of the CPU of a snapped pointer move or a LINE click is spent in two software
math routines**, `hypot` and a fused multiply-add (`fma`): wasm has no instruction for either, and
`Vec2::length` and `dist` use `f64::hypot`.
And a plot or export passes the whole output through base64 and a JSON value inside the engine (for the 130 MB
SVG of the 20 MB drawing, a third of the plot's time). Both are follow-ups (they change results in the last
bit, or the engine's command results).

## Realistic renders without a graphics card (December 2026)

A render runs on the processor in up to 8 workers of the page (`packages/engine-client/src/render3d.ts`,
`crates/wasm-render`, `crates/raytrace`). Measured in headless Chromium with 6 workers, on the owner's machine
(8 cores, 16 GB) while other builds kept it busy. The model is the furnished house (550,000 triangles) with its
own daylight and lamps, seen from outside and in the living room. The workers have the lowest priority, so the
wall time depends on what else runs; the seconds of processor time are what compares the versions. Memory is
what the page's process gained at most. One run each where nothing else is said.

Draft (16 samples), measured. "After, 8" is the same with 8 samples, which now look better than the 16 did in a
room; it is what a draft should ask for.

| Draft | Version | Wall time, s | Processor, s | First picture, s | Memory, MB | Load |
|---|---|---:|---:|---:|---:|---:|
| Exterior 1280 x 720 | before | 77.8 | 200 | 13.6 | +1541 | 13-14 |
| | after | 52.5 | 164 | 3.9 | +620 | 10-11 |
| | after, 8 | 40.3 | 93 | 3.1 | +611 | 11-14 |
| Living room 1280 x 720 | before | 170.2 | 438 | 19.4 | +1539 | 16-18 |
| | after | 108.2 | 279 | 4.9 | +583 | 14-18 |
| | after, 8 | 54.2 | 148 | 5.0 | +614 | 15-18 |
| Exterior 1920 x 1080 | before | 169.8 | 429 | 29.0 | +1763 | 14-18 |
| | after | 126.3 | 346 | 3.5 | +826 | 15 |
| | after, 8 | 69.5 | 199 | 4.1 | +806 | 14-15 |
| Living room 1920 x 1080 | before, two runs | 250.7, 420.4 | 906, 961 | 23.9, 36.8 | +1748, +1605 | 10-14 |
| | after, three runs | 206.7, 270.3, 291.8 | 605, 614, 636 | 3.0-6.5 | +838 | 14-20 |
| | after, 8 | 132.4 | 325 | 7.2 | +828 | 16-20 |

Good (64 samples) and best (256), processor seconds. Only the two numbers in bold were measured; the others are
computed from the cost of a sample in the measured runs. "After" is then an upper bound, as the clean part of a
picture only grows. These runs got about 3 seconds of processor time in a second.

| | Good, before | Good, after | Best, before | Best, after |
|---|---:|---:|---:|---:|
| Exterior 1280 x 720 | 690 | **429** | 2700 | 1500 |
| Living room 1280 x 720 | 1600 | **968** | 6400 | 3700 |
| Exterior 1920 x 1080 | 1600 | 940 | 6000 | 3300 |
| Living room 1920 x 1080 | 3500 | 2200 | 14000 | 8400 |

The two measured ones took 157 and 265 s (load 15-18). At 640 x 360 a page gains about 500 MB.

**Read the table with the quality in mind.** Error is the difference to a reference with 1024 samples (living
room) or 512 (exterior), without noise removal: root mean square in steps of 255, at 640 x 360.

| Samples | Living room, before | after | Exterior, before | after |
|---:|---:|---:|---:|---:|
| 4 | | 10.4 | | 12.8 |
| 6 | | | | 10.3 |
| 8 | 11.7 | 8.8 | 9.9 | 8.8 |
| 16 | 9.6 | 7.9 | 7.6 | 6.7 |

In the living room 8 samples are now better than 16 were, for a third of the processor time. Outside the gain is
smaller: what is noisy there are leaves, edges and grass, and only more paths help against those. The same error
(between 8 and 16 samples now) costs about a third less in the browser.

**What changed, by what it gave**

- **Vector instructions** (`simd.rs`): the boxes of four children and four triangles of a leaf are tested at
  once, and noise removal works on four pixels at once. The render module alone is built with `simd128`
  (`xtask/src/wasm.rs`); a sample costs 28.5 -> 16.0 us in wasm. All lanes do plain IEEE operations, none of the
  relaxed ones, so a build gives the same picture, bit for bit, with vectors or without (tested in Chromium and
  natively, `tiny.json`; other browsers follow the same rules). There is **no second module without them**:
  every browser that has `OffscreenCanvas` in workers, which the drawing itself needs, has them too (Safari
  since 16.4). Elsewhere the render says so.
- **One scene** (`flat.rs`): one worker reads the scene, builds the tree and writes both as one flat file into
  shared memory; the others copy it into their lists without parsing (0.1 s each). Before, every worker parsed
  the scene and built the same tree. Preparing takes 4-8 -> 1.3-3 s.
- **Remembered light** (`memory.rs`): a sketch of 57,600 paths finds the patches of surfaces that bounced light
  comes from, their light is traced once (15 % of the paths), and the paths of the picture end there from the
  second matte surface on. It is what makes rooms cheap.
- **Branches**: at its first surface a path divides, into three in a room and two in the open, each weighed with
  what the looks at lamps and windows would have found.
- **Samples where they are needed**: after 16 samples only the tiles that are still noisy get more
  (`conduct.rs`), so "good" and "best" cost less than their numbers say.
- **Noise removal on all workers**, in bands of 64 rows that only look at the rows that matter. 3.9 -> 2.1 s of
  processor time at 640 x 360, on six workers instead of one.

**Memory.** Every worker has its own copy of the scene (44 MB for this house, 65 MB with the rest of a worker).
At 1920 x 1080 the picture itself and the bands of noise removal come on top. Wasm threads would share one
scene, but they need a standard library built with atomics, which the stable toolchain does not have, and
`unsafe`. What was possible: the scene is sent once, forgotten before noise is removed, and the last tasks are
made when a worker is free. A page that is not cross-origin isolated has no shared memory and sends every worker
a copy: about 400 MB more.

**Progress.** Preparing is told in hundredths from the first second on. The sketch, a small picture of one
sample, is the first to be shown ("first picture" in the table; before it was the first pass), then every pass
sharpens it. `estimateRender3d` says how long a size and quality will take before anything starts: the first
time from a test of a quarter of a second on all workers, later from what the last render of the session took.
Tried with 8 samples: before any render it said 24.8 s for the living room at 640 x 360 and it took 23.2 s, and
17.9 s for the exterior, which took 12.3 s. After that one render it said 63.1 s at 1280 x 720 (took 65.8 s) and
33.6 s (took 38.3 s).

**Tried and not taken.** Blue-noise order of the samples over the pixels: 1 % less error. Five branches: less
noise for each sample, more for each second. Fewer looks at lamps from the first surface: no difference beyond
the noise of the measurement. A fifth pass of the noise filter: 1-2 % more error than four.

**Size.** The render module is 496,198 bytes (197,647 gzip, 158,141 brotli). It was above its budgets in
`perf/budgets.json` before (361,767 bytes, 145,589 gzip, 117,968 brotli); they are not raised here.

## Findings

Ranked by their effect on what a person feels.

1. **Every edit rebuilt the whole drawing's display list, synchronously** (fixed by Q.19, see
   [Display-list rebuilds](#display-list-rebuilds)). Drawing one LINE segment on the 230k-entity drawing took
   about 0.5 s from Enter to the frame that shows it (the engine answers in 1-2 ms; the rest was the
   display-list build over every entity inside one worker frame); the goal is one frame. An edit now
   tessellates only the entity-store chunks it changed.
2. **A zoom band change rebuilt the whole list in one worker task** (fixed by Q.19). Once the view rested
   after zooming, the worker was busy for about 0.6 s (`zoom.rest.longestTask.ms`) and input waited. The new
   list is now built in slices of about 8 ms per frame and swapped in when complete, the scaled old list on
   screen meanwhile.
3. **The crash-recovery snapshot right after an open can stall both threads for seconds.** After an open the
   client may ask the worker for `doc.snapshot` (serialising every drawing) and write it to IndexedDB; on
   the 230k drawing some loaded runs showed 1.7-3.8 s of main-thread long animation frames in
   `IDBRequest.onsuccess` with no frame drawn meanwhile (the quiet baseline run did not hit it: it depends on
   when the snapshot is triggered). `open.large.settled.ms` catches it. Fix: no snapshot right after an open
   (the opened bytes are already journaled), snapshots in slices or in another worker, never on the
   interaction path (`packages/engine-client/src/client.ts`).
4. **The 20 MB open meets the 3 s goal with little margin** (2.1 s here; 3.0-3.5 s on the loaded machine):
   about 1.5 s parsing in the worker and 0.5 s for the first display list. The first list is now built in
   slices and drawn progressively (Q.19 follow-ups, see [Display-list rebuilds](#display-list-rebuilds)): the
   first pixels arrive about 40 ms after the engine's answer and no frame task exceeds 50 ms; what remains is
   faster parsing (one worker task of about 1.5 s).
5. **The engine takes about 577 MB of wasm memory for the 20 MB drawing** (about 29 times the file), and
   wasm memory never shrinks. Fix: a leaner entity representation, parse buffers freed early.
6. **ERASE of 10k entities** takes about 0.2 s in the worker before it answers. Fix: profile the erase path
   (selection, undo record, spatial index updates).
7. **Initial JavaScript was 266 KB gzip** (fixed by Q.19, see [JavaScript size](#javascript-size): 221.8 KB
   after the tree-shaking ui-kit and the lazy colour picker, all JavaScript 440 KB down to 375 KB before the
   plot dialogs). The standalone shell no longer loads the router and the query
   client for the workbench page, and the React Compiler no longer runs over code that is shown on demand.
8. **The release engine is 14.27 MB raw / 5.72 MB gzip / 4.07 MB brotli** with the 3D module, over its budget
   (see [After the 3D module](#after-the-3d-module-2026-12-22)): the next step is a module without WebGL2 for
   browsers with WebGPU, then the 3D code in a second module.

Fixed with this suite: a dialog's **first opening** took about 380 ms although its code arrived in about
20 ms. A lazily loaded component suspends on its first render even when its module is ready; React commits
the Suspense fallback and then holds the content back for its reveal throttle. Dialog modules now load in
idle time once the engine is up (production builds, not when the browser asks to save data) and render
without suspending once loaded (`packages/workbench/src/workbench/dialogs/preload.ts`): the Layer Properties
Manager's first opening went from about 380 ms to about 70-85 ms, close to its later openings.
