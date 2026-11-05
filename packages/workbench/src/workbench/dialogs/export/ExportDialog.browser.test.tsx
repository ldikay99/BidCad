import { ExportError } from "@bidcad/engine-client";
import type { FakeEngine } from "@bidcad/engine-client/testing";
import { assertNoNativeControls } from "@bidcad/ui-kit/testing";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { page } from "vitest/browser";
import "../../../../test/styles.ts";
import { COMMANDS, command, doc, workbenchEngine } from "../../../../test/engine.ts";
import { findDialog, findMenuItem, findSheet, resetStorage } from "../../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../../test/render.tsx";

const REGISTRY = [
  ...COMMANDS,
  command("export", "Export...", { menu: ["File", "Export..."], aliases: ["exp"] }),
  command("exportpdf", "Export to PDF...", { menu: ["File", "Export to PDF..."], interactive: false }),
  command("plot", "Print...", {
    menu: ["File", "Print..."],
    shortcut: "Cmd+P",
    aliases: ["print"],
    interactive: false,
  }),
  command("preview", "Plot Preview", {
    menu: ["File", "Plot Preview"],
    aliases: ["pre"],
    interactive: false,
  }),
];

beforeEach(async () => {
  resetStorage();
  vi.restoreAllMocks();
  await page.viewport(1440, 900);
});

/** Captures the downloads (blob links clicked by the workbench). */
function captureDownloads(): Array<{ name: string; href: string }> {
  const downloads: Array<{ name: string; href: string }> = [];
  vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) {
    downloads.push({ name: this.download, href: this.href });
  });
  return downloads;
}

async function start(): Promise<{ engine: FakeEngine; input: HTMLElement }> {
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
  const { input } = await renderWithEngine(engine);
  return { engine, input };
}

async function openFromMenu(item: RegExp, name: string): Promise<HTMLElement> {
  await userEvent.click(screen.getByRole("menuitem", { name: "File" }));
  await userEvent.click(await findMenuItem(item));
  return await findDialog(name);
}

const historyText = () => screen.getByRole("log", { name: "Command history" }).textContent ?? "";

describe("Export dialog", () => {
  it("opens from File > Export..., exports a PDF of model space and downloads it under the drawing's name", async () => {
    const { engine } = await start();
    const downloads = captureDownloads();
    const dialog = await openFromMenu(/^Export\.\.\./, "Export");
    expect(within(dialog).getByRole("combobox", { name: "Format" }).textContent).toContain("PDF");
    expect((within(dialog).getByRole("textbox", { name: "File name" }) as HTMLInputElement).value).toBe(
      "Site plan.pdf",
    );
    assertNoNativeControls(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Export" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(engine.exports).toEqual([
      { format: "pdf", name: "Site plan.pdf", layout: "Model", area: "extents", scale: "fit" },
    ]);
    expect(downloads.map((d) => d.name)).toEqual(["Site plan.pdf"]);
    expect(historyText()).toContain("Exported Site plan.pdf");
    // Nothing went to the editing engine's commands: the export worker made the file.
    expect((paramsOf(engine, "cmd.execute") as Array<{ id: string }>).map((c) => c.id)).not.toContain(
      "exportpdf",
    );
  });

  it("PNG takes a resolution, DXF a version, and the file name follows the format", async () => {
    const { engine } = await start();
    captureDownloads();
    let dialog = await openFromMenu(/^Export\.\.\./, "Export");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Format" }));
    await userEvent.click(await screen.findByRole("option", { name: "PNG image" }));
    expect((within(dialog).getByRole("textbox", { name: "File name" }) as HTMLInputElement).value).toBe(
      "Site plan.png",
    );
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Resolution" }));
    await userEvent.click(await screen.findByRole("option", { name: "150 dpi" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Export" }));
    await waitFor(() => expect(engine.exports.length).toBe(1));
    expect(engine.exports[0]).toMatchObject({ format: "png", dpi: 150, name: "Site plan.png" });

    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    dialog = await openFromMenu(/^Export\.\.\./, "Export");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Format" }));
    await userEvent.click(await screen.findByRole("option", { name: "DXF drawing" }));
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Version" }));
    await userEvent.click(await screen.findByRole("option", { name: "2007" }));
    await userEvent.click(within(dialog).getByRole("checkbox", { name: /Binary DXF/ }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Export" }));
    await waitFor(() => expect(engine.exports.length).toBe(2));
    expect(engine.exports[1]).toEqual({
      format: "dxf",
      name: "Site plan.dxf",
      version: "R2007",
      binary: true,
    });
  });

  it("refuses an empty file name and a window export without its window", async () => {
    await start();
    const dialog = await openFromMenu(/^Export\.\.\./, "Export");
    const name = within(dialog).getByRole("textbox", { name: "File name" });
    await userEvent.clear(name);
    expect(within(dialog).getByRole("button", { name: "Export" })).toHaveProperty("disabled", true);
    await userEvent.type(name, "plan");
    expect(within(dialog).getByRole("button", { name: "Export" })).toHaveProperty("disabled", false);
    await userEvent.click(within(dialog).getByRole("radio", { name: "Window" }));
    expect(within(dialog).getByRole("button", { name: "Export" })).toHaveProperty("disabled", true);
    expect(within(dialog).getByRole("button", { name: "Pick Window" })).toBeTruthy();
  });

  it("shows the progress with Cancel, and Cancel stops the export", async () => {
    const { engine } = await start();
    captureDownloads();
    let release: (() => void) | undefined;
    engine.handleExport(
      (_options, progress, signal) =>
        new Promise((resolve) => {
          progress({ phase: "rendering", fraction: 0.55 });
          release = () => resolve(undefined);
          signal?.addEventListener("abort", () =>
            resolve(new ExportError("aborted", "The export was cancelled.")),
          );
        }),
    );
    const dialog = await openFromMenu(/^Export\.\.\./, "Export");
    await userEvent.click(within(dialog).getByRole("button", { name: "Export" }));
    const bar = await within(dialog).findByRole("progressbar", { name: "Export progress" });
    await waitFor(() => expect(bar.getAttribute("aria-valuenow")).toBe("55"));
    expect(within(dialog).getByRole("status").textContent).toContain("Making the file");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel Export" }));
    await waitFor(() => expect(historyText()).toContain("The export of Site plan.pdf was cancelled."));
    expect(within(dialog).queryByRole("progressbar")).toBeNull();
    expect(release).toBeDefined();
  });

  it("runs in the background: the dialog closes, the file downloads when it is ready", async () => {
    const { engine } = await start();
    const downloads = captureDownloads();
    let release: (() => void) | undefined;
    engine.handleExport(
      () =>
        new Promise((resolve) => {
          release = () => resolve("%PDF-1.7");
        }),
    );
    const dialog = await openFromMenu(/^Export\.\.\./, "Export");
    await userEvent.click(within(dialog).getByRole("button", { name: "Export" }));
    await userEvent.click(await within(dialog).findByRole("button", { name: "Run in Background" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(downloads).toEqual([]);
    // Opened again while it runs, the dialog shows the same export.
    const again = await openFromMenu(/^Export\.\.\./, "Export");
    expect(within(again).getByRole("progressbar", { name: "Export progress" })).toBeTruthy();
    await userEvent.click(within(again).getByRole("button", { name: "Run in Background" }));
    act(() => release?.());
    await waitFor(() => expect(downloads.map((d) => d.name)).toEqual(["Site plan.pdf"]));
  });

  it("shows why an export failed", async () => {
    const { engine } = await start();
    engine.handleExport(
      () => new ExportError("bad-params", "invalid parameters for `exportpdf`: unknown paper `Z9`"),
    );
    const dialog = await openFromMenu(/^Export\.\.\./, "Export");
    await userEvent.click(within(dialog).getByRole("button", { name: "Export" }));
    expect((await within(dialog).findByRole("alert")).textContent).toContain("unknown paper");
    expect(historyText()).toContain("could not be exported");
  });

  it("Print... opens it as Plot (no DXF), and a layout exports its sheet with its page setup", async () => {
    const { engine } = await start();
    captureDownloads();
    act(() => {
      engine.pushDelta({ docs: [doc(0, "Site plan.dxf", { layout: "Sheet A1" })], activeDoc: 0 });
    });
    const dialog = await openFromMenu(/^Print\.\.\./, "Plot");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Format" }));
    const formats = (await screen.findAllByRole("option")).map((o) => o.textContent);
    expect(formats).toEqual(["PDF document", "PNG image", "SVG drawing"]);
    await userEvent.keyboard("{Escape}");
    expect(within(dialog).getByRole("combobox", { name: "Space" }).textContent).toContain("Sheet A1");
    expect(within(dialog).getByText("A layout exports its whole sheet.")).toBeTruthy();
    await userEvent.click(within(dialog).getByRole("button", { name: "Plot" }));
    await waitFor(() => expect(engine.exports.length).toBe(1));
    expect(engine.exports[0]).toEqual({
      format: "pdf",
      name: "Site plan.pdf",
      layout: "Sheet A1",
      area: "layout",
    });
  });

  it("Plot Preview shows the sheet as a picture", async () => {
    const { engine } = await start();
    const dialog = await openFromMenu(/^Plot Preview/, "Plot");
    const img = (await within(dialog).findByRole("img", { name: "Plot preview" })) as HTMLImageElement;
    expect(img.src.startsWith("blob:")).toBe(true);
    expect(engine.exports[0]).toMatchObject({ format: "png", dpi: 72 });
  });

  it("EXPORT and PLOT typed at Command: open the dialog; with more on the line they go to the engine", async () => {
    const { engine, input } = await start();
    await userEvent.type(input, "exp{Enter}");
    await findDialog("Export");
    expect(historyText()).toContain("Command: EXP");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await userEvent.type(input, "print{Enter}");
    await findDialog("Plot");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(paramsOf(engine, "cmd.line")).toEqual([]);
    await userEvent.type(input, "line{Enter}");
    await waitFor(() => expect(paramsOf(engine, "cmd.line")).toEqual([{ text: "line" }]));
  });

  it("fits a phone screen as a sheet", async () => {
    const { input } = await start();
    await page.viewport(360, 740);
    await userEvent.type(input, "export{Enter}");
    const sheet = await findSheet("Export");
    // The sheet slides in from below: it settles inside the viewport.
    await waitFor(() => {
      const box = sheet.getBoundingClientRect();
      expect(box.left).toBeGreaterThanOrEqual(0);
      expect(box.right).toBeLessThanOrEqual(360);
      expect(box.bottom).toBeLessThanOrEqual(740);
    });
    // Nothing inside is wider than the sheet.
    for (const el of sheet.querySelectorAll<HTMLElement>("button, input, [role=combobox]")) {
      expect(el.getBoundingClientRect().right).toBeLessThanOrEqual(360);
    }
    expect(within(sheet).getByRole("button", { name: "Export" })).toBeTruthy();
    assertNoNativeControls(sheet);
  });
});

describe("delivered files", () => {
  it("a file a command delivered that is not a drawing is downloaded, never saved as the drawing", async () => {
    const { engine } = await start();
    const downloads = captureDownloads();
    act(() => {
      engine.emitDeliver({
        name: "Site plan.pdf",
        mime: "application/octet-stream",
        bytes: new ArrayBuffer(4),
      });
    });
    await waitFor(() => expect(downloads.map((d) => d.name)).toEqual(["Site plan.pdf"]));
  });
});
