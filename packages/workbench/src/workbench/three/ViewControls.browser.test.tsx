import { fakeCamera3d } from "@bidcad/engine-client/testing";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, beforeEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import "../../../test/styles.ts";
import { DIALOG_TIMEOUT, resetStorage } from "../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../test/render.tsx";
import { coveredControls, show3dView, threeEngine } from "../../../test/three.ts";
import { BidCadWorkbench } from "../../BidCadWorkbench.tsx";
import { TIMELINE_STORAGE_KEY } from "./timeline/prefs.ts";

// A busy machine takes longer to load them than a test waits.
beforeAll(() => import("./View3dOverlay.tsx"), 120_000);

beforeEach(async () => {
  resetStorage();
  await page.viewport(1440, 900);
});

const BOUNDS = { min: { x: 0, y: 0, z: 0 }, max: { x: 6, y: 4, z: 3 } };

/** Long names on the faces and in the card, as in Spanish, at both ends of the sizes. */
it("keeps the names of the cube apart and the card's lines whole in Spanish", async () => {
  localStorage.removeItem("bidcad:onboarding");
  const engine = threeEngine();
  render(
    <div style={{ height: "800px", display: "flex" }}>
      <BidCadWorkbench locale="es" theme="dark" engine={() => engine} />
    </div>,
  );
  await waitFor(() => expect(screen.getByTestId("canvas-host").dataset.engine).toBe("ready"));
  show3dView(engine, { bounds: BOUNDS, objects: 3 });
  const cube = await screen.findByTestId("view-cube", {}, { timeout: DIALOG_TIMEOUT });
  await waitFor(() => {
    const names = [...cube.querySelectorAll("text")].filter((n) => n.style.visibility !== "hidden");
    const boxes = names.map((n) => n.getBoundingClientRect());
    expect(names.map((n) => n.textContent)).toContain("Izquierda");
    for (const [i, a] of boxes.entries())
      for (const b of boxes.slice(i + 1))
        expect(a.right + 2 < b.left || b.right + 2 < a.left || a.bottom < b.top || b.bottom < a.top).toBe(
          true,
        );
  });
  // Nearly in front of one face: the name of the thin one beside it stays on it, or goes.
  const [c, s] = [Math.cos(0.45), Math.sin(0.45)];
  act(() =>
    engine.emitCamera3d(
      fakeCamera3d({ right: { x: c, y: s, z: 0 }, up: { x: 0, y: 0, z: 1 }, forward: { x: -s, y: c, z: 0 } }),
    ),
  );
  const right = [...cube.querySelectorAll("text")].find((n) => n.textContent === "Derecha") as SVGTextElement;
  const sides = [...cube.querySelectorAll('[data-face="right"]')].map((n) => n.getBoundingClientRect());
  if (right.style.visibility !== "hidden") {
    expect(right.getBoundingClientRect().right).toBeLessThanOrEqual(Math.max(...sides.map((b) => b.right)));
    expect(right.getBoundingClientRect().left).toBeGreaterThanOrEqual(Math.min(...sides.map((b) => b.left)));
  }
  const card = await screen.findByRole("region", { name: "Cómo moverse en 3D" });
  const lines = () =>
    [...card.querySelectorAll("dd")].map((d) => Math.round(d.getBoundingClientRect().height));
  expect(Math.max(...lines())).toBeLessThan(24);
  await page.viewport(390, 800);
  await waitFor(() => expect(card.getBoundingClientRect().height).toBeLessThan(170));
});

async function open(over: Parameters<typeof show3dView>[1] = {}, high?: number) {
  const engine = threeEngine();
  await renderWithEngine(engine, {}, high);
  show3dView(engine, { bounds: BOUNDS, ...over });
  const toolbar = await screen.findByRole("toolbar", { name: "3D view tools" }, { timeout: DIALOG_TIMEOUT });
  return { engine, toolbar };
}

const tool = (toolbar: HTMLElement, name: string) => within(toolbar).getByRole("button", { name });
const face = (name: string) => document.querySelector(`[data-face="${name}"][data-direction="0,0,1"]`);

describe("3D view controls", () => {
  it("switches between the drawing and the model with the view3d command", async () => {
    const engine = threeEngine();
    await renderWithEngine(engine);
    const [corner] = screen.getAllByRole("group", { name: "View mode" });
    await userEvent.click(within(corner as HTMLElement).getByRole("button", { name: "3D view" }));
    await waitFor(() =>
      expect(paramsOf(engine, "cmd.execute")).toContainEqual({ id: "view3d", params: { on: true } }),
    );
    expect(screen.queryByRole("toolbar", { name: "3D view tools" })).toBeNull();
    show3dView(engine);
    expect(
      await screen.findByRole("toolbar", { name: "3D view tools" }, { timeout: DIALOG_TIMEOUT }),
    ).toBeTruthy();
    for (const group of screen.getAllByRole("group", { name: "View mode" })) {
      const button = within(group).getByRole("button", { name: "3D view" });
      expect(button.getAttribute("aria-pressed")).toBe("true");
    }
  });

  it("offers 3D from Plan when the model is empty, and warns without a graphics processor", async () => {
    await open({ objects: 0, approximate: true });
    const empty = screen.getByRole("region", { name: "No 3D objects yet" });
    expect(screen.getByText(/the view is approximate/)).toBeTruthy();
    await userEvent.click(within(empty).getByRole("button", { name: "3D from Plan" }));
    expect(
      await screen.findByRole("dialog", { name: "3D from Plan" }, { timeout: DIALOG_TIMEOUT }),
    ).toBeTruthy();
  });

  it("turns from the cube with the arrow keys and follows the camera without new elements", async () => {
    const { engine } = await open();
    const cube = screen.getByTestId("view-cube");
    cube.focus();
    await userEvent.keyboard("{ArrowLeft}");
    await waitFor(() => expect(engine.callsOf("view3d.orbit")).toHaveLength(1));
    const before = document.querySelector('[data-patch="0"]');
    act(() => {
      engine.emitCamera3d(fakeCamera3d({ right: { x: 0, y: 1, z: 0 }, forward: { x: -1, y: 0, z: 0 } }));
    });
    expect(document.querySelector('[data-patch="0"]')).toBe(before);
  });

  it("looks from a face of the cube when it is clicked", async () => {
    const { engine } = await open();
    act(() => {
      engine.emitCamera3d(
        fakeCamera3d({ forward: { x: 0, y: 0, z: -1 }, up: { x: 0, y: 1, z: 0 }, elevation: Math.PI / 2 }),
      );
    });
    const top = face("top") as Element;
    const box = top.getBoundingClientRect();
    const at = { clientX: box.left + box.width / 2 + 12, clientY: box.top + box.height / 2 + 12 };
    const svg = top.closest("svg") as SVGSVGElement;
    fireEvent.pointerDown(svg, { ...at, button: 0, pointerId: 1 });
    fireEvent.pointerUp(svg, { ...at, button: 0, pointerId: 1 });
    await waitFor(() => expect(engine.callsOf("view3d.turn")).toHaveLength(1));
    expect(engine.callsOf("view3d.turn")[0]?.params).toMatchObject({ smooth: true });
  });

  it("cuts the roof off, hides categories and walks", async () => {
    const { engine, toolbar } = await open();
    await userEvent.click(tool(toolbar, "Cut the model"));
    await userEvent.click(await screen.findByRole("checkbox", { name: /Cut the roof off/ }));
    await waitFor(() =>
      expect(engine.callsOf("view3d.hide").at(-1)?.params).toMatchObject({ categories: ["roof", "ceiling"] }),
    );
    await userEvent.click(screen.getByRole("checkbox", { name: "Cut at a height" }));
    await waitFor(() => expect(engine.callsOf("view3d.section")).toHaveLength(1));
    // The engine reports the new view, as it would.
    const normal = { x: 0, y: 0, z: 1 };
    show3dView(engine, { bounds: BOUNDS, sectionPlane: { point: { x: 0, y: 0, z: 1.5 }, normal } });
    expect(await screen.findByRole("slider", { name: "Cut height" })).toBeTruthy();
    await userEvent.keyboard("{Escape}");

    await userEvent.click(screen.getByRole("button", { name: "Go inside" }));
    await waitFor(() => expect(engine.callsOf("view3d.walk")).toHaveLength(1));
    show3dView(engine, { bounds: BOUNDS, walking: true });
    const walking = await screen.findByRole("region", { name: "Walking" }, { timeout: DIALOG_TIMEOUT });
    // The keys are listened for from an effect, so the first press can come before it: press until heard.
    await waitFor(() => {
      fireEvent.keyDown(document.body, { key: "w", code: "KeyW" });
      fireEvent.keyUp(document.body, { key: "w", code: "KeyW" });
      const kinds = engine.callsOf("input.key").map((c) => (c.params as { kind: string }).kind);
      expect(kinds.slice(-2)).toEqual(["down", "up"]);
    });
    await userEvent.click(within(walking).getByRole("button", { name: "Leave" }));
    await waitFor(() => expect(engine.callsOf("view3d.walk")).toHaveLength(2));
    show3dView(engine, { bounds: BOUNDS });
    await waitFor(() => expect(screen.queryByRole("region", { name: "Walking" })).toBeNull());
  });

  it("goes inside from beside the switch of the views, and out again", async () => {
    const { engine } = await open({ objects: 3 });
    const ways = await screen.findByRole("group", { name: "How to move in 3D" });
    const way = (name: string) => within(ways).getByRole("button", { name });
    expect(way("Camera").getAttribute("aria-pressed")).toBe("true");
    await userEvent.click(way("Walk inside"));
    await waitFor(() => expect(paramsOf(engine, "view3d.walk")).toEqual([{ on: true }]));
    show3dView(engine, { bounds: BOUNDS, objects: 3, walking: true });
    await waitFor(() => expect(way("Walk inside").getAttribute("aria-pressed")).toBe("true"));
    await userEvent.click(way("Camera"));
    await waitFor(() => expect(paramsOf(engine, "view3d.walk")).toEqual([{ on: true }, { on: false }]));
  });

  it.each([
    [1366, 900, false],
    [1366, 768, false],
    [1366, 768, true],
    [1280, 720, false],
    [1280, 720, true],
    [1280, 620, true],
    [844, 390, false],
    [667, 375, true],
    [390, 800, false],
    [390, 800, true],
  ])("lays no control over another in a window of %i x %i (timeline: %s)", async (wide, high, timeline) => {
    localStorage.removeItem("bidcad:onboarding");
    if (timeline)
      localStorage.setItem(TIMELINE_STORAGE_KEY, JSON.stringify({ version: 1, state: { open: true } }));
    const engine = threeEngine();
    await renderWithEngine(engine, {}, high);
    await page.viewport(wide, high);
    show3dView(engine, { bounds: BOUNDS, objects: 3 });
    await screen.findByTestId("view3d-overlay", {}, { timeout: DIALOG_TIMEOUT });
    if (timeline) await screen.findByRole("region", { name: "Timeline" }, { timeout: DIALOG_TIMEOUT });
    // While the first-time card is read, and after it.
    const read = await screen.findByRole("button", { name: "Got it" });
    await waitFor(() => expect(coveredControls()).toEqual([]));
    await userEvent.click(read);
    await waitFor(() => {
      expect(coveredControls()).toEqual([]);
      expect(screen.getByRole("button", { name: "Walk inside" })).toBeTruthy();
    });
    const more = screen.queryByRole("button", { name: "More tools" });
    if (high < 400 && more) {
      const tools = screen.getByRole("toolbar", { name: "3D view tools" });
      await waitFor(() => expect(tools.offsetHeight).toBeLessThan(70));
      await userEvent.click(more);
      await waitFor(() => expect(tools.offsetHeight).toBeLessThan(70));
      expect(within(tools).getByRole("button", { name: "Animation timeline" })).toBeTruthy();
      // The button that puts them away is whole: nothing lies over its corners.
      const away = screen.getByRole("button", { name: "Hide the 3D view tools" });
      const box = away.getBoundingClientRect();
      for (const y of [box.top + 3, box.bottom - 3])
        expect(away.contains(document.elementFromPoint(box.left + box.width / 2, y))).toBe(true);
    }
    if (high > 400) expect(screen.getByRole("group", { name: "Move the view" })).toBeTruthy();
  });

  it("keeps every tool inside a narrow window", async () => {
    const { toolbar } = await open({ walking: true });
    await page.viewport(360, 740);
    // The phone's corner status (layout tabs, coordinates) makes way for the 3D tools.
    await waitFor(() => expect(screen.queryByRole("tablist", { name: "Model and layouts" })).toBeNull());
    await waitFor(() => expect(toolbar.getBoundingClientRect().right).toBeLessThanOrEqual(360));
    for (const button of toolbar.querySelectorAll("button")) {
      const box = button.getBoundingClientRect();
      expect(box.left).toBeGreaterThanOrEqual(0);
      expect(box.right).toBeLessThanOrEqual(360);
      expect(box.bottom).toBeLessThanOrEqual(740);
      // Nothing lies over a tool: a press in its middle reaches it.
      const hit = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
      expect(button.contains(hit), button.getAttribute("aria-label") ?? "").toBe(true);
    }
    const hint = await screen.findByRole("region", { name: "How to walk" });
    expect(hint.getBoundingClientRect().bottom).toBeLessThanOrEqual(toolbar.getBoundingClientRect().top);
    expect(hint.getBoundingClientRect().right).toBeLessThanOrEqual(360);
  });
});
