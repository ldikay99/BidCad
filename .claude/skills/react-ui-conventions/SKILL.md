---
name: react-ui-conventions
description: Use when writing or reviewing any code in apps/web, packages/ui-kit, packages/engine-client consumers or packages/i18n consumers — React components, Zustand stores, CSS tokens, icons, dialogs, palettes, the command line, accessibility, or Vitest/Testing Library tests. Also use to decide whether something belongs in the UI or in the engine.
---

# BidCad React UI conventions

Authoritative source: `plan.md` §3.3, §5.5, §10. If this skill and `REGLAS.md` disagree, `REGLAS.md` wins. All text, identifiers and comments are English.

## 0. Stack (exact, do not substitute)

| Area | Choice |
|---|---|
| Runtime / PM | Node.js 24 LTS, pnpm 12 workspaces |
| Language | TypeScript 7.0 (native compiler), `strict`, `noUncheckedIndexedAccess`, `exactOptionalPropertyTypes` |
| Build | Vite 8 (Rolldown) + `@vitejs/plugin-react`, React Compiler enabled |
| UI | React 19.3 function components only |
| Routing / server state | TanStack Router 1.170, TanStack Query 5.104 |
| Client state | Zustand 5.0 (slices + selectors) |
| Primitives | Radix UI (menus, dialogs, popovers, tabs, tooltips, toggle, scroll-area, …) |
| Styling | Tailwind CSS 4 (Vite plugin) over `--bc-*` CSS custom properties |
| Virtualization | TanStack Virtual 3.14 |
| Lint/format | Biome 2.6 (no ESLint, no Prettier) |
| Tests | Vitest 5 (+ `@vitest/browser` with Playwright provider), Testing Library |

### Forbidden (hard "no", reject in review)
- **Next.js, Remix, any SSR / server components / RSC / `"use server"` / `"use client"` directives.** The web app is a client-side SPA of static files. The API is a separate Rust service.
- **PHP**, Express/Nest BFFs, Electron, egui, canvas-drawn UI toolkits.
- **Icon libraries** (lucide, heroicons, react-icons, FontAwesome, Material Icons…), emoji used as icons, third-party icon fonts. Only the own SVG set (see §5).
- CSS-in-JS runtimes (styled-components, emotion), Redux, MobX, Jotai, SWR, axios, moment, lodash (use native APIs), UI kits with own look (MUI, Ant, Chakra, shadcn copied verbatim from a vendor with branding).
- Any vendor branding in strings, assets, comments or tests (`cargo xtask branding` also scans TS).

## 1. Folder layout of `packages/workbench/src` (embeddable UI; `apps/web` is a thin standalone shell)

```
src/
  main.tsx                 # createRoot, providers only
  app/                     # router.tsx, providers.tsx, ErrorBoundary.tsx, routes/*
  workbench/
    Workbench.tsx          # layout + docking regions
    canvas/                # CanvasHost.tsx, pointer.ts, keyboard.ts, resize.ts
    cmdline/               # CommandLine.tsx, History.tsx, Prompt.tsx, autocomplete.ts
    dyninput/              # DynamicInput.tsx
    menus/                 # MenuBar.tsx, ContextMenu.tsx, shortcuts.ts, menu-layout.json
    toolbars/              # QuickAccess.tsx, ToolSets.tsx, toolset-layout.json
    palettes/              # layers/, properties/, blocks/, quickcalc/, xrefs/
    dialogs/               # one folder per dialog: options/, drafting-settings/, plot/…
    statusbar/             # StatusBar.tsx, ModeToggle.tsx, LayoutTabs.tsx
    tabs/                  # FileTabs.tsx, StartPage.tsx
  projects/  auth/         # cloud features (TanStack Query + api-client)
  state/                   # engine.ts (mirror), ui.ts (prefs), session.ts, selectors.ts
  i18n/                    # provider + hooks over packages/i18n
  styles/                  # tokens.css, app.css (Tailwind entry)
```

Rules:
- One component per file, file name = component name (`LayerRow.tsx`); hooks `useThing.ts`; pure helpers `thing.ts` with a sibling `thing.test.ts`.
- A folder exposes its public surface through `index.ts`; never import another feature's internals (`workbench/palettes/layers/internal/...`). Cross-feature sharing goes through `state/` or `packages/ui-kit`.
- Shared primitives (Button, IconButton, Dialog, Menu, Field, NumberField, ColorSwatch, Tooltip, Icon) live in `packages/ui-kit`, not in `apps/web`.
- Never import `packages/protocol` types from anywhere but through `engine-client` re-exports or directly as `import type`. Never hand-edit `packages/protocol` or `packages/api-client` (generated).
- Generated or vendored code is excluded from Biome via `biome.json` `files.includes`; nothing else may be excluded.

## 2. "Everything is a command" (the central rule)

The UI contains **zero CAD logic**. No geometry, no snapping, no selection hit-testing, no unit conversion of drawing values beyond display formatting, no undo stack.

- A button, menu item, toolbar tool, shortcut or palette action does exactly one of:
  - `engine.cmd.start(id)` — interactive (prompts, picks, keywords). Used by menus/toolbars/shortcuts.
  - `engine.cmd.execute(id, params)` — JSON form, never opens a dialog, deterministic. Used by dialogs on OK, palettes (layer on/off, property edits), tests.
  - `engine.cmd.line(text)` — text typed at the command line.
- Menus, toolbars, tool sets and the command palette are **generated** from `registry.commands` (`CommandInfo`: id, label, menu path, shortcut, aliases, params, interactive, enabled, disabledReason) plus the curated layout JSON (`menu-layout.json`, `toolset-layout.json`). A command missing in the layout is still reachable from the command line. A layout entry whose id is not in the registry is a build-time test failure.
- Disabled state and tooltip come from `enabled` / `disabledReason` of `CommandInfo`; never re-derive them in the UI.
- Command ids, aliases and keywords are **never translated** and never reformatted (see `i18n-catalogs`).
- Dialogs are forms over `cmd.execute` params: collect → validate shape only (the engine is the validator, show its `errors` from `StateDelta`) → one `cmd.execute` call. A dialog never mutates the drawing in several calls; if you need several, the engine lacks a command — ask the engine owner.
- If a feature seems to need logic that does not exist in the engine, STOP and report it as a follow-up for `rust-core-engineer`; do not write it in TypeScript.

```ts
// good: palette toggle
const toggle = (name: string, on: boolean) =>
  engine.cmd.execute("layer.set", { name, on });

// bad: computing selection / geometry / snapping in TS
```

## 3. Engine state in Zustand (mirror, not source of truth)

The Engine Worker owns the truth. The UI keeps a **read-only mirror** updated from `StateDelta` (every response + unsolicited `delta` events). Spec in `plan.md` §5.3: `revision`, `prompt`, `logAppend`, `selection`, `activeDoc`, `docs`, `tablesChanged`, `cursor`, `running`, `errors`.

```ts
// state/engine.ts
import { create } from "zustand";
import type { StateDelta, Prompt, DocSummary } from "@bidcad/protocol";

export interface EngineState {
  revision: number;
  prompt: Prompt | null;
  running: string | null;
  log: readonly string[];            // capped at 5000 like the engine
  selection: readonly string[];      // entity handles
  docs: readonly DocSummary[];
  activeDoc: string | null;
  cursor: { x: number; y: number } | null;
  applyDelta: (d: StateDelta) => void;
}

export const useEngine = create<EngineState>()((set) => ({
  revision: 0, prompt: null, running: null, log: [], selection: [], docs: [],
  activeDoc: null, cursor: null,
  applyDelta: (d) =>
    set((s) => {
      if (d.revision < s.revision) return s;            // stale delta: ignore
      return {
        revision: d.revision,
        prompt: d.prompt ?? s.prompt,                    // absent = unchanged
        running: d.running ?? s.running,
        log: d.logAppend ? [...s.log, ...d.logAppend].slice(-5000) : s.log,
        selection: d.selection ?? s.selection,
        docs: d.docs ?? s.docs,
        activeDoc: d.activeDoc ?? s.activeDoc,
        cursor: d.cursor ?? s.cursor,
      };
    }),
}));
```

Rules:
- `applyDelta` is called in exactly one place (the engine-client subscription in `app/providers.tsx`). Components never call `set` on the mirror.
- Absent field in a delta = unchanged. Replace arrays/objects only when the delta carries them, so referential equality keeps selectors quiet.
- Tables (layers, styles, blocks, layouts) are **not** pushed in full: `tablesChanged` flags invalidate and the palette fetches `query.tables` (wrap in TanStack Query with the flag as part of the query key, or in a store action).
- Cursor coordinates update at pointer rate: keep them in a **separate store** (`useCursor`) and subscribe only from `CoordinatesReadout`, so the 60 Hz stream never re-renders other components.
- UI prefs (theme, language, palette widths, docking layout) live in `state/ui.ts`, persisted through `zustand/middleware` `persist` with a versioned `migrate`; wrap storage in try/catch (private windows throw).
- Server state (projects, versions, shares, me) uses TanStack Query + generated `api-client` hooks — never Zustand.

## 4. Component rules

1. **Function components only.** No classes except the single `ErrorBoundary` (React still requires a class for boundaries; use `react-error-boundary` only if added via `dependency-manager`, otherwise the one hand-written class).
2. **React Compiler is on.** Therefore: do not add `useMemo`/`useCallback`/`memo` by reflex. Add them only when a profiler trace shows the compiler bailed out, with a comment naming the bail-out. Never mutate props, state, refs during render, or values captured by hooks — that breaks compilation. Run `pnpm --filter web lint` (Biome + compiler diagnostics) and fix every "skipped optimization" report in files you touched.
3. **No inline component definitions.** Never `function Row() {}` inside another component, never `const X = () => <div/>` in a render body, never components created in `map` callbacks via factory. Each is a new type every render and remounts the subtree.
4. **No `useEffect` for derived state.** If a value can be computed from props/state/store during render, compute it during render. Effects are only for synchronising with *external* systems: subscriptions (engine-client events, ResizeObserver, matchMedia), DOM focus, timers. Never `useEffect(() => setX(f(y)), [y])`. Reset state on prop change with a `key`, not an effect.
5. **Selectors, always.** `useEngine((s) => s.running)`; never `useEngine()` bare. Select primitives or stable references. For derived objects/arrays use `useShallow` from `zustand/react/shallow`:
   ```ts
   const { prompt, running } = useEngine(useShallow((s) => ({ prompt: s.prompt, running: s.running })));
   ```
6. **Virtualize long lists** (> 100 rows): layers list, properties, command history, blocks, xref list, autocomplete. Use TanStack Virtual with fixed or measured row size and `overscan: 8`. Rows are plain components receiving ids, reading their own data via selector (`useLayer(id)`), so one change re-renders one row.
7. **Controlled inputs for drawing data** commit on Enter/blur through a command; show the engine's rejection inline (`aria-invalid` + message) and revert the field.
8. **State location order:** local `useState` → lifted to nearest parent → context for DI only (never for frequently changing values) → Zustand slice.
9. **Props:** small, typed, `readonly` arrays, no `any`, no `as` casts except at a validated boundary (a Zod-free runtime check function returning a type guard). No `enum`; use string-literal unions. No default exports except route modules/lazy components.
10. **Suspense & code splitting:** every dialog and palette is `lazy()` loaded; the workbench shell, command line and canvas host are in the main chunk. Use `React.lazy` + `<Suspense fallback={<DialogSkeleton/>}>`.
11. **Event handlers** named `onX` for props and `handleX` for local definitions. Pointer events on the canvas are forwarded raw (coalesced per animation frame via `getCoalescedEvents`) to `engine.input.pointer`; do not do hit-testing in React.
12. **Refs:** use for DOM handles and the OffscreenCanvas transfer, never to hold render-affecting state.
13. **Keys:** stable ids (handle, layer name), never array indices for reorderable data.
14. **No `dangerouslySetInnerHTML`, no `eval`, no `innerHTML`.** Drawing text (layer names, MTEXT) is untrusted: render as text nodes only.

### Error boundaries
- `app/ErrorBoundary.tsx` wraps: the whole app (full-page fallback with "Reload"), each palette, each dialog, the canvas host. A crashing palette must never take down the workbench.
- Fallbacks show a short message, a "Copy details" button (error + component stack, no drawing data), and "Retry" (resets the boundary).
- Engine worker crashes are **not** React errors: `engine-client` emits a `crash` event; a store flag shows the "Recovering drawing…" overlay while it respawns the worker and restores from the journal.
- Async errors from commands arrive in `StateDelta.errors` and the log; surface them in the command line history and a toast, never `alert()`.

## 5. Design tokens, theming, icons

### Tokens (`src/styles/tokens.css`, built from `packages/ui-kit/tokens`)
All colour, spacing, radius, font, shadow and z-index values are CSS custom properties prefixed `--bc-`. Dark is the default; light is opt-in via `[data-theme="light"]` on `<html>`; `system` follows `prefers-color-scheme` live.

```css
:root, :root[data-theme="dark"] {
  --bc-chrome: #3b4453;  --bc-chrome-dark: #313844;  --bc-panel: #3c4452;
  --bc-control: #505a6d; --bc-control-hover: #5c677c; --bc-border: #232930;
  --bc-text: #d7dbe0;    --bc-text-dim: #a3aab4;      --bc-text-faint: #878d96;
  --bc-accent: #3d8bfd;  --bc-focus-ring: #9cc6ff;
  --bc-canvas: #22282f;  --bc-grid-minor: #29303a; --bc-grid-major: #313945;
  --bc-axis-x: #562829;  --bc-axis-y: #284a2e;
  --bc-selection: #4a8fff; --bc-hover: #9cc6ff; --bc-grip: #2f6bff; --bc-grip-hot: #ff3b3b;
  --bc-snap: #2fd062; --bc-cmd-keyword: #8fc1ff;
  --bc-space-1: 4px; --bc-space-2: 8px; --bc-space-3: 12px; --bc-radius: 4px;
  --bc-font-ui: "Inter Variable", system-ui, sans-serif; --bc-font-mono: ui-monospace, monospace;
}
:root[data-theme="light"] { /* same names, light values; contrast >= 4.5:1 for text */ }
```
(Values above are starting points reproducing the reference look: dark slate chrome, near-black navy model space. Final values live in `packages/ui-kit/tokens` — edit there only.)

Tailwind 4 maps tokens in the CSS entry, so utilities and tokens never diverge:
```css
@import "tailwindcss";
@theme inline {
  --color-chrome: var(--bc-chrome);
  --color-panel: var(--bc-panel);
  --color-accent: var(--bc-accent);
  --color-text: var(--bc-text);
  --radius-bc: var(--bc-radius);
}
```
Rules:
- Never hard-code a hex/rgb/hsl in a component or `className`. Never use Tailwind palette colours (`bg-blue-500`). Use token-backed utilities (`bg-panel text-text`).
- **Canvas colours come from the same tokens.** On theme change the UI reads the computed `--bc-canvas`, `--bc-grid-*`, `--bc-axis-*`, `--bc-selection`, `--bc-hover`, `--bc-grip*`, `--bc-snap` and sends one `settings.set { theme: {...} }` to the worker (`state/theme-sync.ts`). Drawing entity colours (ACI/true colour) are **not** theme tokens: model-space drawing colours stay as the drawing defines them; only the background-contrast adaption (white-on-black ↔ black-on-white) is the engine's job.
- Add a token → add it to dark + light + the `Tokens` type in `packages/ui-kit` + the worker theme payload if the canvas uses it. A token test asserts both themes define the same key set.
- Reduced motion: respect `prefers-reduced-motion`; no animation > 200 ms in the chrome.

### Own icon set only
- Icons are in-house SVG React components in `packages/ui-kit/icons/*.tsx` on a 16×16 (and 24×24 for large toolbar) grid, `currentColor` strokes (1.5 px) so they follow tokens; accent parts use `var(--bc-accent)`.
- API: `<Icon name="line" size={16} />` backed by a typed `IconName` union generated from the folder; unknown name = type error.
- Decorative icons: `aria-hidden="true"`. Icon-only buttons: `aria-label={t("Line")}` plus a Radix Tooltip.
- Every icon must be original (no tracing of any vendor's CAD icons — clean-room rule, plan.md §10.6) and listed in `docs/assets.md`; `cargo xtask assets` fails on unlisted files.
- Do not add an icon dependency, do not paste SVG from the web, do not use Unicode symbols as icons.

## 6. Accessibility (WCAG 2.2 AA for everything that is not the canvas)

- Use **Radix primitives** for every menu, dialog, popover, tabs, tooltip, select, checkbox, switch, slider, toggle group, scroll area. Do not hand-roll focus traps or menu keyboard handling.
- Every interactive element reachable and operable by keyboard; visible focus ring (`outline: 2px solid var(--bc-focus-ring)`), never `outline: none` without a replacement.
- Dialogs: `Dialog.Title` + `Dialog.Description` always present; initial focus on the first field (or the safest button); Esc closes (= Cancel); Enter activates the default button; focus returns to the opener.
- Menu bar: roving tabindex; Alt+letter mnemonics are defined in the catalog (`&File` style is NOT used; store mnemonic in layout JSON).
- **Command prompt live region:** one visually-hidden `<div role="log" aria-live="polite" aria-atomic="false">` in `cmdline/` mirrors `prompt.message` and each new `logAppend` line (not the entire history). Errors use a second `role="alert"` region. Never put the live region inside a virtualized list (it unmounts).
- The canvas has `role="application"`, `aria-label`, `tabIndex={0}`; a short hint is read via `aria-describedby`. Keyboard model: **typing anywhere on the canvas goes to the command line**; Space/Enter repeat last command; Esc cancels; F1–F12 toggles; do not trap Tab when the command line is empty (Tab moves focus to the next landmark) — but Tab is captured while Dynamic Input has fields.
- Colour is never the only signal (mode toggles show on/off text or `aria-pressed`). Contrast tokens verified in `ui-kit` tests.
- Touch targets ≥ 24×24 CSS px; supports 200 % zoom without horizontal loss of function; `forced-colors` does not break layout.
- Lists: `role="listbox"/"option"` or `role="grid"` with `aria-rowcount` for virtualized lists (set `aria-setsize`/`aria-posinset` on rows).

## 7. i18n usage

- Import `useT` from `@/i18n`; keys are the **English source text**. See the `i18n-catalogs` skill for module rules.
  ```tsx
  const t = useT();
  <Button>{t("Apply")}</Button>
  <span>{t("Layer {name} is locked", { name })}</span>
  <span>{t.plural("{n} object selected", count)}</span>
  ```
- No string literal shown to users outside `t(...)`. No string concatenation to build sentences. No `t(variable)` (breaks key extraction) — use a lookup object of literal `t()` calls.
- Never translate: command ids, aliases, keywords typed by the user, system-variable names, layer/block/style names, drawing text.
- Format numbers/dates with `Intl.NumberFormat`/`Intl.DateTimeFormat` using the active locale; drawing coordinates are formatted by the engine (units setting), not by `Intl`.

## 8. Performance budgets (enforced by gate stage 8 and Phase 12)

- The hot path never touches React: pointer → `snap_cursor` → preview → present all happen in the worker. React sees only the coalesced `StateDelta`.
- `StateDelta` handling: ≤ 1 store `set` per delta; a pointer-move delta must re-render **only** the coordinates readout (verify with React Profiler test or `why-did-you-render` in dev only).
- Initial JS (gzip) for the workbench shell ≤ 250 KB excluding wasm; per-dialog chunk ≤ 60 KB; budgets are in `apps/web/build-budget.json` and checked by `pnpm --filter web build`. Do not raise a budget without the orchestrator's approval.
- Layers/properties/history render ≤ 16 ms per interaction with 10 000 rows (virtualized).
- No `console.log` in committed code (Biome `noConsole` error; use `logger` from `state/log.ts`).
- Lazy-load heavy code (Plot preview, hatch pattern picker, QuickCalc) behind dynamic `import()`.
- Avoid layout thrash: read `ResizeObserver` entries, not `getBoundingClientRect` in handlers; send canvas size + DPR to the worker once per frame max.

## 9. Dev-only hook

`window.__bidcad` exists only when `import.meta.env.MODE` is `development` or `test` (dead-code eliminated in production; the build test greps the production bundle for `__bidcad`). It exposes `{ engine, store, waitForRevision(n), doc }` for Playwright (see `playwright-e2e`). Never read it from product code.

## 10. Testing (Vitest 5 + Testing Library)

- Location: `thing.test.ts(x)` next to the file. Pure logic → node environment; anything touching DOM/layout/Radix/workers → **browser mode** (`@vitest/browser`, Playwright provider, Chromium by default) in a `*.browser.test.tsx` file.
- Query by role/label (`getByRole("button", { name: /apply/i })`), never by class or test id unless no accessible name exists. `userEvent` over `fireEvent`.
- Mock the engine at the `engine-client` boundary with a typed fake (`createFakeEngine()` in `packages/engine-client/testing`) that records `cmd.*` calls and lets the test push `StateDelta`s. Never mock Zustand itself; reset stores in `beforeEach` with `useEngine.setState(initial, true)`.
- Each component test asserts (a) rendering from store state, (b) the exact command call on interaction, (c) keyboard operation, (d) no axe violations (`axe-core` via `vitest-axe` equivalent helper in ui-kit testing).
- Command-driven UI tests assert `expect(engine.calls).toEqual([["cmd.execute", "layer.set", { name: "A", on: false }]])`.
- Store tests: feed a sequence of deltas, assert mirror state, stale-revision rejection, log cap 5000.
- Layout JSON test: every id in `menu-layout.json`/`toolset-layout.json` exists in a snapshot of `registry.commands` (fixture regenerated by `cargo xtask types`).
- No snapshot tests of DOM trees; no timers/sleeps — use `vi.useFakeTimers()` or `await waitFor`.
- Run scoped: `scripts/test-scope.sh ts web src/workbench/cmdline/CommandLine.browser.test.tsx`. Never run the full gate (see `quality-gate`).

## 11. Examples

Command-line prompt with clickable keywords (UI only renders; engine decides):
```tsx
export function Prompt() {
  const prompt = useEngine((s) => s.prompt);
  if (!prompt) return null;
  return (
    <p className="font-mono text-text">
      {prompt.message}{" "}
      {prompt.keywords.map((k) => (
        <button key={k.id} type="button" className="text-cmd-keyword hover:underline"
          onClick={() => engine.cmd.input({ kind: "keyword", value: k.id })}>
          {k.label}
        </button>
      ))}
    </p>
  );
}
```

Mode toggle bound to a sysvar through a command:
```tsx
export function ModeToggle({ sysvar, label }: { sysvar: string; label: string }) {
  const on = useEngine((s) => s.settings[sysvar] === 1);
  return (
    <button type="button" aria-pressed={on} onClick={() => engine.cmd.execute("setvar", { name: sysvar, value: on ? 0 : 1 })}
      className="px-2 text-text-dim aria-pressed:text-accent">{label}</button>
  );
}
```

## 12. Review checklist (every UI change)

- [ ] No CAD logic added; every action = `cmd.start|execute|line`.
- [ ] No component defined inside a component; no `useEffect` for derived state; no bare store subscriptions.
- [ ] Lists > 100 rows virtualized; heavy UI lazy-loaded; error boundary around new palette/dialog.
- [ ] Only `--bc-*` tokens / token-backed utilities; both themes checked; canvas colours still derived from tokens.
- [ ] Only own icons; new icon listed in `docs/assets.md`.
- [ ] Radix used; keyboard path works; dialog title/description; live region updated for prompt changes.
- [ ] Every visible string via `t()`; no command ids translated; both `en` and `es` keys added.
- [ ] Tests: Vitest (browser mode where DOM) green via `scripts/test-scope.sh ts web <file>`; Biome clean; TypeScript strict with no `any`/`@ts-ignore` (use `@ts-expect-error` with reason only if unavoidable).
- [ ] Temp files, dev servers and browsers started for the task are stopped and removed.

## Done means
Scoped tests green, Biome and typecheck clean for touched packages, bundle budget not exceeded, no forbidden dependency introduced (`pnpm why` shows none), checklist above all ticked, handoff report lists files changed + commands run.
