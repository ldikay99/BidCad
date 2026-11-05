// Recent files and the Start page on a fake engine. The files are real handles of the browser's private
// file system (the same kind of object the File System Access pickers give), so storing them in
// IndexedDB, opening them again and asking for permission run the code that runs in production.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../../test/styles.ts";
import { IDLE, workbenchEngine } from "../../../test/engine.ts";
import { findDialog, findMenuItem, resetStorage } from "../../../test/helpers.ts";
import { newCalls, paramsOf, renderWithEngine } from "../../../test/render.tsx";
import { LOCAL_CONTEXT } from "../../host/index.ts";

const DXF = "0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n";

/** A real file handle in the private file system, with `content` in it. */
async function privateFile(name: string, content = DXF): Promise<FileSystemFileHandle> {
  const dir = await navigator.storage.getDirectory();
  const handle = await dir.getFileHandle(name, { create: true });
  const writable = await handle.createWritable();
  await writable.write(content);
  await writable.close();
  return handle;
}

beforeEach(async () => {
  resetStorage();
  await new Promise((resolve) => setTimeout(resolve, 0));
});
afterEach(async () => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  // The list is written a moment after a file opens: let the last write land before the next test resets it.
  await new Promise((resolve) => setTimeout(resolve, 150));
});

/** An engine with no drawing open: the Start page shows. */
function emptyEngine() {
  const engine = workbenchEngine();
  engine.handle("engine.hello", () => ({
    delta: { prompt: IDLE, running: null, docs: [], activeDoc: null, selection: [] },
  }));
  return engine;
}

const openedNames = (engine: ReturnType<typeof workbenchEngine>) =>
  paramsOf(engine, "doc.open").map((p) => (p as { name: string }).name);

async function openFileMenu() {
  await userEvent.click(screen.getByRole("menuitem", { name: "File" }));
  await screen.findByRole("menuitem", { name: /^Open…/ });
}

describe("recent files", () => {
  it("remembers a file opened with the picker and opens it again from File > Recent Files", async () => {
    const handle = await privateFile("plan.dxf");
    vi.stubGlobal("showOpenFilePicker", async () => [handle]);
    const { engine } = await renderWithEngine();
    await openFileMenu();
    await userEvent.click(screen.getByRole("menuitem", { name: /^Open…/ }));
    await waitFor(() => expect(openedNames(engine)).toEqual(["plan.dxf"]));

    await openFileMenu();
    await userEvent.click(await screen.findByRole("menuitem", { name: "Recent Files" }));
    const recent = await screen.findByRole("menuitem", { name: "plan.dxf" });
    await userEvent.click(recent);
    // Reopened through the stored handle: no picker, the file's bytes come from the handle.
    await waitFor(() => expect(openedNames(engine)).toEqual(["plan.dxf", "plan.dxf"]));
    expect(engine.callsOf("doc.open")[1]?.bytes?.byteLength).toBe(DXF.length);
  });

  it("keeps the list across page loads, newest first, each file once", async () => {
    const [a, b] = [await privateFile("a.dxf"), await privateFile("b.dxf")];
    vi.stubGlobal("showOpenFilePicker", async () => [a, b, a]);
    const first = await renderWithEngine();
    await openFileMenu();
    await userEvent.click(screen.getByRole("menuitem", { name: /^Open…/ }));
    await waitFor(() => expect(openedNames(first.engine)).toHaveLength(3));
    // The list is written one open after the other: [b, a] is stored after the second open and only the
    // third (a again) makes it [a, b], so wait for the list the three opens end in, not just for its length.
    await waitFor(() => {
      const stored = JSON.parse(localStorage.getItem("bidcad:recent") ?? "{}").entries as { name: string }[];
      expect(stored.map((e) => e.name)).toEqual(["a.dxf", "b.dxf"]);
    });
    first.view.unmount();

    await renderWithEngine();
    await openFileMenu();
    await userEvent.click(await screen.findByRole("menuitem", { name: "Recent Files" }));
    const items = await screen.findAllByRole("menuitem", { name: /\.dxf$/ });
    expect(items.map((i) => i.textContent?.trim())).toEqual(["a.dxf", "b.dxf"]);
  });

  it("says there are none, and Clear Recent Files forgets the list and the stored handles", async () => {
    const handle = await privateFile("plan.dxf");
    vi.stubGlobal("showOpenFilePicker", async () => [handle]);
    const { engine } = await renderWithEngine();
    await openFileMenu();
    await userEvent.click(screen.getByRole("menuitem", { name: /^Open…/ }));
    await waitFor(() => expect(openedNames(engine)).toHaveLength(1));
    await openFileMenu();
    await userEvent.click(await screen.findByRole("menuitem", { name: "Recent Files" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Clear Recent Files" }));
    await waitFor(() =>
      expect(JSON.parse(localStorage.getItem("bidcad:recent") ?? "{}").entries).toEqual([]),
    );
    await openFileMenu();
    await userEvent.click(await screen.findByRole("menuitem", { name: "Recent Files" }));
    expect(await screen.findByRole("menuitem", { name: "No recent files" })).toHaveProperty(
      "dataset.disabled",
      "",
    );
  });

  it("remembers a file opened through the file input by its name (no handle) and asks to pick it again", async () => {
    vi.stubGlobal("showOpenFilePicker", undefined);
    const { engine } = await renderWithEngine();
    await userEvent.upload(screen.getByTestId("file-input"), new File([DXF], "plain.dxf"));
    await waitFor(() => expect(openedNames(engine)).toEqual(["plain.dxf"]));
    await waitFor(() =>
      expect(JSON.parse(localStorage.getItem("bidcad:recent") ?? "{}").entries).toMatchObject([
        { name: "plain.dxf", handle: false },
      ]),
    );
    // Only names and times are stored: never what the file holds.
    expect(localStorage.getItem("bidcad:recent")).not.toContain("SECTION");

    const click = vi.spyOn(screen.getByTestId("file-input") as HTMLInputElement, "click");
    await openFileMenu();
    await userEvent.click(await screen.findByRole("menuitem", { name: "Recent Files" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "plain.dxf" }));
    expect(await screen.findByText(/choose it again to open it/)).toBeTruthy();
    expect(click).toHaveBeenCalled();
    expect(openedNames(engine)).toEqual(["plain.dxf"]);
  });

  it("forgets a file that is no longer there and says so", async () => {
    const handle = await privateFile("gone.dxf");
    vi.stubGlobal("showOpenFilePicker", async () => [handle]);
    const { engine } = await renderWithEngine();
    await openFileMenu();
    await userEvent.click(screen.getByRole("menuitem", { name: /^Open…/ }));
    await waitFor(() => expect(openedNames(engine)).toHaveLength(1));
    await (await navigator.storage.getDirectory()).removeEntry("gone.dxf");
    await openFileMenu();
    await userEvent.click(await screen.findByRole("menuitem", { name: "Recent Files" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "gone.dxf" }));
    expect(await screen.findByText(/no longer there/)).toBeTruthy();
    await waitFor(() =>
      expect(JSON.parse(localStorage.getItem("bidcad:recent") ?? "{}").entries).toEqual([]),
    );
    expect(openedNames(engine)).toEqual(["gone.dxf"]);
  });

  it("remembers a file saved through the save picker", async () => {
    const dir = await navigator.storage.getDirectory();
    vi.stubGlobal("showSaveFilePicker", async (options: { suggestedName: string }) =>
      dir.getFileHandle(options.suggestedName, { create: true }),
    );
    const engine = workbenchEngine();
    engine.handle("doc.save", (p) => ({
      value: { name: p.name ?? "x.dxf", mime: "application/dxf", byteLength: 3 },
      bytes: new TextEncoder().encode("DXF").buffer,
    }));
    await renderWithEngine(engine);
    await userEvent.click(screen.getByRole("menuitem", { name: "File" }));
    await userEvent.click(await findMenuItem(/^Save$/));
    const dialog = await findDialog("Save Drawing As");
    await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(JSON.parse(localStorage.getItem("bidcad:recent") ?? "{}").entries).toMatchObject([
        { name: "Drawing1.dxf", handle: true, savedAt: expect.any(Number) },
      ]),
    );
  });

  it("has no Recent Files submenu in an embedded workbench (the host keeps its own files)", async () => {
    await renderWithEngine(workbenchEngine(), {
      host: {
        getContext: () => Promise.resolve({ ...LOCAL_CONTEXT, permissions: [] }),
        loadDrawing: () => Promise.resolve(null),
        saveDrawing: () => Promise.resolve({ versionId: "1" }),
      },
    });
    await openFileMenu();
    expect(screen.queryByRole("menuitem", { name: "Recent Files" })).toBeNull();
  });
});

describe("Start page", () => {
  it("shows while no drawing is open, with new, open, the recent list and the drop hint", async () => {
    localStorage.setItem(
      "bidcad:recent",
      JSON.stringify({
        version: 1,
        entries: [
          { id: "r1", name: "plan.dxf", openedAt: Date.UTC(2026, 9, 1, 12, 0), savedAt: null, handle: false },
        ],
      }),
    );
    const { engine } = await renderWithEngine(emptyEngine());
    const page = await screen.findByTestId("start-page");
    expect(within(page).getByRole("button", { name: "New Drawing (Metric)" })).toBeTruthy();
    expect(within(page).getByRole("button", { name: "New Drawing (Imperial)" })).toBeTruthy();
    expect(within(page).getByRole("button", { name: "Open…" })).toBeTruthy();
    expect(within(page).getByText("Drag a DXF file here to open it.")).toBeTruthy();
    const list = await within(page).findByRole("button", { name: /plan\.dxf/ });
    expect(list).toBeTruthy();
    await userEvent.click(within(page).getByRole("button", { name: "New Drawing (Imperial)" }));
    await waitFor(() => expect(newCalls(engine)).toEqual([expect.objectContaining({ units: "imperial" })]));
    await userEvent.click(within(page).getByRole("button", { name: "New Drawing (Metric)" }));
    await waitFor(() =>
      expect(newCalls(engine)).toEqual([
        expect.objectContaining({ units: "imperial" }),
        expect.objectContaining({ units: "metric" }),
      ]),
    );
  });

  it("is not shown while a drawing is open", async () => {
    await renderWithEngine();
    expect(screen.queryByTestId("start-page")).toBeNull();
  });

  it("opens a recent file with a click, and a dropped file", async () => {
    const handle = await privateFile("plan.dxf");
    vi.stubGlobal("showOpenFilePicker", async () => [handle]);
    const { engine } = await renderWithEngine(emptyEngine());
    const page = await screen.findByTestId("start-page");
    await userEvent.click(within(page).getByRole("button", { name: "Open…" }));
    await waitFor(() => expect(openedNames(engine)).toEqual(["plan.dxf"]));
    await userEvent.click(await within(page).findByRole("button", { name: /plan\.dxf/ }));
    await waitFor(() => expect(openedNames(engine)).toEqual(["plan.dxf", "plan.dxf"]));

    const data = new DataTransfer();
    data.items.add(new File([DXF], "dropped.dxf"));
    const drop = new DragEvent("drop", { dataTransfer: data, bubbles: true, cancelable: true });
    page.dispatchEvent(drop);
    await waitFor(() => expect(openedNames(engine)).toContain("dropped.dxf"));
    expect(drop.defaultPrevented).toBe(true);
  });

  it("shows no recent list in an embedded workbench", async () => {
    await renderWithEngine(emptyEngine(), {
      host: {
        getContext: () => Promise.resolve({ ...LOCAL_CONTEXT, permissions: [] }),
        loadDrawing: () => Promise.resolve(null),
        saveDrawing: () => Promise.resolve({ versionId: "1" }),
      },
    });
    const page = await screen.findByTestId("start-page");
    expect(within(page).queryByText("Recent Files")).toBeNull();
    expect(within(page).getByRole("button", { name: "Open…" })).toBeTruthy();
  });
});

describe("opening and files launched by the installed app", () => {
  it("opens the files the launch buffer holds once the engine is ready", async () => {
    const { createLaunchBuffer } = await import("../../launch.ts");
    const launch = createLaunchBuffer();
    const handle = await privateFile("launched.dxf");
    launch.push([handle]);
    const engine = workbenchEngine();
    await renderWithEngine(engine, { launch });
    await waitFor(() => expect(openedNames(engine)).toEqual(["launched.dxf"]));
    // Later launches (a second file opened while the app runs) open at once.
    launch.push([await privateFile("second.dxf")]);
    await waitFor(() => expect(openedNames(engine)).toEqual(["launched.dxf", "second.dxf"]));
  });

  it("shows the Offline indicator while the browser is offline", async () => {
    await renderWithEngine();
    expect(screen.queryByTestId("offline-indicator")).toBeNull();
    const online = vi.spyOn(navigator, "onLine", "get").mockReturnValue(false);
    window.dispatchEvent(new Event("offline"));
    const indicator = await screen.findByTestId("offline-indicator");
    expect(indicator.textContent).toBe("Offline");
    online.mockReturnValue(true);
    window.dispatchEvent(new Event("online"));
    await waitFor(() => expect(screen.queryByTestId("offline-indicator")).toBeNull());
  });
});
