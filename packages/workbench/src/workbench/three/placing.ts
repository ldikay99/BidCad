import type { JsonValue } from "@bidcad/engine-client";
import type { EngineSession } from "../../engine/index.ts";
import { asArray, asObject, str } from "../dialogs/common/json.ts";

/* Placing a component with the engine's own prompts, so it shows as a ghost and snaps to walls. */

export interface Size {
  width: number;
  depth: number;
  height: number;
}

async function componentHandles(session: EngineSession): Promise<string[]> {
  const answer = asObject(await session.runCommand("model3d.list", { type: "component", limit: 100000 }));
  return asArray(answer.objects).map((o) => str(asObject(o).handle));
}

/** Resolves when no command runs any more. */
function commandEnded(session: EngineSession): Promise<void> {
  if (session.store.getState().running === null) return Promise.resolve();
  return new Promise((resolve) => {
    const stop = session.store.subscribe((s) => {
      if (s.running === null) {
        stop();
        resolve();
      }
    });
  });
}

/** A click of the primary button on the canvas at a CSS pixel. */
export async function clickAt(session: EngineSession, x: number, y: number): Promise<void> {
  const modifiers = { shift: false, ctrl: false, alt: false, meta: false };
  const time = performance.now();
  await session.send("input.pointer", { kind: "move", x, y, button: -1, buttons: 0, modifiers, time });
  await session.send("input.pointer", {
    kind: "down",
    x,
    y,
    button: 0,
    buttons: 1,
    modifiers,
    time: time + 1,
  });
  await session.send("input.pointer", { kind: "up", x, y, button: 0, buttons: 0, modifiers, time: time + 2 });
}

/**
 * Starts the `component` command with the component chosen: the engine then shows it under the pointer
 * and places it where the person clicks (or at `at`, for a drop). A size or an option the person edited
 * is applied to what was placed, as the command's prompts do not ask for them.
 */
export async function placeComponent(
  session: EngineSession,
  id: string,
  size: Size | null,
  options: Readonly<Record<string, number>> = {},
  at?: { x: number; y: number },
): Promise<void> {
  const edited = size !== null || Object.keys(options).length > 0;
  const before = edited ? await componentHandles(session) : [];
  // Both at once, and not after what the palettes are still reading: clicks in the drawing do not wait for
  // that either, and one made right away must find the command with what it places.
  await Promise.all([
    session.call("cmd.start", { name: "component" }),
    session.call("cmd.line", { text: id }),
  ]);
  if (at !== undefined) await clickAt(session, at.x, at.y);
  if (!edited) return;
  await commandEnded(session);
  const placed = (await componentHandles(session)).filter((h) => !before.includes(h));
  if (placed.length === 0) return;
  const sides = size === null ? {} : { w: size.width, d: size.depth, h: size.height };
  const patch: JsonValue = { shape: { params: { ...sides, ...options } } };
  await session.runCommand("model3d.set", { handles: placed, patch });
}
