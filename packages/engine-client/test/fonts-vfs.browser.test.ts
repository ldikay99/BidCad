// The added methods with the real engine in a module worker of headless Chromium: the virtual
// filesystem, font registration and the lazy font loader, crash recovery with mounted files and
// fonts, and journal isolation between engine instances. Needs `cargo xtask wasm --dev`; the
// bundled fonts are served at /fonts/ (vitest.config.ts `publicDir`).
import type { StateDelta } from "@bidcad/protocol";
import { afterEach, describe, expect, it } from "vitest";
import { createEngine, type EngineClient, type EngineOptions } from "../src/client.ts";
import { EngineError } from "../src/errors.ts";
import { FontLoader } from "../src/fonts.ts";
import { type Journal, journalDatabaseName, memoryJournal } from "../src/journal.ts";

const clients: EngineClient[] = [];
const loaders: FontLoader[] = [];
const databases: string[] = [];

function engine(options: EngineOptions = {}): EngineClient {
  const c = createEngine({ journal: memoryJournal(), ...options });
  clients.push(c);
  return c;
}

/** An engine with the default journal: IndexedDB, named after its claimed instance id. */
function pageEngine(options: EngineOptions = {}): EngineClient {
  const c = createEngine(options);
  clients.push(c);
  return c;
}

function dropDatabase(name: string): Promise<void> {
  return new Promise<void>((resolve) => {
    const r = indexedDB.deleteDatabase(name);
    r.onsuccess = () => resolve();
    r.onerror = () => resolve();
    r.onblocked = () => resolve();
  });
}

afterEach(async () => {
  for (const l of loaders.splice(0)) l.stop();
  for (const c of clients.splice(0)) c.terminate();
  for (const d of databases.splice(0)) await dropDatabase(d);
});

function until<T>(register: (resolve: (v: T) => void) => void, ms = 30_000): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    const t = setTimeout(() => reject(new Error("timed out")), ms);
    register((v) => {
      clearTimeout(t);
      resolve(v);
    });
  });
}

async function poll<T>(read: () => Promise<T>, ok: (v: T) => boolean, ms = 10_000): Promise<T> {
  const end = Date.now() + ms;
  for (;;) {
    const v = await read();
    if (ok(v) || Date.now() > end) return v;
    await new Promise((r) => setTimeout(r, 50));
  }
}

async function fontBytes(file: string): Promise<ArrayBuffer> {
  const r = await fetch(`/fonts/${file}`);
  expect(r.ok, file).toBe(true);
  return r.arrayBuffer();
}

/** A drawing made by the engine itself: what `build` draws, saved as DXF. */
async function drawingDxf(build: (c: EngineClient) => Promise<unknown>): Promise<ArrayBuffer> {
  const c = engine({ journal: false });
  await c.ready;
  await build(c);
  const r = await c.save({ name: "made.dxf", binary: false });
  c.terminate();
  if (!r.bytes) throw new Error("no bytes");
  return r.bytes;
}

async function xrefStatus(c: EngineClient): Promise<string | undefined> {
  const r = await c.execute("-xref", { option: "?" });
  return (r.value as { xrefs?: Array<{ name: string; status: string }> }).xrefs?.find(
    (x) => x.name === "site",
  )?.status;
}

async function entityCount(c: EngineClient): Promise<number> {
  return ((await c.execute("entities", {})).value as { count: number }).count;
}

describe("virtual filesystem methods", () => {
  it("put, get, list, mkdir and remove, with the bytes transferred both ways", async () => {
    const c = engine();
    await c.ready;
    const data = new TextEncoder().encode("(setq loaded T)\n").buffer;
    const put = await c.vfsPut("lisp/util.lsp", data);
    expect(put.value).toEqual({ path: "lisp/util.lsp", byteLength: 16 });
    expect(data.byteLength, "transferred, not copied").toBe(0);
    await c.vfsMkdir("plans");
    const got = await c.vfsGet("LISP/UTIL.LSP");
    expect(got.value.byteLength).toBe(16);
    expect(new TextDecoder().decode(got.bytes)).toBe("(setq loaded T)\n");
    const list = await c.vfsList(undefined, true);
    expect(list.value.entries.map((e) => [e.path, e.dir])).toEqual(
      expect.arrayContaining([
        ["lisp/util.lsp", false],
        ["plans", true],
      ]),
    );
    expect(list.value.files).toBe(1);
    expect((await c.vfsRemove("lisp")).value.removed).toBeGreaterThan(0);
    const gone = await c.vfsGet("lisp/util.lsp").catch((e: unknown) => e);
    expect(gone).toBeInstanceOf(EngineError);
    expect((gone as EngineError).code).toBe("io");
    const bad = await c.vfsPut("../outside.txt", new ArrayBuffer(1)).catch((e: unknown) => e);
    expect((bad as EngineError).code).toBe("badParams");
  });
});

describe("fonts", () => {
  it("registers a bundled font from its bytes and lists it", async () => {
    const c = engine();
    await c.ready;
    const deltas: StateDelta[] = [];
    c.onDelta((d) => deltas.push(d));
    const bytes = await fontBytes("LiberationSans-Regular.ttf");
    const r = await c.registerFont("LiberationSans-Regular.ttf", bytes, { aliases: ["arial", "Helvetica"] });
    expect(bytes.byteLength, "transferred").toBe(0);
    expect(r.value).toEqual({
      names: ["liberationsans-regular", "arial", "helvetica"],
      family: "Liberation Sans",
      faces: 1,
    });
    expect(r.delta.docs, "the open drawings are redrawn").toBeDefined();
    const list = await c.fontList();
    expect(list.value.registered).toEqual(
      expect.arrayContaining(["arial", "helvetica", "liberationsans-regular"]),
    );
    expect(list.value.system).toEqual([]);
    const junk = await c
      .registerFont("junk.ttf", new Uint8Array(64).fill(255).buffer)
      .catch((e: unknown) => e);
    expect((junk as EngineError).code).toBe("badParams");
  });

  it("fetches a family a drawing's style names once the drawing is opened, and the script fallback", async () => {
    const dxf = await drawingDxf(async (c) => {
      await c.execute("style", { name: "Sans", font: "arial.ttf", current: true });
      await c.execute("text", { at: [0, 0], text: "Plan view", height: 2.5 });
      await c.execute("style", { name: "TitleBold", font: "timesbd.ttf", current: true });
      await c.execute("text", { at: [0, 10], text: "Title", height: 5 });
      await c.execute("mtext", { at: [0, 20], text: "مرحبا", height: 2.5 });
    });
    const c = engine();
    const fetched: string[] = [];
    const loader = new FontLoader(c, {
      baseUrl: new URL("/fonts/", location.href),
      fetch: (url) => {
        fetched.push(url.slice(url.lastIndexOf("/") + 1));
        return fetch(url);
      },
      debounceMs: 10,
    });
    loaders.push(loader);
    loader.start();
    await c.ready;
    await loader.idle();
    // The small Latin set at startup.
    expect(fetched).toEqual([
      "LiberationSans-Regular.ttf",
      "LiberationSerif-Regular.ttf",
      "LiberationMono-Regular.ttf",
    ]);
    expect((await c.fontNeeds()).value.families).toEqual([]);

    await c.open(dxf, "titles.dxf");
    const needs = await c.fontNeeds();
    expect(needs.value.families).toEqual([{ name: "timesbd.ttf", bold: false, italic: false }]);
    expect(needs.value.scripts).toEqual(["arabic"]);
    await poll(
      () => loader.idle().then(() => fetched),
      (f) => f.includes("NotoSansArabic-Regular.ttf"),
    );
    await loader.idle();
    expect(fetched.slice(3).sort()).toEqual(["LiberationSerif-Bold.ttf", "NotoSansArabic-Regular.ttf"]);
    const after = await c.fontNeeds();
    expect(after.value).toEqual({ families: [], scripts: [], truncated: false });
    const list = await c.fontList();
    expect(list.value.registered).toEqual(
      expect.arrayContaining(["arial", "timesbd", "notosansarabic-regular"]),
    );
  });
});

describe("crash recovery with the environment", () => {
  async function siteAndRecover(options: EngineOptions, journal: Journal) {
    const site = await drawingDxf((c) =>
      c.execute("line", {
        points: [
          [0, 0],
          [10, 0],
        ],
      }),
    );
    const c = engine({ journal, ...options });
    await c.ready;
    await c.vfsPut("proj/shared/site.dxf", site);
    await c.registerFont("LiberationSans-Regular.ttf", await fontBytes("LiberationSans-Regular.ttf"), {
      aliases: ["arial"],
      url: new URL("/fonts/LiberationSans-Regular.ttf", location.href).href,
    });
    await c.execute("xattach", { path: "/proj/shared/site.dxf" });
    expect(await xrefStatus(c)).toBe("Loaded");
    await c.commandLine("circle 0,0 5");
    return c;
  }

  async function crash(c: EngineClient) {
    const recovered = until<{ replayed: number; skipped: string[] }>((r) => c.onRecovered(r));
    await c.crashForTest();
    return recovered;
  }

  async function expectRestored(c: EngineClient) {
    expect(await xrefStatus(c)).toBe("Loaded");
    expect(await entityCount(c)).toBe(2);
    expect((await c.vfsList(undefined, true)).value.entries.map((e) => e.path)).toContain(
      "proj/shared/site.dxf",
    );
    expect((await c.fontList()).value.registered).toEqual(
      expect.arrayContaining(["arial", "liberationsans-regular"]),
    );
  }

  it("replays the mounted xref and the font before the commands that used them", async () => {
    const journal = memoryJournal();
    const c = await siteAndRecover({ snapshotEvery: 1000 }, journal);
    const contents = await journal.load();
    expect(contents.snapshot).toBeNull();
    expect(contents.entries.map((e) => e.entry.kind).slice(0, 2)).toEqual(["vfsPut", "font"]);
    const ev = await crash(c);
    expect(ev.skipped).toEqual([]);
    await expectRestored(c);
  });

  it("keeps the environment in the snapshot and restores the xref from the mounted file", async () => {
    const journal = memoryJournal();
    const c = await siteAndRecover({ snapshotEvery: 1 }, journal);
    const contents = await poll(
      () => journal.load(),
      (j) => j.snapshot !== null && j.entries.length === 0,
    );
    expect(contents.env.map((r) => r.entry.kind)).toEqual(["vfsPut", "font"]);
    // The font is journaled by its URL, not by a copy of its bytes.
    const font = contents.env[1]?.entry;
    expect(
      font?.kind === "font" &&
        font.bytes === undefined &&
        font.url?.endsWith("/fonts/LiberationSans-Regular.ttf"),
    ).toBe(true);
    await crash(c);
    await expectRestored(c);
    // A file removed afterwards stays removed through the next crash.
    await c.vfsRemove("proj");
    await c.commandLine("circle 9,9 1");
    await crash(c);
    expect((await c.vfsList(undefined, true)).value.files).toBe(0);
    expect(await entityCount(c)).toBe(3);
  });
});

describe("several engines on a page", () => {
  it("keep separate journals, and a reload finds its own", async () => {
    const base = `isolation-${Date.now()}`;
    for (const id of [base, `${base}#2`]) databases.push(journalDatabaseName(id));
    const a = pageEngine({ instanceId: base, previousJournal: "discard" });
    const b = pageEngine({ instanceId: base, previousJournal: "discard" });
    await Promise.all([a.ready, b.ready]);
    expect(new Set([a.instanceId, b.instanceId])).toEqual(new Set([base, `${base}#2`]));
    await a.commandLine("line 0,0 10,0 ");
    await b.commandLine("circle 0,0 5");
    await b.commandLine("circle 9,9 1");

    // Crashing one restores its own work only; the other is untouched.
    const recovered = until<{ replayed: number }>((r) => b.onRecovered(r));
    await b.crashForTest();
    expect((await recovered).replayed).toBe(2);
    expect(await entityCount(b)).toBe(2);
    expect(await entityCount(a)).toBe(1);

    // "Close the tab" of `a`: the next engine of the page gets its id and its journal.
    const aId = a.instanceId;
    await new Promise((r) => setTimeout(r, 200));
    a.terminate();
    const again = pageEngine({ instanceId: base });
    await again.ready;
    expect(again.instanceId).toBe(aId);
    expect(again.hasPreviousJournal).toBe(true);
    await again.restoreFromJournal();
    expect(await entityCount(again)).toBe(1);
  });

  it("an engine without an id gets the page's", async () => {
    const c = pageEngine({ previousJournal: "discard" });
    await c.ready;
    expect(c.instanceId).toMatch(/^page:\//);
    if (c.instanceId) databases.push(journalDatabaseName(c.instanceId));
  });
});

describe("renderer events", () => {
  it("reports the GPU connection and frame statistics once a canvas is attached", async () => {
    const c = engine();
    await c.ready;
    const gpu = until<{ state: string; backend?: string }>((r) =>
      c.onGpu((g) => {
        if (g.state === "ready") r(g);
      }),
    );
    const frame = until<{ frames: number; heapBytes: number }>((r) =>
      c.onFrame((f) => {
        if (f.frames > 0) r(f);
      }),
    );
    const canvas = document.createElement("canvas");
    canvas.width = 200;
    canvas.height = 150;
    c.attachCanvas(canvas.transferControlToOffscreen(), { gpu: "webgl", msaa: 1 });
    await c.call("input.resize", { width: 200, height: 150, dpr: 1 });
    await c.commandLine("circle 0,0 5");
    const g = await gpu;
    expect(g.backend).toBe("webgl2");
    expect(c.gpu?.state).toBe("ready");
    const f = await frame;
    expect(f.heapBytes).toBeGreaterThan(0);
  });
});
