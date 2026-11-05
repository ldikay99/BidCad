// The Dimension Style Manager and its editor on a fake engine: the styles come from dimstyle.list, setting
// current and deleting run at once, New and Modify open the editor, which saves with one dimstyle call.
import type { FakeEngine } from "@bidcad/engine-client/testing";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../../test/styles.ts";
import { DIALOG_REGISTRY, serveCommands, writes } from "../../../../test/dialogs.ts";
import { workbenchEngine } from "../../../../test/engine.ts";
import { findDialog, findMenuItem, pickerLoaded, resetStorage } from "../../../../test/helpers.ts";
import { renderWithEngine } from "../../../../test/render.tsx";
import { layer, tablesOf } from "../../../../test/tables.ts";
import { EDITABLE_FIELDS } from "./model.ts";

beforeEach(() => resetStorage());

const STYLE = {
  name: "Standard",
  scale: 1,
  arrowSize: 0.18,
  arrowBlock: "",
  arrowBlock1: "",
  arrowBlock2: "",
  leaderArrowBlock: "",
  textHeight: 0.18,
  textStyle: "Standard",
  textColor: { kind: "byBlock" },
  dimLineColor: { kind: "byBlock" },
  extLineColor: { kind: "byBlock" },
  dimLineweight: -2,
  extLineweight: -2,
  decimals: 4,
  linearUnit: 2,
  fit: 3,
  tolerance: false,
  limits: false,
  tolPlus: 0,
  tolMinus: 0,
};

function serve(engine: FakeEngine, extra: Parameters<typeof serveCommands>[1] = {}) {
  engine.handle("query.tables", () => ({ value: tablesOf([layer("0")]) }));
  serveCommands(engine, {
    "dimstyle.list": (params) => {
      const name = (params as { name?: string } | null)?.name;
      const base = { current: "ISO-25", styles: ["Standard", "ISO-25"] };
      return name === undefined ? base : { ...base, style: { ...STYLE, name } };
    },
    dimstyle: () => ({}),
    "dimstyle.current": () => ({}),
    "dimstyle.delete": () => ({}),
    "dimstyle.rename": () => ({}),
    ...extra,
  });
}

async function start(extra?: Parameters<typeof serveCommands>[1]) {
  const engine = workbenchEngine({ commands: DIALOG_REGISTRY });
  serve(engine, extra);
  const view = await renderWithEngine(engine);
  await userEvent.click(screen.getByRole("menuitem", { name: "Dimension" }));
  await userEvent.click(await findMenuItem(/Dimension Style/));
  await findDialog("Dimension Style Manager");
  await waitFor(() => expect(screen.queryByText("Loading…")).toBeNull());
  return { ...view, engine, manager: screen.getByRole("dialog", { name: "Dimension Style Manager" }) };
}

async function openEditor(title: string): Promise<HTMLElement> {
  await findDialog(title);
  await waitFor(() => expect(screen.queryByText("Loading…")).toBeNull());
  return screen.getByRole("dialog", { name: title });
}

const closed = (name: string) => waitFor(() => expect(screen.queryByRole("dialog", { name })).toBeNull());

describe("Dimension Style Manager", () => {
  it("lists the styles with the current one marked", async () => {
    const { manager } = await start();
    const list = within(manager).getByRole("list", { name: "Dimension styles" });
    expect(
      within(list)
        .getAllByRole("button")
        .map((b) => b.textContent),
    ).toEqual(["Standard", "ISO-25Current"]);
  });

  it("sets the current style and deletes one at once", async () => {
    const { engine, manager } = await start();
    await userEvent.click(within(manager).getByRole("button", { name: "Standard" }));
    await userEvent.click(within(manager).getByRole("button", { name: "Set current" }));
    await waitFor(() => expect(writes(engine)).toHaveLength(1));
    expect(writes(engine)[0]).toEqual({ id: "dimstyle.current", params: { name: "Standard" } });
    // Standard cannot be deleted; the current style (still ISO-25 here) cannot either.
    expect(within(manager).getByRole("button", { name: "Delete" })).toHaveProperty("disabled", true);
  });

  it("modifies a style: only the changed fields are sent, and it does not become current", async () => {
    const { engine, manager } = await start();
    await userEvent.click(within(manager).getByRole("button", { name: /ISO-25/ }));
    await userEvent.click(within(manager).getByRole("button", { name: "Modify…" }));
    const editor = await openEditor("Modify Dimension Style");
    await userEvent.click(within(editor).getByRole("tab", { name: "Text" }));
    const height = within(editor).getByRole("textbox", { name: "Text height" });
    expect((height as HTMLInputElement).value).toBe("0.18");
    await userEvent.clear(height);
    await userEvent.type(height, "0.25");
    await userEvent.click(within(editor).getByRole("tab", { name: "Primary Units" }));
    await userEvent.click(within(editor).getByRole("checkbox", { name: "Leading zeros" }));
    await userEvent.click(within(editor).getByRole("button", { name: "OK" }));
    await closed("Modify Dimension Style");
    expect(writes(engine)).toEqual([
      { id: "dimstyle", params: { name: "ISO-25", current: false, textHeight: 0.25, zeroSuppression: 4 } },
    ]);
  });

  it("a colour of the style is a swatch that opens the colour picker; the choice is sent once on OK", async () => {
    const { engine, manager } = await start();
    await userEvent.click(within(manager).getByRole("button", { name: /ISO-25/ }));
    await userEvent.click(within(manager).getByRole("button", { name: "Modify…" }));
    const editor = await openEditor("Modify Dimension Style");
    await userEvent.click(within(editor).getByRole("tab", { name: "Text" }));
    await userEvent.click(within(editor).getByRole("button", { name: "Text color: ByBlock" }));
    const picker = await pickerLoaded(await screen.findByRole("dialog", { name: "Text color" }));
    // A dimension colour may follow the layer or the block.
    expect(within(picker).getByRole("button", { name: "ByLayer" })).toBeTruthy();
    await userEvent.click(within(picker).getByRole("gridcell", { name: "Index 3, Green" }));
    await waitFor(() =>
      expect(within(editor).getByRole("button", { name: "Text color: Index 3, Green" })).toBeTruthy(),
    );
    expect(writes(engine)).toEqual([]);
    await userEvent.click(within(editor).getByRole("button", { name: "OK" }));
    await closed("Modify Dimension Style");
    expect(writes(engine)).toEqual([
      { id: "dimstyle", params: { name: "ISO-25", current: false, textColor: 3 } },
    ]);
  });

  it("makes a new style from the selected one with every editable field", async () => {
    const { engine, manager } = await start();
    await userEvent.click(within(manager).getByRole("button", { name: "New…" }));
    const editor = await openEditor("New Dimension Style");
    await userEvent.type(within(editor).getByRole("textbox", { name: "New style name" }), "Notes");
    await userEvent.click(within(editor).getByRole("tab", { name: "Symbols and Arrows" }));
    const first = within(editor)
      .getAllByRole("combobox")
      .find((c) => c.textContent === "Closed filled");
    expect(first).toBeTruthy();
    await userEvent.click(first as HTMLElement);
    await userEvent.click(await screen.findByRole("option", { name: "Dot" }));
    await userEvent.click(within(editor).getByRole("button", { name: "OK" }));
    await closed("New Dimension Style");
    const sent = writes(engine);
    expect(sent).toHaveLength(1);
    const params = sent[0]?.params as Record<string, unknown>;
    expect(sent[0]?.id).toBe("dimstyle");
    expect(params).toMatchObject({ name: "Notes", current: false, arrowBlock1: "_DOT", textHeight: 0.18 });
    expect(
      Object.keys(params).every(
        (k) => k === "name" || k === "current" || (EDITABLE_FIELDS as readonly string[]).includes(k),
      ),
    ).toBe(true);
  });

  it("will not save a new style without a name", async () => {
    const { manager } = await start();
    await userEvent.click(within(manager).getByRole("button", { name: "New…" }));
    const editor = await openEditor("New Dimension Style");
    expect(within(editor).getByRole("button", { name: "OK" })).toHaveProperty("disabled", true);
  });

  it("sets tolerances by method", async () => {
    const { engine, manager } = await start();
    await userEvent.click(within(manager).getByRole("button", { name: /ISO-25/ }));
    await userEvent.click(within(manager).getByRole("button", { name: "Modify…" }));
    const editor = await openEditor("Modify Dimension Style");
    await userEvent.click(within(editor).getByRole("tab", { name: "Tolerances" }));
    await userEvent.click(within(editor).getByRole("combobox", { name: "Method" }));
    await userEvent.click(await screen.findByRole("option", { name: "Symmetrical" }));
    const upper = within(editor).getByRole("textbox", { name: "Upper value" });
    await userEvent.clear(upper);
    await userEvent.type(upper, "0.1");
    await userEvent.click(within(editor).getByRole("button", { name: "OK" }));
    await closed("Modify Dimension Style");
    expect(writes(engine)[0]?.params).toEqual({
      name: "ISO-25",
      current: false,
      tolerance: true,
      tolPlus: 0.1,
      tolMinus: 0.1,
    });
  });

  it("shows the engine's refusal in the editor", async () => {
    const { manager } = await start({ dimstyle: () => ({ refuse: "no such style" }) });
    await userEvent.click(within(manager).getByRole("button", { name: /ISO-25/ }));
    await userEvent.click(within(manager).getByRole("button", { name: "Modify…" }));
    const editor = await openEditor("Modify Dimension Style");
    await userEvent.click(within(editor).getByRole("tab", { name: "Text" }));
    const height = within(editor).getByRole("textbox", { name: "Text height" });
    await userEvent.clear(height);
    await userEvent.type(height, "3");
    await userEvent.click(within(editor).getByRole("button", { name: "OK" }));
    expect(await within(editor).findByRole("alert")).toHaveProperty("textContent", "no such style");
  });
});
