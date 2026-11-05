import { assertNoNativeControls } from "@bidcad/ui-kit/testing";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { page } from "vitest/browser";
import "../../test/styles.ts";
import { doc, workbenchEngine } from "../../test/engine.ts";
import { findDialog, findMenuItem, findSheet, resetStorage } from "../../test/helpers.ts";
import { newCalls, paramsOf, renderWithEngine } from "../../test/render.tsx";
import type { HostBridge, HostDrawing } from "../host/index.ts";
import { LOCAL_CONTEXT } from "../host/index.ts";
import { dxfFileName, fileKind } from "./files.ts";

const DXF = "0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n";

beforeEach(() => {
  resetStorage();
  // The File System Access pickers open native dialogs; these tests cover the fallbacks.
  vi.stubGlobal("showOpenFilePicker", undefined);
  vi.stubGlobal("showSaveFilePicker", undefined);
});
afterEach(async () => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  await page.viewport(1440, 900);
});

function fileInput(): HTMLInputElement {
  return screen.getByTestId("file-input") as HTMLInputElement;
}

/** Captures the downloads (blob links clicked by the workbench). */
function captureDownloads(): Array<{ name: string; href: string }> {
  const downloads: Array<{ name: string; href: string }> = [];
  vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) {
    downloads.push({ name: this.download, href: this.href });
  });
  return downloads;
}

describe("file names", () => {
  it("saves under the title with a .dxf extension", () => {
    expect(dxfFileName("Drawing1.dwg")).toBe("Drawing1.dxf");
    expect(dxfFileName("plan.DXF")).toBe("plan.dxf");
    expect(dxfFileName("site plan")).toBe("site plan.dxf");
    expect(dxfFileName("  ")).toBe("Drawing.dxf");
    expect(fileKind("A.DWG")).toBe("dwg");
    expect(fileKind("a.pdf")).toBeNull();
  });
});

describe("local files", () => {
  it("opens a DXF chosen with the file input (File > Open falls back to it)", async () => {
    const { engine } = await renderWithEngine();
    const click = vi.spyOn(fileInput(), "click");
    await userEvent.click(screen.getByRole("menuitem", { name: "File" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: /^Open…/ }));
    expect(click).toHaveBeenCalled();
    await userEvent.upload(fileInput(), new File([DXF], "plan.dxf"));
    await waitFor(() => expect(paramsOf(engine, "doc.open")).toEqual([{ name: "plan.dxf", restore: false }]));
    expect(engine.callsOf("doc.open")[0]?.bytes?.byteLength).toBe(DXF.length);
  });

  it("explains that DWG needs the server and does not send it to the engine", async () => {
    const { engine } = await renderWithEngine();
    await userEvent.upload(fileInput(), new File(["AC1032"], "plan.dwg"));
    expect(await screen.findByText(/Opening DWG files requires the server/)).toBeTruthy();
    expect(engine.callsOf("doc.open")).toHaveLength(0);
  });

  it("opens files dropped on the canvas", async () => {
    const { engine } = await renderWithEngine();
    const data = new DataTransfer();
    data.items.add(new File([DXF], "dropped.dxf"));
    const drop = new DragEvent("drop", { dataTransfer: data, bubbles: true, cancelable: true });
    act(() => {
      screen.getByTestId("canvas-host").dispatchEvent(drop);
    });
    await waitFor(() =>
      expect(paramsOf(engine, "doc.open")).toEqual([{ name: "dropped.dxf", restore: false }]),
    );
    expect(drop.defaultPrevented).toBe(true);
  });

  it("saves with Save As: chosen name and DXF version, downloaded", async () => {
    const engine = workbenchEngine();
    engine.handle("doc.save", (p) => ({
      value: { name: p.name ?? "x.dxf", mime: "application/dxf", byteLength: 3 },
      bytes: new TextEncoder().encode("DXF").buffer,
    }));
    await renderWithEngine(engine);
    const downloads = captureDownloads();
    await userEvent.click(screen.getByRole("menuitem", { name: "File" }));
    await userEvent.click(await findMenuItem(/^Save$/));
    const dialog = await findDialog("Save Drawing As");
    const name = within(dialog).getByRole("textbox", { name: "File name" });
    expect(name).toHaveProperty("value", "Drawing1.dxf");
    // Typing in the dialog stays in the dialog (the focus model leaves fields alone).
    await userEvent.clear(name);
    await userEvent.type(name, "site");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "DXF version" }));
    await userEvent.click(await screen.findByRole("option", { name: "R2010" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(paramsOf(engine, "doc.save")).toEqual([{ name: "site.dxf", version: "R2010", binary: false }]),
    );
    await waitFor(() => expect(downloads.map((d) => d.name)).toEqual(["site.dxf"]));
    expect(downloads[0]?.href.startsWith("blob:")).toBe(true);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByRole("textbox", { name: "Command line" })).toHaveProperty("value", "");
  });

  it("picks the DXF version from its own list with the keyboard, inside the viewport, with no native control", async () => {
    const engine = workbenchEngine();
    engine.handle("doc.save", (p) => ({
      value: { name: p.name ?? "x.dxf", mime: "application/dxf", byteLength: 3 },
      bytes: new TextEncoder().encode("DXF").buffer,
    }));
    await renderWithEngine(engine);
    captureDownloads();
    await userEvent.click(screen.getByRole("menuitem", { name: "File" }));
    await userEvent.click(await findMenuItem(/^Save$/));
    await findDialog("Save Drawing As");
    await page.viewport(360, 740);
    const sheet = await findSheet("Save Drawing As");
    assertNoNativeControls(sheet);
    const version = within(sheet).getByRole("combobox", { name: "DXF version" });
    version.focus();
    await userEvent.keyboard("{ArrowDown}");
    const list = await screen.findByRole("listbox", {}, { timeout: 5_000 });
    const rect = list.getBoundingClientRect();
    expect(rect.top).toBeGreaterThanOrEqual(0);
    expect(rect.bottom).toBeLessThanOrEqual(740);
    expect(rect.right).toBeLessThanOrEqual(360);
    // Type-ahead picks the entry that starts with what was typed.
    await userEvent.keyboard("R2007{Enter}");
    expect(version.textContent).toContain("R2007");
    assertNoNativeControls(sheet);
  });

  it("downloads what the SAVE command delivers", async () => {
    const { engine } = await renderWithEngine();
    const downloads = captureDownloads();
    act(() => {
      engine.emitDeliver({ name: "Drawing1.dxf", mime: "application/dxf", bytes: new ArrayBuffer(4) });
    });
    await waitFor(() => expect(downloads.map((d) => d.name)).toEqual(["Drawing1.dxf"]));
  });

  it("marks unsaved drawings and asks before closing them", async () => {
    const { engine } = await renderWithEngine();
    act(() => {
      engine.pushDelta({ docs: [doc(0, "A.dxf", { dirty: true }), doc(1, "B.dxf")], activeDoc: 0 });
    });
    const tab = await screen.findByRole("tab", { name: /A\.dxf/ });
    expect(within(tab).getByRole("img", { name: "Unsaved changes" })).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Close B.dxf" }));
    await waitFor(() => expect(paramsOf(engine, "doc.close")).toEqual([{ index: 1 }]));
    await userEvent.click(screen.getByRole("button", { name: "Close A.dxf" }));
    const dialog = await findDialog("Save changes?");
    expect(dialog.textContent).toContain("A.dxf has unsaved changes.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Don't Save" }));
    await waitFor(() => expect(paramsOf(engine, "doc.close")).toEqual([{ index: 1 }, { index: 0 }]));
  });

  it("switches drawings with the file tabs and starts new ones", async () => {
    const { engine } = await renderWithEngine();
    act(() => {
      engine.pushDelta({ docs: [doc(0, "A.dxf"), doc(1, "B.dxf")], activeDoc: 0 });
    });
    await userEvent.click(await screen.findByRole("tab", { name: "B.dxf" }));
    await waitFor(() => expect(paramsOf(engine, "doc.activate")).toEqual([{ index: 1 }]));
    await userEvent.click(screen.getByRole("button", { name: "New drawing" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "File" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "New Drawing (Imperial)" }));
    // New drawings go through the engine's `new` command with the region's locale, never `doc.new`.
    await waitFor(() =>
      expect(newCalls(engine)).toEqual([
        { locale: expect.stringMatching(/^en/) },
        { locale: expect.stringMatching(/^en/), units: "imperial" },
      ]),
    );
    expect(paramsOf(engine, "doc.new")).toEqual([]);
  });
});

describe("host bridge", () => {
  function bridge(drawing: HostDrawing | null) {
    const saved: HostDrawing[] = [];
    const host: HostBridge = {
      getContext: () => Promise.resolve(LOCAL_CONTEXT),
      loadDrawing: vi.fn(() => Promise.resolve(drawing)),
      saveDrawing: vi.fn((d: HostDrawing) => {
        saved.push(d);
        return Promise.resolve({ versionId: "v2" });
      }),
      onDirtyChange: vi.fn(),
      onCommand: vi.fn(),
      onSelectionChange: vi.fn(),
    };
    return { host, saved };
  }

  it("opens the host's drawing on start and saves through the host", async () => {
    const bytes = new TextEncoder().encode(DXF).buffer;
    const { host, saved } = bridge({ bytes, name: "from-host.dxf", format: "dxf" });
    const engine = workbenchEngine();
    engine.handle("doc.save", () => ({ bytes: new ArrayBuffer(5) }));
    await renderWithEngine(engine, { host });
    await waitFor(() =>
      expect(paramsOf(engine, "doc.open")).toEqual([{ name: "from-host.dxf", restore: false }]),
    );
    // Ctrl+S works while the focus is inside the workbench.
    screen.getByRole("textbox", { name: "Command line" }).focus();
    await userEvent.keyboard("{Control>}s{/Control}");
    await waitFor(() =>
      expect(saved.map((d) => [d.name, d.format, d.bytes.byteLength])).toEqual([["Drawing1.dxf", "dxf", 5]]),
    );
    expect(await screen.findByText("Drawing saved.")).toBeTruthy();
  });

  it("tells the host about changes, selections and commands", async () => {
    const { host } = bridge(null);
    const { engine } = await renderWithEngine(workbenchEngine(), { host });
    act(() => {
      engine.pushDelta({
        docs: [doc(0, "Drawing1.dwg", { dirty: true })],
        selection: ["1F"],
        running: "line",
      });
    });
    await waitFor(() => expect(host.onDirtyChange).toHaveBeenLastCalledWith(true));
    expect(host.onSelectionChange).toHaveBeenLastCalledWith(["1F"]);
    expect(host.onCommand).toHaveBeenLastCalledWith("line");
  });
});

describe("recovery", () => {
  it("offers to restore a previous page's unsaved drawing", async () => {
    const engine = workbenchEngine({ previousJournal: true });
    await renderWithEngine(engine);
    const banner = await screen.findByRole("region", { name: "Drawing recovery" });
    expect(banner.textContent).toContain("Recover unsaved drawing?");
    await userEvent.click(within(banner).getByRole("button", { name: "Restore" }));
    await waitFor(() => expect(screen.queryByRole("region", { name: "Drawing recovery" })).toBeNull());
    expect(paramsOf(engine, "journal.replay")).toEqual(["restore"]);
  });

  it("discards it on request", async () => {
    const engine = workbenchEngine({ previousJournal: true });
    await renderWithEngine(engine);
    await userEvent.click(await screen.findByRole("button", { name: "Discard" }));
    await waitFor(() => expect(paramsOf(engine, "journal.replay")).toEqual(["discard"]));
  });
});
