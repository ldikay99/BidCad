import type { JsonValue, Tour3dParams } from "@bidcad/engine-client";
import { type FakeEngine, fakeCamera3d, fakeView3d } from "@bidcad/engine-client/testing";
import { act } from "@testing-library/react";
import { type Answer, show3dView, threeEngine } from "./three.ts";

/*
 * An engine with one animation that can be changed: a stand-in for `model3d.tour.*` and `view3d.tour`, simple
 * enough to know what comes out, for tests of the interface.
 */

export interface FakeKey {
  time: number;
  pause: number;
  lens: number;
  roll: number;
  focus: number;
  blur: number;
  cut: boolean;
  ease: number[] | string | null;
}

type Row = { channel: string; keys: { time: number; value: number; ease?: JsonValue }[] };
type Obj = Record<string, JsonValue>;

export interface TourEngine {
  engine: FakeEngine;
  /** What `model3d.tour.change` was asked, one entry for each step of undo. */
  changes: Obj[][];
  /** Every `view3d.tour` request. */
  asked: () => Tour3dParams[];
  /** The params of every run of a command. */
  ran: (id: string) => Obj[];
  /** Where the keys are now. */
  times: () => number[];
  keys: () => readonly FakeKey[];
  undo: () => void;
  /** A key is pressed in the 3D view. */
  press: (key: number) => void;
  /** The 3D view says where the animation is. */
  at: (time: number, playing?: boolean) => void;
}

const key = (time: number, over: Partial<FakeKey> = {}): FakeKey => ({
  time,
  pause: 0,
  lens: 24,
  roll: 0,
  focus: 0,
  blur: 0,
  cut: false,
  ease: null,
  ...over,
});

export function fakeKeys(times: readonly number[], over: Record<number, Partial<FakeKey>> = {}): FakeKey[] {
  return times.map((time, i) => key(time, over[i + 1]));
}

/** `keys` empty: the drawing has no animation yet. */
export function tourEngine(
  start: { keys?: FakeKey[]; tracks?: Row[] } = {},
  answers: Record<string, Answer> = {},
): TourEngine {
  let keys = start.keys ?? fakeKeys([0, 4, 8]);
  let tracks = start.tracks ?? [];
  const history: { keys: FakeKey[]; tracks: Row[] }[] = [];
  const changes: Obj[][] = [];
  const ran: { id: string; params: Obj }[] = [];
  let here = 0;

  const seconds = () => {
    const last = keys.at(-1);
    return last === undefined ? 0 : last.time + last.pause;
  };
  const report = (selected: readonly FakeKey[] = []): JsonValue => {
    let shot = 1;
    const rows = keys.map((k, i) => {
      if (k.cut && i > 0) shot++;
      const { cut: _, ...rest } = k;
      return { ...rest, key: i + 1, shot, position: [i, 0, 1.6], target: [i, 1, 1.6], flow: 1 };
    });
    const shots = [...new Set(rows.map((k) => k.shot))].map((n) => {
      const own = rows.filter((k) => k.shot === n);
      const next = rows.find((k) => k.shot === n + 1);
      return {
        shot: n,
        name: "",
        first: own[0]?.key ?? 1,
        last: own.at(-1)?.key ?? 1,
        from: own[0]?.time ?? 0,
        to: next?.time ?? seconds(),
      };
    });
    return {
      handle: "A1",
      name: "Visit",
      closed: false,
      seconds: seconds(),
      keys: rows,
      shots,
      tracks: tracks as unknown as JsonValue,
      selected: selected.map((k) => keys.indexOf(k) + 1).filter((n) => n > 0),
    };
  };
  const list = (): JsonValue => ({
    tours:
      keys.length === 0
        ? []
        : [
            {
              handle: "A1",
              name: "Visit",
              closed: false,
              seconds: seconds(),
              arrivals: keys.map((k) => k.time),
              stops: keys.map((k, i) => ({ stop: i + 1, seconds: 4, pause: k.pause, lens: k.lens })),
            },
          ],
  });
  const change = (params: Obj): JsonValue => {
    history.push({ keys: keys.map((k) => ({ ...k })), tracks: structuredClone(tracks) });
    const all = params.changes as Obj[];
    changes.push(all);
    const before = keys;
    const touched: FakeKey[] = [];
    const of = (c: Obj) =>
      ((c.keys as number[] | undefined) ?? []).flatMap((n) => {
        const k = before[n - 1];
        return k === undefined ? [] : [k];
      });
    for (const c of all) {
      const chosen = c.do === "track" ? [] : of(c);
      const fields = Object.fromEntries(
        ["lens", "roll", "focus", "blur", "pause", "ease", "cut"].flatMap((f) => (f in c ? [[f, c[f]]] : [])),
      ) as Partial<FakeKey>;
      switch (c.do) {
        case "add": {
          const k = key(c.time as number, fields);
          keys = [...keys, k];
          touched.push(k);
          break;
        }
        case "set":
          for (const k of chosen) Object.assign(k, fields);
          touched.push(...chosen);
          break;
        case "move": {
          const from = Math.min(...chosen.map((k) => k.time));
          const goes = c.ripple === true ? before.filter((k) => k.time >= from) : chosen;
          for (const k of goes) k.time += c.by as number;
          touched.push(...chosen);
          break;
        }
        case "stretch":
          for (const k of chosen)
            k.time = (c.from as number) + (k.time - (c.from as number)) * (c.factor as number);
          touched.push(...chosen);
          break;
        case "copy": {
          const by = (c.to as number) - (chosen[0]?.time ?? 0);
          const made = chosen.map((k) => ({ ...k, time: k.time + by }));
          keys = [...keys, ...made];
          touched.push(...made);
          break;
        }
        case "delete":
          keys = keys.filter((k) => !chosen.includes(k));
          break;
        case "track":
          tracks = tracks.filter((x) => x.channel !== c.channel);
          if (c.keys !== null) tracks.push({ channel: c.channel as string, keys: c.keys as Row["keys"] });
          break;
        default:
          throw new Error(`no such change: ${String(c.do)}`);
      }
    }
    keys = [...keys].sort((a, b) => a.time - b.time);
    return report(touched);
  };
  const COUNT = 50;
  const all: Record<string, Answer> = {
    "model3d.tour.list": list,
    "model3d.tour.check": { ok: true, findings: [] },
    "model3d.tour.keys": () => report(),
    "model3d.tour.change": (p) => change(p as Obj),
    "model3d.tour.curves": (p) => ({
      channels: (p.channels as string[]).map((channel) => ({
        channel,
        unit: "",
        min: 0,
        max: 1,
        values: Array.from({ length: COUNT }, (_, i) => 0.5 + 0.5 * Math.sin(i / 6 + channel.length)),
      })),
    }),
    "model3d.tour.new": () => {
      keys = [key(0)];
      return { handle: "A1", name: "Visit", ok: true, findings: [] };
    },
    "model3d.tour.build": () => {
      keys = fakeKeys([0, 4, 8]);
      tracks = [
        {
          channel: "build",
          keys: [
            { time: 0, value: 0 },
            { time: 2, value: 1 },
          ],
        },
      ];
      return { handle: "A1", name: "Model being built", ok: true, findings: [] };
    },
    "model3d.tour.film": () => {
      keys = fakeKeys([0, 4, 4, 9], { 3: { cut: true } });
      return { handle: "A1", name: "Visit", ok: true, findings: [] };
    },
    "model3d.tour.delete": () => {
      keys = [];
      return {};
    },
    "model3d.tour.shot": () => ({ handle: "A1", ok: true, findings: [] }),
    ...answers,
  };
  // As the engine: whoever runs a command, a delta says that it ran.
  const engine = threeEngine(
    Object.fromEntries(
      Object.entries(all).map(([id, answer]): [string, Answer] => [
        id,
        (params) => {
          ran.push({ id, params: params as Obj });
          const value = typeof answer === "function" ? answer(params) : answer;
          if (
            !(value instanceof Error) &&
            !(value instanceof Promise) &&
            !/(list|keys|curves|check)$/.test(id)
          ) {
            engine.pushDelta({
              committed: [
                { kind: "execute", id, params: params as JsonValue, pickfirst: [], snapshot: false },
              ],
            });
          }
          return value;
        },
      ]),
    ),
  );
  let look: "camera" | "free" = "camera";
  let chosen: number[] = [];
  const status = (playing: boolean) => ({
    handle: "A1",
    playing,
    duration: seconds(),
    look,
    keys: chosen,
  });
  let told = "";
  const at = (time: number, playing = false) => {
    here = time;
    show3dView(engine, { tour: status(playing) });
    act(() => engine.emitCamera3d(fakeCamera3d({ tourTime: time })));
  };
  engine.handleExt("view3d.tour", (p) => {
    const playing = p.action === "play";
    if (typeof p.time === "number") here = p.time;
    look = p.look ?? look;
    chosen = p.keys ?? chosen;
    const tour = p.action === "close" ? null : status(playing);
    // Like the engine: only what is new is told.
    const now = JSON.stringify(tour);
    if (now !== told) engine.pushDelta({ view3d: fakeView3d({ on: true, objects: 3, tour }) });
    told = now;
    engine.emitCamera3d(fakeCamera3d({ tourTime: here }));
    return { value: { tour, time: here, recording: false, samples: [] } };
  });
  return {
    engine,
    changes,
    asked: () => engine.callsOf("view3d.tour").map((c) => c.params as Tour3dParams),
    ran: (id) => ran.filter((r) => r.id === id).map((r) => r.params),
    times: () => keys.map((k) => k.time),
    keys: () => keys,
    undo: () => {
      const was = history.pop();
      if (was === undefined) return;
      ({ keys, tracks } = was);
      act(() => {
        engine.pushDelta({
          committed: [{ kind: "execute", id: "undo", params: {}, pickfirst: [], snapshot: true }],
        });
      });
    },
    press: (n) => {
      chosen = [n];
      show3dView(engine, { tour: status(false) });
    },
    at,
  };
}
