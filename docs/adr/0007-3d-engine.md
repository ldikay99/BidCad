# ADR-0007: The 3D engine

- **Status:** Accepted
- **Date:** 2026-12-22
- **Related:** [plan.md](../../plan.md) Phase 11 · REGLAS R-45 · [ADR-0001](0001-technology-stack.md) · [ADR-0002](0002-engine-worker-and-offscreen-canvas.md)

## Context

- The owner asked for everything needed to go from a floor plan to its 3D render inside BidCad, with fast export to Blender and a way for any AI to build the whole model (R-45).
- Before this record BidCad stored elevation, thickness, 3DFACE and 3D polylines, and drew everything in plan. The first complete house set needed a separate hand-written scene script: walls with openings, floors, furniture, pipes, ducts, lights, materials and cameras, all repeated by hand from the plan's coordinates.
- Copyleft kernels are excluded by the dependency policy ([ADR-0003](0003-rebrand-and-dependency-policy.md)), and native kernels do not fit a wasm engine of about 5 MB.

## Decision

1. **Own mesh kernel, parametric definitions.** A drawing stores definitions (`doc::Model3d` with `doc::Shape3d`: solids, booleans, walls with openings, slabs, roofs, stairs, pipes and ducts, library components, lights, cameras), never the triangles it can compute. Definitions stay editable, small and readable by an AI. No B-rep: curved faces are triangulated within a tolerance.
2. **One scene, many consumers.** `scene::build` turns a drawing into a `Scene` (metres, +Z up). The 3D view, the path tracer, hidden-line drawings and every exporter read only that.
3. **Crates.**

| Crate | Layer | Role |
|---|---|---|
| `bidcad-mesh` | L0 (after geom) | outlines to solids, booleans, sections, feature edges, normals, UVs, volumes |
| `bidcad-doc` (`model3d`) | L1 | definitions, materials, sun and render settings |
| `bidcad-scene` | L2 | evaluation, material library, component library, plan recognition, hidden-line views |
| `bidcad-raytrace` | L3 | path tracer |
| `bidcad-io` | L3 | GLB, OBJ, STL and Blender script writers, GLB/OBJ/STL readers, DXF persistence |
| `bidcad-engine` (`cmd/model3d`) | L4 | commands |
| `bidcad-render-gpu` (`view3d`) | L5 | interactive 3D view |
| `bidcad-wasm-render` | L6 | separate module with the path tracer, loaded when the user renders |

4. **DXF.** A 3D object is written as a standard `MESH` entity (evaluated triangles, so other programs show it) with its definition as JSON in `BIDCAD` xdata. BidCad reads the definition back and ignores the triangles; a `MESH`, polyface or 3D face from another program opens as a mesh.
5. **Blender.** GLB carries meshes, hierarchy, materials with baked textures, lights and cameras. A companion Python script imports it, sets sun, sky, camera and render settings, and can render without opening a window.
6. **From plan to model.** `model3d.fromPlan` recognises walls, openings, rooms and furniture blocks of a 2D plan, reports what it did not understand, and creates ordinary 3D objects.
   The drawing remembers what each object was made from and what was made then (`Scene3d.from_plan`), so `model3d.update` is a three-way merge, property by property: what the plan gave before, what is in the drawing, what the plan gives now. Changes made by hand win. The link assumes neither one height for all storeys nor the order in which the plans were found: it keeps the floor level and the height of each storey, says on which storey each object is, and recognises a storey by the lines it was made of.
   Storeys are data of the drawing (`Scene3d.storeys`), not a result of the recognition: which plan is which storey, its floor and height, what it stands over, how many equal storeys it is, and rooms with a floor of their own. Each value says who stated it, how sure it is and why. The recognition proposes and asks what the plan does not say before anything is built; what a person or an AI set or accepted is taken as it is from then on, and the rest is worked out around it.
   Every build is checked for what cannot stand or be used (`model3d.check`): each finding has its place, its reason and, when there is one, the command that corrects it. A finding can be dismissed with a reason until what it comes from changes. Questions and findings are answers of commands only and are in no file that is drawn, plotted, rendered or exported. The checks do not replace a structural calculation.
7. **For an AI.** `model3d.apply` takes one JSON document (levels, walls, rooms, components, services, lights, cameras) and creates or updates the whole model in one undoable step, with every problem reported by path. The schema and the component catalogue are themselves queries, and a render returns an image, so an AI can look at its own work.
8. **Plan and 3D side by side (`view3d.split`).** One canvas, one device, one scene: each half is drawn into a picture of its own, only when it changed, and a last pass puts the two pictures on the canvas. Two canvases would need two surfaces and a second transfer, and a WebGL2 context cannot share its meshes with another one. Without a graphics processor each half is a 2D canvas of the worker, put together the same way. The worker decides which half an event is for (`crates/wasm/src/split.rs`); the interface lays its controls out by the rectangles it is told. "The 3D view is on the canvas" and "the keyboard is for the 3D view" are two questions there; a pointer goes where it points.
9. **Four ways to look (`view3d.mode`).** Wireframe and Solid use shaders without images, shadows or a depth pre-pass, for weak computers. Materials takes sky, sun, exposure and tone curve from the path tracer itself (`bidcad_raytrace::Daylight`), so it is a preview of the render; what stands under a roof is found on a map of the model from above and gets the light and the exposure of a room. Rendered shows the pictures of the path tracer inside the same canvas: the page traces (graphics card or processor) and hands pictures to the engine worker with the number of the view they show; the worker draws them in place of the model, keeps selection and marks on top, and forgets them the moment camera, size or model change. A second canvas over the first was rejected: it could show a stale picture for a frame and would need its own outlines and pointer handling. The mode belongs to the workspace, not to the drawing, like the split.

## Alternatives considered

- **A permissive B-rep kernel.** Exact curved faces and exact STEP export, but immature booleans, a much larger wasm module and slower evaluation. Buildings do not need it. It can be added later as another `Shape3d` evaluator.
- **Storing triangles.** Simpler, but walls and doors would stop being editable and drawings would grow by orders of magnitude.
- **Rendering only in Blender.** Rejected: the owner asked for the render inside BidCad. The export stays for users who want to go further.

## Consequences

- A new `EntityKind::Model3d` touches every exhaustive match over entities.
- The engine module grows by the evaluator and the 3D view; the path tracer stays out of it.
- Curves are approximate in volumes and STL, within the display tolerance.

## Verification

- A furnished house goes from a DXF plan to a finished render and a Blender file through commands only, in the CLI and in the browser.
- Boolean results are closed, and their volumes match the analytic values within tolerance (property tests).
- DXF and GLB round trips keep definitions, materials, transforms, lights and cameras.
