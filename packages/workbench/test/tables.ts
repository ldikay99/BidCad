import type { ColorInfo, LayerInfo, TablesSummary } from "@bidcad/engine-client";
import type { FakeEngine } from "@bidcad/engine-client/testing";

/** The engine's colour-index palette for the indexes the fixtures use (`#rrggbb`). */
const ACI_RGB: Readonly<Record<number, string>> = {
  1: "#ff0000",
  2: "#ffff00",
  3: "#00ff00",
  4: "#00ffff",
  5: "#0000ff",
  6: "#ff00ff",
  7: "#ffffff",
  8: "#808080",
  9: "#c0c0c0",
  30: "#ff7f00",
  250: "#333333",
};

/** The colour of a layer resolved to `#rrggbb`, as the engine reports it in `LayerInfo.rgb`. */
export function rgbOf(color: ColorInfo): string {
  switch (color.kind) {
    case "rgb":
      return color.value.toLowerCase();
    case "index":
      return ACI_RGB[color.value] ?? "#ffffff";
    default:
      // A layer's colour is never ByLayer or ByBlock; the engine resolves them to index 7.
      return "#ffffff";
  }
}

/** A layer as `query.tables` reports it (with the resolved colour the engine always sends). */
export function layer(name: string, extra: Partial<LayerInfo> = {}): LayerInfo {
  const color = extra.color ?? { kind: "index" as const, value: 7 };
  return {
    name,
    color,
    rgb: rgbOf(color),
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
      case "layer.apply": {
        // All or nothing, in the engine's order (create, set, delete, current), each entry against what
        // the earlier ones left; a refusal names the entry (`set[1]: no layer …`).
        const staged = state.layers.map((l) => ({ ...l }));
        let current = state.current;
        const entries = (key: string): unknown[] => (Array.isArray(p[key]) ? (p[key] as unknown[]) : []);
        const named = (n: string) => staged.find((l) => l.name.toLowerCase() === n.toLowerCase());
        const props = (e: Record<string, unknown>): Partial<LayerInfo> => {
          const out: Partial<LayerInfo> = {};
          const { color, lineweight, name: _n, newName: _r, ...rest } = e;
          Object.assign(out, rest);
          if (typeof color === "number") out.color = { kind: "index", value: color };
          else if (typeof color === "string") out.color = { kind: "rgb", value: color };
          if (out.color !== undefined) out.rgb = rgbOf(out.color);
          if (typeof lineweight === "number") out.lineweight = Math.round(lineweight * 100);
          else if (lineweight === "Default") out.lineweight = -3;
          return out;
        };
        const create = entries("create") as Record<string, unknown>[];
        for (const [i, e] of create.entries()) {
          const n = String(e.name ?? "");
          if (named(n) !== undefined) return refuse(`create[${i}]: layer \`${n}\` already exists`);
          staged.push(layer(n, props(e)));
        }
        const set = entries("set") as Record<string, unknown>[];
        for (const [i, e] of set.entries()) {
          const target = named(String(e.name ?? ""));
          if (target === undefined) return refuse(`set[${i}]: no layer \`${String(e.name)}\``);
          Object.assign(target, props(e));
          if (typeof e.newName === "string") {
            if (target.name === "0") return refuse(`set[${i}]: cannot rename layer 0 or Defpoints`);
            if (target.name === current) current = e.newName;
            target.name = e.newName;
          }
        }
        const remove = entries("delete") as string[];
        for (const [i, n] of remove.entries()) {
          if (named(n) === undefined) return refuse(`delete[${i}]: no layer \`${n}\``);
          if (n === "0" || n.toLowerCase() === "defpoints" || n === current)
            return refuse(`delete[${i}]: cannot delete layer 0, Defpoints or the current layer`);
          staged.splice(staged.indexOf(named(n) as LayerInfo), 1);
        }
        if (typeof p.current === "string") {
          const target = named(p.current);
          if (target === undefined) return refuse(`current[0]: no layer \`${p.current}\``);
          current = target.name;
        }
        state.layers = staged;
        state.current = current;
        return { value: null, delta: { tablesChanged: LAYERS_CHANGED } };
      }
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
