import type { EngineSession } from "../../engine/index.ts";
import { view3dRequest } from "./actions.ts";

/** Speeds the bar offers, metres a second. */
export const PACES = { slow: 0.9, normal: 1.8, fast: 3.6 } as const;
export type PaceName = keyof typeof PACES;

/** Heights of eyes over the floor, metres. */
export const EYES = { standing: 1.6, sitting: 1.15, child: 1 } as const;
export type EyesName = keyof typeof EYES;

/** The step a speed is nearest to: the wheel makes any. */
export function paceName(pace: number): PaceName {
  const off = (name: PaceName) => Math.abs(Math.log(Math.max(pace, 0.01) / PACES[name]));
  return (Object.keys(PACES) as PaceName[]).reduce((a, b) => (off(b) < off(a) ? b : a));
}

export function eyesName(eyes: number): EyesName | "own" {
  return (Object.keys(EYES) as EyesName[]).find((n) => Math.abs(EYES[n] - eyes) < 0.005) ?? "own";
}

/** The canvas the 3D view is drawn on. */
export function modelCanvas(from: Element | null): HTMLCanvasElement | null {
  const root = from?.closest(".bidcad-root") ?? document;
  return root.querySelector<HTMLCanvasElement>("#bc-canvas");
}

/** The middle of the 3D view on the canvas, CSS pixels of it. */
export function modelMiddle(session: EngineSession, canvas: HTMLElement): { x: number; y: number } {
  const split = session.store.getState().view3d?.split;
  const half = split?.shown === true ? split.model : undefined;
  return half !== undefined
    ? { x: half.x + half.width / 2, y: half.y + half.height / 2 }
    : { x: canvas.clientWidth / 2, y: canvas.clientHeight / 2 };
}

/** Sends where a stick is held, once a frame at most, and its rest at once. */
export function steerer(session: EngineSession, which: "walk" | "look"): (x: number, y: number) => void {
  let next: [number, number] | null = null;
  let frame: number | null = null;
  const send = () => {
    frame = null;
    if (next !== null) void view3dRequest(session, "view3d.steer", { [which]: next });
    next = null;
  };
  return (x, y) => {
    next = [x, y];
    if (x === 0 && y === 0) {
      if (frame !== null) cancelAnimationFrame(frame);
      send();
    } else frame ??= requestAnimationFrame(send);
  };
}
