// The 3D view, realistic renders and 3D files with the real engine in headless Chromium.
// Needs `cargo xtask wasm --dev`.
import type {
  Camera3dInfo,
  FrameStats,
  GpuStatus,
  PointerEvent as Pointer,
  StateDelta,
  View3dInfo,
} from "@bidcad/protocol";
import { afterEach, describe, expect, it } from "vitest";
import tiny from "../../../crates/wasm-render/tests/fixtures/tiny.json";
import { type CanvasOptions, createEngine, type EngineClient } from "../src/client.ts";
import { Darkroom } from "../src/darkroom/darkroom.ts";
import { export3d, import3d, packFiles } from "../src/files3d.ts";
import { memoryJournal } from "../src/journal.ts";
import { Render3dError, type Render3dOptions, type RenderSource, render3d } from "../src/render3d.ts";
import { estimateRender3d, forgetRenderSpeed } from "../src/renderSpeed.ts";

const [W, H] = [640, 400];
const clients: EngineClient[] = [];
const canvases: HTMLCanvasElement[] = [];

afterEach(() => {
  for (const c of clients.splice(0)) c.terminate();
  for (const c of canvases.splice(0)) c.remove();
});

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function until(what: string, test: () => boolean, ms = 40_000): Promise<void> {
  const end = performance.now() + ms;
  while (!test()) {
    if (performance.now() > end) throw new Error(`waited too long for ${what}`);
    await wait(20);
  }
}

interface Stage {
  c: EngineClient;
  canvas: HTMLCanvasElement;
  /** The view's state, camera and statistics as last heard. */
  view: () => View3dInfo | undefined;
  camera: () => Camera3dInfo | undefined;
  stats: () => FrameStats | undefined;
  delta: () => StateDelta;
  /** Where a point (metres) shows. */
  px: (x: number, y: number, z: number) => { x: number; y: number };
  pointer: (kind: Pointer["kind"], at: { x: number; y: number }, button?: number) => Promise<StateDelta>;
}

/** A metric drawing with a table (3 x 2 x 1) and a tower at (6, 0), in 3D on a canvas. */
async function stage(options: CanvasOptions = { gpu: "webgl" }): Promise<Stage> {
  const c = createEngine({ journal: memoryJournal() });
  clients.push(c);
  let view: View3dInfo | undefined;
  let camera: Camera3dInfo | undefined;
  let stats: FrameStats | undefined;
  let last: StateDelta | undefined;
  let gpu: GpuStatus | undefined;
  c.onDelta((d) => {
    view = d.view3d ?? view;
    last = d;
  });
  c.onCamera3d((e) => {
    camera = e;
  });
  c.onFrame((s) => {
    stats = s;
  });
  c.onGpu((s) => {
    gpu = s;
  });
  await c.ready;
  const canvas = document.createElement("canvas");
  canvas.style.cssText = `width:${W}px;height:${H}px;display:block`;
  document.body.append(canvas);
  canvases.push(canvas);
  c.attachCanvas(canvas.transferControlToOffscreen(), options);
  await c.call("input.resize", { width: W, height: H, dpr: 1 });
  await c.newDrawing(true);
  await c.execute("setvar", { name: "INSUNITS", value: 6 });
  await c.execute("box", { at: [0, 0], to: [3, 2], height: 1 });
  await c.execute("box", { at: [6, 0], to: [7, 1], height: 3 });
  await c.call("selection.set", { handles: [] });
  await c.execute("view3d", { on: true });
  await until("the canvas", () => gpu?.state === "ready");
  await until("the scene", () => view?.objects === 2 && camera !== undefined);
  await until("a frame", () => (stats?.view3d?.triangles ?? 0) > 0);
  const px = (x: number, y: number, z: number) => {
    const q = camera as Camera3dInfo;
    const v = [x - q.eye.x, y - q.eye.y, z - q.eye.z] as const;
    const dot = (a: { x: number; y: number; z: number }) => a.x * v[0] + a.y * v[1] + a.z * v[2];
    const k = H / 2 / Math.tan(q.fov / 2) / dot(q.forward);
    return { x: W / 2 + dot(q.right) * k, y: H / 2 - dot(q.up) * k };
  };
  return {
    c,
    canvas,
    view: () => view,
    camera: () => camera,
    stats: () => stats,
    delta: () => last as StateDelta,
    px,
    pointer: async (kind, at, button = -1) =>
      (
        await c.call("input.pointer", {
          kind,
          ...at,
          button,
          buttons: 0,
          modifiers: { shift: false, ctrl: false, alt: false, meta: false },
          time: performance.now(),
        })
      ).delta,
  };
}

/** How many different colours the canvas shows. */
async function colours(canvas: HTMLCanvasElement): Promise<number> {
  const copy = new OffscreenCanvas(W, H);
  const g = copy.getContext("2d");
  if (!g) throw new Error("no 2D context");
  g.drawImage(canvas, 0, 0, W, H);
  return new Set(new Uint32Array(g.getImageData(0, 0, W, H).data.buffer)).size;
}

describe.each([
  ["WebGL2", { gpu: "webgl" }],
  ["the 2D canvas", { gpu: "canvas2d" }],
] as const)("the 3D view on %s", (_, options) => {
  it("turns on, orbits, picks, draws a box and turns off", async () => {
    const s = await stage(options);
    expect(s.view()).toMatchObject({
      on: true,
      objects: 2,
      problemCount: 0,
      approximate: options.gpu === "canvas2d",
    });
    await wait(100);
    expect(await colours(s.canvas)).toBeGreaterThan(8);

    // Idle: no frames, once the last images are in (that takes a while without a graphics card).
    for (let n = -1, k = 0; k < 40 && n !== s.stats()?.frames; k++) {
      n = s.stats()?.frames ?? 0;
      await wait(500);
    }
    const idle = s.stats()?.frames;
    await wait(400);
    expect(s.stats()?.frames).toBe(idle);

    const before = s.camera()?.azimuth ?? 0;
    await s.pointer("down", { x: 300, y: 200 }, 1);
    await s.pointer("move", { x: 380, y: 180 });
    await s.pointer("up", { x: 380, y: 180 }, 1);
    await until("the camera", () => Math.abs((s.camera()?.azimuth ?? 0) - before) > 0.2);

    const top = s.px(1.5, 1, 1);
    const hover = await s.pointer("move", top);
    expect(hover.cursor?.hovered?.handle).toBeDefined();
    expect(hover.cursor?.point3d?.z).toBeCloseTo(1, 4);
    // The press may start a drag: what was clicked is known when the button comes up.
    await s.pointer("down", top, 0);
    const picked = await s.pointer("up", top, 0);
    expect(picked.selection).toEqual([hover.cursor?.hovered?.handle]);
    await s.c.call("selection.set", { handles: [] });

    // A box on the table, from its corner.
    await s.c.start("box");
    await s.pointer("down", s.px(0, 0, 1), 0);
    await s.pointer("up", s.px(0, 0, 1), 0);
    await s.pointer("move", s.px(1, 0.5, 1));
    await s.pointer("down", s.px(1, 0.5, 1), 0);
    await s.pointer("up", s.px(1, 0.5, 1), 0);
    await s.c.call("cmd.input", { input: { kind: "text", value: "0.4" } });
    await until("the new box", () => s.view()?.objects === 3);

    await s.c.execute("view3d", { on: false });
    await until("the plan", () => s.view()?.on === false);
  });
});

describe("the 3D view's own methods", () => {
  it("turn, cut, hide and walk", async () => {
    const s = await stage();
    const turned = await s.c.ext("view3d.turn", { azimuth: 0, elevation: 0.5, smooth: false });
    expect(turned.value.camera).toMatchObject({ azimuth: 0, elevation: 0.5 });
    const box = { min: { x: 0, y: 0, z: 0 }, max: { x: 4, y: 4, z: 0.5 } };
    expect((await s.c.ext("view3d.section", { box })).value.view.sectionBox).toEqual(box);
    expect((await s.c.ext("view3d.section", {})).value.view.sectionBox).toBeNull();
    const hidden = { categories: ["generic"], layers: [], handles: [] };
    expect((await s.c.ext("view3d.hide", hidden)).value.view.hidden).toEqual(hidden);
    expect((await s.c.ext("view3d.walk", { on: true })).value.view.walking).toBe(true);
  });

  it("recovers from a lost device", async () => {
    const s = await stage();
    const states: string[] = [];
    s.c.onGpu((g) => states.push(g.state));
    const frames = s.stats()?.frames ?? 0;
    await s.c.ext("debug.dropGpu");
    await until("the new device", () => states.includes("ready"));
    await until("frames again", () => (s.stats()?.frames ?? 0) > frames);
    await wait(200);
    expect(await colours(s.canvas)).toBeGreaterThan(8);
  });

  it.each(["webgl", "canvas2d"] as const)(
    "changes how it looks, shows a picture of itself and survives a lost device with %s",
    async (gpu) => {
      const s = await stage({ gpu });
      const states: string[] = [];
      s.c.onGpu((g) => states.push(g.state));
      const seen = new Map<string, number>();
      for (const mode of ["wireframe", "solid", "materials", "rendered"] as const) {
        await s.c.execute("view3d.mode", { mode });
        await until(mode, () => s.view()?.mode === mode);
        await wait(150);
        seen.set(mode, hash(await pixels(s.canvas)));
      }
      expect(new Set([...seen.values()].slice(0, 3)).size).toBe(3);

      // A picture of the view fills it, but only one of the view as it is.
      const picture = async () => {
        const g = new OffscreenCanvas(64, 40).getContext("2d");
        if (!g) throw new Error("no 2D context");
        g.fillStyle = "rgb(200, 40, 40)";
        g.fillRect(0, 0, 64, 40);
        return createImageBitmap(g.canvas);
      };
      const red = async () => {
        const p = await pixels(s.canvas);
        const at = (40 * s.canvas.width + 40) * 4;
        return (p[at] ?? 0) > 150 && (p[at + 1] ?? 255) < 90;
      };
      /** Drawing takes its time without a graphics card. */
      const settles = async (shown: boolean) => {
        for (const end = performance.now() + 15_000; performance.now() < end && (await red()) !== shown; )
          await wait(50);
        return red();
      };
      const show = async () => {
        const p = await picture();
        // A picture of a view that still turns is refused.
        await until("a view at rest", () => s.camera()?.moving === false);
        await s.c.showPicture(p, s.camera()?.turn ?? -1);
      };
      expect(await red()).toBe(false);
      await show();
      expect(await settles(true)).toBe(true);
      s.c.showPicture(await picture(), -5);
      await s.c.execute("view3d.standard", { view: "front" });
      expect(await settles(false)).toBe(false);

      if (gpu === "canvas2d") return;
      // A device lost while a picture shows: the new one shows it again, takes the next, and draws the model.
      await show();
      expect(await settles(true)).toBe(true);
      states.length = 0;
      await s.c.ext("debug.dropGpu");
      await until("the new device", () => states.includes("ready"));
      expect(await settles(true)).toBe(true);
      await show();
      await wait(300);
      expect(await red()).toBe(true);
      await s.c.execute("view3d.mode", { mode: "materials" });
      expect(await settles(false)).toBe(false);
      expect(await colours(s.canvas)).toBeGreaterThan(8);
    },
  );
});

const hex = (s: string) => Uint8Array.from(s.match(/../g) ?? [], (b) => Number.parseInt(b, 16));

const hash = (b: Uint8ClampedArray) => b.reduce((h, v) => Math.imul(h ^ v, 0x01000193) >>> 0, 0x811c9dc5);

/** An engine that always sends the scene of the native test. */
const engine: RenderSource = {
  ext: (async () => ({
    value: {
      byteLength: 0,
      camera: "Corner",
      width: tiny.width,
      height: tiny.height,
      samples: tiny.samples,
      triangles: 10,
    },
    bytes: hex(tiny.scene).buffer,
  })) as unknown as RenderSource["ext"],
};

async function pixels(image: ImageBitmapSource): Promise<Uint8ClampedArray> {
  const b = await createImageBitmap(image);
  const g = new OffscreenCanvas(b.width, b.height).getContext("2d");
  if (!g) throw new Error("no 2D context");
  g.drawImage(b, 0, 0);
  return g.getImageData(0, 0, b.width, b.height).data;
}

/** What a print shop reads in the bytes of a PNG or JPEG file. */
async function dotsPerInch(file: Blob): Promise<number[]> {
  const view = new DataView(await file.arrayBuffer());
  // JPEG: the first segment, which says that its numbers are dots per inch.
  if (view.getUint16(0) === 0xffd8)
    return view.getUint8(13) === 1 ? [view.getUint16(14), view.getUint16(16)] : [];
  for (let at = 8; at < view.byteLength; at += view.getUint32(at) + 12) {
    if (view.getUint32(at + 4) !== 0x70485973) continue;
    // PNG: `pHYs`, dots per metre.
    return view.getUint8(at + 16) === 1
      ? [8, 12].map((i) => Math.round(view.getUint32(at + i) * 0.0254))
      : [];
  }
  return [];
}

describe("realistic renders", () => {
  it.each([1, 3])("make the native picture, bit for bit, with %i workers", async (workers) => {
    for (const [denoise, expected] of [
      [false, tiny.plain],
      [true, tiny.denoised],
    ] as const) {
      const r = await render3d(engine, { workers, denoise }).result;
      expect(r).toMatchObject({ width: 48, height: 32, samples: 4, camera: "Corner" });
      expect(hash(await pixels(r.blob))).toBe(expected);
      expect(hash(await pixels(r.image as ImageBitmap))).toBe(expected);
    }
  });

  it("are the same in parts, where there is too little memory for all of it, and so are their files", async () => {
    const size = { width: 157, height: 301, samples: 12 };
    const one = await render3d(engine, { ...size, light: true }).result;
    // Room for 60 rows, of which half are held.
    const rows: number[] = [];
    const job = render3d(engine, { ...size, light: true, memory: 2 * 176 * 157 * 60, previewEveryMs: 1 });
    job.onProgress((p) => p.rows > (rows.at(-1) ?? 0) && rows.push(p.rows));
    let previews = 0;
    job.onPreview((p) => {
      expect(p.image.width / p.image.height).toBeCloseTo(157 / 301, 1);
      p.image.close();
      previews += 1;
    });
    const many = await job.result;
    expect(rows.length).toBeGreaterThan(5);
    expect(rows.at(-1)).toBe(301);
    expect(previews).toBeGreaterThan(0);
    expect(many).toMatchObject({ width: 157, height: 301, image: null });
    expect(await pixels(many.blob)).toEqual(await pixels(one.blob));
    // The files that are made of its light, with effects that look at neighbours and at the whole.
    const room = new Darkroom({ card: false });
    const [a, b] = [one, many].map((r) => room.open(157, 301, r.light as ArrayBuffer));
    const [first, second] = [a as number, b as number];
    const grade = JSON.stringify({ look: "cinema", glow: 60, sharpness: 70, vignette: 50, grain: 40 });
    for (const options of [
      { format: "png" },
      { format: "png", transparent: true, dpi: 300 },
      { format: "png16", transparent: true, dpi: 300 },
      { format: "jpeg", quality: 90, dpi: 300 },
      { format: "webp", quality: 90 },
    ] as const) {
      for (const g of ["", grade]) {
        const [x, y] = await Promise.all([room.file(first, g, options), room.file(second, g, options)]);
        expect(y.type).toBe(x.type);
        if ("dpi" in options) for (const f of [x, y]) expect(await dotsPerInch(f)).toEqual([300, 300]);
        expect(await pixels(y), JSON.stringify(options)).toEqual(await pixels(x));
      }
    }
    expect(await room.automatic(second, "{}")).toBe(await room.automatic(first, "{}"));
    const [small] = await room.small(second, [grade], 80);
    expect(small?.height).toBe(80);
    // One that waits on the disk is as good as one in memory.
    const before = await pixels(await room.file(first, grade, { format: "png16" }));
    room.putAside(first);
    expect(await pixels(await room.file(first, grade, { format: "png16" }))).toEqual(before);
    room.close();
  });

  it("show the picture while it sharpens, and can be cancelled", async () => {
    const seen: number[] = [];
    const job = render3d(engine, { workers: 1, samples: 4000, previewEveryMs: 1, previewSize: 24 });
    job.onPreview((p) => {
      // (The first is a sketch.)
      expect(p.image.width / p.image.height).toBeCloseTo(1.5, 1);
      expect(p.image.width).toBeLessThanOrEqual(24);
      p.image.close();
      seen.push(p.samples);
    });
    await until("previews", () => seen.length >= 3);
    expect(seen).toEqual([...seen].sort((a, b) => a - b));
    await until("an estimate", () => (job.progress.remainingMs ?? 0) > 0);
    job.cancel();
    await expect(job.result).rejects.toBeInstanceOf(Render3dError);
  });

  it("survive a worker that dies", async () => {
    const made: Worker[] = [];
    const options: Render3dOptions = {
      workers: 2,
      samples: 64,
      denoise: false,
      createWorker: () => {
        const w = new Worker(new URL("../src/renderWorker.ts", import.meta.url), { type: "module" });
        made.push(w);
        return w;
      },
    };
    const whole = await render3d(engine, options).result;
    made.length = 0;
    const job = render3d(engine, options);
    await until("work", () => job.progress.fraction > 0.1);
    // The first made the scene ready, the second has the picture.
    const victim = made[2] as Worker;
    victim.terminate();
    victim.dispatchEvent(new ErrorEvent("error", { message: "gone" }));
    const r = await job.result;
    expect(made).toHaveLength(5);
    expect(hash(await pixels(r.blob))).toBe(hash(await pixels(whole.blob)));
  });

  it("say how long they will take, from a test and then from what they took", async () => {
    forgetRenderSpeed();
    const size = { width: 640, height: 360, samples: 8, workers: 2 };
    const guess = await estimateRender3d(size);
    expect(guess.fromRenders).toBe(false);
    expect(guess.totalMs).toBeGreaterThan(100);
    await render3d(engine, { workers: 2, samples: 4000 }).result;
    const known = await estimateRender3d(size);
    expect(known.fromRenders).toBe(true);
    expect((await estimateRender3d({ ...size, samples: 16 })).tracingMs).toBeGreaterThan(known.tracingMs);
  });

  it("take what the 3D view shows", async () => {
    const s = await stage();
    const r = await render3d(s.c, { width: 96, samples: 4, workers: 1 }).result;
    expect(r.height).toBe(54);
    expect(new Set(new Uint32Array((await pixels(r.blob)).buffer)).size).toBeGreaterThan(50);
    await expect(render3d(s.c, { camera: "nobody" }).result).rejects.toMatchObject({ code: "bad-params" });
  });
});

describe("3D files", () => {
  it("export every file of a format and come back", async () => {
    const s = await stage();
    const glb = await export3d(s.c, { format: "glb" });
    expect(glb.files).toHaveLength(1);
    expect(new TextDecoder().decode(glb.files[0]?.bytes.subarray(0, 4))).toBe("glTF");
    const blender = await export3d(s.c, { format: "blender" });
    expect(blender.files.map((f) => f.name.split(".").at(-1)).sort()).toEqual(["glb", "py"]);
    expect(packFiles(blender.files, "House").name).toBe("House.zip");
    const obj = await export3d(s.c, { format: "obj" });
    expect(obj.files.length).toBeGreaterThanOrEqual(2);
    expect((await export3d(s.c, { format: "stl", unit: "mm" })).files).toHaveLength(1);

    const files = () => glb.files.map((f) => ({ name: f.name, bytes: f.bytes.slice().buffer }));
    await import3d(s.c, files(), { at: [20, 0] });
    await until("the import", () => (s.view()?.objects ?? 0) > 2);
    // With the point asked for on the canvas.
    const n = s.view()?.objects ?? 0;
    await import3d(s.c, files());
    expect(s.delta().prompt ?? null).not.toBeNull();
    await s.pointer("down", s.px(4, -3, 0), 0);
    await s.pointer("up", s.px(4, -3, 0), 0);
    await until("the second import", () => (s.view()?.objects ?? 0) > n);
    await expect(import3d(s.c, [{ name: "x.txt", bytes: new ArrayBuffer(1) }])).rejects.toThrow(/GLB/);
  });
});
