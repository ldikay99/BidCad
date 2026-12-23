import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import "../../../test/styles.ts";
import { DIALOG_TIMEOUT, resetStorage } from "../../../test/helpers.ts";
import { renderWithEngine } from "../../../test/render.tsx";
import { show3dView, threeEngine } from "../../../test/three.ts";
import { STORAGE_KEY, sanitize, UI_DEFAULTS } from "../../state/ui.ts";

beforeEach(async () => {
  resetStorage();
  await page.viewport(1440, 900);
});

const BOUNDS = { min: { x: 0, y: 0, z: 0 }, max: { x: 6, y: 4, z: 3 } };
const stored = () => JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}").state?.mode3d;

async function open(over: Parameters<typeof show3dView>[1] = {}) {
  const engine = threeEngine();
  await renderWithEngine(engine);
  const show = (more: Parameters<typeof show3dView>[1]) =>
    show3dView(engine, { bounds: BOUNDS, objects: 2, ...more });
  show(over);
  const toolbar = await screen.findByRole("toolbar", { name: "3D view tools" }, { timeout: DIALOG_TIMEOUT });
  const modes = within(toolbar).getByRole("radiogroup", { name: "3D view mode" });
  return { engine, toolbar, modes, show };
}
const asked = (engine: ReturnType<typeof threeEngine>) =>
  engine
    .callsOf("cmd.execute")
    .map((c) => c.params as { id: string; params: unknown })
    .filter((c) => c.id === "view3d.mode")
    .map((c) => c.params);

describe("the modes of the 3D view", () => {
  it("chooses one of four with the mouse and the keys, and remembers it", async () => {
    const { engine, modes, show } = await open();
    const names = within(modes)
      .getAllByRole("radio")
      .map((r) => r.getAttribute("aria-label"));
    expect(names).toEqual(["Wireframe", "Solid", "Materials", "Rendered"]);
    expect(within(modes).getByRole("radio", { name: "Materials", checked: true })).toBeTruthy();
    await userEvent.click(within(modes).getByRole("radio", { name: "Solid" }));
    await waitFor(() => expect(asked(engine)).toEqual([{ mode: "solid" }]));
    act(() => show({ mode: "solid", style: "flat" }));
    await waitFor(() => expect(stored()).toMatchObject({ mode: "solid", solid: "flat" }));
    within(modes).getByRole("radio", { name: "Solid" }).focus();
    // The key stays down until the focus has moved, as with a real finger.
    await userEvent.keyboard("{ArrowLeft>}");
    await waitFor(() => expect(asked(engine).at(-1)).toEqual({ mode: "wireframe" }));
    await userEvent.keyboard("{/ArrowLeft}");
  });

  it("tells a new engine the mode and the looks of last time", async () => {
    const mode3d = { ...UI_DEFAULTS.mode3d, mode: "wireframe", wireframe: "visibleLines" };
    localStorage.setItem(STORAGE_KEY, JSON.stringify({ state: { mode3d }, version: 1 }));
    const engine = threeEngine();
    await renderWithEngine(engine);
    await waitFor(() =>
      expect(asked(engine)).toEqual([
        { style: "visibleLines", show: false },
        { mode: "wireframe", show: false },
      ]),
    );
  });

  it("offers in each mode only what it shows", async () => {
    const { toolbar, show } = await open({ mode: "wireframe", style: "wireframe" });
    const looks = async () => {
      await userEvent.click(within(toolbar).getByRole("button", { name: "Visual style" }));
      const group = await screen.findByRole("radiogroup", { name: "Visual style" });
      const names = within(group)
        .getAllByRole("radio")
        .map((r) => r.getAttribute("aria-label"));
      await userEvent.keyboard("{Escape}");
      return names;
    };
    expect(await looks()).toEqual(["Hidden lines faint", "Hidden lines gone", "Lines on paper"]);
    await userEvent.click(within(toolbar).getByRole("button", { name: "Sun and shadows" }));
    expect(await screen.findByText("The sun shows in the modes Materials and Rendered.")).toBeTruthy();
    expect(screen.queryByRole("checkbox", { name: "Shadows" })).toBeNull();
    await userEvent.keyboard("{Escape}");
    act(() => show({ mode: "solid", style: "flat" }));
    expect(await looks()).toEqual(["Flat colours", "X-ray"]);
    act(() => show({ mode: "materials", style: "shaded" }));
    expect(await looks()).toEqual(["Shaded", "Shaded with edges", "White model"]);
    act(() => show({ mode: "rendered", style: "shaded" }));
    await waitFor(() => expect(within(toolbar).queryByRole("button", { name: "Visual style" })).toBeNull());
    expect(within(toolbar).queryByRole("button", { name: "Cut the model" })).toBeNull();
  });

  it("says that a cut model has no realistic picture", async () => {
    const normal = { x: 0, y: 0, z: 1 };
    const { toolbar } = await open({
      mode: "rendered",
      sectionPlane: { point: { x: 0, y: 0, z: 1.5 }, normal },
    });
    expect(await screen.findByText(/A cut model has no realistic picture/)).toBeTruthy();
    // The way out is offered.
    expect(within(toolbar).getByRole("button", { name: "Cut the model" })).toBeTruthy();
  });

  it("keeps the four inside a narrow window", async () => {
    const { modes } = await open();
    await page.viewport(360, 700);
    await waitFor(() => {
      for (const r of within(modes).getAllByRole("radio")) {
        const b = r.getBoundingClientRect();
        expect(b.left >= 0 && b.right <= 360 && b.width >= 24).toBe(true);
      }
    });
  });
});

it("takes only modes and looks there are from the stored preferences", () => {
  expect(sanitize({ mode3d: { mode: "rendered", solid: "xRay", wireframe: "shaded" } }).mode3d).toEqual({
    mode: "rendered",
    wireframe: "wireframe",
    solid: "xRay",
    materials: "shaded",
  });
  expect(sanitize({ mode3d: { mode: "x" } }).mode3d?.mode).toBe("materials");
  expect(sanitize({ mode3d: 3 }).mode3d).toBeUndefined();
});
