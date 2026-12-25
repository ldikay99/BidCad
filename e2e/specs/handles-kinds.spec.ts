// The handle on each kind of thing: numbers and copies, doors and walls, cameras, several at once, what is
// drawn in the plan, a finger on a tablet, and the switch that says what it is for.
import { expect as base, type Page, test } from "@playwright/test";
import { clickAt, screenPoint } from "../support/canvas.ts";
import {
  ARROW,
  arrow,
  grab,
  isAt,
  onRing,
  type Point,
  pull,
  run,
  seen,
  selected,
  show,
  watch,
} from "../support/handle.ts";
import { overlaps } from "../support/overlaps.ts";
import { insideViewport, newTouch, rectOf } from "../support/qa2.ts";
import { entities, openWorkbench, typeCommand } from "../support/workbench.ts";

/** Without a graphics processor a frame of the 3D view takes seconds on a busy machine. */
const expect = base.configure({ timeout: 40_000 });

const shots = process.env.HANDLE_SHOTS;

test.use({ actionTimeout: 40_000 });

async function shot(page: Page, name: string): Promise<void> {
  if (shots === undefined) return;
  await page.waitForTimeout(2500);
  await page.screenshot({ path: `${shots}/${name}.png` });
}

/** A cupboard of 1 x 0.6 m, 0.9 high, between two pillars far away. */
async function furnished(page: Page): Promise<void> {
  await openWorkbench(page);
  await typeCommand(page, "insunits 6");
  await typeCommand(page, "box 0,0 1,0.6 0.9");
  await typeCommand(page, "box 6,4 6.3,4.3 2.5");
  await typeCommand(page, "box -5,-3.4 -5.3,-3.7 2.5");
  await typeCommand(page, "zoom e");
}

const FOOT: Point = [0.5, 0.3, 0];
const TOP: Point = [0.5, 0.3, 0.9];

/** Chosen in the plan, where nothing is in front of it, and seen in 3D. */
async function choose(page: Page, x: number, y: number): Promise<void> {
  await show(page, "2D drawing");
  await clickAt(page, x, y);
  await selected(page, 1);
  await show(page, "3D view");
}

async function clickOn(page: Page, p: Point, n = 1): Promise<Awaited<ReturnType<typeof seen>>> {
  const s = await seen(page);
  const at = s.at(p);
  await page.mouse.click(at.x, at.y);
  await selected(page, n);
  return s;
}

test("a number is what it moves, a click asks for one, and Alt leaves the original", async ({ page }) => {
  test.setTimeout(420_000);
  const errors = watch(page);
  await furnished(page);
  await show(page, "3D view", true);
  let s = await clickOn(page, TOP);
  const hint = page.getByTestId("handle-hint");
  await grab(page, [arrow(s, FOOT, 0), arrow(s, FOOT, 0, 0.4)]);
  await expect(hint).toHaveAttribute("data-part", "moveX");
  await page.keyboard.type("2.25");
  await expect(hint).toContainText("2.25 m");
  await shot(page, "b1-number");
  await page.keyboard.press("Enter");
  await page.mouse.up();
  await selected(page, 1);
  // From 2.25 to 3.25 now, to the millimetre.
  await show(page, "2D drawing");
  await isAt(page, 2.25, 0.3, true);
  await isAt(page, 3.25, 0.3, true);
  await typeCommand(page, "u");
  await isAt(page, 0, 0.3, true);

  // A click on an arrow, and the number in its field.
  await show(page, "3D view");
  s = await clickOn(page, TOP);
  const y = arrow(s, FOOT, 1);
  await page.mouse.click(y.x, y.y);
  const field = page.getByRole("textbox", { name: "Move along Y" });
  await expect(field).toBeFocused();
  await field.fill("1.5");
  await shot(page, "b2-field");
  await field.press("Enter");
  await expect(field).toHaveCount(0);
  await show(page, "2D drawing");
  await isAt(page, 0.5, 1.5, true);
  await typeCommand(page, "u");

  // Alt drags a copy; one step takes it back.
  await show(page, "3D view");
  s = await clickOn(page, TOP);
  const before = await entities(page);
  await grab(page, [arrow(s, FOOT, 0), arrow(s, FOOT, 0, 1)]);
  await page.keyboard.down("Alt");
  const to = arrow(s, FOOT, 0, 2);
  await page.mouse.move(to.x, to.y, { steps: 4 });
  await expect(hint).toContainText("Copy");
  await shot(page, "b3-copy");
  await page.mouse.up();
  await page.keyboard.up("Alt");
  await expect.poll(() => entities(page)).toBe(before + 1);
  await typeCommand(page, "u");
  await expect.poll(() => entities(page)).toBe(before);
  expect(errors).toEqual([]);
});

test("a door slides in its wall, and a wall takes its corner along", async ({ page }) => {
  test.setTimeout(420_000);
  const errors = watch(page);
  await openWorkbench(page);
  await typeCommand(page, "insunits 6");
  await run(page, "wall", {
    points: [
      [0, 0],
      [6, 0],
    ],
    thickness: 0.2,
    height: 2.5,
  });
  await run(page, "wall", {
    points: [
      [6, 0],
      [6, 4],
    ],
    thickness: 0.2,
    height: 2.5,
  });
  await run(page, "door", { at: [2, 0], width: 0.9 });
  // With room to the right, where the wall goes.
  await typeCommand(page, "zoom w -1,-1 9,5");
  await run(page, "view3d.camera", { eye: [1, -9, 8], target: [3.5, 1.5, 0.5] });
  await show(page, "3D view", true);
  // The door, not the wall it is in.
  let s = await clickOn(page, [2, -0.1, 1]);
  const hint = page.getByTestId("handle-hint");
  await grab(page, [arrow(s, [2, 0, 0], 0), arrow(s, [2, 0, 0], 0, 0.4)]);
  await expect(hint).toHaveAttribute("data-part", "moveX");
  await shot(page, "d1-door");
  await page.keyboard.type("1");
  await page.keyboard.press("Enter");
  await page.mouse.up();
  await selected(page, 1);
  await shot(page, "d2-door-moved");
  await typeCommand(page, "u");

  // The wall to the right goes 1 m farther: the other one is longer then, and they still meet.
  await page.keyboard.press("Escape");
  await selected(page, 0);
  s = await clickOn(page, [6, 2, 2.5]);
  await grab(page, [arrow(s, [6, 2, 0], 0), arrow(s, [6, 2, 0], 0, 0.5)]);
  await expect(hint).toHaveAttribute("data-part", "moveX");
  await page.keyboard.type("1");
  await shot(page, "d3-wall");
  await page.keyboard.press("Enter");
  await page.mouse.up();
  await selected(page, 1);
  await show(page, "2D drawing");
  await isAt(page, 6.9, 2, true);
  await isAt(page, 6.5, 0.1, true);
  await isAt(page, 5.9, 2, false);
  await typeCommand(page, "u");
  await isAt(page, 5.9, 2, true);
  await isAt(page, 6.5, 0.1, false);
  expect(errors).toEqual([]);
});

test("a camera is moved with its picture in sight, and aimed by its target", async ({ page }) => {
  test.setTimeout(420_000);
  const errors = watch(page);
  await furnished(page);
  await run(page, "camera", { from: [2, -3, 1.6], to: [0.5, 0.3, 0.9] });
  await show(page, "3D view", true);
  const s = await seen(page);
  // Chosen in the plan, where nothing is in front of it.
  await show(page, "2D drawing");
  const at = await screenPoint(page, 2, -3);
  await page.mouse.click(at.x, at.y);
  await selected(page, 1);
  await shot(page, "c1-plan");
  await show(page, "3D view");
  await shot(page, "c2-camera");
  const picture = page.getByTestId("camera-picture");
  await grab(page, [arrow(s, [2, -3, 1.6], 0), arrow(s, [2, -3, 1.6], 0, 0.5)]);
  await expect(page.getByTestId("handle-hint")).toHaveAttribute("data-part", "moveX");
  await expect(picture).toBeVisible();
  await shot(page, "c3-camera-moving");
  await page.keyboard.type("1");
  await page.keyboard.press("Enter");
  await page.mouse.up();
  await expect(picture).toHaveCount(0);
  await selected(page, 1);
  await show(page, "2D drawing");
  await isAt(page, 3, -3, true);
  await isAt(page, 2, -3, false);
  await typeCommand(page, "u");
  await isAt(page, 2, -3, true);
  expect(errors).toEqual([]);
});

test("over the plan what is drawn is moved and turned, one step each", async ({ page }) => {
  test.setTimeout(300_000);
  const errors = watch(page);
  await openWorkbench(page);
  await typeCommand(page, "line -100,-50 100,50");
  await page.keyboard.press("Escape");
  await typeCommand(page, "circle 300,200 20");
  await typeCommand(page, "circle -300,-200 20");
  await typeCommand(page, "zoom e");
  await page.keyboard.press("Escape");
  const hold = await screenPoint(page, 60, 30);
  await page.mouse.click(hold.x, hold.y);
  await selected(page, 1);
  await shot(page, "e1-plan");
  const o = await screenPoint(page, 0, 0);
  const d = (await screenPoint(page, 100, 0)).x - o.x;
  await grab(page, [
    { x: o.x + ARROW, y: o.y },
    { x: o.x + ARROW + d / 2, y: o.y },
  ]);
  await expect(page.getByTestId("handle-hint")).toHaveAttribute("data-part", "moveX");
  await shot(page, "e2-plan-moving");
  await page.keyboard.type("100");
  await page.keyboard.press("Enter");
  await page.mouse.up();
  await isAt(page, 100, 0, true);
  await isAt(page, 60, 30, false);
  await typeCommand(page, "u");
  await isAt(page, 60, 30, true);
  expect(errors).toEqual([]);
});

test("a finger takes the handle on a tablet", async ({ page }) => {
  test.setTimeout(300_000);
  const errors = watch(page);
  await furnished(page);
  await show(page, "3D view", true);
  await page.setViewportSize({ width: 1024, height: 768 });
  const s = await clickOn(page, TOP);
  const touch = await newTouch(page);
  // A little beside the arrow, as fingers are.
  const from = arrow(s, FOOT, 0);
  await touch.start([{ x: from.x + 6, y: from.y + 9 }]);
  for (const by of [0.3, 0.8, 1.4, 2]) {
    const p = arrow(s, FOOT, 0, by);
    await touch.move([{ x: p.x + 6, y: p.y + 9 }]);
  }
  // What it says is over the finger, not under it.
  await expect(page.getByTestId("handle-hint")).toContainText("m");
  const said = await rectOf(page.getByTestId("handle-hint"));
  expect(said.y + said.height).toBeLessThan(arrow(s, FOOT, 0, 2).y);
  await shot(page, "g1-finger");
  await touch.end();
  await touch.dispose();
  await selected(page, 1);
  await show(page, "2D drawing");
  await isAt(page, 0.02, 0.3, false);
  await isAt(page, 2.5, 0, true);
  await typeCommand(page, "u");
  await isAt(page, 0, 0.3, true);
  expect(errors).toEqual([]);
});

for (const size of [
  { width: 1280, height: 720 },
  { width: 1366, height: 768 },
  { width: 820, height: 1180 },
]) {
  test(`the switch says what the handle is for at ${size.width} x ${size.height}`, async ({ page }) => {
    test.setTimeout(420_000);
    const errors = watch(page);
    await page.setViewportSize(size);
    await furnished(page);
    await show(page, "3D view", true);
    const s = await clickOn(page, TOP);
    const name = `${size.width}`;
    await shot(page, `f1-all-${name}`);
    const button = page.getByRole("button", { name: /^Handle on the selection: / });
    await button.click();
    const card = page.getByRole("dialog", { name: /Handle on the selection/ });
    await expect(card.getByRole("radio")).toHaveCount(5);
    expect(insideViewport(await rectOf(card), size)).toBe(true);
    await shot(page, `f2-switch-${name}`);
    // Only to turn: the arrow is gone (a ring may cross that place).
    await card.getByRole("radio", { name: "Turn", exact: true }).click();
    await expect(button).toHaveAccessibleName("Handle on the selection: Turn");
    const x = arrow(s, FOOT, 0);
    await page.mouse.move(x.x, x.y);
    await expect(page.locator("[data-testid=handle-hint][data-part=moveX]")).toHaveCount(0);
    const ring = onRing(s, FOOT, 225);
    await page.mouse.move(ring.x, ring.y, { steps: 3 });
    await expect(page.getByTestId("handle-hint")).toHaveAttribute("data-part", "turnZ");
    // By key: sizes, and the side to the right pulled to two metres.
    await page.keyboard.press("Shift+Digit4");
    await expect(button).toHaveAccessibleName("Handle on the selection: Size");
    await shot(page, `f3-sizes-${name}`);
    const side = s.at([1, 0.3, 0.45]);
    await grab(page, [side, s.at([1.4, 0.3, 0.45])]);
    await expect(page.getByTestId("handle-hint")).toHaveAttribute("data-part", "sizeX");
    await page.keyboard.type("2");
    await page.keyboard.press("Enter");
    await page.mouse.up();
    await selected(page, 1);
    await expect(page.getByTestId("handle-hint").filter({ hasText: "m (" })).toHaveCount(0);
    await page.keyboard.press("Shift+Digit5");
    await expect(button).toHaveAccessibleName("Handle on the selection: Everything");
    await show(page, "2D drawing");
    await isAt(page, 2, 0.3, true);
    await isAt(page, 0, 0.3, true);
    await typeCommand(page, "u");
    await isAt(page, 1, 0.3, true);
    await isAt(page, 2, 0.3, false);
    expect(errors).toEqual([]);
  });
}

test("several turn about their common middle", async ({ page }) => {
  test.setTimeout(300_000);
  const errors = watch(page);
  await openWorkbench(page);
  await typeCommand(page, "insunits 6");
  await typeCommand(page, "box -2,-0.3 -1.4,0.3 0.9");
  await typeCommand(page, "box 1.4,-0.3 2,0.3 0.9");
  await typeCommand(page, "zoom w -7,-4 7,4");
  await show(page, "3D view", true);
  await clickOn(page, [-1.7, 0, 0.9]);
  const s = await seen(page);
  const other = s.at([1.7, 0, 0.9]);
  await page.mouse.click(other.x, other.y);
  await selected(page, 2);
  await shot(page, "d4-several");
  await pull(
    page,
    [0, 15, 30, 45, 60, 75, 90].map((a) => onRing(s, [0, 0, 0], 225 + a)),
  );
  await selected(page, 2);
  await show(page, "2D drawing");
  await isAt(page, 0, 2, true);
  await isAt(page, 0, -2, true);
  await isAt(page, 2, 0, false);
  await typeCommand(page, "u");
  await isAt(page, 2, 0, true);
  expect(errors).toEqual([]);
});

test("a lamp and a stop of a route are moved, and the key on the timeline keeps its time", async ({
  page,
}) => {
  test.setTimeout(420_000);
  const errors = watch(page);
  await furnished(page);
  await run(page, "light", { kind: "point", at: [3, 0, 2] });
  await run(page, "model3d.tour.new", {
    stops: [
      { from: [-3, -1, 1.6], to: [0.5, 0.3, 0.9], seconds: 4 },
      { from: [0, -3, 1.6], to: [0.5, 0.3, 0.9] },
    ],
  });
  await show(page, "3D view", true);
  let s = await seen(page);
  // A light by itself has no body in the 3D view.
  await choose(page, 3, 0);
  const hint = page.getByTestId("handle-hint");
  await grab(page, [arrow(s, [3, 0, 2], 0), arrow(s, [3, 0, 2], 0, 0.4)]);
  await expect(hint).toHaveAttribute("data-part", "moveX");
  await shot(page, "h1-lamp");
  await page.keyboard.type("1");
  await page.keyboard.press("Enter");
  await page.mouse.up();
  await selected(page, 1);
  await show(page, "2D drawing");
  await isAt(page, 4, 0, true);
  await isAt(page, 3, 0, false);
  await show(page, "3D view");

  await page.getByRole("button", { name: "Animation timeline" }).click();
  const line = page.getByRole("region", { name: "Timeline" });
  const key = line.getByRole("button", { name: /^Key 2, at 0:04/ });
  await expect(key).toBeVisible();
  await line.getByRole("button", { name: /^You look through the camera/ }).click();
  await key.click();
  await shot(page, "h2-stop");
  s = await seen(page);
  await grab(page, [arrow(s, [0, -3, 1.6], 0), arrow(s, [0, -3, 1.6], 0, -0.5)]);
  await expect(hint).toHaveAttribute("data-part", "moveX");
  await expect(page.getByTestId("camera-picture")).toBeVisible();
  // It stands beside the ways to move, not under them.
  expect(await overlaps(page)).toEqual([]);
  await shot(page, "h3-stop-moving");
  await page.keyboard.type("-1");
  await page.keyboard.press("Enter");
  await page.mouse.up();
  await expect(key).toBeVisible();
  await run(page, "model3d.tour.keys", {});
  await expect(page.getByText(/"position":\[-1(\.0)?,-3/).last()).toBeAttached();
  await page.keyboard.press("Control+z");
  await run(page, "model3d.tour.keys", {});
  await expect(page.getByText(/"position":\[0(\.0)?,-3/).last()).toBeAttached();
  expect(errors).toEqual([]);
});
