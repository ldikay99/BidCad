import type { LayerInfo, TablesSummary } from "@bidcad/engine-client";
import type { FakeEngine } from "@bidcad/engine-client/testing";

/** A layer as `query.tables` reports it. */
export function layer(name: string, extra: Partial<LayerInfo> = {}): LayerInfo {
  return {
    name,
    color: { kind: "index", value: 7 },
    linetype: "Continuous",
    lineweight: -3,
    on: true,
    frozen: false,
    locked: false,
    plot: true,
    transparency: 0,
    description: "",
    current: false,
    ...extra,
  };
}

/** The tables of a drawing with these layers (the first one named `current`, or the first, is current). */
export function tablesOf(layers: readonly LayerInfo[], current = layers[0]?.name ?? "0"): TablesSummary {
  return {
    layers: layers.map((l) => ({ ...l, current: l.name === current })),
    linetypes: [
      { name: "ByBlock", description: "" },
      { name: "ByLayer", description: "" },
      { name: "Continuous", description: "Solid line" },
      { name: "Dashed", description: "Dashed" },
    ],
    textStyles: ["Standard"],
    dimStyles: ["Standard"],
    mleaderStyles: ["Standard"],
    tableStyles: ["Standard"],
    mlineStyles: ["STANDARD"],
    blocks: [],
    layouts: [],
    current: { layer: current, linetype: "ByLayer", textStyle: "Standard", dimStyle: "Standard" },
    revisions: { layers: 0, styles: 0, blocks: 0, layouts: 0 },
  };
}

/** The flags of a delta that says the layers changed. */
export const LAYERS_CHANGED = { layers: true, styles: false, blocks: false, layouts: false } as const;

/**
 * Makes the fake engine keep a layer table: `query.tables` answers with it, and `layer.new`,
 * `layer.set`, `layer.current` and `layer.delete` change it the way the engine does (and report it with
 * `tablesChanged`), refusing what the engine refuses. Returns the live table.
 */
export function serveLayers(
  engine: FakeEngine,
  initial: readonly LayerInfo[],
): { layers: LayerInfo[]; current: string } {
  const state = { layers: initial.map((l) => ({ ...l })), current: initial[0]?.name ?? "0" };
  engine.handle("query.tables", () => ({ value: tablesOf(state.layers, state.current) }));
  engine.handle("cmd.execute", ({ id, params }) => {
    const p = (params ?? {}) as Record<string, unknown>;
    const name = typeof p.name === "string" ? p.name : "";
    const refuse = (message: string) => ({
      error: { code: "badParams" as const, message, command: id },
    });
    const find = () => state.layers.find((l) => l.name.toLowerCase() === name.toLowerCase());
    switch (id) {
      case "layer.new":
        if (find() !== undefined) return refuse(`layer \`${name}\` already exists`);
        state.layers.push(layer(name));
        return { value: null, delta: { tablesChanged: LAYERS_CHANGED } };
      case "layer.set": {
        const target = find();
        if (target === undefined) return refuse(`no layer \`${name}\``);
        const { name: _name, newName, ...changes } = p;
        Object.assign(target, changes);
        if (typeof newName === "string") target.name = newName;
        return { value: null, delta: { tablesChanged: LAYERS_CHANGED } };
      }
      case "layer.current":
        // As the engine: the layer table can stay equal, so only the record tells.
        if (find() === undefined) return refuse(`no layer \`${name}\``);
        state.current = find()?.name ?? state.current;
        return {
          value: null,
          delta: { committed: [{ kind: "execute", id, params: p as never, pickfirst: [], snapshot: false }] },
        };
      case "layer.delete":
        if (name === state.current) return refuse("cannot delete layer 0, Defpoints or the current layer");
        state.layers = state.layers.filter((l) => l.name !== name);
        return { value: null, delta: { tablesChanged: LAYERS_CHANGED } };
      default:
        return undefined;
    }
  });
  return {
    get layers() {
      return state.layers;
    },
    get current() {
      return state.current;
    },
  };
}
