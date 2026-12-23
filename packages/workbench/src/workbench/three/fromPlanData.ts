import type { JsonValue } from "@bidcad/engine-client";
import type { EngineSession } from "../../engine/index.ts";
import { asArray, asObject, num, str } from "../dialogs/common/json.ts";
import { loadScene } from "./queries.ts";
import { type Question, questionsOf, storeysOf } from "./storeys/data.ts";

/* What `model3d.fromplan` answers, read into the shape the palette shows. */

export interface PlanChoices {
  onlySelection: boolean;
  wallHeight: number | null;
  roof: "auto" | "flat" | "gable" | "hip" | "none";
  furniture: boolean;
  lamps: boolean;
  ceilings: boolean;
  services: boolean;
  /** Indices of the plans to use; `null`: all of them. */
  plans: readonly number[] | null;
}

export const DEFAULT_CHOICES: PlanChoices = {
  onlySelection: false,
  wallHeight: null,
  roof: "auto",
  furniture: true,
  lamps: true,
  ceilings: true,
  services: true,
  plans: null,
};

/** The command's parameters for the choices: only what differs from the engine's defaults. */
export function planParams(choices: PlanChoices, selection: readonly string[]): { [key: string]: JsonValue } {
  const params: { [key: string]: JsonValue } = {};
  if (choices.onlySelection && selection.length > 0) params.handles = [...selection];
  if (choices.wallHeight !== null) params.wallHeight = `${choices.wallHeight} m`;
  if (choices.roof !== "auto") params.roof = choices.roof;
  for (const key of ["furniture", "lamps", "ceilings", "services"] as const) {
    if (!choices[key]) params[key] = false;
  }
  if (choices.plans !== null && choices.plans.length > 0)
    params.plans = [...choices.plans].sort((a, b) => a - b);
  return params;
}

export interface FoundRoom {
  name: string;
  /** Square metres. */
  area: number;
  at: readonly [number, number];
}

export interface Doubtful {
  name: string;
  doubt: string;
  sources: readonly string[];
  at: readonly [number, number];
}

export interface LeftOut {
  handle: string;
  what: string;
  reason: string;
  suggestion: string;
}

export interface PlanPreview {
  counts: Readonly<Record<string, number>>;
  rooms: readonly FoundRoom[];
  plans: readonly { title: string; walls: number; rooms: number }[];
  assumptions: readonly string[];
  warnings: readonly string[];
  doubtful: readonly Doubtful[];
  leftOut: readonly LeftOut[];
  leftOutMore: number;
  metresPerUnit: number;
  /** 3D objects already in the drawing. */
  existing: number;
  /** Storeys of the model, and what has to be answered before it can be built. */
  storeys: number;
  questions: readonly Question[];
}

const point = (value: JsonValue | undefined): [number, number] => {
  const v = asArray(value);
  return [num(v[0], 0), num(v[1], 0)];
};
const texts = (value: JsonValue | undefined): string[] => asArray(value).map((v) => str(v));

export function previewOf(value: JsonValue | undefined, existing: number): PlanPreview {
  const o = asObject(value);
  return {
    counts: Object.fromEntries(Object.entries(asObject(o.counts)).map(([k, v]) => [k, num(v, 0)])),
    rooms: asArray(o.rooms).map((r) => {
      const room = asObject(r);
      // The point inside the room is a pair or a {x, y}.
      const at = Array.isArray(room.at)
        ? point(room.at)
        : point([asObject(room.at).x ?? 0, asObject(room.at).y ?? 0]);
      return { name: str(room.name), area: num(room.area, 0), at };
    }),
    plans: asArray(o.plans).map((p) => {
      const plan = asObject(p);
      return { title: str(plan.title), walls: num(plan.walls, 0), rooms: num(plan.rooms, 0) };
    }),
    assumptions: texts(o.assumptions),
    warnings: texts(o.warnings),
    doubtful: asArray(o.doubtful).map((d) => {
      const item = asObject(d);
      return {
        name: str(item.name),
        doubt: str(item.doubt),
        sources: texts(item.sources),
        at: point(item.at),
      };
    }),
    leftOut: asArray(o.leftOut).map((l) => {
      const item = asObject(l);
      return {
        handle: str(item.handle),
        what: str(item.what),
        reason: str(item.reason),
        suggestion: str(item.suggestion),
      };
    }),
    leftOutMore: num(o.leftOutMore, 0),
    metresPerUnit: num(o.metresPerUnit, 1),
    existing,
    storeys: storeysOf(value).storeys.filter((s) => s.used).length,
    questions: questionsOf(value),
  };
}

/** Something an update left for a person to look at. */
export interface PlanConflict {
  /** What happened, as a code with its parameters. */
  code: string;
  params: Readonly<Record<string, JsonValue>>;
  /** The 3D object, and the objects of the plan it comes from. */
  handle: string;
  sources: readonly string[];
  message: string;
  suggestion: string;
}

/** What `model3d.update` and `model3d.follow` leave to look at. */
export function conflictsOf(value: JsonValue | undefined): PlanConflict[] {
  return asArray(asObject(value).conflicts).map((c) => {
    const item = asObject(c);
    return {
      code: str(item.code),
      params: asObject(item.params),
      handle: str(item.handle),
      sources: texts(item.sources),
      message: str(item.message),
      suggestion: str(item.suggestion),
    };
  });
}

/** `arg` is the command's parameters as JSON text, so the preview follows the choices. */
export async function loadPreview(session: EngineSession, arg: string): Promise<PlanPreview> {
  const params = JSON.parse(arg) as { [key: string]: JsonValue };
  const answer = await session.runCommand("model3d.fromplan", { ...params, preview: true });
  const scene = await loadScene(session);
  return previewOf(answer, scene.count);
}
