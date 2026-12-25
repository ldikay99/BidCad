# @bidcad/workbench

The BidCad workbench as an embeddable component: a React 19 component, a framework-agnostic `mountBidCad()` and the
host bridge. It is not an iframe, it styles only itself and it keeps no global state. Private package, never published.

## Use

```tsx
import { BidCadWorkbench } from "@bidcad/workbench";
import "@bidcad/workbench/style.css";

// Give the parent a size: the workbench fills it.
<div style={{ height: "80vh" }}>
  <BidCadWorkbench host={bridge} locale="en" theme="system" />
</div>;
```

```ts
import { mountBidCad } from "@bidcad/workbench";

const bidcad = mountBidCad(document.getElementById("slot"), { host: bridge, theme: "dark" });
bidcad.setTheme("light");
bidcad.setLocale("es");
bidcad.unmount(); // removes everything it added to the page
```

| Prop | Type | Default |
|---|---|---|
| `host` | `HostBridge` | `createLocalHost()` (standalone) |
| `locale` | `"en" \| "es"` | stored choice, else the browser language |
| `theme` | `"dark" \| "light" \| "system"` | stored choice, else `"dark"` |
| `className` | `string` | none; extra class on the root element |
| `engine` | `() => EngineApi` | `createEngine()` of `@bidcad/engine-client`; read once on mount |
| `launch` | `LaunchBuffer` | none; for the standalone shell: files the installed app was launched with (`@bidcad/workbench/shell`) |
| `statusSlot` | `ReactNode` | none; for the standalone shell: content at the end of the status bar |

`locale` and `theme` drive the workbench whenever they change; the in-app theme and language buttons change them
locally. Storage written, all under the `bidcad:` namespace and always inside `try/catch`, so blocked storage never breaks
anything: `bidcad:ui` (theme, language, panel sizes), `bidcad:shortcuts` (the person's keyboard customizations) and,
in standalone mode only, the recent files: `bidcad:recent` (names and timestamps) and an IndexedDB database
`bidcad:recent` with the File System Access handles. File contents are never stored there. The embeddable package
never registers a service worker and never touches `launchQueue`: offline support, the install button and launched files
belong to the standalone shell (`apps/web`), which hands the workbench `launch` and `statusSlot`.

## Host bridge

`HostBridge` (exported) is everything the host provides. The workbench itself knows no accounts: identity, tenancy,
permissions and files come through this bridge, from BidCad's own server later (ADR-0009) or from a program that embeds it.

- `getContext()` returns `{ tenantId, projectId, userId, displayName, permissions }`.
- `loadDrawing()` returns `{ bytes, name, format: "dxf" | "dwg" }` or `null`; `saveDrawing(drawing)` returns `{ versionId }`.
- Optional: `resolveAsset(path)`, `onDirtyChange(dirty)`, `onSelectionChange(handles)`, `onCommand(id)`, `apiBase`.
- `createLocalHost()` is standalone mode: one local workspace with every permission, nothing to load, and `saveDrawing`
  rejects with `NotAvailableYet` until the server exists. `useHost()` reads the bridge inside the workbench.
- Files: with the standalone bridge (`isLocalHost(host)`), File > Open / Save / Save As use the local disk (File System
  Access API where the browser has it, else `<input type="file">` and downloads; drawings dropped on the canvas open
  too). With any other bridge, the workbench calls `loadDrawing()` once the engine is up and File > Open, and
  `saveDrawing()` on Save (DXF, Save As picks the version). DWG files need the server (a notice says so for now).
- The workbench reports `onDirtyChange` (active drawing), `onSelectionChange` and `onCommand` (each command started).
  The bridge is read once on mount: remount (React `key`) to switch hosts.

## Engine

Each mounted workbench creates its own engine worker (`@bidcad/engine-client`) and terminates it on unmount; its state
deltas are mirrored into stores of that instance only. The worker and the wasm are same-origin files emitted next to the
bundle (`assets/worker-*.js`, `assets/bidcad_wasm_bg-*.wasm`), found relative to the script that loads them, so the
host only has to serve the library's files. A host that serves them elsewhere passes
`engine={() => createEngine({ workerUrl, wasmUrl })}`. The canvas host mirrors the engine for automation in data
attributes on `[data-testid="canvas-host"]`: `data-engine` (`starting`, `ready`, `recovering`, `failed`),
`data-revision` and `data-entities` (active drawing). When a previous page left unsaved work in the recovery journal,
a banner offers Restore or Discard.

## Styling: nothing leaks

- Every rule lives under `.bidcad-root`, the root element of the component. Tailwind runs without its global reset;
  `vite/scopeCss.ts` then scopes the compiled sheet: selectors get the prefix, `:root` and `*` rules move onto the
  scope, cascade layers are flattened (so a host's unlayered rules cannot silently outrank BidCad), keyframes are
  prefixed and `@property` registrations become scoped declarations.
- Tokens (`--bc-*`) are defined on `.bidcad-root[data-theme="dark" | "light"]`, never on `:root`. `"system"` is
  resolved in script, so the theme attribute is always `dark` or `light`. `lang` and `dir` are set on the root too;
  `<html>` is never touched.
- Menus, dialogs and tooltips render into a container appended to `<body>` that carries `.bidcad-root` and the same
  `data-theme`, so they are styled and scoped and are not clipped by an ancestor of the host (overflow, transform). It
  is created on mount and removed on unmount.
- The reverse direction is covered as far as CSS allows: BidCad rules have at least the specificity of a class, so a
  host's element selectors (`button { ... }`) do not win over them.
- `src/isolation.browser.test.tsx` mounts the workbench next to host elements with the real stylesheet and asserts that
  their computed styles, `<html>`/`<body>` attributes, custom properties, storage keys and `window` stay unchanged.

## Content Security Policy

The production bundle runs under

```
default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; worker-src 'self'; img-src 'self' data:
```

`e2e/specs/csp.spec.ts` serves the built app with exactly this header (`e2e/support/csp-server.ts`) and fails on any
violation, in Chromium, Firefox and WebKit. What the host must know:

- No inline scripts, no `eval`. `'wasm-unsafe-eval'` is for the engine's WebAssembly module (the spec waits for the
  engine to answer under this policy).
- No `<style>` elements and no `style="..."` attributes in markup. Sizes and positions (panel widths, Radix popper
  placement) are set through the CSSOM (`element.style`, React `style` props), which `style-src` does not govern.
- No exceptions for overlays: modal dialogs, sheets and drawers lock the page's scroll through `document.body.style`
  (CSSOM) and a `data-bc-scroll-locked` attribute, not through Radix's `react-remove-scroll`, which injects an inline
  `<style>` element. Selects, context menus and drop-down menus are built on non-modal Radix primitives for the same
  reason (a transparent catcher under an open menu takes the press that closes it). No `nonce` and no
  `'unsafe-inline'` is needed. Covered by `src/overlays.browser.test.tsx`, the ui-kit `cspSafe` tests and the
  dialog walk of `e2e/specs/csp.spec.ts`. New overlay code must not use Radix `Dialog.Overlay`, `Select` or a modal menu.
- Lazy catalog chunks and workers are same-origin module files (`import()` resolves against the script's URL), so
  `script-src 'self'` and `worker-src 'self'` suffice; there are no `blob:` workers. API calls go to `apiBase`, a
  same-origin proxy path (`connect-src` falls back to `default-src 'self'`).

## Build

`pnpm --filter @bidcad/workbench build` writes `dist/`: `index.js` (ES module; React and React DOM stay external, the UI
kit, Radix and the catalogs are bundled), `assets/` (the engine worker and its wasm, as files, never inlined),
`style.css` (one file) and `index.d.ts` plus the declarations it needs.
`publishConfig.exports` points the package entry points at `dist/` when packed; inside the workspace they point at
`src/`, so the standalone shell (`apps/web`) runs from source with the helper plugins from `@bidcad/workbench/vite`.
`@bidcad/workbench/shell` is for the standalone shell only and is not part of the embeddable API.
