# Engine worker protocol

The browser's main thread talks to the engine worker (`crates/wasm`, a module worker running the
wasm build) only through `packages/engine-client`. Every type below is defined once in Rust
(`crates/protocol`, serde + ts-rs) and generated into `packages/protocol` by `cargo xtask types`;
the TypeScript side never writes protocol types by hand. `PROTOCOL_VERSION` is **2**; the client
refuses a worker that reports another version (a cached page with a newer engine: reload).

## Wire rules

| Rule | Detail |
|---|---|
| Envelope | Request `{ id, method, params?, bytes? }`; `id` is a `u32` chosen by the client. Methods without params omit `params`. |
| Answer | `{ type: "response", id, ok?: { kind, value? }, err?: ErrorInfo, delta: StateDelta, bytes? }`: exactly one of `ok` / `err`, and always the delta. Answers arrive in request order. |
| JSON shape | camelCase keys; enums tagged as `{ kind, value }` (`Input`, `ResultValue`) or `{ kind, ...fields }` (`Committed`, `Origin`). |
| Handles | Entity handles are upper-case hexadecimal strings (`"1F"`), never numbers. |
| Integers | Every integer reaching TypeScript is a `u32` (or an `f64` count); no `u64`/`bigint`. |
| Numbers | Non-finite numbers are refused at the boundary (`protocol` error); JSON cannot carry them. |
| Absent / `null` | In a `StateDelta`, an **absent** field did not change. `null` is a value: `activeDoc: null` means no document is open, `running: null` means the command ended. Optional request fields may be omitted. |
| Arrays in deltas | `logAppend`, `errors`, `committed` hold only what is new since the previous delta. |
| Unknown fields | Ignored on answers and events (an older client and a newer worker interoperate). |
| Limits | Files 256 MB (`doc.open`), VFS files 256 MB and 1 GB in all, fonts 96 MB, text 1 MB, scripts 16 MB, 1 000 000 handles, 10 000 described entities, font names 256 bytes, 64 aliases. Over a limit: `tooLarge`. |

## Bytes: transferable `ArrayBuffer`s

File bytes never travel inside JSON. They are the message's `bytes` property, an `ArrayBuffer` in
the `postMessage` transfer list, so they are moved, not copied: the sender's buffer is detached
(`byteLength === 0`) afterwards.

| Direction | Methods / events |
|---|---|
| Into the worker | `doc.open`, `vfs.put`, `fonts.register` |
| Out of the worker | `doc.save`, `doc.snapshot`, `vfs.get` (answer `bytes`); `deliver` event |

The client keeps a copy only when the recovery journal needs one (an opened file, a mounted file,
a font without a URL), taken before the transfer.

## Methods

Core methods (`Request`); the result kind is `ok.kind`.

| Method | Params | Result (`ok`) |
|---|---|---|
| `engine.hello` | none | `hello` `{ protocolVersion, engineVersion, testHooks }` |
| `doc.new` | `{ metric }` | `none` |
| `doc.open` | `{ name, title?, restore }` + `bytes` | `opened` `{ index, warnings }` |
| `doc.save` | `{ name?, version?, binary }` | `saved` `{ name, mime, byteLength }` + `bytes` |
| `doc.snapshot` | none | `snapshot` `{ active, docs: [{ index, title, name, dirty, offset, length }] }` + `bytes` (all documents' DXF, concatenated) |
| `doc.activate` | `{ index }` | `none` |
| `doc.close` | `{ index? }` | `none` |
| `cmd.execute` | `{ id, params }` (JSON form, never prompts) | `json` (the command's own result) |
| `cmd.start` | `{ name }` | `none` |
| `cmd.line` | `{ text }` (one line, as typed + Enter) | `none` |
| `cmd.script` | `{ text }` | `none` |
| `cmd.input` | `{ input: Input }` | `none` |
| `cmd.cancel` | none (Esc) | `none` |
| `input.pointer` | `PointerEvent` `{ kind, x, y, button, buttons, modifiers, world?, time }` | `none` |
| `input.wheel` | `WheelEvent` `{ x, y, deltaX, deltaY, deltaMode, modifiers, trackpad? }` (`trackpad`: two fingers, which slide the 3D view) | `none` |
| `input.key` | `KeyEvent` `{ kind, key, code, modifiers, repeat, half? }` | `none` |
| `input.resize` | `{ width, height, dpr }` (CSS pixels) | `none` |
| `view.get` / `view.zoomExtents` | none | `view` |
| `view.set` | `{ center, height }` | `view` |
| `view.zoom` | `{ factor, about?, half? }` | `view` |
| `view.pan` | `{ dx, dy, half? }` (CSS pixels) | `view` |
| `selection.get` | none | `handles` |
| `selection.set` | `{ handles }` | `none` |
| `selection.lasso` | `{ points, crossing, shift }` | `none` |
| `selection.cycle` | none | `candidates` `[{ handle, kind, layer }]` |
| `selection.pickCycled` | `{ handle, shift }` | `none` |
| `grip.start` | `{ handle, index, keyword? }` | `none` |
| `query.entities` | `{ handles?, limit? }` | `entities` |
| `query.tables` | none | `tables` |
| `registry.commands` | none | `commands` `[CommandInfo]` |
| `settings.get` | none | `settings` `{ drafting, all, theme }` |
| `settings.set` | `{ values, theme?: CanvasTheme }` | `settings` |
| `journal.replay` | `{ record: Committed }` | `none` (a record that fails again is reported in `errors`) |
| `debug.crash` / `debug.hang` | none | test builds only; otherwise `unsupported` |

Added methods (`ExtRequest`): the answer is always `{ kind: "json", value }`, with the value typed
per method by `ExtResults` (`packages/protocol`, `extMethods.ts`).

| Method | Params | `value` |
|---|---|---|
| `registry.fonts` | none | `FontList` `{ stroke, registered, system }` |
| `fonts.register` | `{ name, aliases }` + `bytes` (TTF/OTF/TTC) | `FontRegistered` `{ names, family, faces }` |
| `fonts.needs` | none | `FontNeeds` `{ families: [{ name, bold, italic }], scripts, truncated }` |
| `vfs.put` | `{ path }` + `bytes` | `VfsFile` `{ path, byteLength }` |
| `vfs.get` | `{ path }` | `VfsFile` + `bytes` |
| `vfs.list` | `{ dir?, recursive }` | `VfsListing` `{ entries: [{ path, dir, size }], files, bytes }` |
| `vfs.remove` | `{ path }` | `VfsRemoved` `{ removed }` |
| `vfs.mkdir` | `{ path }` | `VfsFile` |
| `view3d.info` | none | `View3dStatus` `{ view: View3dInfo, camera: Camera3dInfo }` |
| `view3d.orbit` | `{ right, up }` (radians the camera travels) | `View3dStatus` |
| `view3d.turn` | `{ azimuth, elevation, smooth }` | `View3dStatus` |
| `view3d.section` | `{ box?, plane? }` (one left out is removed) | `View3dStatus` |
| `view3d.hide` | `{ categories, layers, handles }` (replaces what is hidden) | `View3dStatus` |
| `view3d.options` | `{ edgeWidth, shadows, contactShading, ground, grid, exposure, cameras, path }` (`cameras`: `none`, `active`, `all`: bodies of cameras that can be picked and moved, in the 3D view and in the plan; `path`: the line of the way of the camera) | `View3dStatus` |
| `view3d.tour` | `{ action, tour?, time?, speed?, repeat?, from?, to?, preview?, look?, keys? }` (`action`: `show`, `play`, `pause`, `seek`, `close`, `record`, `keep`; `from`, `to`: the part that plays; `preview`: `{ changes }` as in `model3d.tour.change`, shown without changing the drawing, `null` ends it; `look`: `camera` or `free`; `keys`: numbers of the keys drawn selected) | `Tour3dStatus` |
| `view3d.film` | `{ tour, fps, shape }` | `Film3dFile` + `bytes` (`numbers` doubles for each image). `opens`: doors or drawers open in it, as `tracks` say |
| `view3d.walk` | `{ on, room?, to?, jump?, storey?, fly?, pace?, eyes? }` (off returns to the view before; `to` a point to walk to, `jump` at once; `storey` 1 up, -1 down; `pace` metres a second, `eyes` metres over the floor; what somebody opens on foot stays open until the walk ends) | `View3dStatus` |
| `view3d.steer` | `{ walk?: [forward, right], look?: [right, up], mouse?: [x, y] }` (sticks from -1 to 1, held until sent again; `mouse` how far it moved, in pixels) | `View3dStatus` |
| `view3d.plan` | none | `Plan3d` `{ z, min, max, rooms, stairs, walls }`: the storey one is in, from above |
| `view3d.go` | `{ to }` (`home`, `back`, `forward` among the views one stopped at) | `View3dStatus` |
| `view3d.movement` | `{ turn, slide, zoom, look, wheelBack, lookBack, sideKeys }` (speeds, 1 is usual; directions; `turn` or `rise` for Q and E) | `View3dStatus` |
| `view3d.tool` | `{ tool }` (`turn`, `slide`, `zoom`, `select`: what dragging the primary button does) | `View3dStatus` |
| `view3d.handle` | `{ mode?, ownAxes?, text?, act? }` (`mode`: `select`, `move`, `turn`, `size`, `all`: what the handle on the selection is for, over the plan too; `ownAxes`: along the axes of the object; `text`: the number typed for the part in the hand, all of it, drawing units or degrees, `1.5,2` for two; `act`: `done` lets it go there in one undo step, `drop` puts it back). What is left out stays | `View3dStatus` |
| `view3d.rooms` | none | `Rooms3d` `{ rooms: [{ handle, name, area }] }`, the largest first |
| `view3d.scene` | `{ camera?, hidden }` | `Scene3dFile` + `bytes` (for the render workers) |
| `view3d.export` | `{ params }` (those of `export3d`) | `Exported3d` `{ format, files: [{ name, mime, offset, length }], problems, message }` + `bytes` |
| `debug.dropGpu` | none | test builds only |

- `fonts.register` registers the bytes under `name` and every alias (one shared copy) for all
  drawings, then bumps every open drawing's revision (redrawn, not dirty, no undo step). Names are
  matched without case and extension; `.shx` and the stroke font names are refused.
- `fonts.needs` scans the open drawings (text styles, MTEXT `\f` font switches, TEXT/MTEXT/attribute
  text; at most 500 000 entities and 8 192 distinct characters, then `truncated`) and reports font
  names that resolve to no registered font (stroke fonts never) and scripts (`greek`, `cyrillic`,
  `arabic`, `hebrew`, `han`, `kana`, `hangul`) whose characters no registered font has.
- VFS paths take either separator, resolve `.`/`..` lexically (escaping the root is refused) and
  match without case.

- Side by side (`view3d.split`) the canvas stays one: pointer and wheel events are in its pixels and the
  worker sends them to the half they are in; a press belongs to the half it began in until every button and
  finger is up. `view.zoom`, `view.pan` and `input.key` act on `half` (`plan`, `model`), else on the half in use.
- `view3d.*` is what is not a command: `view3d` (on, off, style), `view3d.mode`, `view3d.split`, `view3d.standard`, `view3d.camera`, `export3d`,
  `import3d` go through `cmd.execute`. Points and lengths are in drawing units, angles in radians.

`engine-client` methods: `call(method, params?, { bytes?, signal? })` for core methods, `ext(...)`
for added ones, and typed helpers (`open`, `save`, `execute`, `fontList`, `registerFont`,
`fontNeeds`, `vfsPut`, `vfsGet`, `vfsList`, `vfsRemove`, `vfsMkdir`, …). A rejected call throws
`EngineError { code, command, delta }`; a dead worker throws `EngineCrashed { reason }`.

## Errors

`ErrorInfo { code, message, command }`; `code` is one of `protocol` (malformed request), `unknownCommand`,
`disabled`, `badParams`, `noDocument`, `internal` (an engine bug; the drawing was kept), `unsupported`,
`tooLarge`, `io`, `cancelled` (the person stopped the command on the way: nothing changed), `other`.

## StateDelta

Every answer carries one; unsolicited ones arrive as `delta` events.

| Field | Type | Meaning |
|---|---|---|
| `revision` | `number` | Session-wide counter; bumps when a drawing, the selection, the documents or the prompt changed. Restarts at 1 in a respawned worker. |
| `prompt?` | `{ text, active: Prompt \| null }` | The command line's prompt; `active` while a command runs (`message`, `keywords`, `default`, `accept`, `base`, `deferred`, `corner`, `grip`, `picker`, `raw`, `distance`, `picksObjects`). |
| `logAppend` | `string[]` | New command history lines. |
| `selection?` | `string[]` | The selection, when it changed. |
| `activeDoc?` | `number \| null` | The active document's index, when it changed (`null`: none open). |
| `docs?` | `DocSummary[]` | Every document (`index`, `uid`, `title`, `path`, `dirty`, `revision`, `layout`, `blockEditor`, `entities`, `tables`) when any changed. |
| `tablesChanged?` | `{ layers, styles, blocks, layouts }` | Which tables of the active document changed (refetch `query.tables`). |
| `settingsChanged` | `boolean` | Session settings changed (refetch `settings.get`). |
| `cursor?` | `Cursor` | After a pointer event (see below). |
| `running?` | `string \| null` | The running command, when it changed (`null`: it ended). |
| `errors` | `ErrorInfo[]` | Non-fatal errors outside the request's own result. |
| `committed` | `Committed[]` | State-changing commands completed during the request (journal, collaboration, audit). |
| `view?` | `View` | When the view or canvas size changed: `center`, `height`, `viewportWidth`, `viewportHeight`, `dpr`, `pixelSize`; `origin?` where the plan begins on the canvas beside the 3D view (the sizes are then those of its half), `narrow` when the canvas is too small for both. |
| `view3d?` | `View3dInfo` | The 3D view of the active drawing, when it changed: `on`, `mode` (`wireframe`, `solid`, `materials`, `rendered`), `style`, `walking`, `approximate`, `level`, `problems`, `objects`, `bounds`, `sectionBox`, `sectionPlane`, `hidden`, `options`, `metresPerUnit`; `walk?` while walking (`fly`, `pace`, `eyes`, `going`, `storey`, `above`, `below`); `trail?` whether there is a view `back` and `forward`; `split?` while the plan and the 3D view were asked for side by side (`shown`, `plan` and `model` rectangles, `stacked`, `ratio`, `swap`, `direction`, `active`). |
| `cycling?` | `CyclingList` | A click on overlapping objects asks which one: `x`, `y`, `shift`, `candidates`. |

### Cursor

| Field | Type | Meaning |
|---|---|---|
| `world` | `Point` | The raw cursor in drawing units. |
| `snapped` | `Point` | Where a click would place a point (snapped, tracked, ortho). |
| `snap` | `SnapInfo \| null` | `{ point, mode (OSMODE bit), name }` of the object snap under the cursor. |
| `tracking` | `boolean` | The point lies on a tracking path. |
| `wait` | `boolean` | A tracking acquisition is pending: send another move after a short rest. |
| `track?` | `TrackInfo` | `{ name, from, distance, angle }` for the tooltip beside the cursor. |
| `grip?` | `GripHover` | `{ handle, index, at, menu: [{ keyword, label }] }`: a multifunctional grip under the cursor. |
| `cycling` | `boolean` | Selection cycling marks the cursor. |
| `point3d?` | `Point3` | In the 3D view: the point under the cursor, on the surface or the current level. |
| `hovered?` | `CycleCandidate` | In the 3D view: the object under the cursor. |
| `hand?` | `HandHint { act, part, near }` | In the 3D view: what a click opens, closes or switches (`open`, `close`, `switchOn`, `switchOff`). `near`: on foot, one click or the key E does it; else a double click. |
| `handle?` | `HandleHint { part, by?, size?, text?, wrong, asks?, copy, caught }` | The part of the handle on the selection under the pointer, or in the hand: how far it was pulled (drawing units, one or two numbers) or turned (degrees), how long the object is that way now (`size`, for the parts that size it), what was typed. `asks`: it was clicked and waits for a number, there on the canvas. `caught`: it came to something near. |
| `picture?` | `[x, y, width, height]` | While a camera is moved: where on the 3D view what it sees is drawn small, CSS pixels. |

## Events (worker to main thread)

Every message has a `type`.

| `type` | Fields | When |
|---|---|---|
| `ready` | `protocolVersion`, `engineVersion`, `testHooks` | The wasm module is up (first message). |
| `response` | see Wire rules | One per request. |
| `delta` | `delta` | State changed outside a request (LISP, timers). |
| `deliver` | `name`, `mime` + `bytes` | The engine produced a file (SAVE, PLOT typed at the command line). |
| `crash` | `message` | The engine panicked; the worker is about to trap. |
| `frame` | `frames`, `listBuilds`, `buildMs`, `meshBuilds`, `meshMs`, `prepareMs`, `uploadMs`, `encodeMs`, `uploadBytes`, `prims`, `verts`, `heapBytes`, `view3d?` (`sceneMs`, `drawMs`, `draws`, `triangles`, `nodes`, `waiting`, `tooLarge`) | At most four a second, only when frames were drawn since the last one. |
| `loading` | `{ loading: { stage, done, total, stop? } \| null }` | Something that may take long starts, gets on or is over. `stage`: `reading`, `building`, `drawing` (a file), `scene`, `plants`, `details` (the 3D view, already usable in part once `done` > 0), `fromPlan`, `importing`, `filming`, `exporting`, `saving`, `working` (any other command). `total` 0: not known; a command tells hundredths. `stop`: the number that stops it, see below. Posted before the work; then at most ten times a second. |
| `working` | | The worker is before a picture or in the middle of long work (a step of the 3D scene, a shader, a texture) and has not stopped; at most one a second. The client restarts an engine only after a silence, and waits longer for one while a picture is drawn. |
| `camera3d` | `Camera3dInfo`: `eye`, `target`, `right`, `up`, `forward`, `distance`, `azimuth`, `elevation`, `fov`, `parallel`, `moving`, `turn`, `scene`, `width`, `height` | The camera of the 3D view moved, or what it shows changed; at most once per frame. `turn` changes with everything a picture of the view shows but the selection, `scene` only with the model, its materials, light, hidden objects and cuts; the size is in device pixels. |
| `gpu` | `state` (`waiting`, `connecting`, `ready`, `lost`, `failed`), `backend?`, `adapter?`, `format?`, `samples?`, `message?` | The renderer's GPU connection changed. |
| `log` | `level`, `message` | Diagnostics (GPU notes, encoding problems). |

`engine-client` exposes them as `onDelta`, `onDeliver`, `onCrash`, `onRecovered`, `onFrame`, `onGpu`,
`onCamera3d`, `onLoading`, `onLog`; `gpu` is also kept as `client.gpu`.

### Stopping a command

A command that takes long tells how far it is while it runs, and can be stopped: `client.stop()`. The worker reads no
messages meanwhile, so the client shares four bytes of memory with it (`stop` of the `init` message) and writes the
number from the last `loading` message into them. The command then ends with the error `cancelled`; the drawing, its
undo steps, the selection and the journal are as they were before it. The number of work that is over stops nothing.
Memory is shared only by pages that are cross-origin isolated. Elsewhere `loading` has no `stop`, and the command goes
on to its end.

In the engine a command says so with `CommandSpec::long()`, and its work asks `bidcad_geom::work::stop(share)` in its
loops and leaves them when it is told to. What it has then is thrown away by the engine. Other hosts watch it with
`work::watched`, or with `bidcad_mcp::render::watched`.

Main thread to worker, besides requests: `{ type: "init", wasmUrl?, stop? }` (sent by the client on spawn)
and `{ type: "canvas", canvas, gpu?, msaa? }` with the `OffscreenCanvas` transferred
(`attachCanvas(canvas, { gpu: "auto" | "webgpu" | "webgl", msaa: 1 | 4 })`; `webgl` forces WebGL2,
`webgpu` and `auto` prefer WebGPU and fall back to WebGL2, `msaa: 1` turns multisampling off).

`{ type: "picture", image, turn }` (`client.showPicture`) hands over an `ImageBitmap` of the 3D view made elsewhere (the
path tracer, in the mode `rendered`), transferred. It shows in place of the model, marks and selection over it, only
while the view is as it was at that `turn`; otherwise it is closed at once. Nothing is answered.

## Canvas theme

`settings.set { theme }` sends the overlay colours as CSS colours from the UI's design tokens:
`background`, `gridMinor`, `gridMajor`, `axisX`, `axisY`, `selection`, `hover`, `grip`, `gripHot`,
`snap`, `crosshair` (required), and `paper`, `paperSurround`, `windowStroke`, `crossingStroke`,
`gripHover` (optional). A missing or unparsable colour keeps the renderer's default for the
background's lightness.

## Crash containment and the recovery journal

The client marks the worker dead on `error`, `messageerror`, a `crash` event or the watchdog (60 s
for file, command and font/VFS requests, 15 s for the rest), rejects pending calls with
`EngineCrashed`, spawns a new worker and restores it from the journal; `onRecovered` reports
`{ replayed, skipped, needsCanvas }` (the canvas must be attached again from a new `<canvas>`).
A journal entry that crashes the engine twice during replay is skipped (`skipped` names it).

The journal (IndexedDB by default) holds:

| Part | Content |
|---|---|
| `snapshot` | `{ at, time, active, docs: [{ name, title, dirty, bytes }] }`: every open drawing as DXF; entries with `seq <= at` are part of it. Taken after 50 committed records, 2 minutes after the first unsnapshotted one, after `doc.save`, or when a record asks for it. |
| `env` | The environment as of the snapshot, compacted: `font { name, aliases, url? \| bytes? }`, `vfsPut { path, bytes }`, `vfsMkdir { path }` (a later put replaces an earlier one, a removal drops what it removed). |
| `entries` | `{ seq, entry }` after the snapshot, in order: `open { name, title?, bytes }`, `committed { record }`, `settings { values, theme? }`, `font`, `vfsPut`, `vfsRemove { path }`, `vfsMkdir`. |

Recovery replays `env` first (fonts are fetched again from their URL when one was recorded), then
opens the snapshot's drawings, then replays `entries`. The engine is deterministic, so the drawings,
their xrefs and their text come back as they were.

**Instances.** Each engine's journal is the IndexedDB database `bidcad-journal:<instanceId>`. The id
defaults to one per standalone page (`page:<path>`) and hosts may pass their own (`instanceId`).
While an engine of the same page or another tab holds an id (Web Locks where available), the next
gets `<id>#2`, `#3`, …; a crashed tab holds nothing, so reloading the page finds its own journal.
A journal left by a previous page waits for `restoreFromJournal()` or `discardJournal()`.
