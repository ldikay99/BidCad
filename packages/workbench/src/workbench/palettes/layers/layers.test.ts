import type { LayerInfo } from "@bidcad/engine-client";
import { describe, expect, it } from "vitest";
import { layer } from "../../../../test/tables.ts";
import { groupLayers, standardGroupOf } from "./groups.ts";
import { buildRows, layersInRange } from "./rows.ts";
import { fieldPlan, invertPlan, isolatePlan, stateOf, visibilityPlan } from "./switches.ts";
import { parseView } from "./viewState.ts";
import { availableViews, viewShows } from "./views.ts";

const names = (list: readonly LayerInfo[]) => list.map((l) => l.name);
const of = (...all: string[]) => all.map((name) => layer(name));

describe("layer groups from the names", () => {
  it.each([
    ["A-WALL", "architecture"],
    ["a_wall", "architecture"],
    ["A-ANNO", "notes"],
    ["A-ANNO-DIMS", "notes"],
    ["A-ANNOTATION", "architecture"],
    ["S-BEAM", "structure"],
    ["E-LITE", "electrical"],
    ["P-FIXT", "plumbing"],
    ["M$DUCT", "mechanical"],
    ["C-TOPO", "site"],
    ["L-PLNT", "site"],
    ["3D-Walls", "model3d"],
    ["Walls", null],
    ["AB-WALL", null],
    ["-hidden", null],
  ])("reads %s as %s", (name, group) => {
    expect(standardGroupOf(name)).toBe(group);
  });

  it("groups other names by a prefix at least two of them share, and the rest under Other", () => {
    const groups = groupLayers(of("0", "Furn-Beds", "Furn-Chairs", "Lone-One", "A-DOOR", "3D-Roof"));
    expect(groups.map((g) => [g.key, g.prefix, names(g.members)])).toEqual([
      ["architecture", null, ["A-DOOR"]],
      ["model3d", null, ["3D-Roof"]],
      ["prefix:furn", "Furn", ["Furn-Beds", "Furn-Chairs"]],
      ["other", null, ["0", "Lone-One"]],
    ]);
  });
});

describe("layer rows", () => {
  const layers = of("A-DOOR", "A-WALL", "E-LITE", "Notes");
  const build = (query: string, open = false, grouped = true) =>
    buildRows({
      layers,
      groups: groupLayers(layers),
      grouped,
      query,
      labelOf: (key) => (key === "electrical" ? "Electrical" : key),
      isOpen: () => open,
    });
  const ids = (query: string, open = false, grouped = true) =>
    build(query, open, grouped).rows.map((r) => r.id);

  it("lists collapsed groups, their layers when open, or a plain list", () => {
    expect(ids("")).toEqual(["g:architecture", "g:electrical", "g:other"]);
    expect(ids("", true)).toEqual([
      "g:architecture",
      "l:A-DOOR",
      "l:A-WALL",
      "g:electrical",
      "l:E-LITE",
      "g:other",
      "l:Notes",
    ]);
    expect(ids("", false, false)).toEqual(["l:A-DOOR", "l:A-WALL", "l:E-LITE", "l:Notes"]);
  });

  it("stays a plain list when the names make no groups", () => {
    const plain = of("0", "Walls");
    const made = buildRows({
      layers: plain,
      groups: groupLayers(plain),
      grouped: true,
      query: "",
      labelOf: (key) => key,
      isOpen: () => false,
    });
    expect(made.tree).toBe(false);
    expect(made.rows).toHaveLength(2);
  });

  it("finds by layer name or group name, every word, and shows what it finds", () => {
    expect(ids("door")).toEqual(["g:architecture", "l:A-DOOR"]);
    expect(ids("electr")).toEqual(["g:electrical", "l:E-LITE"]);
    expect(ids("a- wall")).toEqual(["g:architecture", "l:A-WALL"]);
    expect(build("zzz").rows).toEqual([]);
    expect(build("zzz").found).toEqual([]);
  });

  it("takes every layer of a collapsed group in a range, but not of an open one", () => {
    const closed = build("").rows;
    expect(names(layersInRange(closed, 0, 1))).toEqual(["A-DOOR", "A-WALL", "E-LITE"]);
    const open = build("", true).rows;
    expect(names(layersInRange(open, 2, 4, -1))).toEqual(["A-WALL", "E-LITE"]);
    expect(names(layersInRange(open, 0, 1, 0))).toEqual(["A-DOOR", "A-WALL"]);
  });
});

describe("changes to many layers", () => {
  const layers = [
    layer("A", { current: true }),
    layer("B", { on: false }),
    layer("C", { frozen: true }),
    layer("D", { on: false, frozen: true }),
  ];

  it("says whether all, none or some layers have a property", () => {
    expect(stateOf(layers, (l) => l.plot)).toBe(true);
    expect(stateOf(layers, (l) => l.locked)).toBe(false);
    expect(stateOf(layers, (l) => l.on)).toBe("mixed");
  });

  it("lists only the layers that change, and never freezes the current one", () => {
    expect(fieldPlan(layers, "on", false, "A").set).toEqual([
      { name: "A", on: false },
      { name: "C", on: false },
    ]);
    expect(fieldPlan(layers, "frozen", true, "A")).toEqual({
      set: [{ name: "B", frozen: true }],
      keptCurrent: true,
    });
  });

  it("shows by turning on and thawing, hides by turning off, and inverts", () => {
    expect(visibilityPlan(layers, () => true)).toEqual([
      { name: "B", on: true },
      { name: "C", frozen: false },
      { name: "D", on: true, frozen: false },
    ]);
    expect(invertPlan(layers)).toEqual([
      { name: "A", on: false },
      { name: "B", on: true },
      { name: "C", frozen: false },
      { name: "D", on: true, frozen: false },
    ]);
  });

  it("isolates in one call and moves the current layer to a kept one", () => {
    expect(isolatePlan(layers, new Set(["B"]), "A")).toEqual({
      set: [
        { name: "A", on: false },
        { name: "B", on: true },
      ],
      current: "B",
    });
    expect(isolatePlan([layer("A")], new Set(["A"]), "A")).toEqual({});
  });
});

describe("ready-made views", () => {
  const house = of(
    "0",
    "Defpoints",
    "A-WALL",
    "A-ANNO",
    "E-LITE",
    "P-FIXT",
    "C-ANNO-DIMS",
    "3D-Walls",
    "L-PLNT",
  );
  const shown = (view: Parameters<typeof viewShows>[0]) =>
    names(house.filter((l) => viewShows(view, l.name) === true));

  it("works each view out from the names, leaving layer 0 and Defpoints alone", () => {
    expect(shown("everything")).toEqual(names(house));
    expect(shown("clean")).toEqual(["A-WALL", "L-PLNT"]);
    expect(shown("electrical")).toEqual(["A-WALL", "E-LITE"]);
    expect(shown("model3d")).toEqual(["3D-Walls"]);
    expect(shown("plan")).toEqual(["A-WALL", "A-ANNO", "E-LITE", "P-FIXT", "C-ANNO-DIMS", "L-PLNT"]);
    expect(viewShows("clean", "0")).toBeNull();
    expect(viewShows("plan", "DEFPOINTS")).toBeNull();
  });

  it("offers only the views the drawing has something for", () => {
    expect(availableViews(of("0", "Walls"))).toEqual(["everything"]);
    expect(availableViews(house)).toEqual([
      "everything",
      "clean",
      "electrical",
      "plumbing",
      "model3d",
      "plan",
    ]);
  });
});

describe("the remembered way of seeing the list", () => {
  it("reads what was stored and falls back on anything odd", () => {
    const fallback = { mode: "grouped", open: {} };
    expect(parseView(null)).toEqual(fallback);
    expect(parseView("{oops")).toEqual(fallback);
    expect(parseView("7")).toEqual(fallback);
    expect(parseView("null")).toEqual(fallback);
    expect(parseView('{"mode":"list","open":{"electrical":true,"x":3}}')).toEqual({
      mode: "list",
      open: { electrical: true },
    });
  });
});
