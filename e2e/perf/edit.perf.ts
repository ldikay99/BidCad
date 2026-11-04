// Command latency on a 10k-entity drawing in the production build: ERASE of every entity and the UNDO
// that brings them back, from the Enter that runs the step to the frame that shows the result.

import { test } from "@playwright/test";
import { generateDxf } from "../../perf/gen-dxf.ts";
import { typeCommand } from "../support/workbench.ts";
import { openDrawing, openMeasured, settledAfter, timedEnter } from "./drive.ts";
import { installProbe, median } from "./probe.ts";
import { loadAverage, Results, runs } from "./results.ts";

const N = 10_000;
const RUNS = runs(3);
const dxf = generateDxf({ entities: N, seed: 10_000 });
const erase: number[] = [];
const undo: number[] = [];
const replies: string[] = [];
let load = Number.NaN;

test.describe.configure({ mode: "serial" });

for (let run = 1; run <= RUNS; run += 1) {
  test(`erase and undo ${N} entities ${run}/${RUNS}`, async ({ page }) => {
    test.setTimeout(5 * 60_000);
    if (run === 1) load = loadAverage();
    await installProbe(page);
    await openMeasured(page);
    const opened = await openDrawing(page, "perf-10k.dxf", dxf.text, N);
    await settledAfter(page, opened.t0);
    await typeCommand(page, "erase");
    await typeCommand(page, "all");
    // The Enter that ends the selection runs the erase.
    const e = await timedEnter(page, "", 0);
    const u = await timedEnter(page, "u", N);
    erase.push(e.frame);
    undo.push(u.frame);
    replies.push(`reply ${e.reply.toFixed(0)}/${u.reply.toFixed(0)} ms`);
    if (run === RUNS) {
      const results = new Results("edit");
      results.add(
        "cmd.erase10k.frame.ms",
        median(erase),
        load,
        `median of ${erase.length}; ${replies.join(", ")}`,
      );
      results.add("cmd.undo10k.frame.ms", median(undo), load, `median of ${undo.length}`);
    }
  });
}
