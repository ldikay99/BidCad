import { fakeCamera3d } from "@bidcad/engine-client/testing";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import "../../../test/styles.ts";
import { DIALOG_TIMEOUT, resetStorage } from "../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../test/render.tsx";
import { show3dView, threeEngine } from "../../../test/three.ts";

beforeEach(async () => {
  resetStorage();
  await page.viewport(1440, 900);
});

const BOUNDS = { min: { x: 0, y: 0, z: 0 }, max: { x: 6, y: 4, z: 3 } };

async function open(over: Parameters<typeof show3dView>[1] = {}) {
  const engine = threeEngine();
  await renderWithEngine(engine);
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
    await userEvent.click(within(walking).getByRole("button", { name: "Go back outside" }));
    await waitFor(() => expect(engine.callsOf("view3d.walk")).toHaveLength(2));
    show3dView(engine, { bounds: BOUNDS });
    await waitFor(() => expect(screen.queryByRole("region", { name: "Walking" })).toBeNull());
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
    const pad = await screen.findByRole("group", { name: "Walk controls" });
    expect(pad.getBoundingClientRect().bottom).toBeLessThanOrEqual(toolbar.getBoundingClientRect().top);
  });
});
