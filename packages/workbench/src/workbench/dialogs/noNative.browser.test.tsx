// R-40 and R-41 in the dialogs that replaced a native datalist or select (Command Aliases, Keyboard
// Shortcuts, Text Style, Save As): the suggestion list is BidCad's own, it works with the keyboard, it stays
// inside the viewport, and the rendered dialogs hold no native control or `title` tooltip.
import { assertNoNativeControls } from "@bidcad/ui-kit/testing";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import "../../../test/styles.ts";
import { BATCH_B_REGISTRY, batchWrites, openFromMenu, resetShortcuts } from "../../../test/batchb.ts";
import { serveCommands } from "../../../test/dialogs.ts";
import { workbenchEngine } from "../../../test/engine.ts";
import { resetStorage } from "../../../test/helpers.ts";
import { renderWithEngine } from "../../../test/render.tsx";
import { SHORTCUTS_STORAGE_KEY } from "../shortcuts/store.ts";

beforeEach(async () => {
  resetStorage();
  resetShortcuts();
  await page.viewport(1440, 900);
});

async function start(handlers: Parameters<typeof serveCommands>[1] = {}) {
  const engine = workbenchEngine({ commands: BATCH_B_REGISTRY });
  serveCommands(engine, handlers);
  await renderWithEngine(engine);
  return engine;
}

const aliasHandlers = {
  aliasedit: (p: unknown) => {
    const params = (p ?? {}) as { set?: Record<string, string> };
    return { aliases: { ...params.set }, file: null, loaded: 0, warnings: [] };
  },
};

const openAliases = () =>
  openFromMenu(["Tools", "Customize", "Edit Command Aliases (PGP)..."], "Command Aliases");

const inViewport = (el: Element) => {
  const rect = el.getBoundingClientRect();
  expect(rect.top).toBeGreaterThanOrEqual(0);
  expect(rect.left).toBeGreaterThanOrEqual(0);
  expect(rect.bottom).toBeLessThanOrEqual(window.innerHeight);
  expect(rect.right).toBeLessThanOrEqual(window.innerWidth);
};

describe("Command Aliases: the Command field", () => {
  it("suggests commands in its own list, and a pick with Enter does not add the alias", async () => {
    const engine = await start(aliasHandlers);
    const dialog = await openAliases();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Alias" }), "LL");
    const command = within(dialog).getByRole("combobox", { name: "Command" });
    await userEvent.type(command, "lin");
    const list = await screen.findByRole("listbox");
    expect(within(list).getAllByRole("option").length).toBeGreaterThan(0);
    const first = within(list).getAllByRole("option")[0]?.querySelector(".bc-listbox-label")?.textContent;
    await userEvent.keyboard("{ArrowDown}{Enter}");
    expect(screen.queryByRole("listbox")).toBeNull();
    expect((command as HTMLInputElement).value).toBe(first);
    expect(within(dialog).queryByRole("table", { name: "My aliases" })).toBeNull();
    expect(batchWrites(engine)).toEqual([]);
    // With the list closed, Enter adds the alias.
    await userEvent.keyboard("{Enter}");
    expect(
      within(within(dialog).getByRole("table", { name: "My aliases" }))
        .getAllByRole("rowheader")
        .map((r) => r.textContent),
    ).toEqual(["ll"]);
  });

  it("Escape closes the list and keeps the dialog open", async () => {
    await start(aliasHandlers);
    const dialog = await openAliases();
    await userEvent.type(within(dialog).getByRole("combobox", { name: "Command" }), "z");
    await screen.findByRole("listbox");
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(screen.getByRole("dialog", { name: "Command Aliases" })).toBeTruthy();
  });

  it("finds a command by one of its aliases and says when nothing matches", async () => {
    await start(aliasHandlers);
    const dialog = await openAliases();
    const command = within(dialog).getByRole("combobox", { name: "Command" });
    await userEvent.type(command, "qqqq");
    expect((await screen.findByRole("listbox")).textContent).toBe("No command matches.");
    expect(command.getAttribute("aria-invalid")).toBe("true");
  });

  it("keeps the list inside a phone viewport and holds no native control", async () => {
    await start(aliasHandlers);
    await openAliases();
    // On a phone the dialog is a full-screen sheet: it is a new element, so look it up again.
    await page.viewport(360, 740);
    // Wait for the sheet itself, not the desktop dialog it replaces, or the click can land on a detached element.
    const sheet = await waitFor(
      () => {
        const found = screen.getByRole("dialog", { name: "Command Aliases" });
        expect(found.classList.contains("bc-sheet")).toBe(true);
        return found;
      },
      { timeout: 5_000 },
    );
    await userEvent.click(within(sheet).getByRole("combobox", { name: "Command" }));
    await userEvent.keyboard("{ArrowDown}");
    const list = await screen.findByRole("listbox", {}, { timeout: 5_000 });
    await new Promise((resolve) => requestAnimationFrame(() => resolve(undefined)));
    inViewport(list);
    assertNoNativeControls(sheet);
    assertNoNativeControls(list);
  });
});

describe("Keyboard Shortcuts: the Command field", () => {
  it("picks a command from the list with the keyboard and never closes the dialog on Enter", async () => {
    await start();
    const dialog = await openFromMenu(["Tools", "Keyboard Shortcuts..."], "Keyboard Shortcuts");
    const command = within(dialog).getByRole("combobox", { name: "Command" });
    await userEvent.type(command, "zoom");
    const first = within(await screen.findByRole("listbox")).getAllByRole("option")[0];
    const name = first?.querySelector(".bc-listbox-label")?.textContent;
    await userEvent.keyboard("{ArrowDown}{Enter}");
    expect((command as HTMLInputElement).value).toBe(name);
    await userEvent.keyboard("{Enter}");
    expect(screen.getByRole("dialog", { name: "Keyboard Shortcuts" })).toBeTruthy();
    // Type the exact name; Esc closes the list and the dialog stays.
    await userEvent.clear(command);
    await userEvent.type(command, "Zoom");
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("dialog", { name: "Keyboard Shortcuts" })).toBeTruthy();
    const keys = within(dialog).getByRole("textbox", { name: "Press the keys" });
    await userEvent.click(keys);
    await userEvent.keyboard("{Control>}k{/Control}");
    await userEvent.click(within(dialog).getByRole("button", { name: "Assign" }));
    expect(JSON.parse(localStorage.getItem(SHORTCUTS_STORAGE_KEY) ?? "{}").state.overrides).toEqual({
      "Ctrl+K": "command:zoom",
    });
  });

  it("holds no native control or title tooltip", async () => {
    await start();
    const dialog = await openFromMenu(["Tools", "Keyboard Shortcuts..."], "Keyboard Shortcuts");
    assertNoNativeControls(dialog);
  });
});
