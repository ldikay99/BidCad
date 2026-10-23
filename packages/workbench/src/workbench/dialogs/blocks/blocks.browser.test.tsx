// The block dialogs and the Blocks palette on a fake engine: Insert, the Block Attribute Manager, the Attribute
// editor, and dragging a block from the palette onto the drawing.
import type { FakeEngine } from "@bidcad/engine-client/testing";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../../test/styles.ts";
import {
  BATCH_B_REGISTRY,
  batchWrites,
  clickCanvas,
  closed,
  openFromMenu,
  serveCursor,
} from "../../../../test/batchb.ts";
import { serveCommands } from "../../../../test/dialogs.ts";
import { workbenchEngine } from "../../../../test/engine.ts";
import { resetStorage } from "../../../../test/helpers.ts";
import { renderWithEngine } from "../../../../test/render.tsx";

beforeEach(() => resetStorage());

const BLOCKS = {
  blocks: [
    { name: "Door", entities: 4, base: [0, 0], description: "A door", dynamic: false },
    { name: "Window", entities: 6, base: [0, 0], description: "", dynamic: false },
  ],
};

async function start(
  handlers: Parameters<typeof serveCommands>[1] = {},
  options: { selection?: string[]; configure?: (e: FakeEngine) => void } = {},
) {
  const engine = workbenchEngine({ commands: BATCH_B_REGISTRY });
  serveCommands(engine, { "blocks.list": () => BLOCKS, ...handlers });
  options.configure?.(engine);
  const view = await renderWithEngine(engine);
  if (options.selection !== undefined) engine.pushDelta({ selection: options.selection });
  return { ...view, engine };
}

const ok = (dialog: HTMLElement) => userEvent.click(within(dialog).getByRole("button", { name: "OK" }));

describe("Insert Block", () => {
  it("lists the drawing's blocks and OK sends insert with the typed point, scale, rotation and explode", async () => {
    const { engine } = await start({ insert: () => ({ handle: "60" }) });
    const dialog = await openFromMenu(["Insert", "Block..."], "Insert Block");
    expect(engine.callsOf("cmd.start")).toEqual([]);
    const list = within(dialog).getByRole("listbox", { name: "Blocks" });
    expect(
      within(list)
        .getAllByRole("option")
        .map((o) => o.textContent),
    ).toEqual(["Door", "Window"]);
    await userEvent.click(within(list).getByRole("option", { name: "Window" }));
    expect(within(dialog).getByText(/6 objects/)).toBeTruthy();
    const group = within(dialog).getByRole("group", { name: "Insertion point coordinates" });
    const x = within(group).getByRole("textbox", { name: "X" });
    await userEvent.clear(x);
    await userEvent.type(x, "12.5");
    const y = within(group).getByRole("textbox", { name: "Y" });
    await userEvent.clear(y);
    await userEvent.type(y, "-3");
    const scales = within(dialog).getByRole("group", { name: "Scale" });
    const scaleX = within(scales).getByRole("textbox", { name: "X" });
    await userEvent.clear(scaleX);
    await userEvent.type(scaleX, "2");
    await userEvent.clear(within(dialog).getByRole("textbox", { name: "Angle" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Angle" }), "90");
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Explode" }));
    await ok(dialog);
    await closed();
    expect(batchWrites(engine)).toEqual([
      { id: "insert", params: { name: "Window", at: [12.5, -3], scale: 2, rotation: 90, explode: true } },
    ]);
  });

  it("sends different X and Y scales as a pair", async () => {
    const { engine } = await start({ insert: () => ({ handle: "60" }) });
    const dialog = await openFromMenu(["Insert", "Block..."], "Insert Block");
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Uniform scale" }));
    const scales = within(dialog).getByRole("group", { name: "Scale" });
    const scaleY = within(scales).getAllByRole("textbox")[1] as HTMLElement;
    await userEvent.clear(scaleY);
    await userEvent.type(scaleY, "3");
    await ok(dialog);
    await closed();
    expect(batchWrites(engine)[0]).toEqual({
      id: "insert",
      params: { name: "Door", at: [0, 0], scale: [1, 3], rotation: 0, explode: false },
    });
  });

  it("Pick point hides the dialog, takes the click and fills the point", async () => {
    const { engine } = await start(
      { insert: () => ({ handle: "60" }) },
      { configure: (e) => serveCursor(e, 7.25, 3) },
    );
    const dialog = await openFromMenu(["Insert", "Block..."], "Insert Block");
    await userEvent.click(within(dialog).getByRole("button", { name: "Pick point" }));
    await screen.findByRole("region", { name: "Pick in the drawing" });
    expect(screen.queryByRole("dialog")).toBeNull();
    clickCanvas();
    const back = await screen.findByRole("dialog", { name: "Insert Block" });
    const group = within(back).getByRole("group", { name: "Insertion point coordinates" });
    await waitFor(() =>
      expect(within(group).getByRole("textbox", { name: "X" })).toHaveProperty("value", "7.25"),
    );
    expect(within(group).getByRole("textbox", { name: "Y" })).toHaveProperty("value", "3");
    await ok(back);
    await closed();
    expect(batchWrites(engine)[0]?.params).toMatchObject({ name: "Door", at: [7.25, 3] });
  });

  it("Pick scale and Pick angle take a point and let the engine measure it from the insertion point", async () => {
    const { engine } = await start(
      {
        insert: () => ({ handle: "60" }),
        dist: (p) =>
          (p as { p2: number[] }).p2[0] === 20 ? { distance: 12.5, angle: 30 } : { distance: 2, angle: -45 },
      },
      { configure: (e) => serveCursor(e, 20, 0) },
    );
    const dialog = await openFromMenu(["Insert", "Block..."], "Insert Block");
    const point = within(dialog).getByRole("group", { name: "Insertion point coordinates" });
    await userEvent.clear(within(point).getByRole("textbox", { name: "X" }));
    await userEvent.type(within(point).getByRole("textbox", { name: "X" }), "5");
    await userEvent.click(within(dialog).getByRole("button", { name: "Pick scale" }));
    await screen.findByRole("region", { name: "Pick in the drawing" });
    clickCanvas();
    const back = await screen.findByRole("dialog", { name: "Insert Block" });
    await waitFor(() =>
      expect(
        within(within(back).getByRole("group", { name: "Scale" })).getAllByRole("textbox")[0],
      ).toHaveProperty("value", "12.5"),
    );
    await userEvent.click(within(back).getByRole("button", { name: "Pick angle" }));
    await screen.findByRole("region", { name: "Pick in the drawing" });
    clickCanvas();
    await screen.findByRole("dialog", { name: "Insert Block" });
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Angle" })).toHaveProperty("value", "30"));
    await ok(screen.getByRole("dialog", { name: "Insert Block" }));
    await closed();
    expect(batchWrites(engine).map((c) => c.id)).toEqual(["dist", "dist", "insert"]);
    expect(batchWrites(engine)[0]).toEqual({ id: "dist", params: { p1: [5, 0], p2: [20, 0] } });
    expect(batchWrites(engine)[2]?.params).toEqual({
      name: "Door",
      at: [5, 0],
      scale: 12.5,
      rotation: 30,
      explode: false,
    });
  });

  it("shows the image the engine renders of a block, and a generic icon for the others", async () => {
    const PNG =
      "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    await start({
      "blocks.list": () => ({
        blocks: [
          { name: "Door", entities: 4, preview: PNG },
          { name: "Window", entities: 6 },
        ],
      }),
    });
    const dialog = await openFromMenu(["Insert", "Block..."], "Insert Block");
    const door = within(dialog).getByRole("option", { name: "Door" });
    const window = within(dialog).getByRole("option", { name: "Window" });
    expect(door.querySelector("img")?.getAttribute("src")).toBe(PNG);
    expect(window.querySelector("img")).toBeNull();
    expect(window.querySelector("svg")).not.toBeNull();
  });

  it("with Specify on-screen, OK asks for the point on the drawing and then inserts", async () => {
    const { engine } = await start(
      { insert: () => ({ handle: "60" }) },
      { configure: (e) => serveCursor(e, 4, 9) },
    );
    const dialog = await openFromMenu(["Insert", "Block..."], "Insert Block");
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Specify on-screen" }));
    await ok(dialog);
    await screen.findByRole("region", { name: "Pick in the drawing" });
    clickCanvas();
    await closed();
    expect(batchWrites(engine)).toEqual([
      { id: "insert", params: { name: "Door", at: [4, 9], scale: 1, rotation: 0, explode: false } },
    ]);
  });

  it("cancelling the on-screen pick leaves the dialog open and inserts nothing", async () => {
    const { engine } = await start({ insert: () => ({ handle: "60" }) });
    const dialog = await openFromMenu(["Insert", "Block..."], "Insert Block");
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Specify on-screen" }));
    await ok(dialog);
    await screen.findByRole("region", { name: "Pick in the drawing" });
    await userEvent.keyboard("{Escape}");
    const back = await screen.findByRole("dialog", { name: "Insert Block" });
    expect(within(back).getByRole("alert").textContent).toBe("The insertion was cancelled.");
    expect(batchWrites(engine)).toEqual([]);
  });

  it("says so when the drawing has no blocks, and OK is not offered for nothing", async () => {
    await start({ "blocks.list": () => ({ blocks: [] }) });
    const dialog = await openFromMenu(["Insert", "Block..."], "Insert Block");
    expect(within(dialog).getByText(/has no blocks/)).toBeTruthy();
    expect(within(dialog).getByRole("button", { name: "OK" })).toHaveProperty("disabled", true);
  });

  it("shows the engine's refusal and stays open", async () => {
    await start({ insert: () => ({ refuse: "scale cannot be 0" }) });
    const dialog = await openFromMenu(["Insert", "Block..."], "Insert Block");
    await ok(dialog);
    expect((await screen.findAllByRole("alert"))[0]?.textContent).toBe("scale cannot be 0");
    expect(screen.getByRole("dialog", { name: "Insert Block" })).toBeTruthy();
  });
});

const LISTING = {
  block: "Door",
  references: 2,
  attributes: [
    {
      tag: "NAME",
      prompt: "Name?",
      default: "x",
      invisible: false,
      constant: false,
      height: 0.2,
      layer: "0",
    },
    { tag: "ROOM", prompt: "Room?", default: "", invisible: false, constant: false, height: 0.2, layer: "0" },
  ],
};

describe("Block Attribute Manager", () => {
  const manager = { battman: () => LISTING };

  it("lists the block's attributes and OK sends the edits as battman calls", async () => {
    const { engine } = await start(manager);
    const dialog = await openFromMenu(
      ["Modify", "Object", "Attribute", "Block Attribute Manager..."],
      "Block Attribute Manager",
    );
    const table = within(dialog).getByRole("table", { name: "Attribute definitions" });
    expect(
      within(table)
        .getAllByRole("rowheader")
        .map((r) => r.textContent),
    ).toEqual(["NAME", "ROOM"]);
    expect(within(dialog).getByText("2 references of this block")).toBeTruthy();
    await userEvent.click(within(table).getByRole("button", { name: "ROOM" }));
    const prompt = within(dialog).getByRole("textbox", { name: "Prompt" });
    await userEvent.clear(prompt);
    await userEvent.type(prompt, "Which room?");
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Invisible" }));
    await ok(dialog);
    await closed();
    expect(batchWrites(engine)).toEqual([
      {
        id: "battman",
        params: {
          name: "Door",
          action: "edit",
          tag: "ROOM",
          prompt: "Which room?",
          invisible: true,
          sync: true,
        },
      },
    ]);
  });

  it("removes and reorders definitions, with sync following the checkbox", async () => {
    const { engine } = await start(manager);
    const dialog = await openFromMenu(
      ["Modify", "Object", "Attribute", "Block Attribute Manager..."],
      "Block Attribute Manager",
    );
    await userEvent.click(
      within(dialog).getByRole("checkbox", { name: "Apply changes to the existing references" }),
    );
    const table = within(dialog).getByRole("table", { name: "Attribute definitions" });
    await userEvent.click(within(table).getByRole("button", { name: "ROOM" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Move up" }));
    await ok(dialog);
    await closed();
    expect(batchWrites(engine)).toEqual([
      { id: "battman", params: { name: "Door", action: "order", order: ["ROOM", "NAME"], sync: false } },
    ]);
  });

  it("Sync brings the references in line at once", async () => {
    const { engine } = await start({ ...manager });
    serveCommands(engine, {
      "blocks.list": () => BLOCKS,
      battman: (p) =>
        (p as { action?: string }).action === "sync" ? { block: "Door", references: 2 } : LISTING,
    });
    const dialog = await openFromMenu(
      ["Modify", "Object", "Attribute", "Block Attribute Manager..."],
      "Block Attribute Manager",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Sync" }));
    expect(await within(dialog).findByText(/now match its attribute definitions/)).toBeTruthy();
    expect(batchWrites(engine)).toEqual([{ id: "battman", params: { name: "Door", action: "sync" } }]);
  });

  it("starts on the block of the selected reference", async () => {
    const reference = {
      count: 1,
      objects: [
        {
          handle: "4F",
          type: "Block Reference",
          geometry: { type: "insert", block: "Window", attribs: [{ tag: "A", text: { value: "1" } }] },
        },
      ],
    };
    await start(
      {
        properties: () => reference,
        battman: (p) => ({ block: (p as { name: string }).name, references: 1, attributes: [] }),
      },
      { selection: ["4F"] },
    );
    const dialog = await openFromMenu(
      ["Modify", "Object", "Attribute", "Block Attribute Manager..."],
      "Block Attribute Manager",
    );
    expect(within(dialog).getByRole("combobox", { name: "Block" }).textContent).toBe("Window");
  });
});

describe("Edit Attributes", () => {
  const REFERENCE = {
    count: 1,
    objects: [
      {
        handle: "4F",
        type: "Block Reference",
        geometry: {
          type: "insert",
          block: "Door",
          attribs: [
            {
              tag: "NAME",
              invisible: false,
              constant: false,
              text: { value: "A1", height: 0.2, rotation: 0, widthFactor: 1, oblique: 0, style: "Standard" },
            },
            {
              tag: "FIXED",
              invisible: false,
              constant: true,
              text: { value: "K", height: 0.2, rotation: 0, widthFactor: 1, oblique: 0, style: "Standard" },
            },
          ],
        },
      },
    ],
  };

  it("shows the prompts and values of the selected reference and OK sends attedit for the values that changed", async () => {
    const { engine } = await start(
      { properties: () => REFERENCE, battman: () => LISTING, attedit: () => ({ changed: 1 }) },
      { selection: ["4F"] },
    );
    const dialog = await openFromMenu(["Modify", "Object", "Attribute", "Single..."], "Edit Attributes");
    expect(within(dialog).getByText("Name?")).toBeTruthy();
    expect(within(dialog).getByRole("textbox", { name: "Value of FIXED" })).toHaveProperty("disabled", true);
    const value = within(dialog).getByRole("textbox", { name: "Value of NAME" });
    await userEvent.clear(value);
    await userEvent.type(value, "B2");
    await userEvent.click(within(dialog).getByRole("tab", { name: "Text Options" }));
    expect(within(dialog).getByRole("table", { name: "Text options" })).toBeTruthy();
    await ok(dialog);
    await closed();
    expect(batchWrites(engine)).toEqual([
      { id: "attedit", params: { handle: "4F", values: { NAME: "B2" } } },
    ]);
  });

  it("asks for a block reference when none is selected", async () => {
    await start({ properties: () => ({ count: 0, objects: [] }) });
    const dialog = await openFromMenu(["Modify", "Object", "Attribute", "Single..."], "Edit Attributes");
    expect(within(dialog).getByText("Select a block reference with attributes.")).toBeTruthy();
    expect(within(dialog).getByRole("button", { name: "Select block" })).toBeTruthy();
    expect(within(dialog).getByRole("button", { name: "OK" })).toHaveProperty("disabled", true);
  });
});

describe("Blocks palette", () => {
  it("lists the blocks beside the Layers tab and opens Insert on a double click", async () => {
    const { engine } = await start({ insert: () => ({ handle: "60" }) });
    await userEvent.click(screen.getByRole("tab", { name: "Blocks palette" }));
    const list = await screen.findByRole("listbox", { name: "Blocks of this drawing" });
    await waitFor(() =>
      expect(
        within(list)
          .getAllByRole("option")
          .map((o) => o.getAttribute("data-block")),
      ).toEqual(["Door", "Window"]),
    );
    await userEvent.dblClick(within(list).getByRole("option", { name: /Window/ }));
    const dialog = await screen.findByRole("dialog", { name: "Insert Block" }, { timeout: 15_000 });
    await waitFor(() =>
      expect(within(dialog).getByRole("option", { name: "Window" }).getAttribute("aria-selected")).toBe(
        "true",
      ),
    );
    expect(batchWrites(engine)).toEqual([]);
  });

  it("filters the blocks by name", async () => {
    await start();
    await userEvent.click(screen.getByRole("tab", { name: "Blocks palette" }));
    const list = await screen.findByRole("listbox", { name: "Blocks of this drawing" });
    await waitFor(() => expect(within(list).getAllByRole("option")).toHaveLength(2));
    await userEvent.type(screen.getByRole("textbox", { name: "Filter the blocks" }), "win");
    expect(
      within(list)
        .getAllByRole("option")
        .map((o) => o.getAttribute("data-block")),
    ).toEqual(["Window"]);
  });

  it("inserts a block dragged onto the drawing where the engine says the drop lands", async () => {
    const { engine } = await start(
      { insert: () => ({ handle: "61" }) },
      { configure: (e) => serveCursor(e, 30, 40) },
    );
    await userEvent.click(screen.getByRole("tab", { name: "Blocks palette" }));
    const list = await screen.findByRole("listbox", { name: "Blocks of this drawing" });
    await waitFor(() => expect(within(list).getAllByRole("option")).toHaveLength(2));
    const canvas = document.querySelector("canvas") as HTMLCanvasElement;
    const data = new DataTransfer();
    const drag = (target: Element, type: string, extra: DragEventInit = {}) =>
      target.dispatchEvent(
        new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer: data, ...extra }),
      );
    drag(within(list).getByRole("option", { name: /Door/ }), "dragstart");
    expect(data.getData("application/x-bidcad-block")).toBe("Door");
    // Over the drawing the drop is allowed (the event is cancelled), elsewhere it is not.
    expect(drag(canvas, "dragover")).toBe(false);
    expect(drag(screen.getByRole("banner"), "dragover")).toBe(true);
    drag(canvas, "drop", { clientX: 100, clientY: 80 });
    await waitFor(() =>
      expect(batchWrites(engine)).toEqual([{ id: "insert", params: { name: "Door", at: [30, 40] } }]),
    );
  });
});
