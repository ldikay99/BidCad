import type { JsonValue } from "@bidcad/engine-client";
import { useEffect, useState } from "react";
import { activeDocument, useEngineSession, useEngineState } from "../../../engine/index.ts";
import { asArray, asObject, num, str } from "../../dialogs/common/json.ts";
import { fontListFromEngine, fontOptions } from "../../dialogs/textstyle/model.ts";
import { materialsOf } from "../../three/materialsData.ts";
import { type Levels, levelsOf, loadScene } from "../../three/queries.ts";

export interface Opening {
  kind: string;
  width: number;
  height: number;
  sill: number;
  offset: number;
}

export interface ModelObject {
  handle: string;
  name: string;
  category: string;
  /** "box", "wall", "component", "light", "camera"... */
  shape: string;
  /** The library id of a component, else empty. */
  component: string;
  numbers: Readonly<Record<string, number>>;
  /** The words of its shape: what letters say, their font. */
  words: Readonly<Record<string, string>>;
  /** What of its shape is on or off. */
  flags: Readonly<Record<string, boolean>>;
  params: Readonly<Record<string, number>>;
  openings: readonly Opening[];
  material: string;
  parts: Readonly<Record<string, string>>;
  /** The document id of the object, when it has one. */
  id: string;
  /** Lowest point, drawing units. */
  elevation: number;
}

export interface ModelData {
  objects: readonly ModelObject[];
  materials: readonly string[];
  levels: Levels;
  metresPerUnit: number;
  /** The fonts the engine has, asked when letters are selected. */
  fonts: readonly string[];
}

const numbersOf = (value: JsonValue | undefined): Record<string, number> =>
  Object.fromEntries(
    Object.entries(asObject(value)).flatMap(([k, v]) => (typeof v === "number" ? [[k, v] as const] : [])),
  );

export function modelObjectsOf(value: JsonValue | undefined): ModelObject[] {
  return asArray(asObject(value).objects).map((item) => {
    const o = asObject(item);
    const shape = asObject(o.shape);
    return {
      handle: str(o.handle),
      name: str(o.name),
      category: str(o.category),
      shape: str(shape.type),
      component: str(shape.id),
      numbers: {
        ...numbersOf(o.shape),
        // A building without tiers: its storeys.
        ...(asArray(shape.tiers).length === 1
          ? { floors: num(asObject(asArray(shape.tiers)[0]).floors, 1) }
          : {}),
      },
      words: Object.fromEntries(
        Object.entries(shape).flatMap(([k, v]) => (typeof v === "string" ? [[k, v] as const] : [])),
      ),
      flags: Object.fromEntries(
        Object.entries(shape).flatMap(([k, v]) => (typeof v === "boolean" ? [[k, v] as const] : [])),
      ),
      params: numbersOf(shape.params),
      openings: asArray(shape.openings).map((w) => {
        const opening = asObject(w);
        return {
          kind: str(opening.kind),
          width: num(opening.width, 0),
          height: num(opening.height, 0),
          sill: num(opening.sill, 0),
          offset: num(opening.offset, 0),
        };
      }),
      material: str(o.material),
      parts: Object.fromEntries(Object.entries(asObject(o.parts)).map(([k, v]) => [k, str(v)])),
      id: str(asObject(o.info).id),
      elevation: num(asArray(o.min)[2], 0),
    };
  });
}

/**
 * The 3D objects of the selection, asked again when the selection or the drawing changes; `null` when the
 * selection holds none.
 */
export function useModelObjects(): ModelData | null {
  const session = useEngineSession();
  const ready = useEngineState((s) => s.status === "ready");
  const selection = useEngineState((s) => s.selection);
  const revision = useEngineState((s) => activeDocument(s)?.revision ?? -1);
  const [data, setData] = useState<ModelData | null>(null);
  const wanted = ready && selection.length > 0 && selection.length <= 500;

  // biome-ignore lint/correctness/useExhaustiveDependencies: `revision` is the trigger.
  useEffect(() => {
    if (!wanted) {
      setData(null);
      return;
    }
    let current = true;
    (async () => {
      try {
        // Refused when nothing of the selection is 3D.
        const objects = modelObjectsOf(await session.runCommand("model3d.get", { handles: [...selection] }));
        const letters = objects.some((o) => o.shape === "text");
        const [materials, levels, scene, fonts] = await Promise.all([
          session.runCommand("model3d.materials", {}),
          session.runCommand("level", {}),
          loadScene(session),
          letters
            ? session.runCommand("fonts.list", {}).then((v) => fontOptions(fontListFromEngine(v), []))
            : [],
        ]);
        if (!current) return;
        setData({
          objects,
          materials: materialsOf(materials).map((m) => m.name),
          levels: levelsOf(levels),
          metresPerUnit: scene.metresPerUnit,
          fonts: fonts.map((f) => f.name),
        });
      } catch {
        if (current) setData(null);
      }
    })();
    return () => {
      current = false;
    };
  }, [session, wanted, selection, revision]);

  return wanted ? data : null;
}
