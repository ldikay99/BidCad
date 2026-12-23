import type { JsonValue } from "@bidcad/engine-client";
import { asArray, asObject, type JsonObject, num, str } from "../../dialogs/common/json.ts";

/* An animation as `model3d.tour.keys` tells it, and the changes `model3d.tour.change` takes. */

/** Of the stretch to the next key: `null` the automatic smooth motion, or a curve of time. */
export type Ease = "hold" | readonly [number, number, number, number] | null;

export interface CameraKey {
  /** Its number, from 1. */
  key: number;
  /** When the camera gets here. */
  time: number;
  shot: number;
  lens: number;
  roll: number;
  /** Drawing units from the eye; 0: at what it looks at. */
  focus: number;
  /** f-number; 0: everything is sharp. */
  blur: number;
  pause: number;
  ease: Ease;
  /** All the engine says of it, to put it somewhere else. */
  all: JsonObject;
}

export interface Shot {
  shot: number;
  name: string;
  /** Numbers of its keys. */
  first: number;
  last: number;
  from: number;
  to: number;
}

export interface TrackKey {
  time: number;
  value: number;
  ease: Ease;
}

export interface Track {
  channel: string;
  keys: readonly TrackKey[];
}

export interface Animation {
  handle: string;
  name: string;
  closed: boolean;
  seconds: number;
  keys: readonly CameraKey[];
  shots: readonly Shot[];
  tracks: readonly Track[];
}

/** The channels a person can move over time, besides the camera. */
export const TRACKS = ["sunAltitude", "sunAzimuth", "exposure"] as const;
export type TrackChannel = (typeof TRACKS)[number];

/** What a copied key keeps, as `add` takes it. */
const COPIED = ["position", "target", "lens", "roll", "focus", "blur", "pause", "flow", "ease"] as const;

const NAMED: Readonly<Record<string, Ease>> = {
  hold: "hold",
  linear: [0, 0, 1, 1],
  in: [0.42, 0, 1, 1],
  out: [0, 0, 0.58, 1],
  inOut: [0.42, 0, 0.58, 1],
};

export function easeOf(value: JsonValue | undefined): Ease {
  if (typeof value === "string") return NAMED[value] ?? null;
  const [a, b, c, d] = asArray(value);
  return typeof a === "number" && typeof b === "number" && typeof c === "number" && typeof d === "number"
    ? [a, b, c, d]
    : null;
}

export function animationOf(value: JsonValue | undefined): Animation {
  const o = asObject(value);
  return {
    handle: str(o.handle),
    name: str(o.name),
    closed: o.closed === true,
    seconds: num(o.seconds, 0),
    keys: asArray(o.keys).map((v, i) => {
      const k = asObject(v);
      return {
        key: num(k.key, i + 1),
        time: num(k.time, 0),
        shot: num(k.shot, 1),
        lens: num(k.lens, 0),
        roll: num(k.roll, 0),
        focus: num(k.focus, 0),
        blur: num(k.blur, 0),
        pause: num(k.pause, 0),
        ease: easeOf(k.ease),
        all: k,
      };
    }),
    shots: asArray(o.shots).map((v, i) => {
      const s = asObject(v);
      return {
        shot: num(s.shot, i + 1),
        name: str(s.name),
        first: num(s.first, 1),
        last: num(s.last, 1),
        from: num(s.from, 0),
        to: num(s.to, 0),
      };
    }),
    tracks: asArray(o.tracks).map((v) => {
      const t = asObject(v);
      return {
        channel: str(t.channel),
        keys: asArray(t.keys).map((x) => {
          const k = asObject(x);
          return { time: num(k.time, 0), value: num(k.value, 0), ease: easeOf(k.ease) };
        }),
      };
    }),
  };
}

export type Change = JsonObject & { do: string };

export function trackChange(channel: string, keys: readonly TrackKey[]): Change {
  const sorted = [...keys].sort((a, b) => a.time - b.time);
  return {
    do: "track",
    channel,
    keys:
      sorted.length === 0
        ? null
        : sorted.map((k) => ({
            time: k.time,
            value: k.value,
            ...(k.ease === null ? {} : { ease: k.ease === "hold" ? "hold" : [...k.ease] }),
          })),
  };
}

/** What is needed to put a key at another moment, here or in another animation. */
export function copyOf(k: CameraKey): JsonObject {
  const out: JsonObject = {};
  for (const f of COPIED) {
    const v = k.all[f];
    if (v !== undefined && v !== null) out[f] = v;
  }
  return out;
}

/** The shot of a moment: the last one begun. */
export function shotAt(a: Animation, time: number): Shot | null {
  let at: Shot | null = a.shots[0] ?? null;
  for (const s of a.shots) if (s.from <= time + 1e-6) at = s;
  return at;
}

/** The key at a moment, within half an image. */
export function keyAt(a: Animation, time: number, fps: number): CameraKey | null {
  return a.keys.find((k) => Math.abs(k.time - time) <= 0.5 / fps) ?? null;
}
