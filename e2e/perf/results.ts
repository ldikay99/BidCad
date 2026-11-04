// Where the performance specs put their numbers: one JSON file per spec in BIDCAD_PERF_OUT (perf.sh
// sets it to a scratch directory and judges the files against perf/budgets.json afterwards).

import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

export interface Result {
  readonly id: string;
  readonly value: number;
  readonly detail?: string;
  /** One-minute load average when the measurement started. */
  readonly load: number;
}

export function loadAverage(): number {
  try {
    return Number(readFileSync("/proc/loadavg", "utf8").split(" ")[0]);
  } catch {
    return Number.NaN;
  }
}

/** Repetitions of a measurement: `fallback`, or BIDCAD_PERF_RUNS (1..20) for a quicker diagnostic run. */
export function runs(fallback: number): number {
  const n = Number(process.env.BIDCAD_PERF_RUNS);
  return Number.isInteger(n) && n >= 1 && n <= 20 ? n : fallback;
}

/** Collects the results of one spec and writes them when `flush` is called. */
export class Results {
  readonly #file: string | null;
  readonly #items: Result[] = [];

  constructor(name: string) {
    const dir = process.env.BIDCAD_PERF_OUT;
    if (dir) {
      mkdirSync(dir, { recursive: true });
      this.#file = join(dir, `${name}.json`);
    } else {
      this.#file = null;
    }
  }

  add(id: string, value: number, load: number, detail?: string): void {
    this.#items.push({ id, value, load, ...(detail ? { detail } : {}) });
    process.stdout.write(
      `  ${id} = ${Number.isFinite(value) ? value.toFixed(1) : value}${detail ? ` (${detail})` : ""}\n`,
    );
    this.flush();
  }

  flush(): void {
    if (this.#file !== null) writeFileSync(this.#file, `${JSON.stringify(this.#items, null, 2)}\n`);
  }
}
