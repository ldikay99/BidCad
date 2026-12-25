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
| `model_storeys` | Which plan is which storey, how high each one is and why: list, answer the questions, change, repeat, align |
| `model_check` | What is wrong with the building, and faces of two objects in one place that would flicker in other programs; `correct` runs the commands that correct it, `dismiss` keeps one with a reason |
| `model_apply` | Makes or changes the building from one document; `dryRun` first |
| `model_read` | The model as the same document, whole or in parts |
| `model_list` | One line per 3D object, filtered and paged |
| `model_schedule` | Doors, windows, rooms with areas, furniture, materials, services |
| `model_render` | A picture, returned as an image with its camera and size |
| `model_export` | GLB, Blender package, OBJ or STL, saved to a path or returned |
| `model_views` | Plans, elevations, sections and axonometric drawings of the model |
| `model_video_preview` | A camera tour at a glance: three small pictures of every shot on one sheet, and what is wrong with a shot |
| `model_video` | An MP4 video of a camera tour, saved to a file; a job that can be asked about and stopped |

The working loop: `model_help`, `model_apply` with `dryRun`, `model_apply`, `model_render`, correct
what `problems` and `advice` name, `model_export`. A floor plan starts with `open` and
`model_from_plan` instead. Drawing files are opened and saved with `open` and `save`. A plan can also come
from a PDF: `execute` with `pdf.import`, and `model3d.plan.say` where a shape was read wrong or is in doubt.

For surfaces that look lived in, name a look of the library (`asphalt.puddles`, `brick.mossy`,
`floor.oak.worn`), or put layers on any material: `{"name": "wall", "like": "brick", "layers": ["stains",
{"kind": "moss", "amount": 0.5}]}` in the document. `execute` with `material.describe` and `{"text":
"old wet brick with moss", "name": "wall"}` writes the layers from words, and tells which words it did
not know. Every kind and field is under [Living materials](3d-model-document.md#living-materials).
`model_render` takes `time` in seconds for water, rain and signs that move.

### For another program of the same computer

`scripts/control.py serve` keeps one `bidcad-cli mcp` running and offers its tools over HTTP at
`http://127.0.0.1:47320/mcp`, so that the drawing stays open between calls. It answers this computer only,
wants the key of `~/.config/bidcad/control.key` as `Authorization: Bearer …`, and refuses web pages. The key
is made at the first start; who has it can open and save files as the user does.

```sh
python3 -I scripts/control.py status
python3 -I scripts/control.py tools model_render
python3 -I scripts/control.py call execute '{"command": "circle", "params": {"center": [0, 0], "radius": 5}}'
```

All its clients work on the same drawing, one request after the other. It is not the drawing of the browser:
save it to a file and open that file there. When the program ends, the service starts it again with an empty
drawing.

### A building of several floors

`model_storeys` → answer its questions → `model_from_plan` → `model_check` → `correct` → `model_render`.
What the plan does not say is asked before anything is made, and what was answered or set is kept in
the drawing and never guessed again.

This is a real run, with the lists of rooms and assumptions left out (`…`). The two plans of the
sheet do not say how high the storeys are, and the storey above is put 0.60 m beside its place on
purpose, to see the checks answer.

```text
> open {"path": "house.dxf"}

> model_from_plan {}
The plan does not say everything about its storeys, so nothing was built yet. [height:1] How high
is "GROUND FLOOR" from floor to floor? Proposed: 2.95 m. Why it is asked: a usual height: the plans
do not say it. Answer with `answers`, for example {"height:1": {"option": 0}}, or with the
model3d.storeys commands; or say `accept: true` to take what is proposed.

> model_storeys {"action": "accept", "answers": {"height:1": 3.2}}
2 plans are storeys, from the bottom up: "GROUND FLOOR" at 0.00 m, 3.20 m high; "LEVEL 2" at 3.20 m,
2.95 m high.
- 1 GROUND FLOOR: floor 0 (the heights of the model count from the ground floor, 100 % sure),
  height 3.2 (decided)
- 2 LEVEL 2: floor 3.2 (3.20 m over the floor of "GROUND FLOOR", 100 % sure), height 2.95 (a usual
  height: the plans do not say it, 65 % sure)

> model_storeys {"action": "align", "storey": 2, "here": [20000, 0], "there": [600, 0]}
…

> model_from_plan {}
The plan became 66 3D objects: 12 walls, 5 doors, 12 windows, 6 rooms. VIEW3D shows the model.
2 findings to look at: model3d.check lists them.
Findings (2):
- [unsupported:131] error: The wall "Wall 8" of "LEVEL 2" has nothing under it: no floor, no wall
  and no column. -> Look whether the storey is where it belongs, or give it a wall, a column or a
  floor below.
- [misaligned:2] warning: "LEVEL 2" does not line up with the storey below: 47 % of its walls stand
  over walls, and it would be 100 % if it were 0.60 m to the left on the sheet. -> Move the storey
  there, or dismiss this if it is meant to be so.
    corrected by: model3d.storeys.align {"here":[20000.0,0.0],"storey":2,"there":[0.0,0.0]}
…

> model_check {"correct": "all"}
Nothing was found. These checks look at the shape of the model. They do not replace the structural
calculation of an engineer.
Corrected (2):
- [misaligned:2] model3d.storeys.align {"here":[20000.0,0.0],"storey":2,"there":[0.0,0.0]}
- [outdated] model3d.update {}

> model_check {}
Nothing was found. These checks look at the shape of the model. They do not replace the structural
calculation of an engineer.
```

Questions and findings are answers only: they are never in the drawing, in a plot, in a render or in
an exported file. A finding that is meant to be so is dismissed with a reason
(`{"dismiss": "misaligned:2", "reason": "the upper storey stands out over the garden"}`) and comes
back when what it comes from changes.

Every answer has a short readable text; the result is also in `structuredContent` (`model_help` and
`model_render` answer with content only). A wrong
argument is a tool error that names the field; a wrong entry of a building document is one of the
`problems`, with its path, and the other entries are made.

A render stops when the client cancels the request (`notifications/cancelled`) or shortly after it
closes the input. So does a command that plans a tour, a flight or a film: the drawing is then as it was
before it. Limits of one picture for an agent: 2048 x 1152 pixels in `model_render`, 4K
and 1024 samples through `render3d`, 10 minutes, half the processor threads. What is above them is refused and
never made smaller; the Render palette and `bidcad-cli render` make larger pictures. The environment
variable `BIDCAD_RENDER_THREADS` sets the number of threads.

The colour of a picture changes without rendering it again. `model_render` takes `grade`
(`"warmer, a little more contrast"` or numbers), `look` and `automatic` for one picture, and says which
grade it has; `execute` with `render.grade` or `render.look` keeps one in the drawing, for all pictures
or for one camera. See [Colour of the pictures](3d-model-document.md#colour-of-the-pictures).

A server that offers these tools installs the renderer with its own limits
(`bidcad_mcp::render::install(RenderLimits::server())`), calls each tool from a blocking task and
sets the cancel flag of `bidcad_mcp::render::watched` when its client goes away.

## Camera tours

A tour is a path of cameras kept in the drawing (layer `3D-Cameras`, never plotted). Each of its
stops has a position, a target, a lens, the seconds to the next stop and an optional pause; the
camera goes smoothly from one to the next. Every tour is made and changed with commands:

| Command | What it does |
|---|---|
| `model3d.tour.rooms` | A walk through all the rooms, or the named ones, opening the doors on the way |
| `model3d.tour.orbit` | Once around the building, or around the objects of `around` |
| `model3d.tour.cameras` | From saved camera to saved camera, round whatever stands between them |
| `model3d.tour.new`, `.edit`, `.delete`, `.list` | A tour of your own stops |
| `model3d.tour.addstop`, `.editstop`, `.movestop`, `.deletestop` | One stop |
| `model3d.tour.check` | What the camera would go through, with the command that corrects it |
| `model3d.tour.route` | Corrects one stretch: through the doors, or around the building |
| `model3d.tour.path` | The exact camera of every image at a number of images a second |
| `model3d.tour.flight` | One take that flows: down from outside like a drone, in by the door, through the rooms, out into the garden and a look back at the house |
| `model3d.tour.build` | A film in which the plan is drawn with light and the model builds itself, then a flight through it or once around it |
| `model3d.tour.film` | A short film of the building: 6 to 10 shots with cuts, outside and in the best rooms |
| `model3d.tour.shot` | One ready-made shot of an object, a room, the building or what the view shows |
| `model3d.tour.keys` | The tour as an animation: every key with its time, the shots, the tracks |
| `model3d.tour.change` | Changes keys and tracks by their time, all of them in one undo step |
| `model3d.tour.curves` | The values of the animation at equal times: place, look, lens, speed, light |
| `model3d.tour.sheet` | Three small pictures of every shot with their times, and what is wrong with it (`model_video_preview`) |
| `model3d.tour.video` | The video of a tour as a file (`model_video`, and `bidcad-cli 3d video`) |

```json
{ "name": "Visit", "stops": [
  { "from": [2000, 1000, 1600], "to": [4000, 1000, 1600], "seconds": 4 },
  { "from": [6000, 1000, 1600], "to": [8000, 1000, 1500], "lens": 24, "pause": 1 } ] }
```

Your stops are never changed on their own: an answer with `ok: false` has `findings`, and each has
a `fix` to run. Lengths are drawing units. The "Camera Tours" palette of the 3D view plays the
tours, records a walk and exports videos, as MP4 or WebM: the kind that is chosen, and a browser that cannot make
it says so before the video begins.

### A video as a file

No browser and no window are needed. The images are drawn on the graphics card by the same code as the 3D
view, or by the processor where there is no card (`drawnWith` says so, and it is much slower):

```json
{ "path": "/home/me/house.mp4" }
{ "tour": "Evening", "path": "/home/me/phone.mp4", "quality": "high", "shape": "9:16", "fps": 60 }
{ "job": 1 }
{ "job": 1, "stop": true }
```

| `quality` | What it is for | Left out |
|---|---|---|
| `draft` | The way of the camera, in seconds: 720p, plain colours | patterns of materials, shadows, reflections, soft light, blur of lens and movement |
| `fast` (default) | 1080p with colours, materials and shadows, for most videos | dark corners, glow, motion blur, real reflections, light from walls |
| `high` | All that the 3D view can show | real reflections, light from walls |
| `realistic` | Every image as a finished picture | nothing; only in the 3D view for now |

How long each takes on this computer is known before it begins: `model_video { "tour": "Evening", "estimate": true }`
makes a few images of `draft`, `fast` and `high` (or only of `quality`) from all along the tour, writes no file, and
answers the seconds, for a computer as busy as it is then, and what each leaves out. The video card of the 3D view does the same for the quality one chooses.

`size` (720p to 4k), or `width` and `height`, `shape`, `fps` (24, 30, 60) and a part of the tour (`from`, `to`)
can be chosen with each. `model_video` comes back after 20 seconds at most (`wait` changes it) with the
video or with its job, the images done and the seconds left. One video is made at a time, from the drawing
as it was when it was asked for; the other tools work meanwhile. The file gets its name when it is complete:
a video that is stopped or fails leaves nothing and does not touch an older file.

On the command line: `bidcad-cli 3d video house.dxf --out house.mp4`, and `--estimate` in place of `--out`
(`3d video --help`).

The file is MP4 with H.264, which plays everywhere. The program `ffmpeg` writes it and must be installed on
the computer; `BIDCAD_FFMPEG` says where it is when it is not on the path. Without it a video is refused at
once. `writtenWith` says what did the work: the video circuits of the graphics card where they work (nothing
for the processor to do), else the processor.

### Look before the video is made

`model_video_preview { "tour": "Evening" }` returns one picture: three small images of every shot with its
number, name and times; a long shot has more. A shot with something wrong has a red caption, and its
`findings` say what and when, with what to do: the camera goes through something, looks at a bare wall or only
at the sky, shows only grass and the wall of the plot for a while, has something right before the lens, goes or
turns too fast. `shots` shows only some of them, and `shape` is that of the video:
`"9:16"` for an upright one.
On the command line the same sheet is `bidcad-cli 3d video house.dxf --out sheet.png`.

### From words to a file

A request for a film is answered in four steps: make the tour, look at it (`model_video_preview`), correct what
is wrong, make the video (`model_video`). Every call below is a tool with its arguments; commands go through
`execute`. First open the drawing: `open { "path": "/home/me/house.dxf" }`. The name of a room may be said in part
("kitchen") or in another language ("cocina"); of an open living room with its kitchen the shot is then of what
stands there: the island, the sofa, the dining table.

**"Make me a film of the house: outside, then the living room, cut to the kitchen, slow and at evening light.
Quick, 1080p."** Each shot is one call; the next one begins with a cut.

```
execute { "command": "model3d.tour.shot", "params": { "new": "Evening", "kind": "crane", "of": "building", "seconds": 7 } }
execute { "command": "model3d.tour.shot", "params": { "tour": "Evening", "kind": "slide", "room": "Living", "seconds": 7 } }
execute { "command": "model3d.tour.shot", "params": { "tour": "Evening", "kind": "pushIn", "room": "Kitchen", "seconds": 7 } }
execute { "command": "model3d.tour.change", "params": { "tour": "Evening", "changes": [
  { "do": "track", "channel": "sunAltitude", "keys": [ { "time": 0, "value": 9 }, { "time": 21, "value": 3 } ] } ] } }
model_video_preview { "tour": "Evening" }
model_video { "tour": "Evening", "path": "/home/me/evening.mp4", "quality": "fast" }
model_video { "job": 1 }
```

**"One take of 15 seconds, like a drone, from the street through the house into the garden."** One call makes
it; `through` and `to` name rooms when the person does.

```
execute { "command": "model3d.tour.flight", "params": { "name": "Flight" } }
model_video_preview { "tour": "Flight" }
model_video { "tour": "Flight", "path": "/home/me/flight.mp4" }
```

**"A walk through the house that ends with a view from outside, upright for the phone. Show me a draft first."**
A walk, then a shot after it: a mix of both.

```
execute { "command": "model3d.tour.flight", "params": { "name": "Phone", "style": "walk", "seconds": 40 } }
execute { "command": "model3d.tour.shot", "params": { "tour": "Phone", "kind": "pullOut", "of": "building" } }
model_video { "tour": "Phone", "path": "/home/me/draft.mp4", "shape": "9:16", "quality": "draft" }
model_video { "tour": "Phone", "path": "/home/me/phone.mp4", "shape": "9:16", "quality": "high" }
```

"Make it slower" is `model3d.tour.edit { "tour": "Phone", "seconds": 60 }`. A flight can also be planned anew with
more time, `model3d.tour.flight { "tour": "Flight", "seconds": 25 }`: it goes where it went before, and only what is
given changes. `model3d.tour.rooms` goes through every room; with fewer `seconds` than that takes it leaves out the
least interesting ones, and rooms that you name take the time they need: `inTime` in its answer says which.
"Leave out the bathroom" is `model3d.tour.keys` to find the numbers of its shot, and `model3d.tour.change` with
`delete`.

### A film

The quickest way to something worth showing is `model3d.tour.film {}`. It looks at the building from
every place where a camera can stand, measures each picture (how much of it is bare wall, what is in
the way, how deep it is, what there is to see) and makes slow moves of 3 to 5 seconds from the best
places. `model3d.tour.shot { "kind": "slide", "room": "Kitchen" }` adds one shot to it:

| Kind | The camera |
|---|---|
| `slide` | goes sideways, near and far move apart |
| `pushIn`, `pullOut` | goes slowly towards the subject, or away from it |
| `reveal` | comes from beside it until it is in the picture |
| `halfOrbit` | goes round it in a part of a circle |
| `rise` | goes up and keeps looking at it |
| `crane` | goes up or down and towards it |
| `follow` | goes along at walking pace |
| `still` | does not move |

### One flight in one take

`model3d.tour.flight {}` is the way to a film that moves: 15 seconds without a cut. The camera comes down
to the main door from outside, flies through the middle of the doors and the largest rooms at 1.5 m, over
the furniture and between the lamps, leaves by the large glass door, rises and turns back over the side
where there is more to see, until all of the back of the house is in the picture. It
flies at an even speed, looks where it will be a moment later, turns slowly and keeps the horizon level (`lean` lets it lean into its turns).
Doors on the way are opened; one undo takes all of it back.

| Said | Call |
|---|---|
| "Fly from the street through the house, 15 seconds" | `model3d.tour.flight {}` |
| "Through the hall and the kitchen, and end in the living room" | `model3d.tour.flight { "through": ["hall", "kitchen"], "to": "living" }` |
| "Lower and slower" | `model3d.tour.flight { "tour": "Flight", "height": 3, "seconds": 25 }` |
| "As if I walked through it" | `model3d.tour.flight { "style": "walk", "seconds": 40 }` |

The answer says in `calm` how many seconds do not hurry, in `bare` when there is little to see outside, and in `indoors` when the camera is inside: the
moment to let the sun move unseen, with tracks as in `model3d.tour.new`:

```json
{ "tour": "Flight", "changes": [
  { "do": "track", "channel": "sunAltitude", "keys": [ { "time": 5.8, "value": 17 }, { "time": 9.4, "value": 27 } ] } ] }
```

### The model builds itself

`model3d.tour.build {}` makes 30 seconds: at night the lines of the plan are drawn with light, the
walls rise, furniture comes down, plants grow, ceilings and roof close, it becomes day, and the camera, which looked
down on all of it, goes on without a cut as a flight through the finished rooms. Any model will do: several storeys are
built one after the other, and one without a door from outside is seen from around it at the end. Nothing is added to the
drawing but the tour.

The film ends with the whole building in the picture, and shows a room upstairs when there is one. The flight goes
there itself where it can: up the stairs when there is time for it, out into the garden when there is one to see. Else
the film is cut to the room and to the building; `shots` in the answer says how many shots it has. With `from`, `through`
or `to` it goes as told, in one take.

| Said | Call |
|---|---|
| "Show me how the building is built, 30 seconds" | `model3d.tour.build {}` |
| "Only the building of it, 15 seconds" | `model3d.tour.build { "seconds": 15, "after": "none" }` |
| "Go around it at the end" | `model3d.tour.build { "after": "orbit" }` |
| "Longer, and end in the kitchen" | `model3d.tour.build { "tour": "Model Being Built", "seconds": 45, "to": "kitchen" }` |

`from`, `through`, `to`, `style`, `height`, `lens`, `lean` and `doors` are those of the flight. The answer says in `built`
from when to when the model is built, and in `storeys` how many storeys it found. `model_video` makes the file, and
`bidcad-cli 3d video MODEL.dxf --make build --out FILM.mp4` does both in one line.

How far the model is there are two tracks like any other, `plan` and `build`, from 0 to 1. They can be moved, bent and
put into a tour of your own:

```json
{ "tour": "Evening", "changes": [
  { "do": "track", "channel": "plan", "keys": [ { "time": 0, "value": 0 }, { "time": 3, "value": 1 } ] },
  { "do": "track", "channel": "build", "keys": [ { "time": 3, "value": 0, "ease": "linear" }, { "time": 11, "value": 1 } ] } ] }
```

### A tour as an animation

A tour is an animation and its stops are its keys. A key has a time, a place, a target, a lens, how
far it leans (`roll`), what is sharp (`focus`, `blur`) and an `ease` for the way to the next key. A key
with `cut` begins a new shot: the camera jumps there. Tracks change the light while the camera moves.

```json
{ "name": "Evening", "stops": [
    { "time": 0, "from": [1000, 1000, 1400], "to": [5000, 3000, 1000], "lens": 28, "name": "Hall" },
    { "time": 4, "from": [1800, 1000, 1400], "to": [5000, 3000, 1000], "lens": 28 },
    { "time": 4, "from": [-6000, -9000, 1700], "to": [4000, 2000, 1500], "lens": 35, "cut": true, "name": "House" },
    { "time": 9, "from": [-4000, -8000, 2600], "to": [4000, 2000, 1500], "lens": 35 } ],
  "tracks": [ { "channel": "sunAltitude", "keys": [
    { "time": 4, "value": 12, "ease": "inOut" }, { "time": 9, "value": 2 } ] } ] }
```

This is the JSON of `model3d.tour.new`. Later changes name keys by their number, all or none of them
happen, and one undo takes them back:

```json
{ "tour": "Evening", "changes": [
  { "do": "move", "keys": [2], "by": 1, "ripple": true },
  { "do": "set", "keys": [1], "ease": "out" },
  { "do": "add", "time": 2.5, "lens": 35 },
  { "do": "track", "channel": "exposure", "keys": [ { "time": 0, "value": 0.5 } ] } ] }
```

`ease` is `auto` (smooth through all keys, the usual), `linear`, `in`, `out`, `inOut`, `hold` or the two
handles of a curve `[x1, y1, x2, y2]`. Channels of tracks are `exposure` (stops), `sunAltitude` and
`sunAzimuth` (degrees), `plan` and `build` (0 to 1: how much of its lines and of the model is there); they count in the view, in videos and in realistic pictures. A picture of one
moment is `render3d { "camera": { "tour": "Evening", "time": 6 } }`: look at a few of them before you
make the video.

A tour opens doors, drawers and curtains as well. The channel `open` takes an `object` as
`model3d.open` does (handle, name or mark, with `part` for one leaf), and keys from 0 (closed) to 1:

```json
{ "tour": "Evening", "changes": [
  { "do": "track", "channel": "open", "object": "D1", "keys": [ { "time": 2, "value": 0 }, { "time": 3.2, "value": 1 } ] },
  { "do": "track", "channel": "open", "object": "closet", "keys": [ { "time": 6, "value": 0 }, { "time": 7, "value": 1 } ] } ] }
```

The answer lists the `tracks` with a `channel` such as `open:2F/0` for each leaf; that name changes it
or takes it away (`"keys": null`) later. The drawing itself stays as it is: the doors open in the view
while the tour plays, in its videos, and in pictures of one of its moments. Before the first key and
after the last one things stay as those keys say.

GLB files and Blender packages hold every tour as a camera with an animation of its name. In
Blender, `--tour NAME` follows one of them and `--frame N` chooses a frame of it. glTF has no lens
that changes: other programs keep the first lens of a tour, the Blender script uses all of them.
Cuts, leaning and time curves are in both files; focus and blur are set in Blender.

`blur` is the f-number of the lens, as on a camera: a small one (1.4) keeps only what is `focus` away
sharp, a large one (11) nearly everything; 0, the usual, all of it. A wide lens blurs little: for a
soft background take a lens of 50 or more and stand near what is to be sharp. Videos of both kinds, the 3D
view while the animation plays and realistic pictures of a moment show it. Videos also blur what the
camera passes, by the way it makes in half of the time of an image; the choice "Motion blur" of the
video changes that or turns it off.

Every door leaf, sash, drawer and lid is an object of its own there, inside the object it belongs to.
Its origin is on its hinge and it is closed when it is not turned or moved, so it opens by hand in any
program; what a tour opens is part of its animation. `bidcad_opens` in its extras says how it moves.

## Opening doors and windows

What opens in a model has parts, and each knows how it moves. `model3d.parts` lists them for an
object, a room, a level or everything; `model3d.open` opens and closes them. Both are for `execute`.

```json
{ "id": "model3d.parts", "params": { "object": "D1" } }
```

answers with each part, its `name`, how far it is open (`share`) and how it moves:

```json
{ "objects": [{ "object": "2F", "name": "Front", "parts": [
  { "part": 0, "name": "active leaf", "kind": "leaf", "opening": 0, "of": "doubleDoor", "mark": "D1",
    "share": 0, "least": 0, "next": "open", "moves": [{ "way": "turns", "degrees": 90 }] },
  { "part": 1, "name": "second leaf", "kind": "leaf", "opening": 0, "of": "doubleDoor", "mark": "D1",
    "share": 0, "least": 0, "next": "open", "moves": [{ "way": "turns", "degrees": 90 }], "after": 0 }
] }], "count": 1 }
```

`after` names the part that has to open first, and `oneAtATime` marks leaves that run on rails before
each other. Nobody has to think of it: asking for the second leaf moves the first one out of its way.

| `model3d.open` with | Does |
|---|---|
| `{"object": "D1"}` | Opens the door with that mark, or closes it when some of it is open |
| `{"object": "D1", "part": 1, "share": 0.5}` | Half opens one leaf; `"all": true` takes the whole door |
| `{"object": "D3", "share": -1}` | The other way, for a door that swings to both sides and a window that tilts |
| `{"room": "Kitchen", "what": "windows", "share": 1}` | All the windows of a room; `what`: `doors`, `windows`, `furniture`, `lamps` |
| `{"level": "Upper floor", "share": 0}` | Closes everything on a storey; `"everywhere": true` in the whole model |

Furniture works the same way: `{"object": "closet"}`, `{"object": "kitchen", "part": 2}`,
`{"room": "Kitchen", "what": "furniture", "share": 1}`. Lamps and screens are switched by the same
command and are left alone unless they are all there is to open or `what` is `lamps`.

Each call is one step of undo, and pictures, plans and files show the model as it stands open.

A person does the same with a double click in the 3D view, with Shift for all leaves, and with the
sliders of the properties panel. On foot one click is enough, or the key E. What somebody opens or switches on foot
is so for that walk only: looking around does not change the drawing, and there is nothing to undo.

## Walking and moving the view

A program that drives the browser engine moves the 3D view with requests of its own; the drawing
never changes by them. `view3d.walk` goes inside, to a room, to a point on foot or at once, up or
down a storey, and sets the speed and the height of the eyes; `view3d.steer` holds a stick,
`view3d.plan` gives the storey from above to choose a point in, `view3d.go` returns to earlier
views and `view3d.movement` sets how the hand moves it. Fields: `protocol.md`.

```json
{ "method": "view3d.walk", "params": { "on": true, "to": { "x": 5200, "y": 1800, "z": 0 }, "eyes": 1.6 } }
```

## For a person or a script: the command line

```sh
# A floor plan to a model, two pictures, a GLB and a Blender package
bidcad-cli 3d house.dxf --out house-3d.dxf --render house.png --view exterior --view interior \
    --glb house.glb --blender house-blender

# After the plan was changed in it: only what differs changes, edits made by hand stay
bidcad-cli 3d house-3d.dxf --preview
bidcad-cli 3d house-3d.dxf --out house-3d.dxf

# Several floors: what the plan says of them, answers to what it does not say, and the checks
bidcad-cli 3d storeys flats.dxf
bidcad-cli 3d flats.dxf --answers '{"repeat:2": 5}' --accept --out flats-3d.dxf
bidcad-cli 3d check flats-3d.dxf --correct all --out flats-3d.dxf

# A building document to a model, with a picture from every camera
bidcad-cli 3d apply house.json --out house.dxf --render house.png --view all

# A correction, applied to the saved model
bidcad-cli 3d apply changes.json house.dxf --out house.dxf --report json

# Pictures and files of a drawing that has 3D objects
bidcad-cli render house.dxf photo.png --view exterior --size 1920x1080 --samples 256
bidcad-cli export3d house.dxf house.glb

# With another light and colour: a ready-made look of the picture, words, and exposure and white by themselves
bidcad-cli render house.dxf room.png --view interior --look "real estate bright" --grade "warmer" --automatic
```

`bidcad-cli 3d --help` lists every option. Progress goes to standard error and the report
(`--report text` or `json`) to standard output. Exit codes: 0 done, 1 failed, 2 wrong command
line, 3 done but with problems or with errors in the building, 4 Blender missing or failed, 5 the
storeys have open questions and nothing was made (they are in the report, with their options).

`--blender-render picture.png` runs an installed Blender (4.2 or newer) without a window and at
low priority on the package's script; give its program with `--blender-path` or `BIDCAD_BLENDER`
when it is not on `PATH`.
