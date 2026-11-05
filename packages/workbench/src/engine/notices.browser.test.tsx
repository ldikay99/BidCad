// What a person sees when a file will not open (QA1-014) and when a previous page left work behind (QA1-024).
import { indexedDbJournal, journalDatabaseName } from "@bidcad/engine-client";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../test/styles.ts";
import { workbenchEngine } from "../../test/engine.ts";
import { resetStorage } from "../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../test/render.tsx";

beforeEach(() => {
  resetStorage();
  vi.stubGlobal("showOpenFilePicker", undefined);
  vi.stubGlobal("showSaveFilePicker", undefined);
});
afterEach(() => {
  vi.unstubAllGlobals();
});

const fileInput = () => screen.getByTestId("file-input") as HTMLInputElement;

/** The engine refusing a file as it does (QA1-014): an `io` error with the reader's stable code as `reason`. */
function refusing(message: string, reason?: string) {
  const engine = workbenchEngine();
  engine.handle("doc.open", () => ({
    error: { code: "io" as const, message, command: "open", ...(reason === undefined ? {} : { reason }) },
  }));
  return engine;
}

describe("a file that cannot be opened", () => {
  it("says why in plain words and keeps the parser's text behind Details", async () => {
    const parser = "line 1: bad group code `\u0000%Jo\u0001`";
    await renderWithEngine(refusing(parser, "file.not-drawing"));
    await userEvent.upload(fileInput(), new File(["garbage"], "plan.dxf"));
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain(
      "This file could not be opened because it does not look like a DXF drawing.",
    );
    expect(alert.textContent).toContain("then open it again");
    expect(alert.textContent).toContain("plan.dxf");
    // The engine's own words are not on the page until asked for, and then without control bytes.
    expect(document.body.textContent).not.toContain("invalid parameters for");
    const details = within(alert).getByRole("button", { name: "Details" });
    expect(details.getAttribute("aria-expanded")).toBe("false");
    await userEvent.click(details);
    expect(details.getAttribute("aria-expanded")).toBe("true");
    expect(alert.textContent).toContain("bad group code");
    expect(alert.textContent).not.toContain("\u0000");
  });

  it("does not ask the engine about an empty file", async () => {
    const engine = refusing("never asked");
    await renderWithEngine(engine);
    await userEvent.upload(fileInput(), new File([], "empty.dxf"));
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("This file could not be opened because it is empty.");
    expect(within(alert).queryByRole("button", { name: "Details" })).toBeNull();
    expect(paramsOf(engine, "doc.open")).toEqual([]);
  });

  it("picks a specific message from the engine's stable file code, else the general one", async () => {
    // The words alone ("ends unexpectedly") are not a known phrase: the code decides.
    await renderWithEngine(
      refusing("The DXF data ends unexpectedly: the file may be incomplete.", "file.truncated"),
    );
    await userEvent.upload(fileInput(), new File(["0\nSECTION"], "cut.dxf"));
    expect((await screen.findByRole("alert")).textContent).toContain("it ends too early");
  });

  it("falls back to the general message for a code or text it does not know", async () => {
    await renderWithEngine(refusing("something odd", "file.brand-new-code"));
    await userEvent.upload(fileInput(), new File(["0\nSECTION"], "odd.dxf"));
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("damaged or uses something BidCad cannot read");
    expect(document.body.textContent).not.toContain("invalid parameters for");
  });
});

describe("recovery banner", () => {
  const NAME = journalDatabaseName("fake");

  async function leave(fill: (journal: ReturnType<typeof indexedDbJournal>) => Promise<void>) {
    const journal = indexedDbJournal(NAME);
    await journal.clear();
    await fill(journal);
    journal.close();
  }

  afterEach(async () => {
    const journal = indexedDbJournal(NAME);
    await journal.clear();
    journal.close();
  });

  it("names the drawings, the autosave time and the later edits", async () => {
    await leave(async (journal) => {
      const bytes = new ArrayBuffer(4);
      await journal.writeSnapshot({
        at: 1,
        time: Date.UTC(2026, 10, 3, 9, 30),
        active: 0,
        docs: [
          { name: "Plan.dxf", title: "Plan.dxf", dirty: true, bytes },
          { name: "Site.dxf", title: "Site.dxf", dirty: true, bytes },
        ],
      });
      await journal.append(2, {
        kind: "committed",
        record: { kind: "execute", id: "line", params: {}, pickfirst: [], snapshot: false },
      });
      await journal.append(3, {
        kind: "committed",
        record: { kind: "execute", id: "circle", params: {}, pickfirst: [], snapshot: false },
      });
    });
    await renderWithEngine(workbenchEngine({ previousJournal: true }));
    const banner = await screen.findByRole("region", { name: "Drawing recovery" });
    expect(banner.textContent).toContain("Recover unsaved drawing?");
    const summary = await within(banner).findByTestId("recovery-summary");
    expect(summary.textContent).toContain("2 drawings: Plan.dxf and Site.dxf");
    expect(summary.textContent).toContain("last autosave");
    expect(summary.textContent).toContain("2 later edits");
  });

  it("counts drawings it cannot name and stays plain when it cannot read the journal", async () => {
    await leave(async (journal) => {
      await journal.append(1, {
        kind: "committed",
        record: { kind: "execute", id: "new", params: {}, pickfirst: [], snapshot: false },
      });
    });
    await renderWithEngine(workbenchEngine({ previousJournal: true }));
    const banner = await screen.findByRole("region", { name: "Drawing recovery" });
    const summary = await within(banner).findByTestId("recovery-summary");
    expect(summary.textContent).toContain("1 drawing");
    expect(summary.textContent).toContain("1 later edit");
    expect(within(banner).getByRole("button", { name: "Restore" })).toBeTruthy();
    await userEvent.click(within(banner).getByRole("button", { name: "Discard" }));
    await waitFor(() => expect(screen.queryByRole("region", { name: "Drawing recovery" })).toBeNull());
  });
});
