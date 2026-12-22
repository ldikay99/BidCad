# 3D from an AI or from one terminal line

The building commands (see [the building document](3d-model-document.md)) have two front doors
made for programs: a few MCP tools for an AI, and three commands of `bidcad-cli` for a person or a
script. Both run the same engine commands and the same renderer.

## For an AI: the MCP server

Start it with `bidcad-cli mcp` (standard input and output). The 3D tools:

| Tool | What it does |
|---|---|
| `model_help` | The rules, fields, examples, JSON schema and component library, by topic |
| `model_from_plan` | The 2D floor plan of the drawing becomes a model; with `update` the model follows what changed in the plan |
| `model_apply` | Makes or changes the building from one document; `dryRun` first |
| `model_read` | The model as the same document, whole or in parts |
| `model_list` | One line per 3D object, filtered and paged |
| `model_schedule` | Doors, windows, rooms with areas, furniture, materials, services |
| `model_render` | A picture, returned as an image with its camera and size |
| `model_export` | GLB, Blender package, OBJ or STL, saved to a path or returned |
| `model_views` | Plans, elevations, sections and axonometric drawings of the model |

The working loop: `model_help`, `model_apply` with `dryRun`, `model_apply`, `model_render`, correct
what `problems` and `advice` name, `model_export`. A floor plan starts with `open` and
`model_from_plan` instead. Drawing files are opened and saved with `open` and `save`.

Every answer has a short readable text; the result is also in `structuredContent` (`model_help` and
`model_render` answer with content only). A wrong
argument is a tool error that names the field; a wrong entry of a building document is one of the
`problems`, with its path, and the other entries are made.

A render stops when the client cancels the request (`notifications/cancelled`) or shortly after it
closes the input. Limits of one picture for an agent: 2048 x 1152 pixels in `model_render`, 4K
and 1024 samples through `render3d`, 10 minutes, half the processor threads. The environment
variable `BIDCAD_RENDER_THREADS` sets the number of threads.

A server that offers these tools installs the renderer with its own limits
(`bidcad_mcp::render::install(RenderLimits::server())`), calls each tool from a blocking task and
sets the cancel flag of `bidcad_mcp::render::watched` when its client goes away.

## For a person or a script: the command line

```sh
# A floor plan to a model, two pictures, a GLB and a Blender package
bidcad-cli 3d house.dxf --out house-3d.dxf --render house.png --view exterior --view interior \
    --glb house.glb --blender house-blender

# After the plan was changed in it: only what differs changes, edits made by hand stay
bidcad-cli 3d house-3d.dxf --preview
bidcad-cli 3d house-3d.dxf --out house-3d.dxf

# A building document to a model, with a picture from every camera
bidcad-cli 3d apply house.json --out house.dxf --render house.png --view all

# A correction, applied to the saved model
bidcad-cli 3d apply changes.json house.dxf --out house.dxf --report json

# Pictures and files of a drawing that has 3D objects
bidcad-cli render house.dxf photo.png --view exterior --size 1920x1080 --samples 256
bidcad-cli export3d house.dxf house.glb
```

`bidcad-cli 3d --help` lists every option. Progress goes to standard error and the report
(`--report text` or `json`) to standard output. Exit codes: 0 done, 1 failed, 2 wrong command
line, 3 done but with problems, 4 Blender missing or failed.

`--blender-render picture.png` runs an installed Blender (4.2 or newer) without a window and at
low priority on the package's script; give its program with `--blender-path` or `BIDCAD_BLENDER`
when it is not on `PATH`.
