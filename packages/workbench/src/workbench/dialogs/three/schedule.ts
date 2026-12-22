import type { JsonValue } from "@bidcad/engine-client";
import type { EngineSession } from "../../../engine/index.ts";
import { asArray, asObject, str } from "../common/json.ts";

export const SCHEDULE_KINDS = ["doors", "windows", "rooms", "furniture", "materials", "services"] as const;
export type ScheduleKind = (typeof SCHEDULE_KINDS)[number];

export type Cell = string | number;

export interface Schedule {
  columns: readonly string[];
  rows: readonly (readonly Cell[])[];
}

export function scheduleOf(value: JsonValue | undefined): Schedule {
  const o = asObject(value);
  return {
    columns: asArray(o.columns).map((c) => str(c)),
    rows: asArray(o.rows).map((row) => asArray(row).map((v) => (typeof v === "number" ? v : str(v)))),
  };
}

export async function loadSchedule(session: EngineSession, kind: ScheduleKind): Promise<Schedule> {
  return scheduleOf(await session.runCommand("model3d.schedule", { kind }));
}

/** Quantities add up; sizes of one item (width, perimeter) do not. */
const ADDS = /^(count|objects|runs|area|volume|length)\b/i;

/** The last line of the table: the sums of the quantities, or `null` when nothing adds up. */
export function totalsOf({ columns, rows }: Schedule): (number | null)[] | null {
  if (rows.length === 0) return null;
  const totals = columns.map((heading, i) =>
    ADDS.test(heading)
      ? Math.round(rows.reduce((n, r) => n + (typeof r[i] === "number" ? (r[i] as number) : 0), 0) * 1000) /
        1000
      : null,
  );
  return totals.some((t) => t !== null) ? totals : null;
}

/** Comma separated values; a text a spreadsheet would read as a formula is kept as text. */
export function csvOf({ columns, rows }: Schedule): string {
  const field = (v: Cell) => {
    const text = typeof v === "number" ? String(v) : /^[=+\-@\t\r]/.test(v) ? `'${v}` : v;
    return /[",\r\n]/.test(text) ? `"${text.replaceAll('"', '""')}"` : text;
  };
  return [columns, ...rows].map((r) => r.map(field).join(",")).join("\r\n");
}
