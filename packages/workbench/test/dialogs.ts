import type { CommandInfo, JsonValue } from "@bidcad/engine-client";
import type { FakeEngine } from "@bidcad/engine-client/testing";
import { command } from "./engine.ts";

/** The registry entries of the commands whose desktop form is a dialog, with the menu paths the engine gives them. */
export const DIALOG_REGISTRY: CommandInfo[] = [
  command("options", "Options...", { menu: ["Tools", "Options..."], interactive: false }),
  command("dsettings", "Drafting Settings...", {
    menu: ["Tools", "Drafting Settings..."],
    interactive: false,
  }),
  command("units", "Units...", { menu: ["Format", "Units..."], interactive: false }),
  command("layer", "Layers", { menu: ["Format", "Layers"], interactive: true }),
  command("linetype", "Linetype...", { menu: ["Format", "Linetype..."], interactive: false }),
  command("style", "Text Style...", { menu: ["Format", "Text Style..."], interactive: false }),
  command("dimstyle.dimension", "Dimension Style...", {
    menu: ["Dimension", "Dimension Style..."],
    interactive: false,
  }),
  command("ddptype", "Point Style...", { menu: ["Format", "Point Style..."], interactive: false }),
  command("color", "Color...", { menu: ["Format", "Color..."], interactive: false }),
  command("lweight", "Lineweight...", { menu: ["Format", "Lineweight..."], interactive: false }),
];

/** What the engine's `options` command reports for a new drawing (its profile variables). */
export const PROFILE: Record<string, JsonValue> = {
  APERTURE: 10,
  AUTOSNAP: 61,
  CROSSINGAREACOLOR: 100,
  CURSORSIZE: 5,
  DYNDIGRIP: 31,
  DYNDIVIS: 1,
  DYNMODE: 1,
  DYNPICOORDS: 0,
  DYNPIFORMAT: 0,
  DYNPROMPT: 1,
  GRIDMAJOR: 5,
  GRIDMODE: 1,
  GRIDUNIT: [0.5, 0.5],
  GRIPOBJLIMIT: 100,
  GRIPS: 1,
  GRIPSIZE: 5,
  LWDISPLAY: 0,
  MAXARRAY: 100000,
  ORTHOMODE: 0,
  OSMODE: 4133,
  OSNAPHATCH: 0,
  PICKADD: 1,
  PICKBOX: 3,
  PICKDRAG: 2,
  PICKFIRST: 1,
  PICKSTYLE: 1,
  POLARADDANG: "",
  POLARANG: 90,
  POLARMODE: 0,
  PREVIEWEFFECT: 2,
  PREVIEWFILTER: 3,
  QPMODE: 0,
  SELECTIONAREA: 1,
  SELECTIONAREAOPACITY: 25,
  SELECTIONEFFECT: 1,
  SELECTIONPREVIEW: 3,
  SNAPMODE: 0,
  SNAPUNIT: [0.5, 0.5],
  WINDOWAREACOLOR: 150,
};

/** System variables of a new metric drawing, by name (`getvar`). */
export const VARS: Record<string, JsonValue> = {
  LUNITS: 2,
  LUPREC: 4,
  AUNITS: 0,
  AUPREC: 0,
  ANGDIR: 0,
  INSUNITS: 4,
  SAVETIME: 10,
  PDMODE: 0,
  PDSIZE: 0,
  LTSCALE: 1,
  CELTSCALE: 1,
  CECOLOR: 256,
  // null without a true colour, as the engine answers.
  CECOLOR_RGB: null,
  CELWEIGHT: -1,
};

export type CommandHandler = (params: JsonValue) => JsonValue | { readonly refuse: string };

/**
 * Makes the fake engine answer the commands in `handlers` (by id) and `getvar` from `VARS`; anything else
 * answers nothing. A handler returns the result, or `{ refuse }` to answer with the engine's refusal.
 */
export function serveCommands(engine: FakeEngine, handlers: Record<string, CommandHandler> = {}): void {
  engine.handle("cmd.execute", ({ id, params }) => {
    if (id === "getvar") {
      const name = String((params as { name?: unknown } | null)?.name ?? "").toUpperCase();
      const value = VARS[name];
      if (value === undefined) {
        return {
          error: { code: "badParams" as const, message: `unknown variable \`${name}\``, command: id },
        };
      }
      return { value: { name, value } };
    }
    const handler = handlers[id];
    if (handler === undefined) return undefined;
    const out = handler(params);
    if (typeof out === "object" && out !== null && !Array.isArray(out) && "refuse" in out) {
      return { error: { code: "badParams" as const, message: String(out.refuse), command: id } };
    }
    return { value: out };
  });
}

/** The commands a person's action caused: the reads the dialogs make to show their values are left out. */
export function writes(engine: FakeEngine): Array<{ id: string; params: unknown }> {
  const reads = new Set([
    ...["getvar", "properties", "style.list", "dimstyle.list", "fonts.list", "help.about"],
    // What the palettes read about the selected objects.
    ...["model3d.get", "model3d.materials", "model3d.scene", "model3d.parts"],
  ]);
  const lists = new Set(["linetype", "fonts", "level"]);
  return engine
    .callsOf("cmd.execute")
    .map((c) => c.params as { id: string; params: unknown })
    .filter((c) => !reads.has(c.id) && !(c.id === "options" && c.params === null))
    .filter((c) => !(lists.has(c.id) && JSON.stringify(c.params) === "{}"));
}
