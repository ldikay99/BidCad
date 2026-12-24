import { fakeCamera3d } from "@bidcad/engine-client/testing";
import type { Plan3d, Walk3dInfo } from "@bidcad/protocol";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, beforeEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import "../../../test/styles.ts";
import { DIALOG_TIMEOUT, resetStorage } from "../../../test/helpers.ts";
import { renderWithEngine } from "../../../test/render.tsx";
import { coveredControls, show3dView, threeEngine } from "../../../test/three.ts";
import { sanitizeMove } from "./movePrefs.ts";

const WALK: Walk3dInfo = {
  fly: false,
  pace: 1.8,
  eyes: 1.6,
  going: false,
  storey: "Ground floor",
  above: true,
  below: false,
};
const PLAN: Plan3d = {
  z: 0,
  min: [0, 0],
  max: [10, 5],
  rooms: [{ name: "Living", outline: [0, 0, 6, 0, 6, 5, 0, 5] }],
  stairs: [],
  walls: [[0, 0, 10, 0, 0.2]],
};

// It comes when it is needed: a busy machine takes longer to load it than a test waits.
beforeAll(async () => {
  await Promise.all([import("./View3dOverlay.tsx"), import("./WalkOverlay.tsx")]);
}, 120_000);

beforeEach(async () => {
  resetStorage();
  localStorage.removeItem("bidcad:move3d");
  await page.viewport(1440, 900);
});

async function open(walk: Partial<Walk3dInfo> = {}, high?: number) {
  const engine = threeEngine();
  engine.handleExt("view3d.plan", () => ({ value: PLAN }));
  await renderWithEngine(engine, {}, high);
  const show = (over: Partial<Walk3dInfo> = {}) =>
    show3dView(engine, { objects: 3, walking: true, walk: { ...WALK, ...over } });
  show(walk);
  const bar = await screen.findByRole("region", { name: "Walking" }, { timeout: DIALOG_TIMEOUT });
  const last = () => engine.callsOf("view3d.walk").at(-1)?.params;
  return { engine, bar, show, last };
}
const button = (inside: HTMLElement, name: string) => within(inside).getByRole("button", { name });

describe("the walking bar", () => {
  it("chooses the speed, the storey, the eyes and flying", async () => {
    const { bar, show, last } = await open();
    expect(button(bar, "Normal").getAttribute("aria-pressed")).toBe("true");
    await userEvent.click(button(bar, "Fast"));
    await waitFor(() => expect(last()).toEqual({ on: true, pace: 3.6 }));
    show({ pace: 3.3 });
    await waitFor(() => expect(button(bar, "Fast").getAttribute("aria-pressed")).toBe("true"));

    expect((button(bar, "Go down a storey") as HTMLButtonElement).disabled).toBe(true);
    await userEvent.click(button(bar, "Go up a storey"));
    await waitFor(() => expect(last()).toEqual({ on: true, storey: 1 }));

    await userEvent.click(within(bar).getByRole("combobox", { name: "Height of the eyes" }));
    await userEvent.click(screen.getByRole("option", { name: "Sitting" }));
    await waitFor(() => expect(last()).toEqual({ on: true, eyes: 1.15 }));
    await userEvent.click(within(bar).getByRole("combobox", { name: "Height of the eyes" }));
    await userEvent.click(screen.getByRole("option", { name: "Own height of the eyes" }));
    const own = within(bar).getByRole("textbox", { name: "Eyes over the floor (m)" });
    await userEvent.clear(own);
    await userEvent.type(own, "1.75");
    await waitFor(() => expect(last()).toEqual({ on: true, eyes: 1.75 }));

    await userEvent.click(button(bar, "Fly"));
    await waitFor(() => expect(last()).toEqual({ on: true, fly: true }));
  });

  it("jumps where the plan is clicked and shows where one stands", async () => {
    const { engine, bar, last } = await open();
    const plan = await within(bar).findByRole("button", { name: "Plan: click to go there" });
    act(() => {
      engine.emitCamera3d(fakeCamera3d({ eye: { x: 3, y: 2, z: 1.6 }, azimuth: Math.PI / 2 }));
    });
    const mark = screen.getByTestId("walk-plan-mark");
    await waitFor(() => expect(mark.getAttribute("transform")).toContain("translate(3 -2) rotate(90)"));
    const box = (plan.querySelector("svg") as SVGSVGElement).getBoundingClientRect();
    fireEvent.click(plan, {
      detail: 1,
      clientX: box.left + box.width / 2,
      clientY: box.top + box.height / 2,
    });
    await waitFor(() => expect(last()).toMatchObject({ on: true, jump: true }));
    const to = (last() as { to: { x: number; y: number } }).to;
    expect(to.x).toBeCloseTo(5, 1);
    expect(to.y).toBeCloseTo(2.5, 1);
  });

  it("keeps the view as a camera, shrinks to one button, and leaves", async () => {
    const { engine, bar, last } = await open();
    await userEvent.click(button(bar, "Save this view as a camera"));
    await waitFor(() =>
      expect(engine.callsOf("cmd.execute").map((c) => (c.params as { id: string }).id)).toContain(
        "view3d.tocamera",
      ),
    );
    expect((await within(bar).findByRole("status")).textContent).toContain("camera");
    const large = bar.getBoundingClientRect().height;
    await userEvent.click(button(bar, "Make this bar small"));
    await waitFor(() => expect(within(bar).getAllByRole("button")).toHaveLength(1));
    expect(bar.getBoundingClientRect().height).toBeLessThan(large / 3);
    await userEvent.click(button(bar, "Walking"));
    await userEvent.click(button(bar, "Leave"));
    await waitFor(() => expect(last()).toEqual({ on: false }));
  });

  it("shows how to walk the first time only, away from the middle", async () => {
    const { bar } = await open();
    const hint = () => screen.queryByRole("region", { name: "How to walk" });
    const box = (hint() as HTMLElement).getBoundingClientRect();
    const view = screen.getByTestId("view3d-overlay").getBoundingClientRect();
    expect(box.top).toBeGreaterThan(view.top + view.height / 2);
    await userEvent.click(button(hint() as HTMLElement, "Got it"));
    expect(hint()).toBeNull();
    expect(JSON.parse(localStorage.getItem("bidcad:move3d") ?? "{}").state.walkHintOff).toBe(true);
    await userEvent.click(button(bar, "How to walk"));
    expect(hint()).toBeTruthy();
  });

  it.each([
    [1366, 768],
    [1280, 720],
    [1280, 560],
  ])("shows the plan beside the card of the first time in %i x %i", async (wide, high) => {
    await page.viewport(wide, high);
    const { bar } = await open({}, high);
    const card = screen.getByRole("region", { name: "How to walk" });
    const plan = await within(bar).findByRole("button", { name: "Plan: click to go there" });
    await waitFor(() => {
      const [a, b] = [card.getBoundingClientRect(), bar.getBoundingClientRect()];
      expect(a.left).toBeGreaterThanOrEqual(b.right);
      plan.scrollIntoView({ block: "end" });
      const box = plan.getBoundingClientRect();
      expect(plan.contains(document.elementFromPoint(box.left + box.width / 2, box.bottom - 6))).toBe(true);
      expect(coveredControls()).toEqual([]);
    });
  });

  it("shows only the way out in a narrow view until the card is read", async () => {
    localStorage.setItem("bidcad:move3d", JSON.stringify({ version: 1, state: { barSmall: false } }));
    const { bar } = await open({}, 800);
    await page.viewport(390, 800);
    expect(button(bar, "Leave")).toBeTruthy();
    await waitFor(() => expect(within(bar).queryByRole("button", { name: "Normal" })).toBeNull());
    expect(coveredControls()).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Got it" }));
    expect(button(bar, "Normal")).toBeTruthy();
  });

  it("keeps the settings of a damaged store usable", () => {
    expect(sanitizeMove("x").movement.turn).toBe(1);
    const own = sanitizeMove({ movement: { turn: 99, slide: "a", zoom: Number.NaN, lookBack: true } });
    expect(own.movement).toMatchObject({ turn: 3, slide: 1, zoom: 1, lookBack: true, sideKeys: "turn" });
  });
});
