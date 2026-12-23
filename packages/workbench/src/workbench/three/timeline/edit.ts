import {
  type Animation,
  type CameraKey,
  type Change,
  copyOf,
  type Shot,
  type Track,
  type TrackKey,
  trackChange,
} from "./animation.ts";

/*
 * What a gesture of the person asks of the engine: the changes for `model3d.tour.change` and, while it lasts,
 * where the marks under the pointer are drawn. How the camera moves between keys is the engine's alone.
 *
 * A mark is named by a text: "c3" is the third camera key, "exposure:0" the first key of a row.
 */

export type MarkId = string;
export type Marks = ReadonlySet<MarkId>;

export const cameraMark = (key: number): MarkId => `c${key}`;
export const trackMark = (channel: string, index: number): MarkId => `${channel}:${index}`;

export function cameraKeys(a: Animation, marks: Marks): readonly CameraKey[] {
  return a.keys.filter((k) => marks.has(cameraMark(k.key)));
}

/** The rows with chosen keys, and which. */
export function trackKeys(
  a: Animation,
  marks: Marks,
): readonly { track: Track; chosen: readonly TrackKey[] }[] {
  return a.tracks
    .map((track) => ({ track, chosen: track.keys.filter((_, i) => marks.has(trackMark(track.channel, i))) }))
    .filter((r) => r.chosen.length > 0);
}

export function timeOfMark(a: Animation, id: MarkId): number | null {
  const at = id.lastIndexOf(":");
  if (at < 0) return a.keys.find((k) => cameraMark(k.key) === id)?.time ?? null;
  return a.tracks.find((t) => t.channel === id.slice(0, at))?.keys[Number(id.slice(at + 1))]?.time ?? null;
}

/** The first and the last moment of some marks. */
export function spanOf(a: Animation, marks: Marks): { from: number; to: number } | null {
  let from = Number.POSITIVE_INFINITY;
  let to = Number.NEGATIVE_INFINITY;
  for (const id of marks) {
    const t = timeOfMark(a, id);
    if (t === null) continue;
    from = Math.min(from, t);
    to = Math.max(to, t);
  }
  return from <= to ? { from, to } : null;
}

export interface Draft {
  changes: readonly Change[];
  /** Where a mark is drawn while the gesture lasts. */
  place: (id: MarkId, time: number) => number;
}

/** Marks moved by some seconds. `ripple`: the later ones of the same row go along. */
export function move(a: Animation, marks: Marks, by: number, ripple: boolean): Draft {
  const cameras = cameraKeys(a, marks);
  const rows = trackKeys(a, marks);
  const changes: Change[] = [];
  if (cameras.length > 0) {
    changes.push({ do: "move", keys: cameras.map((k) => k.key), by, ...(ripple ? { ripple: true } : {}) });
  }
  const after = new Map<string, number>();
  // By their numbers: at a cut two keys have one moment.
  const first = cameras[0]?.key ?? Number.POSITIVE_INFINITY;
  const later = new Set(ripple ? a.keys.filter((k) => k.key > first).map((k) => cameraMark(k.key)) : []);
  for (const { track, chosen } of rows) {
    const from = chosen[0]?.time ?? 0;
    after.set(track.channel, from);
    const goes = (k: TrackKey) => chosen.includes(k) || (ripple && k.time > from);
    changes.push(
      trackChange(
        track.channel,
        track.keys.map((k) => (goes(k) ? { ...k, time: Math.max(0, k.time + by) } : k)),
      ),
    );
  }
  return {
    changes,
    place: (id, time) => {
      const from = after.get(id.slice(0, Math.max(0, id.lastIndexOf(":"))));
      const goes = marks.has(id) || later.has(id) || (ripple && from !== undefined && time > from);
      return goes ? Math.max(0, time + by) : time;
    },
  };
}

/** Copies of marks, moved by some seconds; the marks themselves stay. */
export function duplicate(a: Animation, marks: Marks, by: number): readonly Change[] {
  const cameras = cameraKeys(a, marks);
  const changes: Change[] = [];
  const first = cameras[0];
  if (first) changes.push({ do: "copy", keys: cameras.map((k) => k.key), to: first.time + by });
  for (const { track, chosen } of trackKeys(a, marks)) {
    changes.push(
      trackChange(track.channel, [...track.keys, ...chosen.map((k) => ({ ...k, time: k.time + by }))]),
    );
  }
  return changes;
}

/** Marks spread or drawn together about the moment `from`. `ripple`: the later ones keep their distance. */
export function stretch(a: Animation, marks: Marks, from: number, factor: number, ripple: boolean): Draft {
  const at = (t: number) => from + (t - from) * factor;
  const cameras = cameraKeys(a, marks);
  const last = cameras.at(-1);
  const by = last === undefined ? 0 : at(last.time) - last.time;
  const later = last === undefined || !ripple || by === 0 ? [] : a.keys.filter((k) => k.key > last.key);
  const changes: Change[] = [];
  if (cameras.length > 0) {
    changes.push({ do: "stretch", keys: cameras.map((k) => k.key), from, factor });
  }
  // Never through each other: what belongs to a shot is told by the order of the keys.
  if (later.length > 0) {
    const room: Change = { do: "move", keys: later.map((k) => k.key), by };
    if (by > 0) changes.unshift(room);
    else changes.push(room);
  }
  for (const { track, chosen } of trackKeys(a, marks)) {
    changes.push(
      trackChange(
        track.channel,
        track.keys.map((k) => (chosen.includes(k) ? { ...k, time: Math.max(0, at(k.time)) } : k)),
      ),
    );
  }
  const goes = new Set(later.map((k) => cameraMark(k.key)));
  return {
    changes,
    place: (id, time) => (marks.has(id) ? Math.max(0, at(time)) : goes.has(id) ? time + by : time),
  };
}

export function remove(a: Animation, marks: Marks, ripple: boolean): readonly Change[] {
  const cameras = cameraKeys(a, marks);
  const changes: Change[] = [];
  if (cameras.length > 0) {
    changes.push({ do: "delete", keys: cameras.map((k) => k.key), ...(ripple ? { ripple: true } : {}) });
  }
  for (const { track, chosen } of trackKeys(a, marks)) {
    changes.push(
      trackChange(
        track.channel,
        track.keys.filter((k) => !chosen.includes(k)),
      ),
    );
  }
  return changes;
}

/** The least time between two keys, seconds. */
const INSTANT = 0.05;

/** What was copied: it can go to another animation. */
export interface Copied {
  cameras: readonly { after: number; fields: ReturnType<typeof copyOf>; cut: boolean }[];
  tracks: readonly { channel: string; keys: readonly TrackKey[] }[];
}

export function copy(a: Animation, marks: Marks): Copied | null {
  const span = spanOf(a, marks);
  if (span === null) return null;
  const starts = new Set(a.shots.slice(1).map((s) => s.first));
  return {
    cameras: cameraKeys(a, marks).map((k, i) => ({
      after: k.time - span.from,
      fields: copyOf(k),
      cut: i > 0 && starts.has(k.key),
    })),
    tracks: trackKeys(a, marks).map(({ track, chosen }) => ({
      channel: track.channel,
      keys: chosen.map((k) => ({ ...k, time: k.time - span.from })),
    })),
  };
}

export function paste(a: Animation, what: Copied, time: number): readonly Change[] {
  return [
    ...what.cameras.map(
      // Two keys added at one moment would be one key: at a cut the second comes an instant later.
      (c, i): Change => ({
        do: "add",
        time: time + c.after + (c.cut && c.after === what.cameras[i - 1]?.after ? INSTANT : 0),
        ...c.fields,
        ...(c.cut ? { cut: true } : {}),
      }),
    ),
    ...what.tracks.map((t) =>
      trackChange(t.channel, [
        ...(a.tracks.find((x) => x.channel === t.channel)?.keys ?? []),
        ...t.keys.map((k) => ({ ...k, time: k.time + time })),
      ]),
    ),
  ];
}

/** The place a shot takes among the others when its middle is dragged to a moment. */
export function placeOfShot(shots: readonly Shot[], shot: number, middle: number): number {
  return shots.filter((s) => s.shot !== shot && (s.from + s.to) / 2 < middle).length;
}

/** A shot put at another place (from 0) of the film; the others close up. */
export function reorder(a: Animation, shot: number, place: number): readonly Change[] {
  const moved = a.shots.find((s) => s.shot === shot);
  if (moved === undefined) return [];
  const order = a.shots.filter((s) => s !== moved);
  order.splice(place, 0, moved);
  if (order.every((s, i) => s === a.shots[i])) return [];
  // One after another they go beyond the end, the last one first, and all come back together: so no shot is ever
  // inside another one, and the engine keeps its keys, its name and its cut.
  const away = Math.ceil(a.seconds) + 1;
  const changes: Change[] = [];
  let end = order.reduce((sum, s) => sum + s.to - s.from, 0);
  for (const s of order.toReversed()) {
    end -= s.to - s.from;
    const keys = a.keys.filter((k) => k.key >= s.first && k.key <= s.last).map((k) => k.key);
    changes.push({ do: "move", keys, by: away + end - s.from });
  }
  changes.push({ do: "move", keys: a.keys.map((k) => k.key), by: -away });
  return changes;
}
