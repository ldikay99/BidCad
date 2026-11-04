import type { Point, Prompt } from "@bidcad/engine-client";

/**
 * Dynamic input: the fields beside the cursor while a command asks for a point.
 * - Pointer input (no base point yet): X and Y.
 * - Dimension input (the prompt has a base point): distance and angle from it, or X and Y offsets
 *   when the settings ask for Cartesian entry (DYNPIFORMAT).
 * The fields show live values from the cursor; what is typed locks a field. Enter composes one entry
 * (`x,y`, `@d<a`, `@dx,dy`, a distance alone for direct distance entry) and sends it to the engine,
 * which parses it as if it had been typed at the command line. Nothing here decides geometry: it only
 * measures what the fields display and writes what was typed.
 */
export type DynField = "x" | "y" | "distance" | "angle";

export interface DynContext {
  /** The prompt's base point (the rubber band's origin); `null` for pointer input. */
  base: Point | null;
  /** DYNPIFORMAT 1: next points as `x,y` offsets instead of `distance<angle`. */
  cartesian: boolean;
  /** DYNPICOORDS 1: next points typed are absolute instead of relative to the base. */
  absolute: boolean;
}

export type Typed = Partial<Record<DynField, string>>;

/** Whether a prompt takes dynamic input: a point (or a number/distance from a base point). */
export function acceptsDynamicInput(prompt: Prompt | null): prompt is Prompt {
  if (prompt === null || prompt.raw) return false;
  return prompt.accept.point || (prompt.accept.number && prompt.base !== null);
}

/** The fields shown for a context, in Tab order. */
export function dynFields(ctx: DynContext): readonly DynField[] {
  if (ctx.base === null || ctx.cartesian) return ["x", "y"];
  return ["distance", "angle"];
}

/** The next field after `current` (Shift+Tab: the previous one), wrapping around. */
export function nextField(fields: readonly DynField[], current: DynField, backwards = false): DynField {
  const i = fields.indexOf(current);
  const n = fields.length;
  if (n === 0) return current;
  const j = i < 0 ? 0 : (i + (backwards ? n - 1 : 1)) % n;
  return fields[j] ?? current;
}

/** An angle in degrees in [0, 360). */
export function normalizeDegrees(deg: number): number {
  const d = deg % 360;
  const out = d < 0 ? d + 360 : d;
  // -0 and values that round to 360 read as 0.
  return out >= 360 - 1e-9 || Object.is(out, -0) ? 0 : out;
}

/** What each field shows for the cursor at `cursor` (drawing units; angles in degrees). */
export function liveValues(ctx: DynContext, cursor: Point): Record<DynField, number> {
  const base = ctx.base;
  if (base === null) return { x: cursor.x, y: cursor.y, distance: 0, angle: 0 };
  const dx = cursor.x - base.x;
  const dy = cursor.y - base.y;
  const distance = Math.hypot(dx, dy);
  const angle = distance > 0 ? normalizeDegrees((Math.atan2(dy, dx) * 180) / Math.PI) : 0;
  return ctx.absolute ? { x: cursor.x, y: cursor.y, distance, angle } : { x: dx, y: dy, distance, angle };
}

/** A live value as a field shows it (four decimals; whole degrees for angles). */
export function formatLive(field: DynField, value: number): string {
  if (!Number.isFinite(value)) return "";
  if (field === "angle") return String(Math.round(normalizeDegrees(value)) % 360);
  const fixed = value.toFixed(4);
  return fixed === "-0.0000" ? "0.0000" : fixed;
}

/** A number as the entry writes it: short, exact enough, never in exponent form. */
function entryNumber(value: number): string {
  if (!Number.isFinite(value)) return "0";
  const rounded = Math.round(value * 1e8) / 1e8;
  return (Object.is(rounded, -0) ? 0 : rounded).toFixed(8).replace(/\.?0+$/, "");
}

/** Typed text that is an answer on its own: a keyword, an option, a whole coordinate (`@3,4`, `#1,2`, `5<30`). */
export function isRawEntry(text: string): boolean {
  const t = text.trim();
  return /^[A-Za-z_@#*]/.test(t) || /[,<]/.test(t);
}

/**
 * The entry Enter sends for what was typed (untyped fields take the live value), or `null` when
 * nothing was typed (Enter then answers the prompt as Enter does).
 */
export function composeEntry(ctx: DynContext, typed: Typed, live: Record<DynField, number>): string | null {
  const fields = dynFields(ctx);
  const values = fields.map((f) => [f, (typed[f] ?? "").trim()] as const).filter(([, v]) => v !== "");
  if (values.length === 0) return null;
  const raw = values.find(([, v]) => isRawEntry(v));
  if (raw !== undefined) return raw[1];
  const value = (f: DynField) => {
    const t = (typed[f] ?? "").trim();
    return t === "" ? entryNumber(live[f]) : t;
  };
  if (ctx.base === null) return `${value("x")},${value("y")}`;
  const prefix = ctx.absolute ? "" : "@";
  if (ctx.cartesian) return `${prefix}${value("x")},${value("y")}`;
  const angleTyped = (typed.angle ?? "").trim() !== "";
  // A distance alone is direct distance entry along the rubber band (ortho, polar and tracking apply).
  if (!angleTyped) return value("distance");
  return `${prefix}${value("distance")}<${value("angle")}`;
}

/**
 * A character typed into a field that moves to the next one instead (`,` after X, `<` after the
 * distance), as the desktop dynamic input does. Returns the field to move to, or `null`.
 */
export function separatorTarget(field: DynField, char: string): DynField | null {
  if (char === "," && field === "x") return "y";
  if (char === "<" && field === "distance") return "angle";
  return null;
}

/** Pixels between the pointer and the dynamic input fields. */
export const BUBBLE_OFFSET = 18;
/** Pixels the fields keep from the canvas edges. */
const BUBBLE_MARGIN = 4;

/**
 * Where the dynamic input fields go (their top-left corner, CSS px in the canvas): below and to the
 * right of the pointer; flipped to the left or above when they would cross the canvas's right or bottom
 * edge, and kept inside the canvas when it is smaller than that.
 */
export function placeBubble(
  pointer: Point,
  bubble: { width: number; height: number },
  area: { width: number; height: number },
): Point {
  const axis = (at: number, size: number, room: number) => {
    let start = at + BUBBLE_OFFSET;
    if (start + size > room - BUBBLE_MARGIN) start = at - BUBBLE_OFFSET - size;
    return Math.max(BUBBLE_MARGIN, Math.min(start, room - size - BUBBLE_MARGIN));
  };
  return { x: axis(pointer.x, bubble.width, area.width), y: axis(pointer.y, bubble.height, area.height) };
}
