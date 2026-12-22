import type { JsonValue } from "@bidcad/engine-client";
import type { EngineSession } from "../../engine/index.ts";
import { asArray, asObject, num, str } from "../dialogs/common/json.ts";

/* What the 3D panels read from the engine, narrowed from its JSON answers. */

export interface SceneReport {
  count: number;
  categories: readonly { category: string; count: number }[];
  cameras: readonly { handle: string; name: string }[];
  metresPerUnit: number;
  settings: SceneSettings;
}

export interface SceneSettings {
  sun: boolean;
  azimuth: number;
  altitude: number;
  sunStrength: number;
  skyStrength: number;
  north: number;
  ground: boolean;
  groundLevel: number;
  groundMaterial: string;
  exposure: number;
  camera: string;
  width: number;
  height: number;
  samples: number;
}

export function sceneSettings(value: JsonValue | undefined): SceneSettings {
  const o = asObject(value);
  return {
    sun: o.sun !== false,
    azimuth: num(o.azimuth, 180),
    altitude: num(o.altitude, 45),
    sunStrength: num(o.sunStrength, 1),
    skyStrength: num(o.skyStrength, 1),
    north: num(o.north, 0),
    ground: o.ground !== false,
    groundLevel: num(o.groundLevel, 0),
    groundMaterial: str(o.groundMaterial),
    exposure: num(o.exposure, 0),
    camera: str(o.camera),
    width: num(o.width, 1600),
    height: num(o.height, 900),
    samples: num(o.samples, 128),
  };
}

export function sceneReport(value: JsonValue | undefined): SceneReport {
  const o = asObject(value);
  return {
    count: num(o.count, 0),
    categories: Object.entries(asObject(o.categories)).map(([category, count]) => ({
      category,
      count: num(count, 0),
    })),
    cameras: asArray(o.cameras).map((c) => {
      const camera = asObject(c);
      return { handle: str(camera.handle), name: str(camera.name) };
    }),
    metresPerUnit: num(o.metresPerUnit, 1),
    settings: sceneSettings(o.settings),
  };
}

export async function loadScene(session: EngineSession): Promise<SceneReport> {
  return sceneReport(await session.runCommand("model3d.scene", {}));
}

export interface Level {
  name: string;
  elevation: number;
  height: number | null;
}

export interface Levels {
  levels: readonly Level[];
  current: string;
}

export function levelsOf(value: JsonValue | undefined): Levels {
  const o = asObject(value);
  return {
    levels: asArray(o.levels).map((l) => {
      const level = asObject(l);
      return {
        name: str(level.name),
        elevation: num(level.elevation, 0),
        height: typeof level.height === "number" ? level.height : null,
      };
    }),
    current: str(o.current),
  };
}

export async function loadLevels(session: EngineSession): Promise<Levels> {
  return levelsOf(await session.runCommand("level", {}));
}
