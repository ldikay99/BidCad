import type { CommandInfo, JsonValue } from "@bidcad/engine-client";
import type { FakeEngine } from "@bidcad/engine-client/testing";
import { fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect } from "vitest";
import { SHORTCUTS_STORAGE_KEY } from "../src/workbench/shortcuts/store.ts";
import { DIALOG_REGISTRY, writes } from "./dialogs.ts";
import { command } from "./engine.ts";

/** The registry entries of the commands whose desktop form is a dialog (batch B), with the engine's menu paths. */
export const BATCH_B_REGISTRY: CommandInfo[] = [
  ...DIALOG_REGISTRY,
  command("hatch", "Hatch...", { menu: ["Draw", "Hatch..."], aliases: ["h"] }),
  command("gradient", "Gradient...", { menu: ["Draw", "Gradient..."], aliases: ["gd"] }),
  command("hatchedit", "Hatch Edit", { menu: ["Modify", "Object", "Hatch..."], aliases: ["he"] }),
  command("insert", "Block...", { menu: ["Insert", "Block..."], aliases: ["i"] }),
  command("battman", "Block Attribute Manager...", {
    menu: ["Modify", "Object", "Attribute", "Block Attribute Manager..."],
  }),
  command("attedit", "Single...", { menu: ["Modify", "Object", "Attribute", "Single..."] }),
  command("table", "Table...", { menu: ["Draw", "Table..."], aliases: ["tb"] }),
  command("tablestyle", "Table Style...", { menu: ["Format", "Table Style..."], interactive: false }),
  command("mleaderstyle", "Multileader Style...", {
    menu: ["Format", "Multileader Style..."],
    interactive: false,
  }),
  command("qselect", "Quick Select...", {
    menu: ["Edit", "Quick Select..."],
    aliases: ["qs"],
    interactive: false,
  }),
  command("find", "Find...", { menu: ["Edit", "Find..."], interactive: false }),
  command("aliasedit", "Command Aliases", {
    menu: ["Tools", "Customize", "Edit Command Aliases (PGP)..."],
    interactive: false,
  }),
  command("zoom.object", "Zoom Object", { menu: ["View", "Zoom", "Object"] }),
  command("u", "Undo", { menu: ["Edit", "Undo"], shortcut: "Cmd+Z", interactive: false }),
  command("zoom", "Zoom", { aliases: ["z"] }),
  command("line", "Line", { menu: ["Draw", "Line"], aliases: ["l"] }),
];

/** Commands the dialogs run to show their values: they change nothing. */
const READS = new Set(["blocks.list", "qselect.info", "tablestyle-list"]);

function isRead(id: string, params: unknown): boolean {
  if (READS.has(id)) return true;
  const empty = typeof params === "object" && params !== null && Object.keys(params).length === 0;
  return empty && ["hatch.patterns", "tablestyle", "mleaderstyle", "aliasedit"].includes(id);
}

/** The commands a person's action caused (what the dialogs read to show their values is left out). */
export function batchWrites(engine: FakeEngine): Array<{ id: string; params: unknown }> {
  return writes(engine).filter(
    (c) => !isRead(c.id, c.params) && !(c.id === "battman" && isListing(c.params)),
  );
}

function isListing(params: unknown): boolean {
  const keys = typeof params === "object" && params !== null ? Object.keys(params) : [];
  return keys.length === 1 && keys[0] === "name";
}

/** Forgets the keyboard customizations of earlier tests. */
export function resetShortcuts(): void {
  try {
    localStorage.removeItem(SHORTCUTS_STORAGE_KEY);
  } catch {
    // Storage may be blocked; the tests then start from the defaults anyway.
  }
}

/** Opens a menu path ("Draw", "Hatch...") and returns once its dialog is up and loaded. */
export async function openFromMenu(path: readonly string[], title: string): Promise<HTMLElement> {
  const [menu, ...items] = path;
  if (menu === undefined) throw new Error("empty menu path");
  await userEvent.click(screen.getByRole("menuitem", { name: menu }));
  for (const item of items) {
    const found = await screen.findAllByRole("menuitem", { name: item });
    // A submenu item can share its name with a menu of the bar (Draw, Object…): the one in the open menu.
    await userEvent.click(
      found.find((f) => f.closest('[role="menubar"]') === null) ?? found[0] ?? screen.getByText(item),
    );
  }
  // The first opening of a dialog loads its chunk, which can take a while on a busy machine.
  await screen.findByRole("dialog", { name: title }, { timeout: 15_000 });
  await waitFor(() => expect(screen.queryByText("Loading…")).toBeNull());
  return screen.getByRole("dialog", { name: title });
}

export const closed = () => waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

/**
 * A click on the drawing canvas that is the primary button of a mouse: what the pick bar of a dialog waits
 * for. (The canvas itself is the engine's; the fake engine answers the pointer move.)
 */
export function clickCanvas(x = 100, y = 100): void {
  const canvas = document.querySelector("canvas");
  if (canvas === null) throw new Error("the canvas is not on the page");
  const box = canvas.getBoundingClientRect();
  const init = {
    bubbles: true,
    cancelable: true,
    isPrimary: true,
    button: 0,
    pointerId: 1,
    clientX: box.left + x,
    clientY: box.top + y,
  };
  fireEvent.pointerDown(canvas, init);
  fireEvent.pointerUp(canvas, init);
}

/** Makes the fake engine answer pointer moves with a cursor at drawing point (x, y). */
export function serveCursor(engine: FakeEngine, x: number, y: number): void {
  engine.handle("input.pointer", () => ({
    delta: {
      cursor: {
        world: { x, y },
        snapped: { x, y },
        snap: null,
        tracking: false,
        wait: false,
        cycling: false,
      },
    },
  }));
}

/** The answer of a command, as the `serveCommands` handlers give it. */
export type Answer = JsonValue;
