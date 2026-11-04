# Responsive layout system

Design contract for Q.10. It refines `docs/qa/qa-2-responsive.md` section 5 into the final model, and names the
tokens, components and control names that the workbench shell uses. One component set serves every screen; only
the arrangement changes. Everything here lives in `packages/ui-kit` (`tokens.css`, `tokens.ts`, `base.css`,
`responsive.css`, `useBreakpoint.tsx`, `components/`).

## 1. Using it

- Import `@bidcad/ui-kit/responsive.css` in the workbench stylesheet, after `tokens.css` and `base.css` and before
  the utilities layer. Every rule is scoped under `.bidcad-root`.
- The shell reads the viewport with `useBreakpoint()`; `shellLayoutFor(bp)` returns where each region lives (the
  table in section 3, as code). Do not re-derive widths: use the hook, `BREAKPOINTS` or the `--bc-bp-*` tokens.
- The shell root column is `minmax(0, 1fr)` and every row has `min-w-0`, so no content can widen the page.
- Strings passed to the components are already translated. The component defaults ("Close", "More") are English
  fallbacks; the shell passes `closeLabel` and `moreLabel`.

## 2. Breakpoints

Widths are CSS pixels of the viewport. CSS cannot read a custom property inside a media query, so the widths are
written out in the `@media` rules; `--bc-bp-*` and `BREAKPOINTS` mirror them and a test keeps all three equal.

| Class | Width | Token | Typical device |
|-------|-------|-------|----------------|
| XS | below 480 | | phone portrait |
| S | 480 to 767 | `--bc-bp-s: 480px` | phone landscape (width), tablet portrait narrow |
| M | 768 to 1099 | `--bc-bp-m: 768px` | tablet portrait and landscape, 200 % zoom of a laptop |
| L | 1100 to 1439 | `--bc-bp-l: 1100px` | small laptop |
| XL | 1440 and up | `--bc-bp-xl: 1440px` | desktop |
| Large | 1920 and up | `--bc-bp-large: 1920px` | optional UI scale |
| Short | height below 480 | `--bc-bp-short: 480px` | phone held sideways, on-screen keyboard up |
| Coarse | `(pointer: coarse)` | | touch screens |

`useBreakpoint()` returns `{ width: "xs" | "s" | "m" | "l" | "xl", short, coarse, large }`. Short and coarse are
independent of width and modify any class. The media queries (`MEDIA_QUERIES` in `tokens.ts`):
`(min-width: 480px)`, `(min-width: 768px)`, `(min-width: 1100px)`, `(min-width: 1440px)`, `(min-width: 1920px)`,
`(max-height: 479px)`, `(pointer: coarse)`.

## 3. Shell regions per breakpoint

Dock = fixed part of the layout. Rail = icon-only column (`--bc-rail-width`, 56 px) with a flyout. Drawer = modal
overlay (Esc, tap outside, focus trap). The canvas is the flexible `minmax(0, 1fr)` column at every class and is
never narrower than half of the viewport width (QA-2 contract, rule 4) because modal drawers overlay it.

| Region | XL (1440+) | L (1100-1439) | M (768-1099) | S (480-767) | XS (below 480) |
|--------|------------|---------------|--------------|-------------|----------------|
| Menu | menu bar | menu bar | "Menu" button, left drawer | "Menu" button, left drawer | "Menu" button, full-height sheet |
| Quick access | own row | own row | own row, collapses into `OverflowMenu` | merged into header: Undo, Redo only, rest in Menu | same as S |
| File tabs | scrolling strip, active tab kept in view, previous/next chevrons | same | scrolling strip | "Drawings" dropdown in header (active drawing name) | same as S |
| Tool sets | dock 220 px, resizable | icon rail 56 px, flyout | icon rail 56 px, flyout | left drawer 280 px, "Tools" header button | bottom bar item "Tools", bottom drawer |
| Palettes (Layers, Properties) | right dock 360 px, resizable | right dock 360 px, resizable | right drawer 320 px, "Layers" and "Properties" header buttons | right drawer 320 px (at most viewport minus 40 px) | bottom bar items "Layers", "Properties", bottom drawer up to the viewport minus 24 px |
| Command line | floating panel over the canvas, at most 960 px wide | floating | floating | one docked row above the status bar, history on demand | docked row, lifted by the on-screen keyboard |
| Status bar | all nine drafting toggles | SNAP, GRID, ORTHO, OSNAP plus "Drafting aids" | same as L | coordinates plus "Drafting aids" | replaced by the bottom bar; "Drafting aids" is a bar item, coordinates sit in the canvas corner |
| Dialogs | dialog | dialog | dialog | dialog | full-screen sheet |
| Splitters | yes | yes | no | no | no |

Short height (below 480), at any width:

- The quick access row is merged into the header and the file tab row becomes the "Drawings" dropdown.
- The command panel is one docked row; history opens on demand.
- The bottom bar is not used (XS and short falls back to S behaviour: header buttons "Tools", "Layers", "Properties").
- Side drawers cover at most 70 % of the width; dialogs become full-screen sheets.
- The canvas still gets at least half of the height at 360 px.

`shellLayoutFor` encodes exactly this table (`menu`, `quickAccess`, `fileTabs`, `tools`, `palettes`,
`commandLine`, `statusBar`, `dialogs`, `splitters`) and is covered by tests.

## 4. Control names

Accessible names are exact, English source text (the shell passes the translated string; Spanish uses the catalog
equivalents). The QA-2 specs' opener patterns match these names.

| Name | Role | Where | Opens |
|------|------|-------|-------|
| `Menu` | button | header, below L | left drawer (M, S) or sheet (XS) with the same menu model. Its top-level entries are exposed as `menuitem` named File, Edit, View, Insert, Format, Tools, Draw, Dimension, Modify, Window, Help, drilling down into the submenus. |
| `Layers` | button | header (M, S), bottom bar (XS) | the palettes drawer, Layers tab active; the grid named "Layers" exists once it is open |
| `Properties` | button | header (M, S), bottom bar (XS) | the palettes drawer, Properties tab active; the region named "Properties" exists once it is open |
| `Tools` | button | header (S), bottom bar (XS) | the tool sets drawer |
| `Drafting aids` | button | status bar (L, M, S), bottom bar (XS) | popover (S and wider) or bottom sheet (XS, short) with nine toggle buttons named SNAP, GRID, ORTHO, POLAR, OSNAP, OTRACK, DYN, LWT, QP (`aria-pressed`, same names as the status bar) |
| `Drawings` | button | header, S and XS or short | dropdown listing every open drawing; the active one is checked |
| `More` | button | end of a collapsed toolbar (`OverflowMenu`) | menu with the collapsed items |
| `Close` | button | header of every drawer and sheet | closes it (Esc does the same) |

Drawers and sheets are `role="dialog"` named by their title (`Menu`, `Layers`, `Tools`, `Drafting aids`). A docked
drawer is `complementary` named by its title.

## 5. Drawers, sheets and dialogs

- **Drawer** (`left`, `right`, `bottom`): modal below the dock breakpoint, docked at and above it. The shell
  decides with `docked={useAtLeast("l")}` for palettes and the tool sets rail. Modal: overlay, focus trap, Esc and
  tap outside close, focus returns to the opener. Widths: `sm` 280, `md` 320, `lg` 400 px (`--bc-drawer-width-*`),
  never more than the viewport minus 40 px (70 % when short). A bottom drawer is as tall as its content up to the
  viewport minus 24 px, so the canvas stays visible above it.
- **Sheet**: a dialog presented full-screen (`full`) or from the bottom (`bottom`): header with title and close
  button, scrolling body, footer pinned below it. The footer clears the home indicator and the on-screen keyboard.
- **Dialogs below S**: `Dialog` has `presentation="auto"`: below 480 px wide (XS) or 480 px tall (short) it renders
  as a full-screen sheet with its footer pinned and fixed body heights dropped; the footer buttons (OK, Cancel,
  Close, Apply) stay the way out, so the header close button is hidden when a footer exists. At every other size it
  is a centred dialog that is never taller than `100dvh - 2rem`: the body scrolls, the title and buttons stay in
  view. This fixes the shared component (QA2-010) for every workbench dialog at once.
- **Popover** (`auto`): anchored to its trigger, or the same content as a bottom sheet on XS and short viewports.
- Layers: dock 10, overlay 20, drawer 30, menu 40, dialog 50, tooltip 60.
- Motion: 160 ms (`--bc-motion`), never above 200 ms; `prefers-reduced-motion` shortens every animation to
  0.01 ms (base.css). Drawers and sheets animate with transform and opacity only.

## 6. Safe areas and the on-screen keyboard

- The app shell sets `viewport-fit=cover` (and `interactive-widget=resizes-content`) in the viewport meta tag.
- `--bc-safe-top/right/bottom/left` wrap `env(safe-area-inset-*)`. Drawers pad their content by the insets they
  touch, sheets pad their sides, header and footer; the bottom bar adds `--bc-safe-bottom` to its height.
- `--bc-keyboard-inset` (default `0px`) is the height covered by the on-screen keyboard. The shell sets it from
  `visualViewport` (`window.innerHeight - visualViewport.height - visualViewport.offsetTop`) on iOS; the sheets and
  the docked command row lift by it. Where `interactive-widget=resizes-content` works the inset stays 0.

## 7. Coarse pointer density

Under `(pointer: coarse)` the tokens change; desktop density is untouched. Components use the tokens, so they
follow without per-component rules.

| Token | Fine | Coarse |
|-------|------|--------|
| `--bc-control-height` (buttons, inputs, menu items, tab triggers, toggles) | 24 px | 44 px (`--bc-touch-target`) |
| `--bc-control-height-lg` | 28 px | 48 px |
| `--bc-bar-height` (header, toolbar, tab strip rows) | 32 px | 48 px |
| `--bc-check-size` (checkbox, radio) | 16 px | 24 px |
| `--bc-icon-size` / `--bc-icon-size-lg` | 16 / 24 px | 20 / 28 px |

Also: splitters keep their 4 px line but gain a 24 px hit area (`.bc-splitter`), the shell hides them from L down;
text fields are 16 px so iOS does not zoom on focus; the workbench root sets `touch-action: manipulation` and
`overscroll-behavior: none` (the host page sets `overscroll-behavior: none` on `html`, QA2-021). Pick and grip
apertures, pinch, two-finger pan, long press and second-finger handling are canvas input work
(`cad-interaction-engineer`), not layout.

## 8. Large displays

`--bc-ui-scale` (default 1) multiplies the font sizes, control heights, bar height and icon sizes. Set
`data-ui-scale="125"` or `"150"` on `.bidcad-root`, or `"auto"` for 125 % from 1920 px wide. Classes that use
fixed rem or pixel sizes do not follow it: use the tokens. The command panel stays capped at 960 px wide at every
size, so history lines remain readable on a 2560 px screen.

## 9. Components

`Drawer`, `Sheet`, `Popover`, `OverflowMenu`, `BottomBar` and `BottomBarItem`, `useBreakpoint`, `useAtLeast`,
`BreakpointProvider` (override for tests and galleries) and `shellLayoutFor` are exported from `@bidcad/ui-kit`.
All are keyboard operable, named, themed in dark and light, and covered by Vitest browser tests. New glyphs
(`menu`, `drawings`, `drafting-aids`, `check`) are BidCad's own and defined in code with the rest of the set.
