import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, beforeEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import "../../../test/styles.ts";
import { DIALOG_TIMEOUT, resetStorage } from "../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../test/render.tsx";
import { show3dView, threeEngine } from "../../../test/three.ts";

// A busy machine takes longer to load them than a test waits.
beforeAll(() => import("./View3dOverlay.tsx"), 120_000);

beforeEach(async () => {
  resetStorage();
  localStorage.removeItem("bidcad:onboarding");
  await page.viewport(1440, 900);
});

/** In a window with room for the controls at full size, if not said otherwise. */
async function open(over: Parameters<typeof show3dView>[1] = {}, high = 900) {
  const engine = threeEngine();
  engine.handleExt("view3d.rooms", () => ({
    value: {
      rooms: [
        { handle: "A1", name: "Living", area: 31.24 },
        { handle: "A2", name: "", area: 9 },
      ],
    },
  }));
  await renderWithEngine(engine, {}, high);
  show3dView(engine, { objects: 3, ...over });
  const group = await screen.findByRole("group", { name: "Move the view" }, { timeout: DIALOG_TIMEOUT });
  return { engine, group };
}
const button = (inside: HTMLElement, name: string) => within(inside).getByRole("button", { name });
const card = () => screen.queryByRole("region", { name: "How to move in 3D" });

describe("moving in 3D with buttons", () => {
  it("chooses what dragging does", async () => {
    const { engine, group } = await open();
    expect(button(group, "Turn").getAttribute("aria-pressed")).toBe("true");
    await userEvent.click(button(group, "Slide"));
    await waitFor(() => expect(engine.callsOf("view3d.tool")[0]?.params).toEqual({ tool: "slide" }));
    show3dView(engine, { objects: 3, tool: "slide" });
    await waitFor(() => expect(button(group, "Slide").getAttribute("aria-pressed")).toBe("true"));
    expect(button(group, "Slide left")).toBeTruthy();
  });

  it("holds an arrow down until it is let go, and shows everything", async () => {
    const { engine, group } = await open();
    const left = button(group, "Turn left");
    const keys = () =>
      (paramsOf(engine, "input.key") as { kind: string; code: string }[]).map((k) => `${k.kind} ${k.code}`);
    fireEvent.pointerDown(left, { button: 0, pointerId: 1 });
    await waitFor(() => expect(keys()).toEqual(["down ArrowLeft"]));
    fireEvent.pointerUp(left, { button: 0, pointerId: 1 });
    fireEvent.blur(left);
    await waitFor(() => expect(keys()).toEqual(["down ArrowLeft", "up ArrowLeft"]));
    await userEvent.click(button(group, "Show everything"));
    await waitFor(() =>
      expect(paramsOf(engine, "cmd.execute")).toContainEqual({ id: "view3d.fit", params: {} }),
    );
  });

  it("explains itself the first time only, and again when asked", async () => {
    await open();
    expect(card()?.textContent).toContain("Right drag");
    await userEvent.click(within(card() as HTMLElement).getByRole("button", { name: "Got it" }));
    expect(card()).toBeNull();
    expect(JSON.parse(localStorage.getItem("bidcad:onboarding") ?? "{}").view3dHintsOff).toBe(true);
    const now = screen.getByRole("group", { name: "Move the view" });
    await userEvent.click(button(now, "How to move in 3D"));
    expect(card()).toBeTruthy();
  });

  it("gets smaller once it is understood, and large again when asked", async () => {
    const { group } = await open();
    const large = group.getBoundingClientRect();
    await userEvent.click(within(card() as HTMLElement).getByRole("button", { name: "Got it" }));
    const small = () => screen.getByRole("group", { name: "Move the view" });
    await waitFor(() => expect(small().getBoundingClientRect().height).toBeLessThan(large.height * 0.75));
    expect(small().getBoundingClientRect().width).toBeLessThan(large.width * 0.7);
    // The ways to move are still there, by name.
    for (const name of [
      "Turn",
      "Slide",
      "Zoom",
      "Select",
      "Zoom in",
      "Zoom out",
      "Show everything",
      "Go inside",
      "The view at the beginning",
      "The view before",
    ])
      expect(button(small(), name)).toBeTruthy();
    await userEvent.click(button(small(), "More ways to move"));
    expect(button(small(), "Turn left")).toBeTruthy();
    expect(JSON.parse(localStorage.getItem("bidcad:onboarding") ?? "{}").view3dControlsSmall).toBe(false);
    // Reading the card again changes nothing.
    await userEvent.click(button(small(), "How to move in 3D"));
    await userEvent.click(within(card() as HTMLElement).getByRole("button", { name: "Got it" }));
    expect(button(small(), "Turn left")).toBeTruthy();
    await userEvent.click(button(small(), "Smaller controls"));
    expect(button(small(), "More ways to move")).toBeTruthy();
  });

  it("goes home, to the view before and forward again", async () => {
    const { engine, group } = await open();
    const back = () => button(group, "The view before") as HTMLButtonElement;
    const forward = () => button(group, "The view after") as HTMLButtonElement;
    expect([back().disabled, forward().disabled]).toEqual([true, true]);
    show3dView(engine, { objects: 3, trail: { back: true, forward: true } });
    await waitFor(() => expect(back().disabled).toBe(false));
    await userEvent.click(back());
    await userEvent.click(forward());
    await userEvent.click(button(group, "The view at the beginning"));
    await waitFor(() =>
      expect(engine.callsOf("view3d.go").map((c) => c.params)).toEqual([
        { to: "back" },
        { to: "forward" },
        { to: "home" },
      ]),
    );
  });

  it("changes how moving feels, and remembers it", async () => {
    const { engine, group } = await open();
    expect(engine.callsOf("view3d.movement")).toHaveLength(0);
    await userEvent.click(button(group, "How moving feels"));
    await userEvent.click(
      await screen.findByRole("checkbox", { name: "Turn the wheel towards you to come closer" }),
    );
    const last = () => engine.callsOf("view3d.movement").at(-1)?.params;
    await waitFor(() => expect(last()).toMatchObject({ wheelBack: true, turn: 1, sideKeys: "turn" }));
    screen.getByRole("slider", { name: "Turning" }).focus();
    await userEvent.keyboard("{End}");
    await waitFor(() => expect(last()).toMatchObject({ wheelBack: true, turn: 3 }));
    const stored = JSON.parse(localStorage.getItem("bidcad:move3d") ?? "{}");
    expect(stored.state.movement).toMatchObject({ wheelBack: true, turn: 3 });
    await userEvent.click(screen.getByRole("button", { name: "As usual" }));
    await waitFor(() => expect(last()).toMatchObject({ wheelBack: false, turn: 1 }));
  });

  it("lists the rooms while walking and jumps to one", async () => {
    const { engine } = await open();
    show3dView(engine, { objects: 3, walking: true });
    await userEvent.click(
      await screen.findByRole("combobox", { name: "Go to a room" }, { timeout: DIALOG_TIMEOUT }),
    );
    expect(screen.getByRole("option", { name: "Room 2 (9.0 m²)" })).toBeTruthy();
    await userEvent.click(screen.getByRole("option", { name: "Living (31.2 m²)" }));
    await waitFor(() => expect(engine.callsOf("view3d.walk")[0]?.params).toEqual({ on: true, room: "A1" }));
    expect(screen.queryByRole("group", { name: "Move the view" })).toBeNull();
  });

  it("fits a phone", async () => {
    await open({}, 700);
    await page.viewport(390, 800);
    // There the card comes first, then the buttons.
    await waitFor(() => expect(screen.queryByRole("group", { name: "Move the view" })).toBeNull());
    await userEvent.click(within(card() as HTMLElement).getByRole("button", { name: "Got it" }));
    const tools = screen.getByRole("toolbar", { name: "3D view tools" });
    const now = () => screen.getByRole("group", { name: "Move the view" });
    await waitFor(() => expect(now().getBoundingClientRect().right).toBeLessThanOrEqual(390));
    const group = now();
    expect(group.getBoundingClientRect().bottom).toBeLessThanOrEqual(tools.getBoundingClientRect().top);
    for (const b of group.querySelectorAll("button:enabled")) {
      const box = b.getBoundingClientRect();
      const hit = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
      expect(b.contains(hit), b.getAttribute("aria-label") ?? b.textContent ?? "").toBe(true);
    }
  });
});
