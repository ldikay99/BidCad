// The standalone app as an installable, offline-capable app (the production bundle): the service worker
// registers and precaches the shell, the engine's wasm and worker and the fonts; with the network off the
// page reloads and the workbench still starts, still cross-origin isolated, and says "Offline"; the install
// offer shows as a button; a file the operating system launches the app with opens. Service workers run in
// all three browsers; the offline reload and the launch queue are Chromium (the engine's own offline start
// and the File System Access handles it hands over).
import { expect, type Page, test } from "@playwright/test";
import { canvasHost, openWorkbench } from "../support/workbench.ts";

/** Waits until the page is controlled by the worker and the app says it is ready offline. */
async function offlineReady(page: Page): Promise<void> {
  await expect(page.getByTestId("pwa-status")).toContainText("Ready offline", { timeout: 60_000 });
  await page.waitForFunction(() => navigator.serviceWorker.controller !== null);
}

test("registers the service worker, precaches the shell and says the app is ready offline", async ({
  page,
}) => {
  await openWorkbench(page);
  await offlineReady(page);
  const registration = await page.evaluate(async () => {
    const r = await navigator.serviceWorker.getRegistration("/");
    return { scope: r?.scope, script: r?.active?.scriptURL };
  });
  expect(registration.script).toBe(new URL("/sw.js", page.url()).href);
  expect(registration.scope).toBe(new URL("/", page.url()).href);
  const cached = await page.evaluate(async () => {
    const names = (await caches.keys()).filter((n) => n.startsWith("bidcad-shell-"));
    const urls: string[] = [];
    for (const name of names) {
      for (const request of await (await caches.open(name)).keys()) urls.push(new URL(request.url).pathname);
    }
    return { names: names.length, urls };
  });
  expect(cached.names).toBe(1);
  expect(cached.urls).toContain("/");
  expect(cached.urls.some((u) => /^\/assets\/.*\.wasm$/.test(u))).toBe(true);
  expect(cached.urls.some((u) => /^\/assets\/worker.*\.js$/.test(u))).toBe(true);
  expect(cached.urls).toContain("/brand/manifest.webmanifest");
  // The worker itself and the source maps are not part of the shell.
  expect(cached.urls).not.toContain("/sw.js");
  // The page stays cross-origin isolated with the worker in the middle.
  expect(await page.evaluate(() => crossOriginIsolated)).toBe(true);
});

test("starts again without a connection: the workbench loads from the cache and says Offline", async ({
  page,
  context,
  browserName,
}) => {
  test.skip(
    browserName !== "chromium",
    "the offline reload is covered in Chromium (setOffline of the other drivers does not reach the worker)",
  );
  await openWorkbench(page);
  await offlineReady(page);
  await expect(page.getByTestId("offline-indicator")).toHaveCount(0);

  await context.setOffline(true);
  await page.reload();
  await expect(canvasHost(page)).toHaveAttribute("data-engine", "ready", { timeout: 30_000 });
  await expect(page.getByRole("menubar", { name: "Main menu" })).toBeVisible();
  await expect(page.getByRole("tab", { name: /Drawing/ })).toBeVisible();
  await expect(page.getByTestId("offline-indicator")).toHaveText("Offline");
  expect(await page.evaluate(() => crossOriginIsolated)).toBe(true);

  // Drawing still works.
  await page.getByRole("textbox", { name: "Command line" }).click();
  await page.keyboard.type("circle 0,0 5 ");
  await expect(canvasHost(page)).toHaveAttribute("data-entities", "1", { timeout: 10_000 });

  await context.setOffline(false);
  await expect(page.getByTestId("offline-indicator")).toHaveCount(0);
});

test("offers to install the app and runs the browser's install dialog from the button", async ({ page }) => {
  await page.addInitScript(() => {
    (window as unknown as { __prompted: number }).__prompted = 0;
  });
  await openWorkbench(page);
  await expect(page.getByRole("button", { name: "Install BidCad" })).toHaveCount(0);
  await page.evaluate(() => {
    const event = new Event("beforeinstallprompt", { cancelable: true });
    Object.assign(event, {
      prompt: () => {
        (window as unknown as { __prompted: number }).__prompted += 1;
        return Promise.resolve();
      },
      userChoice: Promise.resolve({ outcome: "accepted" }),
    });
    window.dispatchEvent(event);
  });
  const install = page.getByRole("button", { name: "Install BidCad" });
  await expect(install).toBeVisible();
  await install.click();
  await expect(install).toHaveCount(0);
  expect(await page.evaluate(() => (window as unknown as { __prompted: number }).__prompted)).toBe(1);
});

test("opens a DXF the operating system launched the installed app with", async ({ page, browserName }) => {
  test.skip(browserName !== "chromium", "launchQueue and writable private-file-system handles are Chromium");
  await page.addInitScript(() => {
    // The installed app gets this from the operating system; a tab never does, so stand in for it.
    const w = window as unknown as {
      launchQueue: unknown;
      __launch?: (params: { files: unknown[] }) => void;
    };
    Object.defineProperty(window, "launchQueue", {
      configurable: true,
      value: {
        setConsumer(consumer: (params: { files: unknown[] }) => void) {
          w.__launch = consumer;
        },
      },
    });
  });
  await openWorkbench(page);
  await page.evaluate(async () => {
    const dir = await navigator.storage.getDirectory();
    const handle = await dir.getFileHandle("launched.dxf", { create: true });
    const writable = await handle.createWritable();
    await writable.write("0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n");
    await writable.close();
    const other = await dir.getFileHandle("notes.txt", { create: true });
    (window as unknown as { __launch: (p: { files: unknown[] }) => void }).__launch({
      files: [handle, other],
    });
  });
  await expect(page.getByRole("tab", { name: /launched/ })).toBeVisible();
  // Only the drawing opened.
  await expect(page.getByRole("tab", { name: /notes/ })).toHaveCount(0);
});

test("the web app manifest names the app and handles .dxf files", async ({ page, request }) => {
  await page.goto("/");
  const href = await page.locator('link[rel="manifest"]').getAttribute("href");
  expect(href).toBe("/brand/manifest.webmanifest");
  const manifest = await (await request.get(new URL(href ?? "", page.url()).href)).json();
  expect(manifest).toMatchObject({ name: "BidCad", display: "standalone", scope: "/", start_url: "/" });
  expect(manifest.file_handlers[0].accept["application/dxf"]).toContain(".dxf");
  expect(manifest.icons.some((i: { purpose: string }) => i.purpose === "maskable")).toBe(true);
});
