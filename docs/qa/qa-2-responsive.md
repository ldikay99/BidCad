# QA-2 — Responsive and touch QA of BidCad

Task: Q.9. Build under test: branch base `7cc82e0`, development wasm build, production web bundle served by `vite preview`. Browsers: Chromium (primary, full sweep and touch), Firefox and WebKit (Playwright builds, layout specs only). Languages: English and Spanish UI.

Nothing in the product was changed. The only additions are this report, `e2e/specs/qa2/*.spec.ts` (four files, 71 tests), and `e2e/support/qa2.ts`. The specs are the contract for task Q.10: they assert the expected behaviour of every defect below and are registered with `bug(...)`, which is `test.fixme` unless `QA2_RUN_FIXME=1`. When a defect is fixed, change its `bug(...)` to `test(...)` (the single switch is in `e2e/support/qa2.ts`).

## 1. Summary

The owner's report is right, and the cause is one structural defect, not many small ones. **The workbench has no responsive layout at all**: there is not a single `@media` rule in the workbench or the UI kit, the two docks have fixed pixel widths (tool sets 220 px, palettes 360 px, both user-resizable but never collapsing), the menu bar never collapses, the status bar never collapses, and, worst of all, the root grid has an automatic column, so the **whole shell has a minimum width of 1131 px in English (1163 px in Spanish)**. In a narrower viewport the shell is laid out at that width and then cut off by `overflow: hidden`: nothing wraps, nothing scrolls, nothing is reachable.

What a person sees:

- **Phone portrait (360 px)**: the menu bar shows File to Insert only (7 of 11 menus are cut off), the language and theme buttons are gone, the Layers and Properties palettes do not exist on screen, the status bar shows only the coordinates, the canvas is 136 px wide, and the command line starts at x = 315 so only 45 px of it are visible. The start page's first button reads "New Drawing (Me".
- **Tablet portrait (768 px)**: the palettes dock starts at x = 771 and is entirely off screen; five of the nine drafting toggles (OSNAP to QP) and the language and theme buttons are cut off.
- **Tablet landscape (1024 px) and small laptop**: the dock is partly cut off at 1024 (the colour and plot columns of the Layers list, the language and theme buttons, the QP toggle). From 1280 px up the product is usable on a mouse.
- **200 % browser zoom** (a 1440x900 window is then 720x450 CSS px) behaves like a phone held sideways: Help is cut off, the command line sticks out, the dock is unreachable.
- **Touch**: a tap selects and a tap opens a menu, but there is **no way to zoom or pan with fingers** (pinch and two-finger drag do nothing; a one-finger drag always draws a selection window), a long press does nothing, **a second finger touching the canvas during a drawing command places a point** (two fingers drawn "pinching" during LINE added two line segments), pick and grip hit radii are about 5 and 8 px (a fingertip needs 12 px or more), and every control is smaller than 44 px (menu items and toolbar buttons are 24 px tall, layer toggles 20 px, splitters 4 px).
- **Short viewports** (a phone held sideways, or a phone with the on-screen keyboard up): the chrome (menu bar, toolbar, file tabs, status bar) uses 117 px, the floating command panel another 89 px, so in 360 px of height only 142 px (39 %) are canvas, and in 200 px of height none. 14 of the 21 distinct dialogs are taller than a 360 px viewport (their title is cut off above the screen) and two of them (Lineweight, Keyboard Shortcuts) lose their buttons below it.
- **Opening many drawings breaks the layout at any screen size**: from about the 11th open drawing (at 1280 px) the file-tab strip widens the whole shell, which pushes the palettes dock, the Help menu and the language and theme buttons off the right edge of a 1280 px window (the tab strip has `overflow-x: auto`, but its parent grid column grows instead of letting it scroll). With 14 drawings the shell is 1676 px wide.

Things that already work, and must not regress (they are the guard specs): from 1280x720 up to 2560x1440 the layout is fine in both languages; dialogs fit 360x740, 768x1024, 1024x768 and every desktop size; menus taller than the viewport scroll; tap select, tap on a menu and mouse input work; `100dvh` and the viewport meta tag are already used.

Counts of what was exercised on Chromium: 10 viewports in English, 5 in Spanish, 22 menu entries that open dialogs (21 distinct dialogs) opened and resized to 6 viewports each in English, 18 entries in Spanish, all 11 menus opened at 4 viewports, 14 open drawings, grip and pick tolerance sweeps (8 distances each), pinch, two-finger pan, one-finger drag, long press and a second-finger test through the browser's touch events, a dynamic-input bubble sweep, and simulated on-screen keyboard heights. The same layout contract was run on Firefox and WebKit (section 8).

## 2. Ranked issues

Severity scale: blocker = a supported viewport or input method cannot use the product, major = a core workflow is blocked or misleading there, minor = workaround exists, cosmetic = polish. Spec column: file in `e2e/specs/qa2/` (L = `qa2-layout`, D = `qa2-dialogs`, T = `qa2-touch`, B = `qa2-breakpoints`).

| Rank | ID | Severity | Area | Viewports | Browsers | Symptom | Owner | Spec |
|------|----|----------|------|-----------|----------|---------|-------|------|
| 1 | QA2-001 | blocker | shell layout | every width under 1131 px (EN) or 1163 px (ES): phone, tablet portrait and landscape, 200 % zoom | all three | The root grid column is `auto`, so the shell has a minimum width of 1131 px; below it everything is laid out wide and clipped | frontend-engineer | L |
| 2 | QA2-003 | blocker | file tabs | any, from 12 open drawings at 1280 px | Chromium (layout is engine independent) | The tab strip widens the whole shell instead of scrolling; dock, Help and theme buttons are pushed off screen | frontend-engineer | L |
| 3 | QA2-007 | blocker | docks | phone, tablet portrait, 200 % zoom (partly tablet landscape) | all three | Layers and Properties palettes are off screen and no control opens them | ui-designer + frontend-engineer | L |
| 4 | QA2-005 | blocker | menu bar | phone (7 of 11 menus), phone landscape and 200 % zoom (Help) | all three | The 645 px menu bar never collapses; menus are unreachable | ui-designer + frontend-engineer | L |
| 5 | QA2-004 | blocker | command line | phone, phone landscape, 200 % zoom | all three | The command line sits at x = 315..742: cut off at any width under 742 px | frontend-engineer | L |
| 6 | QA2-011 | blocker | touch | any touch device | Chromium (touch emulation) | Pinch (spread and close) does not zoom | cad-interaction-engineer | T |
| 7 | QA2-012 | blocker | touch | any touch device | Chromium | Two-finger drag does not pan; a finger has no other way to pan | cad-interaction-engineer | T |
| 8 | QA2-006 | major | status bar | phone (9 of 9 toggles), tablet portrait (5), tablet landscape (QP), 200 % zoom (6) | all three | Drafting toggles SNAP to QP are cut off and nothing reveals them | ui-designer + frontend-engineer | L |
| 9 | QA2-002 | major | canvas | phone, phone landscape, 200 % zoom | all three | The canvas box is 543 px wide whatever the viewport; on a phone 136 px of it show and the renderer draws to the full box, so the drawing centre is off screen | frontend-engineer | L |
| 10 | QA2-014 | major | touch | any touch device | Chromium | A second finger on the canvas during a command is a second click: two fingers "pinching" during LINE drew two segments | cad-interaction-engineer | T |
| 11 | QA2-010 | major | dialogs | phone landscape (740x360), 200 % zoom (720x450) | Chromium | 14 of 21 dialogs are taller than the viewport; their title is cut off and two lose their buttons | ui-designer + frontend-engineer | D |
| 12 | QA2-008 | major | vertical space | phone landscape (740x360) | all three | Only 142 px (39 %) of 360 px is canvas: chrome 117 px plus a floating command panel of 89 px | ui-designer | L |
| 13 | QA2-009 | major | on-screen keyboard | 360x400 and 740x200 (keyboard up) | all three | The panel and chrome do not give way: 183 px (46 %) of canvas at 400 px, 0 px at 200 px; the command line leaves the screen | frontend-engineer | L |
| 14 | QA2-013 | major | touch | any touch device | Chromium | A long press on the canvas does nothing; there is no shortcut menu or right-click equivalent on touch | cad-interaction-engineer | T |
| 15 | QA2-015 | major | touch targets | any touch device | Chromium | 71 main controls are smaller than 44x44 px (menu items 24 px tall, toolbar 24 px, tool buttons 32 px) | ui-designer | T |
| 16 | QA2-017 | major | touch pick | any touch device | Chromium | A tap 8 px from a line selects nothing (pick radius about 5 px); a grip needs a tap within about 8 px | cad-interaction-engineer | T |
| 17 | QA2-016 | minor | touch targets | any touch device | Chromium | Layer toggles are 20x20, the file-tab close buttons 24, the command input is 16 px tall, splitters are 4 px wide | ui-designer | T |
| 18 | QA2-020 | minor | start page | phone | all three | The start page is centred in the clipped canvas: its buttons are cut off ("New Drawing (Me") | frontend-engineer | L |
| 19 | QA2-018 | minor | dynamic input | any, near the canvas right edge | Chromium | The distance and angle bubble does not flip: with the pointer 12 px from the right edge it spans 200 px past the canvas (over the dock) | cad-interaction-engineer | L |
| 20 | QA2-019 | minor | large displays | 2560x1440 | Chromium | The command history is 1946 px wide; type stays at 13 px and the docks at 220 and 360 px, so the UI is tiny | ui-designer | L |
| 21 | QA2-021 | minor | touch policy | any touch device | Chromium | No `overscroll-behavior` or `touch-action` outside the canvas: pull-to-refresh and double-tap zoom stay enabled on the chrome | frontend-engineer | T |

The breakpoint specs (`QA2-BP ...` in B and D) are not issues but the acceptance contract; section 5 lists which hold today.

## 3. Defect details

Every reproduction below is what the spec does. Sizes are CSS pixels, English UI unless stated, measured after the engine, the tool sets and the toolbar have finished loading (a measurement taken a moment earlier reads a narrower shell).

### QA2-001 The shell has a minimum width and is clipped below it

- Reproduce: open the app at 360x740, 768x1024, 1024x768 or 720x450. Measure `header`, the quick access toolbar, the file tab row, `footer` and the canvas row: all are 1131 px wide (1163 px in Spanish), the viewport is narrower, `document.documentElement.scrollWidth` equals the viewport (the root is `overflow-hidden`), so nothing scrolls.
- Cause: `Workbench.tsx` root is `grid size-full grid-rows-[...] overflow-hidden` with no column template, so its single column is `auto` and grows to the widest row (header and status bar content). Items inside (tool sets 220 + splitter 4 + canvas + splitter 4 + palettes 360) are laid out at that width.
- Fix direction: `grid-cols-[minmax(0,1fr)]`, `min-w-0` on every row, and the collapsing behaviour of section 5. This one change moves the clipping from the shell to its parts but does not make them usable; QA2-002 to QA2-009 are what a person needs after it.
- Spec: `QA2-001 the workbench shell is laid out for the WxH viewport` for 360x740, 768x1024, 1024x768 and 720x450.

### QA2-003 Many open drawings widen the whole workbench

- Reproduce: at 1280x720, File > New Drawing (Metric) thirteen times (14 tabs). The tab row, header, status bar and canvas row become 1676 px wide (1555 px with 13 tabs, where the palettes dock starts at x = 1195 in a 1280 px window instead of 920), the Help menu and the language and theme buttons leave the window, and the "+" and the close buttons of later tabs are off screen. Each tab is about 115 px, so the shell outgrows a 1280 px window from about the 11th drawing.
- Cause: the tab list has `overflow-x: auto` but sits in the same auto grid column as everything else (QA2-001), so the column grows to the tab strip's content width and the strip never overflows.
- Fix direction: `min-w-0` through the chain, scroll the active tab into view, and add previous / next chevrons or an "all drawings" dropdown (the Window menu already lists them).
- Spec: `QA2-003 opening many drawings scrolls the file tabs instead of widening the whole workbench`.

### QA2-007 Layers and Properties palettes cannot be reached

- Reproduce: open at 360x740 or 768x1024: `aside[aria-label="Palettes"]` is at x = 771 (EN), the region "Properties" and the grid "Layers" are outside the viewport, and no on-screen button opens them. At 1024x768 the dock is 253 px visible of 360: the layer colour, linetype, lineweight and plot columns are cut off.
- Fix direction: below the dock breakpoint the dock becomes a drawer (right side sheet on tablets, bottom sheet on phones) opened by a "Layers" or "Properties" button in the header or a bottom bar; the two palettes stay the same components.
- Spec: `QA2-007 the Layers and Properties palettes can be reached at WxH` for 360x740, 768x1024 and 720x450. It accepts either a dock that fits or a button named `Palettes`, `Properties`, `Layers` or `Panel` that reveals them; extend the opener pattern in the spec if the designer names the control otherwise.

### QA2-005 The menu bar does not collapse

- Reproduce: at 360x740 the menu items File, Edit, View and Insert are visible; Format (x = 308) to Help (x = 703) are outside the 360 px viewport. At 740x360 and 720x450 only Help is cut off (right edge 753 px). The items are 24 px tall (touch) and have no overflow menu or scroll. Menus taller than the viewport do scroll (checked at 360 px tall).
- Fix direction: under about 900 px replace the bar with one "Menu" button that opens a full-height sheet (or horizontally scrolling bar with edge fades), with the submenus as drill-down lists; keep the same menu model.
- Spec: `QA2-005 every menu can be reached at WxH` for 360x740, 740x360 and 720x450 (accepts a fitting bar or a button named `Menu`).

### QA2-004 The command line leaves the screen

- Reproduce: at 360x740, 740x360 and 720x450 the command input is at x = 315 with width 427 (right edge 742): 45 px visible at 360. The panel is an `absolute inset-x-3 bottom-3` box inside the canvas box, which is itself wider than the viewport (QA2-002). At 720x450 it is not usable either; at 768 it just fits. Typing still works because focus can move to an off-screen input, which hides the problem.
- Fix direction: dock the command line as a full-width row above the status bar below the tablet breakpoint (in flow, not floating), with history collapsed to the last line and a toggle for the full history.
- Spec: `QA2-004 the command line is fully on screen and usable at WxH`.

### QA2-011 No pinch zoom, QA2-012 no two-finger pan

- Reproduce (touch context, 1024x768, a 100-unit line, Zoom Extents): two touch points at the canvas centre, 80 px apart, spread to 320 px (and the reverse for pinch in). The view's pixel size does not change (0.193 before and after). Two fingers dragged 80 px to the right: the view centre stays at x = 50. The canvas has `touch-action: none` and forwards pointer events only; `CanvasHost` has no multi-pointer handling (the WebKit trackpad `gesturechange` and Ctrl+wheel paths exist, but not touch pinch).
- Also: a single-finger drag on empty canvas starts a selection window (and a press held still then dragged draws a lasso). That is a valid choice for a selection tool, but it leaves a phone with no pan unless the two-finger gesture exists; the designer decides whether a one-finger drag pans when no command is running (the spec only requires the two-finger gesture).
- Fix direction: track active pointers on the canvas; two touch pointers start a gesture that sends `view.zoom` (factor, around the midpoint) and the engine pan; cancel any selection window or command click in progress when the second pointer arrives (QA2-014).
- Specs: `QA2-011 spreading two fingers ... zooms in`, `QA2-011 pinching two fingers together ... zooms out`, `QA2-012 dragging two fingers ... pans the drawing`.

### QA2-014 A second finger is a second click

- Reproduce (touch, 1024x768): type `line 0,0`, then put two fingers on the canvas, move them 20 px apart and lift. The prompt shows "Specify next point" twice and the drawing has two new line segments (the sentinel `point 50,50` that follows ends at 3 entities instead of 1). Chromium reports the second finger as `pointerdown` with `isPrimary = false` and `button = 0`; `onDown` handles every pointerdown.
- Fix direction: ignore non-primary pointers for clicks, cancel the pending press when a second pointer arrives, and never send a click for a multi-touch gesture.
- Spec: `QA2-014 a second finger touching the canvas during LINE does not place a point`.

### QA2-006 Drafting toggles cut off

- Reproduce: at 360x740 SNAP to QP are all outside the viewport (the status bar is 1131 px wide, only the layout tabs and coordinates show); at 768x1024 OSNAP to QP; at 1024x768 QP; at 720x450 POLAR to QP.
- Fix direction: a "Drafting aids" button that opens a popover or sheet with the nine toggles as large switches, plus one-glyph icons for the most used (SNAP, ORTHO, OSNAP) when there is room.
- Spec: `QA2-006 every drafting-aid toggle in the status bar can be reached at WxH` for 360x740, 768x1024, 1024x768 and 720x450.

### QA2-002 The canvas box is wider than the screen

- Reproduce: at 360x740 `[data-testid=canvas-host]` is x = 224..767 (543 px) in a 360 px viewport (136 px visible, 38 %); at 740x360 right edge 767 in 740; at 720x450 right edge 767 in 720. The engine receives the full 543 px size through `input.resize`, so Zoom Extents and the origin crosshair fit the cut-off box, not what is on screen.
- Fix direction: follows from QA2-001 and the docks becoming drawers; the canvas must be the flexible column (`minmax(0, 1fr)`) at every breakpoint.
- Spec: `QA2-002 the canvas is fully on screen and at least half as wide as the WxH viewport` for 360x740, 740x360 and 720x450.

### QA2-010 Dialogs taller than a short viewport

- Reproduce: open a dialog at 1440x900, then resize the window to 740x360 (a phone turned sideways) or 720x450 (200 % zoom). The dialog is centred with `top: 50%` and `translateY(-50%)`; its body is `max-h-[60vh]` but the header (about 70 px) and footer (about 60 px) are not counted, so the content box exceeds the viewport. Examples at 740x360: Layer Properties Manager is 382 px tall (y = -11), Lineweight 432 px (y = -36; **OK and Cancel are below the screen**), Keyboard Shortcuts 400 px (y = -20; **Reset all and Close are below the screen**), Linetype Manager, Text Style, Dimension Style, Table Style, Multileader Style, Drafting Settings, Options, Hatch and Gradient, Insert Table, Insert Block and Command Reference each 364..382 px (title clipped above the screen); Select Color, Point Style, Drawing Units, Quick Select, Find, About and Save As fit. At 720x450 Keyboard Shortcuts (472 px) and Table Style (472 px, and 720 px wide at 720) still overflow. The Spanish dialogs behave the same (Spanish Keyboard Shortcuts loses "Restablecer todo" and "Cerrar"). At 360x740, 768x1024 and 1024x768 every dialog fits (guard spec).
- Fix direction: `DialogFrame` / `Dialog` becomes a flex column with `max-height: calc(100dvh - 2rem)`, a scrolling body and a pinned footer; below 640 px wide or 480 px tall dialogs become full-screen sheets. The fix is in the shared component, so it covers all 24 dialogs at once.
- Spec: `QA2-010 the <dialog> dialog fits a phone held sideways (740x360) and a 200 % zoomed window (720x450)` for 12 dialogs, plus the Spanish Keyboard Shortcuts dialog.

### QA2-008 Vertical budget on a phone held sideways

- Reproduce: at 740x360 the chrome takes 89 px at the top (menu bar 32, quick access 32, file tabs 24) and 28 px at the bottom (status bar); the floating command panel (history 62 + input row 27) takes another 89 px of the 243 px canvas box. Canvas above the panel: 142 px = 39 % of the screen. The tool sets panel shows 97 px of tab strip (the seven tool-set tabs wrap onto 4 rows) and about 146 px of tools, and scrolls.
- Fix direction: at heights under 480 px merge the quick access toolbar into the header, hide the file tab row behind the active tab name, make the command panel one input row (history on demand), and show the tool sets as an overlay.
- Spec: `QA2-008 on a phone held sideways at least half of the screen height is canvas above the command line`.

### QA2-009 On-screen keyboard

- Reproduce (simulated by shrinking the window, the keyboard does not exist in headless browsers): at 360x400 the canvas above the command panel is 183 px (46 %, the target is 50 % = 200 px); at 740x200 it is 0 px and the command input at y = 139 collides with the chrome. Neither the panel nor the chrome gives way.
- Also (not testable here): the page has no `interactive-widget=resizes-content` in the viewport meta, so on Android the keyboard may overlay the fixed bottom controls rather than shrink the layout; on iOS use `visualViewport` resize events.
- Fix direction: as QA2-008, and a collapsed state for the command history when the keyboard is up.
- Spec: `QA2-009 with the on-screen keyboard open ... the canvas and the command line stay usable`.

### QA2-013 Long press does nothing

- Reproduce (touch, 1024x768): hold one finger on the empty canvas for 4 s. No menu appears. The canvas blocks `contextmenu` and the timed right-click (`rightClick.ts`) only accepts `pointerType === "mouse"`.
- Fix direction: a long press (about 500 ms, movement under 8 px) opens the same shortcut menu as a right click, or acts as Enter during a command.
- Spec: `QA2-013 pressing and holding a finger on the canvas opens the shortcut menu`.

### QA2-015 Touch targets

- Reproduce: a touch context (`hasTouch`, so `pointer: coarse` matches) at 1366x768: menu items are 43..85 px by 24, quick-access buttons 24x24, file tabs 86x24, tool-set tabs 24 tall, tool buttons 32x32, status toggles 24 tall, palette tabs 24 tall. 71 controls are smaller than 44x44 (the common minimum for fingers).
- Fix direction: tokens switched by `@media (pointer: coarse)` raise the control height to 44 px (header and toolbar 48, tool buttons 44, tab strips 44) while desktop density stays.
- Spec: `QA2-015 on a touch screen the main controls are at least 44 x 44 px`.

### QA2-016 Tiny controls

- Reproduce: the same context: layer visibility, freeze, lock and plot toggles are 20x20, tab close buttons 24x24 (under the 44 recommendation; the layer toggles are under the 24 px minimum of WCAG 2.2 SC 2.5.8), the command input is 16 px tall, the splitters are 4 px wide, and the layers splitter is 4 px high.
- Fix direction: 44 px touch rows in the Layers palette with larger toggles; on coarse pointers hide splitters (the drawers replace them) or give them a 24 px hit area.
- Spec: `QA2-016 on a touch screen no control or splitter is smaller than 24 px`.

### QA2-017 Pick and grip radius

- Reproduce (touch, 1366x768 desktop-size): select nothing, tap 4 px above a line: selected; tap 8 px, 12, 16, 20, 24, 32 px above: nothing is selected (pick radius under 8 px). With the line selected, a tap 6 px diagonal from an end grip starts STRETCH; 13 px diagonal does not.
- Fix direction: pick and grip apertures in the engine take the pointer type; touch uses at least 12 px (cursor box about 24 px).
- Spec: `QA2-017 tapping 12 px away from a line selects it`, `QA2-017 tapping 12 px away from a grip ... starts the stretch`.

### QA2-020 Start page clipped

- Reproduce: File > Close All at 1280x720, then resize to 360x740: the start page (`section[data-testid=start-page]`) is `absolute inset-0` in the clipped canvas (QA2-002), its content column is centred at x = 224 + 271 and cut off at 360 px; the first button shows "New Drawing (Me". It is the first screen a phone user sees after closing a drawing.
- Spec: `QA2-020 the start page buttons stay on screen when the window is a phone`.

### QA2-018 Dynamic input bubble does not flip

- Reproduce: at 1280x720 zoom to the window -5,-5 to 15,15, start `line 0,0`, move the pointer to 12 px from the canvas right edge: the bubble (distance and angle fields, 207 px wide) spans x = 913 to 1120 while the canvas ends at 916; it floats over the palettes dock. The bubble also disappears over the command panel.
- Fix direction: place the bubble inside the canvas box; flip left or above near the right or bottom edge.
- Spec: `QA2-018 the dynamic input bubble stays inside the canvas when the pointer is near its right edge`.

### QA2-019 Large displays

- Reproduce: 2560x1440: the command history and prompt row are 1946 px wide (a line 300 characters long), body type is 12 to 13 px, docks are 220 and 360 px (14 % of the width). The layout works but is hard to read; there is no UI scale and no maximum width for the panel.
- Spec: `QA2-019 on a 2560x1440 display the command history stays a readable width` (at most 960 px).

### QA2-021 Page-level touch policy

- Reproduce: `getComputedStyle(documentElement).overscrollBehaviorY` is `auto` and the workbench root has `touch-action: auto`. On a phone, pulling down on the palettes or the status bar triggers pull-to-refresh, and double-tapping the chrome zooms the page; a pull-to-refresh reloads the page and the open drawings with it (recovery exists, but the gesture should not exist). Only the canvas has `touch-action: none`.
- Fix direction: `overscroll-behavior: none` on `html` and the workbench root, `touch-action: manipulation` on the chrome (the shell owns the document; the embeddable workbench should set it on `.bidcad-root` only).
- Spec: `QA2-021 the page opts out of pull-to-refresh and double-tap zoom so the workbench owns its gestures`.

## 4. Observations without a spec

- Spanish: the tool-set tabs "Annotate", "Blocks" and "Utilities" and the file tab name "Drawing1" stay in English (QA1-011, QA1-029); several Spanish headers wrap (the Linetype and Lineweight column headers of the Layers list take two lines even at 1280 px). Spanish menus at the first moment after load show "Waiting for the drawing engine" for Edit, View and Insert until the registry arrives (the shell is wider than the viewport anyway).
- WebKit: the canvas stays blank (QA1-001); all layout numbers match Chromium and Firefox.
- Menus: Radix menus keep inside the viewport (collision handling) and scroll when taller than the viewport; a measurement taken in the first frames after opening (before placement) can read a menu above the screen. No defect found.
- The tab key and arrow keys moving focus to off-screen controls do not scroll the clipped shell (the root has `overflow: hidden` and no scroll position), so keyboard users cannot reveal them either.
- Hover-only affordances (tooltips, cursor-only crosshair, `cursor-none`) have no touch equivalent; check them in the Q.10 design (tool names on long press or in a label row).
- The viewport meta tag lacks `viewport-fit=cover` and no `env(safe-area-inset-*)` is used: on a notched phone in standalone PWA mode the header and the bottom bar can sit under the status bar or the home indicator. Not testable in headless browsers.
- The device pixel ratio is handled (`ResizeObserver` plus a `resolution` media query send `dpr` to the engine); a 1440x900 window at 2x has the same CSS size as the laptop breakpoints and showed no difference in the layout metrics. Sharpness of the GPU canvas at 2x was not measured.

## 5. Proposed breakpoint model (input for the ui-designer, Q.10)

Widths are CSS pixels of the viewport; the rules combine with height and pointer rules. One model, one set of components; only the arrangement changes.

| Breakpoint | Width | Layout |
|------------|-------|--------|
| XL | 1440 and up | Today's layout. Tool sets 220 and palettes 360 as resizable docks. Command panel capped at 960 px wide. Optional UI scale (QA2-019). |
| L | 1100 to 1439 | Same, but the tool sets collapse to an icon rail (56 px) with a flyout, giving the canvas at least 55 % of the width. Everything fits (the minimum width of the shell must be below 1100). |
| M | 768 to 1099 (tablet landscape, small laptop, 200 % zoom of a laptop) | Tool sets as an icon rail; palettes as a right drawer (320 px, overlays the canvas, opened from "Layers" and "Properties" buttons in the header; Esc and a tap outside close it); status bar keeps SNAP, GRID, ORTHO, OSNAP and puts the others in "Drafting aids"; menu bar stays when it fits, otherwise "Menu". |
| S | 480 to 767 (tablet portrait, phone landscape width) | Header: "Menu" button, active drawing name with a dropdown of all drawings, undo and redo, language and theme in the Menu. File tab strip hidden (dropdown instead). Tool sets and palettes both as drawers. Command line docked as one row above the status bar, history on demand. Status bar: coordinates and one "Drafting aids" button. |
| XS | below 480 (phone portrait) | Canvas is full width; a bottom bar with Tools, Layers, Properties, Aids; the command line is a docked row that the on-screen keyboard pushes up (use `visualViewport`, and `interactive-widget=resizes-content` in the viewport meta); dialogs open as full-screen sheets with a pinned footer. |
| Short | height below 480 | Merge the quick access toolbar into the header, no file tab row, command panel one row; drawers cover at most 70 % of the width. At 360 px of height the canvas still gets at least 50 %. |
| Coarse pointer | `pointer: coarse` | 44 px controls (QA2-015, QA2-016), splitters replaced by drawers, pick radius 12 px or more (QA2-017), pinch and two-finger pan (QA2-011, QA2-012), long press as right click (QA2-013), second finger never clicks (QA2-014), page-level touch policy (QA2-021). |
| Large | 1920 and up | Optional UI scale of 125 % or 150 % in Options; command panel capped (QA2-019). |

Mechanics that every breakpoint needs: the root grid column is `minmax(0, 1fr)` and every row has `min-w-0` (QA2-001, QA2-003); `100dvh` for height (already used) and `env(safe-area-inset-*)` with `viewport-fit=cover`; the shared `Dialog` has `max-height: calc(100dvh - 2rem)` with a scrolling body (QA2-010); the engine receives the visible canvas size (QA2-002); drawers are modal below M (focus trap, Esc, tap outside) and docked at M and above.

The breakpoint specs use the contract of section 6; where the final widths differ from this table the designer changes the widths in the spec's `BREAKPOINTS` table only.

## 6. The breakpoint contract (acceptance for Q.10)

At every viewport of the table below, in English and, at 360, 768, 1280 and 1920 wide, in Spanish, the workbench must satisfy, with the engine ready:

1. no shell row (menu bar row, quick access, file tabs, status bar, canvas row) is wider than the viewport, and the page does not scroll sideways;
2. no interactive control sticks out of the viewport unless a scrolling container that is itself on screen holds it;
3. the command line input is fully on screen, at least 120 px wide, and accepts typing;
4. the drawable canvas (above the command panel) is at least half of the viewport width and half of its height;
5. every dialog opened there is fully inside the viewport (or scrolls inside it with its buttons reachable).

Status of the contract on the current build (`QA2-BP ...` specs; "holds" = guard `test`, "fails" = tracked `bug`):

| Breakpoint | Size | Layout contract (1 to 4) | Dialogs (5) |
|------------|------|--------------------------|-------------|
| phone | 360x740 | fails (shell 1131 wide, canvas 38 % wide, command line cut off) | holds |
| phone-landscape | 740x360 | fails (shell 1131 wide, canvas 39 % tall) | fails (14 of 21 dialogs) |
| tablet-portrait | 768x1024 | fails (dock off screen, toggles cut off) | holds |
| tablet-landscape | 1024x768 | fails (shell 1131 wide, QP and theme cut off) | holds |
| laptop | 1280x720 | holds | holds |
| laptop-1366 | 1366x768 | holds | holds |
| desktop-1080 | 1920x1080 | holds | holds |
| desktop-1440 | 2560x1440 | holds | holds |
| zoom-200 | 720x450 | fails (as a phone held sideways) | fails (Keyboard Shortcuts, Table Style) |

## 7. Fix plan by owner

No time estimates. IDs link to the specs in `e2e/specs/qa2/`; the order inside each owner follows the ranking.

- **ui-designer** (layout spec first, as input to the others): the breakpoint model of section 5 as real tokens and a drawer / sheet pattern; QA2-005 menu collapse, QA2-006 drafting aids popover, QA2-007 drawer for the palettes, QA2-008 vertical budget, QA2-015 and QA2-016 coarse-pointer density, QA2-019 large display scale.
- **frontend-engineer**: QA2-001 and QA2-003 first (they unblock everything: `minmax(0, 1fr)`, `min-w-0`, scrollable tabs), then QA2-002, QA2-004, QA2-007, QA2-005, QA2-006 and QA2-009 following the designer's pattern, QA2-010 in the shared `Dialog` and `DialogFrame`, QA2-020, QA2-021.
- **cad-interaction-engineer** (touch input, opus): QA2-011, QA2-012, QA2-014 together (a pointer-tracking state machine on the canvas: one pointer is a click or a selection gesture, two pointers are pinch and pan and cancel the first), QA2-013 long press, QA2-017 touch pick and grip radius (pairs with the engine's aperture), QA2-018 bubble placement.
- **gpu-renderer-engineer** and **cad-geometry-engineer**: nothing required. Receive the visible canvas size only (QA2-002).
- When a defect is fixed, flip its specs from `bug(...)` to `test(...)`; where the final control names differ from the patterns in the specs (`Menu`, `Palettes`, `Layers`, `Properties`, `Drafting aids`), adjust the `opener` regular expressions in `qa2-layout.spec.ts`.

## 8. How the testing was done, and limits

- Environment: development wasm, `pnpm --filter web build`, `vite preview` on port 47314 (the specs run through `scripts/test-scope.sh e2e qa2/` with the preview and CSP ports set to 47314 and 47315); Playwright 1.64.1 headless, one browser at a time, one worker; scratch in `$HOME/.cache/bidcad/work/Q.9/` (deleted at the end). The Playwright browser build for this version (Chromium headless shell 1248, Firefox, WebKit) was installed for the task because the previous one no longer matched.
- Method: scripted sessions that behave like a person (menus by role and name, command line, canvas through world coordinates, touch through `hasTouch` contexts and the browser's `Input.dispatchTouchEvent`), screenshots read and deleted, geometry read from the DOM (bounding boxes of landmarks and of every control, computed overflow) after the engine had loaded its registry; dialogs opened in a desktop window and then resized to the viewport under test (rotation and zoom); on-screen keyboard simulated by shrinking the viewport height.
- Viewports: 360x740, 740x360, 768x1024, 1024x768, 1280x720, 1366x768, 1920x1080, 2560x1440, 720x450 (200 % zoom) and 1440x900 at device scale 2. Touch at 1024x768 and 1366x768 (`hasTouch` makes `pointer: coarse` and `hover: none` match).
- Not verifiable here: real devices and real browsers on them (iOS Safari touch and keyboard behaviour, Android Chrome pull-to-refresh and `interactive-widget`, notches and safe areas), the real on-screen keyboard, multi-touch on Firefox and WebKit (Playwright cannot emulate it; the touch specs skip those projects), hover-only affordances on touch, pixel sharpness of the GPU canvas at 2x, performance on mid-range phones, and browser zoom itself (200 % zoom is emulated by a 720x450 CSS viewport, which is what the page sees).
- Measurements taken before the engine's registry has loaded read a narrower shell (the toolbar and status bar are filled later); every number in this report and every spec waits for the final layout first.
- The specs: see section 9.

## 9. Verification of the specs

Commands (from the repository root, with `BIDCAD_PREVIEW_PORT=47314 BIDCAD_CSP_PORT=47315`):

- `scripts/test-scope.sh e2e qa2/ --project chromium`: specs green with the tracked ones skipped.
- `QA2_RUN_FIXME=1 scripts/test-scope.sh e2e qa2/ --project chromium`: the tracked specs run for real and fail on the current build; the guards pass.

Results on the build under test (71 specs: 58 tracked defects and 13 guards):

| Run | Result |
|-----|--------|
| Chromium, `scripts/test-scope.sh e2e qa2/ --project chromium` | 13 passed (the guards), 58 skipped (the tracked specs): green |
| Chromium, `QA2_RUN_FIXME=1` | 58 failed (every tracked spec, each for the reason in section 3), 13 passed (the guards) |
| Firefox and WebKit, same command with `--project firefox --project webkit` | 13 passed and 58 skipped on each: green |
| Firefox and WebKit, `QA2_RUN_FIXME=1`, file `qa2-layout` | 26 of 26 failed on each, with the same numbers as Chromium (shell 1131 px wide, 1676 px with 14 drawings; menus, toggles and palettes unreachable; command line at 315..742) |

The guards are the six desktop breakpoint specs (1280, 1366, 1920, 2560 in English, 1280 and 1920 in Spanish) and the seven dialog specs of the breakpoints where dialogs fit (360x740, 768x1024, 1024x768, and the four desktop sizes). The touch specs skip on Firefox and WebKit (multi-touch is emulated through the Chromium protocol). The `QA2-BP` specs and `QA2-010` at the end of `qa2-dialogs.spec.ts` take about 10 s each (they open and resize several dialogs); the whole Chromium tracked run takes about 12 minutes on the shared machine.
