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
| `model3d.plan.say` | Says what a shape of that plan is where the recognition was wrong or in doubt |
| `model3d.update` | Carries what changed in that plan over to the model |
| `model3d.follow` | Does so by itself after every change of the plan |
| `model3d.status` | Tells whether the model is behind the plan, and by how many objects |
| `render3d` | Makes a picture |
| `render.grade`, `render.look` | Light and colour of finished pictures (looks of the picture, not of materials) |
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
  Two entries of one document with the same id are one object too: the last one counts, and `notes` tells it.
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
| `materials` | New materials, or changes: `name`, `like` another, what differs, and `layers`: see [Living materials](#living-materials) |
| `walls` | `points` and, in the wall, `doors`, `windows`, `openings` by `middle`, `offset` or a point `at` |
| `rooms` | A point `at` inside the walls, or an `outline`; makes the floor and the ceiling |
| `slabs`, `roofs` (or one `roof`), `stairs`, `railings` | |
| `columns`, `beams`, `footings` | |
| `furniture` | A `component` of the library and where: against a `wall`, `around` a table, `on` a piece, `center`, `at` |
| `buildings` | Whole buildings by rule: `outline`, `floors`, `height` or `tiers`, `front`, `ground`, `lit` |
| `texts` | Letters in space: `text`, `at`, `facing`, `height`, `depth`, `font`, `radius` |
| `services` | Pipes, ducts and cables along `points` |
| `lights`, `cameras`, `sun`, `site`, `render` | |
| `objects` | Whole definitions, for what no other list can say |
| `remove` | Ids of what goes |

The fields of each are in `model3d.help {"topic": ...}`, and the JSON schema of everything in
`model3d.help {"topic": "document", "schema": true}`.

### Doors and windows, and how far they are open

`kind` says how one opens. Each kind knows its moving parts, and the model, the plan and whoever
walks through the house move them the same way.

| `kind` of a door | How it opens |
|---|---|
| `door`, `pivotDoor` | A leaf that turns at its edge, or on a pin a bit inside it |
| `doubleDoor`, `gate` | Two leaves (a narrow gate has one): the first makes room for the second |
| `swingDoor` | Turns to both sides; `open` below 0 is the other side. Two leaves when it is wide |
| `slidingDoor`, `wallSlidingDoor` | Slides into the wall, or along its face |
| `bypassDoor` | Two or three leaves on rails, one before the other: one stretch is open at a time |
| `foldingDoor`, `accordionDoor` | Pairs of leaves that fold, or a curtain of narrow slats |
| `glassSlider` | Panes of glass, some of which slide |
| `garageDoor`, `rollerDoor` | Sections that go under the ceiling, or slats that roll up |

| `kind` of a window | How it opens |
|---|---|
| `window` | One sash that turns; two or more in a wide one |
| `slidingWindow`, `hungWindow` | Panes that slide, sideways or up and down (`panels` 1: only the lower one) |
| `awningWindow`, `hopperWindow` | The sash leans out at its foot, or in at its head |
| `tiltTurnWindow` | Turns into the room; `open` below 0 leans it in at its head |
| `louvreWindow` | Blades of glass that turn together |
| `fixedWindow` | Does not open |

`hinge` and `swing` say at which end and to which side. `open` is a share from 0 (closed) to 1, and a
list where the leaves differ, in their order along the wall:

```json
{
  "units": "m",
  "walls": [{ "id": "front", "points": [[0, 0], [9, 0]],
    "doors": [
      { "id": "D1", "kind": "doubleDoor", "middle": 1.5, "open": [1, 0.3] },
      { "id": "D2", "kind": "bypassDoor", "middle": 4 },
      { "id": "D3", "kind": "swingDoor", "middle": 6.2, "open": -0.5 }],
    "windows": [{ "id": "W1", "kind": "tiltTurnWindow", "middle": 7.8, "open": -1 }]
  }]
}
```

`model3d.open` opens and closes what is there already, and `model3d.parts` lists what moves in it and
how: see [3D from an AI](3d-with-ai.md#opening-doors-and-windows).

### Components, parts and infos

`model3d.help {"topic": "furniture"}` lists the library (about 126 components) with sizes and with the
`params` some have besides `width`, `depth` and `height`:

- `sink` = 1 puts a sink into `cabinet.base` and `kitchen.island`, `sink_x` to one side of their middle.
  A separate `kitchen.sink` needs a worktop with a hole, so prefer the parameter.
- `chaise` is the length of the long seat of `sofa.corner`; `mirror` = 1 puts it on the other side.
- `seats` is the number of chairs of `set.dining`, `set.outdoor` and `table.meeting`; these stand
  outside the size of the table.
- What hangs on a wall or from a ceiling gets its height by itself; `above` sets another.

An option that is a choice takes its word or its number: `"params": {"hair": "long"}` is the same as
`{"hair": 1}`. `model3d.components` shows the words of each in `choices`.

**What opens.** Closets, cabinets, drawers, the fridge, the oven, washing machines, the lid of a
toilet, curtains and blinds open, and lamps and screens are switched on and off:

- `open` is how far, from 0 to 1: one number for all of it, or a list with one for each part, in the
  order of `model3d.parts`. Curtains and blinds are drawn aside with 1.
- `lit` is whether its lamp or its screen is on: 1 or 0, or how bright. Lamps are on and screens are
  off when nobody says otherwise.
- `"params": {"doors": "sliding"}` gives a `wardrobe` `hinged`, `sliding` or `folding` doors, and a
  `shower` a `hinged` or a `sliding` one.

```json
{ "furniture": [
  { "id": "closet", "component": "wardrobe", "wall": "north", "along": 2, "params": { "doors": "sliding" }, "open": 1 },
  { "id": "kitchen", "component": "cabinet.base", "wall": "east", "along": 1.5, "open": [0, 0.6, 0, 0] },
  { "id": "fridge", "component": "refrigerator", "wall": "east", "along": 3.4, "open": 0.8 },
  { "id": "reading", "component": "lamp.floor", "at": [1, 2], "lit": 0 }
] }
```

What is open has an inside: shelves, clothes on their rail, plates, a light in the fridge. It is made
only while one can see it, so closed furniture costs nothing. `cabinet.display` shows what is in it
through its glass.

**People.** `person` stands at ease, `person.walking` walks (`step`: `heel down`, `passing`,
`pushing off`), `person.sitting` sits, `person.phone` looks at a telephone, `person.talking` raises a
hand, and `person.child` is one of 1.2 m. All of them have:

| Option | Values |
|---|---|
| `build` (not the child) | `average`, `slim`, `broad` |
| `hair` | `short`, `long`, `tied`, `cap` |
| `coat` | 0 or 1 |
| `bag` | `none`, `backpack`, `handbag`; who sits has it on the lap |
| `mirror` | 1 swaps left and right |

Their `parts` are `jumper`, `trousers`, `shoes`, `soles`, `hair` (with the brows), `skin`, `eyes`,
`irises`, `lips`, `coat`, `bag`, `straps`, `cap` and `phone`. Another step, build, hair, side and colour for each makes a crowd without twins:

```json
{ "furniture": [
  { "id": "p1", "component": "person.walking", "at": [2, 5], "facing": 80,
    "params": { "step": "passing", "build": "slim", "hair": "long", "bag": "handbag" },
    "parts": { "jumper": "fabric.rust", "trousers": "fabric.blue" } },
  { "id": "p2", "component": "person.talking", "at": [4, 5], "facing": "west", "height": 1.8,
    "params": { "coat": 1, "mirror": 1 } },
  { "id": "bench", "component": "bench.street", "at": [6, 5], "facing": 90 },
  { "id": "p3", "component": "person.sitting", "on": "bench", "at": [6.4, 5] },
  { "id": "guests", "component": "person.sitting", "around": "table", "count": 4 }
] }
```

`on` a seat of the library puts somebody at its front edge, looking as the seat does; `at` says where
along a bench. On anything else (steps, a wall, a planter) they sit on its top, at the edge they face.
`around` a table they have the places of the chairs, given the same `count` and `gap`. The feet stand
0.45 m under the seat. A person who sits has the origin of the chair: `at` and `facing` can also be
copied from it.

**Vehicles.** `car`, `car.taxi` (a saloon with a sign on its roof), `car.van` and `bus.city` (12 m; doors
at its right, `display.text` is its destination sign). `"params": {"lights": 1}` lights the headlights
(`lamps`), the tail lights (`lamps.rear`) and what they throw on the road. `body` is the paint.

**Streets.**

| Component | Options and parts |
|---|---|
| `signal.traffic` | `light`: `off`, `red`, `amber`, `green`. The lights look where it faces. For who sees them, the mast is at the right end of its `width` and the arm reaches to the left over the lanes, with a head every 3 m; `mirror` = 1 swaps them |
| `signal.pedestrian` | `light`: `off`, `stop`, `walk` |
| `lamp.street.tall` | 9 m, its arm reaches forward; `power` in watts of light, `white` |
| `flagpole` | `seed` gives another wave. Parts `flag`, `flag.band` |
| `barrier` | As long as its `width`, in pieces of about 2.3 m |
| `kiosk` | `lights` = 1 lights the `sign` round its roof |
| `food.cart`, `bench.street`, `hydrant`, `bollard` | |

`parts` gives materials to parts by name (`{"legs": "metal.black"}`), and `info` keeps free texts. Two
of these change the model: `patternAngle` turns the pattern of a floor or a wall (degrees), and
`"roofCut": "no"` keeps a wall from being cut by the roof over it, for a parapet or a fire wall.

### Buildings by rule

A street or a city needs buildings that are seen from outside. One entry of `buildings` makes one, with
its windows, its shops with their boards and awnings, cornices, parapet and what stands on its roof:

```json
{
  "buildings": [
    { "id": "corner", "outline": [[0, 0], [20, 0, 0.414], [28, 8], [28, 30], [0, 30]], "floors": 9,
      "material": "brick", "parts": { "bands": "concrete" }, "lit": 0.3, "blind": [[0, 15]] },
    { "id": "tower", "outline": [[40, 0], [70, 0], [70, 26], [40, 26]], "height": 146, "front": "curtain", "lit": 0.4 },
    { "id": "steps", "outline": [[80, 0], [112, 0], [112, 30], [80, 30]], "front": "grid",
      "tiers": [{ "floors": 8 }, { "height": 80, "inset": 4 }, { "floors": 3, "inset": 3, "front": "ribbon" }] },
    { "id": "behind", "outline": [[0, 90], [40, 90], [40, 120], [0, 120]], "height": 90, "simple": true }
  ]
}
```

- `outline` is any closed outline, also a concave one; the third number of a point bends the side that
  follows (0.414 is a quarter of a circle). `holes` are courtyards.
- `front` is what the storeys show: `windows` (a masonry front with a cornice), `ribbon` (bands of
  glass), `curtain` (glass with a grid of bars) or `grid` (deep piers and beams with glass behind).
- `floors` counts the storeys with the ground floor; or `height` is that of the roof, and the storeys
  are fitted to it. Instead, `tiers` lists them from the ground up: each has its `floors` or its
  `height` (rounded to whole storeys), a `front` when it is another one, and an `inset`, how far it
  stands back from the tier below, or an `outline` of its own. An inset never makes an outline that
  crosses itself: what becomes too narrow closes, and a tier can split in two.
- `ground` is `shops`, `same` (as the storeys over it) or `blind`. `awnings` is the share of the shops
  with an awning. Over the shops hang signs with words that say what they sell: letters of light before
  a dark board, or boxes of light with white letters, and here and there a small one across the pavement.
  `"names": "MOSS AND LAMP | PHARMACY | | BOOKS"` names the shops from the first side of the outline on; nothing
  between two bars is a shop without a sign, and those after the last get words of the program, none
  twice on a building while there are others.
  The signs and the awnings of a building have two colours each, by its `seed`.
- `bands` is `tiers` (a cornice at the top of every tier and a band over the shops), `floors` (one at
  every floor too) or `none`, as a curtain wall has it when nothing is said.
- `bay` is the distance from window to window; every front fits a whole number of them. `floorHeight`,
  `groundHeight`, `windowWidth`, `windowHeight` and `sill` set the other sizes.
- `parapet` is the height of the wall round the roofs (0 for none), and `plant` puts machines, and a
  water tank on a masonry building, on the last one.
- `lit` is the share of windows with light. In offices whole storeys are lit and others are left; in
  flats and hotels every room has a lamp of its own, most of them dim. Another `seed` lights other ones.
- Behind every window, lit or dark, one looks into a room that moves as one walks past: walls, lamps,
  desks, shelves, sofas, plants, now and then somebody, and blinds and curtains that are never all the
  same. `curtain` and `ribbon` have offices, `windows` mostly flats, `grid` offices or a hotel, and the
  ground floor shops full of goods. Rooms cost no triangles. No pane stands quite like the next, so
  what they mirror breaks from pane to pane.
- The glass is `window.dark`. `"parts": {"glass": "window.dark.bronze"}` tints it (`.grey`, `.bronze`,
  `.blue`, `.green`, or `window.mirror`); a glass of your own keeps the rooms with
  `{"name": "blue glass", "like": "window.dark", "ior": 2.4}`.
- `age`, 0 (when left out) to 1, is how old and lived in a building with separate windows is: the higher, the
  more air conditioners stand in the windows of its flats, and from 0.5 on houses of up to 9 storeys have fire
  escapes. Under the windows are sills, unless `bands` is `none`.
- `blind` has a point near every front without windows, such as one against a neighbour. The cornices, the
  boards of the shops and the bars end there, so that nothing goes into the house beside it.
- `simple` draws it with a fraction of the triangles, for what is far away.

Each building is one object, however many windows it has. Its parts are `wall`, `glass`, `lit`,
`lit.cool`, `lit.dim`, `frames`, `shops`, `fascia`, `signs`, `signs.2`, `letters` (the white ones),
`awnings`, `awnings.2`, `bands`, `parapet`, `roof`, `plant`, `tanks`, `coolers`,
`escapes` and `lit.shops` (shops with light); `material` is that of the walls, the bands and the parapet. A
building has at most 400 storeys and 60,000 windows. For a building one goes into, use `walls` and
`rooms`. In the program it is made with `building` (3D > Building > Building) from any closed outline of
the plan.

### Pictures on surfaces

Posters, screens, signs and paintings: `pictures` brings the files into the drawing, and each brings a
material of the same name that shows it.

```json
{
  "pictures": [
    { "name": "poster", "path": "/home/me/poster.png" },
    { "name": "advert", "path": "/home/me/advert.jpg", "glow": 3 }
  ],
  "furniture": [
    { "id": "board", "component": "picture", "wall": "south", "along": 2, "above": 1.2, "width": 1.5, "height": 1, "material": "poster" },
    { "id": "tv", "component": "tv.unit", "wall": "south", "along": 5, "parts": { "screen": "advert" } }
  ],
  "materials": [{
    "name": "mural", "like": "brick",
    "layers": [{ "kind": "picture", "picture": "poster", "size": [2, 3], "at": [1, 0.5], "amount": 0.9 }]
  }]
}
```

- PNG, JPEG and WebP, from a `path` that the program can read or as base64 `data` (also a `data:` address).
  `picture.add` brings one without a document, `picture.list {}` shows them with their size, and
  `picture.delete {"name": "poster"}` takes one out. The same name again replaces the picture everywhere.
  A name that a material of the library has is refused, for that material has other uses.
- The material fills the surface it is given to, whatever its size: the board `picture` (its `params.frame`
  is the width of the frame, at most an eighth of a side, or 0 for plain white edges, which are its part
  `frame` too), the `screen` of `tv.unit` or `screen`, the front of a sign, a wall. `shownAs`
  tells the proportions to give the surface.
- `glow` makes it shine and light what is near it: 3 for a screen, more for an advertisement in daylight.
  In the evening, when all is exposed for the dark, 0.2 to 0.5 keep its colours; from 1 on they turn pale.
- As a layer of any material it has `size` in metres (`[width, height]`, or the width alone), `at` for its
  lower left corner, `turn` in degrees, `repeat` for wallpaper, `amount`, `color` as a tint, and `speed` in
  metres a second for a band that runs. On a wall x runs along it and y is the height. A material shows one
  picture; other layers may lie over it.
- What is transparent in the file shows what is below.
- The drawing file keeps the bytes of each picture once, also when two names have the same one: at most 64
  pictures, 8 MB each and 32 MB together. They are shown with at most 1024 pixels along a side. A damaged
  picture is told by name in the `problems` of the model, and its material is plain.
- GLB, OBJ and the package for Blender get them as images, with their light.

### Letters

A sign over a shop, a name on a roof or a number on a wall is one entry of `texts`:

```json
{
  "texts": [
    { "id": "sign", "text": "THEATRE", "wall": "south", "along": 6, "above": 4.5,
      "height": 0.9, "depth": 0.15, "bold": true, "parts": { "front": "lamp.warm", "sides": "metal.black" } },
    { "id": "roof", "text": "HOTEL", "at": [12, 0.4, 9.5], "facing": "south", "height": 1.5, "spacing": 1.3 },
    { "id": "round", "text": "CORNER HOUSE", "at": [30, -8, 5], "facing": "south", "radius": 8 }
  ]
}
```

- `wall` sets them on the outside of a wall, `along` metres from its start (its middle when left out)
  and `above` the floor. On a round wall they follow it. `side` (`left` or `right`, looking along the
  wall) or `room` choose the other side, and `gap` leaves a space behind them.
- Without a wall, `at` is the foot of the last line at the back of the letters, its third number the
  height over the floor, and `facing` the side they are read from. Letters that end up inside a wall
  are told in `advice`.
- Along the line that point is the middle, or an end with `align`: `left` or `right`.
- `height` is that of a capital letter (0.3 m when left out) and `depth` how far they stand out (a
  fifth of the height).
- `font` is one the program has: `Liberation Sans` (the usual one), `Liberation Serif`,
  `Liberation Mono`, or a font loaded into it; `bold` and `italic` pick its other faces. A font that is
  not here is told in the notes of the scene, and another one draws the text.
- `spacing` 1.2 sets the letters wider. A line break in `text` starts another line.
- `radius` bends the line round a front: that of the wall for a round building, and below zero (`-8`)
  on the inside of a round room. With `wall` it is known. A line longer than its circle is refused.
- The parts are `front` and `sides`. A material with `emission` makes letters that shine.

The letters keep their curves and their holes, are solids like any other object (they can be moved,
cut, joined and exported) and are stored as text, so that what they say can change later. In the
program they are made with `text3d` (3D > Solids > 3D Text).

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
- `advice` never stops anything. It names things too big or too small for the library, which no view
  shows, furniture in walls or in other furniture, doors that are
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

The plan needs no layers that say what is what: a sheet that came in from a PDF is read by its shapes.
Filled areas, outlines and pairs of lines that hold together as a network of walls are walls; an arc with
a leaf is a door, lines through the thickness of a wall are a window; furniture is known by the outlines in
an outline, its size, what stands beside it and the room. Of several views on a sheet the ones with rooms
are plans, whatever their title. A box right before an outside door is a step, and boxes of its size that
go on from it are the slabs of a path. Equal filled boxes in rows both ways are columns and no pieces of a
wall, and a window goes past one that stands in it. A box with a border all round is a rug when something
stands on it. What is not certain stays lines and is told in `unsure`:
`{what: "wall" | "thing", likely, line, length, thickness, handles, reason}`, lengths in metres.

`assumptions` says what is made although the plan does not draw it, or not so: the lamps, the cabinets on
the wall over a worktop, the sliding doors of a closet or a shower that has no room before it for doors
that swing, and how many outlines stay lines. `warnings` says which rooms have walls that do not close, with
the place of the gap: no floor is made there, but it stays indoors and keeps its furniture. It also says which
doors and windows have no closed room on either side, because a wall was not read.

Once there is a building, the flat filled areas of its plan are ink and are not shown in 3D: those within
the plan, and of a PDF sheet its title and legend too. Areas drawn elsewhere, or with an elevation or a
thickness, are surfaces as before.

### When the recognition is wrong

`model3d.plan.say` takes the word of a person or an AI. It is kept with the plan, holds whenever the plan
is read again and is undone like anything else.

```text
model3d.plan.say {"handles": ["2A1", "2A2"], "is": "sideboard", "alike": true}
model3d.plan.say {"line": [[2500, 0], [2500, 4000]], "thickness": 0.1, "is": "wall"}
model3d.plan.say {"handles": ["2A1"], "forget": true}
```

`is` is `wall`, `door`, `window`, `passage`, `nothing`, or a component of `model3d.catalogue` by its id or
a usual word in the languages of plans. `alike` says it of the same shape elsewhere on the plan too, turned
and mirrored. `line` means a wall by its place, as `unsure` gives it, because a line of a plan often
belongs to more than one wall. Without parameters it lists what was said; `"forget": "all"` starts afresh.
A model that follows its plan changes in the same step, any other with `model3d.update`.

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
be done, in plain words. What the plan does not say and the recognition only chose (how a plant
grows, how strong a lamp is, the views of a room) is kept as it is without asking. Any option of `model3d.fromPlan` given here replaces the remembered one.
It is one undo step, and none when there is nothing to do.

`model3d.follow {"on": true}` keeps the model up to date by itself, in the undo step of the command
that changed the plan. It is kept in the drawing and off at first. A model made before drawings
kept these data is taken over by its first update: what is in it stays as it is and follows the
plan from there on.

### Moving, turning and sizing

What the handle on the selection does when it is let go is one command each, for programs as well.
Lengths are in drawing units, angles in degrees, and each is one undo step:

| Command | What it does |
|---|---|
| `3dmove {"handles": [...], "by": [x, y, z]}` | Moves by that much. `from` and `to` instead of `by` go from a point to a point |
| `3drotate {"handles": [...], "angle": 90, "at": [x, y, z], "axis": "z"}` | Turns about an axis through a point |
| `3dscale {"handles": ["2F"], "side": "+x", "length": 1800}` | Makes one object so long along its own axis; the opposite side stays where it is |
| `opening.edit {"wall": "2A", "index": 0, "by": 300, "up": 0}` | Slides a door or window along its wall, and up. It stays in its wall |
| `camera.edit {"handle": "31", "from": [x, y, z], "to": [x, y, z]}` | Places a camera, or the point it looks at |
| `model3d.tour.change` with `{"do": "set", "keys": [2], "position": [x, y, z]}` | Places a stop of a tour |

`"along": true` with the first three does what the person at the handle gets: what stands on an object
or hangs on it goes with it, and walls joined to a moved wall keep their corner. The answer names
them in `along`. Without it exactly the objects named change. `copy` in `3dmove` and `3drotate` leaves the originals.

An object that came from the plan stays in step with it: moved in the model, what it was made from
is moved in the drawing by the same amount and in the same undo step, and the next
`model3d.update` or `model3d.follow` does not put it back. Where a wall was moved, the rooms beside it
have another shape: their floors and ceilings follow with that update, or at once while
`model3d.follow` is on.

### Storeys

The plans of a building of several floors stand side by side on the sheet. Which one is which
storey, how high each one is and what stands over what is data of the drawing: it is saved with it,
undone and redone with it, and never drawn. The recognition only proposes it.

`model3d.storeys {}` lists the storeys. Each value has who stated it (`plan`: read from the plan,
`accepted`: the proposal was accepted, `decided`: somebody set it), how sure the reading is and why:

```json
{
  "id": 1, "name": "GROUND FLOOR", "used": true, "order": 0, "floor": 0, "height": 3, "repeat": 1,
  "area": [[0, -2400], [10000, 8900]], "align": null, "parts": [], "levels": ["GROUND FLOOR"],
  "stated": { "height": { "by": "plan", "sure": 0.95, "why": "+0.00 is written in its rooms and +3.00 in \"LEVEL 2\"",
              "reasons": [{ "code": "height-between", "params": { "low": 0, "lowIn": null, "high": 3, "highIn": "LEVEL 2" } }] } }
}
```

- `order` counts from the ground storey: 0 that one, 1 the next above, -1 the basement.
- `floor` is its finished floor and `height` goes from it to the next one, in metres unless `units` says
  otherwise. They depend on each other: changing a height moves what is above it (and below the
  ground, what is below it).
- `repeat` is how many equal storeys its plan stands for.
- `align` says that the point `here` of its plan stands over the point `there` of the plan below.
- `parts` are rooms with a floor level of their own: a split level.

What the plan does not say clearly is a question, asked before anything is built:

```json
{
  "id": "height:1", "about": "height", "storey": 1, "name": "GROUND FLOOR", "sure": 0.4,
  "text": "How high is \"GROUND FLOOR\" from floor to floor?", "why": "a usual height: the plans do not say it",
  "options": [{ "text": "3.00 m", "proposed": true, "answer": 3, "command": { "id": "model3d.storeys.set", "params": { "storey": 1, "height": 3 } } }]
}
```

`model3d.fromPlan` and `model3d.update` refuse to build while a question is open. Give
`"answers": {"height:1": 3.2}` (the `answer` of an option, another value, or `{"option": 1}`), or
`"accept": true` to take what is proposed; that is recorded too.

| Command | What it does |
|---|---|
| `model3d.storeys.propose {}` | Reads the plans and keeps their storeys; takes `answers`, `accept`, the reading options of `model3d.fromPlan`, and `fresh` to forget what was decided |
| `model3d.storeys.set {"storey": 1, "height": 3.4}` | Sets any value: `name`, `used`, `floor`, `height`, `repeat`, `area`, `align`, `parts`; `reset` gives values back to the plan |
| `model3d.storeys.add {"area": [[x, y], [x, y]]}` | One more storey, `above` or `below` another |
| `model3d.storeys.remove {"storey": 2}` | Out of the model; its plan stays |
| `model3d.storeys.reorder {"storeys": [2, 1, 3]}` | All from the bottom up; or one storey `above` or `below` another; or which one is on the `ground` |
| `model3d.storeys.repeat {"storey": 2, "times": 5}` | A typical storey |
| `model3d.storeys.align {"storey": 2, "match": true}` | By the walls of both plans, or by the points `here` and `there` |
| `model3d.storeys.accept {}` | Takes what is proposed for the open questions; `everything` settles every value as it is |

A storey is told by its number or its name. A value that was set or accepted is never guessed
again: not by an update, not while the model follows the plan. Changing a storey does not change
the model that was made before: `model3d.update {}` does, in one undo step.

### Checks

`model3d.check {}` tells what is wrong with the building. `model3d.fromPlan`, `model3d.update` and the
model that follows its plan tell it too, after every build; only `same-place` is looked for by
`model3d.check` alone.

```json
{
  "findings": [{
    "id": "stair-short:11E", "kind": "stair-short", "code": "stair-short", "severity": "error",
    "message": "The stair of \"GROUND FLOOR\" climbs 3.00 m and ends 0.20 m under the floor of \"LEVEL 2\".",
    "params": { "level": "GROUND FLOOR", "to": "LEVEL 2", "climbs": 3, "by": 0.2 },
    "suggestion": "Make it as high as the floor it leads to, with as many steps as it needs.",
    "storey": 1, "level": "GROUND FLOOR", "at": [4950, 7200, 3000], "handles": ["2F"], "sources": ["11E"],
    "command": { "id": "model3d.set", "params": { "handles": ["2F"], "patch": { "shape": { "height": 3200, "steps": 19 } } } }
  }],
  "errors": 1, "dismissed": [], "clean": false
}
```

| Kind | What it finds |
|---|---|
| `outdated` | The plan or its storeys changed after the model was made |
| `unsupported` | Walls and columns with nothing under them |
| `misaligned` | A storey that would stand better over the one below somewhere else |
| `stair-short`, `stair-nowhere` | Stairs that end under or over the floor they lead to, or lead to none |
| `stair-opening`, `stair-headroom` | No opening in the floor over a stair, or less than 2 m over a step |
| `slab-missing`, `roof-missing`, `slab-overlap` | Rooms without a floor or without anything over them, floors or roofs in each other |
| `level-mark` | A floor that contradicts the level written on the plan |
| `opening-height` | Openings above their wall, and doors that are too low |
| `two-plans`, `no-plan` | Two plans in the area of one storey, a storey without a plan |
| `shaft`, `riser` | Shafts and upright pipes that do not go on in the next storey |
| `door-blocked` | A door, or a leaf or drawer of furniture, that hits a wall or something else on its way |
| `door-stair` | A door that opens over the steps of a stair |
| `doors-meet`, `door-way` | Two doors that hit each other, and one that stands before another when it is open |
| `window-escape` | A bedroom nobody gets out of through a window: a leaf that opens at least 0.5 m by 0.6 m, 0.53 m² in all, with its sill at most 1.12 m over the floor |
| `sign-white` | Bright light in one colour without a `glow` layer, which pictures show white |
| `maybe-wall`, `unknown-shape` | Lines that may be a wall, and outlines of the size of a piece of furniture that nothing names |
| `room-area` | A room whose walls enclose more than 5 % more or less than the area written in it |
| `same-place` | Faces of two objects in one plane, or nearer than 1 mm, on 250 cm² or more, that are both seen and look different |

Of two faces in one place BidCad always shows the same one: what is put on others before what carries
them (a rug before the floor), then the smaller object, then the later one. Other programs that open the
model may flicker there, so it is better to keep them 3 mm apart, which is what `command` does. An
object that shows on both sides of another, such as a door as thick as its wall, is cut out of it.

`command` corrects it and is ready to run; it is null when somebody has to decide. `answers` is there when
only somebody who knows the plan can say what a shape is: run its `id` with its `params` and one `is`; the
likely ones are listed first. A finding
that is right as it is can be dismissed: `model3d.check.dismiss {"finding": "...", "reason": "..."}`. It
is kept in the drawing with its reason, comes back when what it came from changes, and
`model3d.check.restore` tells it again.

`code` and `params` say the same as the sentence beside them, for an interface in another language:
lengths are metres, areas square metres. Questions, their options, their reasons and the
`conflicts` of an update have them too.

These checks look at the shape of the model. **They do not replace the structural calculation of an
engineer.** Findings and questions are never part of the drawing: no plot, picture, DXF, DWG or 3D
file has them.

## Living materials

A material keeps its base (colour, roughness, pattern) and can have up to six `layers` on it: what lies
on the surface, wears it down or moves over it. A layer is data that one fixed program reads, so nothing
is compiled and a changed number shows at once. What is left out comes from its kind, so
`{"kind": "moss"}` is whole, and so is the text `"moss"`.

```json
{
  "materials": [{
    "name": "garden wall", "like": "brick",
    "layers": [
      { "kind": "stains", "amount": 0.4 },
      { "kind": "moss", "amount": 0.6, "mask": { "by": "ground", "from": 1.2, "to": 0 } },
      { "kind": "wet", "amount": 0.7, "speed": 0.8 }
    ]
  }]
}
```

- The list goes from the bottom up: water after moss lies over the moss.
- `amount` 0 to 1 is how much there is, `scale` the size of its features in metres, `seed` another
  arrangement of the same, `height` its relief in metres. `color`, `roughness`, `metallic` and `blend`
  (`mix`, `multiply`, `screen`, `add`) say what it does to what is below.
- `mask` says where: `by` `height`, `slope`, `edge`, `noise` or `ground`, nothing at `from` and all of
  it at `to`. Dust, snow, wear, streaks and puddles already know their places.
- `space` `object` moves with the object; `world` runs on from one object to the next.
- `speed` moves water, rain, neon and screens with the time of the view, of a video and of
  `render3d {"time": 2.5}`. The same moment always gives the same picture.
- `room` is a look through a window into a room that is not modelled: one every `scale` metres of a pane,
  and one for each window of `buildings`. `emission` and `emissionStrength` are the light in the rooms;
  without it they are dark and seen by daylight. `color` tints the glass, and with `height` above 0 they
  are shops full of goods.
- `glow` and `screen` need a base that gives light (`emission`, `emissionStrength`). However bright a
  sign, a screen or a room is, who looks at it sees its colour and not a white spot, and what it lights
  gets all of its light. `amount` of `glow` is how deep it pulses: `{"kind": "glow", "amount": 0}` is a
  steady sign. Lamps do without the layer.
- `on: false` hides a layer and keeps its values.

The pictures of `render3d` and of videos, on the processor and on the graphics card, and the interactive 3D
view take the layers from the same rules, so moss grows in the same places in all of them. The 3D view keeps
its speed by lighting them more simply: windows are glass with their light and no room behind it, lamps do not
shine in puddles, brushed metal bends its reflection
instead of drawing it out, only the sun and the sky shine through leaves and curtains, drops do not bend what
is behind a pane, glass has no worn edges, and the endless ground (`settings.groundMaterial`) shows without
its layers: draw a floor or a site where they matter. All patterns fade to
their mean before they are finer than a pixel, so nothing sparkles far away.

`material.layer.kinds {}` lists every kind with its usual values and ranges, and `model3d.help
{"topic": "materials"}` tells the same in words. Beside the document there are `material.layer.add`,
`.set`, `.move` and `.remove`, where `layer` is a place from 0 or a kind, and `null` puts a value back
to the usual one. `material.describe {"text": "old wet brick with moss", "name": "wall"}` makes the
layers from words by fixed rules, and says which words it did not know.

The base has five more properties: `sheen` (cloth), `anisotropy` (brushed metal, -1 to 1), `thin`
(light through leaves, curtains and lamp shades), `coatRoughness` and `iridescence`. Looks to start
from, as `like` or as they are: `asphalt.wet`, `asphalt.puddles`, `paving.wet`, `floor.oak.worn`,
`marble.touched`, `steel.brushed`, `steel.rusty`, `paint.car.flakes`, `fabric.linen`, `fabric.velvet`,
`curtain.sheer`, `glass.misted`, `glass.rain`, `neon.pink`, `neon.blue`, `screen.scrolling`,
`window.lit`, `window.lit.cool`, `window.lit.dim`, `shop.lit`, `window.dark` (also `.grey`, `.bronze`,
`.blue`, `.green`), `window.mirror`, `brick.mossy`, `brick.old.wet`, `concrete.weathered`, `wood.painted.worn`, `snow`, `pool.water`,
`earth.dry`, `pearl`.

## Pictures and drawings

- `render3d {"view": "exterior"}` (or `interior`, `top`, `current`, or `"camera": "view"`) returns a PNG
  as base64 `data`, or writes it to `path`. `width`, `height` and `samples` come from the scene when they
  are left out; `time` is the moment in seconds for what moves. Where the program cannot make pictures it
  says how to get one.
- A picture has exactly the pixels that were asked for: up to 16,384 on a side and 150 million in all (A0 at
  300 dots per inch); more is refused, never made smaller. One that needs much memory is made in parts, which
  takes a little longer and gives the same picture. The Render palette does so too, on any computer.
- A camera keeps how wide it sees. A picture or film narrower than 4:3, for example 1080 x 1920, takes
  the middle of that view, as tall as a 4:3 picture: it does not add sky and ground. Of the 3D view it
  takes the middle of what the view shows. Files for Blender and GLB do the same.
- `model3d.views {}` draws a plan and four elevations beside the model, as ordinary lines on layers
  that start with `3D-View`. `{"line": [[x, y], [x, y]]}` cuts a section, `"level": "all"` draws every
  storey, and `{"sheet": "House", "scale": 50}` puts the drawings on a layout at 1:50. Drawing a view
  again replaces the old one in its place. These lengths are in drawing units.

### Colour of the pictures

A picture keeps its light, so what a photographer does after taking it happens without rendering
again: in the 3D view, in finished pictures and in videos. It is kept with the drawing, or with a
camera or an animation whose pictures should look different, and is one undo step.

- `render.grade {"contrast": 10, "temperature": 8}` sets what it names and leaves the rest.
  `"add": {"contrast": 5}` adds to what is there. `"words": "warmer, a little more contrast"` (or
  "más cálido, menos color") does it in words. `"grade": {...}` is a whole one, `"reset": true` removes it.
- `"target": "Sofa"` is a camera or an animation; without it all pictures that have none of their
  own change. `"copyTo": "all"`, or names of cameras, gives them the same.
- `render.look {"look": "warm evening", "amount": 70}` takes a ready-made look of the picture; what `render.grade`
  sets is added to it. Without a name it lists the looks with what they do.
- `render3d` takes `grade` and `look` for one picture only, and `"automatic": true` measures exposure
  and white from the picture; its answer has the grade that came out, to be kept with `render.grade`.

In the document they are `"render": {"grade": {...}, "look": "natural"}`, and the same two fields of a
camera. A `grade` in a document is a whole one: what it does not name is not done. With nothing set
a picture is exactly what the renderer makes.

| Adjustment | Range | |
|---|---|---|
| `exposure` | -5 to 5 | Brighter or darker, in stops |
| `contrast` | -100 to 100 | Distance between dark and bright |
| `highlights` | -100 to 100 | Bright parts; under 0 brings back a view or a sky that is too bright |
| `shadows` | -100 to 100 | Dark parts; over 0 opens them |
| `whites` | -100 to 100 | The brightest tones |
| `blacks` | -100 to 100 | The darkest tones; under 0 makes them deeper |
| `temperature` | -100 to 100 | Under 0 cooler (blue), over 0 warmer (orange) |
| `tint` | -100 to 100 | Under 0 greener, over 0 more magenta |
| `saturation` | -100 to 100 | Strength of all colours; -100 is black and white |
| `vibrance` | -100 to 100 | Strength of the pale colours; skin and wood stay natural |
| `shadowsAmount` | 0 to 100 | How much of `shadowsColor` the dark parts take |
| `lightsAmount` | 0 to 100 | How much of `lightsColor` the bright parts take |
| `sharpness` | 0 to 100 | Clearer edges and textures |
| `glow` | 0 to 100 | Light round lamps, windows and signs |
| `vignette` | -100 to 100 | Darker corners; under 0 brighter ones |
| `grain` | 0 to 100 | Grain of film |
| `softness` | 0 to 100 | A soft lens, most in the corners |
| `shadowsColor`, `lightsColor` | `#rrggbb` | The colours of the two above |
| `curve` | up to 16 points `[from, to]`, 0 to 1 | From the brightness of the picture to that wanted |
| `lookAmount` | 0 to 100 | How much of the look; 100 when it is left out |

| Look | |
|---|---|
| `natural` | A little more depth and colour; right for nearly everything |
| `clean architecture` | Pure whites, calm colours, crisp lines |
| `real estate bright` | Open, light and friendly rooms |
| `magazine` | Muted colours, warm light, soft dark tones |
| `nordic calm` | Pale, even and quiet |
| `warm evening` | Lamplight and the last sun |
| `golden hour` | Low sun over everything |
| `blue hour` | Deep blue dusk with warm windows |
| `neon night` | Signs and lamps that shine in deep darks |
| `winter` | Cold clear air |
| `soft film` | Gentle contrast and faded darks |
| `cinema` | Teal darks against warm light |
| `vivid` | Strong clear colours |
| `high contrast` | Deep darks and bright lights |
| `black and white` | Without colour, full of depth |
| `warm black and white` | Without colour, on warm paper |

## Limits

A document may have 20,000 entries; send more in parts. Coordinates and sizes must be finite and
within the range of the drawing. Anything else is refused with the path of the entry, and the
drawing stays as it was.

## Cameras that move

Cameras that move are not part of the building document: they are tours, kept in the same drawing and
made with their own commands. `model3d.apply` and `model3d.read` leave them as they are. See "Camera
tours" in [3d-with-ai.md](3d-with-ai.md): `model3d.tour.film` makes a short film of a building in one call,
`model3d.tour.build` one in which the model builds itself,
`model3d.tour.new` takes the keys of an animation, and `model3d.tour.change` changes them.
