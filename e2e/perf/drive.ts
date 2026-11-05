// Driving the production workbench for measurements: open a drawing, run a command and time each step
// from the user's input (page clock) to the engine starting on it, to the engine's answer and to the end of
// the first frame that shows the result (worker clock, the same epoch milliseconds).

import { expect, type Page } from "@playwright/test";
import { canvasHost, commandLine } from "../support/workbench.ts";
import { type Frame, pageProbe, workerFrames, workerLongTasks, workerPosts } from "./probe.ts";

/** Opens the workbench and waits for the engine and for the renderer's first drawn frame. */
export async function openMeasured(page: Page): Promise<void> {
  await page.goto("/");
  await expect(canvasHost(page)).toHaveAttribute("data-engine", "ready", { timeout: 60_000 });
  await expect.poll(async () => (await workerFrames(page)).length, { timeout: 60_000 }).toBeGreaterThan(0);
}

/** Polls `get` until it returns a value (not `undefined`) and returns it. */
async function until<T>(get: () => Promise<T | undefined>, timeout: number): Promise<T> {
  let value: T | undefined;
  await expect
    .poll(
      async () => {
        value = await get();
        return value !== undefined;
      },
      { timeout },
    )
    .toBe(true);
  if (value === undefined) throw new Error("no value");
  return value;
}

/** The time the canvas host's `name` attribute became `value` at or after `since`, waiting for it. */
export async function attrAt(
  page: Page,
  name: string,
  value: string,
  since: number,
  timeout = 120_000,
): Promise<number> {
  return until(
    async () =>
      (await pageProbe(page)).attrs.find((a) => a.t >= since && a.name === name && a.value === value)?.t,
    timeout,
  );
}

/** The first worker message of `type` the page received at or after `since`, waiting for it. */
export async function messageAt(page: Page, type: string, since: number, timeout = 120_000): Promise<number> {
  return until(
    async () => (await pageProbe(page)).msgs.find((m) => m.t >= since && m.type === type)?.t,
    timeout,
  );
}

export interface StepTimes {
  /** Input to the worker starting to handle the request (main-thread work and messaging). */
  readonly handoff: number;
  /** Input to the worker posting its answer. */
  readonly reply: number;
  /** Input to the end of the first frame drawn once the answer was ready (the result on screen). */
  readonly frame: number;
}

/**
 * Times one step that began at `t0` (page clock): the first request the worker started after it whose
 * method passes `wanted`, that request's response, and the first drawn frame that ended at or after the
 * response (a frame drawn in the same task as the answer counts: the worker may draw before it returns).
 */
export async function stepAfter(
  page: Page,
  t0: number,
  wanted: (method: string) => boolean,
  timeout = 120_000,
): Promise<StepTimes> {
  const request = await until(
    async () => (await workerPosts(page, t0)).find((p) => p.type === "request" && wanted(p.method ?? "")),
    timeout,
  );
  const reply = await until(
    async () =>
      (await workerPosts(page, request.t)).find((p) => p.type === "response" && p.id === request.id)?.t,
    timeout,
  );
  const frame = await until<Frame>(
    async () => (await workerFrames(page, t0)).find((f) => f.s + f.d >= reply),
    timeout,
  );
  return { handoff: request.t - t0, reply: reply - t0, frame: frame.s + frame.d - t0 };
}

/**
 * Waits until neither the worker (tasks of 20 ms or more) nor the main thread (animation frames of 50 ms or
 * more) has been busy for `quietMs`, and returns when the last busy stretch since `t0` ended, relative to
 * `t0` (0 when nothing was busy). After an open this covers the work that follows the first frame (the
 * crash-recovery snapshot, index builds): the drawing is usable only then.
 */
export async function settledAfter(
  page: Page,
  t0: number,
  quietMs = 1_500,
  timeout = 180_000,
): Promise<number> {
  return until(async () => {
    const [tasks, probe, now] = await Promise.all([
      workerLongTasks(page, t0),
      pageProbe(page),
      page.evaluate(() => performance.timeOrigin + performance.now()),
    ]);
    const ends = [
      t0,
      ...tasks.map((t) => t.s + t.d),
      ...probe.loaf.filter((l) => l.t >= t0).map((l) => l.t + l.duration),
    ];
    const last = Math.max(...ends);
    return now - last >= quietMs ? last - t0 : undefined;
  }, timeout);
}

/** Opens `text` as `name` through the file input; times from the input's change event. */
export async function openDrawing(
  page: Page,
  name: string,
  text: string,
  entities: number,
): Promise<StepTimes & { t0: number }> {
  const before = (await pageProbe(page)).changes.length;
  await page.getByTestId("file-input").setInputFiles({
    name,
    mimeType: "application/dxf",
    buffer: Buffer.from(text, "latin1"),
  });
  const t0 = await until(async () => (await pageProbe(page)).changes[before], 30_000);
  await attrAt(page, "data-entities", String(entities), t0, 180_000);
  return { ...(await stepAfter(page, t0, (m) => m === "doc.open", 180_000)), t0 };
}

/**
 * When the renderer had the whole drawing on screen after `since`: the end of the last frame drawn before the
 * first `frame` statistics message counting a new display list (the renderer draws a large drawing piece by
 * piece over several frames and counts the list once it is complete). The statistics arrive with the
 * worker's slow timer, so the frame before them, not the message, marks the moment.
 */
export async function completeAfter(page: Page, since: number, timeout = 180_000): Promise<number> {
  const builds = (m: { listBuilds?: number }) => m.listBuilds ?? 0;
  const before = (await pageProbe(page)).msgs.filter((m) => m.type === "frame" && m.t < since).at(-1);
  const base = before === undefined ? 0 : builds(before);
  const at = await until(
    async () =>
      (await pageProbe(page)).msgs.find((m) => m.type === "frame" && m.t >= since && builds(m) > base)?.t,
    timeout,
  );
  const last = (await workerFrames(page, since)).filter((f) => f.s + f.d <= at).at(-1);
  return last === undefined ? at : last.s + last.d;
}

/** The longest worker task between `from` and `to` that was not a message (the renderer's frames and timers). */
export async function longestFrameTask(
  page: Page,
  from: number,
  to: number,
): Promise<{ ms: number; detail: string }> {
  const tasks = (await workerLongTasks(page, from)).filter((t) => t.s <= to && t.kind !== "message");
  const top = [...tasks].sort((a, b) => b.d - a.d)[0];
  return {
    ms: top?.d ?? 0,
    detail: top
      ? `${tasks.length} frame tasks of 20 ms or more; longest in ${top.kind}`
      : "no frame task of 20 ms or more",
  };
}

/**
 * Types `text` at the command line, presses Enter and times that Enter until the canvas host shows a new
 * revision and the renderer drew it (for changes that add no entity, such as a layer turned off).
 */
export async function timedRevision(page: Page, text: string): Promise<StepTimes> {
  const input = commandLine(page);
  if (!(await input.evaluate((el) => el === document.activeElement))) await input.click();
  if (text) await page.keyboard.type(text);
  const before =
    (await pageProbe(page)).attrs.filter((a) => a.name === "data-revision").at(-1)?.value ?? null;
  await page.keyboard.press("Enter");
  const t0 = await lastKey(page, "Enter");
  await until(
    async () =>
      (await pageProbe(page)).attrs.find((a) => a.t >= t0 && a.name === "data-revision" && a.value !== before)
        ?.t,
    120_000,
  );
  return stepAfter(page, t0, (m) => m.startsWith("cmd."));
}

/** The time of the last key press named `key` (on the page clock). */
export async function lastKey(page: Page, key: string): Promise<number> {
  const keys = (await pageProbe(page)).keys.filter((k) => k.key === key);
  return keys[keys.length - 1]?.t ?? Number.NaN;
}

/**
 * Types `text` at the command line, presses Enter and times that Enter until the canvas host shows
 * `entities` entities and the renderer drew the result.
 */
export async function timedEnter(page: Page, text: string, entities: number): Promise<StepTimes> {
  const input = commandLine(page);
  if (!(await input.evaluate((el) => el === document.activeElement))) await input.click();
  if (text) await page.keyboard.type(text);
  await page.keyboard.press("Enter");
  const t0 = await lastKey(page, "Enter");
  await attrAt(page, "data-entities", String(entities), t0);
  // The command line sends its input as a `cmd.*` request (pointer and resize requests are not it).
  return stepAfter(page, t0, (m) => m.startsWith("cmd."));
}
