import type { JsonValue } from "@bidcad/engine-client";
import type { EngineSession } from "../../engine/index.ts";
import { asArray, asObject, bool, num, str } from "../dialogs/common/json.ts";
import type { Material, Rgb } from "./swatch.ts";

function rgb(value: JsonValue | undefined, fallback: Rgb): Rgb {
  const v = asArray(value);
  return v.length === 3 ? [num(v[0], 0), num(v[1], 0), num(v[2], 0)] : fallback;
}

export function materialsOf(value: JsonValue | undefined): Material[] {
  return asArray(asObject(value).materials).map((item) => {
    const m = asObject(item);
    const color = rgb(m.color, [0.8, 0.8, 0.8]);
    const size = asArray(m.patternSize);
    return {
      name: str(m.name),
      color,
      color2: rgb(m.color2, color),
      roughness: num(m.roughness, 0.6),
      metallic: num(m.metallic, 0),
      opacity: num(m.opacity, 1),
      transmission: num(m.transmission, 0),
      emissionStrength: num(m.emissionStrength, 0),
      pattern: str(m.pattern, "none"),
      patternSize: [num(size[0], 1), num(size[1], 1)],
      inDrawing: bool(m.inDrawing),
      raw: m,
    };
  });
}

/** The materials of the library and the drawing, and the names objects use. */
export async function loadMaterials(
  session: EngineSession,
): Promise<{ materials: Material[]; used: string[] }> {
  const [materials, objects] = await Promise.all([
    session.runCommand("model3d.materials", {}),
    session.runCommand("model3d.list", { limit: 100000 }),
  ]);
  const used = new Set(asArray(asObject(objects).objects).map((o) => str(asObject(o).material)));
  used.delete("");
  return { materials: materialsOf(materials), used: [...used] };
}
