# The building document

How a program, a script or an AI makes, reads and changes a 3D building in BidCad with one JSON
document, without knowing the geometry behind it. The same text is available from the program
itself (`model3d.help`), which is always up to date; this page explains the ideas and the usual
sequence of calls.

| Command | What it does |
|---|---|
| `model3d.help` | Explains the document by topic, with the JSON schema and whole examples |
| `model3d.apply` | Makes or changes a building from a document, in one undo step |
| `model3d.read` | Gives the document of what is in the drawing |
| `model3d.fromPlan` | Turns a 2D floor plan in the drawing into a furnished model |
| `model3d.update` | Carries what changed in that plan over to the model |
| `model3d.follow` | Does so by itself after every change of the plan |
| `model3d.status` | Tells whether the model is behind the plan, and by how many objects |
| `render3d` | Makes a picture |
| `model3d.views` | Makes 2D drawings: plans, elevations, sections, axonometric views, sheets |

Commands run with their JSON parameters through every door of the program: the command line
(`model3d.help {"topic": "walls"}`), scripts, the command-line program and the tools for agents.

## The usual sequence

1. `model3d.help {}` once: the rules and a small example. Then the topics you need, for example
   `{"topic": "furniture"}` for the library with sizes.
2. `model3d.apply {"document": {...}}`.
3. Read `problems` (what was not done) and `advice` (what was done but looks wrong). Correct those
   entries and send only them again.
4. Look at the result: `render3d {"view": "exterior"}`, `model3d.views {}`, or `model3d.read {}`.

If the drawing has a floor plan, start with `model3d.fromPlan {}` and continue with
`model3d.read`: the objects it makes have ids like any others.

## Rules of the document

- **Units.** Lengths are numbers in `units`: `m` (when left out), `cm`, `mm`, `ft` or `in`. A text may
  have its own unit: `"250 mm"`. The units of the drawing do not matter.
- **Directions.** x goes to the right and y up on the sheet; up is north unless `site.north` says
  otherwise. Angles are degrees counter-clockwise from +x. `facing` also takes `"north"`,
  `"south"`, `"east"`, `"west"` or a point to look at.
- **Heights** are over the floor of the `level` of the entry. An entry without a level is on the
  level nearest to zero.
- **Ids.** Give every entry an `id`. Sending the same id again changes that object: only the
  fields you send change, and `null` puts a field back to its default. What you do not mention stays.
- **Removing.** `"remove": ["sofa", "D2"]`, with ids of objects, rooms, groups, doors and windows.
- **Defaults.** Leave out what you do not care about. Walls reach the next level, ceilings hang
  under it, roofs sit on the walls, stairs climb to the next level, windows get usual sills.

## A room

```json
{
  "units": "m",
  "levels": [{ "name": "Ground floor", "elevation": 0, "height": 2.7 }],
  "walls": [
    { "id": "south", "points": [[0, 0], [5, 0]], "windows": [{ "id": "W1", "middle": 2.5, "width": 2 }] },
    { "id": "east", "points": [[5, 0], [5, 4]] },
    { "id": "north", "points": [[5, 4], [0, 4]] },
    { "id": "west", "points": [[0, 4], [0, 0]], "doors": [{ "id": "D1", "middle": 0.8 }] }
  ],
  "rooms": [{ "id": "studio", "name": "Studio", "at": [2, 2], "floor": "floor.oak" }],
  "roof": { "id": "roof", "kind": "flat" },
  "furniture": [
    { "id": "sofa", "component": "sofa", "wall": "north", "along": 2.2 },
    { "id": "table", "component": "table.dining", "center": [2.6, 1.3], "facing": "east", "width": 0.9, "depth": 1.4 },
    { "id": "chairs", "component": "chair.dining", "around": "table", "count": 4 },
    { "id": "lamp", "component": "lamp.pendant", "center": [2.6, 1.3] }
  ],
  "cameras": [{ "id": "view", "name": "From the door", "from": [0.4, 3.7], "to": [4, 1], "lens": 20 }]
}
```

And a change to it:

```json
{
  "units": "m",
  "walls": [{ "id": "south", "windows": [{ "id": "W1", "width": 2.6 }] }],
  "doors": [{ "id": "D2", "wall": "east", "middle": 1 }],
  "furniture": [{ "id": "sofa", "material": "fabric.blue" }, { "id": "chairs", "count": 2 }],
  "remove": ["lamp"]
}
```

`model3d.help {"topic": "examples", "example": "house"}` gives a complete house of two storeys. All
the examples are run by the tests of the program.

## The parts of a document

| Field | Entries |
|---|---|
| `levels` | Storeys: `name`, `elevation`, `height`. Changing one moves what stands on it |
| `materials` | New materials, or changes: `name`, `like` another, and what differs |
| `walls` | `points` and, in the wall, `doors`, `windows`, `openings` by `middle`, `offset` or a point `at` |
| `rooms` | A point `at` inside the walls, or an `outline`; makes the floor and the ceiling |
| `slabs`, `roofs` (or one `roof`), `stairs`, `railings` | |
| `columns`, `beams`, `footings` | |
| `furniture` | A `component` of the library and where: against a `wall`, `around` a table, `on` a piece, `center`, `at` |
| `services` | Pipes, ducts and cables along `points` |
| `lights`, `cameras`, `sun`, `site`, `render` | |
| `objects` | Whole definitions, for what no other list can say |
| `remove` | Ids of what goes |

The fields of each are in `model3d.help {"topic": ...}`, and the JSON schema of everything in
`model3d.help {"topic": "document", "schema": true}`.

### Components, parts and infos

`model3d.help {"topic": "furniture"}` lists the library (about a hundred components) with sizes and with the
`params` some have besides `width`, `depth` and `height`:

- `sink` = 1 puts a sink into `cabinet.base` and `kitchen.island`, `sink_x` to one side of their middle.
  A separate `kitchen.sink` needs a worktop with a hole, so prefer the parameter.
- `chaise` is the length of the long seat of `sofa.corner`; `mirror` = 1 puts it on the other side.
- `seats` is the number of chairs of `set.dining`, `set.outdoor` and `table.meeting`; these stand
  outside the size of the table.
- What hangs on a wall or from a ceiling gets its height by itself; `above` sets another.

`parts` gives materials to parts by name (`{"legs": "metal.black"}`), and `info` keeps free texts. Two
of these change the model: `patternAngle` turns the pattern of a floor or a wall (degrees), and
`"roofCut": "no"` keeps a wall from being cut by the roof over it, for a parapet or a fire wall.

## The answer

```json
{
  "ok": false, "dryRun": false,
  "added": 12, "updated": 1, "unchanged": 0, "removed": 0,
  "ids": { "sofa": "2F", "chairs": ["31", "32"] },
  "problems": [{ "path": "furniture[2].component", "message": "There is no component \"sofaa\".", "suggestion": "Did you mean \"sofa\"?" }],
  "advice": [{ "id": "desk", "message": "...", "suggestion": "...", "path": "furniture[4]" }],
  "notes": [], "message": "12 added, 1 changed. 1 problem: see `problems`."
}
```

- An entry with a problem is left out and the others are made. With `"allOrNone": true` nothing
  changes unless everything is right.
- `"dryRun": true` tells what would happen and changes nothing.
- `advice` never stops anything. It names furniture in walls or in other furniture, doors that are
  blocked, things that float or have their back away from the wall, chairs that do not face their
  table, rooms without a door and stairs that miss the next level. It looks at what the document
  touched; `"advice": "all"` looks at the whole model and `"advice": false` at nothing.
- A document sent twice changes nothing the second time.

## Reading

`model3d.read {}` returns `document`, ready to send back. Options: `units`, `level`, `lists`
(`["walls", "furniture"]`) and `handles` for a part of the model. What no list can say exactly comes
in `objects` with its whole definition, so nothing is lost; meshes from imported files are only
counted in `skipped` and stay in the drawing. An object without an id is written with its handle
as `"#2F"`, which works as an id.

## From a floor plan

`model3d.fromPlan {}` recognises walls, doors, windows, stairs, fixtures and furniture in the 2D
drawing, and puts the model on layers of its own; the plan stays. `{"preview": true}` only reports.
The report has `counts`, `rooms`, `assumptions`, `warnings`, `doubtful` objects and what was
`leftOut`, each with a handle and a suggestion. Running it again replaces what it made before,
unless `"keep": true`. Lengths among its options are metres unless `units` says otherwise.

### When the plan changes

The drawing keeps, for each object made from the plan, the plan objects it comes from and what was
made then. `model3d.update {}` reads the plan again with the settings of the first time and changes
only what is different:

- What was changed by hand wins, property by property: a wall whose material was changed by hand
  and whose lines moved in the plan moves and keeps its material. A door is a thing by itself in
  its wall.
- Objects added by hand are never touched, and what was erased by hand from the model stays erased
  (`{"restore": true}` brings it back).
- What is gone from the plan goes from the model. If it had been changed by hand it is reported,
  and it comes back with those changes when the plan has it again.
- A plan moved as a whole takes its model along.

`{"preview": true}` only reports. The answer has `changes` (`changed`, `new`, `gone`, `back`, with
handle, name, what and the plan objects) and `conflicts`: what changed on both sides, or could not
be done, in plain words. Any option of `model3d.fromPlan` given here replaces the remembered one.
It is one undo step, and none when there is nothing to do.

`model3d.follow {"on": true}` keeps the model up to date by itself, in the undo step of the command
that changed the plan. It is kept in the drawing and off at first. A model made before drawings
kept these data is taken over by its first update: what is in it stays as it is and follows the
plan from there on.

## Pictures and drawings

- `render3d {"view": "exterior"}` (or `interior`, `top`, `current`, or `"camera": "view"`) returns a PNG
  as base64 `data`, or writes it to `path`. `width`, `height` and `samples` come from the scene when they
  are left out. Where the program cannot make pictures it says how to get one.
- `model3d.views {}` draws a plan and four elevations beside the model, as ordinary lines on layers
  that start with `3D-View`. `{"line": [[x, y], [x, y]]}` cuts a section, `"level": "all"` draws every
  storey, and `{"sheet": "House", "scale": 50}` puts the drawings on a layout at 1:50. Drawing a view
  again replaces the old one in its place. These lengths are in drawing units.

## Limits

A document may have 20,000 entries; send more in parts. Coordinates and sizes must be finite and
within the range of the drawing. Anything else is refused with the path of the entry, and the
drawing stays as it was.
