import type { LayerInfo } from "@bidcad/engine-client";
import { describe, expect, it } from "vitest";
import { layer } from "../../../../test/tables.ts";
import {
  draftsFromLayers,
  editTargets,
  hasChanges,
  isProtected,
  type LayerDraft,
  newDraft,
  operations,
  uniqueLayerName,
} from "./model.ts";

const LAYERS: LayerInfo[] = [layer("0"), layer("Walls"), layer("Doors")];

function edit(drafts: LayerDraft[], name: string, patch: Partial<LayerDraft>): LayerDraft[] {
  return drafts.map((d) => (d.name === name ? { ...d, ...patch } : d));
}

describe("operations", () => {
  it("does nothing for an unedited table", () => {
    const drafts = draftsFromLayers(LAYERS);
    expect(operations(drafts, "0", "0")).toEqual([]);
    expect(hasChanges(drafts, "0", "0")).toBe(false);
  });

  it("sends only the properties that changed, with the engine's parameter names", () => {
    const drafts = edit(draftsFromLayers(LAYERS), "Walls", {
      color: { kind: "index", value: 1 },
      frozen: true,
      lineweight: 25,
      linetype: "Dashed",
      transparency: 30,
      description: "Exterior",
    });
    expect(operations(drafts, "0", "0")).toEqual([
      {
        id: "layer.set",
        params: {
          name: "Walls",
          frozen: true,
          color: 1,
          linetype: "Dashed",
          lineweight: 0.25,
          transparency: 30,
          description: "Exterior",
        },
      },
    ]);
  });

  it("sends true colours as hex and renames as newName", () => {
    const drafts = edit(draftsFromLayers(LAYERS), "Doors", {
      name: "Windows",
      color: { kind: "rgb", value: "#ff8000" },
    });
    expect(operations(drafts, "0", "0")).toEqual([
      { id: "layer.set", params: { name: "Doors", color: "#ff8000", newName: "Windows" } },
    ]);
  });

  it("makes a new layer with all its properties, then makes it current when asked", () => {
    const drafts = [...draftsFromLayers(LAYERS), newDraft("new:1", "Roof")];
    const ops = operations(drafts, "0", "new:1");
    expect(ops).toHaveLength(2);
    expect(ops[0]).toMatchObject({
      id: "layer.new",
      params: { name: "Roof", color: 7, linetype: "Continuous" },
    });
    expect(ops[1]).toEqual({ id: "layer.current", params: { name: "Roof" } });
  });

  it("changes the current layer before deleting the old one", () => {
    const drafts = edit(draftsFromLayers(LAYERS), "0", {});
    const withDelete = drafts.map((d) => (d.name === "Doors" ? { ...d, deleted: true } : d));
    const ops = operations(withDelete, "Doors", "Walls");
    expect(ops.map((o) => o.id)).toEqual(["layer.current", "layer.delete"]);
    expect(ops[0]?.params).toEqual({ name: "Walls" });
    expect(ops[1]?.params).toEqual({ name: "Doors" });
  });

  it("drops a layer that was made and deleted without ever reaching the engine", () => {
    const drafts = [...draftsFromLayers(LAYERS), { ...newDraft("new:1", "Temp"), deleted: true }];
    expect(operations(drafts, "0", "0")).toEqual([]);
  });
});

describe("helpers", () => {
  it("names new layers after the first free LayerN, ignoring case", () => {
    const drafts = [...draftsFromLayers([layer("layer1"), layer("Layer2")]), newDraft("new:1", "LAYER3")];
    expect(uniqueLayerName(drafts)).toBe("Layer4");
  });

  it("protects layer 0, Defpoints and the layer that will be current", () => {
    const drafts = draftsFromLayers([layer("0"), layer("Defpoints"), layer("Walls"), layer("Doors")]);
    const [zero, defpoints, walls, doors] = drafts;
    expect(isProtected(zero as LayerDraft, "Walls")).toBe(true);
    expect(isProtected(defpoints as LayerDraft, "Walls")).toBe(true);
    expect(isProtected(walls as LayerDraft, "Walls")).toBe(true);
    expect(isProtected(doors as LayerDraft, "Walls")).toBe(false);
  });

  it("applies an edit to the whole selection only when the edited row is part of it", () => {
    expect(editTargets(new Set(["a", "b"]), "a")).toEqual(new Set(["a", "b"]));
    expect(editTargets(new Set(["a", "b"]), "c")).toEqual(new Set(["c"]));
  });
});
