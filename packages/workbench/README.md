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
| `theme` | `"dark" \| "light" \| "system"` | stored choice, else `"system"` |
| `className` | `string` | none; extra class on the root element |

`locale` and `theme` drive the workbench whenever they change; the in-app theme and language buttons change them
locally. The only storage written is `localStorage["bidcad:ui"]` (theme, language, panel sizes), always inside
`try/catch`, so blocked storage never breaks anything.

## Host bridge

`HostBridge` (exported) is everything the host provides. BidCad has no accounts: identity, tenancy, permissions and
files come through it.

- `getContext()` returns `{ tenantId, projectId, userId, displayName, permissions }`.
- `loadDrawing()` returns `{ bytes, name, format: "dxf" | "dwg" }` or `null`; `saveDrawing(drawing)` returns `{ versionId }`.
- Optional: `resolveAsset(path)`, `onDirtyChange(dirty)`, `onSelectionChange(handles)`, `onCommand(id)`, `apiBase`.
- `createLocalHost()` is standalone mode: one local workspace with every permission, nothing to load, and `saveDrawing`
  rejects with `NotAvailableYet` until the server exists. `useHost()` reads the bridge inside the workbench.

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

- No inline scripts, no `eval`. `'wasm-unsafe-eval'` is for the engine's WebAssembly module (later phase).
- No `<style>` elements and no `style="..."` attributes in markup. Sizes and positions (panel widths, Radix popper
  placement) are set through the CSSOM (`element.style`, React `style` props), which `style-src` does not govern.
- One exception: while a **modal dialog** is open, Radix (`react-remove-scroll-bar`) adds one `<style>` element to
  `<head>` for the scroll lock and removes it on close. Under `style-src 'self'` the dialog still works, but the page
  behind it can scroll and the browser reports a violation. To allow it without `'unsafe-inline'`, send
  `style-src 'self' 'nonce-<nonce>'` and set `window.__webpack_nonce__ = "<nonce>"` before mounting (a Next.js app that
  uses nonces already does); the element then carries the nonce. Covered by `src/overlays.browser.test.tsx`.
- Lazy catalog chunks and workers are same-origin module files (`import()` resolves against the script's URL), so
  `script-src 'self'` and `worker-src 'self'` suffice; there are no `blob:` workers. API calls go to `apiBase`, a
  same-origin proxy path (`connect-src` falls back to `default-src 'self'`).

## Build

`pnpm --filter @bidcad/workbench build` writes `dist/`: `index.js` (ES module; React and React DOM stay external, the UI
kit, Radix and the catalogs are bundled), `style.css` (one file) and `index.d.ts` plus the declarations it needs.
`publishConfig.exports` points the package entry points at `dist/` when packed; inside the workspace they point at
`src/`, so the standalone shell (`apps/web`) runs from source with the helper plugins from `@bidcad/workbench/vite`.
`@bidcad/workbench/shell` is for the standalone shell only and is not part of the embeddable API.
