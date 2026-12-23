// Shared helpers of the QA-2 responsive-layout specs (e2e/specs/qa2). Every spec there asserts the EXPECTED
// behaviour of a responsive or touch defect found by the responsive QA pass (docs/qa/qa-2-responsive.md) and
// is registered with `bug(...)`, which is `test.fixme` by default: the suite stays green while the defect is
// tracked. Set QA2_RUN_FIXME=1 to run them for real (they must fail until the named issue is fixed); change
// `bug` to `test` when it is. Specs that already hold on the current build use plain `test` as guards.
import { expect, type Locator, type Page, test } from "@playwright/test";
import {
  canvasHost,
  DIALOG_LOADING_TIMEOUT_MS,
  ENGINE_READY_TIMEOUT_MS,
  waitForEngineReady,
} from "./workbench.ts";

export { DIALOG_LOADING_TIMEOUT_MS };

export const bug = process.env.QA2_RUN_FIXME === "1" ? test : test.fixme;

export interface Size {
  readonly width: number;
  readonly height: number;
}

export interface Breakpoint extends Size {
  readonly id: string;
  readonly label: string;
  /** Does the current build satisfy the basic layout contract here? (flip to true as Q.10 lands). */
  readonly holds: boolean;
  /** Do dialogs fit this viewport on the current build? */
  readonly dialogsHold: boolean;
}

/**
 * The viewports the product must work at. `zoom-200` is a 1440x900 window at 200 % browser zoom (720x450 CSS
 * pixels); a 2x display at 1440x900 has the same CSS size as the laptop breakpoints and needs no row.
 */
export const BREAKPOINTS: readonly Breakpoint[] = [
  { id: "phone", label: "phone portrait", width: 360, height: 740, holds: true, dialogsHold: true },
  {
    id: "phone-landscape",
    label: "phone landscape",
    width: 740,
    height: 360,
    holds: true,
    dialogsHold: false,
  },
  {
    id: "tablet-portrait",
    label: "tablet portrait",
    width: 768,
    height: 1024,
    holds: true,
    dialogsHold: true,
  },
  {
    id: "tablet-landscape",
    label: "tablet landscape",
    width: 1024,
    height: 768,
    holds: true,
    dialogsHold: true,
  },
  { id: "laptop", label: "small laptop", width: 1280, height: 720, holds: true, dialogsHold: true },
  { id: "laptop-1366", label: "laptop 1366", width: 1366, height: 768, holds: true, dialogsHold: true },
  { id: "desktop-1080", label: "desktop 1080p", width: 1920, height: 1080, holds: true, dialogsHold: true },
  { id: "desktop-1440", label: "desktop 1440p", width: 2560, height: 1440, holds: true, dialogsHold: true },
  { id: "zoom-200", label: "browser zoom 200 %", width: 720, height: 450, holds: true, dialogsHold: false },
];

/** Opens the workbench at the given size, once the engine and its first drawing are ready. */
export async function openAt(page: Page, size: Size): Promise<void> {
  await page.setViewportSize({ width: size.width, height: size.height });
  await page.goto("/");
  await waitForEngineReady(page);
  // The first drawing is a tab on wide screens and the name on the "Drawings" dropdown on narrow ones.
  await expect(
    page
      .getByRole("tab", { name: /^Drawing\d+$/ })
      .or(page.getByRole("button", { name: /^Drawings$/ }).filter({ hasText: /\d/ })),
  ).toBeVisible({ timeout: ENGINE_READY_TIMEOUT_MS });
  // The toolbars, menus and status bar fill in when the engine's command registry arrives; the layout is only
  // final after that (a measurement taken earlier reads a narrower shell). Undo exists once it has.
  await expect(page.getByText(/^Waiting for the drawing engine…$/)).toHaveCount(0, {
    timeout: ENGINE_READY_TIMEOUT_MS,
  });
  await expect(page.getByRole("button", { name: /^Undo$/ })).toBeVisible({
    timeout: ENGINE_READY_TIMEOUT_MS,
  });
}

/** The command line. */
export function commandInput(page: Page): Locator {
  return page.getByRole("textbox", { name: /^Command line$/ });
}

export interface Rect {
  readonly x: number;
  readonly y: number;
  readonly right: number;
  readonly bottom: number;
  readonly width: number;
  readonly height: number;
}

export async function rectOf(locator: Locator, timeout?: number): Promise<Rect> {
  return locator.evaluate(
    (el) => {
      const b = el.getBoundingClientRect();
      return { x: b.x, y: b.y, right: b.right, bottom: b.bottom, width: b.width, height: b.height };
    },
    undefined,
    timeout === undefined ? {} : { timeout },
  );
}

/** Is the whole box inside the viewport (a pixel of tolerance)? */
export function insideViewport(box: Rect, size: Size): boolean {
  return box.x >= -1 && box.y >= -1 && box.right <= size.width + 1 && box.bottom <= size.height + 1;
}

export function viewportOf(page: Page): Size {
  const size = page.viewportSize();
  if (size === null) throw new Error("the page has no viewport");
  return size;
}

/**
 * The shell rows (menu bar row, quick access, file tabs, status bar) and the document that are wider than
 * the viewport: the layout was computed for a wider screen and is cut off, or the page scrolls sideways.
 */
export async function overflowingRows(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const vw = window.innerWidth;
    const rows: Array<[string, Element | null]> = [
      ["header", document.querySelector("header")],
      ["quick access toolbar", document.querySelector('[role="toolbar"]')],
      ["file tabs", document.querySelector('[role="tablist"]')?.parentElement ?? null],
      ["footer", document.querySelector("footer")],
      ["canvas row", document.querySelector("main")?.parentElement ?? null],
    ];
    const out: string[] = [];
    for (const [name, el] of rows) {
      const width = el?.getBoundingClientRect().width ?? 0;
      if (width > vw + 1) out.push(`${name} is ${Math.round(width)} px wide in a ${vw} px viewport`);
    }
    const doc = document.documentElement;
    if (doc.scrollWidth > vw + 1) out.push(`the page scrolls sideways (${doc.scrollWidth} > ${vw})`);
    return out;
  });
}

/**
 * Interactive controls that stick out of the viewport and that nothing can scroll into view (controls inside
 * a scrolling container that is itself on screen are fine: a person can scroll to them).
 */
export async function clippedControls(page: Page, scope = "body"): Promise<string[]> {
  return page.evaluate((scopeSelector) => {
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const selector =
      'button, [role="menuitem"], [role="tab"], [role="switch"], [role="checkbox"], [role="combobox"], input:not([type="file"]), select, a[href]';
    const out: string[] = [];
    for (const el of (document.querySelector(scopeSelector) ?? document.body).querySelectorAll(selector)) {
      const style = getComputedStyle(el);
      if (style.visibility === "hidden" || style.display === "none") continue;
      const b = el.getBoundingClientRect();
      if (b.width < 2 || b.height < 2) continue;
      if (b.left >= -1 && b.top >= -1 && b.right <= vw + 1 && b.bottom <= vh + 1) continue;
      let scrollable = false;
      for (let a = el.parentElement; a !== null && a !== document.body; a = a.parentElement) {
        const s = getComputedStyle(a);
        const scrolls = /(auto|scroll)/.test(s.overflowX) || /(auto|scroll)/.test(s.overflowY);
        const r = a.getBoundingClientRect();
        if (scrolls && r.left >= -1 && r.top >= -1 && r.right <= vw + 1 && r.bottom <= vh + 1) {
          scrollable = true;
          break;
        }
      }
      if (scrollable) continue;
      const name = (el.getAttribute("aria-label") ?? el.textContent ?? el.tagName).trim().slice(0, 28);
      out.push(
        `${name} (${Math.round(b.left)}..${Math.round(b.right)} x ${Math.round(b.top)}..${Math.round(b.bottom)})`,
      );
    }
    return out;
  }, scope);
}

/**
 * The part of the canvas above the command line, inside the viewport: what a person can actually draw on.
 * The command panel is the box around the command history and the command line input.
 */
export async function drawableCanvas(page: Page): Promise<{ width: number; height: number }> {
  const size = viewportOf(page);
  const host = await rectOf(canvasHost(page));
  const input = await rectOf(commandInput(page));
  const history = page.getByRole("log", { name: /^Command history$/ });
  const historyTop = (await history.count()) > 0 ? (await rectOf(history.first())).y : input.y;
  const panelTop = Math.min(historyTop, input.y);
  const bottom = Math.min(host.bottom, size.height, Math.max(host.y, panelTop));
  const right = Math.min(host.right, size.width);
  return {
    width: Math.max(0, right - Math.max(host.x, 0)),
    height: Math.max(0, bottom - Math.max(host.y, 0)),
  };
}

/**
 * Is `target` fully on screen, either at once or after pressing one of the on-screen buttons whose name
 * matches `opener` (a drawer, a "more" menu, a hamburger)? Layout fixes may choose any such pattern: the spec
 * only requires that a person can reach the control. Returns a description of what is wrong, or null.
 */
export async function reachable(page: Page, target: Locator, opener: RegExp): Promise<string | null> {
  const size = viewportOf(page);
  // A drawer that is closing can vanish between the visibility check and the measurement: that is "not on screen".
  const on = async (): Promise<boolean> => {
    try {
      return (
        (await target.count()) > 0 &&
        (await target.first().isVisible()) &&
        insideViewport(await rectOf(target.first(), 1_000), size)
      );
    } catch {
      return false;
    }
  };
  if (await on()) return null;
  const buttons = page.getByRole("button", { name: opener });
  const count = await buttons.count();
  for (let i = 0; i < count; i++) {
    const button = buttons.nth(i);
    if (!(await button.isVisible()) || !insideViewport(await rectOf(button), size)) continue;
    await button.click();
    // A drawer slides in: give the browser a moment to finish placing it (WebKit paints the first frame late).
    for (let waited = 0; waited < 1_500; waited += 100) {
      if (await on()) return null;
      await page.waitForTimeout(100);
    }
    // Another drawer opened: a person closes it and tries the next button.
    await closeDialogs(page);
  }
  return "not inside the viewport, and no on-screen button reveals it";
}

/** Two-finger and one-finger touch input through the browser's touch events (Chromium only). */
export interface TouchPoint {
  readonly x: number;
  readonly y: number;
}

export async function newTouch(page: Page) {
  const cdp = await page.context().newCDPSession(page);
  const send = async (type: "touchStart" | "touchMove" | "touchEnd", points: readonly TouchPoint[]) => {
    await cdp.send("Input.dispatchTouchEvent", {
      type,
      touchPoints: points.map((p, id) => ({ x: p.x, y: p.y, id })),
    });
  };
  return {
    start: (points: readonly TouchPoint[]) => send("touchStart", points),
    move: (points: readonly TouchPoint[]) => send("touchMove", points),
    end: () => send("touchEnd", []),
    dispose: () => cdp.detach(),
  };
}

/** The engine's view of the drawing from the overlay layer: centre, world units per pixel, canvas size. */
export async function viewState(page: Page): Promise<{ cx: number; cy: number; pixelSize: number }> {
  const overlays = page.getByTestId("canvas-overlays");
  await expect(overlays).toHaveAttribute("data-view", /,/);
  const [cx, cy, pixelSize] = ((await overlays.getAttribute("data-view")) ?? "").split(",").map(Number);
  return { cx: cx ?? 0, cy: cy ?? 0, pixelSize: pixelSize ?? 1 };
}

/** Resizes the window and waits until the page has laid itself out for the new size (two frames). */
export async function resizeTo(page: Page, size: Size): Promise<void> {
  await page.setViewportSize({ width: size.width, height: size.height });
  await page.evaluate(
    () => new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => done()))),
  );
}

/** Opens `Menu > Item > ...` by accessible names (exact), like a person clicking through (desktop-size window). */
export async function clickMenu(page: Page, path: readonly string[]): Promise<void> {
  const [menu, ...items] = path;
  if (menu === undefined) throw new Error("empty menu path");
  await page.getByRole("menubar").getByRole("menuitem", { name: menu, exact: true }).click();
  for (const [i, item] of items.entries()) {
    const entry = page.getByRole("menu").last().getByRole("menuitem", { name: item, exact: true });
    if (i < items.length - 1) await entry.hover();
    else await entry.click();
  }
}

/**
 * Waits for a dialog and for its engine-fed content ("Loading…" gone). The dialog itself may be a chunk loaded
 * on first use, so it gets the same allowance to appear.
 */
export async function dialogReady(page: Page, name: string | RegExp): Promise<Locator> {
  const dialog = page.getByRole("dialog", { name });
  await expect(dialog).toBeVisible({ timeout: DIALOG_LOADING_TIMEOUT_MS });
  await expect(dialog.getByText(/^Loading…$/)).toHaveCount(0, {
    timeout: DIALOG_LOADING_TIMEOUT_MS,
  });
  return dialog;
}

/**
 * Waits until every finite CSS animation has finished. A dialog that turns into a bottom sheet when the window
 * shrinks slides in from below the viewport; measuring it mid-slide (the slide outlasts two frames when the
 * machine is busy) reports a box that is off screen. Endless animations (spinners) are not waited for.
 */
export async function settleAnimations(page: Page): Promise<void> {
  await page.evaluate(() =>
    Promise.all(
      document
        .getAnimations()
        .filter((a) => Number.isFinite(a.effect?.getComputedTiming().endTime ?? Number.POSITIVE_INFINITY))
        .map((a) => a.finished.catch(() => undefined)),
    ),
  );
}

/** Why a dialog does not fit the viewport (empty when it does): its box, and the buttons nothing can scroll to. */
export async function dialogProblems(page: Page): Promise<string[]> {
  await settleAnimations(page);
  const size = viewportOf(page);
  const dialog = page.getByRole("dialog").last();
  const box = await rectOf(dialog);
  const problems: string[] = [];
  if (!insideViewport(box, size)) {
    problems.push(
      `dialog box ${Math.round(box.x)},${Math.round(box.y)} ${Math.round(box.width)}x${Math.round(box.height)} leaves the ${size.width}x${size.height} viewport`,
    );
  }
  problems.push(...(await clippedControls(page, '[role="dialog"]')).map((c) => `unreachable control ${c}`));
  return problems;
}

/** Closes whatever dialog is open (Escape; some need a second press). */
export async function closeDialogs(page: Page): Promise<void> {
  for (let i = 0; i < 3 && (await page.getByRole("dialog").count()) > 0; i++) {
    await page.keyboard.press("Escape");
    await page
      .getByRole("dialog")
      .first()
      .waitFor({ state: "hidden", timeout: 1_000 })
      .catch(() => undefined);
  }
}

/**
 * Waits until the Properties palette says `text` (for example "1 object selected"). Where the palettes are a
 * drawer (below 1100 px) it opens the drawer to read it and closes it again, so the canvas is free to tap.
 */
export async function expectPropertiesText(page: Page, text: string): Promise<void> {
  const region = page.getByRole("region", { name: /^Properties$/ });
  if ((await region.count()) === 0) {
    await page.getByRole("button", { name: /^Properties$/ }).click();
    await expect(region).toContainText(text);
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog")).toHaveCount(0);
    return;
  }
  await expect(region).toContainText(text);
}
