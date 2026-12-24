# PDF plans

A PDF plan can be looked at sheet by sheet, and a sheet of it can become objects of the drawing. The types are in
`crates/pdf/src/contract.rs` (Rust) and `@bidcad/protocol` (TypeScript: `PdfSheets`, `PdfSheet`, `PdfPicture`,
`PdfProgress`, `PdfImportOptions`, `PdfImported`).

## Where it is read

| Host | Who reads the file |
|---|---|
| Browser | `openPdf` of `@bidcad/engine-client`: a worker with a wasm module of its own (`crates/wasm-pdf`), fetched when the first PDF is opened. The file stays on the computer. |
| Command line, MCP server | The commands `pdf.*`; `apps/cli/src/pdf.rs` installs the reader. |

## The commands

```text
pdf.sheets  {"path": "house.pdf"}                         what is in the file
pdf.sheets  {"path": "house.pdf", "sheets": [9]}          only some of its sheets
pdf.picture {"path": "house.pdf", "sheet": 9, "side": 1600, "out": "a-101.png"}
pdf.import  {"path": "house.pdf", "sheets": [9]}          the sheet as objects
pdf.scale   {"points": [[0, 0], [1200, 0]], "length": "10'"}   its scale from a known length
```

Without `out`, `pdf.picture` answers the PNG as base64 in `data`. A protected file needs `password`. Sheets are
counted from 1 in the order of the file; what is printed on them is in `number` ("A-101") and `title`, both read
from the title block, so they are a guess: show the picture beside them.

`kind` says what to expect of a sheet: `lines` (a drawing), `picture` (a scan), `mixed`, `text` (mostly notes)
and `empty`. `problem` is there when a sheet cannot be read, with the reason in plain words; the other sheets are
not affected.

From a terminal:

```sh
bidcad-cli run --cmd 'pdf.sheets {"path":"house.pdf"}'
bidcad-cli run --cmd 'pdf.picture {"path":"house.pdf","sheet":9,"out":"a-101.png"}'
```

An AI connected through MCP calls the same commands with the tool `execute`.

## A sheet as objects

```text
pdf.import {"path": "house.pdf", "sheets": [9, 10]}
pdf.import {"path": "house.pdf", "sheets": [9], "scale": "1/4\" = 1'-0\"", "leaveOut": ["titleBlock", "notes"]}
pdf.scale  {"points": [[1200, 300], [1392, 300]], "length": "16'"}
```

The sheets stand side by side at their true size in the unit of the drawing, each in a group with its name
("A-101 FLOOR PLAN"). It is one undo. The answer tells what came in, how sure the scale of every view is, and in
`doubts` what to look at, with the handles of the objects.

| In the PDF | In the drawing |
|---|---|
| Lines, also those cut in pieces or drawn twice | One line each |
| Closed and joined ways | Polylines, with true arcs in them |
| Curves | Circles and arcs when they are such, else splines |
| Dashes, also those drawn one by one | A linetype |
| Filled areas | Solid hatches; a very narrow one is a line with its width |
| Letters | Texts and paragraphs with their height, turn, width and place; fonts by the nearest family |
| Letters that are only shapes | Shapes on the layer "PDF Drawn letters", with a doubt |
| Pictures | Pictures in their place and size, their pixels in PNG files beside the drawing; today BidCad shows such a picture as a crossed frame, not what is in it |
| White areas that cover something | Nothing; what they cover does not come in either |
| Layers | The file's own when it has them, else layers by color and line width ("PDF Red 0.35 mm") |

Title block, notes, tables and legends get layers of their own (`separate: false` leaves them together), and
`leaveOut` keeps them, pictures, fills or drawn letters out.

**Scale.** Every view has the scale that is written under it. The dimensions of the view are read and compared
with it: `sure` when they agree, `likely` when there is nothing to compare with, `doubtful` when most say something
else, and `unknown` when there is no scale at all: then it has the size of the paper. `pdf.scale` corrects a view
or a sheet with two points and the length between them; the first point stays where it is.

## A model in 3D

```text
pdf.import       {"path": "house.pdf", "sheets": [9]}
model3d.fromPlan {}
model3d.check    {}
```

`model3d.fromPlan` finds the plan on the sheet and reads its walls, doors, windows, rooms and furniture by
their shapes: nobody has to choose a window or name a layer. What it is not sure of stays lines and is told
by `model3d.check`, with the answers that are likely; `model3d.plan.say` takes one. See "From a floor plan" in
[3d-model-document.md](3d-model-document.md).

## In the browser

```ts
import { openPdf, PdfError } from "@bidcad/engine-client";

const reader = await openPdf(file);                       // rejects with PdfError; code "password" asks for one
reader.about.count;                                        // known at once
await reader.sheets((sheet, done, of) => add(sheet));      // one after the other
const { width, height, rgba } = await reader.picture(9, 320);
context.putImageData(new ImageData(rgba, width, height), 0, 0);
reader.close();                                            // frees the worker and the file
```

A sheet goes into the drawing in two steps, because the reader and the engine are two modules:

```ts
const plan = await reader.convert({ sheets: [9] }, { signal, onProgress });   // ArrayBuffer; PdfProgress on the way
const report = await placePdfPlan(client, plan, { name: file.name });         // PdfImported; one undo
```

`convert` takes `PdfImportOptions` (all but `sheets` may be left out). The plan is moved, not copied: it reaches
the engine as a file (`vfs.put`), which the command `pdf.import` reads as its `plan`, and it is released when the
recovery journal no longer needs it. Aborting ends the conversion at once.

Pictures come before the descriptions that still wait, so what is on the screen is drawn first. All calls take a
`signal`. A sheet that brings the reader down is reported with code `crashed` and the reader goes on with the
next one.

## Limits

A file has at most 512 MB (256 MB in the browser) and 2 000 sheets are listed. Before a sheet is read its
instructions are counted, those it repeats included; more than 30 million, or content that unpacks to more than
512 MB, is refused. The numbers are in `crates/pdf/src/open.rs` (`limits`).

Not read: layers that are switched inside a form that is drawn as one piece, patterns and shadings (they come in
as solid gray), and text whose letters are only shapes (they stay shapes, on a layer of their own).
