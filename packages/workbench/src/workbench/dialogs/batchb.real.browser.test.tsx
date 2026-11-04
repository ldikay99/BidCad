// The batch B dialogs against the real engine worker (needs `cargo xtask wasm --dev`): each one opens on what
// the drawing holds, and what OK sends is what the engine then reports.
import { createEngine, type EngineApi, type JsonValue, memoryJournal } from "@bidcad/engine-client";
import { configure, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { resetShortcuts } from "../../../test/batchb.ts";
import { findDialog, resetStorage } from "../../../test/helpers.ts";
import { BidCadWorkbench } from "../../BidCadWorkbench.tsx";

// Every wait here is a round trip through the real engine in a worker; on a loaded shared machine that can take
// several seconds, so waits get the same 15 s allowance as the dialog loading wait instead of the 1 s default.
configure({ asyncUtilTimeout: 15_000 });

beforeEach(() => {
  resetStorage();
  resetShortcuts();
});

async function start(): Promise<EngineApi> {
  const engine = createEngine({ journal: memoryJournal() });
  render(
    <div style={{ height: "800px", display: "flex" }}>
      <BidCadWorkbench locale="en" theme="dark" engine={() => engine} />
    </div>,
  );
  await waitFor(() => expect(screen.getByTestId("canvas-host").dataset.engine).toBe("ready"), {
    timeout: 30_000,
  });
  await waitFor(() => expect(screen.getByRole("tab", { name: /Drawing/ })).toBeTruthy());
  await waitFor(() => expect(screen.getByRole("menuitem", { name: "Draw" })).toBeTruthy());
  return engine;
}

type Json = { [key: string]: JsonValue };

async function run(engine: EngineApi, id: string, params: JsonValue = {}): Promise<Json> {
  const reply = await engine.call("cmd.execute", { id, params });
  const value = reply.value;
  return typeof value === "object" && value !== null && !Array.isArray(value) ? value : {};
}

const strings = (v: JsonValue | undefined): string[] =>
  Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : [];

/** The handles of the objects of one type (`qselect` leaves the selection as it found it for tests that follow). */
async function handlesOf(engine: EngineApi, type: string): Promise<string[]> {
  const answer = await run(engine, "qselect", { type });
  return strings(answer.handles);
}

async function geometryOf(engine: EngineApi, handle: string): Promise<Json> {
  const answer = await run(engine, "properties", { handles: [handle] });
  const first = Array.isArray(answer.objects) ? answer.objects[0] : undefined;
  const object = typeof first === "object" && first !== null && !Array.isArray(first) ? first : {};
  const g = object.geometry;
  return typeof g === "object" && g !== null && !Array.isArray(g) ? g : {};
}

const entities = () => Number(screen.getByTestId("canvas-host").dataset.entities);

async function openDialog(path: readonly string[], title: string): Promise<HTMLElement> {
  const [menu, ...items] = path;
  if (menu === undefined) throw new Error("empty menu path");
  await userEvent.click(screen.getByRole("menuitem", { name: menu }));
  for (const item of items) {
    const found = await screen.findAllByRole("menuitem", { name: item });
    await userEvent.click(
      found.find((f) => f.closest('[role="menubar"]') === null) ?? found[0] ?? screen.getByText(item),
    );
  }
  await findDialog(title);
  await waitFor(() => expect(screen.queryByText("Loading…")).toBeNull(), { timeout: 15_000 });
  return screen.getByRole("dialog", { name: title });
}

const closed = () => waitFor(() => expect(screen.queryByRole("dialog")).toBeNull(), { timeout: 15_000 });
const ok = (dialog: HTMLElement) => userEvent.click(within(dialog).getByRole("button", { name: "OK" }));

/** A primary-button press on the canvas at a drawing point, using the view the overlays publish. */
async function clickWorld(x: number, y: number): Promise<void> {
  const overlays = screen.getByTestId("canvas-overlays");
  await waitFor(() => expect(overlays.dataset.view).toMatch(/,/));
  const [cx = 0, cy = 0, pixel = 1, width = 0, height = 0] = (overlays.dataset.view ?? "")
    .split(",")
    .map(Number);
  const canvas = document.querySelector("canvas");
  if (canvas === null) throw new Error("the canvas is not on the page");
  const box = canvas.getBoundingClientRect();
  const init = {
    bubbles: true,
    cancelable: true,
    isPrimary: true,
    button: 0,
    pointerId: 1,
    clientX: box.left + width / 2 + (x - cx) / pixel,
    clientY: box.top + height / 2 - (y - cy) / pixel,
  };
  fireEvent.pointerDown(canvas, init);
  fireEvent.pointerUp(canvas, init);
}

async function zoomToDrawing(engine: EngineApi): Promise<void> {
  await engine.call("view.zoomExtents");
  await waitFor(() => expect(screen.getByTestId("canvas-overlays").dataset.view).toMatch(/,/));
}

describe("Draw > Hatch against the real engine", () => {
  it("lists the engine's pattern library and hatches the area picked inside a rectangle with the chosen pattern", async () => {
    const engine = await start();
    await run(engine, "rectang", { p1: [0, 0], p2: [100, 60] });
    await zoomToDrawing(engine);
    await waitFor(() => expect(entities()).toBe(1));
    const dialog = await openDialog(["Draw", "Hatch..."], "Hatch and Gradient");
    const patterns = within(dialog).getByRole("radiogroup", { name: "Hatch patterns" });
    const names = within(patterns)
      .getAllByRole("radio")
      .map((r) => r.getAttribute("aria-label"));
    expect(names).toContain("ANSI31");
    expect(names).toContain("SOLID");
    expect(names.length).toBeGreaterThan(20);
    await userEvent.click(within(patterns).getByRole("radio", { name: "ANSI32" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Pick points" }));
    const bar = await screen.findByRole("region", { name: "Pick in the drawing" });
    await clickWorld(50, 30);
    await waitFor(() => expect(within(bar).getByText("1 point picked")).toBeTruthy(), { timeout: 10_000 });
    await userEvent.click(within(bar).getByRole("button", { name: "Done" }));
    await ok(await findDialog("Hatch and Gradient"));
    await closed();
    await waitFor(() => expect(entities()).toBe(2));
    const [hatch] = await handlesOf(engine, "Hatch");
    expect(hatch).toBeDefined();
    expect(await geometryOf(engine, hatch ?? "")).toMatchObject({
      pattern: "ANSI32",
      scale: 1,
      associative: true,
    });
    // The dialog remembers what was used.
    expect((await run(engine, "getvar", { name: "HPNAME" })).value).toBe("ANSI32");
    engine.terminate();
  });

  it("refuses a point that is not inside a closed boundary and keeps the dialog usable", async () => {
    const engine = await start();
    await run(engine, "rectang", { p1: [0, 0], p2: [100, 60] });
    await zoomToDrawing(engine);
    const dialog = await openDialog(["Draw", "Hatch..."], "Hatch and Gradient");
    await userEvent.click(within(dialog).getByRole("button", { name: "Pick points" }));
    const bar = await screen.findByRole("region", { name: "Pick in the drawing" });
    await clickWorld(-500, -500);
    expect((await within(bar).findByRole("alert", {}, { timeout: 10_000 })).textContent).toMatch(/boundary/i);
    expect(entities()).toBe(1);
    await userEvent.keyboard("{Escape}");
    await userEvent.click(await screen.findByRole("button", { name: "Cancel" }));
    await closed();
    engine.terminate();
  });

  it("makes a gradient from the closed object selected as the boundary", async () => {
    const engine = await start();
    const rect = await run(engine, "rectang", { p1: [0, 0], p2: [100, 60] });
    await zoomToDrawing(engine);
    const dialog = await openDialog(["Draw", "Gradient..."], "Hatch and Gradient");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Cylinder" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Green to cyan" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Select objects" }));
    await screen.findByRole("region", { name: "Pick in the drawing" });
    await engine.call("selection.set", { handles: [String(rect.handle)] });
    await waitFor(() => expect(screen.getByRole("button", { name: "Done" })).toBeTruthy());
    await userEvent.click(screen.getByRole("button", { name: "Done" }));
    await ok(await findDialog("Hatch and Gradient"));
    await closed();
    await waitFor(() => expect(entities()).toBe(2));
    const [hatch] = await handlesOf(engine, "Hatch");
    const g = await geometryOf(engine, hatch ?? "");
    expect(g.gradient).toMatchObject({
      name: "CYLINDER",
      color1: { kind: "index", value: 3 },
      color2: { kind: "index", value: 4 },
    });
    engine.terminate();
  });

  it("Hatch Edit changes the pattern and scale of the selected hatch", async () => {
    const engine = await start();
    await run(engine, "rectang", { p1: [0, 0], p2: [100, 60] });
    await run(engine, "hatch", { points: [[50, 30]], pattern: "ANSI31" });
    const [hatch] = await handlesOf(engine, "Hatch");
    await engine.call("selection.set", { handles: [hatch ?? ""] });
    const dialog = await openDialog(["Modify", "Object", "Hatch..."], "Hatch Edit");
    expect(within(dialog).getByText("1 hatch selected")).toBeTruthy();
    await userEvent.click(within(dialog).getByRole("radio", { name: "BRICK" }));
    const scale = within(dialog).getByRole("textbox", { name: "Scale" });
    await userEvent.clear(scale);
    await userEvent.type(scale, "2");
    await ok(dialog);
    await closed();
    await waitFor(async () =>
      expect(await geometryOf(engine, hatch ?? "")).toMatchObject({ pattern: "BRICK", scale: 2 }),
    );
    engine.terminate();
  });
});

describe("Insert > Block against the real engine", () => {
  it("lists the drawing's blocks and inserts the chosen one at the typed point, scale and rotation", async () => {
    const engine = await start();
    const circle = await run(engine, "circle", { center: [0, 0], radius: 5 });
    await run(engine, "block", {
      name: "Pin",
      base: [0, 0],
      handles: [String(circle.handle)],
      keep: "retain",
      description: "A pin",
    });
    await waitFor(() => expect(entities()).toBe(1));
    const dialog = await openDialog(["Insert", "Block..."], "Insert Block");
    const list = within(dialog).getByRole("listbox", { name: "Blocks" });
    expect(
      within(list)
        .getAllByRole("option")
        .map((o) => o.textContent),
    ).toEqual(["Pin"]);
    expect(within(dialog).getByText(/A pin/)).toBeTruthy();
    const point = within(dialog).getByRole("group", { name: "Insertion point coordinates" });
    await userEvent.clear(within(point).getByRole("textbox", { name: "X" }));
    await userEvent.type(within(point).getByRole("textbox", { name: "X" }), "40");
    await userEvent.clear(within(point).getByRole("textbox", { name: "Y" }));
    await userEvent.type(within(point).getByRole("textbox", { name: "Y" }), "10");
    const scale = within(within(dialog).getByRole("group", { name: "Scale" })).getByRole("textbox", {
      name: "X",
    });
    await userEvent.clear(scale);
    await userEvent.type(scale, "2");
    await userEvent.clear(within(dialog).getByRole("textbox", { name: "Angle" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Angle" }), "90");
    await ok(dialog);
    await closed();
    await waitFor(() => expect(entities()).toBe(2));
    const [insert] = await handlesOf(engine, "Insert");
    const g = await geometryOf(engine, insert ?? "");
    expect(g).toMatchObject({ block: "Pin", insert: { x: 40, y: 10 }, scale: { x: 2, y: 2 } });
    expect(Number(g.rotation)).toBeCloseTo(Math.PI / 2, 6);
    engine.terminate();
  });

  it("puts a block dragged from the Blocks palette where it is dropped on the drawing", async () => {
    const engine = await start();
    const circle = await run(engine, "circle", { center: [0, 0], radius: 5 });
    await run(engine, "block", {
      name: "Pin",
      base: [0, 0],
      handles: [String(circle.handle)],
      keep: "retain",
    });
    await zoomToDrawing(engine);
    await userEvent.click(screen.getByRole("tab", { name: "Blocks palette" }));
    const list = await screen.findByRole("listbox", { name: "Blocks of this drawing" });
    await waitFor(() => expect(within(list).getAllByRole("option")).toHaveLength(1));
    const canvas = document.querySelector("canvas") as HTMLCanvasElement;
    const data = new DataTransfer();
    const drag = (target: Element, type: string, extra: DragEventInit = {}) =>
      target.dispatchEvent(
        new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer: data, ...extra }),
      );
    drag(within(list).getByRole("option", { name: /Pin/ }), "dragstart");
    const box = canvas.getBoundingClientRect();
    drag(canvas, "drop", { clientX: box.left + box.width / 2 + 60, clientY: box.top + box.height / 2 });
    await waitFor(() => expect(entities()).toBe(2), { timeout: 10_000 });
    const [insert] = await handlesOf(engine, "Insert");
    const g = await geometryOf(engine, insert ?? "");
    expect(g.block).toBe("Pin");
    engine.terminate();
  });
});

describe("Edit > Quick Select against the real engine", () => {
  it("selects all the circles", async () => {
    const engine = await start();
    for (const x of [0, 20, 40]) await run(engine, "circle", { center: [x, 0], radius: 5 });
    await run(engine, "line", {
      points: [
        [0, 20],
        [40, 20],
      ],
    });
    await waitFor(() => expect(entities()).toBe(4));
    const dialog = await openDialog(["Edit", "Quick Select..."], "Quick Select");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Object type" }));
    const options = (await screen.findAllByRole("option")).map((o) => o.textContent);
    expect(options).toEqual(["Multiple", "Circle (3)", "Line (1)"]);
    await userEvent.click(screen.getByRole("option", { name: "Circle (3)" }));
    await ok(dialog);
    await closed();
    await waitFor(() => expect(screen.getByText("3 objects selected")).toBeTruthy());
    const selected = (await engine.call("selection.get")).value;
    expect(selected).toHaveLength(3);
    engine.terminate();
  });

  it("selects by a property value and can exclude it", async () => {
    const engine = await start();
    await run(engine, "circle", { center: [0, 0], radius: 5 });
    await run(engine, "circle", { center: [20, 0], radius: 10 });
    await run(engine, "circle", { center: [40, 0], radius: 15 });
    const dialog = await openDialog(["Edit", "Quick Select..."], "Quick Select");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Object type" }));
    await userEvent.click(await screen.findByRole("option", { name: "Circle (3)" }));
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Properties" }));
    await userEvent.click(await screen.findByRole("option", { name: "Radius" }));
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Operator" }));
    await userEvent.click(await screen.findByRole("option", { name: "Greater than" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Value" }), "7");
    await ok(dialog);
    await closed();
    await waitFor(async () => expect((await engine.call("selection.get")).value).toHaveLength(2));
    engine.terminate();
  });
});

describe("Edit > Find against the real engine", () => {
  it("replaces a text in the drawing with Replace All", async () => {
    const engine = await start();
    const text = await run(engine, "text", { at: [0, 0], text: "Main door and back door", height: 2.5 });
    await waitFor(() => expect(entities()).toBe(1));
    const dialog = await openDialog(["Edit", "Find..."], "Find and Replace");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Find what" }), "door");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Replace with" }), "gate");
    await userEvent.click(within(dialog).getByRole("button", { name: "Replace All" }));
    expect(
      await within(dialog).findByText("2 replacements in 1 object", {}, { timeout: 10_000 }),
    ).toBeTruthy();
    expect((await geometryOf(engine, String(text.handle))).value).toBe("Main gate and back gate");
    await userEvent.click(within(dialog).getByRole("button", { name: "Close" }));
    await closed();
    engine.terminate();
  });

  it("finds the matches, selects and zooms to one, and Replace changes only that object", async () => {
    const engine = await start();
    const first = await run(engine, "text", { at: [0, 0], text: "door A", height: 2.5 });
    const second = await run(engine, "text", { at: [0, 50], text: "door B", height: 2.5 });
    const dialog = await openDialog(["Edit", "Find..."], "Find and Replace");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Find what" }), "door");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Replace with" }), "gate");
    await userEvent.click(within(dialog).getByRole("button", { name: "Find" }));
    expect(await within(dialog).findByText("2 matches in 2 objects", {}, { timeout: 10_000 })).toBeTruthy();
    await waitFor(async () => expect((await engine.call("selection.get")).value).toHaveLength(1));
    await userEvent.click(within(dialog).getByRole("button", { name: "Replace" }));
    await within(dialog).findByText("Replaced in Text.", {}, { timeout: 10_000 });
    const values = [
      (await geometryOf(engine, String(first.handle))).value,
      (await geometryOf(engine, String(second.handle))).value,
    ];
    expect(values.filter((v) => typeof v === "string" && v.startsWith("gate"))).toHaveLength(1);
    expect(values.filter((v) => typeof v === "string" && v.startsWith("door"))).toHaveLength(1);
    engine.terminate();
  });
});

describe("Draw > Table and the styles against the real engine", () => {
  it("inserts a table of the chosen columns and data rows", async () => {
    const engine = await start();
    const dialog = await openDialog(["Draw", "Table..."], "Insert Table");
    await userEvent.clear(within(dialog).getByRole("textbox", { name: "Columns" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Columns" }), "3");
    await userEvent.clear(within(dialog).getByRole("textbox", { name: "Data rows" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Data rows" }), "4");
    await ok(dialog);
    await closed();
    await waitFor(() => expect(entities()).toBe(1));
    const [table] = await handlesOf(engine, "Table");
    const g = await geometryOf(engine, table ?? "");
    expect(Array.isArray(g.cells) ? g.cells : []).toHaveLength(4);
    expect(Array.isArray(g.colWidths) ? g.colWidths : []).toHaveLength(3);
    engine.terminate();
  });

  it("Table Style creates a style and makes it current", async () => {
    const engine = await start();
    const dialog = await openDialog(["Format", "Table Style..."], "Table Style");
    await userEvent.click(within(dialog).getByRole("button", { name: "New" }));
    await userEvent.clear(within(dialog).getByRole("textbox", { name: "Style name" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Style name" }), "Schedule");
    await userEvent.clear(within(dialog).getByRole("textbox", { name: "Text height" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Text height" }), "4");
    await userEvent.click(within(dialog).getByRole("button", { name: "Set current" }));
    await ok(dialog);
    await closed();
    const answer = await run(engine, "tablestyle", {});
    expect(answer.current).toBe("Schedule");
    expect(JSON.stringify(answer.styles)).toContain('"textHeight":4');
    engine.terminate();
  });

  it("Multileader Style Manager creates a style", async () => {
    const engine = await start();
    const dialog = await openDialog(["Format", "Multileader Style..."], "Multileader Style Manager");
    await userEvent.click(within(dialog).getByRole("button", { name: "New" }));
    await userEvent.clear(within(dialog).getByRole("textbox", { name: "Style name" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Style name" }), "Callout");
    await userEvent.clear(within(dialog).getByRole("textbox", { name: "Arrow size" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Arrow size" }), "4");
    await ok(dialog);
    await closed();
    const answer = await run(engine, "mleaderstyle", {});
    expect(JSON.stringify(answer.styles)).toMatch(
      /"name":"Callout".*"arrowSize":4|"arrowSize":4.*"name":"Callout"/,
    );
    engine.terminate();
  });
});

describe("attributes against the real engine", () => {
  async function blockWithAttribute(engine: EngineApi): Promise<string> {
    const def = await run(engine, "attdef", {
      tag: "NAME",
      prompt: "Name?",
      default: "x",
      at: [0, 0],
      height: 2,
    });
    await run(engine, "block", { name: "Tag", base: [0, 0], handles: [String(def.handle)], keep: "delete" });
    const placed = await run(engine, "insert", { name: "Tag", at: [10, 10], attribs: { NAME: "A1" } });
    return String(placed.handle);
  }

  it("Block Attribute Manager lists the definitions and OK changes the prompt", async () => {
    const engine = await start();
    await blockWithAttribute(engine);
    const dialog = await openDialog(
      ["Modify", "Object", "Attribute", "Block Attribute Manager..."],
      "Block Attribute Manager",
    );
    const table = within(dialog).getByRole("table", { name: "Attribute definitions" });
    expect(
      within(table)
        .getAllByRole("rowheader")
        .map((r) => r.textContent),
    ).toEqual(["NAME"]);
    await userEvent.click(within(table).getByRole("button", { name: "NAME" }));
    await userEvent.clear(within(dialog).getByRole("textbox", { name: "Prompt" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Prompt" }), "Which name?");
    await ok(dialog);
    await closed();
    const listing = await run(engine, "battman", { name: "Tag" });
    expect(JSON.stringify(listing.attributes)).toContain("Which name?");
    engine.terminate();
  });

  it("the attribute editor changes the value of the selected reference", async () => {
    const engine = await start();
    const insert = await blockWithAttribute(engine);
    await engine.call("selection.set", { handles: [insert] });
    const dialog = await openDialog(["Modify", "Object", "Attribute", "Single..."], "Edit Attributes");
    expect(within(dialog).getByText("Name?")).toBeTruthy();
    const value = within(dialog).getByRole("textbox", { name: "Value of NAME" });
    expect(value).toHaveProperty("value", "A1");
    await userEvent.clear(value);
    await userEvent.type(value, "B2");
    await ok(dialog);
    await closed();
    const g = await geometryOf(engine, insert);
    expect(JSON.stringify(g.attribs)).toContain('"value":"B2"');
    engine.terminate();
  });
});

describe("Tools against the real engine", () => {
  it("Command Aliases adds an alias the engine then holds", async () => {
    const engine = await start();
    const dialog = await openDialog(
      ["Tools", "Customize", "Edit Command Aliases (PGP)..."],
      "Command Aliases",
    );
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Alias" }), "zzq");
    await userEvent.type(within(dialog).getByRole("combobox", { name: "Command" }), "line");
    await userEvent.click(within(dialog).getByRole("button", { name: "Add alias" }));
    await ok(dialog);
    await closed();
    expect((await run(engine, "aliasedit", {})).aliases).toEqual({ zzq: "line" });
    await run(engine, "aliasedit", { clear: true });
    engine.terminate();
  });

  it("Keyboard Shortcuts lists the registry's shortcuts and keeps a new one", async () => {
    const engine = await start();
    const dialog = await openDialog(["Tools", "Keyboard Shortcuts..."], "Keyboard Shortcuts");
    const table = within(dialog).getByRole("table", { name: "Shortcuts" });
    expect(
      within(table)
        .getAllByRole("row")
        .some((r) => (r.textContent ?? "").includes("F8")),
    ).toBe(true);
    await userEvent.type(within(dialog).getByRole("combobox", { name: "Command" }), "Zoom Extents");
    await userEvent.click(within(dialog).getByRole("textbox", { name: "Press the keys" }));
    await userEvent.keyboard("{Alt>}e{/Alt}");
    await userEvent.click(within(dialog).getByRole("button", { name: "Assign" }));
    expect(await within(dialog).findByText("Alt+E now runs Zoom Extents.")).toBeTruthy();
    engine.terminate();
  });

  it("Quick Properties shows the selected circle's radius and edits it", async () => {
    const engine = await start();
    const circle = await run(engine, "circle", { center: [0, 0], radius: 5 });
    await zoomToDrawing(engine);
    await userEvent.click(screen.getByRole("button", { name: "QP" }));
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "QP" }).getAttribute("aria-pressed")).toBe("true"),
    );
    await engine.call("selection.set", { handles: [String(circle.handle)] });
    const panel = await screen.findByTestId("quick-properties", {}, { timeout: 10_000 });
    const radius = await within(panel).findByLabelText("Radius");
    expect(radius).toHaveProperty("value", "5");
    await userEvent.clear(radius);
    await userEvent.type(radius, "8{Enter}");
    await waitFor(async () => expect((await geometryOf(engine, String(circle.handle))).radius).toBe(8));
    engine.terminate();
  });

  it("Drafting Settings changes the dynamic input format the engine reports", async () => {
    const engine = await start();
    const dialog = await openDialog(["Tools", "Drafting Settings..."], "Drafting Settings");
    await userEvent.click(within(dialog).getByRole("tab", { name: "Dynamic Input" }));
    await userEvent.click(within(dialog).getByRole("radio", { name: "Cartesian format" }));
    await userEvent.click(within(dialog).getByRole("radio", { name: "Absolute coordinates" }));
    await userEvent.click(
      within(dialog).getByRole("checkbox", { name: "Show command prompting near the cursor" }),
    );
    await ok(dialog);
    await closed();
    const settings = (await engine.call("settings.get")).value;
    expect(settings.drafting).toMatchObject({ dynpiCartesian: true, dynpiAbsolute: true, dynprompt: false });
    engine.terminate();
  });
});
