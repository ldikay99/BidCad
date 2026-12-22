import type { Point3 } from "@bidcad/protocol";

/*
 * The geometry of the view cube. Scene axes: +X east, +Y north, +Z up. A direction is where the eye
 * stands relative to what it looks at, so "Top" is (0,0,1) and "Front" (looking north) is (0,-1,0).
 */

export type Vec = readonly [number, number, number];

export type FaceName = "top" | "bottom" | "front" | "back" | "left" | "right";

export interface Face {
  readonly name: FaceName;
  readonly normal: Vec;
  /** The two axes across the face. */
  readonly u: Vec;
  readonly v: Vec;
}

export const FACES: readonly Face[] = [
  { name: "top", normal: [0, 0, 1], u: [1, 0, 0], v: [0, 1, 0] },
  { name: "bottom", normal: [0, 0, -1], u: [1, 0, 0], v: [0, 1, 0] },
  { name: "front", normal: [0, -1, 0], u: [1, 0, 0], v: [0, 0, 1] },
  { name: "back", normal: [0, 1, 0], u: [1, 0, 0], v: [0, 0, 1] },
  { name: "left", normal: [-1, 0, 0], u: [0, 1, 0], v: [0, 0, 1] },
  { name: "right", normal: [1, 0, 0], u: [0, 1, 0], v: [0, 0, 1] },
];

/** The bounds of the three strips of a face, edge, middle, edge. */
const STRIPS: readonly (readonly [number, number])[] = [
  [-1, -0.56],
  [-0.56, 0.56],
  [0.56, 1],
];

export interface Patch {
  readonly face: Face;
  /** Corners of the patch on the cube (cube half-size 1). */
  readonly corners: readonly Vec[];
  /** Where clicking it looks from: a face, an edge or a corner of the cube. */
  readonly direction: Vec;
}

const add = (a: Vec, b: Vec, k: number): Vec => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k];

export const PATCHES: readonly Patch[] = FACES.flatMap((face) =>
  STRIPS.flatMap(([u0, u1], i) =>
    STRIPS.map(([v0, v1], j) => ({
      face,
      corners: [
        add(add(face.normal, face.u, u0), face.v, v0),
        add(add(face.normal, face.u, u1), face.v, v0),
        add(add(face.normal, face.u, u1), face.v, v1),
        add(add(face.normal, face.u, u0), face.v, v1),
      ],
      direction: add(add(face.normal, face.u, i - 1), face.v, j - 1),
    })),
  ),
);

export interface Basis {
  readonly right: Point3;
  readonly up: Point3;
  readonly forward: Point3;
}

/** The camera's axes for an azimuth (clockwise from north) and an elevation (looking down). */
export function basisOf(azimuth: number, elevation: number): Basis {
  const [sa, ca] = [Math.sin(azimuth), Math.cos(azimuth)];
  const [se, ce] = [Math.sin(elevation), Math.cos(elevation)];
  const right = { x: ca, y: -sa, z: 0 };
  const forward = { x: sa * ce, y: ca * ce, z: -se };
  const up = {
    x: right.y * forward.z - right.z * forward.y,
    y: right.z * forward.x - right.x * forward.z,
    z: right.x * forward.y - right.y * forward.x,
  };
  return { right, up, forward };
}

/** The south-west isometric view: the cube before the engine said where the camera is. */
export const DEFAULT_BASIS: Basis = basisOf(Math.PI / 4, Math.atan(Math.SQRT1_2));

export const dot = (a: Vec, b: Point3): number => a[0] * b.x + a[1] * b.y + a[2] * b.z;

/** Half of the cube on screen, in the view box's units (the box is 100 wide). */
export const HALF = 27;

export function project(p: Vec, basis: Basis): [number, number] {
  return [50 + HALF * dot(p, basis.right), 50 - HALF * dot(p, basis.up)];
}

/** A face is seen when its outward normal points back at the eye. */
export function visible(face: Face, basis: Basis): boolean {
  return dot(face.normal, basis.forward) < -0.02;
}

/** The `view3d.turn` that looks from `direction` (vertical views keep north at the top). */
export function turnTo(direction: Vec): { azimuth: number; elevation: number } {
  const length = Math.hypot(...direction);
  const [x, y, z] = [-direction[0] / length, -direction[1] / length, -direction[2] / length];
  const elevation = Math.asin(Math.max(-1, Math.min(1, -z)));
  const azimuth = Math.hypot(x, y) < 1e-6 ? 0 : Math.atan2(x, y);
  return { azimuth, elevation };
}
