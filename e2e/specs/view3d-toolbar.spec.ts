// The buttons over the 3D view on every screen: none hidden, cut or without a name, and the ways to move with them.
import { type Browser, expect, type Page, test } from "@playwright/test";
import { overlaps } from "../support/overlaps.ts";
import { insideViewport, rectOf } from "../support/qa2.ts";
import { openWorkbench, typeCommand } from "../support/workbench.ts";

/** Pictures for a comparison; with `TOOLBAR_ONLY_SHOTS` nothing is asked of what they show. */
const shots = process.env.TOOLBAR_SHOTS;
const only = process.env.TOOLBAR_ONLY_SHOTS !== undefined;

const NAMES = [
  "Wireframe",
  "Solid",
  "Materials",
  "Rendered",
  /^Handle on the selection/,
  "Home view",
  "Parallel projection",
  "Components",
  "Materials",
  "Colour of the pictures",
  "Camera tours and videos",
  "Animation timeline",
  "Export the 3D model",
];

async function look(
  browser: Browser,
  width: number,
  height: number,
  o: { timeline?: boolean; touch?: boolean },
) {
  const context = await browser.newContext({
    viewport: { width, height },
    ...(o.touch ? { hasTouch: true, isMobile: true } : {}),
  });
  const page = await context.newPage();
  await openWorkbench(page);
  await typeCommand(page, "insunits 6");
  await typeCommand(page, "box 0,0 1,0.6 0.9");
  await typeCommand(page, "zoom e");
  await page
    .getByRole("group", { name: "View mode" })
    .first()
    .getByRole("button", { name: "3D view" })
    .click();
  await page
    .getByRole("region", { name: "How to move in 3D" })
    .getByRole("button", { name: "Got it" })
    .click();
  const tools = page.getByRole("toolbar", { name: "3D view tools" });
  if (o.timeline) {
    const more = tools.getByRole("button", { name: "More tools" });
    const button = tools.getByRole("button", { name: "Animation timeline" });
    if (only && !(await button.isVisible())) await more.click();
    await button.click();
    await expect(page.getByRole("region", { name: "Timeline" })).toBeVisible();
  }
  await page.mouse.move(2, 2);
  await page.waitForTimeout(1500);
  const name = `toolbar-${width}x${height}${o.timeline ? "-timeline" : ""}${o.touch ? "-touch" : ""}`;
  if (shots !== undefined)
    await page.screenshot({ path: `${shots}/${name}-${only ? "before" : "after"}.png` });
  return { context, page, tools, name };
}

/** Each button is there, whole, on top, as large as it must be, and says its name. */
async function whole(page: Page, least: number): Promise<string[]> {
  return page.getByRole("toolbar", { name: "3D view tools" }).evaluate((bar, min) => {
    const wrong: string[] = [];
    for (const b of bar.querySelectorAll<HTMLElement>("[data-tool] button, [data-tool] [role=radio]")) {
      const r = b.getBoundingClientRect();
      const name = b.getAttribute("aria-label") ?? "";
      if (name.trim() === "") wrong.push(`no name: ${b.outerHTML.slice(0, 80)}`);
      if (getComputedStyle(b).visibility !== "visible") wrong.push(`hidden: ${name}`);
      if (r.width < min || r.height < min) wrong.push(`small: ${name} ${r.width} x ${r.height}`);
      if (b.scrollWidth > b.clientWidth + 1) wrong.push(`cut: ${name}`);
      for (const [x, y] of [
        [r.left + 3, r.top + 3],
        [r.right - 3, r.bottom - 3],
      ] as const)
        if (!b.contains(document.elementFromPoint(x, y))) wrong.push(`covered: ${name}`);
    }
    return wrong;
  }, least);
}

for (const [width, height, o] of [
  [1280, 720, { timeline: true }],
  [1280, 720, {}],
  [1366, 768, {}],
  [1024, 768, {}],
  [1024, 768, { touch: true }],
  [1920, 1080, {}],
  [1920, 1080, { timeline: true }],
] as const) {
  test(`every 3D tool is at hand at ${width} x ${height} ${Object.keys(o).join(" ")}`, async ({
    browser,
  }) => {
    test.setTimeout(150_000);
    const { context, page, tools, name } = await look(browser, width, height, o);
    if (!only) {
      await expect(tools.getByRole("button", { name: "More tools" })).toHaveCount(0);
      for (const tool of NAMES)
        await expect(
          tools
            .getByRole("button", { name: tool, exact: true })
            .or(tools.getByRole("radio", { name: tool, exact: true }))
            .first(),
        ).toBeVisible();
      // Also while textures arrive: the note about them lies over none of them.
      expect(await whole(page, "touch" in o ? 44 : 28)).toEqual([]);
      expect(await overlaps(page)).toEqual([]);
      if ("touch" in o) await expect(tools.getByText("Wireframe", { exact: true })).toBeVisible();
      expect(insideViewport(await rectOf(tools), { width, height })).toBe(true);
      // The ways to move and to walk are still there.
      await expect(page.getByRole("group", { name: "Move the view" })).toBeVisible();
      await expect(page.getByRole("button", { name: "Walk inside" })).toBeVisible();
      // And the same once everything has arrived.
      await expect(page.getByTestId("loading")).toHaveCount(0, { timeout: 60_000 });
      expect(await overlaps(page)).toEqual([]);
      if (shots !== undefined) await page.screenshot({ path: `${shots}/${name}-ready.png` });
      // Its name shows under the pointer.
      if (!("touch" in o)) {
        await tools.getByRole("button", { name: "Components", exact: true }).hover();
        await expect(page.getByRole("tooltip")).toContainText("Components");
      }
    }
    await context.close();
  });
}
