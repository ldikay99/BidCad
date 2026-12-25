// Slow is not stopped: an engine that is alive on a very busy computer is not started again, one that has
// really stopped still is. The worker is a stand-in and the time is that of the test.
import { PROTOCOL_VERSION, type WorkerMessage } from "@bidcad/protocol";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createEngine, type EngineClient } from "../src/client.ts";
import { memoryJournal } from "../src/journal.ts";

class StandIn {
  static last: StandIn | null = null;
  onmessage: ((e: { data: unknown }) => void) | null = null;
  /** Requests that wait for an answer. */
  waiting: number[] = [];
  constructor() {
    StandIn.last = this;
  }
  postMessage(m: { type?: string; id?: number }): void {
    if (m.type === "init") {
      queueMicrotask(() =>
        this.say({
          type: "ready",
          protocolVersion: PROTOCOL_VERSION,
          engineVersion: "test",
          testHooks: false,
        }),
      );
    } else if (m.id !== undefined) this.waiting.push(m.id);
  }
  say(m: WorkerMessage): void {
    this.onmessage?.({ data: m });
  }
  answer(): void {
    const id = this.waiting.shift();
    if (id !== undefined)
      this.say({ type: "response", id, delta: { committed: [] }, ok: { kind: "none" } } as never);
  }
  terminate(): void {
    this.onmessage = null;
  }
}

let engine: EngineClient;
let crashes: string[];
const seconds = (n: number) => vi.advanceTimersByTimeAsync(n * 1000);
const worker = () => StandIn.last as StandIn;
const card = { type: "gpu", state: "ready", backend: "webgpu", adapter: "A card" } as WorkerMessage;
const software = { ...card, adapter: "ANGLE (SwiftShader driver)" } as WorkerMessage;

beforeEach(async () => {
  vi.useFakeTimers();
  vi.stubGlobal("Worker", StandIn);
  engine = createEngine({ journal: memoryJournal() });
  crashes = [];
  engine.onCrash((e) => crashes.push(e.reason));
  await engine.ready;
});

afterEach(() => {
  engine.terminate();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

/** A cheap request, on its way to the worker. */
const move = async () => {
  void engine.call("query.tables").catch(() => undefined);
  await seconds(0);
  expect(worker().waiting).toHaveLength(1);
};

describe("an engine that is alive", () => {
  it("may take long for a picture, and answers after it", async () => {
    worker().say(card);
    await move();
    worker().say({ type: "working" });
    await seconds(40);
    worker().say({ type: "working" });
    await seconds(40);
    expect(crashes).toEqual([]);
    worker().answer();
    await seconds(100);
    expect(crashes).toEqual([]);
  });

  it("may take long before it has said what draws", async () => {
    await move();
    await seconds(40);
    expect(crashes).toEqual([]);
    worker().say({ type: "gpu", state: "connecting" } as WorkerMessage);
    await seconds(40);
    expect(crashes).toEqual([]);
  });

  it("may take long for every picture without a card", async () => {
    worker().say(software);
    await move();
    await seconds(40);
    expect(crashes).toEqual([]);
  });
});

describe("an engine that has stopped", () => {
  it("is started again soon when a card draws and nothing is on its way", async () => {
    worker().say(card);
    await move();
    await seconds(14);
    expect(crashes).toEqual([]);
    await seconds(2);
    expect(crashes).toEqual(["watchdog"]);
  });

  it("is started again in the middle of a picture, a file or a drawing in software too", async () => {
    worker().say(card);
    await move();
    worker().say({ type: "working" });
    await seconds(59);
    expect(crashes).toEqual([]);
    await seconds(2);
    expect(crashes).toEqual(["watchdog"]);
  });

  it("does not live on what it said of a picture before its last answer", async () => {
    worker().say(card);
    await move();
    worker().say({ type: "working" });
    worker().answer();
    await move();
    await seconds(16);
    expect(crashes).toEqual(["watchdog"]);
  });
});
