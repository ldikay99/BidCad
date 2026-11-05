// Reading the colour new objects get: CECOLOR and CECOLOR_RGB are both always answered by the engine
// (CECOLOR_RGB is null without a true colour), so both are read every time and neither read is refused.
import type { JsonValue } from "@bidcad/engine-client";
import { describe, expect, it } from "vitest";
import type { EngineSession } from "../../../engine/index.ts";
import { readCurrentColor } from "./currentColor.ts";

/** A session whose engine has these variables (any other `getvar` is refused). */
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
  it("reads both variables, as the engine answers them without a true colour", async () => {
    const layer = sessionWith({ CECOLOR: 256, CECOLOR_RGB: null });
    expect(await readCurrentColor(layer.session)).toEqual({ kind: "byLayer" });
    expect(layer.asked).toEqual(["CECOLOR", "CECOLOR_RGB"]);
    expect(await readCurrentColor(sessionWith({ CECOLOR: 0, CECOLOR_RGB: null }).session)).toEqual({
      kind: "byBlock",
    });
    expect(await readCurrentColor(sessionWith({ CECOLOR: 1, CECOLOR_RGB: null }).session)).toEqual({
      kind: "index",
      value: 1,
    });
  });

  it("a true colour beside the nearest index colour wins, black included", async () => {
    const colour = await readCurrentColor(sessionWith({ CECOLOR: 7, CECOLOR_RGB: 0x336699 }).session);
    expect(colour).toEqual({ kind: "rgb", value: "#336699" });
    const black = await readCurrentColor(sessionWith({ CECOLOR: 7, CECOLOR_RGB: 0 }).session);
    expect(black).toEqual({ kind: "rgb", value: "#000000" });
  });

  it("an engine that does not answer leaves ByLayer; out-of-range values are not a true colour", async () => {
    expect(await readCurrentColor(sessionWith({}).session)).toEqual({ kind: "byLayer" });
    expect(await readCurrentColor(sessionWith({ CECOLOR: 3, CECOLOR_RGB: -1 }).session)).toEqual({
      kind: "index",
      value: 3,
    });
    expect(await readCurrentColor(sessionWith({ CECOLOR: 3, CECOLOR_RGB: 0x1000000 }).session)).toEqual({
      kind: "index",
      value: 3,
    });
  });
});
