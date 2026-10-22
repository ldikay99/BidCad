import type { Point } from "@bidcad/engine-client";

/** Pixels the pointer may move between press and release and still count as a click (as the engine). */
export const CLICK_SLOP = 4;
/** A press held this long (ms) before the pointer moves draws a lasso instead of a window. */
export const LASSO_HOLD_MS = 350;
/** Lasso points closer than this (px) to the previous one are skipped. */
export const LASSO_STEP = 3;
/** Most points a lasso keeps (the engine refuses more than 10 000). */
export const LASSO_MAX_POINTS = 5000;

/** A pointer position (CSS pixels) at a time (ms). */
export interface Sample {
  x: number;
  y: number;
  t: number;
}

/**
 * How a primary-button press selects, by the drag that follows it:
 * - `click`: it did not move (beyond the slop): a pick, or the first corner of a two-click window;
 * - `window`: dragged to the right: objects entirely inside (solid, blue);
 * - `crossing`: dragged to the left: objects inside or crossing (dashed, green);
 * - `lasso`: held still, then dragged: a free-hand outline.
 */
export type DragKind = "click" | "window" | "crossing" | "lasso";

export function classifyDrag(press: Sample, at: Sample, held: boolean): DragKind {
  if (Math.hypot(at.x - press.x, at.y - press.y) <= CLICK_SLOP) return "click";
  if (held) return "lasso";
  return at.x < press.x ? "crossing" : "window";
}

/**
 * Twice the signed area of a closed path in screen coordinates (y down): positive when it runs
 * clockwise as seen on screen.
 */
export function signedArea2(points: readonly Point[]): number {
  let sum = 0;
  for (let i = 0; i < points.length; i++) {
    const a = points[i];
    const b = points[(i + 1) % points.length];
    if (a === undefined || b === undefined) continue;
    sum += a.x * b.y - b.x * a.y;
  }
  return sum;
}

/**
 * A lasso drawn clockwise is a window (what it encloses); counter-clockwise it is a crossing lasso
 * (what it touches). A path with no clear turn follows its first horizontal move, as windows do
 * (to the left: crossing).
 */
export function lassoIsCrossing(points: readonly Point[]): boolean {
  const area = signedArea2(points);
  if (Math.abs(area) > 1) return area < 0;
  const first = points[0];
  const away = first === undefined ? undefined : points.find((p) => Math.abs(p.x - first.x) > CLICK_SLOP);
  return first !== undefined && away !== undefined && away.x < first.x;
}

/** What the canvas does after a pointer move of a selection gesture. */
export type GestureStep =
  | { kind: "none" }
  /** The press turned into a lasso: drop the window it opened and draw the path. */
  | { kind: "lassoStart"; points: Point[] }
  /** The lasso grew. */
  | { kind: "lasso"; points: Point[]; crossing: boolean };

/** What the canvas does when the button is released. */
export type GestureEnd = { kind: "none" } | { kind: "lasso"; points: Point[]; crossing: boolean };

/**
 * The selection gesture of the primary button: press, then (maybe) drag. Windows are the engine's
 * (the press and release go to it); this only notices the lasso (a press held still before the drag)
 * and collects its path. It never decides what is selected.
 *
 * "Held still" is told by a timer the canvas starts at the press (`hold()` after `LASSO_HOLD_MS`),
 * not by event time stamps: on a busy machine the first move of a quick drag can arrive late, and it
 * must stay a window.
 */
export class SelectionGesture {
  #press: Sample | null = null;
  #kind: DragKind | null = null;
  #held = false;
  #points: Point[] = [];

  /** The primary button went down where a click selects objects. */
  down(at: Sample): void {
    this.#press = at;
    this.#kind = null;
    this.#held = false;
    this.#points = [];
  }

  /** The press rested for the hold time without moving: a drag from now on draws a lasso. */
  hold(): void {
    if (this.#press !== null && (this.#kind === null || this.#kind === "click")) this.#held = true;
  }

  get kind(): DragKind | null {
    return this.#kind;
  }

  get pressed(): boolean {
    return this.#press !== null;
  }

  move(at: Sample): GestureStep {
    const press = this.#press;
    if (press === null) return { kind: "none" };
    if (this.#kind === null || this.#kind === "click") {
      const kind = classifyDrag(press, at, this.#held);
      if (kind === "click") return { kind: "none" };
      this.#kind = kind;
      if (kind !== "lasso") return { kind: "none" };
      this.#points = [
        { x: press.x, y: press.y },
        { x: at.x, y: at.y },
      ];
      return { kind: "lassoStart", points: [...this.#points] };
    }
    if (this.#kind !== "lasso") return { kind: "none" };
    const last = this.#points[this.#points.length - 1];
    if (
      last !== undefined &&
      (Math.hypot(at.x - last.x, at.y - last.y) < LASSO_STEP || this.#points.length >= LASSO_MAX_POINTS)
    ) {
      return { kind: "none" };
    }
    this.#points.push({ x: at.x, y: at.y });
    return { kind: "lasso", points: [...this.#points], crossing: lassoIsCrossing(this.#points) };
  }

  up(at: Sample): GestureEnd {
    const kind = this.#kind;
    const points = this.#points;
    this.cancel();
    if (kind !== "lasso") return { kind: "none" };
    const last = points[points.length - 1];
    if (last === undefined || last.x !== at.x || last.y !== at.y) points.push({ x: at.x, y: at.y });
    if (points.length < 3) return { kind: "none" };
    return { kind: "lasso", points, crossing: lassoIsCrossing(points) };
  }

  /** Forget the gesture (the engine refused the lasso, the pointer was cancelled). */
  cancel(): void {
    this.#press = null;
    this.#kind = null;
    this.#held = false;
    this.#points = [];
  }
}
