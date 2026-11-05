// Browser fonts: the production build registers the bundled Latin set when the engine starts and,
// once a drawing whose text styles name a sans and a bold serif family is opened, fetches the bold
// serif face it lacks; no console errors on the way. A drawing that names a compiled shape font
// nobody has says so once, and draws with it as soon as the person adds the font (kept in this
// browser for the next visit); fonts dropped with a drawing are added before it opens; the Fonts
// manager fits a phone and a desktop.
import { expect, type Page, test } from "@playwright/test";
import { isConsoleError } from "../support/console.ts";
import { clickMenu, dialogProblems, dialogReady } from "../support/qa2.ts";
import { canvasHost, entities, history, openWorkbench, typeCommand } from "../support/workbench.ts";

/** A synthetic drawing: two text styles (a sans family, a bold serif face) and a TEXT in each. */
const TEXT_DXF = [
  ["0", "SECTION", "2", "TABLES"],
  ["0", "TABLE", "2", "STYLE", "70", "2"],
  [
    "0",
    "STYLE",
    "2",
    "SANS",
    "70",
    "0",
    "40",
    "0.0",
    "41",
    "1.0",
    "50",
    "0.0",
    "71",
    "0",
    "42",
    "2.5",
    "3",
    "arial.ttf",
    "4",
    "",
  ],
  [
    "0",
    "STYLE",
    "2",
    "TITLE",
    "70",
    "0",
    "40",
    "0.0",
    "41",
    "1.0",
    "50",
    "0.0",
    "71",
    "0",
    "42",
    "5.0",
    "3",
    "timesbd.ttf",
    "4",
    "",
  ],
  ["0", "ENDTAB", "0", "ENDSEC"],
  ["0", "SECTION", "2", "ENTITIES"],
  ["0", "TEXT", "8", "0", "10", "0.0", "20", "0.0", "30", "0.0", "40", "2.5", "1", "Plan view", "7", "SANS"],
  ["0", "TEXT", "8", "0", "10", "0.0", "20", "10.0", "30", "0.0", "40", "5.0", "1", "Title", "7", "TITLE"],
  ["0", "ENDSEC", "0", "EOF", ""],
]
  .flat()
  .join("\n");

test("opens a drawing whose text uses a sans family and registers its fonts", async ({ page }) => {
  const problems: string[] = [];
  const fonts: string[] = [];
  page.on("pageerror", (e) => problems.push(e.message));
  page.on("console", (m) => {
    if (isConsoleError(m)) problems.push(m.text());
  });
  // A font counts as obtained when the response is a success: 200 from the network, or 304 when the browser
  // revalidated a cached copy (which one depends on the browser and on earlier runs, not on the app).
  const obtained = (status: number): boolean => status === 200 || status === 304;
  page.on("response", (r) => {
    const m = /\/fonts\/([\w-]+\.(?:ttf|otf))$/.exec(r.url());
    if (m?.[1]) fonts.push(obtained(r.status()) ? `ok ${m[1]}` : `${r.status()} ${m[1]}`);
  });
  await openWorkbench(page);
  // The small Latin set, at startup.
  await expect
    .poll(() => fonts)
    .toEqual(
      expect.arrayContaining([
        "ok LiberationSans-Regular.ttf",
        "ok LiberationSerif-Regular.ttf",
        "ok LiberationMono-Regular.ttf",
      ]),
    );

  await page.getByTestId("file-input").setInputFiles({
    name: "titles.dxf",
    mimeType: "application/dxf",
    buffer: Buffer.from(TEXT_DXF),
  });
  await expect(page.getByRole("tab", { name: "titles.dxf" })).toBeVisible();
  await expect.poll(() => entities(page)).toBe(2);
  // The bold serif face is fetched once the drawing asks for it; nothing else is.
  await expect.poll(() => fonts).toContain("ok LiberationSerif-Bold.ttf");
  expect(fonts.every((f) => f.startsWith("ok "))).toBe(true);
  expect(fonts.some((f) => /Noto/.test(f))).toBe(false);

  // The engine reports the registered fonts.
  await typeCommand(page, "fonts.list");
  await expect(history(page)).toContainText(/Fonts: BidCad Stroke, (\d{2,}) registered/);
  expect(problems).toEqual([]);
});

const SHAPE_FONT = "bidcad-e2e.shx";

/**
 * A synthetic compiled shape font, from the documented layout: the header line, `first, last, count`, the
 * index of `(shape number, length)` and the definitions (a name, then the specification bytes). Its `A` is a
 * zigzag eight teeth wide (48 units for a capital height of 6), unlike any built-in glyph.
 */
function shapeFont(): Buffer {
  const le16 = (n: number) => [n & 0xff, n >> 8];
  const signature = [0x41, 0x75, 0x74, 0x6f, 0x43, 0x41, 0x44, 0x2d, 0x38, 0x36, 0x20];
  const info = [...Buffer.from("BidCad e2e"), 0, 6, 2, 0, 0];
  const zigzag = [0, ...Array.from({ length: 8 }, () => [0x63, 0x6d]).flat(), 0];
  const shapes: Array<[number, number[]]> = [
    [0, info],
    [65, zigzag],
  ];
  return Buffer.from([
    ...signature,
    ...Buffer.from("shapes 1.0\r\n\x1a"),
    ...le16(0),
    ...le16(65),
    ...le16(shapes.length),
    ...shapes.flatMap(([code, def]) => [...le16(code), ...le16(def.length)]),
    ...shapes.flatMap(([, def]) => def),
  ]);
}

/** A synthetic drawing: a text style in the shape font and a TEXT in it. */
const SHAPE_DXF = [
  ["0", "SECTION", "2", "TABLES", "0", "TABLE", "2", "STYLE", "70", "1"],
  ["0", "STYLE", "2", "SHAPES", "70", "0", "40", "0.0", "41", "1.0", "50", "0.0", "71", "0", "42", "10.0"],
  ["3", SHAPE_FONT, "4", "", "0", "ENDTAB", "0", "ENDSEC"],
  ["0", "SECTION", "2", "ENTITIES"],
  ["0", "TEXT", "8", "0", "10", "0.0", "20", "0.0", "30", "0.0", "40", "10.0", "1", "AAA", "7", "SHAPES"],
  ["0", "ENDSEC", "0", "EOF", ""],
]
  .flat()
  .join("\n");

async function openShapeDrawing(page: Page): Promise<void> {
  await page.getByTestId("file-input").setInputFiles({
    name: "shapes.dxf",
    mimeType: "application/dxf",
    buffer: Buffer.from(SHAPE_DXF),
  });
  await expect(page.getByRole("tab", { name: "shapes.dxf" })).toBeVisible();
  await expect.poll(() => entities(page)).toBe(1);
}

/** How the Fonts manager says the drawing's shape font is drawn (`available` or `missing`). */
async function shapeFontState(page: Page): Promise<string | null> {
  await clickMenu(page, ["Format", "Fonts..."]);
  const dialog = await dialogReady(page, "Fonts");
  const state = await dialog.locator(`li[data-font="${SHAPE_FONT}"]`).getAttribute("data-state");
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  return state;
}

test("a drawing in a missing shape font says so, and draws with the font once the person adds it", async ({
  page,
}) => {
  test.setTimeout(120_000);
  const problems: string[] = [];
  page.on("pageerror", (e) => problems.push(e.message));
  page.on("console", (m) => {
    if (isConsoleError(m)) problems.push(m.text());
  });
  await openWorkbench(page);
  await openShapeDrawing(page);

  // Once per drawing: the fonts nothing can draw.
  const notice = page.getByTestId("fonts-notice");
  await expect(notice).toContainText(SHAPE_FONT, { timeout: 15_000 });
  const before = await canvasHost(page).screenshot();

  await notice.getByRole("button", { name: "Fonts..." }).click();
  const dialog = await dialogReady(page, "Fonts");
  const row = dialog.locator(`li[data-font="${SHAPE_FONT}"]`);
  await expect(row).toHaveAttribute("data-state", "missing");
  await expect(row).toContainText("Missing: drawn with BidCad Stroke");

  // The font file joins this browser's library and the engine draws the text with it.
  const revision = Number(await canvasHost(page).getAttribute("data-revision"));
  await dialog.getByLabel("Font files").setInputFiles({
    name: SHAPE_FONT,
    mimeType: "application/octet-stream",
    buffer: shapeFont(),
  });
  await expect(dialog.getByRole("status")).toContainText(`Fonts added: ${SHAPE_FONT}.`);
  await expect(row).toHaveAttribute("data-state", "available");
  await dialog.getByRole("tab", { name: "Your Fonts" }).click();
  await expect(dialog.locator(`li[data-font="${SHAPE_FONT}"]`)).toContainText("Shape font");
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect
    .poll(async () => Number(await canvasHost(page).getAttribute("data-revision")))
    .toBeGreaterThan(revision);
  await expect.poll(async () => (await canvasHost(page).screenshot()).equals(before)).toBe(false);
  expect(await shapeFontState(page)).toBe("available");

  // Kept in this browser: after a reload the drawing finds it at once, and no notice comes.
  await page.reload();
  await expect(canvasHost(page)).toHaveAttribute("data-engine", "ready", { timeout: 45_000 });
  await openShapeDrawing(page);
  await page.waitForTimeout(2_500);
  await expect(page.getByTestId("fonts-notice")).toHaveCount(0);
  expect(await shapeFontState(page)).toBe("available");

  // Removed from the library: the text goes back to the built-in font.
  await clickMenu(page, ["Format", "Fonts..."]);
  const again = await dialogReady(page, "Fonts");
  await again.getByRole("tab", { name: "Your Fonts" }).click();
  await again.locator(`li[data-font="${SHAPE_FONT}"]`).getByRole("button", { name: "Remove" }).click();
  await expect(again.getByRole("status")).toContainText(`Removed ${SHAPE_FONT}.`);
  await again.getByRole("tab", { name: "This Drawing" }).click();
  await expect(again.locator(`li[data-font="${SHAPE_FONT}"]`)).toHaveAttribute("data-state", "missing");
  expect(problems).toEqual([]);
});

test("font files dropped with a drawing are added before it opens", async ({ page }) => {
  await openWorkbench(page);
  const font = shapeFont().toString("base64");
  const drawing = Buffer.from(SHAPE_DXF).toString("base64");
  await canvasHost(page).evaluate(
    (host, { font, drawing, name }) => {
      const bytes = (b64: string) => Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
      const data = new DataTransfer();
      data.items.add(new File([bytes(drawing)], "dropped.dxf", { type: "application/dxf" }));
      data.items.add(new File([bytes(font)], name, { type: "application/octet-stream" }));
      host.dispatchEvent(new DragEvent("drop", { dataTransfer: data, bubbles: true, cancelable: true }));
    },
    { font, drawing, name: SHAPE_FONT },
  );
  await expect(page.getByTestId("fonts-notice")).toContainText(`Fonts added: ${SHAPE_FONT}.`);
  await expect(page.getByRole("tab", { name: "dropped.dxf" })).toBeVisible();
  expect(await shapeFontState(page)).toBe("available");
});

test("the Fonts manager fits a phone and a desktop", async ({ page }) => {
  await openWorkbench(page);
  await openShapeDrawing(page);
  await clickMenu(page, ["Format", "Fonts..."]);
  const dialog = await dialogReady(page, "Fonts");
  for (const size of [
    { width: 1440, height: 900 },
    { width: 360, height: 740 },
  ]) {
    await page.setViewportSize(size);
    for (const tab of ["This Drawing", "Your Fonts", "Bundled"]) {
      await dialog.getByRole("tab", { name: tab }).click();
      expect(await dialogProblems(page), `${tab} at ${size.width}x${size.height}`).toEqual([]);
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth + 1)).toBe(
        true,
      );
    }
  }
  await dialog.getByRole("tab", { name: "This Drawing" }).click();
  await expect(dialog.locator(`li[data-font="${SHAPE_FONT}"]`).first()).toBeVisible();
});
