# Records and whole drawings

How the history of a drawing is written down so that nothing is lost (ADR-0009, sections 3.1 and 3.7). The code: `crates/doc/src/change.rs` (what is different between two drawings), `crates/doc/src/digest.rs` (the number that says that two are the same), `crates/engine/src/record.rs` (steps, records, replay).

## What a record is

A record says what is **different in the drawing after a step**, as data. It is not an order to do the step again. Whoever applies it needs the drawing from before and nothing else.

Why not orders:

| An order would need | Examples |
|---|---|
| Something outside the drawing | The clipboard, files, the last point, the selection, the view, settings of the session, another open drawing, the undo stack |
| A program that still behaves as it did | Every correction of a command would change old drawings |
| The same arithmetic | `sin`, `cos`, `atan2` and `ln` differ in the last bit between a server and a browser (ADR-0004) |
| Trust | LISP, scripts and file commands would run in the browser of whoever opens the drawing |

The price is size: a step that changes many objects in different ways has a long record. See *Sizes*.

**Undo and redo** are records like any other: they hold what is there afterwards. So one can be applied when the undone step lies before the version the replay started from, and it needs neither an undo stack nor a look into the storage. The head says how many steps it went, so that a replay can rebuild the undo stack; if that does not lead to the same drawing, the data counts.

## Head and body

A record is two things: a small **head**, and a **body** that is text.

```json
{ "head": { "format": 1, "drawing": "plan-7", "seq": 12, "step": 9, "kind": "step",
            "command": "move", "label": "Move",
            "before": "5f0c…16 digits", "after": "a91e…16 digits", "snapshot": false },
  "body": "{\"change\":{…}}" }
```

| Field | Meaning | A server checks |
|---|---|---|
| `format` | Of body and digests | It is one it knows |
| `drawing` | The name the host gave with `name_drawing` | It belongs to the sender |
| `seq` | The number of the record, without gaps | Last one + 1 |
| `step` | The number of the step. Records of one UNDO group share it | Last one, or last one + 1 |
| `kind` | `step`, or undo or redo with how many steps | – |
| `command`, `label` | For the list of the history. Nothing runs them | Length |
| `before`, `after` | Digests of the drawing | `before` is the last `after` |
| `snapshot` | There is no body; the version after the record stands for it | The version comes with it |

**The body is never parsed outside the engine**, and never written again by JavaScript: `JSON.stringify` loses the sign of `-0.0` and large integers. It travels as text.

A body above 256 KiB is not sent (`snapshot`). Files the drawing only names, such as placed pictures and fonts, are not in a record; the browser knows when somebody added one and makes a version then. Pictures of the 3D model are in the record of the step that adds them, once.

## Steps

- One command, one record for each drawing it changed. A LISP routine is one command.
- **A call of an AI** goes through `Session::one_step`: one undo, one record, also inside a group of the person. If it fails, everything it did is taken back.
- **A group** (UNDO BEgin … End) is recorded as it goes. All its records have the same `step`. If the browser goes away in the middle, the step ends where it was.
- A command that changes nothing the drawing keeps has no record.

A step is found by comparing the drawing with the last one that was recorded, not by asking the command. So a new command cannot forget to be recorded.

## The body

JSON. What did not change is left out. Unknown fields are refused.

| Part | Holds |
|---|---|
| `change.model` | Objects of model space |
| `change.layouts` | All layouts in order, if anything about them changed: `was` (its old place), `def` (patch of name and settings), `objects` |
| `change.blocks` | By key: `null` (gone) or `was` (renamed from), `def`, `objects` |
| `change.tables` | A patch for each other part that changed: `header`, `layers`, `linetypes`, `textStyles`, `dimStyles`, `mleaderStyles`, `tableStyles`, `mlineStyles`, `views`, `vports`, `ucss`, `layerStates`, `groups`, `plotStyleTables`, `pageSetups`, `modelPage`, `constraints`, `parametric`, `scales`, `materials`, `pictures`, `scene`, `fromPlan`, `storeys`, `foreign`, `refedit`, `handseed` |
| `change.by` | The matrices that patches name |
| `editor` | The Block Editor: `open`, `edited` (with what is in it and not saved into the block yet) or `closed` |

**Objects**: `gone` (handles), `alike` (a patch and the handles it holds for), `placed` (new and moved objects with their place in the draw order: directly above `after`).

- Handles are runs, `[gap, count, …]`: `[1000, 500]` are the 500 handles from 1000 on.
- `placed` items: `{h, c, k}` a new object with its common properties (only the unusual ones) and what it is; `{h, of, p}` copies, numbered from `h` on, of the objects `of`, changed by patch `p`; `{mv}` objects that only change their place.

**Patches** (`crates/doc/src/change/patch.rs`):

| Patch | For | Means |
|---|---|---|
| `[v]` | anything | replaced by `v` |
| `{"key": patch}` | an object | these fields change; `null`: gone |
| `{"*": patch}` | a list | every entry changes like that |
| `{"~": [step, …]}` | a list | `n` keep, `-n` leave out, `[v, …]` put in, `patch` change one |
| `1.5` | a number | is added |
| `"@0"`, `"v0"` | `{x, y}` | a point, or a direction, through matrix 0 of `by` |
| `"*0"` | a number | times the scale of matrix 0 |
| `"+3"`, `"-3"` | a number | the third number above (below) it that a computer can hold |
| `{"=": patch, …}` | an object, a list | first this patch, then the rest on what came out |
| `{"=": 1.5}`, `{"=": 1.5, "~": "+1"}` | a number in a list | is added, and then the other patch |

So a move of a thousand lines is one patch, one matrix and a run of handles. An outline of thousands of points of which a few came out differently is `{"=": {"*": {"p": "@0"}}, "~": [210, {"p": {"x": "+1"}}, …]}`: all of them through the matrix, and then the few. It is used only where it is shorter.

**Taking a move back** is not exact by itself: subtracting what was added is off by the last bit in some numbers. So the record of an undo has the matrix back, and `"+1"` or `"-1"` where that bit is different. The engine remembers the matrices of the last 256 steps for this (`Went` in `record.rs`).

**Why this is exact on every machine.** Adding, multiplying and square roots give the same bits everywhere (IEEE 754), and `"+1"` counts in whole numbers. The engine writes `@0` only after it did the sum itself and got exactly the number the command got. Where it did not (angles of a turned arc, which come from `atan2`), it writes the number.

## The digest

64 bits, written as 16 hexadecimal digits, over everything a drawing keeps, its next free handle and an edit in place included. Isolated objects and the notes of the file reader end with the session and are not in it.

- Independent of the order of maps, of pointers, of how objects are stored in memory, and of the platform. Numbers count bit by bit, except that `-0.0` counts as `0.0`. The same command may end in other last bits in a browser than natively, because sines differ there (20 of 600 polygons, helices and arcs tried did). That is why a record holds results and not orders: what one platform wrote down, the other plays with the same digests.
- Kept for each object and each chunk of 1,024 until it changes, and for each block. So after a step only what changed is worked out again.
- **It finds mistakes, not lies.** Somebody who means harm can compute it too.

**Rule for everybody who changes a stored type:** the digest covers the fields as they are written. A new field must be left out while it has its default (`skip_serializing_if`). Otherwise the digest of every stored drawing is wrong. The test `the_digest_of_a_known_drawing_does_not_change` fails then, and so does `every_released_format_is_still_read`.

## A whole drawing (version)

The same format, as a change that starts from nothing (`bidcad_doc::change::nothing`). It opens as exactly the drawing it was. A DXF file does not do that, and is larger and slower: see *Sizes*.

It is written in **slices** (`WholeWriter`): `start_whole` takes the drawing as it is, which costs nothing because its parts are shared; `next(bytes)` gives the next piece of the text; `finish` gives the head. Between two pieces the person goes on drawing, and none of that gets into the text. One object or one table is never cut.

## Formats

The number in `format` decides who reads. Every released one is read for ever:

1. A change of the format gets the next number. The old reader stays, and so does the way to work out its digest.
2. A sample of each is kept in `crates/engine/tests/all/records/v<number>.json` and never changed. `every_released_format_is_still_read` opens and replays all of them.
3. A release can read a format before any release writes it.

A newer format than the engine knows is refused with a sentence that says so.

## How a host uses it

All of this is in `Session`; the types for the browser are in `crates/protocol/src/record.rs`.

| Call | What it is for |
|---|---|
| `set_records(true)` | Off by default. A session that nobody asks has no cost |
| `name_drawing(uid, name, seq, step)` | The name of the drawing in its records, and the numbers of its last one |
| `take_records()` | The records since the last call. Ask after a command, not inside one |
| `whole_after(uid, seq)` | The version for a record with `snapshot`, also when the person has gone on since. The last 32 are kept |
| `whole_drawing(uid)` | The version as of the last record |
| `start_whole(uid)`, `start_whole_after(uid, seq)` | The same two in slices, for large drawings: `next(bytes)` until it gives nothing, then `finish(body)`. A host that packs the pieces on the way finishes with an empty body |
| `one_step(command, label, f)` | Everything `f` does is one step (AI) |
| `finish_records()` | Before closing: also changes made outside a command (the view of a layout's viewport) |
| `open_whole(whole, title)`, then `replay_record(record)` | Opening. The steps can be undone afterwards |

At the end of a command only pointers to the drawing are kept. The difference, the digest and the text are worked out in `take_records`, so a host can do it when the person is not waiting for anything.

### The journal of the browser

`packages/engine-client/src/journal.ts` still keeps the orders of `track.rs` (`StateDelta.committed`) and replays them in a new engine. To hold records instead it has to change like this:

1. An entry `record` (`DrawingRecord`) takes the place of `committed`, and a snapshot of a drawing is a `WholeDrawing` instead of a drawing file. Both are sealed with the key of the drawing.
2. A record needs none of the entries `font`, `vfsPut`, `vfsRemove`, `vfsMkdir` and `settings` to be applied. They are still needed for what the person sees and does afterwards.
3. After a record with `snapshot` the version goes into the journal before the next record does.
4. A drawing that was opened has no record: its first entry is a `WholeDrawing`.
5. What is not part of a drawing does not come back with records: selection, view, a command half done, the clipboard. The journal keeps the view itself if it is wanted.

## Content from somebody else

A record runs nothing, but it is hostile input. It is applied to a copy, so it fits completely or the drawing stays untouched.

| Danger | What stops it |
|---|---|
| Does not belong here | `seq`, `step`, `before`; every object it names must be there, and new ones must not |
| Wrong result | `after` |
| A long text, deep nesting | 256 MB; 128 levels |
| A short text that makes a huge drawing | At most 512 MB of new content for each record; handles only up to 2^52 |
| Undefined or enormous numbers | JSON has none; what comes out of a patch must be finite; objects within the safe range |
| Damaged 3D objects | The check of the file reader: nesting, meshes, placement |

`record::check::step` asks for what the file reader guarantees, and not more: **whatever opens can be kept**. So it lets through what a damaged file may have and the engine bears, such as a block that contains itself: drawing it has a depth and a budget. It refuses and never repairs, because a repaired drawing would not have its digest.

## Sizes

Bytes of the body, and packed with DEFLATE. Measured in a native build. The city is a real drawing with 13,897 objects, most of them 3D (60 MB as DXF).

| Step | Bytes | Packed |
|---|---:|---:|
| A line | 192 | 133 |
| A chair moved in a furnished house, and back | 124, 126 | 89, 90 |
| A chair turned | 251 | 142 |
| A wall removed, and back | 37, 739 | 35, 375 |
| The height of a storey changed (building of the examples) | 425 | – |
| A whole house by one call of an AI (57 objects) | 28,240 | 5,053 |
| 1,000 objects of the city moved, and back | 166, 406 | 118, 154 |
| All of the city moved, and back | 598, 6,359 | 218, 864 |
| 1,000 objects copied | 212 | 141 |
| 1,000 3D objects turned, scaled | 214,156, 156,469 | 33,164, 21,634 |
| All of the city turned | 1,415,601 | 214,242 |
| 1,000 objects erased, and back | 40, 342,579 | 38, 46,564 |
| All of the city erased, and back | 41, 11,482,697 | 39, 1,035,694 |
| The city as a version | 15,890,039 | 1,021,525 |
| The city as DXF, for comparison | 24,026,308 | – |

Steps above 256 KiB are a head and a version, so the largest rows never travel as records.

**What makes a record large**

- Taking back an erase, or a paste: every object is in it, because the drawing before does not have them.
- Turning or scaling many **3D objects**: the 12 numbers of the place of each are written out, about 200 bytes for an object. 2D objects go through the matrix and are short; only the angles of arcs and texts are written out.
- A picture of the 3D model: its file as base64, once, in the step that adds it.
- Commands that make much from little. The largest of the examples of all 309 commands that leave a record: `model3d.views` 27,518 bytes, `model3d.fromPlan` 12,014, `revcloud` 5,848, `gradient` 5,601, `hatch` 5,490, `boundary` 5,364, `pdf.import` 5,078, `attach` 4,182. Half of all are below 233 bytes and nine of ten below 969. With large plans or files the first two, `pdf.import`, `import`, `attach`, `insert` of a file, `pasteclip`, `explode` and `array` grow with what they make. `BIDCAD_RECORD_SIZES=file` makes the registry walk write the list.

**What it costs in time**, on the city: the first digest 22 to 32 ms, once; the record of a line 0.3 ms; of a move of 1,000 objects 20 to 30 ms; of everything 0.6 to 1.5 s. All of it after the command, when the host asks. Writing the version takes 90 ms in slices, of which the longest is 15 ms (one table that is not cut). Opening it takes 0.3 s, the DXF 2 to 5 s.

In a small drawing (`crates/engine/benches/records.rs`): a line 1.6 ms without records and 2.0 ms with them, a move of 1,000 objects 199 and 144 ms; the differences are within what the busy machine varies. Taking the record costs 0.09 and 10 ms. Times in a browser are in [storage-figures.md](storage-figures.md).
