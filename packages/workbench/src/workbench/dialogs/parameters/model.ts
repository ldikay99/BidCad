import type { JsonValue } from "@bidcad/engine-client";
import { asArray, asObject, type JsonObject, str } from "../common/json.ts";

/** A parameter as the engine's `parameters` command lists it: a dimensional constraint's name or a user parameter. */
export interface ParameterRow {
  name: string;
  expr: string;
  /** What the engine evaluated the expression to (`null` when it could not). */
  value: number | null;
  error: string | null;
  kind: "user" | "dimensional";
  /** Dimensional parameters: what kind of constraint (Aligned, Radius, ...). User parameters: their note. */
  description: string;
}

/** A row of the editable table: the engine's row (or a new one) and what the person changed. */
export interface EditRow extends ParameterRow {
  /** Stable key for React. */
  id: number;
  /** The name the engine knows it by; `null` for a row the person added. */
  originalName: string | null;
  /** The person asked to delete it (user parameters only). */
  removed: boolean;
}

/** The rows of a `parameters` answer: dimensional parameters first, as the engine lists them. */
export function rowsFromEngine(answer: JsonValue): ParameterRow[] {
  return asArray(asObject(answer).parameters).map((item) => {
    const row = asObject(item);
    const value = row.value;
    return {
      name: str(row.name),
      expr: str(row.expr),
      value: typeof value === "number" && Number.isFinite(value) ? value : null,
      error: typeof row.error === "string" ? row.error : null,
      kind: row.kind === "dimensional" ? "dimensional" : "user",
      description: str(row.description),
    };
  });
}

export function editRows(rows: readonly ParameterRow[]): EditRow[] {
  return rows.map((row, id) => ({ ...row, id, originalName: row.name, removed: false }));
}

export function newRow(id: number): EditRow {
  return {
    id,
    name: "",
    expr: "",
    value: null,
    error: null,
    kind: "user",
    description: "",
    originalName: null,
    removed: false,
  };
}

/** A parameter name: a letter or `_`, then letters, digits or `_` (at most 64), and not `pi`. */
export function validParameterName(name: string): boolean {
  return /^[A-Za-z_][A-Za-z0-9_]*$/.test(name) && name.length <= 64 && name.toLowerCase() !== "pi";
}

export type RowProblem = "name" | "duplicate" | "expression";

/** What is wrong with each row that is being kept (by row id), so OK stays off until it is fixed. */
export function rowProblems(rows: readonly EditRow[]): Map<number, RowProblem> {
  const problems = new Map<number, RowProblem>();
  const seen = new Map<string, number>();
  for (const row of rows) {
    if (row.removed) continue;
    const name = row.name.trim();
    if (!validParameterName(name)) problems.set(row.id, "name");
    else if (seen.has(name)) problems.set(row.id, "duplicate");
    else seen.set(name, row.id);
    if (!problems.has(row.id) && row.expr.trim() === "") problems.set(row.id, "expression");
  }
  return problems;
}

export interface ParameterCall {
  id: "parameters";
  params: JsonObject;
}

/**
 * The `parameters` calls that turn the rows the engine listed into the edited ones: renames first (the
 * engine rewrites every expression that uses the name), then new and changed expressions, then deletions.
 */
export function parameterCalls(initial: readonly ParameterRow[], rows: readonly EditRow[]): ParameterCall[] {
  const was = new Map(initial.map((row) => [row.name, row]));
  const call = (params: JsonObject): ParameterCall => ({ id: "parameters", params });
  const renames: ParameterCall[] = [];
  const sets: ParameterCall[] = [];
  const deletes: ParameterCall[] = [];
  for (const row of rows) {
    const name = row.name.trim();
    const before = row.originalName === null ? undefined : was.get(row.originalName);
    if (row.removed) {
      if (before !== undefined && before.kind === "user") deletes.push(call({ delete: before.name }));
      continue;
    }
    if (before === undefined) {
      sets.push(call({ name, expr: row.expr.trim(), description: row.description }));
      continue;
    }
    if (name !== before.name) renames.push(call({ name: before.name, rename: name }));
    const exprChanged = row.expr.trim() !== before.expr;
    const noteChanged = before.kind === "user" && row.description !== before.description;
    if (exprChanged || noteChanged) {
      sets.push(
        call(
          before.kind === "user"
            ? { name, expr: row.expr.trim(), description: row.description }
            : { name, expr: row.expr.trim() },
        ),
      );
    }
  }
  return [...renames, ...sets, ...deletes];
}

/** A value as the table shows it: no trailing zeros, at most ten decimals. */
export function formatValue(value: number): string {
  const text =
    Math.abs(value) >= 1e15 || (value !== 0 && Math.abs(value) < 1e-6)
      ? value.toExponential()
      : value.toFixed(10);
  return text.includes("e") ? text : text.replace(/\.?0+$/, "") || "0";
}
