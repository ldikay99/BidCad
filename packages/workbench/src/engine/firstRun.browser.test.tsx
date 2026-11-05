// The very first visit of a person starts on the Start page instead of an auto-created Drawing1; later
// visits, recent files, automation, recovered work and embedding hosts keep today's behaviour.
import type { DocSummary } from "@bidcad/engine-client";
import { act, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../test/styles.ts";
import { doc, IDLE, workbenchEngine } from "../../test/engine.ts";
import { resetStorage } from "../../test/helpers.ts";
import { renderWithEngine } from "../../test/render.tsx";
import { VISITED_KEY } from "./startup.ts";

beforeEach(() => {
  resetStorage();
  localStorage.removeItem(VISITED_KEY);
});
afterEach(() => {
  vi.restoreAllMocks();
  localStorage.removeItem(VISITED_KEY);
});

/** Playwright sets `navigator.webdriver`, which keeps first-run behaviour off; a person's browser does not. */
function actLikeAPerson() {
  vi.spyOn(navigator, "webdriver", "get").mockReturnValue(false);
}

/** A fake engine whose only drawing goes away when it is closed, as the real one's does. */
function engineWith(docs: DocSummary[] = [doc(0, "Drawing1.dwg")], previousJournal = false) {
  const engine = workbenchEngine({ previousJournal });
  engine.handle("engine.hello", () => ({
    delta: { prompt: IDLE, running: null, docs, activeDoc: docs.length > 0 ? 0 : null, selection: [] },
  }));
  engine.handle("doc.close", () => ({ delta: { docs: [], activeDoc: null } }));
  return engine;
}

const closes = (engine: ReturnType<typeof engineWith>) => engine.callsOf("doc.close");

/** Gives a late first-run decision the time it would need (nothing to wait on when it does not happen). */
const settle = () => act(() => new Promise<void>((resolve) => setTimeout(resolve, 300)));

describe("first visit", () => {
  it("starts on the Start page: the untouched first drawing is closed and the visit remembered", async () => {
    actLikeAPerson();
    const engine = engineWith();
    await renderWithEngine(engine);
    const start = await screen.findByTestId("start-page");
    expect(start.textContent).toContain("Sample drawings");
    expect(closes(engine).map((c) => c.params)).toEqual([{ index: 0 }]);
    expect(localStorage.getItem(VISITED_KEY)).not.toBeNull();
  });

  it("does not put the tour's offer over the Start page, which has the tour's button itself", async () => {
    actLikeAPerson();
    await renderWithEngine(engineWith());
    await screen.findByTestId("start-page");
    await settle();
    expect(screen.queryByTestId("tour-offer")).toBeNull();
  });

  it("offers the tour over the drawing of a later visit", async () => {
    actLikeAPerson();
    localStorage.setItem(VISITED_KEY, "1");
    localStorage.removeItem("bidcad:onboarding");
    await renderWithEngine(engineWith());
    expect(await screen.findByTestId("tour-offer")).toBeTruthy();
    localStorage.removeItem("bidcad:onboarding");
  });

  it("keeps the drawing on every later visit", async () => {
    actLikeAPerson();
    localStorage.setItem(VISITED_KEY, "1");
    const engine = engineWith();
    await renderWithEngine(engine);
    await settle();
    expect(closes(engine)).toEqual([]);
    expect(screen.queryByTestId("start-page")).toBeNull();
  });

  it("keeps the drawing for a browser driven by a test or an agent, and remembers nothing", async () => {
    // `navigator.webdriver` is true here (Playwright).
    const engine = engineWith();
    await renderWithEngine(engine);
    await settle();
    expect(closes(engine)).toEqual([]);
    expect(localStorage.getItem(VISITED_KEY)).toBeNull();
  });

  it("keeps the drawing when there are recent files", async () => {
    actLikeAPerson();
    localStorage.setItem(
      "bidcad:recent",
      JSON.stringify({
        version: 1,
        entries: [
          { id: "r1", name: "plan.dxf", openedAt: Date.UTC(2026, 9, 1), savedAt: null, handle: false },
        ],
      }),
    );
    const engine = engineWith();
    await renderWithEngine(engine);
    await settle();
    expect(closes(engine)).toEqual([]);
    // It was a first visit all the same: the next one is a later visit.
    expect(localStorage.getItem(VISITED_KEY)).not.toBeNull();
  });

  it("keeps the work the engine recovered from its journal", async () => {
    actLikeAPerson();
    const engine = engineWith([doc(0, "Plan.dxf", { dirty: true }), doc(1, "Notes.dxf")], true);
    await renderWithEngine(engine);
    await settle();
    expect(closes(engine)).toEqual([]);
  });

  it("keeps a first drawing that already has changes", async () => {
    actLikeAPerson();
    const engine = engineWith([doc(0, "Drawing1.dwg", { dirty: true })]);
    await renderWithEngine(engine);
    await settle();
    expect(closes(engine)).toEqual([]);
  });

  it("leaves an embedding host's own startup alone", async () => {
    actLikeAPerson();
    const engine = engineWith();
    await renderWithEngine(engine, {
      host: {
        getContext: () =>
          Promise.resolve({
            tenantId: "t",
            projectId: "p",
            userId: "u",
            displayName: "U",
            permissions: ["*"],
          }),
        loadDrawing: () => Promise.resolve(null),
        saveDrawing: () => Promise.resolve({ versionId: "1" }),
      },
    });
    await settle();
    expect(closes(engine)).toEqual([]);
    expect(localStorage.getItem(VISITED_KEY)).toBeNull();
  });

  it("shows New, Open and the tour on the Start page it lands on", async () => {
    actLikeAPerson();
    await renderWithEngine(engineWith());
    const start = await screen.findByTestId("start-page");
    await waitFor(() => expect(start.querySelectorAll("button").length).toBeGreaterThan(3));
    expect(screen.getByRole("button", { name: "Take the tour" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Open…" })).toBeTruthy();
  });
});
