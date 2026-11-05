// A large drawing in the production build: open a generated ~20 MB DXF (about 230k entities), the memory
// it takes, frame times while zooming and panning it, and the latency of drawing a line on it (key press
// to the frame that shows the new segment).

import { type Page, test } from "@playwright/test";
import { generateDxf } from "../../perf/gen-dxf.ts";
import { typeCommand } from "../support/workbench.ts";
import {
  completeAfter,
  longestFrameTask,
  messageAt,
  openDrawing,
  openMeasured,
  settledAfter,
  timedEnter,
  timedRevision,
} from "./drive.ts";
import {
  type Frame,
  installProbe,
  jsHeapUsed,
  median,
  nextFrames,
  pageNow,
  pageProbe,
  percentile,
  workerFrames,
  workerLongTasks,
} from "./probe.ts";
import { loadAverage, Results, runs } from "./results.ts";

const RUNS = runs(3);
const PAN_MOVES = 90;
const dxf = generateDxf({ bytes: 20 * 1024 * 1024 });
const label = `${(dxf.bytes / 1048576).toFixed(1)} MB, ${dxf.entities} entities`;
const handoff: number[] = [];
const reply: number[] = [];
const frame: number[] = [];
const complete: number[] = [];
const openTask: { ms: number; detail: string }[] = [];
const settled: number[] = [];
let load = Number.NaN;

test.describe.configure({ mode: "serial" });

/** Frame statistics of the drawn worker frames between `from` and `to`. */
function frameStats(frames: readonly Frame[], from: number, to: number) {
  const inside = frames.filter((f) => f.s >= from && f.s <= to);
  const durations = inside.map((f) => f.d);
  const span = (inside.at(-1)?.s ?? from) - (inside[0]?.s ?? from);
  return {
    count: inside.length,
    p50: percentile(durations, 50),
    p95: percentile(durations, 95),
    max: Math.max(...durations),
    fps: span > 0 ? ((inside.length - 1) * 1000) / span : Number.NaN,
  };
}

async function canvasCentre(page: Page): Promise<{ x: number; y: number }> {
  const box = await page.locator("canvas#bc-canvas").boundingBox();
  if (box === null) throw new Error("no canvas");
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
}

async function zoomAndPan(page: Page, results: Results, at: number): Promise<void> {
  const c = await canvasCentre(page);
  await page.mouse.move(c.x, c.y);
  await nextFrames(page, 10);

  // Zoom in 12 wheel steps and back out, one step per displayed frame (a fast wheel).
  const zoomFrom = await pageNow(page);
  for (const dy of [...Array(12).fill(-120), ...Array(12).fill(120)] as number[]) {
    await page.mouse.wheel(0, dy);
    await nextFrames(page);
  }
  await nextFrames(page, 10);
  const zoomTo = await pageNow(page);

  // Zoom in a little so the view is inside the drawing and rest there: the renderer rebuilds the drawing for
  // the new zoom band once the view rests (the stall a person feels after zooming). Then pan.
  const restFrom = await pageNow(page);
  for (let i = 0; i < 4; i += 1) {
    await page.mouse.wheel(0, -120);
    await nextFrames(page);
  }
  await settledAfter(page, restFrom, 1_000);
  const panFrom = await pageNow(page);
  await page.mouse.down({ button: "middle" });
  for (let i = 0; i < PAN_MOVES; i += 1) {
    const a = (i / PAN_MOVES) * Math.PI * 2;
    await page.mouse.move(c.x + Math.cos(a) * 200, c.y + Math.sin(a) * 120);
    await nextFrames(page);
  }
  await page.mouse.up({ button: "middle" });
  await nextFrames(page, 10);
  const panTo = await pageNow(page);

  const frames = await workerFrames(page, zoomFrom);
  const zoom = frameStats(frames, zoomFrom, zoomTo);
  const pan = frameStats(frames, panFrom, panTo);
  const longFrames = (await pageProbe(page)).loaf.filter((l) => l.t >= panFrom && l.t <= panTo);
  // The longest stretch the worker could not answer input (a display-list rebuild, an index build...).
  const tasks = await workerLongTasks(page, zoomFrom);
  const longest = (from: number, to: number) => {
    const inside = tasks.filter((t) => t.s >= from && t.s <= to);
    const top = [...inside].sort((a, b) => b.d - a.d)[0];
    return {
      ms: top?.d ?? 0,
      detail: top
        ? `${inside.length} tasks of 20 ms or more; longest in ${top.kind}`
        : "none of 20 ms or more",
    };
  };
  const zoomBusy = longest(zoomFrom, zoomTo);
  const panBusy = longest(panFrom, panTo);
  results.add("zoom.worker.longestTask.ms", zoomBusy.ms, at, zoomBusy.detail);
  results.add("pan.worker.longestTask.ms", panBusy.ms, at, panBusy.detail);
  const rest = longest(restFrom, panFrom);
  results.add("zoom.rest.longestTask.ms", rest.ms, at, `after zooming in 4 steps; ${rest.detail}`);
  results.add(
    "zoom.frame.p95.ms",
    zoom.p95,
    at,
    `${zoom.count} frames, p50 ${zoom.p50.toFixed(1)}, max ${zoom.max.toFixed(1)}`,
  );
  results.add(
    "pan.frame.p95.ms",
    pan.p95,
    at,
    `${pan.count} frames, p50 ${pan.p50.toFixed(1)}, max ${pan.max.toFixed(1)}`,
  );
  // The driver moves once per displayed page frame (its pace, not the renderer's, sets the frame rate), so
  // what tells whether the renderer keeps up is how many moves got a frame of their own.
  results.add(
    "pan.framesPerMove",
    Math.min(pan.count, PAN_MOVES) / PAN_MOVES,
    at,
    `${pan.count} frames for ${PAN_MOVES} moves, ${pan.fps.toFixed(1)} fps at the driver's pace`,
  );
  results.add(
    "pan.mainThread.longFrame.ms",
    longFrames.reduce((m, l) => Math.max(m, l.duration), 0),
    at,
    `${longFrames.length} long animation frames${longFrames.length > 0 ? `; longest: ${[...longFrames].sort((a, b) => b.duration - a.duration)[0]?.scripts.join(" | ")}` : ""}`,
  );
}

async function drawLines(page: Page, results: Results, at: number): Promise<void> {
  const s = dxf.side;
  await typeCommand(page, "line");
  await typeCommand(page, `${s * 0.4},${s * 0.4}`);
  const times: number[] = [];
  const replies: number[] = [];
  for (let k = 1; k <= 7; k += 1) {
    const step = await timedEnter(page, `${s * 0.4 + k * 5},${s * 0.4 + (k % 2) * 5}`, dxf.entities + k);
    times.push(step.frame);
    replies.push(step.reply);
  }
  await page.keyboard.press("Escape");
  results.add(
    "cmd.line.frame.ms",
    median(times),
    at,
    `median of ${times.length} segments; reply ${median(replies).toFixed(1)} ms`,
  );
}

/**
 * A layer with few objects (a few segments drawn on a new layer, so they share the drawing's last chunk) turned
 * off and on with -LAYER: the Enter of the layer name to the frame that shows the change.
 */
async function toggleLayer(page: Page, results: Results, at: number): Promise<void> {
  const s = dxf.side;
  await typeCommand(page, "-layer");
  await typeCommand(page, "Make");
  await typeCommand(page, "FEW");
  await page.keyboard.press("Enter");
  await typeCommand(page, "line");
  await typeCommand(page, `${s * 0.45},${s * 0.45}`);
  for (let k = 1; k <= 3; k += 1) {
    await timedEnter(page, `${s * 0.45 + k * 5},${s * 0.45 + (k % 2) * 5}`, dxf.entities + 7 + k);
  }
  await page.keyboard.press("Escape");
  await typeCommand(page, "-layer");
  await typeCommand(page, "Set");
  await typeCommand(page, "0");
  await page.keyboard.press("Enter");
  const times: number[] = [];
  const replies: number[] = [];
  for (let k = 0; k < 6; k += 1) {
    await typeCommand(page, "-layer");
    await typeCommand(page, k % 2 === 0 ? "OFF" : "ON");
    const step = await timedRevision(page, "FEW");
    times.push(step.frame);
    replies.push(step.reply);
    await page.keyboard.press("Enter");
  }
  results.add(
    "layer.toggle.frame.ms",
    median(times),
    at,
    `median of ${times.length} toggles of a layer with 3 objects (-LAYER OFF/ON); reply ${median(replies).toFixed(1)} ms`,
  );
}

for (let run = 1; run <= RUNS; run += 1) {
  test(`open ${label} ${run}/${RUNS}`, async ({ page }) => {
    test.setTimeout(10 * 60_000);
    if (run === 1) load = loadAverage();
    await installProbe(page);
    await openMeasured(page);
    const times = await openDrawing(page, "perf-large.dxf", dxf.text, dxf.entities);
    handoff.push(times.handoff);
    reply.push(times.reply);
    frame.push(times.frame);
    // The renderer draws a large drawing piece by piece: when all of it is on screen, and the longest the
    // worker was busy with a frame meanwhile (input waits that long).
    const replied = times.t0 + times.reply;
    const done = await completeAfter(page, replied);
    complete.push(done - times.t0);
    openTask.push(await longestFrameTask(page, replied, done));
    // Usable once the work that follows the first frame is over (and every later measurement starts there).
    settled.push(Math.max(times.frame, await settledAfter(page, times.t0)));
    if (run < RUNS) return;

    const results = new Results("drawing");
    results.add(
      "open.large.reply.ms",
      median(reply),
      load,
      `${label}; median of ${reply.length}; handoff to the worker ${median(handoff).toFixed(0)} ms`,
    );
    results.add("open.large.frame.ms", median(frame), load, `${label}; median of ${frame.length}`);
    results.add("open.large.complete.ms", median(complete), load, `${label}; median of ${complete.length}`);
    const tasks = [...openTask].sort((a, b) => a.ms - b.ms);
    const mid = tasks[Math.floor(tasks.length / 2)];
    if (mid !== undefined) {
      results.add(
        "open.large.longestTask.ms",
        mid.ms,
        load,
        `median of ${tasks.length} opens; ${mid.detail}`,
      );
    }
    results.add(
      "open.large.settled.ms",
      median(settled),
      load,
      "until neither thread was busy for 1.5 s (recovery snapshot and index builds included)",
    );
    // Memory once the drawing is shown: main-thread heap and the engine's wasm memory.
    const since = await pageNow(page);
    await messageAt(page, "frame", since - 1000, 10_000).catch(() => Number.NaN);
    const wasm = (await pageProbe(page)).msgs
      .filter((m) => m.type === "frame" && m.heapBytes)
      .at(-1)?.heapBytes;
    results.add("memory.jsHeap.large.bytes", await jsHeapUsed(page), load);
    if (wasm !== undefined) results.add("memory.wasm.large.bytes", wasm, load);

    const at = loadAverage();
    await zoomAndPan(page, results, at);
    await drawLines(page, results, at);
    await toggleLayer(page, results, at);
  });
}
