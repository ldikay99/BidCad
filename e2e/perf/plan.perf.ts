// A detailed plan as a person uses it (docs/performance.md, "Plans with very many lines"): opening it,
// panning, zooming from the whole plan into a crowded corner, the cursor over crowded places with a command
// asking for a point, a selection window, an edit; the plan alone and beside the 3D view.
//
// BIDCAD_PERF_DRAWING=<file.dxf> measures a drawing from disk, BIDCAD_PERF_DRAWING=generated a plan of
// 200 000 objects (`perf/gen-dxf.ts`). It has no budgets and does not run unless asked for.

import { basename } from "node:path";
import { type Page, test } from "@playwright/test";
import { generateDxf } from "../../perf/gen-dxf.ts";
import { typeCommand } from "../support/workbench.ts";
import { openMeasured, settledAfter } from "./drive.ts";
import {
  installProbe,
  nextFrames,
  pageNow,
  pageProbe,
  percentile,
  workerFrames,
  workerLongTasks,
  workerPosts,
} from "./probe.ts";
import { loadAverage, Results } from "./results.ts";

const FILE = process.env.BIDCAD_PERF_DRAWING;
const name = FILE && FILE !== "generated" ? basename(FILE) : "plan.dxf";
/** A path, as large files must be, or the generated plan. */
const input = () =>
  FILE === "generated"
    ? {
        name,
        mimeType: "application/dxf",
        buffer: Buffer.from(generateDxf({ entities: 200_000 }).text, "latin1"),
      }
    : (FILE ?? "");
const id = (process.env.BIDCAD_PERF_LABEL ?? name.replace(/\.dxf$/i, "")).toLowerCase();

const f1 = (v: number) => (Number.isFinite(v) ? v.toFixed(1) : "-");

async function report(
  page: Page,
  results: Results,
  name: string,
  from: number,
  to: number,
  load: number,
): Promise<void> {
  const frames = (await workerFrames(page, from)).filter((f) => f.s <= to).map((f) => f.d);
  const tasks = (await workerLongTasks(page, from)).filter((t) => t.s <= to);
  const long = [...tasks].sort((a, b) => b.d - a.d)[0];
  const slow = (await replies(page, from, to)).sort((a, b) => b.ms - a.ms)[0];
  const loaf = (await pageProbe(page)).loaf.filter((l) => l.t >= from && l.t <= to).map((l) => l.duration);
  results.add(
    `plan.${id}.${name}.frame.p95.ms`,
    percentile(frames, 95),
    load,
    `${frames.length} frames, p50 ${f1(percentile(frames, 50))}, max ${f1(Math.max(0, ...frames))}; ` +
      `${tasks.length} worker tasks over 20 ms, longest ${f1(long?.d ?? 0)} (${long?.kind ?? "none"}); page frames over 50 ms: ${loaf.length}, longest ${f1(Math.max(0, ...loaf))}; ` +
      `slowest answer ${slow ? `${f1(slow.ms)} ${slow.method}` : "-"}`,
  );
}

/** Every request between `from` and `to` and how long its answer took. */
async function replies(page: Page, from: number, to: number): Promise<{ method: string; ms: number }[]> {
  const posts = await workerPosts(page, from);
  const back = new Map(posts.filter((p) => p.type === "response").map((p) => [p.id, p.t]));
  return posts
    .filter((p) => p.type === "request" && p.t <= to && back.has(p.id))
    .map((p) => ({ method: p.method ?? "?", ms: (back.get(p.id) ?? p.t) - p.t }));
}

/** Requests of `method` between `from` and `to`: how long the worker took to answer each. */
async function answers(page: Page, from: number, to: number, method: RegExp): Promise<number[]> {
  return (await replies(page, from, to)).filter((r) => method.test(r.method)).map((r) => r.ms);
}

async function moves(page: Page, results: Results, prefix: string, load: number): Promise<void> {
  const box = await page.locator("canvas#bc-canvas").boundingBox();
  if (box === null) throw new Error("no canvas");
  const split = prefix !== "";
  const c = { x: box.x + box.width * (split ? 0.25 : 0.5), y: box.y + box.height * 0.5 };
  const step = async (name: string, act: () => Promise<void>) => {
    const from = await pageNow(page);
    await act();
    const to = await pageNow(page);
    await report(page, results, prefix + name, from, to, load);
    const rest = await settledAfter(page, to, 1_000, 120_000);
    await report(page, results, `${prefix + name}.rest`, to, to + rest + 1, load);
    results.add(`plan.${id}.${prefix}${name}.settled.ms`, rest, load);
    return [from, to] as const;
  };
  const pan = async () => {
    await page.mouse.move(c.x, c.y);
    await page.mouse.down({ button: "middle" });
    for (let i = 0; i < 60; i += 1) {
      const a = (i / 60) * Math.PI * 2;
      await page.mouse.move(c.x + Math.sin(a) * 160, c.y + (1 - Math.cos(a)) * 80);
      await nextFrames(page);
    }
    await page.mouse.up({ button: "middle" });
  };
  const zoom = (steps: number, dy: number) => async () => {
    await page.mouse.move(c.x + 40, c.y + 20);
    for (let i = 0; i < steps; i += 1) {
      await page.mouse.wheel(0, dy);
      await nextFrames(page, 2);
    }
  };
  await step("pan.far", pan);
  await step("zoom.in", zoom(24, -120));
  await step("pan.near", pan);
  await step("zoom.out", zoom(24, 120));
}

test(`plan ${name}`, async ({ page }) => {
  test.skip(FILE === undefined, "set BIDCAD_PERF_DRAWING");
  test.setTimeout(20 * 60_000);
  const load = loadAverage();
  const results = new Results(`plan-${id}`);
  await installProbe(page);
  await openMeasured(page);
  await page.getByTestId("file-input").setInputFiles(input());
  const t0 = (await pageProbe(page)).changes.at(-1) ?? (await pageNow(page));
  const opened = async () => {
    const posts = await workerPosts(page, t0);
    const q = posts.find((p) => p.type === "request" && p.method === "doc.open");
    return posts.find((p) => p.type === "response" && p.id === q?.id)?.t;
  };
  let reply = await opened();
  while (reply === undefined) {
    await page.waitForTimeout(100);
    reply = await opened();
  }
  results.add(`plan.${id}.open.reply.ms`, reply - t0, load);
  const settled = await settledAfter(page, t0, 1_500);
  const frames = await workerFrames(page, reply);
  results.add(`plan.${id}.open.frame.ms`, (frames[0] ? frames[0].s + frames[0].d : Number.NaN) - t0, load);
  results.add(`plan.${id}.open.settled.ms`, settled, load);
  await report(page, results, "open", reply, t0 + settled + 1, load);
  const heap =
    (await pageProbe(page)).msgs.filter((m) => m.type === "frame" && m.heapBytes).at(-1)?.heapBytes ??
    Number.NaN;
  results.add(`plan.${id}.memory.wasm.bytes`, heap, load);
  if (process.env.BIDCAD_PERF_SHOTS)
    await page.screenshot({ path: `${process.env.BIDCAD_PERF_SHOTS}/${id}-open.png` });

  await moves(page, results, "", load);

  // The cursor over crowded places: first idle (hover), then with LINE asking for a point (snap).
  const box = await page.locator("canvas#bc-canvas").boundingBox();
  if (box === null) throw new Error("no canvas");
  const wander = async (name: string) => {
    const from = await pageNow(page);
    for (let i = 0; i < 120; i += 1) {
      const a = i * 0.61;
      const r = (i / 120) * 0.4;
      await page.mouse.move(
        box.x + box.width * (0.5 + r * Math.cos(a)),
        box.y + box.height * (0.5 + r * Math.sin(a)),
      );
      await nextFrames(page);
    }
    const to = await pageNow(page);
    const ms = await answers(page, from, to, /pointer/);
    results.add(
      `plan.${id}.cursor.${name}.p95.ms`,
      percentile(ms, 95),
      load,
      `${ms.length} moves, p50 ${f1(percentile(ms, 50))}, max ${f1(Math.max(0, ...ms))}`,
    );
    await report(page, results, `cursor.${name}`, from, to, load);
  };
  await wander("hover");
  await typeCommand(page, "line");
  await page.mouse.click(box.x + box.width * 0.5, box.y + box.height * 0.5);
  await wander("snap");
  const e0 = await pageNow(page);
  await page.mouse.click(box.x + box.width * 0.6, box.y + box.height * 0.4);
  await settledAfter(page, e0, 700);
  await report(page, results, "edit", e0, await pageNow(page), load);
  await page.keyboard.press("Escape");

  // A window over most of the plan, then a pan with everything selected.
  await nextFrames(page, 10);
  const s0 = await pageNow(page);
  await page.mouse.click(box.x + box.width * 0.9, box.y + box.height * 0.1);
  await page.mouse.move(box.x + box.width * 0.5, box.y + box.height * 0.5, { steps: 5 });
  await page.mouse.click(box.x + box.width * 0.1, box.y + box.height * 0.9);
  await settledAfter(page, s0, 700);
  await report(page, results, "select", s0, await pageNow(page), load);
  if (process.env.BIDCAD_PERF_SHOTS)
    await page.screenshot({ path: `${process.env.BIDCAD_PERF_SHOTS}/${id}-selected.png` });
  await page.keyboard.press("Escape");

  if (process.env.BIDCAD_PERF_SPLIT) {
    const d0 = await pageNow(page);
    await page.getByText("2D+3D", { exact: true }).first().click();
    results.add(`plan.${id}.split.settled.ms`, await settledAfter(page, d0, 3_000), load);
    if (process.env.BIDCAD_PERF_SHOTS)
      await page.screenshot({ path: `${process.env.BIDCAD_PERF_SHOTS}/${id}-split.png` });
    await moves(page, results, "split.", load);
  }
});
