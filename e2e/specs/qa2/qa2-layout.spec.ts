// QA-2 regression specs, layout (shell, menus, docks, status bar, command line, canvas). Each asserts the
// EXPECTED behaviour of a responsive defect (docs/qa/qa-2-responsive.md) and is tracked with `bug(...)` =
// test.fixme until it is fixed (QA2_RUN_FIXME=1 runs them for real; they must fail until then).
import { expect } from "@playwright/test";
import { canvas } from "../../support/canvas.ts";
import {
  bug,
  clickMenu,
  commandInput,
  drawableCanvas,
  insideViewport,
  openAt,
  overflowingRows,
  reachable,
  rectOf,
  viewportOf,
} from "../../support/qa2.ts";
import { canvasHost, history, typeCommand } from "../../support/workbench.ts";

const PHONE = { width: 360, height: 740 };
const PHONE_LANDSCAPE = { width: 740, height: 360 };
const TABLET_PORTRAIT = { width: 768, height: 1024 };
const TABLET_LANDSCAPE = { width: 1024, height: 768 };
const LAPTOP = { width: 1280, height: 720 };
const ZOOM_200 = { width: 720, height: 450 };

for (const size of [PHONE, TABLET_PORTRAIT, TABLET_LANDSCAPE, ZOOM_200]) {
  bug(
    `QA2-001 the workbench shell is laid out for the ${size.width}x${size.height} viewport, not a wider one`,
    async ({ page }) => {
      await openAt(page, size);
      await expect.poll(() => overflowingRows(page)).toEqual([]);
    },
  );
}

for (const size of [PHONE, PHONE_LANDSCAPE, ZOOM_200]) {
  bug(
    `QA2-002 the canvas is fully on screen and at least half as wide as the ${size.width}x${size.height} viewport`,
    async ({ page }) => {
      await openAt(page, size);
      const host = await rectOf(canvasHost(page));
      expect(host.right, "canvas right edge").toBeLessThanOrEqual(size.width + 1);
      expect(host.width, "canvas width").toBeGreaterThanOrEqual(size.width / 2);
    },
  );
}

bug(
  "QA2-003 opening many drawings scrolls the file tabs instead of widening the whole workbench",
  async ({ page }) => {
    await openAt(page, LAPTOP);
    const tabs = page.getByRole("tab", { name: /^(Drawing|Dibujo)\d+$/ });
    for (let n = 2; n <= 14; n++) {
      await clickMenu(page, ["File", "New Drawing (Metric)"]);
      await expect(tabs).toHaveCount(n);
    }
    expect(await overflowingRows(page)).toEqual([]);
    const palettes = page.getByRole("complementary", { name: "Palettes" });
    expect(insideViewport(await rectOf(palettes), LAPTOP), "the palettes dock stays on screen").toBe(true);
    const help = page.getByRole("menubar").getByRole("menuitem", { name: "Help", exact: true });
    expect(insideViewport(await rectOf(help), LAPTOP), "the Help menu stays on screen").toBe(true);
  },
);

for (const size of [PHONE, PHONE_LANDSCAPE, ZOOM_200]) {
  bug(
    `QA2-004 the command line is fully on screen and usable at ${size.width}x${size.height}`,
    async ({ page }) => {
      await openAt(page, size);
      const input = await rectOf(commandInput(page));
      expect(
        insideViewport(input, size),
        `command line box ${Math.round(input.x)}..${Math.round(input.right)}`,
      ).toBe(true);
      expect(input.width, "command line width").toBeGreaterThanOrEqual(120);
      await commandInput(page).focus();
      await page.keyboard.type("li");
      await expect(commandInput(page)).toHaveValue("li");
    },
  );
}

const MENUS = [
  "File",
  "Edit",
  "View",
  "Insert",
  "Format",
  "Tools",
  "Draw",
  "Dimension",
  "Modify",
  "Window",
  "Help",
] as const;

for (const size of [PHONE, PHONE_LANDSCAPE, ZOOM_200]) {
  bug(
    `QA2-005 every menu can be reached at ${size.width}x${size.height} (collapsed menu or fitting bar)`,
    async ({ page }) => {
      await openAt(page, size);
      const unreachable: string[] = [];
      for (const name of MENUS) {
        const problem = await reachable(
          page,
          page.getByRole("menuitem", { name, exact: true }),
          /^(menu|main menu|open menu)$/i,
        );
        if (problem !== null) unreachable.push(`${name}: ${problem}`);
        await page.keyboard.press("Escape");
      }
      expect(unreachable).toEqual([]);
    },
  );
}

const MODES = ["SNAP", "GRID", "ORTHO", "POLAR", "OSNAP", "OTRACK", "DYN", "LWT", "QP"] as const;

for (const size of [PHONE, TABLET_PORTRAIT, TABLET_LANDSCAPE, ZOOM_200]) {
  bug(
    `QA2-006 every drafting-aid toggle in the status bar can be reached at ${size.width}x${size.height}`,
    async ({ page }) => {
      await openAt(page, size);
      const unreachable: string[] = [];
      for (const name of MODES) {
        const problem = await reachable(
          page,
          page.getByRole("button", { name, exact: true }),
          /^(status|drafting aids|drafting modes|modes|more|settings)$/i,
        );
        if (problem !== null) unreachable.push(`${name}: ${problem}`);
      }
      expect(unreachable).toEqual([]);
    },
  );
}

for (const size of [PHONE, TABLET_PORTRAIT, ZOOM_200]) {
  bug(
    `QA2-007 the Layers and Properties palettes can be reached at ${size.width}x${size.height} (drawer or fitting dock)`,
    async ({ page }) => {
      await openAt(page, size);
      const opener = /^(palettes?|properties|layers|panels?|show (palettes?|properties|layers))$/i;
      const properties = page.getByRole("region", { name: /^(Properties|Propiedades)$/ });
      expect(await reachable(page, properties, opener), "Properties palette").toBeNull();
      const layers = page.getByRole("grid", { name: /^(Layers|Capas)$/ });
      expect(await reachable(page, layers, opener), "Layers list").toBeNull();
    },
  );
}

bug(
  "QA2-008 on a phone held sideways at least half of the screen height is canvas above the command line",
  async ({ page }) => {
    await openAt(page, PHONE_LANDSCAPE);
    await expect
      .poll(async () => (await drawableCanvas(page)).height)
      .toBeGreaterThanOrEqual(PHONE_LANDSCAPE.height / 2);
  },
);

bug(
  "QA2-009 with the on-screen keyboard open (shorter viewport) the canvas and the command line stay usable",
  async ({ page }) => {
    await openAt(page, PHONE);
    // Portrait phone, keyboard up: about 340 px of the 740 are taken.
    await page.setViewportSize({ width: 360, height: 400 });
    await expect.poll(async () => (await drawableCanvas(page)).height).toBeGreaterThanOrEqual(200);
    // Landscape phone, keyboard up: the command line must still be on screen with some canvas above it.
    await page.setViewportSize({ width: 740, height: 200 });
    await expect.poll(async () => (await drawableCanvas(page)).height).toBeGreaterThanOrEqual(40);
    const size = viewportOf(page);
    expect(insideViewport(await rectOf(commandInput(page)), size), "command line on screen").toBe(true);
  },
);

bug(
  "QA2-018 the dynamic input bubble stays inside the canvas when the pointer is near its right edge",
  async ({ page }) => {
    await openAt(page, LAPTOP);
    await typeCommand(page, "zoom w -5,-5 15,15");
    await typeCommand(page, "line 0,0");
    await expect(history(page)).toContainText("Specify first point: 0,0");
    const host = await rectOf(canvasHost(page));
    await canvas(page).hover({ position: { x: host.width - 40, y: host.height * 0.4 } });
    await page.mouse.move(host.right - 12, host.y + host.height * 0.4, { steps: 4 });
    const bubble = page.getByTestId("canvas-overlays").locator("fieldset");
    await expect(bubble).toBeVisible();
    await expect.poll(async () => (await rectOf(bubble)).right).toBeLessThanOrEqual(host.right + 1);
  },
);

bug("QA2-019 on a 2560x1440 display the command history stays a readable width", async ({ page }) => {
  await openAt(page, { width: 2560, height: 1440 });
  const log = await rectOf(page.getByRole("log", { name: /^(Command history|Historial de comandos)$/ }));
  expect(log.width, "command history width").toBeLessThanOrEqual(960);
});

bug("QA2-020 the start page buttons stay on screen when the window is a phone", async ({ page }) => {
  await openAt(page, LAPTOP);
  await clickMenu(page, ["File", "Close All"]);
  const start = page.getByTestId("start-page");
  await expect(start).toBeVisible();
  await page.setViewportSize(PHONE);
  for (const name of [/New Drawing \(Metric\)/, /New Drawing \(Imperial\)/, /^Open/]) {
    const button = start.getByRole("button", { name });
    await expect
      .poll(async () => insideViewport(await rectOf(button), PHONE), { message: String(name) })
      .toBe(true);
  }
});
