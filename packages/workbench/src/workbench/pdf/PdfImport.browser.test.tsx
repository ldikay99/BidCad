import { PdfError } from "@bidcad/engine-client";
import type { FakeEngine } from "@bidcad/engine-client/testing";
import type { Cursor } from "@bidcad/protocol";
import { assertNoNativeControls } from "@bidcad/ui-kit/testing";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import "../../../test/styles.ts";
import { COMMANDS, command, doc, workbenchEngine } from "../../../test/engine.ts";
import { DIALOG_TIMEOUT, findDialog, findMenuItem, resetStorage } from "../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../test/render.tsx";
import type { PdfImported } from "./contract.ts";
import { setPdfOpener } from "./opener.ts";
import { type FakeFile, type FakeOpener, fakeOpener, fakeSet } from "./testing.ts";

const REGISTRY = [
  ...COMMANDS,
  command("import", "Import", { menu: ["File", "Import..."], aliases: ["imp"] }),
  command("pdf.import", "Import PDF Sheets", { interactive: false }),
];

const RESULT: PdfImported = {
  message: "Two sheets came in: 214 objects.",
  sheets: [
    {
      sheet: 2,
      name: "A-102 PLAN 2",
      views: [
        {
          title: "Ground floor",
          scale: '1/4" = 1\'-0"',
          ratio: 48,
          sure: "doubtful",
          agree: 1,
          disagree: 2,
          area: [
            [0, 0],
            [500, 300],
          ],
        },
      ],
      area: [
        [0, 0],
        [500, 300],
      ],
      objects: { Line: 100, Text: 7 },
      layers: ["Walls"],
      joined: 3,
      repeated: 1,
      covers: 0,
    },
    {
      sheet: 4,
      name: "A-104 PLAN 4",
      views: [],
      area: [
        [600, -20],
        [1100, 280],
      ],
      objects: { Line: 107 },
      layers: [],
      joined: 0,
      repeated: 0,
      covers: 0,
    },
  ],
  doubts: [
    { sheet: 2, about: "scale", message: "The dimensions say another scale.", handles: ["2A", "2B"] },
    { sheet: 4, about: "picture", message: "A picture could not be read.", handles: [] },
  ],
};

beforeEach(async () => {
  resetStorage();
  await page.viewport(1440, 900);
});

afterEach(() => setPdfOpener(undefined));

function file(name = "house.pdf"): File {
  return new File(["%PDF-1.7"], name, { type: "application/pdf" });
}

function cursor(x: number, y: number): Cursor {
  return { world: { x, y }, snapped: { x, y }, snap: null, tracking: false, wait: false, cycling: false };
}

async function start(pdf: FakeFile): Promise<{ engine: FakeEngine; opener: FakeOpener; input: HTMLElement }> {
  const opener = fakeOpener(pdf);
  setPdfOpener(opener.open);
  const engine = workbenchEngine({ commands: REGISTRY });
  engine.handle("engine.hello", () => ({
    delta: {
      prompt: { text: "Command:", active: null },
      running: null,
      docs: [doc(0, "Site plan.dxf")],
      activeDoc: 0,
      selection: [],
    },
  }));
  engine.handle("cmd.execute", (params) => {
    const { id } = params as { id: string };
    if (id === "pdf.import") return { value: RESULT as never };
    if (id === "pdf.scale") {
      const message = '"A-102 PLAN 2" is 2.0000 times as large now: 107 objects.';
      return { value: { name: "A-102 PLAN 2", factor: 2, objects: 107, message } };
    }
    return {};
  });
  engine.handle("input.pointer", (params) => {
    const { x, y } = params as { x: number; y: number };
    return { delta: { cursor: cursor(Math.round(x), Math.round(y)) } };
  });
  const { input } = await renderWithEngine(engine);
  return { engine, opener, input };
}

/** Picks the file in the chooser that the menu item opened. */
async function choose(chosen: File = file()): Promise<void> {
  const chooser = await waitFor(() => {
    const found = document.querySelector<HTMLInputElement>("input[data-pdf-chooser]");
    expect(found).not.toBeNull();
    return found as HTMLInputElement;
  });
  expect(chooser.accept).toBe(".pdf,application/pdf");
  // A modal window switches pointer events off behind it; the chooser is the browser's own anyway.
  await userEvent.setup({ pointerEventsCheck: 0 }).upload(chooser, chosen);
}

async function openFromMenu(chosen: File = file()): Promise<HTMLElement> {
  await userEvent.click(screen.getByRole("menuitem", { name: "File" }));
  await userEvent.click(await findMenuItem(/^Import PDF/));
  await choose(chosen);
  return findDialog(`Import PDF: ${chosen.name}`);
}

const strip = (dialog: HTMLElement) => within(dialog).getByRole("listbox", { name: "Sheets of the file" });
const options = (dialog: HTMLElement) => within(strip(dialog)).getAllByRole("option");
const option = (dialog: HTMLElement, place: number) => {
  const found = strip(dialog).querySelector<HTMLElement>(`[data-sheet="${place}"]`);
  if (found === null) throw new Error(`sheet ${place} is not in the strip`);
  return found;
};
const markedSheets = (dialog: HTMLElement) =>
  options(dialog)
    .filter((o) => o.getAttribute("aria-selected") === "true")
    .map((o) => Number(o.dataset.sheet));
const button = (dialog: HTMLElement, name: string | RegExp) => within(dialog).getByRole("button", { name });
const commands = (engine: FakeEngine) =>
  paramsOf(engine, "cmd.execute") as Array<{ id: string; params: Record<string, unknown> }>;

/** Waits until the strip has its sheets. */
async function described(dialog: HTMLElement, place = 1): Promise<void> {
  await waitFor(() => expect(option(dialog, place).textContent).toContain(`A-${100 + place}`), {
    timeout: DIALOG_TIMEOUT,
  });
}

describe("Import PDF: choosing", () => {
  it("shows every sheet with nothing marked, its number, page and kind, and large the one in front", async () => {
    await start({
      sheets: fakeSet(4, (n) =>
        n === 2 ? { kind: "picture" } : n === 3 ? { kind: "text" } : n === 4 ? { kind: "empty" } : {},
      ),
    });
    const dialog = await openFromMenu();
    await described(dialog, 4);
    expect(options(dialog).map((o) => o.getAttribute("aria-label"))).toEqual([
      "A-101 PLAN 1, page 1, Drawing",
      "A-102 PLAN 2, page 2, Picture or scan",
      "A-103 PLAN 3, page 3, Mostly notes",
      "A-104 PLAN 4, page 4, Empty",
    ]);
    expect(markedSheets(dialog)).toEqual([]);
    expect(within(dialog).getByRole("heading", { name: "A-101 PLAN 1" })).toBeTruthy();
    expect((button(dialog, "Convert sheets") as HTMLButtonElement).disabled).toBe(true);
    // Too few sheets for a filter.
    expect(within(dialog).queryByRole("searchbox")).toBeNull();
    await waitFor(() => expect(dialog.querySelectorAll("canvas[data-drawn]").length).toBeGreaterThan(4));
    assertNoNativeControls(dialog);
  });

  it("marks the only sheet of a file with one", async () => {
    await start({ sheets: fakeSet(1) });
    const dialog = await openFromMenu();
    await described(dialog);
    expect(markedSheets(dialog)).toEqual([1]);
    expect(button(dialog, "Convert 1 sheet")).toBeTruthy();
  });

  it("works with the keys: arrows, Space, Shift for a range, Home, End, Enter for large and Esc back", async () => {
    await start({ sheets: fakeSet(8) });
    const dialog = await openFromMenu();
    await described(dialog, 8);
    // The strip has the keys as soon as the sheets are there.
    await waitFor(() => expect(document.activeElement).toBe(strip(dialog)));
    await userEvent.keyboard("{ArrowRight}");
    expect(strip(dialog).getAttribute("aria-activedescendant")).toBe(option(dialog, 2).id);
    await userEvent.keyboard(" ");
    expect(markedSheets(dialog)).toEqual([2]);
    await userEvent.keyboard("{Shift>}{ArrowRight}{ArrowRight}{/Shift}");
    expect(markedSheets(dialog)).toEqual([2, 3, 4]);
    await userEvent.keyboard("{End}{ }");
    expect(markedSheets(dialog)).toEqual([2, 3, 4, 8]);
    await userEvent.keyboard("{Home}");
    expect(within(dialog).getByRole("heading", { name: "A-101 PLAN 1" })).toBeTruthy();
    expect(button(dialog, "Convert 4 sheets")).toBeTruthy();

    await userEvent.keyboard("{Enter}");
    expect(within(dialog).queryByRole("listbox")).toBeNull();
    expect(document.activeElement).toBe(within(dialog).getByTestId("sheet-view"));
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(document.activeElement).toBe(strip(dialog)));
    expect(markedSheets(dialog)).toEqual([2, 3, 4, 8]);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("works with the mouse: click, the check, Shift+click, double click, the wheel, and the quick choices", async () => {
    await start({ sheets: fakeSet(12, (n) => (n % 3 === 0 ? { kind: "text" } : {})) });
    const dialog = await openFromMenu();
    await described(dialog, 1);
    await userEvent.click(option(dialog, 2));
    expect(markedSheets(dialog)).toEqual([]);
    const check = option(dialog, 2).querySelector("[data-mark]") as HTMLElement;
    await userEvent.click(check);
    expect(markedSheets(dialog)).toEqual([2]);
    const user = userEvent.setup();
    await user.keyboard("{Shift>}");
    await user.click(option(dialog, 5));
    await user.keyboard("{/Shift}");
    expect(markedSheets(dialog)).toEqual([2, 3, 4, 5]);

    const list = strip(dialog);
    expect(list.scrollLeft).toBe(0);
    fireEvent.wheel(list, { deltaY: 200 });
    expect(list.scrollLeft).toBeGreaterThan(0);

    await userEvent.click(button(dialog, "Unmark all"));
    expect(markedSheets(dialog)).toEqual([]);
    await userEvent.click(button(dialog, "Only the drawings"));
    expect(button(dialog, "Convert 8 sheets")).toBeTruthy();
    await userEvent.click(button(dialog, "Mark all"));
    expect(button(dialog, "Convert 12 sheets")).toBeTruthy();

    list.scrollLeft = 0;
    await userEvent.dblClick(await waitFor(() => option(dialog, 1)));
    expect(within(dialog).queryByRole("listbox")).toBeNull();
    await userEvent.click(button(dialog, "Back to all sheets"));
    expect(strip(dialog)).toBeTruthy();
  });

  it("filters a large set by number or title, and All takes only what is shown", async () => {
    await start({ sheets: fakeSet(30, (n) => (n === 17 ? { title: "ROOF PLAN" } : {})) });
    const dialog = await openFromMenu();
    await described(dialog, 1);
    const search = within(dialog).getByRole("searchbox", { name: "Filter by number or title" });
    await userEvent.type(search, "roof");
    await waitFor(() => expect(options(dialog)).toHaveLength(1));
    await userEvent.click(button(dialog, "Mark all"));
    expect(button(dialog, "Convert 1 sheet")).toBeTruthy();
    await userEvent.clear(search);
    await userEvent.type(search, "zzz");
    expect(within(dialog).getByText("No sheet matches the filter.")).toBeTruthy();
    // Esc clears the filter before it closes the window.
    await userEvent.keyboard("{Escape}");
    expect((search as HTMLInputElement).value).toBe("");
    expect(within(dialog).getByText("1 of 30 marked")).toBeTruthy();
  });

  it("makes only the sheets near the screen and asks only for their pictures", async () => {
    const { opener } = await start({ sheets: fakeSet(400) });
    const dialog = await openFromMenu();
    await described(dialog, 1);
    await waitFor(() => expect(dialog.querySelectorAll("canvas[data-drawn]").length).toBeGreaterThan(3));
    expect(options(dialog).length).toBeLessThan(20);
    const reader = opener.readers[0];
    expect(new Set(reader?.asked.map(([s]) => s)).size).toBeLessThan(20);
    strip(dialog).focus();
    await userEvent.keyboard("{End}");
    await described(dialog, 400);
    expect(options(dialog).length).toBeLessThan(20);
    await waitFor(() => expect(reader?.asked.some(([s]) => s === 400)).toBe(true));
  });

  it("says what is wrong with a sheet that cannot be converted", async () => {
    await start({ sheets: fakeSet(3, (n) => (n === 2 ? { problem: "This sheet is damaged." } : {})) });
    const dialog = await openFromMenu();
    await described(dialog, 3);
    expect(option(dialog, 2).textContent).toContain("Has a problem");
    await userEvent.click(option(dialog, 2));
    expect(within(dialog).getByText("This sheet is damaged.")).toBeTruthy();
  });

  it("zooms the large view and asks for a sharper picture", async () => {
    const { opener } = await start({ sheets: fakeSet(2) });
    const dialog = await openFromMenu();
    await described(dialog, 2);
    const view = within(dialog).getByTestId("sheet-view");
    const sides = () =>
      opener.readers[0]?.asked.filter(([s, side]) => s === 1 && side > 320).map(([, s]) => s);
    await waitFor(() => expect(sides()?.length).toBe(1));
    const first = sides()?.[0] ?? 0;
    view.focus();
    await userEvent.keyboard("++++");
    expect(Number(view.dataset.zoom)).toBeGreaterThan(300);
    await waitFor(() => expect(sides()?.at(-1)).toBeGreaterThan(first));
    await userEvent.keyboard("0");
    expect(view.dataset.zoom).toBe("100");
    // Whole, the arrows go to the next sheet; Space marks it.
    await userEvent.keyboard("{ArrowRight} ");
    expect(markedSheets(dialog)).toEqual([2]);
  });
});

describe("Import PDF: ways in and what can go wrong", () => {
  it("opens a .pdf chosen in Open and one dropped on the drawing, without sending it to the engine", async () => {
    const { engine } = await start({ sheets: fakeSet(2) });
    await userEvent.upload(screen.getByTestId("file-input"), file("set.PDF"));
    let dialog = await findDialog("Import PDF: set.PDF");
    await userEvent.click(button(dialog, "Cancel"));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    const data = new DataTransfer();
    data.items.add(file("dropped.pdf"));
    // A real event: the testing library's own loses the files of a transfer in a browser.
    const drop = new DragEvent("drop", { dataTransfer: data, bubbles: true, cancelable: true });
    act(() => {
      screen.getByTestId("canvas-host").dispatchEvent(drop);
    });
    dialog = await findDialog("Import PDF: dropped.pdf");
    expect(engine.callsOf("doc.open")).toEqual([]);
    expect(commands(engine).map((c) => c.id)).not.toContain("pdf.import");
  });

  it("asks for the file when pdf.import is typed at the command line", async () => {
    const { engine, input } = await start({ sheets: fakeSet(2) });
    await userEvent.type(input, "pdf.import{Enter}");
    await choose();
    await findDialog("Import PDF: house.pdf");
    expect(engine.callsOf("cmd.line")).toEqual([]);
  });

  it("asks a protected file's password in the same window", async () => {
    const { opener, engine } = await start({ sheets: fakeSet(2), password: "open sesame" });
    const dialog = await openFromMenu();
    const field = await within(dialog).findByLabelText("Password");
    await userEvent.type(field, "wrong{Enter}");
    expect(await within(dialog).findByText("That password does not open it.")).toBeTruthy();
    const again = within(dialog).getByLabelText("Password");
    await userEvent.clear(again);
    await userEvent.type(again, "open sesame{Enter}");
    await described(dialog, 2);
    expect(opener.passwords).toEqual([undefined, "wrong", "open sesame"]);
    await userEvent.click(button(dialog, "Mark all"));
    await userEvent.click(button(dialog, "Convert 2 sheets"));
    // The password stays with the reader that was opened with it: the engine gets the converted sheets.
    await waitFor(() => expect(commands(engine).some((c) => c.id === "pdf.import")).toBe(true));
    expect(opener.readers[0]?.conversions[0]).not.toHaveProperty("password");
    expect(commands(engine).find((c) => c.id === "pdf.import")?.params).not.toHaveProperty("password");
  });

  it("says why a file cannot be read and lets another be chosen", async () => {
    await start({ sheets: [], broken: new PdfError("damaged", "The file is too damaged to read.") });
    const dialog = await openFromMenu();
    // The text of the code, not the reader's sentence.
    expect((await within(dialog).findByRole("alert")).textContent).toBe(
      "The PDF file is damaged and cannot be read.",
    );
    setPdfOpener(fakeOpener({ sheets: fakeSet(2) }).open);
    await userEvent.click(button(dialog, "Choose another file"));
    await choose(file("other.pdf"));
    await described(await findDialog("Import PDF: other.pdf"), 2);
  });
});

describe("Import PDF: converting", () => {
  it("converts only the marked sheets, with the options chosen, and shows the drawing there", async () => {
    const { opener, engine } = await start({ sheets: fakeSet(5) });
    const dialog = await openFromMenu();
    await described(dialog, 5);
    await userEvent.click(option(dialog, 4).querySelector("[data-mark]") as HTMLElement);
    await userEvent.click(option(dialog, 2).querySelector("[data-mark]") as HTMLElement);
    await userEvent.click(within(dialog).getByRole("radio", { name: "The same for all views" }));
    const typed = within(dialog).getByRole("textbox", { name: "Scale for all views" });
    await userEvent.type(typed, "about half");
    expect((button(dialog, "Convert 2 sheets") as HTMLButtonElement).disabled).toBe(true);
    await userEvent.clear(typed);
    await userEvent.type(typed, "1:50");
    await userEvent.click(button(dialog, "Convert 2 sheets"));

    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    const reader = opener.readers[0];
    expect(reader?.conversions).toEqual([
      {
        sheets: [2, 4],
        layers: "auto",
        leaveOut: ["titleBlock", "notes", "tables", "legends"],
        separate: true,
        scale: "1:50",
      },
    ]);
    expect(reader?.closed).toBe(true);
    // The converted sheets reach the engine as a file, which one command reads and which is then let go.
    const [mounted] = engine.callsOf("vfs.put");
    const { path } = (mounted?.params ?? {}) as { path?: string };
    expect(new TextDecoder().decode(mounted?.bytes)).toBe("plan:2,4");
    await waitFor(() => expect(paramsOf(engine, "vfs.remove")).toEqual([{ path }]));
    const run = commands(engine).filter((c) => c.id === "pdf.import" || c.id === "zoom");
    expect(run).toEqual([
      {
        id: "pdf.import",
        params: { plan: path, name: "house.pdf" },
      },
      { id: "zoom", params: { mode: "window", p1: [0, -20], p2: [1100, 300] } },
    ]);
  });

  it("shows how far it is and stops when asked, converting nothing", async () => {
    let finish = () => {};
    const hold = new Promise<void>((resolve) => {
      finish = resolve;
    });
    const { opener, engine } = await start({ sheets: fakeSet(3), hold });
    const dialog = await openFromMenu();
    await described(dialog, 3);
    await userEvent.click(button(dialog, "Mark all"));
    await userEvent.click(button(dialog, "Convert 3 sheets"));
    const bar = await within(dialog).findByRole("progressbar");
    expect(bar.getAttribute("aria-valuenow")).toBe("17");
    expect(within(dialog).getByRole("status").textContent).toBe("Converting A-101 (1 of 3)");
    await userEvent.click(button(dialog, "Stop"));
    await waitFor(() => expect(within(dialog).queryByRole("progressbar")).toBeNull());
    finish();
    expect(commands(engine).map((c) => c.id)).not.toContain("pdf.import");
    expect(within(dialog).queryByRole("alert")).toBeNull();
    await userEvent.click(button(dialog, "Cancel"));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(opener.readers[0]?.closed).toBe(true);
  });

  it("keeps the window and the marks when the conversion fails", async () => {
    await start({ sheets: fakeSet(2), refuses: new Error("There is not enough memory for these sheets.") });
    const dialog = await openFromMenu();
    await described(dialog, 2);
    await userEvent.click(button(dialog, "Mark all"));
    await userEvent.click(button(dialog, "Convert 2 sheets"));
    expect((await within(dialog).findByRole("alert")).textContent).toBe(
      "There is not enough memory for these sheets.",
    );
    expect(markedSheets(dialog)).toEqual([1, 2]);
  });

  it("reports what came in, shows each doubt on the drawing and corrects the scale from two points", async () => {
    const { engine } = await start({ sheets: fakeSet(5) });
    const dialog = await openFromMenu();
    await described(dialog, 5);
    await userEvent.click(button(dialog, "Mark all"));
    await userEvent.click(button(dialog, "Convert 5 sheets"));
    const report = await screen.findByRole(
      "region",
      { name: "PDF import report" },
      { timeout: DIALOG_TIMEOUT },
    );
    expect(within(report).getByRole("heading", { name: "PDF imported: 2 things to check" })).toBeTruthy();
    // Said once, in the words of the window: not the engine's sentence again.
    expect(report.textContent).not.toContain("Two sheets came in");
    expect(report.textContent).toContain("107 objects");
    expect(report.textContent).toContain("The scale is doubtful: its dimensions say something else");

    await userEvent.click(within(report).getByRole("button", { name: "The dimensions say another scale." }));
    await waitFor(() =>
      expect(commands(engine).slice(-2)).toEqual([
        { id: "select", params: { handles: ["2A", "2B"] } },
        { id: "zoom", params: { mode: "object", handles: ["2A", "2B"] } },
      ]),
    );
    await userEvent.click(within(report).getByRole("button", { name: "A picture could not be read." }));
    await waitFor(() =>
      expect(commands(engine).at(-1)).toEqual({
        id: "zoom",
        params: { mode: "window", p1: [600, -20], p2: [1100, 280] },
      }),
    );

    await userEvent.click(
      within(report).getByRole("button", { name: "Correct the scale with a known length" }),
    );
    const canvas = screen.getByTestId("canvas-host").querySelector("canvas") as HTMLCanvasElement;
    const press = (x: number, y: number) => {
      const box = canvas.getBoundingClientRect();
      const at = { clientX: box.left + x, clientY: box.top + y, button: 0, isPrimary: true, bubbles: true };
      act(() => {
        canvas.dispatchEvent(new PointerEvent("pointerdown", at));
        canvas.dispatchEvent(new PointerEvent("pointerup", at));
      });
    };
    expect(await screen.findByText("Pick one end of a length you know")).toBeTruthy();
    press(100, 100);
    expect(await screen.findByText("Pick the other end")).toBeTruthy();
    press(300, 100);
    const length = await within(report).findByRole("textbox", { name: "How long is it really?" });
    await userEvent.type(length, "12'-6\"{Enter}");
    await waitFor(() =>
      expect(
        within(report).getByText(/A-102 PLAN 2 is now 200% of the size it was: 107 objects/),
      ).toBeTruthy(),
    );
    expect(commands(engine).at(-1)).toEqual({
      id: "pdf.scale",
      params: {
        points: [
          [100, 100],
          [300, 100],
        ],
        length: "12'-6\"",
      },
    });

    await userEvent.click(within(report).getByRole("button", { name: "Fold the report away" }));
    expect(within(report).queryByText("Two sheets came in: 214 objects.")).toBeNull();
    await userEvent.click(within(report).getByRole("button", { name: "Close the report" }));
    expect(screen.queryByRole("region", { name: "PDF import report" })).toBeNull();
  });

  it("is a full window on a phone, with the options behind a button", async () => {
    await start({ sheets: fakeSet(6) });
    // Narrowed once it is up: a phone has no status bar toggles, which the start waits for.
    await page.viewport(390, 780);
    await userEvent.upload(screen.getByTestId("file-input"), file());
    const dialog = await findDialog("Import PDF: house.pdf");
    await described(dialog, 1);
    expect(within(dialog).queryByRole("radio")).toBeNull();
    await userEvent.click(button(dialog, "Options"));
    expect(within(dialog).getByRole("radio", { name: "The same for all views" })).toBeTruthy();
    expect(dialog.scrollWidth).toBeLessThanOrEqual(390);
    // The window slides in: measured once it has arrived.
    const place = () => button(dialog, "Convert sheets").getBoundingClientRect();
    await waitFor(() => expect(place().bottom).toBeLessThanOrEqual(780));
    const convert = place();
    expect(strip(dialog).getBoundingClientRect().bottom).toBeLessThanOrEqual(convert.top);
  });
});
