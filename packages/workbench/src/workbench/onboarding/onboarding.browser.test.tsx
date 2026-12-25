// Onboarding on a fake engine: the samples on the Start page, the first-run offer, the guided tour (each step
// finishes from engine state), resuming from Help > Getting Started, Esc, and the command hints.
import type { TablesSummary } from "@bidcad/engine-client";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../../test/styles.ts";
import { doc, IDLE, workbenchEngine } from "../../../test/engine.ts";
import { findDialog, findMenuItem, resetStorage } from "../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../test/render.tsx";
import { layer, tablesOf } from "../../../test/tables.ts";
import { ONBOARDING_KEY } from "./storage.ts";

const DXF = "0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n";

beforeEach(() => {
  resetStorage();
  localStorage.removeItem(ONBOARDING_KEY);
});
afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  localStorage.removeItem(ONBOARDING_KEY);
});

/** Makes the browser look like a person's (Playwright sets `navigator.webdriver`, which turns the offer off). */
function actLikeAPerson() {
  vi.spyOn(navigator, "webdriver", "get").mockReturnValue(false);
}

function emptyEngine() {
  const engine = workbenchEngine();
  engine.handle("engine.hello", () => ({
    delta: { prompt: IDLE, running: null, docs: [], activeDoc: null, selection: [] },
  }));
  return engine;
}

/** A fetch that serves the sample DXF and leaves every other request alone. */
function stubSamples(status = 200) {
  const original = globalThis.fetch;
  const fetched: string[] = [];
  vi.stubGlobal("fetch", async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = input instanceof Request ? input.url : String(input);
    if (!/samples\/.*\.dxf$/.test(url)) return original(input, init);
    fetched.push(url);
    return new Response(status === 200 ? DXF : "missing", { status });
  });
  return fetched;
}

/** Pushes a delta, as the engine would after a command. */
function push(engine: ReturnType<typeof workbenchEngine>, delta: Parameters<typeof engine.pushDelta>[0]) {
  act(() => {
    engine.pushDelta(delta);
  });
}

const card = () => screen.getByTestId("tour-card");
const stepTitle = () => within(card()).getByRole("heading").textContent;

describe("sample drawings on the Start page", () => {
  it("lists the three samples and fetches nothing until one is opened", async () => {
    const fetched = stubSamples();
    const { engine } = await renderWithEngine(emptyEngine());
    const cards = await screen.findByTestId("sample-cards");
    for (const name of ["Residential building", "Mechanical assembly", "Subdivision site plan"]) {
      expect(within(cards).getByRole("button", { name })).toBeTruthy();
    }
    expect(fetched).toEqual([]);
    expect(engine.callsOf("doc.open")).toHaveLength(0);
  });

  it("opens a sample as a new drawing", async () => {
    const fetched = stubSamples();
    const { engine } = await renderWithEngine(emptyEngine());
    await userEvent.click(await screen.findByRole("button", { name: "Mechanical assembly" }));
    await waitFor(() => expect(paramsOf(engine, "doc.open")).toHaveLength(1));
    expect(paramsOf(engine, "doc.open")[0]).toMatchObject({ name: "Mechanical assembly.dxf" });
    expect(engine.callsOf("doc.open")[0]?.bytes?.byteLength).toBe(DXF.length);
    expect(fetched).toHaveLength(1);
    expect(fetched[0]).toMatch(/samples\/mechanical-assembly\.dxf$/);
    // A sample is not one of the person's files: it never lands in the recent list.
    await new Promise((resolve) => setTimeout(resolve, 200));
    expect(JSON.parse(localStorage.getItem("bidcad:recent") ?? '{"entries":[]}').entries).toEqual([]);
  });

  it("says so when a sample cannot be fetched", async () => {
    stubSamples(404);
    const { engine } = await renderWithEngine(emptyEngine());
    await userEvent.click(await screen.findByRole("button", { name: "Residential building" }));
    expect(await screen.findByText(/could not be opened/i)).toBeTruthy();
    expect(engine.callsOf("doc.open")).toHaveLength(0);
    // The cards come back to life.
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Residential building" })).toHaveProperty("disabled", false),
    );
  });

  it("starts the tour from the Start page on a new drawing", async () => {
    const { engine } = await renderWithEngine(emptyEngine());
    await userEvent.click(await screen.findByRole("button", { name: "Take the tour" }));
    await waitFor(() =>
      expect(engine.callsOf("cmd.execute").some((c) => (c.params as { id?: string }).id === "new")).toBe(
        true,
      ),
    );
    expect(await screen.findByTestId("tour-card")).toBeTruthy();
  });
});

describe("first-run offer", () => {
  it("is shown once to a person, never to an automated browser", async () => {
    const { view } = await renderWithEngine();
    // Playwright drives this browser: no offer.
    await new Promise((resolve) => setTimeout(resolve, 100));
    expect(screen.queryByTestId("tour-offer")).toBeNull();
    view.unmount();

    actLikeAPerson();
    const second = await renderWithEngine();
    const offer = await screen.findByTestId("tour-offer");
    expect(within(offer).getByText("New to BidCad?")).toBeTruthy();
    await userEvent.click(within(offer).getByRole("button", { name: "Not now" }));
    await waitFor(() => expect(screen.queryByTestId("tour-offer")).toBeNull());
    second.view.unmount();

    await renderWithEngine();
    await new Promise((resolve) => setTimeout(resolve, 100));
    expect(screen.queryByTestId("tour-offer")).toBeNull();
    expect(JSON.parse(localStorage.getItem(ONBOARDING_KEY) ?? "{}").offered).toBe(true);
  });

  it("starts the tour from the offer, from the first step", async () => {
    actLikeAPerson();
    await renderWithEngine();
    await userEvent.click(
      within(await screen.findByTestId("tour-offer")).getByRole("button", { name: "Start the tour" }),
    );
    expect(stepTitle()).toBe("Draw a line");
    expect(within(card()).getByText("Your first drawing, step 1 of 7")).toBeTruthy();
  });
});

describe("the tour", () => {
  async function startFromHelp() {
    const rendered = await renderWithEngine();
    await userEvent.click(screen.getByRole("menuitem", { name: "Help" }));
    await userEvent.click(await findMenuItem("Getting Started"));
    const dialog = await findDialog("Getting Started");
    await userEvent.click(within(dialog).getByRole("button", { name: "Start the tour" }));
    await screen.findByTestId("tour-card");
    return rendered;
  }

  it("runs end to end, each step finishing from what the engine reports", async () => {
    const tables = (names: string[]): TablesSummary => tablesOf(names.map((n) => layer(n)));
    const engine = workbenchEngine();
    let layers = ["0"];
    engine.handle("query.tables", () => ({ value: tables(layers) }));
    const { input } = await renderWithEngine(engine);
    await userEvent.click(screen.getByRole("menuitem", { name: "Help" }));
    await userEvent.click(await findMenuItem("Getting Started"));
    await userEvent.click(
      within(await findDialog("Getting Started")).getByRole("button", { name: "Start the tour" }),
    );
    const next = (title: string) => waitFor(() => expect(stepTitle()).toBe(title), { timeout: 5_000 });

    // 1. A line: an entity appears and the command ends.
    expect(stepTitle()).toBe("Draw a line");
    push(engine, { running: "LINE", docs: [doc(0, "Drawing1.dwg", { entities: 1 })] });
    await new Promise((resolve) => setTimeout(resolve, 100));
    expect(stepTitle()).toBe("Draw a line");
    push(engine, { running: null });
    await next("Draw by typing coordinates");

    // 2. Typed coordinates, then a new entity.
    await userEvent.type(input, "20,20{Enter}");
    push(engine, { docs: [doc(0, "Drawing1.dwg", { entities: 2 })] });
    await next("Snap to an object");

    // 3. Object snap on (the default) and another line.
    push(engine, { docs: [doc(0, "Drawing1.dwg", { entities: 3 })] });
    await next("Change a colour");

    // 4. A committed colour change.
    push(engine, {
      committed: [{ kind: "execute", id: "properties.set", params: {}, pickfirst: [], snapshot: false }],
    });
    await next("Add a layer");

    // 5. A second layer in the table.
    layers = ["0", "Walls"];
    push(engine, { tablesChanged: { layers: true, styles: false, layouts: false, blocks: false } });
    await next("Undo a change");

    // 6. A committed undo.
    push(engine, {
      committed: [{ kind: "execute", id: "u", params: {}, pickfirst: [], snapshot: false }],
    });
    await next("Save your drawing");

    // 7. Save opens the Save As dialog: the tour closes with a card once the dialog is gone.
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    const saveAs = await findDialog("Save Drawing As");
    await waitFor(() => expect(screen.queryByTestId("tour-card")).toBeNull(), { timeout: 5_000 });
    expect(screen.queryByTestId("tour-finish")).toBeNull();
    await userEvent.click(within(saveAs).getByRole("button", { name: "Cancel" }));
    expect(await screen.findByTestId("tour-finish")).toBeTruthy();
    await userEvent.click(within(screen.getByTestId("tour-finish")).getByRole("button", { name: "Done" }));
    expect(screen.queryByTestId("tour-finish")).toBeNull();
    expect(JSON.parse(localStorage.getItem(ONBOARDING_KEY) ?? "{}")).toMatchObject({
      finished: true,
      step: 0,
    });
  }, 60_000);

  it("can be skipped step by step and back", async () => {
    await startFromHelp();
    await userEvent.click(within(card()).getByRole("button", { name: "Skip step" }));
    expect(stepTitle()).toBe("Draw by typing coordinates");
    await userEvent.click(within(card()).getByRole("button", { name: "Back" }));
    expect(stepTitle()).toBe("Draw a line");
    expect(within(card()).getByRole("button", { name: "Back" })).toHaveProperty("disabled", true);
  });

  it("closes with Esc and resumes from Help, Getting Started at the same step", async () => {
    await startFromHelp();
    await userEvent.click(within(card()).getByRole("button", { name: "Skip step" }));
    await userEvent.click(within(card()).getByRole("button", { name: "Skip step" }));
    expect(stepTitle()).toBe("Snap to an object");

    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByTestId("tour-card")).toBeNull());
    expect(JSON.parse(localStorage.getItem(ONBOARDING_KEY) ?? "{}").step).toBe(2);

    await userEvent.click(screen.getByRole("menuitem", { name: "Help" }));
    await userEvent.click(await findMenuItem("Getting Started"));
    const dialog = await findDialog("Getting Started");
    await userEvent.click(within(dialog).getByRole("button", { name: "Continue the tour (step 3 of 7)" }));
    expect(stepTitle()).toBe("Snap to an object");
  });

  it("does not close on Esc while a command is running (Esc cancels the command)", async () => {
    const { engine } = await startFromHelp();
    push(engine, { running: "LINE" });
    await userEvent.keyboard("{Escape}");
    await new Promise((resolve) => setTimeout(resolve, 100));
    expect(screen.queryByTestId("tour-card")).not.toBeNull();
  });

  it("closes with its close button and never covers the canvas with a modal layer", async () => {
    await startFromHelp();
    expect(card().getAttribute("aria-modal")).toBe("false");
    await waitFor(() => expect(card().dataset.anchored).toBe("true"));
    expect(getComputedStyle(await screen.findByTestId("tour-ring")).pointerEvents).toBe("none");
    await userEvent.click(within(card()).getByRole("button", { name: "Close tour" }));
    expect(screen.queryByTestId("tour-card")).toBeNull();
  });

  it("stays inside the viewport", async () => {
    await startFromHelp();
    await waitFor(() => expect(card().style.visibility === "hidden").toBe(false));
    const rect = card().getBoundingClientRect();
    expect(rect.left).toBeGreaterThanOrEqual(0);
    expect(rect.top).toBeGreaterThanOrEqual(0);
    expect(rect.right).toBeLessThanOrEqual(window.innerWidth);
    expect(rect.bottom).toBeLessThanOrEqual(window.innerHeight);
  });
});

describe("command hints", () => {
  it("shows a hint at the idle command line and hides it while a command runs or text is typed", async () => {
    const { engine, input } = await renderWithEngine();
    const hint = await screen.findByTestId("command-hint");
    expect(within(hint).getByRole("note").textContent).toBe("Type L for Line");

    await userEvent.type(input, "l");
    expect(screen.queryByTestId("command-hint")).toBeNull();
    await userEvent.clear(input);
    expect(await screen.findByTestId("command-hint")).toBeTruthy();

    push(engine, { running: "LINE" });
    await waitFor(() => expect(screen.queryByTestId("command-hint")).toBeNull());
    push(engine, { running: null });
    expect(await screen.findByTestId("command-hint")).toBeTruthy();
  });

  it("rotates", async () => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    try {
      await renderWithEngine();
      const first = (await screen.findByTestId("command-hint")).textContent;
      await act(async () => {
        vi.advanceTimersByTime(12_500);
      });
      expect(screen.getByTestId("command-hint").textContent).not.toBe(first);
    } finally {
      vi.useRealTimers();
    }
  });

  it("can be dismissed for good", async () => {
    const first = await renderWithEngine();
    await userEvent.click(await screen.findByRole("button", { name: "Hide command hints" }));
    expect(screen.queryByTestId("command-hint")).toBeNull();
    expect(JSON.parse(localStorage.getItem(ONBOARDING_KEY) ?? "{}").hintsOff).toBe(true);
    first.view.unmount();
    await renderWithEngine();
    await new Promise((resolve) => setTimeout(resolve, 100));
    expect(screen.queryByTestId("command-hint")).toBeNull();
  });
});
