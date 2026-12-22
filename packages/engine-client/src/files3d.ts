// 3D files: `export3d` gives the files of a format (Blender: the model and a script; OBJ: with its materials
// and images), `packFiles` makes them one download, `import3d` reads one with the files beside it.
import type { Export3dParams, JsonValue, Problem3d } from "@bidcad/protocol";
import type { EngineClient } from "./client.ts";
import { type ZipEntry, zipFiles } from "./zip.ts";

export type Export3dFormat = "glb" | "blender" | "obj" | "stl";

export interface Export3dOptions {
  format: Export3dFormat;
  /** Only these objects (default: everything), or only what is selected. */
  handles?: readonly string[];
  selection?: boolean;
  /** Bake the materials' patterns into images, and their side in pixels. */
  textures?: boolean;
  textureSize?: number;
  /** The sun and the ground of the render settings. */
  sun?: boolean;
  ground?: boolean;
  /** Objects of the plan with a thickness or height. */
  planObjects?: boolean;
  /** Largest distance between a curve and its facets, drawing units. */
  tolerance?: number;
  /** Of an STL or OBJ file: its unit (`mm`, `m`, `in`) and the axis that points up. */
  unit?: string;
  up?: "y" | "z";
}

export interface NamedFile extends ZipEntry {
  mime: string;
}

export interface Export3dResult {
  format: string;
  files: NamedFile[];
  /** Objects that could not be made into a solid, and why. */
  problems: Problem3d[];
  /** What was exported, for the person. */
  message: string;
}

/** Export the 3D model of the active drawing. Rejects with `EngineError`. */
export async function export3d(
  engine: Pick<EngineClient, "ext">,
  options: Export3dOptions,
  signal?: AbortSignal,
): Promise<Export3dResult> {
  const params = Object.fromEntries(Object.entries(options).filter(([, v]) => v !== undefined));
  const request: Export3dParams = { params: params as { [key: string]: JsonValue } };
  const { value, bytes } = await engine.ext("view3d.export", request, signal ? { signal } : {});
  const data = bytes ?? new ArrayBuffer(0);
  return {
    format: value.format,
    problems: value.problems,
    message: value.message,
    files: value.files.map((f) => ({
      name: f.name,
      mime: f.mime,
      bytes: new Uint8Array(data, f.offset, f.length),
    })),
  };
}

/** The files as one: itself when there is one, else a zip called `name` that keeps them together. */
export function packFiles(files: readonly NamedFile[], name: string): NamedFile {
  const [only] = files;
  if (only && files.length === 1) return only;
  return { name: `${name.replace(/\.[^.]*$/, "")}.zip`, mime: "application/zip", bytes: zipFiles(files) };
}

/** Save each file as a download of its own. */
export function downloadFiles(files: readonly NamedFile[]): void {
  for (const f of files) {
    const url = URL.createObjectURL(new Blob([f.bytes], { type: f.mime }));
    const a = document.createElement("a");
    a.href = url;
    a.download = f.name.split("/").at(-1) ?? f.name;
    a.click();
    // The browser reads it after this turn.
    setTimeout(() => URL.revokeObjectURL(url), 60_000);
  }
}

/** The parts of the File System Access API used here (Chromium). */
interface Writable {
  write(data: Uint8Array<ArrayBuffer>): Promise<void>;
  close(): Promise<void>;
}
interface FileHandle {
  createWritable(): Promise<Writable>;
}
export interface Folder {
  readonly name: string;
  getFileHandle(name: string, options: { create: boolean }): Promise<FileHandle>;
}

/** Whether `chooseFolder` can work here. */
export const canChooseFolder = (): boolean => "showDirectoryPicker" in globalThis;

/**
 * Ask for a folder to save several files in (`null`: the person changed their mind). Browsers only ask right
 * after a click: call it before the export, not after.
 */
export async function chooseFolder(): Promise<Folder | null> {
  const pick = (globalThis as { showDirectoryPicker?: (o: { mode: "readwrite" }) => Promise<Folder> })
    .showDirectoryPicker;
  if (!pick) return null;
  try {
    return await pick.call(globalThis, { mode: "readwrite" });
  } catch (e) {
    if (e instanceof DOMException && e.name === "AbortError") return null;
    throw e;
  }
}

/** Write the files next to each other. */
export async function saveToFolder(folder: Folder, files: readonly NamedFile[]): Promise<void> {
  for (const f of files) {
    const handle = await folder.getFileHandle(f.name.split("/").at(-1) ?? f.name, { create: true });
    const out = await handle.createWritable();
    await out.write(f.bytes);
    await out.close();
  }
}

export interface Import3dOptions {
  /** Where its origin goes, drawing units. Without it the person is asked for the point. */
  at?: [number, number] | [number, number, number];
  unit?: string;
  up?: "y" | "z";
  scale?: number;
  rotation?: number;
  layer?: string;
  materials?: boolean;
}

export interface ImportFile {
  name: string;
  bytes: ArrayBuffer;
}

const MODEL = /\.(glb|gltf|obj|stl)$/i;
let imports = 0;

/**
 * Insert a 3D file. `files` holds the model (GLB, glTF, OBJ or STL) and what belongs to it (`.mtl`, `.bin`,
 * images); their buffers are transferred. With `at` the promise resolves with the command's answer when it is
 * in the drawing; without it, when the engine asks for the insertion point.
 */
export async function import3d(
  engine: Pick<EngineClient, "vfsPut" | "execute" | "start" | "call" | "cancel" | "onDelta" | "releaseFile">,
  files: readonly ImportFile[],
  options: Import3dOptions = {},
): Promise<JsonValue> {
  const model = files.find((f) => MODEL.test(f.name));
  if (!model) throw new TypeError("Choose a GLB, glTF, OBJ or STL file.");
  const folder = `/imports/${Date.now().toString(36)}-${++imports}`;
  const plain = (name: string) => name.split(/[\\/]/).at(-1) ?? name;
  const path = `${folder}/${plain(model.name)}`;
  for (const f of files) {
    // The engine looks for the materials of an OBJ under its own name.
    const materials = /\.mtl$/i.test(f.name) && files.filter((o) => /\.mtl$/i.test(o.name)).length === 1;
    await engine.vfsPut(materials ? path.replace(MODEL, ".mtl") : `${folder}/${plain(f.name)}`, f.bytes);
  }
  if (options.at !== undefined) {
    try {
      const { at, ...rest } = options;
      return (await engine.execute("import3d", { ...rest, path, at })).value;
    } finally {
      engine.releaseFile(folder);
    }
  }
  try {
    await engine.start("import3d");
    const { delta } = await engine.call("cmd.input", { input: { kind: "text", value: path } });
    if (delta.errors.length > 0)
      throw new Error(delta.errors.at(-1)?.message ?? "The file could not be read.");
  } catch (e) {
    await engine.cancel().catch(() => undefined);
    engine.releaseFile(folder);
    throw e;
  }
  // The file is read again when the point is given: it stays until the command ends.
  const off = engine.onDelta((d) => {
    if (d.running === undefined) return;
    off();
    engine.releaseFile(folder);
  });
  return null;
}
