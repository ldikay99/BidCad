// Reading the colour new objects get: CECOLOR is always there; CECOLOR_RGB only while a true colour is set, so
// it is asked for only when CECOLOR holds an index colour.
import type { JsonValue } from "@bidcad/engine-client";
import { describe, expect, it } from "vitest";
import type { EngineSession } from "../../../engine/index.ts";
import { readCurrentColor } from "./currentColor.ts";

/** A session whose engine has these variables (any other `getvar` is refused, as the engine does). */
function sessionWith(vars: Record<string, JsonValue>): { session: EngineSession; asked: string[] } {
  const asked: string[] = [];
  const session = {
    runCommand: async (id: string, params: { name?: string }) => {
      const name = String(params.name ?? "").toUpperCase();
      asked.push(name);
      if (id !== "getvar" || vars[name] === undefined) throw new Error(`unknown variable \`${name}\``);
      return { name, value: vars[name] };
    },
  } as unknown as EngineSession;
  return { session, asked };
}

describe("readCurrentColor", () => {
  it("ByLayer and ByBlock never ask for the true colour the engine may not have", async () => {
    const layer = sessionWith({ CECOLOR: 256 });
    expect(await readCurrentColor(layer.session)).toEqual({ kind: "byLayer" });
    expect(layer.asked).toEqual(["CECOLOR"]);
    const block = sessionWith({ CECOLOR: 0 });
    expect(await readCurrentColor(block.session)).toEqual({ kind: "byBlock" });
    expect(block.asked).toEqual(["CECOLOR"]);
  });

  it("an index colour is read, and a true colour beside it wins", async () => {
    expect(await readCurrentColor(sessionWith({ CECOLOR: 1 }).session)).toEqual({ kind: "index", value: 1 });
    const colour = await readCurrentColor(sessionWith({ CECOLOR: 7, CECOLOR_RGB: 0x336699 }).session);
    expect(colour).toEqual({ kind: "rgb", value: "#336699" });
  });

  it("an engine that does not answer leaves ByLayer", async () => {
    expect(await readCurrentColor(sessionWith({}).session)).toEqual({ kind: "byLayer" });
  });
});
