// The plan and the 3D view side by side, by the pixels the real engine draws in headless Chromium.
// Needs `cargo xtask wasm --dev`.
import type { GpuStatus, PointerEvent as Pointer, Split3dInfo, View3dInfo } from "@bidcad/protocol";
import { afterEach, describe, expect, it } from "vitest";
import { type CanvasOptions, createEngine, type EngineClient } from "../src/client.ts";
import { memoryJournal } from "../src/journal.ts";

const [W, H] = [800, 400];
const clients: EngineClient[] = [];
const canvases: HTMLCanvasElement[] = [];

afterEach(() => {
  for (const c of clients.splice(0)) c.terminate();
  for (const c of canvases.splice(0)) c.remove();
});

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

interface Picture {
  colours: number;
  hash: number;
}

/** A metric drawing with a table and a tower, the plan on the left and the 3D view on the right. */
async function stage(options: CanvasOptions, dpr = 1) {
  const c = createEngine({ journal: memoryJournal() });
  clients.push(c);
  let view: View3dInfo | undefined;
  let gpu: GpuStatus | undefined;
  const states: string[] = [];
  let frames = 0;
  let waiting = 0;
  c.onDelta((d) => {
    view = d.view3d ?? view;
  });
  c.onGpu((s) => {
    gpu = s;
    states.push(s.state);
  });
  c.onFrame((f) => {
    frames += 1;
    waiting = options.gpu === "canvas2d" ? 0 : (f.view3d?.waiting ?? 0);
  });
  await c.ready;
  const canvas = document.createElement("canvas");
  canvas.style.cssText = `width:${W}px;height:${H}px;display:block`;
  document.body.append(canvas);
  canvases.push(canvas);
  c.attachCanvas(canvas.transferControlToOffscreen(), options);
  await c.call("input.resize", { width: W, height: H, dpr });
  await c.newDrawing(true);
  await c.execute("setvar", { name: "INSUNITS", value: 6 });
  await c.execute("setvar", { name: "GRIDMODE", value: 0 });
  await c.execute("box", { at: [0, 0], to: [3, 2], height: 1 });
  await c.execute("box", { at: [6, 0], to: [7, 1], height: 3 });
  await c.call("selection.set", { handles: [] });
  await c.execute("zoom.extents", {});

  const picture = async (r: { x: number; y: number; width: number; height: number }): Promise<Picture> => {
    const k = canvas.width / W;
    const [w, h] = [Math.floor(r.width * k), Math.floor(r.height * k)];
    const g = new OffscreenCanvas(w, h).getContext("2d");
    if (!g) throw new Error("no 2D context");
    g.drawImage(canvas, Math.ceil(r.x * k), Math.ceil(r.y * k), w, h, 0, 0, w, h);
    const px = new Uint32Array(g.getImageData(0, 0, w, h).data.buffer);
    const seen = new Set<number>();
    let hash = 0x811c9dc5;
    for (const v of px) {
      seen.add(v);
      hash = Math.imul(hash ^ v, 0x01000193) >>> 0;
    }
    return { colours: seen.size, hash };
  };
  const split = () => view?.split as Split3dInfo;
  const all = { x: 0, y: 0, width: W, height: H };
  /**
   * Waits until nothing is drawn any more. Frames are announced a few times a second and a frame of the
   * software renderer can take that long: only a picture that stays the same for a second, with no mesh or
   * material image to come, is the last one.
   */
  const still = async () => {
    const end = performance.now() + 60_000;
    let [n, hash, since] = [-1, -1, performance.now()];
    while (performance.now() - since < 1000) {
      if (performance.now() > end) throw new Error("never still");
      await wait(100);
      // The worker is not in the middle of a frame.
      await c.call("view.get");
      const now = (await picture(all)).hash;
      if (now !== hash || frames !== n || waiting > 0 || view?.building === true || gpu?.state !== "ready")
        [n, hash, since] = [frames, now, performance.now()];
    }
  };
  const halves = async () => {
    await still();
    return { plan: await picture(split().plan), model: await picture(split().model) };
  };
  const pointer = (kind: Pointer["kind"], x: number, y: number, button = -1) =>
    c.call("input.pointer", {
      kind,
      x,
      y,
      button,
      buttons: 0,
      modifiers: { shift: false, ctrl: false, alt: false, meta: false },
      time: performance.now(),
    });
  return { c, canvas, split, halves, still, states, pointer, whole: () => still().then(() => picture(all)) };
}

const BACKENDS: ("webgpu" | "webgl")[] =
  "gpu" in navigator && (await navigator.gpu.requestAdapter().catch(() => null)) !== null
    ? ["webgpu", "webgl"]
    : ["webgl"];

describe.each(BACKENDS)("side by side with %s", (gpu) => {
  it("draws both halves, and only what changed", async () => {
    const s = await stage({ gpu });
    const before = await s.whole();
    await s.c.execute("view3d.split", { on: true });
    const first = await s.halves();
    expect(first.plan.colours).toBeGreaterThan(1);
    expect(first.model.colours).toBeGreaterThan(8);
    // An edit made in the plan is in both.
    await s.c.execute("box", { at: [3, 4], to: [5, 5], height: 2 });
    const edited = await s.halves();
    expect(edited.plan.hash).not.toBe(first.plan.hash);
    expect(edited.model.hash).not.toBe(first.model.hash);
    await s.c.execute("u", {});
    const undone = await s.halves();
    expect([undone.plan.hash, undone.model.hash]).toEqual([first.plan.hash, first.model.hash]);
    // Turning the model leaves the plan as it is.
    const m = s.split().model;
    await s.pointer("move", m.x + 100, 60);
    const still = await s.halves();
    await s.pointer("down", m.x + 100, 60, 1);
    await s.pointer("move", m.x + 180, 90);
    await s.pointer("up", m.x + 180, 90, 1);
    await s.pointer("leave", m.x + 180, 90);
    const turned = await s.halves();
    expect(turned.plan.hash).toBe(still.plan.hash);
    expect(turned.model.hash).not.toBe(still.model.hash);
    // And the plan alone is what it was.
    await s.c.execute("view3d.split", { on: false });
    expect(await s.whole()).toEqual(before);
  });

  it("comes back whole after the device was lost, a resize and a swap", async () => {
    const s = await stage({ gpu });
    await s.c.execute("view3d.split", { on: true });
    const first = await s.halves();
    const ready = () => s.states.filter((x) => x === "ready").length;
    const n = ready();
    await s.c.ext("debug.dropGpu");
    while (ready() === n) await wait(20);
    const again = await s.halves();
    expect([again.plan.colours > 1, again.model.colours > 8]).toEqual([true, true]);
    if (s.states.every((x) => x !== "failed")) expect(again.plan.hash).toBe(first.plan.hash);
    await s.c.call("input.resize", { width: W, height: H / 2, dpr: 1 });
    await s.c.call("input.resize", { width: W, height: H, dpr: 1 });
    await s.c.execute("view3d.split", { swap: true });
    const swapped = await s.halves();
    expect(s.split().plan.x).toBeGreaterThan(s.split().model.x);
    expect([swapped.plan.hash, swapped.model.hash]).toEqual([again.plan.hash, again.model.hash]);
  });

  it.each([1.25, 2])("is sharp at a pixel ratio of %f", async (dpr) => {
    const s = await stage({ gpu }, dpr);
    await s.c.execute("view3d.split", { on: true, ratio: 0.37 });
    const p = await s.halves();
    expect([s.canvas.width, s.canvas.height]).toEqual([W * dpr, H * dpr]);
    expect((s.split().model.x * dpr) % 1).toBeCloseTo(0, 6);
    expect([p.plan.colours > 1, p.model.colours > 8]).toEqual([true, true]);
  });
});

it("shows both without a graphics processor", async () => {
  const s = await stage({ gpu: "canvas2d" });
  const before = await s.whole();
  await s.c.execute("view3d.split", { on: true });
  const p = await s.halves();
  expect([p.plan.colours > 1, p.model.colours > 3]).toEqual([true, true]);
  await s.c.execute("view3d.split", { ratio: 0.6 });
  const wider = await s.halves();
  expect([wider.plan.colours > 1, wider.model.colours > 3]).toEqual([true, true]);
  await s.c.execute("view3d.split", { on: false });
  expect(await s.whole()).toEqual(before);
});
