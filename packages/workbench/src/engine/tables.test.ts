import type { Committed, StateDelta } from "@bidcad/engine-client";
import { describe, expect, it } from "vitest";
import { needsTables } from "./store.ts";

function delta(partial: Partial<StateDelta> = {}): StateDelta {
  return { revision: 1, logAppend: [], settingsChanged: false, errors: [], committed: [], ...partial };
}

const executed = (id: string): Committed => ({
  kind: "execute",
  id,
  params: {},
  pickfirst: [],
  snapshot: false,
});
const typed = (name: string): Committed => ({
  kind: "interactive",
  name,
  pickfirst: [],
  inputs: [],
  origin: { kind: "command" },
  snapshot: false,
});

describe("when the tables are fetched again", () => {
  it("fetches when the engine says the layers, the styles or the layouts changed", () => {
    const flags = { layers: false, styles: false, blocks: false, layouts: false };
    expect(needsTables(delta({ tablesChanged: { ...flags, layers: true } }))).toBe(true);
    expect(needsTables(delta({ tablesChanged: { ...flags, styles: true } }))).toBe(true);
    expect(needsTables(delta({ tablesChanged: { ...flags, layouts: true } }))).toBe(true);
  });

  it("leaves a block-only change alone", () => {
    const flags = { layers: false, styles: false, blocks: true, layouts: false };
    expect(needsTables(delta({ tablesChanged: flags }))).toBe(false);
  });

  it("fetches after a layer command that only moves the current-layer marker", () => {
    // Making a thawed layer current leaves the layer table equal: no `tablesChanged`, but a record.
    expect(needsTables(delta({ committed: [executed("layer.current")] }))).toBe(true);
    expect(needsTables(delta({ committed: [executed("laymcur")] }))).toBe(true);
    expect(needsTables(delta({ committed: [typed("-layer")] }))).toBe(true);
    expect(needsTables(delta({ committed: [typed("circle")] }))).toBe(false);
  });

  it("ignores commands that cannot touch the layers", () => {
    expect(needsTables(delta())).toBe(false);
    expect(needsTables(delta({ committed: [executed("circle"), executed("properties.set")] }))).toBe(false);
  });
});
