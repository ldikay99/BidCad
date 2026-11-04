// Shared helpers of the performance suite: the budget file, verdicts and the result table.

import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

export const PERF_DIR = dirname(fileURLToPath(import.meta.url));
export const ROOT = dirname(PERF_DIR);
export const BUDGETS_FILE = join(PERF_DIR, "budgets.json");

/**
 * `size`: deterministic, the gate's hard check. `timing`: wall clock, judged only on a quiet machine.
 * `memory`: measured with the timings, judged whatever the load (it does not depend on it).
 */
export type Kind = "size" | "timing" | "memory";

export interface Baseline {
  readonly value: number;
  /** One-minute load average when the value was measured (timings and memory). */
  readonly load?: number;
  readonly date: string;
  readonly note?: string;
}

export interface Metric {
  readonly id: string;
  readonly kind: Kind;
  readonly unit: string;
  readonly description: string;
  /** The limit: above it (below it for `"min"` metrics such as frames per second) is a regression. */
  readonly budget: number;
  /** `"max"` (default): the budget is a ceiling. `"min"`: the budget is a floor. */
  readonly direction?: "max" | "min";
  /** Allowed excess over the budget, as a fraction, for noisy timings (sizes use 0). */
  readonly tolerance: number;
  /** The product goal (plan.md §1) when it differs from the regression budget; informational. */
  readonly target?: number;
  readonly baseline: Baseline | null;
}

export interface Budgets {
  readonly $comment: string;
  /** A run starts its timings only below this one-minute load average (scripts/perf.sh waits for it). */
  readonly maxLoad: number;
  /**
   * A timing measured while the one-minute load average is at or above this is SKIP-LOADED. It is higher than
   * `maxLoad` because the suite's own browser raises the average while it measures.
   */
  readonly maxLoadDuring?: number;
  readonly metrics: readonly Metric[];
}

/** `SKIP-DEV`: a development engine is in the build, so its sizes are not judged. */
export type Verdict = "PASS" | "FAIL" | "SKIP-LOADED" | "SKIP-DEV" | "MISSING";

export interface Measured {
  readonly id: string;
  readonly value: number;
  readonly detail?: string;
  /** One-minute load average when it was measured (timings and memory). */
  readonly load?: number;
}

export function readBudgets(): Budgets {
  return JSON.parse(readFileSync(BUDGETS_FILE, "utf8")) as Budgets;
}

export function writeBudgets(b: Budgets): void {
  writeFileSync(BUDGETS_FILE, `${JSON.stringify(b, null, 2)}\n`);
}

export function judge(metric: Metric, value: number | undefined): Verdict {
  if (value === undefined || !Number.isFinite(value)) return "MISSING";
  // A hair of slack so a value exactly at the limit is not failed by floating-point rounding.
  const eps = 1e-9 * Math.max(1, Math.abs(metric.budget));
  if (metric.direction === "min")
    return value >= metric.budget * (1 - metric.tolerance) - eps ? "PASS" : "FAIL";
  return value <= metric.budget * (1 + metric.tolerance) + eps ? "PASS" : "FAIL";
}

export function loadAverage(): number {
  try {
    return Number(readFileSync("/proc/loadavg", "utf8").split(" ")[0]);
  } catch {
    return Number.NaN;
  }
}

export function today(): string {
  return new Date().toISOString().slice(0, 10);
}

export function fmt(value: number | undefined, unit: string): string {
  if (value === undefined || !Number.isFinite(value)) return "-";
  if (unit === "bytes") {
    if (value >= 1048576) return `${(value / 1048576).toFixed(2)} MB`;
    if (value >= 1024) return `${(value / 1024).toFixed(1)} KB`;
    return `${value} B`;
  }
  if (unit === "ms") return `${value.toFixed(1)} ms`;
  if (unit === "fps") return `${value.toFixed(1)} fps`;
  if (unit === "ratio") return value.toFixed(2);
  return `${value} ${unit}`;
}

export interface Row {
  readonly metric: Metric;
  readonly value: number | undefined;
  readonly verdict: Verdict;
  readonly detail?: string | undefined;
}

/** A fixed-width table, one metric per line, verdict first so it greps well. */
export function table(rows: readonly Row[]): string {
  const lines = rows.map((r) => {
    const sign = r.metric.direction === "min" ? ">=" : "<=";
    const slack = r.metric.tolerance > 0 ? ` +${Math.round(r.metric.tolerance * 100)}%` : "";
    const base = r.metric.baseline ? fmt(r.metric.baseline.value, r.metric.unit) : "-";
    return [
      r.verdict.padEnd(11),
      r.metric.id.padEnd(30),
      fmt(r.value, r.metric.unit).padStart(11),
      `${sign} ${fmt(r.metric.budget, r.metric.unit)}${slack}`.padEnd(19),
      `baseline ${base}`.padEnd(20),
      r.detail ?? "",
    ].join(" ");
  });
  return `${lines.join("\n")}\n`;
}

/**
 * Judge `measured` against the metrics of the given kinds. A timing measured with a load average at or
 * above `budgets.maxLoadDuring` (or with `loaded` set) is SKIP-LOADED: neither a pass nor a failure.
 */
export function verdicts(
  budgets: Budgets,
  kinds: readonly Kind[],
  measured: readonly Measured[],
  loaded = false,
): { rows: Row[]; failed: boolean } {
  const byId = new Map(measured.map((m) => [m.id, m]));
  const rows: Row[] = [];
  let failed = false;
  for (const metric of budgets.metrics) {
    if (!kinds.includes(metric.kind)) continue;
    const m = byId.get(metric.id);
    const limit = budgets.maxLoadDuring ?? budgets.maxLoad;
    const busy = loaded || (m?.load !== undefined && !(m.load < limit));
    // A busy machine skips every timing, and any runtime metric it kept from being measured at all.
    const unmeasured = m === undefined || !Number.isFinite(m.value);
    const verdict: Verdict =
      busy && (metric.kind === "timing" || (metric.kind !== "size" && unmeasured))
        ? "SKIP-LOADED"
        : judge(metric, m?.value);
    if (verdict === "FAIL" || verdict === "MISSING") failed = true;
    const load = m?.load !== undefined && metric.kind !== "size" ? `load ${m.load.toFixed(2)}` : "";
    rows.push({ metric, value: m?.value, verdict, detail: [m?.detail, load].filter(Boolean).join("; ") });
  }
  return { rows, failed };
}

/** Record `measured` as the new baselines (budgets are never changed here). */
export function recordBaselines(budgets: Budgets, measured: readonly Measured[]): Budgets {
  const byId = new Map(measured.map((m) => [m.id, m]));
  return {
    ...budgets,
    metrics: budgets.metrics.map((metric) => {
      const m = byId.get(metric.id);
      if (m === undefined || !Number.isFinite(m.value)) return metric;
      const baseline: Baseline = {
        value: metric.unit === "bytes" ? Math.round(m.value) : Math.round(m.value * 10) / 10,
        date: today(),
        ...(metric.kind !== "size" && m.load !== undefined ? { load: Math.round(m.load * 100) / 100 } : {}),
        ...(m.detail ? { note: m.detail } : {}),
      };
      return { ...metric, baseline };
    }),
  };
}
