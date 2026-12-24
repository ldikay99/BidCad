// The page's side of the PDF reader, with a worker that only pretends to read.
import { beforeEach, describe, expect, it } from "vitest";
import type { PdfWorkerMessage, PdfWorkerRequest } from "../src/pdf/messages.ts";
import { openPdf, PdfError, type PdfReader, placePdfPlan } from "../src/pdf/reader.ts";

const made: FakeWorker[] = [];
class FakeWorker {
  /** This sheet brings the worker down. */
  static bad = 0;
  /** A conversion never ends. */
  static slow = false;
  static refuse: { code: string; message: string } | null = null;
  onmessage: ((e: { data: PdfWorkerMessage }) => void) | null = null;
  onerror: ((e: Partial<ErrorEvent>) => void) | null = null;
  onmessageerror: (() => void) | null = null;
  terminated = false;
  asked: string[] = [];
  constructor() {
    made.push(this);
  }
  terminate() {
    this.terminated = true;
  }
  postMessage(m: PdfWorkerRequest) {
    const say = (data: PdfWorkerMessage) =>
      setTimeout(() => {
        if (!this.terminated) this.onmessage?.({ data });
      });
    if (m.type === "open") {
      if (FakeWorker.refuse) say({ type: "refused", id: m.id, ...FakeWorker.refuse });
      else say({ type: "open", id: m.id, file: { title: "House", count: 3, sheets: [], layers: ["Walls"] } });
      return;
    }
    if (m.type === "convert") {
      this.asked.push(`convert ${JSON.stringify(m.options)}`);
      say({
        type: "stage",
        id: m.id,
        progress: { stage: "converting", sheet: 2, done: 0, of: 2, fraction: 0.5 },
      });
      if (!FakeWorker.slow) say({ type: "convert", id: m.id, plan: new Uint8Array([1, 2, 3]).buffer });
      return;
    }
    this.asked.push(`${m.type} ${m.sheet}`);
    if (m.sheet === FakeWorker.bad) {
      setTimeout(() => this.onerror?.({}));
      return;
    }
    if (m.type === "picture") {
      const pixels = new Uint8Array(m.side * m.side * 4).buffer;
      say({ type: "picture", id: m.id, width: m.side, height: m.side, pixels });
      return;
    }
    say({ type: "progress", id: m.id, share: 0.5 });
    say({
      type: "sheet",
      id: m.id,
      sheet: {
        sheet: m.sheet,
        label: `A-10${m.sheet}`,
        width: 36,
        height: 24,
        kind: "lines",
        lines: 9,
        texts: 0,
        pictures: 0,
        objects: 9,
        scales: [],
      },
    });
  }
}
const open = (more: object = {}): Promise<PdfReader> =>
  openPdf(new Uint8Array([1, 2, 3]), { createWorker: () => new FakeWorker() as unknown as Worker, ...more });
const code = (p: Promise<unknown>) => p.then(() => "none").catch((e: PdfError) => e.code);

beforeEach(() => {
  made.length = 0;
  FakeWorker.bad = 0;
  FakeWorker.slow = false;
  FakeWorker.refuse = null;
});

describe("openPdf", () => {
  it("lists the sheets one after the other and says how far it is", async () => {
    const reader = await open();
    expect(reader.about).toMatchObject({ title: "House", count: 3, layers: ["Walls"] });
    const seen: string[] = [];
    const shares: number[] = [];
    const list = await reader.sheets((s, done, of) => seen.push(`${s.label} ${done}/${of}`), {
      onProgress: (s) => shares.push(Math.round(s * 100)),
    });
    expect(seen).toEqual(["A-101 1/3", "A-102 2/3", "A-103 3/3"]);
    expect(shares).toEqual([17, 33, 50, 67, 83, 100]);
    expect(list.sheets).toHaveLength(3);
    reader.close();
    expect(made[0]?.terminated).toBe(true);
    expect(await code(reader.sheet(1))).toBe("stopped");
  });

  it("draws pictures before it goes on with the list", async () => {
    const reader = await open();
    const all = [reader.sheet(1), reader.sheet(2), reader.picture(3, 8), reader.picture(1, 8)];
    await Promise.all(all);
    expect(made[0]?.asked).toEqual(["sheet 1", "picture 3", "picture 1", "sheet 2"]);
    const p = await reader.picture(1, 8);
    expect([p.width, p.height, p.rgba.length]).toEqual([8, 8, 256]);
    reader.close();
  });

  it("says which sheet brought the reader down, and goes on with a new one", async () => {
    FakeWorker.bad = 2;
    const reader = await open();
    const list = await reader.sheets();
    expect(list.sheets.map((s) => [s.label, s.problem === undefined])).toEqual([
      ["A-101", true],
      ["2", false],
      ["A-103", true],
    ]);
    expect(made).toHaveLength(2);
    expect(await code(reader.picture(2, 8))).toBe("crashed");
    expect((await reader.picture(3, 8)).width).toBe(8);
    reader.close();
  });

  it("stops when asked to", async () => {
    const reader = await open();
    const stop = new AbortController();
    const running = code(reader.sheets((_, done) => done === 1 && stop.abort(), { signal: stop.signal }));
    expect(await running).toBe("stopped");
    // The reader is still good for more.
    expect((await reader.sheet(2)).label).toBe("A-102");
    reader.close();
    const early = new AbortController();
    const opening = code(open({ signal: early.signal }));
    early.abort();
    expect(await opening).toBe("stopped");
    expect(made.every((w) => w.terminated)).toBe(true);
  });

  it("converts sheets to a plan, and stopping it leaves the reader good for more", async () => {
    const reader = await open();
    const heard: string[] = [];
    const plan = await reader.convert(
      { sheets: [2, 3], scale: "1:50" },
      { onProgress: (p) => heard.push(`${p.stage} ${p.sheet} ${p.fraction}`) },
    );
    expect([...new Uint8Array(plan)]).toEqual([1, 2, 3]);
    expect(heard).toEqual(["converting 2 0.5"]);
    expect(made[0]?.asked).toEqual([
      'convert {"layers":"auto","leaveOut":[],"separate":true,"sheets":[2,3],"scale":"1:50"}',
    ]);
    FakeWorker.slow = true;
    const stop = new AbortController();
    const running = code(
      reader.convert({ sheets: [1] }, { signal: stop.signal, onProgress: () => stop.abort() }),
    );
    expect(await running).toBe("stopped");
    expect(made[0]?.terminated).toBe(true);
    expect((await reader.sheet(1)).label).toBe("A-101");
    expect(made).toHaveLength(2);
    reader.close();
  });

  it("hands a plan to the engine as a file, and lets the file go also when it is refused", async () => {
    const calls: unknown[] = [];
    let refuse = false;
    const engine = {
      vfsPut: async (path: string, bytes: ArrayBuffer) => calls.push(["put", path, bytes.byteLength]),
      execute: async (id: string, params: unknown) => {
        calls.push([id, params]);
        if (refuse) throw new Error("no");
        return { value: { sheets: [], doubts: [], message: "in" } };
      },
      releaseFile: (path: string) => calls.push(["release", path]),
    } as unknown as Parameters<typeof placePdfPlan>[0];
    const done = await placePdfPlan(engine, new ArrayBuffer(9), { name: "house.pdf", place: [1, 2] });
    expect(done.message).toBe("in");
    const path = (calls[0] as string[])[1];
    expect(calls).toEqual([
      ["put", path, 9],
      ["pdf.import", { name: "house.pdf", place: [1, 2], plan: path }],
      ["release", path],
    ]);
    refuse = true;
    await expect(placePdfPlan(engine, new ArrayBuffer(9))).rejects.toThrow("no");
    expect((calls.at(-1) as string[])[0]).toBe("release");
  });

  it("refuses with the reason, and frees the worker", async () => {
    FakeWorker.refuse = { code: "password", message: "This file asks for a password." };
    await expect(open()).rejects.toEqual(new PdfError("password", "This file asks for a password."));
    expect(await code(open())).toBe("password");
    expect(made.every((w) => w.terminated)).toBe(true);
  });
});
