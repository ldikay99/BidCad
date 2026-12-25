/* Where the controls over the 3D view have room, so that none lies over another (CSS pixels). */

/** The first row belongs to the switch of the views, when it is above this view. */
export const UNDER_SWITCH = 56;
/** The same where its buttons are made for fingers. */
export const UNDER_SWITCH_FINGER = 66;
export const EDGE = 8;
/** Between two controls. */
const GAP = 4;

/** How high the ways to move are: with their names, small in two columns, and small in four. */
const MOVES = { large: 322, small: 226, flat: 98 } as const;
/** Two columns for fingers have higher buttons. */
const SMALL_FINGER = 274;
const FLAT_FINGER = 118;
const CUBE = { usual: 112, small: 80 } as const;
/** A tab that brings a control back. */
const TAB = { mouse: 30, finger: 46 } as const;

export type MoveSize = "large" | "small" | "flat";

export interface Corner {
  /** `null`: no room for it, the toolbar and the plan's own ways do the same. */
  cube: "usual" | "small" | null;
  moves: MoveSize | null;
  /** The ways to move are at the other edge, not under the cube. */
  beside: boolean;
}

/** How high the tools at the lower edge are in so many rows. */
const ROW = { mouse: 28, finger: 48 } as const;

/** How many rows of tools a view of this height has room for without taking that of the ways to move. */
export function toolRows(height: number, top: number, finger: boolean): number {
  const [row, moves] = finger ? [ROW.finger, FLAT_FINGER] : [ROW.mouse, MOVES.flat];
  return height - top - 3 * EDGE - moves >= 2 * row + 12 ? 2 : 1;
}

/**
 * The view cube and the ways to move in `room` pixels of height: under each other where both fit, else at the
 * two edges, and always as large as there is room for.
 */
export function cornerOf(room: number, o: { finger: boolean; cubeOpen: boolean }): Corner {
  const small = o.finger ? SMALL_FINGER : MOVES.small;
  const flat = o.finger ? FLAT_FINGER : MOVES.flat;
  const top = GAP + (o.cubeOpen ? CUBE.usual : o.finger ? TAB.finger : TAB.mouse);
  if (room >= top + MOVES.large) return { cube: "usual", moves: "large", beside: false };
  if (room >= top + small) return { cube: "usual", moves: "small", beside: false };
  if (room >= small) return { cube: "usual", moves: "small", beside: true };
  if (room >= CUBE.usual) return { cube: "usual", moves: "flat", beside: true };
  if (room >= flat) return { cube: "small", moves: "flat", beside: true };
  return { cube: room >= CUBE.small ? "small" : null, moves: null, beside: true };
}
