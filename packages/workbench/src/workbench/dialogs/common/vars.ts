import type { JsonValue } from "@bidcad/engine-client";
import type { EngineSession } from "../../../engine/index.ts";
import { asObject } from "./json.ts";

/**
 * One system variable by name (`getvar`), or `undefined` when the engine does not know it or the drawing
 * does not carry it. Reading changes nothing and leaves no record in the command journal.
 */
export async function readVar(session: EngineSession, name: string): Promise<JsonValue | undefined> {
  try {
    return asObject(await session.read("getvar", { name })).value;
  } catch {
    return undefined;
  }
}

/** Several system variables at once, by name. */
export async function readVars(
  session: EngineSession,
  names: readonly string[],
): Promise<Record<string, JsonValue | undefined>> {
  // Asked together: one after the other, each would wait for a whole picture of the 3D view.
  return Object.fromEntries(
    await Promise.all(names.map(async (n) => [n, await readVar(session, n)] as const)),
  );
}
