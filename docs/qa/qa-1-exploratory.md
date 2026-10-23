# QA-1 — Exploratory QA of BidCad as a professional drafter

Task: QA-1. Build under test: branch base `e30ccea` (contains `feat(engine): add dialog commands, fonts list and virtual files`), development wasm build (`cargo xtask wasm --dev`), production web bundle served by `vite preview`. Browsers: Chromium (primary, full sweep), Firefox and WebKit (Playwright builds, spot-check). Languages: English and Spanish UI.

Nothing in the product was changed. The only additions are this report, `e2e/specs/qa1/*.spec.ts` (35 tests, 34 of them tracked bugs registered as `test.fixme`) and `e2e/support/qa1.ts`.

## 1. Summary

A drafter can already do real work: offset walls by picking, trim, extend, fillet, arcs, blocks and the Insert dialog, text and multiline text, linear, aligned and radius dimensions, hatching through the dialog, layers with colours, polar arrays, mirror, chamfer, grips (stretch, move, rotate, scale through Space), dynamic input, undo and redo, DXF Save As and re-open (entity counts, units and dimension style survive), crash-recovery after a reload, theme and language switch (both persist). No engine crash or hang was produced, including by hostile input (NaN, 1e308, zero sizes, garbage and truncated files): the engine always stayed `ready`.

What the owner saw ("many errors, I do not understand how to use it") is real, and it is mostly **not engine bugs**. It is the layer between the engine and the person:

1. **Nothing teaches the first minute.** A blank canvas, no sample, no tutorial, no start page, no recent files, a dead Help menu. After closing the last drawing the workbench is a blank, half-working shell.
2. **The UI shows engine internals.** 17+ menu and tool entries answer with raw JSON-parameter errors (`invalid parameters for \`layer.current\`: \`name\` is required`) instead of asking for what they need; prompts are prefixed with internal ids (`ARC.SCE`); DXF errors leak parser text.
3. **Advertised features do nothing.** Print, Export to PDF, Page Setup, Plot Styles, Plot Preview, Batch Publish, Recovery Manager, Multiline Style, Plot Style, About, Command Reference, Keyboard Shortcuts (in Help) are silent no-ops.
4. **Defaults fit nobody.** New drawings are inches (even in a Spanish browser), dimensions print four decimals, and metric templates keep 2.5 mm text and arrows, which are invisible on a real-scale plan and huge on a plan drawn in metres.
5. **Layout and i18n papercuts.** The floating command line hides the bottom of every drawing (and Zoom Extents ignores it), the Layers dock truncates its columns, three tool-set tabs and part of the dialogs are untranslated, and WebKit renders a blank canvas without any message.

Counts of what was exercised on Chromium: 331 menu leaves found (318 clicked, 6 disabled by state, the 7 File New/Open/Close/Save actions tested by hand), 96 tool-set buttons clicked, 26 dialogs opened in English and in Spanish with truncation detection, 384 menu labels compared between languages, about 30 hostile command inputs plus 6 hostile files, a 20 000-line DXF (opens in 0.4 s, Select All in 0.5 s on the unoptimised dev wasm).

## 2. Top 15 issues (ranked)

| # | ID | Severity | Area | Title | Owner |
|---|----|----------|------|-------|-------|
| 1 | QA1-001 | blocker (WebKit) | renderer | WebKit: canvas stays blank, no fallback, no message | gpu-renderer-engineer |
| 2 | QA1-002 | major | UX / renderer | Floating command line covers the bottom of the drawing; Zoom Extents fits behind it | frontend-engineer |
| 3 | QA1-003 | major | menu / engine | Print, PDF export, Page Setup, Plot Styles, Preview, Batch Publish and 6 more entries are silent no-ops | file-formats-engineer |
| 4 | QA1-004 | major | menu / command line | Menu and tool entries answer with raw engine JSON-parameter errors instead of prompting | cad-interaction-engineer |
| 5 | QA1-006 | major | UX | No onboarding and no empty state (blank canvas, closing the last drawing leaves a dead shell) | frontend-engineer |
| 6 | QA1-007 | major | engine defaults | New drawing is inches (also in Spanish), dimension text has 4 decimals, annotation sizes ignore drawing scale | rust-core-engineer |
| 7 | QA1-005 | major | menu | Help menu is empty: About, Command Reference and Keyboard Shortcuts do nothing; Status/Time print nothing | frontend-engineer |
| 8 | QA1-008 | major | command line | HATCH main prompt treats typed numbers as pattern names | cad-interaction-engineer |
| 9 | QA1-009 | major | command line | MTEXT has no in-place editor, text is typed at the command line | cad-interaction-engineer |
| 10 | QA1-010 | major | palette | Layers dock too narrow and short: columns truncated, 3 rows visible, colour swatch not clickable | frontend-engineer |
| 11 | QA1-011 | major | i18n | Spanish gaps: tool-set tabs, Help, shortcut command names, Quick Select field names, history, linetype text | i18n-engineer |
| 12 | QA1-020 | major | UX (platform) | Menus advertise browser-reserved shortcuts (Ctrl+N, Ctrl+W) that a browser tab cannot intercept | cad-interaction-engineer |
| 13 | QA1-012 | minor | dialog / palette | Properties palette does not refresh after the Units dialog (and shows another drawing's values after Restore) | frontend-engineer |
| 14 | QA1-013 | minor | command line | Prompts are prefixed with internal ids (`ZOOM.WINDOW`, `ARC.SCE`, `CIRCLE.TTR`) | cad-interaction-engineer |
| 15 | QA1-014 | minor | file open | Unreadable-file notices leak parser text and raw bytes; an invalid circle (NaN, r = -5) is loaded | file-formats-engineer |

Severity scale: blocker = a supported browser cannot use the product, major = a drafter is blocked or misled in a core workflow, minor = workaround exists, cosmetic = polish.

## 3. Full issue table

Spec column: file in `e2e/specs/qa1/` (L = `qa1-layout-i18n`, C = `qa1-commands`, F = `qa1-files-render`); "-" means not deterministic enough for a spec.

| ID | Sev | Area | Title | Browsers | Owner | Spec |
|----|-----|------|-------|----------|-------|------|
| QA1-001 | blocker | renderer | WebKit blank canvas, no fallback or message | WebKit | gpu-renderer-engineer | F |
| QA1-002 | major | UX | Command line hides bottom of drawing; Zoom Extents ignores it | all | frontend-engineer | L |
| QA1-003 | major | menu | 12 print / plot / manager entries do nothing | all | file-formats-engineer | C |
| QA1-004 | major | menu | Raw `invalid parameters for ...` errors (17+ entries) | all | cad-interaction-engineer | C |
| QA1-005 | major | menu | Help menu items inert or silent | all | frontend-engineer | C |
| QA1-006 | major | UX | No onboarding, no empty state, dead shell after Close All | all | frontend-engineer | C |
| QA1-007 | major | defaults | Inches by default, DIMDEC 4, annotation size vs scale | all | rust-core-engineer | L |
| QA1-008 | major | command line | HATCH: numbers read as pattern names | all | cad-interaction-engineer | C |
| QA1-009 | major | command line | MTEXT without in-place editor | all | cad-interaction-engineer | C |
| QA1-010 | major | palette | Layers dock: truncated columns, tiny list, swatch inert | all | frontend-engineer | L |
| QA1-011 | major | i18n | Untranslated tabs, shortcut names, field names, history | all | i18n-engineer | L |
| QA1-012 | minor | palette | Properties palette stale after Units dialog / Restore | all | frontend-engineer | L |
| QA1-013 | minor | command line | Internal command ids in prompts | all | cad-interaction-engineer | C |
| QA1-014 | minor | file open | Parser text and raw bytes in the error notice | all | file-formats-engineer | F |
| QA1-015 | minor | file open | Invalid entity (NaN centre, negative radius) is loaded | all | file-formats-engineer | F |
| QA1-016 | minor | dialog | Esc needs two presses to close Layer Properties Manager | all | frontend-engineer | L |
| QA1-017 | minor | command line | Delete with empty selection prints an engine message; closed-drawing typing cascades | all | cad-interaction-engineer | C |
| QA1-018 | minor | dialog | Hatch pattern swatches show "ANSI3" x 8, no preview, scale 1 regardless of units | all | frontend-engineer | L |
| QA1-019 | minor | i18n | Clipped labels in Spanish dialogs | all | i18n-engineer | L |
| QA1-020 | major | UX (platform) | Ctrl+N / Ctrl+W (and similar) advertised but reserved by browsers | Chromium, Firefox, WebKit | cad-interaction-engineer | - |
| QA1-021 | minor | palette | Tool-set tab strip wraps to 3-4 rows (Spanish) | all | ui-designer | - |
| QA1-022 | minor | view | Middle-drag pan tracks about 80 % of the pointer (first step lost) | Chromium | gpu-renderer-engineer | - |
| QA1-023 | minor | engine | Huge values accepted; one 1e308 line freezes Zoom Extents; giant default in prompt | all | cad-geometry-engineer | - |
| QA1-024 | minor | UX | Recovery banner shifts layout and does not say what it restores | all | frontend-engineer | - |
| QA1-025 | cosmetic | WebKit | Select/dropdown text clipped vertically in Properties | WebKit | ui-designer | - |
| QA1-026 | cosmetic | dialog | Dimension style "Windows desktop" unit format label | all | i18n-engineer | - |
| QA1-027 | minor | tools | Toggle and refresh tools give no feedback (Quick Properties, Selection Cycling, Transparency, Regen, Region on empty selection, Thaw All, Layer Previous) | all | cad-interaction-engineer | - |
| QA1-028 | minor | palette | Typing right after "New layer" can land in the command line (focus race) | Chromium | cad-interaction-engineer | - |
| QA1-029 | cosmetic | tabs | Page title is always "BidCad"; zero-length dimension is accepted | all | frontend-engineer | - |
| QA1-030 | minor | hatch | Hatch lines are drawn through text (no text islands) | all | cad-geometry-engineer | - |

## 4. Issue details

### QA1-001 WebKit: blank canvas, no fallback, no message (blocker for Safari)
- Steps: open the app in WebKit, type `circle 0,0 5`, `zoom e`.
- Expected: the circle and grid are drawn (WebGL2 fallback, or a 2D fallback, or a visible message that the browser cannot render).
- Actual: the canvas is empty (not even the grid), the engine and every palette work, the console is silent. In the worker `new OffscreenCanvas().getContext("webgl2")` and `"webgl"` both return `null` in this build; the canvas element stays 300 x 150 and is never resized.
- Browsers: WebKit (Playwright build, Linux). Chromium and Firefox draw correctly (Firefox through WebGL2). Real Safari must be verified by hand, but the silent failure is a bug in any case.
- Evidence: WebKit screenshot shows the full UI around a flat dark rectangle where the drawing should be; Chromium and Firefox show circle, grid and grips.
- Spec: `QA1-001` (runs and passes on Chromium and Firefox as a guard, `fixme` on WebKit; with `QA1_RUN_FIXME=1` it fails on WebKit with 0 drawn pixels).

### QA1-002 The floating command line covers the bottom of the drawing; Zoom Extents ignores it
- Steps: `rectang 0,0 40,30`, `zoom e` (or any drawing: the polar array part, a plan with dimensions).
- Expected: everything fits above the command line (the viewport has a safe area), or the line does not cover the canvas.
- Actual: the bottom ~100 px of the canvas is under the panel; the rectangle's bottom edge (y = 0) is at screen y 637 while the panel starts at y 592. Dimensions placed below a plan, and the lower bolt holes of a polar array, are hidden after Zoom Extents. Picking at those points hits the command line, not the drawing (an OFFSET pick at the bottom edge was swallowed).
- Browsers: all. Spec: `QA1-002`.

### QA1-003 Print, PDF, Page Setup and other entries do nothing
- Steps: File > Export to PDF..., Page Setup Manager..., Plot Styles..., Plot Preview, Print... (Ctrl+P), Batch Publish...; File > Drawing Utilities > Drawing Recovery Manager...; Format > Multiline Style..., Format > Plot Style.... Same through the command line: `plot`, `exportpdf`, `pagesetup`, `stylesmanager`, `preview`, `drawingrecovery`, `mlstyle`, `plotstyle`.
- Expected: a dialog, a prompt, a download, or a clear "not available yet".
- Actual: the history shows `Command: PLOT` and nothing else; no dialog, no download, no message. The File menu promises printing.
- Browsers: all. Spec: `QA1-003` x 4 commands (the other entries share the same cause).

### QA1-004 Menu and tool entries show raw engine parameter errors
Verified entries (menu path -> message):
- Format > Layer Tools > Make Current -> ``invalid parameters for `layer.current`: `name` is required``
- ... > Make Object's Layer Current -> ``... `laymcur`: select an object``; Isolate Layer -> ``... `layiso`: select objects on the layers to isolate``; Unisolate -> ``... `layuniso`: No isolated layers.``; Layer Match -> ``... `laymch`: `layer` is required``
- Format > Layer States Manager... (``layerstate.save`` `name`), Format > Drawing Limits (``limits`` `min`), Draw > Block > Base (``base`` `at`)
- File > Import... (``import`` `path` or `data`), File > Export... (``export`` `format`), File > Sheet Books to PDF..., Insert > Data Link... (``datalink`` `path`)
- Tools > Inquiry > Radius / Angle, Dimension > Align Text > Home / Left / Center / Right, Modify > Break At Point
- Tool sets: Layers > Make Current, Layers > Isolate Layer, Annotate > Leader (``leader`` `points`)
- Expected: the entry starts the interactive command (prompt for the object, name or point) or opens its dialog; programmatic JSON forms never reach the person.
- Actual: red dev-style text in the command history, no prompt. These entries are the first things a drafter clicks (Layer Tools, Import, Export).
- Spec: `QA1-004` x 9 representative paths.

### QA1-005 Help menu is empty
- Steps: Help > Status, Time, List System Variables, More > About BidCad, Command Reference, Keyboard Shortcuts.
- Actual: nothing at all happens (no dialog, no output). The same commands typed at the command line print their report (`status`, `time`), so the menu route drops the output. Tools > Inquiry > Time/Status are also silent.
- Expected: About window, a command reference or at least a link list, the existing shortcuts dialog, and inquiry output in the history.
- Spec: `QA1-005` x 3 (Time, About, Keyboard Shortcuts).

### QA1-006 No onboarding, no empty state
- Steps (first run): open the app. Steps (empty): File > Close All, then type `line 0,0 5,5`.
- Actual: first run is a blank canvas with `Command: Type a command`; no sample, no template choice, no tutorial, no hints, no recent files (the File menu has none). After Close All the canvas is blank, the tool sets and command line stay enabled, and typing a command produces ``command `line` is not available right now: no drawing open`` followed by ``unknown command `0,0` `` and ``unknown command `5,5` `` (the coordinates are parsed as commands).
- Expected: a start surface (New metric / New imperial / Open / samples / recent) in the empty state, and a first-run guide. See section 5.
- Spec: `QA1-006`.

### QA1-007 Defaults that do not match how drafters work
- Inches: a fresh app in a Spanish browser shows `Unidades: Pulgadas`, unit system `Standard` dimension style, no unit choice at New. File > New Drawing (Metric) exists but is a second menu item people do not find.
- Four decimals: `dimlinear` of 10.5 gives `Dimension text = 10.5000`; DIMDEC is 4 in the imperial default (metric ISO-25 uses 0 decimals). Prompts and the status bar also show `0.0000, 0.0000, 0.0000`.
- Scale: a metric drawing keeps 2.5 mm text and arrows. A plan drawn at real size (4 000 mm) shows no readable dimension text (it is sub-pixel), while a plan drawn in metres (10 units) shows arrowheads the size of rooms. There is no drawing-setup step (units, scale, dimension scale) and no template.
- Expected: locale-aware default units, a new-drawing choice (units and scale, architectural and mechanical templates), 2 decimals by default.
- Specs: `QA1-007` (decimals, English) and `QA1-007` (Spanish default is metric).

### QA1-008 HATCH main prompt reads numbers as pattern names
- Steps: `hatch`, then type `45` (an angle) or `?`.
- Actual: prompt is `Pick internal point or [Select objects/Undo/seTtings/Pattern/sCale/Angle/Origin/sEparate]:`; any text is taken as a pattern name: `Unknown pattern 45. Available: SOLID, ANSI31, ...`. A drafter typing a scale or angle gets a wall of pattern names.
- Expected: free text at a pick prompt is reported as "pick a point or choose an option", numbers only after the Scale/Angle options.
- Spec: `QA1-008`.

### QA1-009 MTEXT has no in-place editor
- Steps: `mtext 0,0 40,10` (or Draw > Text > Multiline Text...).
- Actual: after the two corners the command line shows `Enter text (use \P for new paragraphs):`; there is no editor on the canvas, no formatting toolbar, no width handle. `\P` works.
- Expected: an on-canvas text editor (the plan lists it under the interaction work).
- Spec: `QA1-009` (looks for a visible `contenteditable`).

### QA1-010 Layers dock
- The Layers list is about 110 px tall: with 5 layers the first row is cut at the top and the last at the bottom; the dock has no obvious way to resize the list/Properties split.
- Columns: `Linetype` and `Lineweight` are truncated (`Continuo...`, `Predet...`); `Color Linetype` headers touch; in Spanish `Tipo de línea` and `Grosor de línea` wrap onto two lines and clip. The `Continuous` cell overflows by 1 px even in English.
- The colour swatch is not clickable (one must open Format > Layers to change a colour); clicking or double-clicking the swatch does nothing.
- Specs: `QA1-010` x 2 (no truncated cells; swatch opens the colour picker).

### QA1-011 Spanish (i18n) gaps
- Tool-set tabs `Annotate`, `Blocks`, `Utilities` stay English (the same three are English in the Spanish screenshot while `Dibujo`, `Modificar`, `Capas` are translated).
- Help > More: `About BidCad`, `Command Reference`, `Keyboard Shortcuts` are identical in both languages.
- Tools > Keyboard Shortcuts: command names are English (`Close`, `Copy with Base Point`, `Isometric Plane`, `Paste as Block`, `Group Selection`, `Select All`, `Undo`) next to Spanish ones (`Nuevo dibujo`).
- Edit > Quick Select lists raw field names (`circumference`, `centerX`, `centerY`, `aX`, `bZ`) and type counts `Circle (1)`, `Line (1)`.
- The command history keeps the language it was written in (old lines `Command:` after switching to Spanish); linetype descriptions (`Solid line`) and `Standard` style names are English.
- Number formats differ between dialogs: Lineweight uses `0,05 mm`, Units precision uses `0.0000`.
- Menus themselves are fully translated (384 labels compared; only cognates are identical).
- Specs: `QA1-011` x 2.

### QA1-012 Palette staleness
- Format > Units..., set insertion units to Meters, OK. `setvar insunits` reports 6, but Properties still says `Units Inches` (the same palette follows `setvar insunits 6` typed at the command line, so the dialog path misses the refresh).
- After Recovery > Restore the Properties palette keeps the previous document's values (`Inches / Standard`) while the restored tab is active; switching tabs fixes it.
- Spec: `QA1-012`.

### QA1-013 Internal ids in prompts
- Draw > Arc > Start, Center, End -> `ARC.SCE Specify start point of arc:`. Same for `ZOOM.WINDOW`, `ZOOM.REALTIME`, `CIRCLE.TTR`, `VPORTS.2`, `DRAWORDER.FRONT`, `MLEADEREDIT.ADD`, `DIMTEDIT.ANGLE`.
- Expected: the base command name (`ARC`, `ZOOM`).
- Spec: `QA1-013`.

### QA1-014 / QA1-015 File opening
- Opening an empty, garbage or truncated DXF shows the right headline (`The drawing could not be opened.`) followed by parser text such as ``invalid parameters for `open`: line 1: bad group code `\x00%Jo...` `` including raw control bytes; the notices of several failed files stack up. Plain text files and DWG get clear messages (`This file type cannot be opened. Open a DXF file.`, `Opening DWG files requires the server...`).
- A CIRCLE with centre `NaN, inf` and radius `-5` opens as a valid entity (`entities = 1`).
- Specs: `QA1-014`, `QA1-015`.

### QA1-016 .. QA1-030 (short form)
- QA1-016: Format > Layers, press Esc once: still open (the first Esc dismisses the tooltip of the focused "New layer" button); second Esc closes. Units dialog closes on the first Esc. Spec: `QA1-016`.
- QA1-017: Delete with nothing selected prints ``command `erase.selection` is not available right now: nothing selected``; similar text for any command in the empty state. Spec: `QA1-017`.
- QA1-018: Hatch dialog swatches show 5-character labels, so eight ANSI patterns read `ANSI3`; no pattern preview; scale defaults to 1 regardless of units (a 4 m plan gets 1 mm hatch spacing). Spec: `QA1-018`.
- QA1-019: Spanish dialogs clip labels (`Espaciado de forzad...` in Drafting Settings, `Unidades para escalar el cont...`, `Grados d...` in Units, `Detección de islas`, `Origen del patrón` in Hatch). Spec: `QA1-019`.
- QA1-020: the menus show `Ctrl+N` and `Ctrl+W` for New and Close. In Chrome, Edge and Firefox tabs these combinations belong to the browser (new window, close tab) and cannot be intercepted by a page; only an installed app window/PWA can. Not verifiable headless: validate by hand and propose alternates (for example Alt+N, Alt+W, or Ctrl+Alt+N). The `Ctrl+S`, `Ctrl+O`, `Ctrl+P`, `Ctrl+Z/Y`, `Ctrl+A` paths do work (Ctrl+S opened the Save As dialog in the test).
- QA1-021: eight tool-set tabs share a 220 px column; in Spanish they wrap into four rows (`Dibujo Modificar / Annotate Capas Blocks / Propiedades Utilities / Ver`).
- QA1-022: with a middle-button drag of 100 x 50 px in 5 steps, the view moved 80 % of the distance (one step lost to a drag threshold); the content does not stay under the cursor.
- QA1-023: `circle 0,0 1e308` and `line 0,0 1e308,1e308` are accepted; afterwards `zoom e` leaves the view unchanged for the rest of the session. The prompt then prints `<1000000000000000010979063629440455417404923...>` as default. Never crashes.
- QA1-024: the recovery banner (`Recover unsaved drawing?` Restore / Discard) pushes the whole UI down by 33 px and does not name the drawings, entity counts or time. Restore itself works for all documents (names, entities, units, dimension style).
- QA1-025: WebKit: the Properties dropdowns (`ByLayer`) are clipped to half height.
- QA1-026: Dimension Style > Primary Units > Unit format lists `Windows desktop`, meaningless in a web app.
- QA1-027: Quick Properties, Selection Cycling, Show/Hide Transparency, Regen, Thaw All, Previous Layer and Region (empty selection) toggle or run without any message.
- QA1-028: pressing "New layer" and typing at once sends the first keystrokes to the command line (focus is moved a tick later). Only reproducible with instantaneous typing.
- QA1-029: the browser title is always `BidCad`; a zero-length dimension is created (`Dimension text = 0`).
- QA1-030: hatching the room draws the pattern through the room label text.

## 5. Usability findings (first-time user)

Where a first-time user gets lost, in order of appearance:

1. **The blank canvas.** Nothing says what to do; the only hint is `Type a command`. The command line is the most powerful and least discoverable control, and it hides behind a floating panel.
2. **Units and scale are decided for them.** The first drawing is inches in every language, and "New Drawing (Metric)" sits in a menu. Dimension, text and hatch sizes are then wrong by orders of magnitude for a real plan (QA1-007). The drafter concludes the dimension tool is broken.
3. **Tools that answer with code.** Clicking Layer Tools, Import or Export shows red JSON text (QA1-004). It reads as a crash.
4. **Dead entries.** Print, PDF, Help, About do nothing (QA1-003, QA1-005); the user cannot tell "not built yet" from "broken".
5. **Keywords without a model.** Prompts such as `[Select objects/Undo/seTtings/Pattern/sCale/Angle/Origin/sEparate]` rely on knowing capital letters are shortcuts; clicking the keyword works but the prompt row is one truncated line.
6. **Selection and Delete.** A first click on empty canvas starts a selection window (two-click window), which looks like "the selection did not clear"; Esc clears it. Reasonable for experts, unexplained for others.
7. **Layers.** The colour is not editable where it is displayed (QA1-010); the list is too small to see more than three layers.
8. **Dialog OK is silent.** Insert Block, Units and the Layer manager change the drawing without echoing anything in the history.

What would fix it, ranked by effect:

- **Start page / empty state** shown at first run and when no drawing is open: New metric, New imperial, Open, **recent files**, three **sample drawings** (a small apartment plan in metres with layers, a mechanical part with polar array, a dimensioned detail) generated by BidCad itself (synthetic, no third-party files), and a "Take the tour" button.
- **New drawing setup**: units (default from locale), drawing scale, template (architectural metric, mechanical metric, imperial), which also sets text height, DIMSCALE and hatch scale.
- **Guided tutorial** (7 steps, each completes when the engine reports the action): draw a line with typed distance, offset it by picking, trim, add a layer with a colour, add a dimension, hatch a room, save as DXF. Highlight the real controls (command line, layer button, Draw tool-set), stay dismissible, never modal.
- **Command hints**: the prompt row shows the current command's name and the next expected input in plain words; clickable keywords stay; a `?` icon next to the command line opens the keyword list and the aliases.
- **Tooltips** that explain (what it does, what it asks for first) in addition to the name and command id; empty-state messages in palettes (`No layers selected`, `Select objects to see their properties` exist and are good).
- **Honest unavailable states**: entries not yet implemented are disabled with a reason in the tooltip (the registry already carries `disabledReason`) instead of running silently.
- **Feedback for dialogs and toggles**: echo `Layer "Walls" created`, `Units set to Meters`, `Quick Properties on` in the history.
- **Layout**: keep the floating command line but reserve it as a safe area for zoom and pan, give the Layers list a taller default and drag-to-resize split, and make the tool-set tabs an icon rail or a two-line strip.

## 6. Proposed fix plan by owner

No time estimates. Order inside each owner follows the ranking above. IDs link to the specs in `e2e/specs/qa1/`; when an issue is fixed, change its spec from `bug(...)` to `test(...)` (in `e2e/support/qa1.ts` the single switch is `QA1_RUN_FIXME`).

- **gpu-renderer-engineer**: QA1-001 (detect missing OffscreenCanvas WebGL in workers, add a 2D/main-thread fallback or a clear unsupported-browser message; verify on real Safari); QA1-022 (pan tracks the pointer exactly); safe-area input for Zoom Extents and Zoom Window (pairs with QA1-002).
- **frontend-engineer**: QA1-002 (safe area under the floating panel for view fitting and picking); QA1-006 (start page, empty state, recent files, samples, tour); QA1-005 (Help items, About, command reference, shortcuts entry, echo of inquiry results); QA1-010 and QA1-021 with ui-designer (layers dock geometry, resizable split, clickable swatch, tab strip); QA1-012 (refresh Properties after dialogs and Restore); QA1-016 (Esc closes dialogs on first press); QA1-018, QA1-024, QA1-029.
- **cad-interaction-engineer**: QA1-004 (interactive entries instead of JSON forms: Layer Tools, Align Text, Break At Point, Limits, Base, Inquiry Radius/Angle, Import/Export dialogs); QA1-008 (hatch prompt semantics); QA1-009 (MTEXT in-place editor); QA1-013 (strip internal ids from prompts); QA1-017 (silence or humanise unavailable-command messages, do not parse coordinates as commands); QA1-020 (shortcut set safe in a browser tab); QA1-027 and QA1-028.
- **rust-core-engineer**: QA1-007 (locale-aware default units, DIMDEC 2, scale-aware text/arrow/hatch defaults, templates); QA1-017 (typed input after "no drawing open"); status of `time`/`status`/`sysvars` output for the menu path (QA1-005).
- **file-formats-engineer**: QA1-003 (PLOT, EXPORTPDF, PAGESETUP, STYLESMANAGER, PREVIEW, BPUBLISH: implement or hide with a reason; File > Print and PDF export are expected by drafters); QA1-014 and QA1-015 (human-readable file errors, drop NaN/negative-radius entities at load with a count in the notice).
- **cad-geometry-engineer**: QA1-023 (reject or clamp |coordinate| beyond a sane bound; extents ignore non-finite or absurd entities); QA1-030 (text islands in hatch).
- **i18n-engineer**: QA1-011 (three tab names, Help items, shortcut command names, Quick Select field names, linetype descriptions, number format consistency), QA1-019 (shorter Spanish labels or dialogs wide enough), QA1-026.
- **ui-designer**: QA1-010 and QA1-021 (visual spec for the dock and tabs), QA1-025 (WebKit select metrics), onboarding visuals (start page, tour highlights).

## 7. How the testing was done, and limits

- Environment: development wasm (`cargo xtask wasm --dev`), `pnpm --filter web build`, `vite preview` on port 47314; Playwright browsers headless, one at a time, one worker; scratch in `$HOME/.cache/bidcad/work/QA1/` (deleted at the end).
- Method: scripted sessions that behave like a person (menus, canvas clicks through world coordinates, wheel and middle-button drags, command line, dialogs) with screenshots read and then deleted; full sweeps of every menu leaf and every tool-set button (result, dialog title, prompt, history, console errors, engine state after each); dialog sweeps in both languages with clipping detection; label comparison between languages; hostile commands and files; recovery, save and reopen.
- Not verifiable here: native file pickers (Open and Save use the browser pickers in Chrome; tests use the file input and the download path), real Safari, browser-reserved shortcuts, performance on the optimised wasm (the 20 000-line file opened in 0.4 s on the dev build, which is a lower bound for risk, not a measurement of the plan's 20 MB target).
- The specs: `scripts/test-scope.sh e2e qa1/ --project chromium` runs green (34 skipped, 1 passed: QA1-001 guard). With `QA1_RUN_FIXME=1` the 34 tracked specs run and fail on the current build (red verified on Chromium; QA1-001 verified red on WebKit). Firefox and WebKit scoped runs are green (WebKit: 35 skipped).
