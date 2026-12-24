import { cleanup, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, beforeEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import "../../../test/styles.ts";
import { DIALOG_TIMEOUT, resetStorage, storedUi } from "../../../test/helpers.ts";
import { renderWithEngine } from "../../../test/render.tsx";
import { openFromToolbar, show3dView, threeEngine } from "../../../test/three.ts";

// A busy machine takes longer to load them than a test waits.
beforeAll(() => import("./View3dOverlay.tsx"), 120_000);

beforeEach(async () => {
  resetStorage();
  localStorage.removeItem("bidcad:onboarding");
  await page.viewport(1366, 768);
});

async function open() {
  const engine = threeEngine();
  await renderWithEngine(engine);
  show3dView(engine);
  await screen.findByRole("group", { name: "Move the view" }, { timeout: DIALOG_TIMEOUT });
  return engine;
}

const button = (name: string) => screen.getByRole("button", { name });
const focused = (name: string) => waitFor(() => expect(document.activeElement).toBe(button(name)));
const cube = () => screen.queryByRole("group", { name: "View cube" });
const moves = () => screen.queryByRole("group", { name: "Move the view" });
const tools = () => screen.queryByRole("toolbar", { name: "3D view tools" });
/** The share of the drawing a palette leaves free. */
const free = (panel: HTMLElement) =>
  1 - panel.getBoundingClientRect().width / screen.getByTestId("canvas-host").clientWidth;

describe("the controls over the 3D view", () => {
  it.each([
    ["Hide the view cube", "Open the view cube", cube],
    ["Hide the navigation buttons", "Open the navigation buttons", moves],
    ["Hide the 3D view tools", "Open the 3D view tools", tools],
  ] as const)("%s, and it opens again from its place", async (close, reopen, part) => {
    await open();
    expect(part()).not.toBeNull();
    await userEvent.click(button(close));
    expect(part()).toBeNull();
    await focused(reopen);
    await userEvent.keyboard("{Enter}");
    expect(part()).not.toBeNull();
    await focused(close);
  });

  it.each([
    ["Hide the navigation buttons", moves],
    ["Hide the 3D view tools", tools],
  ] as const)("%s covers none of the buttons it puts away", async (close, part) => {
    await open();
    const own = button(close).getBoundingClientRect();
    const covered = [...(part() as HTMLElement).querySelectorAll("button")].filter((other) => {
      const box = other.getBoundingClientRect();
      return box.left < own.right && own.left < box.right && box.top < own.bottom && own.top < box.bottom;
    });
    expect(covered).toEqual([]);
  });

  it("stays closed the next time", async () => {
    await open();
    await userEvent.click(button("Hide the view cube"));
    expect(storedUi()?.state).toMatchObject({ regions: { viewCube: false } });
    cleanup();
    const engine = threeEngine();
    await renderWithEngine(engine);
    show3dView(engine);
    await screen.findByRole("button", { name: "Open the view cube" }, { timeout: DIALOG_TIMEOUT });
    expect(cube()).toBeNull();
  });

  it("go out of sight with only the drawing and come back", async () => {
    await open();
    await userEvent.click(button("Only the drawing"));
    expect(cube()).toBeNull();
    expect(moves()).toBeNull();
    expect(tools()).toBeNull();
    await userEvent.click(button("Only the drawing"));
    expect(cube()).not.toBeNull();
    expect(moves()).not.toBeNull();
    expect(tools()).not.toBeNull();
  });
});

describe("the palettes over the 3D view", () => {
  it("leaves at least 60 % of the view free", async () => {
    await open();
    expect(free(await openFromToolbar("Render a picture"))).toBeGreaterThanOrEqual(0.6);
  });

  it("shrinks to its title, stays so, and closes giving the keyboard back", async () => {
    await open();
    const panel = await openFromToolbar("Render a picture");
    const whole = panel.getBoundingClientRect().height;
    await userEvent.click(button("Shrink to the title"));
    await waitFor(() => expect(panel.getBoundingClientRect().height).toBeLessThan(whole / 4));
    expect(storedUi()?.state).toMatchObject({ shrunkPanels: ["render"] });
    await userEvent.click(button("Close"));
    expect(screen.queryByRole("dialog")).toBeNull();
    await waitFor(() => expect(document.activeElement?.getAttribute("aria-label")).toBe("Render a picture"));
    const again = await openFromToolbar("Render a picture");
    expect(again.getBoundingClientRect().height).toBeLessThan(whole / 4);
    await userEvent.click(button("Open the whole palette"));
    await waitFor(() => expect(again.getBoundingClientRect().height).toBeGreaterThan(whole / 2));
  });

  it("shrinks and closes the palette of the storeys too", async () => {
    await open();
    const panel = await openFromToolbar("Storeys and checks");
    expect(free(panel)).toBeGreaterThanOrEqual(0.6);
    const whole = panel.getBoundingClientRect().height;
    await userEvent.click(button("Shrink to the title"));
    await waitFor(() => expect(panel.getBoundingClientRect().height).toBeLessThan(whole / 4));
    expect(storedUi()?.state).toMatchObject({ shrunkPanels: ["storeys"] });
    await userEvent.click(button("Close"));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("goes out of sight with only the drawing and comes back as it was", async () => {
    await open();
    const panel = await openFromToolbar("Render a picture");
    await userEvent.click(button("Only the drawing"));
    await waitFor(() => expect(panel.getClientRects().length).toBe(0));
    await userEvent.click(button("Only the drawing"));
    await waitFor(() => expect(panel.getClientRects().length).toBeGreaterThan(0));
  });
});
