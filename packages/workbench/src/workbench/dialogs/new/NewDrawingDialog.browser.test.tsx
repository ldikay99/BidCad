import type { FakeEngine } from "@bidcad/engine-client/testing";
import { assertNoNativeControls } from "@bidcad/ui-kit/testing";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import "../../../../test/styles.ts";
import { serveCommands, writes } from "../../../../test/dialogs.ts";
import { MENU_COMMANDS, workbenchEngine } from "../../../../test/engine.ts";
import { findDialog, findMenuItem, findSheet, resetStorage } from "../../../../test/helpers.ts";
import { renderWithEngine } from "../../../../test/render.tsx";

beforeEach(async () => {
  resetStorage();
  await page.viewport(1440, 900);
});

async function start(handlers: Parameters<typeof serveCommands>[1] = {}) {
  const engine: FakeEngine = workbenchEngine({ commands: MENU_COMMANDS });
  serveCommands(engine, { new: () => ({ index: 1 }), pagesetup: () => ({}), ...handlers });
  const view = await renderWithEngine(engine);
  return { ...view, engine };
}

async function openFromFileMenu(): Promise<HTMLElement> {
  await userEvent.click(screen.getByRole("menuitem", { name: "File" }));
  await userEvent.click(await findMenuItem(/^New Drawing\.\.\./));
  return await findDialog("New Drawing");
}

const ok = (dialog: HTMLElement) => userEvent.click(within(dialog).getByRole("button", { name: "OK" }));

describe("New Drawing setup dialog", () => {
  it("opens from File > New Drawing... with the region's units and 1:1, and OK sends `new` with the locale", async () => {
    const { engine } = await start();
    const dialog = await openFromFileMenu();
    // The test browser is en-US: inches, like the first drawing.
    expect(
      within(dialog).getByRole("radio", { name: "Imperial (inches)" }).getAttribute("aria-checked"),
    ).toBe("true");
    expect(within(dialog).getByRole("combobox", { name: "Drawing scale" }).textContent).toBe("1:1");
    expect(within(dialog).queryByRole("button", { name: "Apply" })).toBeNull();
    await ok(dialog);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(writes(engine)).toEqual([
      { id: "new", params: { locale: expect.stringMatching(/^en/), units: "imperial", scale: "1:1" } },
    ]);
  });

  it("sends the chosen units, scale and paper (the paper through the page setup of both sheets)", async () => {
    const { engine } = await start();
    const dialog = await openFromFileMenu();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Metric (millimeters)" }));
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Drawing scale" }));
    await userEvent.click(await screen.findByRole("option", { name: "1:50" }));
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Paper size" }));
    await userEvent.click(await screen.findByRole("option", { name: /^A3/ }));
    await ok(dialog);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(writes(engine)).toEqual([
      { id: "new", params: { locale: expect.stringMatching(/^en/), units: "metric", scale: "1:50" } },
      { id: "pagesetup", params: { layout: "Layout1", paper: "A3" } },
      { id: "pagesetup", params: { layout: "Layout2", paper: "A3" } },
    ]);
  });

  it("takes a typed scale over the list, and refuses one that is not a ratio", async () => {
    const { engine } = await start();
    const dialog = await openFromFileMenu();
    const other = within(dialog).getByRole("textbox", { name: "Other scale" });
    await userEvent.type(other, "abc");
    expect(within(dialog).getByRole("alert").textContent).toContain("two numbers");
    expect(within(dialog).getByRole("button", { name: "OK" })).toHaveProperty("disabled", true);
    await userEvent.clear(other);
    await userEvent.type(other, "1:75");
    expect(within(dialog).queryByRole("alert")).toBeNull();
    await ok(dialog);
    await waitFor(() => expect(writes(engine).map((w) => w.id)).toEqual(["new"]));
    expect(writes(engine)[0]?.params).toMatchObject({ scale: "1:75" });
  });

  it("shows the engine's refusal and stays open", async () => {
    const { engine } = await start({ new: () => ({ refuse: "scale out of range" }) });
    const dialog = await openFromFileMenu();
    await ok(dialog);
    expect((await within(dialog).findByRole("alert")).textContent).toBe("scale out of range");
    expect(screen.getByRole("dialog", { name: "New Drawing" })).toBeTruthy();
    expect(writes(engine)).toHaveLength(1);
  });

  it("changes nothing on Cancel or Esc", async () => {
    const { engine } = await start();
    let dialog = await openFromFileMenu();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    dialog = await openFromFileMenu();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(writes(engine)).toEqual([]);
  });

  it("fits a phone screen as a sheet with no native control", async () => {
    await start();
    await openFromFileMenu();
    await page.viewport(360, 740);
    const sheet = await findSheet("New Drawing");
    assertNoNativeControls(sheet);
    // The sheet slides in from below: it settles inside the viewport.
    await waitFor(() => {
      const box = sheet.getBoundingClientRect();
      expect(box.left).toBeGreaterThanOrEqual(0);
      expect(box.right).toBeLessThanOrEqual(360);
      expect(box.bottom).toBeLessThanOrEqual(740);
    });
  });
});
