---
name: webgpu-renderer
description: Use when working on bidcad-render-gpu or anything that turns a DisplayList into pixels in the browser - MeshData/build_mesh, the WGSL shader and line/tri/quad pipelines, uniforms, stencil viewport clipping, overlays (grid, snap markers, grips, selection highlight), rebuild bands/LOD scheduling, wgpu 30 on OffscreenCanvas (WebGPU with WebGL2 fallback), device loss, f32 precision, or renderer tests and performance.
---

# bidcad-render-gpu: DisplayList -> GPU

Plan references: §2.3 (pipeline verified), §5.4 (renderer), P3.1-P3.9, success criterion 3 (cursor to
pixel <= 16 ms, 100k entities). Layer L5: depends on `bidcad-geom`, `bidcad-color`, `bidcad-doc` (read
only), `bidcad-render`, `bidcad-engine` (state to overlay) and `wgpu`; **no UI toolkit, no `web-sys` /
`wasm-bindgen`** (the surface comes from `bidcad-wasm` as a `wgpu::SurfaceTarget`). Load `rust-never-crash`
with this skill: a renderer panic is a worker trap.

The code to port is in the source repository (`/media/dikay/Disco F/cadcraft`, read-only):
`crates/ui-egui/src/gpu.rs` (994 lines: mesh conversion, shader, pipelines, callback, fault handling, tests),
`crates/ui-egui/src/canvas.rs` (`ensure_list`, `build_window`, overlays, `draw_drag_gpu`, `VpContent`),
`crates/ui-egui/src/canvas/rebuild.rs` (background rebuild), and `crates/render/src/lib.rs` (`DisplayList`).
Port the **pure** parts as-is (they are tested); replace the egui paint-callback plumbing with an owned
renderer. Behaviour must match the source: same colours, same lineweights, same dashes.

## 1. The seam: `DisplayList` -> `MeshData` (pure Rust, native-testable)

`bidcad_render::build(&Drawing, &Space, &Options) -> DisplayList` (CPU, L2). The list is flat:

```rust
pub struct DisplayList { pub prims: Vec<DPrim>, pub verts: Vec<Vec2>, pub tris: Vec<Vec2>,
    pub texts: Vec<PlotText>, pub bounds: Bounds2, pub sheet: Option<Sheet>, pub pens: Vec<Pen>, .. }
pub struct DPrim { handle: Handle, color: Rgb, aci7: bool, lw: f32 /*mm*/, transparency: u8 /*%, <=90*/,
                   kind: Kind, start: u32, len: u32 }
pub enum Kind { Polyline,            // verts[start..start+len] connected
                Tris,                // tris[start..start+len], 3 per triangle
                Mask,                // wipeout: triangles filled with the BACKGROUND colour
                Point,               // marker at verts[start]
                Infinite { ray: bool } } // verts[start]=base, verts[start+1]=unit direction
```
Linetypes are already expanded into segments on the CPU; hatches, text and dimensions are tessellated; the
renderer never sees entities. `DPrim::display_rgb(bg)` applies the colour-7 rule (white on dark, black on
light); `DPrim::alpha()` gives 255 down to 26 for transparency.

`build_mesh(list, origin, bg, lwdisplay) -> MeshData`:

| Buffer | Content | Layout |
|---|---|---|
| `lines` | hairline segments (`Kind::Polyline` with no wide width): 2 vertices per segment | **12-byte vertex**: `pos: [f32;2]` (relative to `origin`) + `rgba: [u8;4]` premultiplied sRGB; `VERTEX_SIZE = 12`; attributes `Float32x2`, `Unorm8x4` |
| `tris` | fills (`Tris`, `Mask`) | same 12-byte vertex, 3 per triangle |
| `quads` | wide lines and points, **one instance per segment** | **28-byte instance**: `a: [f32;2]`, `b: [f32;2]`, `rgba: [u8;4]`, `width_pt: f32`, `start: f32` (length along the polyline before `a`, world units, for dashing); `INSTANCE_SIZE = 28`; attributes `Float32x2,Float32x2,Unorm8x4,Float32,Float32`; `step_mode: Instance`, 6 vertices per instance |
| `breaks: Vec<[usize;3]>` | one entry before each wipeout: (tri vertices, line vertices, quad instances) drawn before it | draw groups: fills, lines, quads per group |

Rules (all covered by source tests; keep them):
- `wide_width(lw, lwdisplay)`: `None` when `!lwdisplay || lw <= 0`; else `(lw * 3.78).clamp(1.0, 12.0)` points; `<= 1.0`
  stays a hairline. Points are quads of `POINT_SIZE = 1.5` points with `a == b`.
- `premultiplied(c, a)`: `(c * a + 127) / 255`; the GPU blends premultiplied (`PREMULTIPLIED_ALPHA_BLENDING`). A
  `Mask` is written opaque in the background colour: `[bg.0, bg.1, bg.2, 255]`; its `break` is pushed **before** its triangles.
- `Infinite` primitives are **not** meshed: they are clipped to the view every frame (`clip_infinite`). In
  BidCad the renderer draws them as per-frame quads from a tiny dynamic buffer (not GPU readback, not full mesh).
- `bg` is the model-space canvas colour, or the paper colour when `list.sheet.is_some()` (layouts).
- Chunking: `CHUNK = 4_194_300` vertices/instances per GPU buffer (divisible by 2 and 3 so no segment or triangle
  straddles two buffers); `upload()` uses `bytes.chunks(CHUNK * stride)`; `batch_ranges(counts, range)` maps a
  `[from..to)` slice of the concatenated batches to `(batch index, range)` pairs for the draw calls. Check
  `device.limits().max_buffer_size` (WebGL2 downlevel defaults are lower): clamp the chunk so one buffer never
  exceeds it, and never trust a size computed from drawing data without `checked_mul`.
- `build_highlight_mesh(list, prims, origin, color, width, dashed)`: selection/hover overlay built from a
  subset of primitives: lines as wide quads with a running `start` for dashes; fills filled at
  `HIGHLIGHT_FILL_ALPHA = 0.5` or, when `dashed` (SELECTIONEFFECT 0) or `Mask`, outlined via
  `DisplayList::fill_outlines`. Deterministic (a test asserts 64 rebuilds give identical bytes).

## 2. Precision: f64 world -> f32 relative to an origin

World coordinates are `f64` (drawings at 1e6-1e7 are normal). Only differences travel to the GPU:
1. `choose_origin(bounds, view_center, view_height)`: the list's centre normally; at deep zoom
   (`view_height * 2000 < max(bounds.width, bounds.height)`) a point near the view snapped to a grid of
   `view_height * 64`, so panning re-uploads only every few dozen screens. NaN/inf/empty inputs fall back to
   `bounds.center()` or `Vec2::ZERO` (hostile-safe; test `origin_follows_deep_zoom`).
2. Vertices are stored `((p.x - origin.x) as f32, (p.y - origin.y) as f32)` (subtraction in f64 first).
3. Per frame the host computes in f64 `offset = origin - view_center` and casts **that** to f32; the shader
   computes `(q + offset) * scale` so numbers stay small.
4. Anything that mixes origins (drag layers, highlight, viewport content) carries its own origin and offset.
Never upload raw world coordinates as f32; never cast before subtracting the origin.

## 3. Shader and pipelines (WGSL, ported verbatim)

One module `cad_canvas`, entry points `vs_line` (hairlines and triangles), `vs_quad` (instanced wide lines),
`fs_main`. **Only vertex buffers and one uniform buffer**: no storage buffers, textures or compute, which is
why it runs on WebGL2. Three pipelines (`line` = `LineList`, `tri` = `TriangleList`, `quad` = `TriangleList` with
instance layout), all with `BlendState::PREMULTIPLIED_ALPHA_BLENDING`, no depth, sample count 1 (BidCad: 4 when
MSAA is on, see §5).

Uniform (`UNIFORM_SIZE = 80` bytes = 5 x `vec4<f32>`, one per layer, written with `queue.write_buffer` each frame):

| Field | Meaning |
|---|---|
| `a` | `offset.x, offset.y` (world, origin - view centre), `scale` (device px per world unit = scale x DPR), `linear_out` (1.0 when the surface format is sRGB) |
| `b` | canvas centre x, y (device px), screen width, height (device px) |
| `c` | `pixels_per_point` (DPR), `dash` period in points (0 = solid), 0, 0 |
| `d` | linear part of the layer transform `a, b, c, d` (`x' = a x + c y`, `y' = b x + d y`) |
| `e` | translation `tx, ty` (world, origin-relative) |

`to_px(p) = (centre.x + w.x, centre.y - w.y)` with `w = (M p + e + offset) * scale`; `px_to_clip` maps to NDC with y flipped.
`vs_quad` builds a screen-space rectangle per segment: half width `0.5 * width_pt * ppp`, caps extended by
`hw` along the direction (square caps so joins overlap), `along = start * scale + mix(-hw, len + hw, t)`.
`fs_main`: if `dash > 0`, `fract(along / (dash * ppp)) > 0.6` -> `discard` (6 on / 4 off, selection highlight
dashing). `out_color` linearises premultiplied colour when `linear_out` (sRGB surface): prefer a **non-sRGB**
swapchain format (`Bgra8Unorm`/`Rgba8Unorm`, whichever `surface.get_capabilities` lists) so output equals the
tiny-skia reference; keep the `linear_out` path correct anyway.

Layers (each has its own uniform buffer + bind group, created once in `Resources::new`):
`LAYER_DRAWING = 0`, `LAYER_DRAG = 1` (objects of a MOVE/COPY/ROTATE/SCALE preview: uploaded once per drag and
moved by the uniform transform: `xform = [m.a, m.b, m.c, m.d, t.x, t.y]` with `t = M(origin) - origin`, so no
re-tessellation while dragging), `LAYER_HIGHLIGHT = 2`, `LAYER_VIEWPORT = 3` (model space seen through the active
layout viewport, moved/scaled to the current viewport view: `vp_motion` gives `p = k p0 + b`), `LAYER_MASK = 4` (outline
of a clipped viewport, stencil only). Add layers for new overlay classes rather than overloading these.

Drawing order inside a layer: for each break group, `tri`, then `line`, then `quad` (fills first, lines on top);
a wipeout therefore hides everything before it and is hidden by everything after it.

### Stencil viewport clipping (paper space)
`enum Stencil { Off, Mask, Inside }`. A clipped viewport is drawn in two steps with a `Stencil8`-capable depth/stencil
attachment (use `Depth24PlusStencil8`; it exists on WebGL2 and WebGPU; its sample count must match the colour target):
1. `Mask`: draw the clip outline as a triangle fan with `StencilOperation::Invert`, compare `Always`, colour writes
   `ColorWrites::empty()`, `write_mask = 1` (even-odd, like the CPU clipper `viewport_clip`).
2. `Inside`: draw the viewport content with compare `Equal`, reference `1`, `Keep`, `write_mask = 0`.
Clear the stencil to 0 **every frame** (`LoadOp::Clear`). Pipelines for these two modes are separate objects
(`ClipPipelines { mask, line, tri, quad }`). Every pipeline must declare the depth-stencil format when the pass has
one (even `Stencil::Off` ones: `StencilState::default()`). Rectangular unclipped viewports use the scissor rect.
In BidCad we own the surface, so the stencil is always available: delete the CPU-clip fallback.

## 4. Overlays (rendered by this crate, not by React)

Grid (adaptive: multiply the unit by 5 until lines are >= `min_px` apart, `adaptive()` with a 40-iteration guard;
isometric grid variant `iso::grid_lines`; major/minor colours), axes, UCS icon, crosshair + pickbox, osnap markers
(one glyph per mode: `draw_snap_marker`), tracking vectors and acquired points (`draw_tracking`), polar tooltip anchor,
grips (cold / hot / hover; `dyngrips.rs`), selection highlight (dashed per SELECTIONEFFECT, `Look::selection`
width 1.5), hover highlight (`Look::preview`: width 1 or 2, dashed per PREVIEWEFFECT), window/crossing rectangles,
rubber-band previews (`Session::preview`) and drag transforms (`Session::drag`), paper sheet + shadow + printable area
(`DisplayList::sheet`), infinite lines clipped to the view, ViewCube/navigation (DOM overlay or here, P3.7).
Rules:
- Overlays are cheap and rebuilt **per frame** from engine state (`CursorSnap`, prompt, selection, grips): they use a
  small dynamic vertex buffer (`queue.write_buffer`, ring of 2-3 buffers), not the cached drawing mesh.
- Selection/hover meshes are cached by `(list_gen, selection, origin bits, colour, width, dashed)` and rebuilt only when
  that key changes (as `draw_highlight_gpu`).
- Colours come from design tokens sent through the protocol (`settings.set {theme}`): canvas, paper, grid major/minor,
  crosshair, selection, snap marker; never hard-code a palette in Rust.
- Pick-box and marker sizes are in **points** (CSS px), scaled by DPR; world sizes only for things that scale with zoom.
- Picking stays in the engine (R-tree, `spatial::index`); no GPU readback for hit testing.

## 5. wgpu 30 on an OffscreenCanvas, backends, MSAA

Setup (async, in `bidcad-wasm`/`render-gpu` init; never block):
```rust
let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
    backends: wgpu::Backends::BROWSER_WEBGPU | wgpu::Backends::GL,   // wgpu features "webgpu" + "webgl"
    ..Default::default()
});
let surface = instance.create_surface(wgpu::SurfaceTarget::OffscreenCanvas(offscreen))?; // handled, no unwrap
let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions { compatible_surface: Some(&surface),
    power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() }).await?;
let (device, queue) = adapter.request_device(&wgpu::DeviceDescriptor {
    required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()), ..Default::default() }).await?;
```
(Check the exact signatures against wgpu 30 docs when writing; the source uses an older wgpu through egui:
`bind_group_layouts: &[Some(&bgl)]`, `immediate_size`, `multiview_mask`, `depth_write_enabled: Option<bool>`.)
- **Backend choice**: WebGPU when `navigator.gpu` exists and an adapter is returned, else WebGL2 (`Backends::GL`). A URL/setting
  `?gpu=webgl` forces GL (the source has `?webgl`, `?cpu`). Keep the shader and bind layout inside **WebGL2 limits**
  (`downlevel_webgl2_defaults`): no compute, no storage, <= 16 vertex attributes: request
  limits from the adapter but do not rely on more than the downlevel set for correctness.
- The canvas is created by the main thread, `transferControlToOffscreen()` once, sent to the worker as a transferable.
  The worker owns `surface.configure(&device, &config)` with `desired_maximum_frame_latency: 1`,
  `present_mode: Fifo` (or `AutoVsync`), `alpha_mode: Opaque` (the app clears to the canvas colour).
- **Resize/DPR**: the main thread posts `{ cssWidth, cssHeight, dpr }` from a `ResizeObserver`
  (`devicePixelContentBoxSize` when available); the worker sets `canvas.width/height = round(css * dpr)`, reconfigures the
  surface, recreates depth/stencil + MSAA textures, and marks everything dirty. Guard `width == 0 || height == 0` (skip the
  frame; `configure` with zero size is an error).
- **Per frame**: `surface.get_current_texture()` returns `CurrentSurfaceTexture`/error variants - handle every one
  without `unwrap`: `Outdated`/`Lost` -> reconfigure and retry next frame; `Timeout` -> skip; `OutOfMemory` -> fault.
  Render only when dirty (new revision, view change, overlay change, cursor change, animation); idle = zero GPU work.
- **MSAA x4** when `adapter.get_texture_format_features(format).flags.contains(TextureFormatFeatureFlags::MULTISAMPLE_X4)`:
  render into a 4x texture and resolve into the surface texture; pipelines then use `MultisampleState { count: 4, .. }` and the
  stencil attachment has the same count. Otherwise sample count 1 (hairlines are then aliased: acceptable). Make it a setting.
- Never `.unwrap()` a wgpu call; propagate a `RenderError` (thiserror) and degrade (skip frame, fall back backend).

### Device loss and GPU errors (the source only records them; BidCad recovers)
The source (`GpuFaults`, `install`) registers `device.on_uncaptured_error(..)` (wgpu's default handler **panics**, which
would be a worker trap) and `device.set_device_lost_callback(..)`, ignores `DeviceLostReason::Destroyed`, counts errors,
logs the first 10 then every 1000th, and surfaces them with `GpuFaults::take()` -> `GpuFault { errors, lost, message }`.
Keep all of that and add recovery:
1. On `lost`: stop submitting, emit a `frame`/`gpu` event `{ lost: true, message }`, create a **new device** (retry WebGPU once,
   then WebGL2), rebuild `Resources` (pipelines, layers, uniforms), reconfigure the surface, and re-upload every layer. This needs
   CPU copies: `MeshData::upload_now` drops the CPU bytes, so keep the `DisplayList` (and rebuild the mesh) or keep the bytes for
   the active layers; set every `Layer.key = None` to force re-upload.
2. Repeated loss (>= 3 within a minute) -> fall back to the other backend; if both fail, tell the UI (`errors` in the delta) and
   keep the engine alive (the UI offers the SVG/raster preview via tiny-skia). The drawing is never lost: the engine does not depend on the GPU.
3. Validation errors are bugs: log with the pipeline label, count, and keep rendering the other layers.
4. `webglcontextlost`/`webglcontextrestored` on the OffscreenCanvas (WebGL2 path) arrive as the same device-lost path.

## 6. Rebuild scheduling, bands, LOD (port of `ensure_list`)

The expensive step is `bidcad_render::build`; everything else is cheap. The list is rebuilt only when its **key** changes:
`ListKey = (doc uid, revision, band(px), lod_band, lwdisplay, transparency_display, Arc::as_ptr(doc), vp_view hash)`.
- `band(px) = floor(log2(px_world_per_pixel))`: the tessellation band changes every 2x of zoom. `Options::tolerance =
  2^band * 0.5` (half a pixel at the band's coarsest zoom). `lod_band` = the finest band among all views showing the list
  (tiled viewports); `Options::min_dash = 2^lod_band * 2` (two pixels at the finest zoom: shorter dashes become continuous,
  filled text drops to screen-size detail).
- **Build window**: `Options::view = Some(build_window(views))`: each view expanded by half its larger side on every side
  (`v.expand(side * 0.5)`), joined; `None` (everything) if any view is unusable (empty, non-finite). Hatch patterns are generated
  only inside it. The list stays valid while `window.contains_box(visible)`; panning inside the margin never rebuilds.
- **Edit vs view rebuild**: a changed drawing (`uid`/`revision`/doc pointer differ) rebuilds **immediately** (never draw late). A
  view-only change (new band, left the window) keeps drawing the current list, scaled/moved by the uniform, while the new one
  builds in the background (`rebuild::spawn`, `Job`, `Poll::{Pending, Done, Lost}`); a result is installed only if
  `same_content(job_key, key)`; a new request cancels the old one (dropping the `Job` sets `Options::cancel`; a cancelled build
  returns a partial list that **must be discarded**: `run()` returns `None`).
- **No threads on wasm**: `spawn` returns `None` and the source builds synchronously. In BidCad the build runs in the engine worker,
  so it must be **time-sliced**: build per `EntityStore` chunk (`chunk_slices()` yields `(identity key, &[Arc<Entity>])`; the key
  changes iff the chunk was edited, copy-on-write) with `build_entities(d, ents, &opts)`, check a deadline between chunks
  (~4 ms), yield to the event loop, and resume; abort when a newer request arrives. Keep per-chunk `DisplayList`s/meshes cached by
  `(chunk key, band, lod_band, lwdisplay, bg)` so editing one entity re-tessellates one chunk, not 100k entities (plan §5.4,
  incremental chunk rebuild). Blocks, hatches with associativity and dimension blocks can depend on entities outside the chunk:
  invalidate by the dependency's chunk key too, and fall back to a full rebuild when unsure (correctness before speed).
- The mesh key adds `(list_gen, origin bits, bg, lwdisplay)` (`list_mesh_key`); the GPU upload happens only when it changes.
- Active MSPACE viewport content (`VpContent`): built once for an area around the viewport at one view, drawn clipped and moved
  by `vp_motion`; rebuilt on edit, when zoom moved 2x, when the view leaves the area, and `VP_SETTLE_MS = 150` ms after a zoom
  comes to rest (dash/curve detail follows the viewport scale). Options: `skip_viewport` excludes that viewport's model contents
  from the layout list.
- Backpressure: if a build takes > 1 frame, show the old list; never block pointer handling.

## 7. Testing

- **Pure, native, fast** (port the source tests unchanged into `crates/render-gpu/src/tests.rs`): `mesh_counts_and_precision`,
  `lineweights_become_quads`, `transparent_objects_get_premultiplied_alpha`, `wipeout_masks_start_a_draw_order_group`,
  `highlight_dashes_run_on_along_each_polyline`, `highlight_fills_fills_and_outlines_wipeouts`, `origin_follows_deep_zoom`,
  `batch_ranges_cover_a_range_across_batches`, `rebuilding_dashed_fill_highlights_keeps_the_same_gpu_dash_positions`.
- **Shader validity**: `shader_is_valid_for_webgpu_and_webgl2` parses the WGSL with `naga::front::wgsl`, validates it, and emits GLSL ES
  300 for each entry point (`naga::back::glsl`, `Version::new_gles(300)`) - this proves the shader cannot break the WebGL2 path.
  Keep the shader in a `const SHADER: &str` (or `include_str!`) so the test sees the same text. Add a test per shader change.
- **Hostile inputs**: lists with NaN/inf vertices, `len` past `verts.len()` (`list.points(prim)` must tolerate it: use `.get(..)`),
  empty lists, 10M-primitive lists (chunking), `Bounds2::EMPTY`: none may panic; non-finite vertices are skipped or clamped.
- **Raster goldens (deterministic baseline)**: `bidcad_render::raster::render_png(list, &View, &RasterOptions)` (tiny-skia)
  renders synthetic drawings (every entity kind, linetypes, hatches, wipeouts, text); store PNGs under `crates/render/tests/golden/` with
  an `insta`-style or byte-exact compare plus a small per-channel tolerance; regenerate only deliberately (`BLESS=1`) and review the diff.
  A native `wgpu` headless adapter (lavapipe/llvmpipe, when present) can render the same scene to a texture for a
  GPU-vs-raster **perceptual** comparison (per-pixel tolerance, % of differing pixels, ignore antialiasing); skip, not fail, when no adapter.
- **Browser**: Playwright screenshot tests (`e2e/`) load a synthetic DXF through the `window.__bidcad` test hook (dev/test builds only) and
  compare the **canvas** screenshot against a stored image with tolerance (e.g. `maxDiffPixelRatio: 0.01`), per browser project; force
  deterministic rendering in CI with the software path (WebGL2 via SwiftShader, or the WebGPU software adapter if the installed Chromium
  supports it: check the current flags) and fixed viewport size and DPR. Also test device loss by calling the test hook that destroys the device
  (`device.destroy()`) and assert the canvas recovers.
- Scoped runs only: `scripts/test-scope.sh rust bidcad-render-gpu`, `... e2e canvas-render`.

## 8. Performance rules

- Budget (success criterion 3): pointer -> snapped crosshair/preview on screen <= 16 ms at 100k entities; open 20 MB DXF <= 3 s. Measure with
  `performance.now()` marks inside the worker and the `frame` event (`{ buildMs, meshMs, uploadMs, drawMs, prims, verts }`); keep a generated 100k-entity
  benchmark drawing (criterion bench for `build`/`build_mesh`).
- The drawing mesh is **static between rebuilds**: per frame only uniforms and the small overlay buffers change. Zoom and pan are uniform changes.
- Zero per-frame heap allocation in the render loop (reuse `Vec`s/buffers; pre-size dynamic overlay buffers; `clear()` not new).
- `upload_now` zero-fills and copies (~0.35 s for a million primitives): create buffers with `create_buffer_init`, in slices spread over frames if
  needed, and **swap** atomically in one frame (`Layer.key` change), never draw a half-uploaded layer.
- One render pass per frame; set pipeline/bind group only on change; at most ~30 draw calls for the drawing (3 pipelines x chunks x break groups).
- Do not read back from the GPU in the frame loop; do not `device.poll(Wait)` (not available/blocking on wasm).
- Do not build meshes on the main thread; do not send meshes over `postMessage`.
- Cap work per frame: overlays (grips of a 1M-entity selection!) are limited (e.g. no grips beyond `GRIPOBJLIMIT` objects, as the desktop product);
  highlight meshes of huge selections are built incrementally.
- Lineweight display off (`LWDISPLAY`) must remove all quads from the build (hairlines only): faster path.
- Texts: tessellated glyph triangles dominate vertex counts; honour `min_dash`/LOD so tiny text is not tessellated at full detail.

## 9. Pitfalls

- Premultiplied alpha mismatches: colours must be premultiplied **before** upload; do not enable `alpha_to_coverage`; surface alpha mode `Opaque`.
- Forgetting that a cancelled build returns a *partial* list.
- Using `as f32` before subtracting the origin; using one origin for layers with different transforms.
- Zero-sized surfaces/uniform divisions (`w.max(1)`).
- Creating pipelines every frame (`Resources::new` once per device; recreate only on device loss or format change).
- Stencil format declared on some pipelines but not others in the same pass (validation error).
- `wgpu` default error handler panics: install the uncaptured-error callback **before** creating pipelines.
- Texture/buffer limits differ between WebGPU and WebGL2; test the GL path.
- Colour tokens in Rust constants, hover/selection state in React: both belong to the engine/renderer pair.
- Changing the shader without updating the naga GLSL test and the goldens.

Done when: pure tests + shader validation green, goldens unchanged (or deliberately re-blessed with a reviewed diff), WebGPU and WebGL2 paths
verified in a browser, device-loss recovery exercised, frame budget measured on the 100k benchmark, no `unwrap/expect/panic`,
`cargo check --target wasm32-unknown-unknown -p bidcad-render-gpu` clean, `cargo xtask layers` clean.
