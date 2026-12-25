// The real engine in a module worker of headless Chromium. Needs `cargo xtask wasm --dev`.
import type { DocSummary, Loading, StateDelta } from "@bidcad/protocol";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createEngine, type EngineClient, type EngineOptions } from "../src/client.ts";
import { EngineCrashed, EngineError } from "../src/errors.ts";
import { indexedDbJournal, type Journal, memoryJournal } from "../src/journal.ts";

const clients: EngineClient[] = [];

function engine(options: EngineOptions = {}): EngineClient {
  const c = createEngine({ journal: memoryJournal(), ...options });
  clients.push(c);
  return c;
}

afterEach(() => {
  for (const c of clients.splice(0)) c.terminate();
});

/** A sample drawing: made by the engine itself (synthetic, no third-party file). */
async function sampleDxf(): Promise<ArrayBuffer> {
  const c = engine({ journal: false });
  await c.ready;
  await c.execute("line", {
    points: [
      [0, 0],
      [100, 0],
      [100, 50],
    ],
  });
  await c.execute("circle", { center: [50, 25], radius: 10 });
  const r = await c.save({ name: "sample.dxf", binary: false });
  c.terminate();
  if (!r.bytes) throw new Error("no bytes");
  return r.bytes;
}

function lastDocs(deltas: StateDelta[]): DocSummary[] {
  const d = deltas.findLast((x) => x.docs !== undefined);
  return d?.docs ?? [];
}

function dropDatabase(name: string): Promise<void> {
  return new Promise<void>((resolve) => {
    const r = indexedDB.deleteDatabase(name);
    r.onsuccess = () => resolve();
    r.onerror = () => resolve();
    r.onblocked = () => resolve();
  });
}

function until<T>(register: (resolve: (v: T) => void) => void, ms = 30_000): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    const t = setTimeout(() => reject(new Error("timed out")), ms);
    register((v) => {
      clearTimeout(t);
      resolve(v);
    });
  });
}

/** Rooms with doors between them: looking for a flight through them takes a while. */
async function house(c: EngineClient): Promise<void> {
  await c.execute("new", { units: "metric" });
  const wall = async (points: number[][], close = false) => {
    const { value } = await c.execute("wall", { points, close, height: 2700, thickness: 150 });
    return (value as { handles: string[] }).handles[0] as string;
  };
  const outer = await wall(
    [
      [0, 0],
      [10000, 0],
      [10000, 10500],
      [0, 10500],
    ],
    true,
  );
  const south = await wall([
    [0, 5000],
    [10000, 5000],
  ]);
  const north = await wall([
    [0, 6500],
    [10000, 6500],
  ]);
  await wall([
    [6000, 0],
    [6000, 5000],
  ]);
  await wall([
    [5000, 6500],
    [5000, 10500],
  ]);
  const doors: [string, number][] = [
    [south, 2500],
    [south, 7500],
    [north, 2000],
    [north, 7500],
    [outer, 15300],
    [outer, 3200],
  ];
  for (const [at, offset] of doors) await c.execute("door", { wall: at, offset, width: 950 });
  const rooms: [string, number, number, number, number][] = [
    ["Living", 0, 0, 6000, 5000],
    ["Kitchen", 6000, 0, 10000, 5000],
    ["Corridor", 0, 5000, 10000, 6500],
    ["Bedroom", 0, 6500, 5000, 10500],
    ["Study", 5000, 6500, 10000, 10500],
  ];
  for (const [name, x0, y0, x1, y1] of rooms) {
    const outline = [
      [x0, y0],
      [x1, y0],
      [x1, y1],
      [x0, y1],
    ];
    await c.execute("floor", { outline, thickness: 200, name });
  }
}

describe("engine client", () => {
  it("starts the worker and speaks the protocol version", async () => {
    const c = engine();
    const hello = await c.ready;
    expect(hello.protocolVersion).toBeGreaterThan(0);
    expect(hello.testHooks).toBe(true);
  });

  it("opens a sample, runs `circle 0,0 5` and receives the delta", async () => {
    const bytes = await sampleDxf();
    const c = engine();
    const deltas: StateDelta[] = [];
    c.onDelta((d) => deltas.push(d));
    await c.ready;
    const size = bytes.byteLength;
    const opened = await c.open(bytes, "sample.dxf");
    expect(bytes.byteLength, "the file was transferred, not copied").toBe(0);
    expect(size).toBeGreaterThan(0);
    expect(opened.value.index).toBe(1);
    expect(lastDocs(deltas)[1]?.entities).toBe(3);

    const before = opened.delta.revision;
    const r = await c.commandLine("circle 0,0 5");
    expect(r.delta.revision).toBeGreaterThan(before);
    expect(r.delta.logAppend.some((l) => l.includes("CIRCLE"))).toBe(true);
    expect(r.delta.committed).toHaveLength(1);
    expect(r.delta.committed[0]).toMatchObject({ kind: "interactive", name: "circle" });
    expect(r.delta.docs?.[1]?.entities).toBe(4);

    // Undo is a command; saving returns the bytes.
    const u = await c.execute("u");
    expect(u.delta.docs?.[1]?.entities).toBe(3);
    const said: (string | null)[] = [];
    c.onLoading((l) => said.push(l?.stage ?? null));
    const saved = await c.save({ binary: false, version: "R2018" });
    expect(said).toEqual(["saving", null]);
    expect(saved.bytes?.byteLength).toBe(saved.value.byteLength);
  });

  it("stops a command that takes long, and only that one", async () => {
    expect(crossOriginIsolated, "as the app is served").toBe(true);
    const c = engine();
    await c.ready;
    await house(c);
    const told: Loading[] = [];
    let stop = true;
    c.onLoading((l) => {
      if (l !== null) told.push(l);
      // The worker is busy and reads no message now.
      if (stop && l?.stop !== undefined) expect(c.stop()).toBe(true);
    });
    expect(c.stop(), "nothing is under way").toBe(false);
    const before = (await c.call("selection.get")).delta.revision;
    const e = await c.execute("model3d.tour.flight").catch((x: unknown) => x);
    expect(e).toBeInstanceOf(EngineError);
    expect((e as EngineError).code).toBe("cancelled");
    expect((e as EngineError).message).toContain("was cancelled. Nothing changed.");
    expect((e as EngineError).delta?.committed).toEqual([]);
    expect((await c.call("selection.get")).delta.revision).toBe(before);
    stop = false;
    const made = await c.execute("model3d.tour.flight");
    expect(made.delta.committed).toHaveLength(1);
    expect(told.some((l) => l.stage === "filming" && l.total === 100)).toBe(true);
    expect(c.stop(), "it is over").toBe(false);
  });

  it("lets a command that takes long go on where page and worker share no memory", async () => {
    vi.stubGlobal("crossOriginIsolated", false);
    const c = engine();
    await c.ready;
    vi.unstubAllGlobals();
    await house(c);
    const told: Loading[] = [];
    c.onLoading((l) => {
      if (l !== null) told.push(l);
      expect(c.stop()).toBe(false);
    });
    const made = await c.execute("model3d.tour.flight");
    expect(made.delta.committed).toHaveLength(1);
    expect(told.some((l) => l.stage === "filming" && l.total === 100)).toBe(true);
    expect(told.every((l) => l.stop === undefined)).toBe(true);
  });

  it("sends cleared fields as null, as the generated types say (regression)", async () => {
    const c = engine();
    await c.ready;
    const started = await c.start("line");
    expect(started.delta.running).toBe("line");
    expect(started.delta.prompt?.active?.default).toBeNull();
    const cancelled = await c.cancel();
    // `undefined` would read as "unchanged" and leave the UI thinking LINE still runs.
    expect(cancelled.delta.running).toBeNull();
    const commands = await c.commands();
    const ortho = commands.value.find((x) => x.id === "ortho");
    expect(ortho?.shortcut).toBe("F8");
    expect(commands.value.find((x) => x.id === "line")?.shortcut).toBeNull();
  });

  it("answers concurrent requests by id and reports typed errors", async () => {
    const c = engine();
    await c.ready;
    const [a, b, d] = await Promise.all([
      c.execute("circle", { center: [0, 0], radius: 1 }),
      c.call("view.get"),
      c.call("selection.get"),
    ]);
    expect(a.delta.committed).toHaveLength(1);
    expect(b.value.height).toBeGreaterThan(0);
    expect(d.value).toEqual([]);
    await expect(c.execute("nosuchcommand")).rejects.toBeInstanceOf(EngineError);
    const e = await c.call("cmd.start", { name: "nosuchcommand" }).catch((x: unknown) => x);
    expect(e).toBeInstanceOf(EngineError);
    expect((e as EngineError).code).toBe("unknownCommand");
    // A malformed request is a protocol error, not a crash.
    const bad = await c.call("cmd.line", { text: 5 as unknown as string }).catch((x: unknown) => x);
    expect((bad as EngineError).code).toBe("protocol");
    const commands = await c.commands();
    expect(commands.value.some((x) => x.id === "line")).toBe(true);
  });

  it("keeps the canvas it is given", async () => {
    const c = engine();
    await c.ready;
    const canvas = document.createElement("canvas").transferControlToOffscreen();
    c.attachCanvas(canvas);
    // The engine keeps answering after the transfer.
    await expect(c.call("view.get")).resolves.toBeTruthy();
  });

  it("respawns after a crash and restores the drawing from the IndexedDB journal", async () => {
    const db = `bidcad-test-${Date.now()}-${Math.random()}`;
    const c = engine({ journal: indexedDbJournal(db), snapshotEvery: 4 });
    await c.ready;
    const deltas: StateDelta[] = [];
    c.onDelta((d) => deltas.push(d));
    // Six commands: a snapshot after four, two records after it.
    for (let i = 0; i < 5; i++) {
      await c.commandLine(`circle ${i * 10},0 2`);
    }
    await c.execute("layer.new", { name: "Walls", current: true });
    const before = lastDocs(deltas)[0];
    expect(before?.entities).toBe(5);

    const crashed = until<{ reason: string }>((r) => c.onCrash(r));
    const recovered = until<{ replayed: number; needsCanvas: boolean }>((r) => c.onRecovered(r));
    const err = await c.crashForTest();
    expect(err).toBeInstanceOf(EngineCrashed);
    expect((await crashed).reason).not.toBe("watchdog");
    const ev = await recovered;
    expect(ev.needsCanvas).toBe(true);
    expect(ev.replayed).toBe(2);

    // The restored engine has the same drawing (and keeps working).
    const tables = await c.call("query.tables");
    expect(tables.value.layers.some((l) => l.name === "Walls")).toBe(true);
    const all = await c.execute("entities", {});
    expect((all.value as { count: number }).count).toBe(5);
    const more = await c.commandLine("line 0,0 1,1 ");
    expect(more.delta.committed).toHaveLength(1);
    c.terminate();
    await dropDatabase(db);
  });

  it("treats an engine that stops answering as crashed", async () => {
    const c = engine({ timeoutMs: 4_000 });
    await c.ready;
    await c.commandLine("circle 0,0 1");
    const crashed = until<{ reason: string; respawning: boolean }>((r) => c.onCrash(r));
    const recovered = until<{ replayed: number }>((r) => c.onRecovered(r));
    const err = await c.call("debug.hang").catch((e: unknown) => e);
    expect(err).toBeInstanceOf(EngineCrashed);
    expect(await crashed).toEqual({ reason: "watchdog", respawning: true, message: expect.any(String) });
    expect((await recovered).replayed).toBe(1);
    const all = await c.execute("entities", {});
    expect((all.value as { count: number }).count).toBe(1);
  });

  it("journals into IndexedDB and restores a previous page's work on request", async () => {
    const name = `bidcad-test-${Date.now()}-${Math.random()}`;
    const j1: Journal = indexedDbJournal(name);
    const first = engine({ journal: j1, snapshotEvery: 2 });
    await first.ready;
    // A fresh database: journaling starts at once.
    expect(first.hasPreviousJournal).toBe(false);
    await first.commandLine("circle 0,0 1");
    await first.commandLine("circle 5,5 1");
    await first.commandLine("circle 9,9 1");
    // Let the journal writes land, then "close the tab" without saving.
    await new Promise((r) => setTimeout(r, 200));
    const saved = await j1.load();
    expect(saved.snapshot?.docs).toHaveLength(1);
    expect(saved.entries.length).toBeGreaterThan(0);
    first.terminate();

    const second = engine({ journal: indexedDbJournal(name) });
    await second.ready;
    expect(second.hasPreviousJournal).toBe(true);
    const ev = await second.restoreFromJournal();
    expect(ev.skipped).toEqual([]);
    const all = await second.execute("entities", {});
    expect((all.value as { count: number }).count).toBe(3);
    second.terminate();
    await dropDatabase(name);
  });
});
