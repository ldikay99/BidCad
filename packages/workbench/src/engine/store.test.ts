import type { StateDelta } from "@bidcad/engine-client";
import { describe, expect, it } from "vitest";
import { doc, IDLE, prompt } from "../../test/engine.ts";
import {
  activeDocument,
  applyDelta,
  createEngineStore,
  HISTORY_LIMIT,
  RECALL_LIMIT,
  reduceDelta,
  remember,
  takesFreeText,
} from "./store.ts";

function delta(partial: Partial<StateDelta> & { revision: number }): StateDelta {
  return { logAppend: [], settingsChanged: false, errors: [], committed: [], ...partial };
}

const texts = (store: ReturnType<typeof createEngineStore>) => store.getState().history.map((l) => l.text);

describe("engine mirror", () => {
  it("mirrors the fields a delta carries and keeps the others", () => {
    const store = createEngineStore();
    applyDelta(
      store,
      delta({ revision: 1, prompt: IDLE, running: null, docs: [doc(0, "A.dxf")], activeDoc: 0 }),
    );
    const docs = store.getState().docs;
    applyDelta(store, delta({ revision: 2, selection: ["1A"] }));
    const s = store.getState();
    expect(s.revision).toBe(2);
    expect(s.selection).toEqual(["1A"]);
    expect(s.docs).toBe(docs);
    expect(activeDocument(s)?.title).toBe("A.dxf");
  });

  it("treats null as a change (the command ended) and absence as no change", () => {
    const store = createEngineStore();
    applyDelta(store, delta({ revision: 1, running: "line", prompt: prompt("LINE", "Specify first point") }));
    applyDelta(store, delta({ revision: 2 }));
    expect(store.getState().running).toBe("line");
    applyDelta(store, delta({ revision: 3, running: null, prompt: IDLE }));
    expect(store.getState().running).toBeNull();
    expect(store.getState().prompt).toBeNull();
    expect(store.getState().promptText).toBe("Command:");
  });

  it("ignores the state of a stale delta but keeps its history lines", () => {
    const store = createEngineStore();
    applyDelta(store, delta({ revision: 5, selection: ["A"] }));
    applyDelta(store, delta({ revision: 4, selection: ["B"], logAppend: ["late line"] }));
    expect(store.getState().selection).toEqual(["A"]);
    expect(store.getState().revision).toBe(5);
    expect(texts(store)).toEqual(["late line"]);
  });

  it("writes answered prompts only as the engine echoes them (each exactly once)", () => {
    const store = createEngineStore();
    applyDelta(
      store,
      delta({
        revision: 1,
        running: "line",
        prompt: prompt("LINE", "Specify first point"),
        logAppend: ["Command: LINE"],
      }),
    );
    // Answered by a click: the engine echoes the prompt alone, with the next prompt.
    applyDelta(
      store,
      delta({
        revision: 2,
        prompt: prompt("LINE", "Specify next point", { keywords: ["Undo"] }),
        logAppend: ["LINE Specify first point:"],
      }),
    );
    // Answered by typing: the engine echoes the prompt with what was typed.
    applyDelta(
      store,
      delta({
        revision: 3,
        prompt: prompt("LINE", "Specify next point", { keywords: ["Undo"] }),
        logAppend: ["LINE Specify next point or [Undo]: 10,0"],
      }),
    );
    // Enter ends the command; prompt changes alone never add lines.
    applyDelta(
      store,
      delta({ revision: 4, running: null, prompt: IDLE, logAppend: ["LINE Specify next point or [Undo]:"] }),
    );
    applyDelta(
      store,
      delta({ revision: 5, running: "circle", prompt: prompt("CIRCLE", "Specify center point") }),
    );
    applyDelta(store, delta({ revision: 6, prompt: prompt("CIRCLE", "Specify radius") }));
    expect(texts(store)).toEqual([
      "Command: LINE",
      "LINE Specify first point:",
      "LINE Specify next point or [Undo]: 10,0",
      "LINE Specify next point or [Undo]:",
    ]);
  });

  it("does not write the idle prompt (the engine logs `Command: X` itself)", () => {
    const store = createEngineStore();
    applyDelta(store, delta({ revision: 1, prompt: IDLE, running: null }));
    applyDelta(
      store,
      delta({ revision: 2, prompt: prompt("CIRCLE", "Specify center point"), running: "circle" }),
    );
    expect(texts(store)).toEqual([]);
  });

  it("shows errors that the log does not already show", () => {
    const store = createEngineStore();
    applyDelta(
      store,
      delta({
        revision: 1,
        logAppend: ["Invalid point."],
        errors: [
          { code: "other", message: "Invalid point.", command: null },
          { code: "other", message: "Other failure", command: null },
        ],
      }),
    );
    expect(store.getState().history.map((l) => [l.text, l.kind])).toEqual([
      ["Invalid point.", "engine"],
      ["Other failure", "error"],
    ]);
  });

  it("caps the history at the engine's limit", () => {
    const store = createEngineStore();
    const lines = Array.from({ length: HISTORY_LIMIT + 10 }, (_, i) => `line ${i}`);
    applyDelta(store, delta({ revision: 1, logAppend: lines }));
    const history = store.getState().history;
    expect(history).toHaveLength(HISTORY_LIMIT);
    expect(history[0]?.text).toBe("line 10");
    expect(new Set(history.map((l) => l.id)).size).toBe(HISTORY_LIMIT);
  });

  it("remembers typed inputs for recall without blanks or repeats", () => {
    const store = createEngineStore();
    for (const text of ["line", "line", " ", "0,0", "line"]) remember(store, text);
    expect(store.getState().recall).toEqual(["line", "0,0", "line"]);
    for (let i = 0; i < RECALL_LIMIT + 5; i++) remember(store, `x${i}`);
    expect(store.getState().recall).toHaveLength(RECALL_LIMIT);
  });

  it("knows free-text prompts (spaces are typed there)", () => {
    expect(takesFreeText(null)).toBe(false);
    expect(takesFreeText(prompt("TEXT", "Enter text", { text: true, point: false }).active)).toBe(true);
    expect(takesFreeText(prompt("LINE", "Specify first point").active)).toBe(false);
  });

  it("reduces without touching unrelated fields", () => {
    const store = createEngineStore();
    const patch = reduceDelta(store.getState(), delta({ revision: 1 }));
    expect(patch).toEqual({ revision: 1 });
  });
});
