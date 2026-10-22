import type { JsonValue } from "@bidcad/engine-client";

/*
 * Reading what the engine answers. A command's result is untrusted JSON as far as the types go: these
 * helpers narrow it without casts and fall back to a default instead of throwing, so a dialog opens
 * (with the engine's defaults) even when an answer lacks a field.
 */

export type JsonObject = { [key in string]: JsonValue };

export function asObject(value: JsonValue | undefined): JsonObject {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? value : {};
}

export function asArray(value: JsonValue | undefined): readonly JsonValue[] {
  return Array.isArray(value) ? value : [];
}

export function num(value: JsonValue | undefined, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

export function str(value: JsonValue | undefined, fallback = ""): string {
  return typeof value === "string" ? value : fallback;
}

export function bool(value: JsonValue | undefined, fallback = false): boolean {
  if (typeof value === "boolean") return value;
  if (typeof value === "number") return value !== 0;
  return fallback;
}

/** A pair of numbers (`[x, y]`, as the engine reports SNAPUNIT), else the fallback. */
export function pair(value: JsonValue | undefined, fallback: readonly [number, number]): [number, number] {
  const items = asArray(value);
  const x = items[0];
  const y = items[1];
  return typeof x === "number" && typeof y === "number" ? [x, y] : [fallback[0], fallback[1]];
}

/** A number typed by a person: dot or comma as the decimal mark, `null` when it is not a finite number. */
export function parseNumber(text: string): number | null {
  const trimmed = text.trim().replace(",", ".");
  if (trimmed === "") return null;
  const value = Number(trimmed);
  return Number.isFinite(value) ? value : null;
}
