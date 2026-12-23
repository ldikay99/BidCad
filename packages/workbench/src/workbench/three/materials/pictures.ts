import { MaterialPictures } from "@bidcad/engine-client";
import type { Material } from "../swatch.ts";

type Pictures = Pick<MaterialPictures, "picture">;

/** One worker for all pictures of materials of the page. */
let shared: Pictures | null = null;

export function materialPictures(): Pictures {
  shared ??= new MaterialPictures();
  return shared;
}

/** Tests give their own. */
export function setMaterialPictures(p: Pictures | null): void {
  shared = p;
  swatches.clear();
}

const swatches = new Map<string, Promise<ImageBitmap | null>>();
const MOST = 200;
const SIDE = 96;

/** The small picture of a material with layers, made once for each look. */
export function livingSwatch(m: Material): Promise<ImageBitmap | null> {
  const key = JSON.stringify(m.raw);
  let made = swatches.get(key);
  if (made === undefined) {
    if (swatches.size >= MOST) swatches.delete(swatches.keys().next().value ?? "");
    made = materialPictures().picture(`swatch ${key}`, { material: m.raw, shape: "ball", side: SIDE });
    swatches.set(key, made);
  }
  return made;
}
