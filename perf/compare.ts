// Judges the runtime measurements of a perf run (timings and memory) against perf/budgets.json.
//
// Usage: node perf/compare.ts --results <dir> [--criterion <dir>] [--skip <prefixes>] [--loaded] [--record]
//   --results    the directory the Playwright perf specs wrote (one JSON array per spec)
//   --criterion  a criterion output directory (CRITERION_HOME): every metric whose id is
//                `bench.<criterion benchmark id>.ms` takes that benchmark's mean; BIDCAD_BENCH_LOAD is the
//                load average the benchmarks started at
//   --skip       comma-separated id prefixes of metrics that were not run (left out)
//   --loaded     the machine was busy: every timing (and every runtime metric not measured) is SKIP-LOADED
//   --record     store the measurements as the new baselines (only those not SKIP-LOADED)
// Exit code: 0 when nothing failed (SKIP-LOADED is not a failure), 1 otherwise.

import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { type Measured, readBudgets, recordBaselines, table, verdicts, writeBudgets } from "./lib.ts";

function arg(argv: readonly string[], name: string): string | undefined {
  const at = argv.indexOf(name);
  return at >= 0 ? argv[at + 1] : undefined;
}

export function readResults(dir: string): Measured[] {
  if (!existsSync(dir)) return [];
  const out: Measured[] = [];
  for (const file of readdirSync(dir).sort()) {
    if (!file.endsWith(".json")) continue;
    const items = JSON.parse(readFileSync(join(dir, file), "utf8")) as Measured[];
    out.push(...items);
  }
  return out;
}

/** The mean (ms) of criterion benchmark `id` from `<dir>/<id>/new/estimates.json`. */
export function criterionMean(dir: string, id: string): number | undefined {
  const file = join(dir, id, "new", "estimates.json");
  if (!existsSync(file)) return undefined;
  const est = JSON.parse(readFileSync(file, "utf8")) as { mean?: { point_estimate?: number } };
  const ns = est.mean?.point_estimate;
  return typeof ns === "number" ? ns / 1e6 : undefined;
}

if (import.meta.main) {
  const argv = process.argv.slice(2);
  const dir = arg(argv, "--results");
  if (dir === undefined) {
    process.stderr.write(
      "usage: node perf/compare.ts --results <dir> [--criterion <dir>] [--loaded] [--record]\n",
    );
    process.exit(2);
  }
  // `--skip a.,b.`: metrics whose id starts with one of these prefixes were not run (left out of the table).
  const skip = (arg(argv, "--skip") ?? "").split(",").filter(Boolean);
  const all = readBudgets();
  const budgets = { ...all, metrics: all.metrics.filter((m) => !skip.some((p) => m.id.startsWith(p))) };
  const measured = readResults(dir);
  const criterion = arg(argv, "--criterion");
  const benchLoad = Number(process.env.BIDCAD_BENCH_LOAD);
  if (criterion !== undefined) {
    for (const metric of budgets.metrics) {
      const id = /^bench\.(.+)\.ms$/.exec(metric.id)?.[1];
      if (id === undefined) continue;
      // A benchmark skipped because of the load still carries that load (judged SKIP-LOADED).
      const value = criterionMean(criterion, id) ?? Number.NaN;
      measured.push({ id: metric.id, value, ...(Number.isFinite(benchLoad) ? { load: benchLoad } : {}) });
    }
  }
  const loaded = argv.includes("--loaded");
  const { rows, failed } = verdicts(budgets, ["timing", "memory"], measured, loaded);
  const during = budgets.maxLoadDuring ?? budgets.maxLoad;
  process.stdout.write(
    `Runtime budgets (runs start below load ${budgets.maxLoad}; timings judged below ${during}):\n${table(rows)}`,
  );
  if (argv.includes("--record")) {
    const judged = new Set(rows.filter((r) => r.verdict !== "SKIP-LOADED").map((r) => r.metric.id));
    writeBudgets(
      recordBaselines(
        all,
        measured.filter((m) => judged.has(m.id)),
      ),
    );
    process.stdout.write(`Baselines recorded in perf/budgets.json for ${judged.size} metrics\n`);
  }
  const skipped = rows.filter((r) => r.verdict === "SKIP-LOADED").length;
  process.stdout.write(
    failed
      ? "RUNTIME BUDGETS: FAIL\n"
      : skipped > 0
        ? `RUNTIME BUDGETS: PASS (${skipped} SKIP-LOADED)\n`
        : "RUNTIME BUDGETS: PASS\n",
  );
  process.exit(failed ? 1 : 0);
}
