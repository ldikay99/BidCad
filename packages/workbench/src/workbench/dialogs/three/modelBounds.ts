/*
 * The size of a 3D file, read before it is inserted so the person can pick the units. Only the extents
 * are read, in the file's own numbers; the engine does the real import. Long files are read in slices so
 * the page stays responsive.
 */

export type Extents = readonly [number, number, number];

/** Larger files are inserted without a preview. */
export const PREVIEW_LIMIT = 40 * 1024 * 1024;
const SLICE = 20_000;

interface Box {
  min: number[];
  max: number[];
}

const empty = (): Box => ({ min: [Infinity, Infinity, Infinity], max: [-Infinity, -Infinity, -Infinity] });

function add(box: Box, p: readonly number[]) {
  for (let i = 0; i < 3; i++) {
    const v = p[i] ?? Number.NaN;
    if (!Number.isFinite(v)) return;
    box.min[i] = Math.min(box.min[i] ?? v, v);
    box.max[i] = Math.max(box.max[i] ?? v, v);
  }
}

const pause = () => new Promise<void>((resolve) => setTimeout(resolve, 0));
const extents = (box: Box): Extents | null => {
  const size = box.max.map((v, i) => v - (box.min[i] ?? 0));
  return size.every((v) => Number.isFinite(v) && v >= 0) ? [size[0] ?? 0, size[1] ?? 0, size[2] ?? 0] : null;
};

async function obj(bytes: ArrayBuffer): Promise<Box> {
  const text = new TextDecoder().decode(bytes);
  const box = empty();
  const vertex = /^v\s+(\S+)\s+(\S+)\s+(\S+)/gm;
  let n = 0;
  for (let m = vertex.exec(text); m !== null; m = vertex.exec(text)) {
    add(box, [Number(m[1]), Number(m[2]), Number(m[3])]);
    if (++n % SLICE === 0) await pause();
  }
  return box;
}

async function stl(bytes: ArrayBuffer): Promise<Box> {
  const box = empty();
  const view = new DataView(bytes);
  const triangles = bytes.byteLength >= 84 ? view.getUint32(80, true) : 0;
  if (bytes.byteLength === 84 + triangles * 50) {
    for (let t = 0; t < triangles; t++) {
      for (let v = 0; v < 3; v++) {
        const at = 84 + t * 50 + 12 + v * 12;
        add(box, [view.getFloat32(at, true), view.getFloat32(at + 4, true), view.getFloat32(at + 8, true)]);
      }
      if (t % SLICE === SLICE - 1) await pause();
    }
    return box;
  }
  const text = new TextDecoder().decode(bytes);
  const vertex = /vertex\s+(\S+)\s+(\S+)\s+(\S+)/g;
  let n = 0;
  for (let m = vertex.exec(text); m !== null; m = vertex.exec(text)) {
    add(box, [Number(m[1]), Number(m[2]), Number(m[3])]);
    if (++n % SLICE === 0) await pause();
  }
  return box;
}

interface Gltf {
  scenes?: { nodes?: number[] }[];
  scene?: number;
  nodes?: {
    mesh?: number;
    children?: number[];
    matrix?: number[];
    translation?: number[];
    rotation?: number[];
    scale?: number[];
  }[];
  meshes?: { primitives?: { attributes?: { POSITION?: number } }[] }[];
  accessors?: { min?: number[]; max?: number[] }[];
}

/** Column-major 4x4, as glTF has it. */
function localMatrix(node: NonNullable<Gltf["nodes"]>[number]): number[] {
  if (node.matrix?.length === 16) return node.matrix;
  const [x = 0, y = 0, z = 0, w = 1] = node.rotation ?? [];
  const [sx = 1, sy = 1, sz = 1] = node.scale ?? [];
  const [tx = 0, ty = 0, tz = 0] = node.translation ?? [];
  return [
    (1 - 2 * (y * y + z * z)) * sx,
    2 * (x * y + z * w) * sx,
    2 * (x * z - y * w) * sx,
    0,
    2 * (x * y - z * w) * sy,
    (1 - 2 * (x * x + z * z)) * sy,
    2 * (y * z + x * w) * sy,
    0,
    2 * (x * z + y * w) * sz,
    2 * (y * z - x * w) * sz,
    (1 - 2 * (x * x + y * y)) * sz,
    0,
    tx,
    ty,
    tz,
    1,
  ];
}

function multiply(a: readonly number[], b: readonly number[]): number[] {
  const out = new Array<number>(16).fill(0);
  for (let c = 0; c < 4; c++) {
    for (let r = 0; r < 4; r++) {
      for (let k = 0; k < 4; k++)
        out[c * 4 + r] = (out[c * 4 + r] ?? 0) + (a[k * 4 + r] ?? 0) * (b[c * 4 + k] ?? 0);
    }
  }
  return out;
}

function gltf(json: Gltf): Box {
  const box = empty();
  const identity = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
  const nodes = json.nodes ?? [];
  const roots = json.scenes?.[json.scene ?? 0]?.nodes ?? nodes.map((_, i) => i);
  let visited = 0;
  const walk = (index: number, parent: readonly number[], depth: number) => {
    const node = nodes[index];
    // A hostile file may make a loop of nodes.
    if (node === undefined || depth > 64 || ++visited > 10_000) return;
    const m = multiply(parent, localMatrix(node));
    for (const primitive of json.meshes?.[node.mesh ?? -1]?.primitives ?? []) {
      const accessor = json.accessors?.[primitive.attributes?.POSITION ?? -1];
      if (accessor?.min === undefined || accessor.max === undefined) continue;
      for (let corner = 0; corner < 8; corner++) {
        const p = [0, 1, 2].map((i) => (corner & (1 << i) ? accessor.max?.[i] : accessor.min?.[i]) ?? 0);
        add(
          box,
          [0, 1, 2].map(
            (r) =>
              (m[r] ?? 0) * (p[0] ?? 0) +
              (m[4 + r] ?? 0) * (p[1] ?? 0) +
              (m[8 + r] ?? 0) * (p[2] ?? 0) +
              (m[12 + r] ?? 0),
          ),
        );
      }
    }
    for (const child of node.children ?? []) walk(child, m, depth + 1);
  };
  for (const root of roots) walk(root, identity, 0);
  return box;
}

/** The JSON of a GLB (binary) or glTF (text) file. */
function gltfJson(name: string, bytes: ArrayBuffer): Gltf {
  if (!/\.glb$/i.test(name)) return JSON.parse(new TextDecoder().decode(bytes)) as Gltf;
  const view = new DataView(bytes);
  const length = view.getUint32(12, true);
  return JSON.parse(new TextDecoder().decode(new Uint8Array(bytes, 20, length))) as Gltf;
}

/** Width, depth, height in the file's numbers, or `null` when they cannot be read. */
export async function modelExtents(name: string, bytes: ArrayBuffer): Promise<Extents | null> {
  if (bytes.byteLength > PREVIEW_LIMIT) return null;
  try {
    if (/\.obj$/i.test(name)) return extents(await obj(bytes));
    if (/\.stl$/i.test(name)) return extents(await stl(bytes));
    if (/\.(glb|gltf)$/i.test(name)) return extents(gltf(gltfJson(name, bytes)));
  } catch {
    return null;
  }
  return null;
}
