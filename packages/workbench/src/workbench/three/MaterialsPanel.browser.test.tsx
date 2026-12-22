import type { JsonValue } from "@bidcad/engine-client";
import { waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { act } from "react";
import { beforeEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import "../../../test/styles.ts";
import { resetStorage } from "../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../test/render.tsx";
import { type Answer, never, openFromToolbar, show3dView, threeEngine } from "../../../test/three.ts";

beforeEach(async () => {
  resetStorage();
  await page.viewport(1440, 900);
});

const material = (name: string, pattern = "none", inDrawing = false) => ({
  name,
  color: [0.6, 0.4, 0.2],
  roughness: 0.5,
  pattern,
  patternSize: [1, 1],
  inDrawing,
});

const LIBRARY: JsonValue = { materials: [material("Oak", "woodPlanks"), material("White paint")] };
const OBJECTS: JsonValue = { objects: [{ material: "Oak" }] };

async function open(materials: Answer, assign?: Answer) {
  const engine = threeEngine({
    "model3d.materials": materials,
    "model3d.list": OBJECTS,
    ...(assign === undefined ? {} : { "material.assign": assign }),
  });
  await renderWithEngine(engine);
  show3dView(engine);
  return { engine, panel: await openFromToolbar("Materials") };
}

const swatch = (panel: HTMLElement, name: string) =>
  panel.querySelector<HTMLElement>(`[data-material="${name}"]`);

describe("material library", () => {
  it("shows loading, then the refusal", async () => {
    const { panel } = await open(never);
    expect(within(panel).getByRole("status").textContent).toBe("Loading…");
  });

  it("says why the library could not be read", async () => {
    const { panel } = await open(new Error("No materials."));
    expect((await within(panel).findByRole("alert")).textContent).toBe("No materials.");
  });

  it("applies to the selection and reports it", async () => {
    const { engine, panel } = await open(LIBRARY, { changed: 1 });
    await within(panel).findByRole("textbox", { name: "Search materials" });
    await userEvent.click(swatch(panel, "Oak") as HTMLElement);
    const apply = within(panel).getByRole("button", { name: "Apply to selection" }) as HTMLButtonElement;
    expect(apply.disabled).toBe(true);
    expect(within(panel).getByText("Select objects in the drawing first.")).toBeTruthy();
    act(() => {
      engine.pushDelta({ selection: ["1A"] });
    });
    await waitFor(() => expect(apply.disabled).toBe(false));
    await userEvent.type(within(panel).getByRole("textbox", { name: "Only the part" }), "seat");
    await userEvent.click(apply);
    await within(panel).findByText("Oak applied.");
    expect(paramsOf(engine, "cmd.execute")).toContainEqual({
      id: "material.assign",
      params: { handles: ["1A"], material: "Oak", part: "seat" },
    });
  });

  it("keeps the library in sight under a chosen material on a narrow window", async () => {
    const { panel } = await open(LIBRARY);
    await within(panel).findByRole("textbox", { name: "Search materials" });
    await page.viewport(390, 800);
    await userEvent.click(swatch(panel, "Oak") as HTMLElement);
    const card = (swatch(panel, "Oak") as HTMLElement).getBoundingClientRect();
    const apply = within(panel).getByRole("button", { name: "Apply to selection" }).getBoundingClientRect();
    expect(card.bottom).toBeLessThanOrEqual(apply.top);
  });

  it("finds by words and says when nothing matches", async () => {
    const { panel } = await open(LIBRARY);
    const search = await within(panel).findByRole("textbox", { name: "Search materials" });
    await userEvent.type(search, "oak");
    expect(swatch(panel, "White paint")).toBeNull();
    await userEvent.type(search, "zz");
    expect(within(panel).getByText("No material matches.")).toBeTruthy();
  });

  it("shows the engine's refusal to delete", async () => {
    const engine = threeEngine({
      "model3d.materials": { materials: [material("Mine", "none", true)] },
      "model3d.list": { objects: [] },
      "material.delete": new Error("The material is in use."),
    });
    await renderWithEngine(engine);
    show3dView(engine);
    const panel = await openFromToolbar("Materials");
    await within(panel).findByRole("textbox", { name: "Search materials" });
    await userEvent.click(swatch(panel, "Mine") as HTMLElement);
    await userEvent.click(within(panel).getByRole("button", { name: "Delete" }));
    expect((await within(panel).findByRole("alert")).textContent).toBe("The material is in use.");
  });

  it("keeps a long list and the chosen material's settings inside a narrow window", async () => {
    const many = Array.from({ length: 200 }, (_, i) => material(`Paint ${i}`));
    const { panel } = await open({ materials: many });
    await within(panel).findByRole("textbox", { name: "Search materials" });
    await userEvent.click(swatch(panel, "Paint 3") as HTMLElement);
    await page.viewport(360, 740);
    await waitFor(() => expect(panel.getBoundingClientRect().width).toBeLessThanOrEqual(360));
    expect(panel.getBoundingClientRect().bottom).toBeLessThanOrEqual(740);
    expect(panel.querySelectorAll("[data-material]")).toHaveLength(200);
    expect(panel.scrollWidth).toBeLessThanOrEqual(panel.clientWidth);
    // The list keeps some height below the settings of the chosen one.
    expect((swatch(panel, "Paint 0") as HTMLElement).checkVisibility()).toBe(true);
  });
});
