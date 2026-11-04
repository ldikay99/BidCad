import { afterEach, describe, expect, it } from "vitest";
import { isBootMessage, type StartupStatus, StartupTracker } from "../src/startup.ts";

afterEach(() => {
  performance.clearMarks();
  performance.clearMeasures();
});

describe("startup tracker", () => {
  it("moves forward through the phases and never back within an attempt", () => {
    const t = new StartupTracker();
    const seen: string[] = [];
    t.subscribe((s) => seen.push(`${s.attempt}:${s.phase}`));
    t.begin();
    t.enter("wasm");
    t.enter("wasm"); // a heartbeat: no change
    t.enter("engine");
    t.enter("wasm"); // late: ignored
    t.enter("journal");
    t.enter("ready");
    expect(seen).toEqual(["1:worker", "1:wasm", "1:engine", "1:journal", "1:ready"]);
    expect(Object.keys(t.status.timings)).toEqual(["worker", "wasm", "engine", "journal", "ready"]);
  });

  it("counts restarts as attempts and stays failed until the next one", () => {
    const t = new StartupTracker();
    t.begin();
    t.enter("wasm");
    t.fail();
    t.enter("engine");
    expect(t.status.phase).toBe("failed");
    t.begin();
    expect(t.status).toMatchObject({ phase: "worker", attempt: 2, timings: { worker: 0 } });
  });

  it("marks each phase and measures the whole startup", () => {
    const t = new StartupTracker();
    t.begin();
    t.enter("ready");
    const marks = performance.getEntriesByType("mark").map((m) => m.name);
    expect(marks).toEqual(["bidcad-engine:worker", "bidcad-engine:ready"]);
    expect(performance.getEntriesByName("bidcad-engine:startup")).toHaveLength(1);
  });

  it("keeps a failing listener from breaking the others", () => {
    const t = new StartupTracker();
    const seen: StartupStatus[] = [];
    t.subscribe(() => {
      throw new Error("listener");
    });
    t.subscribe((s) => seen.push(s));
    t.begin();
    expect(seen).toHaveLength(1);
  });

  it("recognises only well-formed boot messages", () => {
    expect(isBootMessage({ type: "boot", phase: "wasm", at: 1 })).toBe(true);
    expect(isBootMessage({ type: "boot", phase: "ready", at: 1 })).toBe(false);
    expect(isBootMessage({ type: "ready" })).toBe(false);
    expect(isBootMessage(null)).toBe(false);
  });
});
