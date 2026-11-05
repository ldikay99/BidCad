# Own controls and the no-native rule

Design contract for Q.13 (colour picker everywhere) and Q.14 (no native UI). It lists the controls BidCad draws
itself, which one to use for what, and what replaces each native element. Everything lives in `packages/ui-kit`
and is themed with the `--bc-*` tokens in dark and light (R-40). Sizes follow the control tokens, so a coarse
pointer gets 44 px targets without extra rules (see `responsive.md`, section 7). Everything stays inside the
viewport (R-41): overlays flip, shift and clamp, and scroll inside themselves when they are taller than the room.

## 1. The rule

R-40: nothing native. No browser or OS control, colour, menu, tooltip or scrollbar shows through, and no system
accent colour or `color-scheme` default leaks into the UI.

| Native element or behaviour | Never use | Use instead |
|-----------------------------|-----------|-------------|
| `<select>` | any | `Select` (fixed list), `Combobox` (free text with suggestions) |
| `<datalist>`, `<input list>` | any | `Combobox` |
| `<input type="color">` | any | `ColorSwatchButton` (swatch that opens the picker), `ColorPicker` (inline) |
| `<input type="date \| time \| datetime-local \| month \| week">` | any | `Input` with `inputMode`, or a dedicated own control when one exists |
| `<input type="number">` | any | `Input` with `inputMode="numeric" \| "decimal"` and your own parsing; the arrow-key stepping of `ColorField` is the pattern |
| `<input type="range">` | any | an own slider (`Surface` is the drag and keyboard core the colour picker uses) |
| `<input type="checkbox" \| "radio">` | visible ones | `Checkbox`, `Radio`, `RadioTile`, `Toggle` |
| `title="..."` on any element | any | `Tooltip` / `WithTooltip` for hover text, `aria-label` for the accessible name |
| `<title>` inside an SVG | any | the `Icon` `title` prop (it sets `aria-label`; it never renders a `<title>`), plus `Tooltip` |
| native context menu, `<menu>` | any | `ContextMenu`, `MenuBar`, `OverflowMenu` |
| default scrollbars | any | none to write: `base.css` themes every scroll container under `.bidcad-root` |
| system focus ring, selection, autofill, caret, accent colour | any | set in `base.css` from tokens; do not override with system colours |
| `window.alert / confirm / prompt` | any | `Dialog` |

Hidden form shims are not violations: inside a `<form>`, the Radix checkbox and radio add an invisible
`<input type="checkbox" aria-hidden tabindex="-1">`. The checks below ignore exactly those. (`Select` adds none:
it is built on the Popover, see 3.4.)

## 2. Checks

Two checks keep the rule true. Both are exported from `@bidcad/ui-kit` subpaths so the web app and the
workbench use the same ones.

**Source check** (`@bidcad/ui-kit/lint`, Node): scans component sources and fails on `<select`, `<datalist`,
`list=`, `type="color"` (and the date, time, number, range, checkbox, radio types), `title=` on any intrinsic
element, an SVG `<title>`, and `setAttribute("title", ...)`. It reads text, blanks comments and ignores tests.

```ts
import { assertNoNativeControlsInSources } from "@bidcad/ui-kit/lint";

it("has no native controls", () => {
  assertNoNativeControlsInSources(fileURLToPath(new URL("../src", import.meta.url)));
});
```

`findNativeControlViolations(dir)` returns the list (file, line, rule, the replacement to use) for a custom
report. `scanSourceForNativeControls(text, file)` checks one string. ui-kit runs it on its own `src` in
`lint/nativeControls.test.ts`.

**CSP source check** (`@bidcad/ui-kit/lint`, Node): the same walk for the primitives that need inline styles. It
fails on a Radix `Dialog.Overlay` or alert dialog overlay (through `radix-ui` or a scoped package, however
aliased), any use of the Radix `Select`, a Radix `DropdownMenu` or `ContextMenu` root without `modal={false}`,
and an import of `react-remove-scroll`. A file that imports no Radix has nothing to report, so the UI kit
components that wrap the primitives correctly pass without an allow-list.

```ts
import { assertCspSafeSources } from "@bidcad/ui-kit/lint";

it("uses no primitive that needs inline styles", () => {
  assertCspSafeSources(fileURLToPath(new URL("../src", import.meta.url)));
});
```

`findCspViolations(dir)` returns the list (file, line, rule, fix) and `scanSourceForCspHazards(text, file)`
checks one string. ui-kit runs it on its own `src` in `lint/cspSafe.test.ts`, and the workbench runs it on its
whole `src` in `dialogs/noNativeControls.test.ts`.

**DOM check** (`@bidcad/ui-kit/testing`, browser or jsdom): call it on a rendered container.

```ts
import { assertNoNativeControls } from "@bidcad/ui-kit/testing";

render(<LayerDialog />);
assertNoNativeControls(document.body);
// While a screen is being migrated: assertNoNativeControls(root, { allow: ["input-number"] });
```

It finds `select`, `datalist`, `input[list]`, colour, date, number, range, checkbox and radio inputs,
`[title]` and `svg title`, and throws a message naming each one.

## 3. Inventory

| Control | Replaces | Use it for |
|---------|----------|-----------|
| `ColorSwatchButton` | the swatch that does nothing; `<input type="color">` | any place that shows a colour: layers, properties, styles, hatch, status bar |
| `ColorPicker` | colour dialogs | an inline picker inside a dialog or panel |
| `Swatch` | | a plain colour square (decorative, inside a control that is named) |
| `Select` | `<select>` | a fixed list of choices |
| `Combobox` | `<datalist>` | free text with suggestions: fonts, styles, units, block names |
| `Tooltip`, `WithTooltip`, `useTooltip` | `title` | hover, focus and long-press help; shortcut hints; disabled controls |
| `Popover` | | anchored panels (becomes a bottom sheet on phones) |
| `Dialog`, `Sheet`, `Drawer` | | modal surfaces |
| `ContextMenu`, `MenuBar`, `OverflowMenu` | native menus | command menus |
| `Checkbox`, `Radio`, `RadioTile`, `Toggle` | native checkbox and radio | boolean and exclusive choices |
| `Input`, `Field`, `FieldGroup` | | text fields (never `type="number"`) |
| `Tabs`, `Splitter`, `Button`, `IconButton` | | structure and actions |
| themed scrollbars | default scrollbars | automatic, no component to write |

Placement maths shared by the overlays: `computePlacement` (pure) and `useFloatingPosition` (hook) from
`floating.ts`, exported for a new overlay. Do not hand-roll positioning.

### 3.1 ColorSwatchButton and ColorPicker (R-39)

Value model (the same in the engine commands):

```ts
type ColorValue =
  | { kind: "index"; index: number }          // 1 to 255
  | { kind: "rgb"; r: number; g: number; b: number }   // 0 to 255 each
  | { kind: "bylayer" }
  | { kind: "byblock" };
```

Helpers: `indexColor`, `rgbColor`, `BY_LAYER`, `BY_BLOCK`, `colorsEqual`, `isColorValue` (use it on anything that
comes from a saved file or the engine), `colorToCss(value, resolved?)`, `indexColorRgb(i)`, `parseHex`,
`rgbToHex`, the RGB, HSV and HSL conversions.

**Live preview versus apply.** `onChange(value)` fires while the user drags or types: use it to preview, and
apply nothing permanent. `onCommit(value, reason)` fires when the user applies: `"pick"` for a discrete choice
(an index cell, ByLayer, ByBlock, a recent colour, the eyedropper) and `"adjust"` at the end of a continuous
edit (pointer released, Enter or blur in a field, key released). Run exactly one engine command per
`onCommit`, so one pick is one undo step. `onCancel()` means the preview was dropped (Esc, or the popover closed
with an unapplied preview): restore the committed colour.

```tsx
<ColorSwatchButton
  label={t("layers.color")}                 // "Layer colour": the button is named "Layer colour: Index 1, Red"
  value={layer.color}
  resolvedColor={layer.color}              // what ByLayer / ByBlock resolve to, if known
  recent={recentColors}                    // the host stores them (newest first)
  labels={colorLabels(t)}                  // every string, already translated
  onChange={(c) => engine.previewLayerColor(layer.id, c)}
  onCommit={(c) => { engine.run("layer-color", { id: layer.id, color: c }); remember(c); }}
  onCancel={() => engine.clearPreview()}
/>
```

Presentation: a popover anchored to the swatch from S (480 px) up; a bottom sheet on XS and short viewports
(`presentation="auto"`). After a `"pick"` it closes and focus returns to the swatch (`closeOnPick`). Props:
`size="sm" | "md"`, `bare` (no frame, for table cells), `disabled`, `side`, `align`, `allowByLayer`,
`allowByBlock`, `eyeDropper={false}`.

Contents: a header (preview, spoken description, eyedropper), ByLayer and ByBlock toggle buttons
(`aria-pressed`), two tabs, and the recent row.

- **Index colour**: the 255-slot palette as one `role="grid"`: the standard colours 1 to 9, the greys 250 to
  255, then slots 10 to 249 as hue columns by tone rows (24 columns on wide non-touch screens, 12 below 768 px and on touch). One tab
  stop; arrows move, Home/End jump to the row ends, Ctrl+Home/End to the first and last cell; Enter or Space
  picks. Each cell is named "Index 5, Blue" or "Index 20". An Index field takes a number from 1 to 255.
- **True colour**: a saturation and brightness area and a hue slider (both `role="slider"`, pointer, touch and
  keyboard: arrows, Shift for 10, PageUp/PageDown, Home/End), RGB fields, HSL fields and a hex field (3 or 6
  digits, with or without `#`). Fields accept typing, step with ArrowUp/ArrowDown (Shift for 10), apply on Enter
  or blur, and mark bad input with `aria-invalid`. The hue survives a trip through grey or white.
- **Eyedropper**: shown only where `window.EyeDropper` exists; a cancelled pick does nothing.

The index palette is generated at load from its structure (nine named colours, 24 hues 15 degrees apart with
five tones each in two saturations, six greys), not stored as an asset. `labels` is a `Partial<ColorPickerLabels>`;
templates use `{n}`, `{r}`, `{g}`, `{b}`, `{hex}`, `{s}`, `{v}`, `{h}`.

### 3.2 Tooltip

`Tooltip` wraps one element (a ref and DOM props are needed); `WithTooltip` adds a shortcut hint and handles a
disabled child; `useTooltip` returns `{ triggerProps, ref, tooltip }` for a trigger you spread props on.
`IconButton` already uses it. Behaviour:

- mouse hover shows it after 500 ms (120 ms right after another one closed); leaving hides it after a short
  grace so the pointer can reach the tooltip;
- keyboard focus (focus-visible) shows it at once; a click or tap focus does not;
- touch: a long press (450 ms) shows it and swallows the click that would follow, so it never runs the command
  under the finger; a moving finger cancels it; it lingers a moment after release;
- Esc, blur, a press elsewhere or pointer down on the trigger hide it; only one is open at a time;
- the trigger gets `aria-describedby` while it is open; the tooltip is `role="tooltip"`;
- placement flips, shifts and clamps inside the viewport; text wraps at 288 px; fade only (opacity), shortened by
  `prefers-reduced-motion`;
- `onlyWhenTruncated` shows it only when the trigger's text is cut off (labels that truncate: `Field` does this).

Long-press, hover and focus are the only triggers: a control that needs the information on a touch screen
must also say it in its label or in a visible description, because a tooltip is an extra.

### 3.3 Combobox

A text field with suggestions: `value` and `onValueChange` (every edit and pick), `onCommit(value, option | null)`
when the user finishes (a pick, Enter, or leaving the field after editing), `options` (`value`, optional
`label`, `description`, `disabled`), optional `filter`, `openOnFocus`, `emptyText`. Free text is always allowed.
Keyboard: ArrowDown opens and moves, Enter picks the highlighted option or commits the text, Esc closes the
list and does not reach the dialog around it, Tab leaves. The list is portaled, as wide as the field, capped at
288 px, and flips above the field when there is no room below. ARIA: combobox with `aria-activedescendant`.

### 3.4 Select

A button trigger (`role="combobox"`) that opens a list built on the Popover (`Popover` from Radix, never the
Radix select primitive): the list is portaled into the workbench's overlay container, collision-aware
(`collisionPadding` 8, height limited to the room, scrolls inside), and keyboard operable (arrows, Home/End,
PageUp/PageDown, type-ahead, Enter or Space picks, Esc closes). Why not Radix's select: it locks the page's
scroll and measures through an inline `<style>` element and `style` attributes, which the strict content
security policy of an embedding host forbids (see `packages/workbench/README.md`). There is no native
`<select>` in any presentation and no hidden form shim either: a `Select` is a plain control, not a form
field; read its `value` from state. Its list shows the themed thin scrollbar.

The same reason bars three other Radix pieces in BidCad sources: `Dialog.Overlay` (use `ModalOverlay`, which
`Dialog`, `Sheet` and `Drawer` already use), a modal `DropdownMenu` or `ContextMenu` (they must say
`modal={false}`; the UI kit's `ContextMenu`, `MenuBar` and `OverflowMenu` do) and `react-remove-scroll`. The
CSP source check (section 2) fails on all of them.

## 4. Scrollbars

Every scroll container under `.bidcad-root` (and the portal container) gets the same bars with no class
needed:

- `scrollbar-color: var(--bc-scrollbar-thumb) var(--bc-scrollbar-track)` and `scrollbar-width: thin`
  (Firefox, Chromium 121+, Safari 18.2+); `scrollbar-width: auto` under `(pointer: coarse)`;
- older WebKit gets `::-webkit-scrollbar` rules with the same tokens (`--bc-scrollbar-size`: 8 px, 16 px coarse),
  with a hover colour;
- tokens: `--bc-scrollbar-track`, `--bc-scrollbar-thumb`, `--bc-scrollbar-thumb-hover`, in both themes, thumb
  against track at least 3:1 (checked in `tokens.test.ts`).

A custom `ScrollArea` component was not built: native scrolling stays on the compositor (R-42), so the bars are
styled, not re-implemented. If a screen ever needs behaviour the platform cannot give (overlay bars that never
take layout space), add it then.

## 5. System colours

`base.css` sets, from tokens only: `accent-color`, `caret-color`, `::selection`, the autofill repaint and the
focus ring. `color-scheme` is pinned to the active theme (`dark` or `light`) on the scope element, so the engine
never follows the operating system's preference; it is not left at `normal`. No stylesheet uses a system colour
keyword (`Highlight`, `ButtonFace`, `Canvas`, ...) or `accent-color: auto`; `tokens.test.ts` fails if one does.

## 6. Adding a control

1. Build it on a primitive (Radix, or none), not on a native control; style it only with `--bc-*` tokens, in
   `controls.css` under `.bidcad-root` (utility classes are fine in components that the web app compiles, but
   the kit's own tests have no Tailwind: put anything that affects layout or viewport fit in CSS).
2. Overlays use `useFloatingPosition` or the primitive's collision options, render into `usePortalContainer()`,
   and respect the layer tokens (`--bc-z-menu`, `--bc-z-tooltip`).
3. Keyboard, name and state first: roles, `aria-*`, roving focus; Esc closes; focus returns.
4. Add a browser test: keyboard, both themes, 360x740 and 1440x900, `assertNoNativeControls`.
5. Add the row to the tables above.

## CSS variable scope

Design tokens (`--bc-*`) are defined only on `.bidcad-root` (and its theme / UI-scale attribute variants). A variable that belongs to one component is named `--bc-local-*` (or the documented `--bc-drawer-from`) and may be set on that component's selector; the workbench stylesheet test enforces this.
