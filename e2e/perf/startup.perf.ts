// Cold start of the production build: navigation to an interactive workbench (engine ready) and to the
// renderer's first drawn frame, each from a fresh browser context (empty cache, no service worker), and
// the memory of the idle workbench.

import { test } from "@playwright/test";
import { canvasHost } from "../support/workbench.ts";
import { messageAt, openMeasured } from "./drive.ts";
import { installProbe, jsHeapUsed, median, pageProbe, workerFrames } from "./probe.ts";
import { loadAverage, Results, runs } from "./results.ts";

const RUNS = runs(5);
const interactive: number[] = [];
const firstFrame: number[] = [];
const gpuReady: number[] = [];
let load = Number.NaN;
let backend = "";

test.describe.configure({ mode: "serial" });

for (let run = 1; run <= RUNS; run += 1) {
  test(`cold start ${run}/${RUNS}`, async ({ page }) => {
    if (run === 1) load = loadAverage();
    await installProbe(page);
    await openMeasured(page);
    const probe = await pageProbe(page);
    const ready = probe.attrs.find((a) => a.name === "data-engine" && a.value === "ready");
    // The host may be created already ready (no attribute change): fall back to now.
    const readyAt =
      ready?.t ?? (await canvasHost(page).evaluate(() => performance.timeOrigin + performance.now()));
    const first = (await workerFrames(page))[0];
    interactive.push(readyAt - probe.origin);
    if (first) firstFrame.push(first.s + first.d - probe.origin);
    const gpu = probe.msgs.filter((m) => m.type === "gpu" && m.backend).at(-1);
    if (gpu?.backend) backend = `${gpu.backend}${gpu.adapter ? ` (${gpu.adapter})` : ""}`;
    if (gpu) gpuReady.push(gpu.t - probe.origin);
    if (run === RUNS) {
      const results = new Results("startup");
      results.add("startup.interactive.ms", median(interactive), load, `median of ${interactive.length}`);
      results.add(
        "startup.firstFrame.ms",
        median(firstFrame),
        load,
        `median of ${firstFrame.length}; GPU ready at ${median(gpuReady).toFixed(0)} ms; ${backend}`,
      );
      results.add("memory.jsHeap.idle.bytes", await jsHeapUsed(page), load);
      // The engine reports its memory with its frame statistics, a few times a second.
      await messageAt(page, "frame", 0, 10_000);
      const wasm = (await pageProbe(page)).msgs
        .filter((m) => m.type === "frame" && m.heapBytes)
        .at(-1)?.heapBytes;
      if (wasm !== undefined) results.add("memory.wasm.idle.bytes", wasm, load);
    }
  });
}
