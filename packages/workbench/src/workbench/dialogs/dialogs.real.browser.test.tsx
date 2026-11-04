// The Units and Drafting Settings dialogs against the real engine worker (needs `cargo xtask wasm --dev`):
// they read the drawing's values, OK sends the commands, and the engine, the status bar and the drafting
// toggles follow.
import { createEngine, type EngineApi, memoryJournal } from "@bidcad/engine-client";
import { configure, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { findDialog, findMenuItem, resetStorage } from "../../../test/helpers.ts";
import { BidCadWorkbench } from "../../BidCadWorkbench.tsx";

// Every wait here is a round trip through the real engine in a worker; on a loaded shared machine that can take
// several seconds, so waits get the same 15 s allowance as the dialog loading wait instead of the 1 s default.
configure({ asyncUtilTimeout: 15_000 });

beforeEach(() => resetStorage());

const host = () => screen.getByTestId("canvas-host");

async function start(): Promise<EngineApi> {
  const engine = createEngine({ journal: memoryJournal() });
  render(
    <div style={{ height: "800px", display: "flex" }}>
      <BidCadWorkbench locale="en" theme="dark" engine={() => engine} />
    </div>,
  );
  await waitFor(() => expect(host().dataset.engine).toBe("ready"), { timeout: 30_000 });
  await waitFor(() => expect(screen.getByRole("tab", { name: /Drawing/ })).toBeTruthy());
  await waitFor(() => expect(screen.getByRole("menuitem", { name: "Format" })).toBeTruthy());
  return engine;
}

/** Opens a menu item and waits until the dialog has what the engine holds (its loading message is gone). */
async function openDialog(menu: string, item: RegExp, title: string): Promise<HTMLElement> {
  await userEvent.click(screen.getByRole("menuitem", { name: menu }));
  await userEvent.click(await findMenuItem(item));
  await findDialog(title);
  await waitFor(() => expect(screen.queryByText("Loading…")).toBeNull(), { timeout: 15_000 });
  // The dialog is built again once the engine has answered: look it up now.
  return screen.getByRole("dialog", { name: title });
}

async function getvar(engine: EngineApi, name: string): Promise<unknown> {
  const reply = await engine.call("cmd.execute", { id: "getvar", params: { name } });
  return (reply.value as { value: unknown }).value;
}

async function choose(select: HTMLElement, option: string | RegExp): Promise<void> {
  await userEvent.click(select);
  await userEvent.click(await screen.findByRole("option", { name: option }));
}

describe("Format > Units against the real engine", () => {
  it("shows the drawing's units, applies a new precision and the status bar follows", async () => {
    const engine = await start();
    expect(screen.getByLabelText("Cursor coordinates").textContent).toBe("0.0000, 0.0000, 0.0000");
    const dialog = await openDialog("Format", /Units/, "Drawing Units");
    // The dialog opened on what the engine holds: decimal, four places.
    const length = within(dialog).getByRole("group", { name: "Length" });
    expect(within(length).getAllByRole("combobox")[0]?.textContent).toBe("Decimal");
    const precision = within(length).getAllByRole("combobox")[1] as HTMLElement;
    expect(precision.textContent).toBe("0.0000");
    await choose(precision, "0.00");
    expect(within(dialog).getByLabelText("Sample output").textContent).toContain("1.50");
    await userEvent.click(within(dialog).getByRole("button", { name: "OK" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() =>
      expect(screen.getByLabelText("Cursor coordinates").textContent).toBe("0.00, 0.00, 0.00"),
    );
    expect(await getvar(engine, "LUPREC")).toBe(2);
  });

  it("changes the type and the angle direction, and Cancel changes nothing", async () => {
    const engine = await start();
    let dialog = await openDialog("Format", /Units/, "Drawing Units");
    const lengthType = () =>
      within(within(dialog).getByRole("group", { name: "Length" })).getAllByRole(
        "combobox",
      )[0] as HTMLElement;
    await choose(lengthType(), "Scientific");
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Clockwise" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(await getvar(engine, "LUNITS")).toBe(2);
    expect(await getvar(engine, "ANGDIR")).toBe(0);

    dialog = await openDialog("Format", /Units/, "Drawing Units");
    await choose(lengthType(), "Scientific");
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Clockwise" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "OK" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(await getvar(engine, "LUNITS")).toBe(1);
    expect(await getvar(engine, "ANGDIR")).toBe(1);
    await waitFor(() => expect(screen.getByLabelText("Cursor coordinates").textContent).toMatch(/E\+00/));
  });
});

describe("Tools > Drafting Settings against the real engine", () => {
  it("changes object snap modes and the engine's OSMODE follows", async () => {
    const engine = await start();
    const before = (await getvar(engine, "OSMODE")) as number;
    // A new drawing snaps to endpoints and centers, not to midpoints.
    expect(before & 1).toBe(1);
    expect(before & 2).toBe(0);
    const dialog = await openDialog("Tools", /Drafting Settings/, "Drafting Settings");
    await userEvent.click(within(dialog).getByRole("tab", { name: "Object Snap" }));
    const endpoint = within(dialog).getByRole("checkbox", { name: "Endpoint" });
    const midpoint = within(dialog).getByRole("checkbox", { name: "Midpoint" });
    expect(endpoint.getAttribute("aria-checked")).toBe("true");
    expect(midpoint.getAttribute("aria-checked")).toBe("false");
    await userEvent.click(endpoint);
    await userEvent.click(midpoint);
    await userEvent.click(within(dialog).getByRole("button", { name: "OK" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    const after = (await getvar(engine, "OSMODE")) as number;
    expect(after).toBe((before & ~1) | 2);
    const settings = await engine.call("settings.get");
    expect(settings.value.drafting.osmode & 1).toBe(0);
    expect(settings.value.drafting.osmode & 2).toBe(2);
  });

  it("Select All and Clear All set every mode, and the values are the engine's", async () => {
    const engine = await start();
    const dialog = await openDialog("Tools", /Drafting Settings/, "Drafting Settings");
    expect((within(dialog).getByRole("textbox", { name: "Snap spacing X" }) as HTMLInputElement).value).toBe(
      "0.5",
    );
    await userEvent.click(within(dialog).getByRole("tab", { name: "Object Snap" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Clear All" }));
    expect(within(dialog).getByRole("checkbox", { name: "Endpoint", checked: false })).toBeTruthy();
    await userEvent.click(within(dialog).getByRole("button", { name: "Select All" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "OK" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(((await getvar(engine, "OSMODE")) as number) & 0x3fff).toBe(0x3fff);
  });
});
