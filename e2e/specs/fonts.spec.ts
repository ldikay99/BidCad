// Browser fonts: the production build registers the bundled Latin set when the engine starts and,
// once a drawing whose text styles name a sans and a bold serif family is opened, fetches the bold
// serif face it lacks; no console errors on the way.
import { expect, test } from "@playwright/test";
import { isConsoleError } from "../support/console.ts";
import { entities, history, openWorkbench, typeCommand } from "../support/workbench.ts";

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
