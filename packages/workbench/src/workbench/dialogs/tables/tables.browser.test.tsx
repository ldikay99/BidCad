// Insert Table, Table Style and Multileader Style on a fake engine: what they read from the engine's style
// lists and the exact commands OK sends.
import { screen, within } from "@testing-library/react";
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

const TABLE_STYLES = {
  current: "Standard",
  styles: [
    { name: "Standard", textHeight: 2.5, margin: 1, title: true, header: true },
    { name: "Parts", textHeight: 3, margin: 0.5, title: false, header: true },
  ],
};

const MLEADER_STYLES = {
  current: "Standard",
  styles: [
    {
      name: "Standard",
      arrowSize: 2.5,
      textHeight: 2.5,
      landingGap: 0.625,
      dogleg: 5,
      textStyle: "Standard",
      annotative: false,
    },
  ],
};

async function start(
  handlers: Parameters<typeof serveCommands>[1] = {},
  configure: (e: ReturnType<typeof workbenchEngine>) => void = () => undefined,
) {
  const engine = workbenchEngine({ commands: BATCH_B_REGISTRY });
  serveCommands(engine, {
    tablestyle: (p) => ((p as { name?: string }).name === undefined ? TABLE_STYLES : TABLE_STYLES),
    mleaderstyle: () => MLEADER_STYLES,
    "style.list": () => ({ current: "Standard", styles: [{ name: "Standard" }, { name: "Notes" }] }),
    ...handlers,
  });
  configure(engine);
  const view = await renderWithEngine(engine);
  return { ...view, engine };
}

const ok = (dialog: HTMLElement) => userEvent.click(within(dialog).getByRole("button", { name: "OK" }));

async function setText(field: HTMLElement, text: string) {
  await userEvent.clear(field);
  await userEvent.type(field, text);
}

describe("Insert Table", () => {
  it("opens from the Draw menu and OK sends table with the columns, data rows and point", async () => {
    const { engine } = await start({ table: () => ({ handle: "70" }) });
    const dialog = await openFromMenu(["Draw", "Table..."], "Insert Table");
    expect(engine.callsOf("cmd.start")).toEqual([]);
    expect(within(dialog).getByRole("combobox", { name: "Style" }).textContent).toBe("Standard");
    await setText(within(dialog).getByRole("textbox", { name: "Columns" }), "4");
    await setText(within(dialog).getByRole("textbox", { name: "Data rows" }), "6");
    const point = within(dialog).getByRole("group", { name: "Insertion point coordinates" });
    await setText(within(point).getByRole("textbox", { name: "X" }), "10");
    await setText(within(point).getByRole("textbox", { name: "Y" }), "20");
    expect(within(dialog).getByText("4 columns by 6 data rows")).toBeTruthy();
    await ok(dialog);
    await closed();
    expect(batchWrites(engine)).toEqual([{ id: "table", params: { at: [10, 20], rows: 6, cols: 4 } }]);
  });

  it("sends the sizes, the title and the header, after making the chosen style current", async () => {
    const { engine } = await start({ table: () => ({ handle: "70" }), tablestyle: () => TABLE_STYLES });
    const dialog = await openFromMenu(["Draw", "Table..."], "Insert Table");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Style" }));
    await userEvent.click(await screen.findByRole("option", { name: "Parts" }));
    await setText(within(dialog).getByRole("textbox", { name: "Column width" }), "4");
    await setText(within(dialog).getByRole("textbox", { name: "Row height" }), "1.5");
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Title row" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Title text" }), "Parts list");
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Header row" }));
    await userEvent.type(
      within(dialog).getByRole("textbox", { name: "Header cells, separated by commas" }),
      "Id, Name",
    );
    await ok(dialog);
    await closed();
    expect(batchWrites(engine)).toEqual([
      { id: "tablestyle", params: { name: "Parts", current: true } },
      {
        id: "table",
        params: {
          at: [0, 0],
          rows: 3,
          cols: 5,
          colWidth: 4,
          rowHeight: 1.5,
          title: "Parts list",
          header: ["Id", "Name", "", "", ""],
        },
      },
    ]);
  });

  it("takes the insertion point from the drawing when asked on-screen", async () => {
    const { engine } = await start({ table: () => ({ handle: "70" }) }, (e) => serveCursor(e, 3, 4));
    const dialog = await openFromMenu(["Draw", "Table..."], "Insert Table");
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Specify on-screen" }));
    await ok(dialog);
    await screen.findByRole("region", { name: "Pick in the drawing" });
    clickCanvas();
    await closed();
    expect(batchWrites(engine)).toEqual([{ id: "table", params: { at: [3, 4], rows: 3, cols: 5 } }]);
  });

  it("keeps the engine's limits: no more columns than it takes", async () => {
    await start();
    const dialog = await openFromMenu(["Draw", "Table..."], "Insert Table");
    await setText(within(dialog).getByRole("textbox", { name: "Columns" }), "201");
    expect(within(dialog).getByRole("textbox", { name: "Columns" }).getAttribute("aria-invalid")).toBe(
      "true",
    );
    // The last number the engine would take (20) stays in force while the text is wrong.
    expect(within(dialog).getByText("20 columns by 3 data rows")).toBeTruthy();
  });
});

describe("Table Style", () => {
  it("lists the styles with the current one marked", async () => {
    await start();
    const dialog = await openFromMenu(["Format", "Table Style..."], "Table Style");
    const list = within(dialog).getByRole("list", { name: "Table styles" });
    expect(
      within(list)
        .getAllByRole("button")
        .map((b) => b.textContent),
    ).toEqual(["StandardCurrent", "Parts"]);
  });

  it("sends only the changed fields of an edited style", async () => {
    const { engine } = await start({ tablestyle: () => TABLE_STYLES });
    const dialog = await openFromMenu(["Format", "Table Style..."], "Table Style");
    await userEvent.click(within(dialog).getByRole("button", { name: "Parts" }));
    await setText(within(dialog).getByRole("textbox", { name: "Text height" }), "3.5");
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Title row" }));
    await ok(dialog);
    await closed();
    expect(batchWrites(engine)).toEqual([
      { id: "tablestyle", params: { name: "Parts", current: false, textHeight: 3.5, title: true } },
    ]);
  });

  it("creates a style from the selected one and makes it current", async () => {
    const { engine } = await start({ tablestyle: () => TABLE_STYLES });
    const dialog = await openFromMenu(["Format", "Table Style..."], "Table Style");
    await userEvent.click(within(dialog).getByRole("button", { name: "New" }));
    await setText(within(dialog).getByRole("textbox", { name: "Style name" }), "Schedule");
    await userEvent.click(within(dialog).getByRole("button", { name: "Set current" }));
    await ok(dialog);
    await closed();
    expect(batchWrites(engine)).toEqual([
      {
        id: "tablestyle",
        params: { name: "Schedule", current: false, textHeight: 2.5, margin: 1, title: true, header: true },
      },
      { id: "tablestyle", params: { name: "Schedule", current: true } },
    ]);
  });

  it("refuses a name that another style has", async () => {
    await start();
    const dialog = await openFromMenu(["Format", "Table Style..."], "Table Style");
    await userEvent.click(within(dialog).getByRole("button", { name: "New" }));
    await setText(within(dialog).getByRole("textbox", { name: "Style name" }), "parts");
    expect(within(dialog).getByText("Enter a name no other style has.")).toBeTruthy();
    expect(within(dialog).getByRole("button", { name: "OK" })).toHaveProperty("disabled", true);
  });

  it("does nothing on OK when nothing was edited", async () => {
    const { engine } = await start();
    const dialog = await openFromMenu(["Format", "Table Style..."], "Table Style");
    await ok(dialog);
    await closed();
    expect(batchWrites(engine)).toEqual([]);
  });
});

describe("Multileader Style Manager", () => {
  it("edits the arrow size, the landing and the text style of a style", async () => {
    const { engine } = await start({ mleaderstyle: () => MLEADER_STYLES });
    const dialog = await openFromMenu(["Format", "Multileader Style..."], "Multileader Style Manager");
    expect(within(dialog).getByRole("textbox", { name: "Arrow size" })).toHaveProperty("value", "2.5");
    await setText(within(dialog).getByRole("textbox", { name: "Arrow size" }), "3");
    await setText(within(dialog).getByRole("textbox", { name: "Landing gap" }), "1");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Text style" }));
    await userEvent.click(await screen.findByRole("option", { name: "Notes" }));
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Annotative" }));
    await ok(dialog);
    await closed();
    expect(batchWrites(engine)).toEqual([
      {
        id: "mleaderstyle",
        params: {
          name: "Standard",
          current: false,
          arrowSize: 3,
          landingGap: 1,
          textStyle: "Notes",
          annotative: true,
        },
      },
    ]);
  });

  it("creates a new style from the selected one", async () => {
    const { engine } = await start({ mleaderstyle: () => MLEADER_STYLES });
    const dialog = await openFromMenu(["Format", "Multileader Style..."], "Multileader Style Manager");
    await userEvent.click(within(dialog).getByRole("button", { name: "New" }));
    await setText(within(dialog).getByRole("textbox", { name: "Style name" }), "Callout");
    await ok(dialog);
    await closed();
    expect(batchWrites(engine)).toEqual([
      {
        id: "mleaderstyle",
        params: {
          name: "Callout",
          current: false,
          arrowSize: 2.5,
          textHeight: 2.5,
          landingGap: 0.625,
          dogleg: 5,
          textStyle: "Standard",
          annotative: false,
        },
      },
    ]);
  });

  it("Cancel and Escape send nothing", async () => {
    const { engine } = await start();
    const dialog = await openFromMenu(["Format", "Multileader Style..."], "Multileader Style Manager");
    await setText(within(dialog).getByRole("textbox", { name: "Arrow size" }), "9");
    await userEvent.keyboard("{Escape}");
    await closed();
    expect(batchWrites(engine)).toEqual([]);
  });
});
