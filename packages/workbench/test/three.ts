import type { JsonValue } from "@bidcad/engine-client";
import { type FakeEngine, fakeView3d } from "@bidcad/engine-client/testing";
import { act, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { COMMANDS, command, doc, IDLE, workbenchEngine } from "./engine.ts";
import { DIALOG_TIMEOUT } from "./helpers.ts";

/** A command's answer: a value, a refusal (an `Error`), or a function of its params giving either. */
export type Answer =
  | JsonValue
  | Error
  | ((params: Record<string, unknown>) => JsonValue | Error | Promise<never>);

export const SCENE: JsonValue = {
  count: 3,
  categories: { wall: 2, furniture: 1 },
  cameras: [{ handle: "2F", name: "Living room" }],
  metresPerUnit: 0.001,
  settings: { north: 0, groundLevel: 0, groundMaterial: "Grass", width: 1600, height: 900 },
};

/**
 * A workbench engine with a drawing that has lines in it, whose commands answer from `answers` (by command
 * id). Commands without an answer get the fake's default.
 */
export function threeEngine(answers: Record<string, Answer> = {}): FakeEngine {
  const engine = workbenchEngine({
    commands: [
      ...COMMANDS,
      command("export3d", "Export 3D"),
      command("import3d", "Import 3D"),
      command("model3d.schedule", "Schedules"),
      command("level", "Levels"),
      command("scene.settings", "Scene Settings"),
    ],
  });
  engine.handle("engine.hello", () => ({
    delta: {
      prompt: IDLE,
      running: null,
      docs: [doc(0, "House.dwg", { entities: 40 })],
      activeDoc: 0,
      selection: [],
    },
  }));
  const all: Record<string, Answer> = { "model3d.scene": SCENE, ...answers };
  engine.handle("cmd.execute", ({ id, params }) => {
    if (!Object.hasOwn(all, id)) return undefined;
    const answer = all[id] as Answer;
    const value = typeof answer === "function" ? answer((params ?? {}) as Record<string, unknown>) : answer;
    if (value instanceof Promise) return value;
    if (value instanceof Error) return { error: { code: "badParams", message: value.message, command: id } };
    return { value };
  });
  return engine;
}

/** An answer that never comes: the loading state. */
export const never = (): Promise<never> => new Promise<never>(() => undefined);

export function show3dView(engine: FakeEngine, over: Parameters<typeof fakeView3d>[0] = {}): void {
  act(() => {
    engine.pushDelta({ view3d: fakeView3d({ on: true, objects: 3, ...over }) });
  });
}

/** Opens a palette from the 3D view's tools. */
export async function openFromToolbar(name: string): Promise<HTMLElement> {
  const tools = await screen.findByRole("toolbar", { name: "3D view tools" }, { timeout: DIALOG_TIMEOUT });
  // The viewing modes are radios, and one of them is called "Materials" too.
  const button = [...tools.querySelectorAll("button:not([role=radio])")].find(
    (b) => b.getAttribute("aria-label") === name,
  );
  if (button === undefined) throw new Error(`no 3D tool named ${name}`);
  await userEvent.click(button);
  return screen.findByRole("dialog", {}, { timeout: DIALOG_TIMEOUT });
}

/** The buttons and the words of the cards over the 3D view that something else lies over, or that are out of the window, by their names. */
export function coveredControls(): string[] {
  const over = [...document.querySelectorAll('[data-testid="view3d-overlay"], [aria-label="View mode"]')];
  const words = [...document.querySelectorAll("[data-hints] :is(dt, dd, span)")].flatMap((word) => {
    const box = word.getBoundingClientRect();
    if (box.width === 0 || word.textContent === "") return [];
    const hit = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
    return hit?.closest("[data-hints]") ? [] : [word.textContent ?? ""];
  });
  for (const card of document.querySelectorAll("[data-hints]")) {
    const box = card.getBoundingClientRect();
    for (const x of [box.left + 4, box.right - 4])
      if (!card.contains(document.elementFromPoint(x, box.top + 4))) words.push("a corner of the card");
  }
  const ways = document.querySelector('[aria-label="How to move in 3D"]');
  const buttons = [...over, ways].flatMap((part) =>
    [...(part?.querySelectorAll("button") ?? [])].flatMap((button) => {
      if (!button.checkVisibility({ visibilityProperty: true, opacityProperty: true })) return [];
      const box = button.getBoundingClientRect();
      const hit = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
      const free = button.contains(hit) || (button.disabled && button.parentElement?.contains(hit));
      return free ? [] : [button.getAttribute("aria-label") ?? button.textContent ?? "?"];
    }),
  );
  return [...words, ...buttons];
}
