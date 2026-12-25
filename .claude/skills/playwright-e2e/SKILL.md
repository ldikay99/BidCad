---
name: playwright-e2e
description: Use when writing, running or debugging Playwright end-to-end tests in /e2e for BidCad — helpers, driving the app through the command line and the canvas, comparing pictures, cross-origin isolation, cross-browser runs, and cleaning up artifacts, browsers and servers.
---

# BidCad Playwright E2E

Authoritative source: the code in `e2e/` and `scripts/`. `REGLAS.md` overrides. All text English.

E2E tests run against the **built app** (production bundle served by `vite preview`) in Chromium, Firefox and WebKit. Unit and component behaviour belongs in Vitest; E2E covers user journeys and the canvas/worker integration.

## 1. Layout

```
e2e/
  playwright.config.ts
  fixtures/storeys-house.dxf    # the only fixture file; other drawings are written as text in the spec
  support/                      # workbench.ts canvas.ts console.ts qa1.ts qa2.ts csp.ts csp-server.ts
  specs/                        # *.spec.ts, and qa1/, qa2/
  perf/                         # speed runs with their own config, started by scripts/perf.sh
```
Fixtures are synthetic, made by hand or by BidCad. No customer, vendor or internet drawings.

## 2. Running

```
cargo xtask wasm --dev    # first: the page is built with the engine in packages/engine-client/wasm
scripts/heavy.sh timeout 600 bash scripts/test-scope.sh e2e specs/smoke.spec.ts --project chromium
scripts/heavy.sh timeout 600 bash scripts/test-scope.sh e2e specs/smoke.spec.ts --project chromium -g "theme toggle"
```
- **Without `--project` the script runs all three browsers.** Arguments after the spec go to Playwright as they are (no `--`).
- The script deletes nothing: remove the results yourself (§7).
- A specialist runs the specs that touch what it changed, named one by one, and lists in its report which others could be affected. The whole suite is run only by the orchestrator (R-44).
- The gate stage `e2e` runs `playwright test --workers 1 --project chromium` under a 150 minute limit (`BIDCAD_E2E_TIMEOUT`); `scripts/gate.sh --browsers all` adds Firefox and WebKit.

**Every run:**
- has an end: `timeout 600` (or less) around it;
- that hangs is a finding, not something to start again;
- goes through `scripts/heavy.sh`, like every heavy command;
- and its tests press a key once, never inside `waitFor`, `expect.poll` or `toPass`: a retry presses it again.

## 3. What the config does

- One worker, `fullyParallel: false`, `retries: 0`. Test limit 60 s, `expect` 5 s, whole run 140 minutes.
- Viewport 1440x900, scale 1, dark, `en-US`, UTC, reduced motion.
- Trace and screenshot kept on failure only; no video.
- It builds the app and starts the preview server itself on `127.0.0.1:47311` (`BIDCAD_PREVIEW_PORT`), then `support/csp-server.ts` on `47313` (`BIDCAD_CSP_PORT`). It never reuses a running server.
- Port `47310` is the web dev server, which the owner may be using: never stop it.

## 4. Driving the app

**The page has no test hook.** A test does what a person does and reads what the page shows, plus data attributes.

| From `support/` | For |
|---|---|
| `openWorkbench`, `waitForEngineReady` | open the app and wait for the engine |
| `commandLine`, `typeCommand`, `history` | type commands, read what was said |
| `canvasHost`, `revision`, `entities` | `data-engine`, `data-engine-phase`, `data-revision`, `data-entities` on `canvas-host` |
| `screenPoint`, `moveTo`, `clickAt`, `dragFrom` | point at **drawing** coordinates (from `data-view` on `canvas-overlays`) |
| `SAMPLE_DXF` | a small synthetic drawing |
| `isConsoleError` | console errors that the app is responsible for |
| `qa1.ts`, `qa2.ts` | menus, dialogs, screen sizes, touch; `bug(...)` is `test.fixme` unless `QA1_RUN_FIXME=1` or `QA2_RUN_FIXME=1` |

```ts
test("draws a circle and undoes it with Ctrl+Z", async ({ page }) => {
  await openWorkbench(page);
  await commandLine(page).click();
  await page.keyboard.type("circle 0,0 5 ");
  await expect.poll(() => entities(page)).toBe(1);
  await page.keyboard.press("Control+z");
  await expect.poll(() => entities(page)).toBe(0);
});
```
Use accessible roles and names for menus, dialogs and palettes; `getByTestId` where there is no role (`canvas-host`, `canvas-overlays`, `file-input`).

### Waiting
- Wait for what the page shows: a data attribute, a line of the command history, a dialog, with `expect` or `expect.poll`.
- **No `page.waitForTimeout` and no sleeps.** Some older specs have them; do not add more.
- Slow things get a named limit: `ENGINE_READY_TIMEOUT_MS` (45 s), `DIALOG_LOADING_TIMEOUT_MS` (30 s).

## 5. Pictures

- **No stored baselines and no `toHaveScreenshot`.** A spec compares two screenshots taken in the same run, byte for byte.
- First wait until two in a row are equal (see `still()` in `split-view.spec.ts` and `view3d-modes.spec.ts`); hide what the interface draws over the picture with the screenshot `style` option.
- `BIDCAD_SPLIT_SHOTS` and `BIDCAD_MODE_SHOTS` name a folder that keeps pictures to look at.
- Prefer state (entities, revision, history text) to pixels.

## 6. Isolation and browsers

- The engine needs `SharedArrayBuffer`: the preview server sends the COOP/COEP/CORP headers (`apps/web/vite.config.ts`, `preview.headers`), which must not be weaker than production. `smoke.spec.ts` asserts isolation first.
- `csp.spec.ts` runs the shell behind a strict Content-Security-Policy and has a negative control.
- A browser-specific skip uses `test.skip(condition, "reason")`; every skip says why.

## 7. Leave nothing behind

- `e2e/test-results/` (traces, failure screenshots) is ignored by git and temporary: read what you need, then `rm -rf e2e/test-results`. `scripts/cleanup.sh --check` reports it.
- Playwright stops the servers it started. Stop anything you started by hand, and only that.
- Never leave `codegen`, `--ui` or `--headed` open. Agents do not install or update browsers.

## 8. A failing or flaky test

1. Read the error and the call log. An engine that was not ready says in which startup phase it was.
2. Run that one test alone (`-g`), more than once, and keep what differs between a good and a bad run.
3. Flaky is a bug: fix the cause. Never hide it with `retries`, `waitForTimeout`, `force: true` or `test.slow()`.

## 9. Done means

The specs that touch your change pass on Chromium, nothing new waits a fixed time, `test-results` is deleted, no server or browser of yours is left, and the report names the specs run and those that could be affected.
