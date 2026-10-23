import type { LayerInfo } from "@bidcad/engine-client";
import { describe, expect, it } from "vitest";
import { layer } from "../../../../test/tables.ts";
import {
  applyPlan,
  draftRgb,
  draftsFromLayers,
  editTargets,
  hasChanges,
  isProtected,
  type LayerDraft,
  newDraft,
  parseApplyRefusal,
  refusedRow,
  uniqueLayerName,
} from "./model.ts";

const LAYERS: LayerInfo[] = [layer("0"), layer("Walls"), layer("Doors")];

function edit(drafts: LayerDraft[], name: string, patch: Partial<LayerDraft>): LayerDraft[] {
  return drafts.map((d) => (d.name === name ? { ...d, ...patch } : d));
}

describe("applyPlan", () => {
  it("does nothing for an unedited table", () => {
    const drafts = draftsFromLayers(LAYERS);
    expect(applyPlan(drafts, "0", "0")).toBeNull();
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
    expect(applyPlan(drafts, "0", "0")?.params).toEqual({
      set: [
        {
          name: "Walls",
          frozen: true,
          color: 1,
          linetype: "Dashed",
          lineweight: 0.25,
          transparency: 30,
          description: "Exterior",
        },
      ],
    });
  });

  it("sends true colours as hex and renames as newName", () => {
    const drafts = edit(draftsFromLayers(LAYERS), "Doors", {
      name: "Windows",
      color: { kind: "rgb", value: "#ff8000" },
    });
    expect(applyPlan(drafts, "0", "0")?.params).toEqual({
      set: [{ name: "Doors", color: "#ff8000", newName: "Windows" }],
    });
  });

  it("puts every change of the dialog in one call: create, set, delete and current", () => {
    const base = draftsFromLayers(LAYERS);
    const drafts = [
      ...edit(edit(base, "Walls", { locked: true }), "Doors", { deleted: true }),
      newDraft("new:1", "Roof"),
    ];
    const plan = applyPlan(drafts, "0", "new:1");
    expect(plan?.params).toEqual({
      create: [
        {
          name: "Roof",
          color: 7,
          linetype: "Continuous",
          lineweight: "Default",
          on: true,
          frozen: false,
          locked: false,
          plot: true,
          transparency: 0,
          description: "",
        },
      ],
      set: [{ name: "Walls", locked: true }],
      delete: ["Doors"],
      current: "Roof",
    });
    expect(plan?.keys).toEqual({
      create: ["new:1"],
      set: ["Walls"],
      delete: ["Doors"],
      current: ["new:1"],
    });
  });

  it("names the current layer by its name after the renames", () => {
    const drafts = edit(draftsFromLayers(LAYERS), "Walls", { name: "Exterior" });
    const plan = applyPlan(drafts, "0", "Walls");
    expect(plan?.params).toEqual({
      set: [{ name: "Walls", newName: "Exterior" }],
      current: "Exterior",
    });
  });

  it("does not ask for the current layer again when it stays the same layer", () => {
    const drafts = edit(draftsFromLayers(LAYERS), "0", { description: "base" });
    expect(applyPlan(drafts, "0", "0")?.params).toEqual({ set: [{ name: "0", description: "base" }] });
  });

  it("drops a layer that was made and deleted without ever reaching the engine", () => {
    const drafts = [...draftsFromLayers(LAYERS), { ...newDraft("new:1", "Temp"), deleted: true }];
    expect(applyPlan(drafts, "0", "0")).toBeNull();
  });
});

describe("engine refusals", () => {
  const drafts = [
    ...edit(edit(draftsFromLayers(LAYERS), "Walls", { locked: true }), "Doors", { locked: true }),
    newDraft("new:1", "Roof"),
  ];
  const plan = applyPlan(drafts, "0", "0");

  it("reads which entry the engine refused", () => {
    expect(parseApplyRefusal("invalid parameters for `layer.apply`: set[1]: no layer `Doors`")).toEqual({
      list: "set",
      index: 1,
      message: "no layer `Doors`",
    });
    expect(parseApplyRefusal("create[0]: layer `Roof` already exists")).toMatchObject({
      list: "create",
      index: 0,
    });
    expect(parseApplyRefusal("`current` must be a layer name")).toBeNull();
  });

  it("finds the row behind the refused entry, with the engine's words", () => {
    if (plan === null) throw new Error("no plan");
    expect(refusedRow(plan, "layer.apply: set[1]: cannot freeze the current layer")).toEqual({
      key: "Doors",
      message: "cannot freeze the current layer",
    });
    expect(refusedRow(plan, "create[0]: invalid layer name")).toEqual({
      key: "new:1",
      message: "invalid layer name",
    });
    expect(refusedRow(plan, "set[9]: whatever")).toBeNull();
    expect(refusedRow(plan, "`create` must be a list")).toBeNull();
  });
});

describe("helpers", () => {
  it("names new layers after the first free LayerN, ignoring case", () => {
    const drafts = [...draftsFromLayers([layer("layer1"), layer("Layer2")]), newDraft("new:1", "LAYER3")];
    expect(uniqueLayerName(drafts)).toBe("Layer4");
  });

  it("protects layer 0, Defpoints, the layer that will be current and the one that is current now", () => {
    const drafts = draftsFromLayers([layer("0"), layer("Defpoints"), layer("Walls"), layer("Doors")]);
    const [zero, defpoints, walls, doors] = drafts;
    expect(isProtected(zero as LayerDraft, "Walls")).toBe(true);
    expect(isProtected(defpoints as LayerDraft, "Walls")).toBe(true);
    expect(isProtected(walls as LayerDraft, "Walls")).toBe(true);
    expect(isProtected(doors as LayerDraft, "Walls")).toBe(false);
    // `layer.apply` deletes before it changes the current layer.
    expect(isProtected(doors as LayerDraft, "Walls", "Doors")).toBe(true);
  });

  it("applies an edit to the whole selection only when the edited row is part of it", () => {
    expect(editTargets(new Set(["a", "b"]), "a")).toEqual(new Set(["a", "b"]));
    expect(editTargets(new Set(["a", "b"]), "c")).toEqual(new Set(["c"]));
  });

  it("keeps the engine's resolved colour only while the colour is the one it reported", () => {
    const red = layer("Walls", { color: { kind: "index", value: 1 } });
    const [draft] = draftsFromLayers([red]);
    expect(draftRgb(draft as LayerDraft)).toBe("#ff0000");
    expect(draftRgb({ ...(draft as LayerDraft), color: { kind: "index", value: 3 } })).toBeUndefined();
    expect(draftRgb(newDraft("new:1", "Roof"))).toBeUndefined();
  });
});
