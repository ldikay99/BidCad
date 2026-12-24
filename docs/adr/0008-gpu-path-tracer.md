# ADR-0008: The path tracer on the graphics card

- **Status:** Accepted
- **Date:** 2026-12-22
- **Related:** [plan.md](../../plan.md) P11.19, P11.21–P11.23 · REGLAS R-42, R-46–R-49 · [ADR-0002](0002-engine-worker-and-offscreen-canvas.md) · [ADR-0007](0007-3d-engine.md)

## Context

- Realistic pictures must be fast for the size and quality the person chooses, with or without a graphics card, of any maker (R-46, R-49). `bidcad-raytrace` makes them on the processor and stays the reference for how they look.
- The same machinery must serve single pictures, a live view that refines while the camera rests (P11.23) and the frames of a video (P11.21).
- The card is the one that draws the person's desktop. A long piece of work freezes it, and the system then resets the card.
- The engine's module is over its size budget: nothing of this may go into it.

## Decision

1. **One source for all makers: WGSL compute kernels on WebGPU**, within the default limits (8 storage buffers per kernel, 128 MB per binding, 16 KB of workgroup memory). No optional feature is required; timestamps are used when they are there. No maker's code, driver or library.
2. **The page's worker drives WebGPU itself, without a graphics library.** `bidcad-raytrace-gpu` (L5, plain Rust) packs the scene, holds the kernels and decides exposure and white balance; `bidcad-wasm-trace` (L6) is its own module, loaded with the first picture; `packages/engine-client/src/card/` sends the work to the card. See the sizes under *Alternatives*.
3. **The same picture as the processor.** Same scene bytes, materials, patterns, lamps, windows, sky, sun, cameras, noise removal and tone mapping. What is plain arithmetic is compiled from the same files; kernels are ported by hand and compared picture against picture.
4. **Many small kernels, not one large one** (Laine, Karras and Aila, *Megakernels considered harmful*, 2013): `trace` finds the next surface, `shade` works out the material and picks a lamp, `look` asks whether the lamp is seen, `begin` gives finished places their next pixel. Every place always has work, pieces of work are even, and a kernel is small enough for every maker's compiler.
5. **Tree:** 4 children per node, boxes in 8 bits, 64 bytes per node (after Ylitie, Karras and Laine, 2017), built with a surface area heuristic in the module. Its depth is bounded, so the stack fits the workgroup memory and the kernels do not depend on the scene: they compile while the scene is being packed.
6. **Light that is remembered in space.** Bounces beyond the first surface read the average light of a cell of about 12 cm once 32 paths have measured it, and keep measuring it. It belongs to surfaces, not to pixels, so it serves the next picture and the next frame of a video without trails.
7. **Squares that are clean stop.** 8 × 8 pixels whose tones are certain get no more samples, by the rule of `Film::noise`.
8. **Noise removal on the card**, the filter of `bidcad_raytrace::denoise`, guided by colour, direction and distance of the first surfaces.
9. **Frames of a video count the last frame's light** on the same surface as samples of their own, limited to what the pixels around show now, and less the more the surface has turned to the eye. What is seen in glass and mirrors is never taken over.
10. **Frames of a video need few samples because they help each other** (`shaders/swift.wgsl`, below 64 samples). All rays of a frame go through the same place in their pixels, another one in every frame; the finished light of the frames before is moved to where the camera sees it now, kept within what the pixels around show, and mixed in. That makes edges smooth and leaves little to flicker. The light is made as bright as it will show before that: windows are turned down, and edges that already mix inside and outside would get a rim. Lens and motion blur are then added by distance: with two rays for a pixel they would be grain. Single pictures and videos with 64 samples or more trace the lens and the open shutter for real. Where frames cannot help each other (a parallel camera, no room on the card, the processor) a frame gets 16 samples at least. The first frame of a take has none before it: it is made several times with other rays, 16 samples in all, and only the last is shown.
11. **The desktop comes first.** Work goes out in pieces of about 18 ms, sized by the time the last ones took and starting small; at most four are under way. Cancelling stops between pieces. The memory needed is worked out before anything is sent, and compared with the card's limits.
12. **When the card cannot, the processor does.** No WebGPU, an imitation in software, a scene that does not fit, a device lost half way, a worker that is silent for 20 s: `renderPicture` goes on with `render3d` and tells the caller which device makes the picture and why.

### For the renderer on the processor (P11.19)

These choices do not depend on a card, and `bidcad-raytrace` can take them over:

| Method | Where | Why it helps there |
|---|---|---|
| Cells of remembered light | `shaders/cache.wgsl` | Paths indoors end after one or two bounces instead of eight. It needs a table that all threads share, or one per worker |
| Tree of 64-byte nodes with 4 children | `tree.rs` | One node is one cache line, and four boxes are one vector instruction |
| Exposure from a sample of the pixels | `grade.rs` | Previews cost no more at large sizes |
| Reuse of the last frame | `shaders/reuse.wgsl` | 4 samples a frame look as steady as 16 without it (large blotches and flicker; edges are still finer with 16) |
| Reflections in a pane do not mark its pixels | `flow.wgsl`, `hand_over` | Same result as `World::behind`, without tracing another ray |

## Alternatives considered

- **`wgpu` in the module.** Size does not decide it: measured with `wasm-opt -O3` and gzip, the least that sends compute work through it (WebGPU only) is 27 KB of module and 6 KB of glue, next to 173 KB for our module, of which the kernels are about 32 KB. What decides is control: sizing, pausing and cancelling pieces of work, timing them, giving pictures to a canvas or a `VideoFrame` without a copy, and giving up on a card that is lost are the page's own interfaces, and one layer less stands between them and us. The price: the command line has no card yet. The kernels and the packed scene do not know who sends them, so a native driver with `wgpu`, in L5 or above, can use both as they are.
- **One kernel per path.** Simpler, but long and short paths wait for each other, a piece of work cannot be kept short, and the compiler of every maker has to digest all patterns, materials and lamps at once.
- **The card's ray tracing units.** Not in WebGPU, and absent from the cards many people have.
- **A learned noise filter.** Better at very few samples, but its weights are several megabytes and it would have to be trained and hosted by us.
- **Following pixels from frame to frame alone**, without the cells: trails behind moving edges when it is trusted, noise when it is not.

## Consequences

- Two tracers must show the same picture. A change to light, materials, patterns or noise removal in `bidcad-raytrace` needs the same change in the kernels; `material.rs`, `math.rs`, `sky.rs` and `tonemap.rs` are shared.
- The first picture of a session waits for the module, the kernels and the scene. A program that keeps the `CardStage` open pays for that once.
- Light in cells is smoother than it is in very small corners. Against references of 2,048 samples of an earlier version of the house, the living room came out 0.6 % darker on average with cells and 0.2 % without; the exterior 0.3 % and 0.0 %.

## Verification

- All kernels pass the validator that one of the browsers uses, with the default limits counted (`crates/raytrace-gpu/tests/all/kernels.rs`).
- `packages/engine-client/test/card.test.ts`: which device makes the picture, and what happens when the card is missing, stops half way, falls silent or is told to stop.
- In a browser on a real card: a picture, previews, pause, stop and cancel; a size that does not fit is refused before anything is sent; a device destroyed half way is reported as lost; with the card's worker ended on purpose half way, the processor's workers finished the picture. A card reset by the system itself has not been provoked.

Measured on 2026-12-22 with a furnished house (552,552 triangles, 49 lamps), an RX 560 with 2 GB and a processor of 4 cores that other work kept busy (load 12 to 16). Seconds from the request to the PNG file, with the scene already on the card; putting it there took 2.3 to 3.4 s at a load of 7 to 10, and 5 to 8.5 s at this one.

| Picture | Draft, 16 samples | Good, 64 | Best, 256 |
|---|---|---|---|
| Living room, 1280 × 720 | 4.0 | 11.9 | 42.1 |
| Living room, 1920 × 1080 | 8.8 | 29.5 | 92.7 |
| Exterior, 1280 × 720 | 2.9 | 7.4 | 17.1 |
| Exterior, 1920 × 1080 | 6.0 | 15.0 | 33.7 |

Same error as the processor (640 × 360, 64 samples, timed at a load of about 11, against 512 samples of `bidcad-raytrace` without noise removal; root mean square of 8 × 8 squares, of 255): living room 2.90 in 3.7 s and 2.95 in 67 s on three threads; exterior 1.48 in 2.2 s and 1.46 in 36 s.

Frames of a moving camera, seconds each, with 4 and 16 samples: living room 1.1 and 3.1 at 1280 × 720, 1.9 and 6.3 at 1920 × 1080; exterior 0.8 and 2.2, 1.5 and 6.7.

Reuse of the last frame, living room at 960 × 540 with a slow camera, against pictures of 256 samples, before the final noise removal: with 16 samples the error of 8 × 8 squares fell from 1.38 to 0.68 and its change from frame to frame from 0.63 to 0.37; with 4 samples from 3.76 to 1.49 and from 1.07 to 0.54.
