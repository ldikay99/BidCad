import type { JsonValue } from "@bidcad/engine-client";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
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

const LIBRARY: JsonValue = {
  components: [
    { id: "chair.dining", name: "Dining chair", group: "dining", size: [450, 500, 900] },
    { id: "sofa.three", name: "Sofa, three seats", group: "living", size: [2100, 900, 850] },
  ],
};

async function open(components: Answer, extra: Record<string, Answer> = {}) {
  const engine = threeEngine({ "model3d.components": components, ...extra });
  await renderWithEngine(engine);
  show3dView(engine);
  return { engine, panel: await openFromToolbar("Components") };
}

const item = (panel: HTMLElement, id: string) => panel.querySelector<HTMLElement>(`[data-component="${id}"]`);

describe("component library", () => {
  it("loads, then finds by words and says when nothing matches", async () => {
    const { panel } = await open(LIBRARY);
    const search = await within(panel).findByRole("textbox", { name: "Search components" });
    await userEvent.type(search, "din cha");
    expect(item(panel, "chair.dining")).toBeTruthy();
    expect(item(panel, "sofa.three")).toBeNull();
    await userEvent.clear(search);
    await userEvent.type(search, "zzz");
    expect(within(panel).getByText("No component matches.")).toBeTruthy();
  });

  it("places the chosen one with the command", async () => {
    const { engine, panel } = await open(LIBRARY);
    await within(panel).findByRole("textbox", { name: "Search components" });
    await userEvent.click(item(panel, "sofa.three") as HTMLElement);
    expect((within(panel).getByRole("textbox", { name: "Width (m)" }) as HTMLInputElement).value).toBe("2.1");
    // A busy engine: the component is named without waiting, so that a quick click finds it.
    engine.handle("cmd.start", () => new Promise(() => undefined));
    await userEvent.click(within(panel).getByRole("button", { name: "Place in the drawing" }));
    await waitFor(() => expect(paramsOf(engine, "cmd.line")).toEqual([{ text: "sofa.three" }]));
    expect(paramsOf(engine, "cmd.start")).toEqual([{ name: "component" }]);
  });

  it("offers the choices of a component and gives them to what is placed", async () => {
    const signal = {
      id: "signal.pedestrian",
      name: "Pedestrian signal",
      group: "street",
      size: [450, 420, 2900],
      params: { w: 450, d: 420, h: 2900, light: 1 },
    };
    // What is placed shows up after the command.
    let asked = 0;
    const { engine, panel } = await open(
      { components: [signal] },
      {
        "model3d.list": () => ({ objects: asked++ === 0 ? [] : [{ handle: "2F" }] }),
        "model3d.set": {},
      },
    );
    await within(panel).findByRole("textbox", { name: "Search components" });
    await userEvent.click(item(panel, "signal.pedestrian") as HTMLElement);
    const light = within(panel).getByRole("combobox", { name: "Light that is on" });
    expect(light.textContent).toBe("Stop");
    await userEvent.click(light);
    await userEvent.click(await screen.findByRole("option", { name: "Walk" }));
    await userEvent.click(within(panel).getByRole("button", { name: "Place in the drawing" }));
    await waitFor(() =>
      expect(paramsOf(engine, "cmd.execute")).toContainEqual({
        id: "model3d.set",
        params: { handles: ["2F"], patch: { shape: { params: { light: 2 } } } },
      }),
    );
  });

  it("shows loading and the engine's refusal", async () => {
    const loading = await open(never);
    expect(within(loading.panel).getByRole("status").textContent).toBe("Loading…");
  });

  it("shows the refusal of the library", async () => {
    const { panel } = await open(new Error("No library."));
    expect((await within(panel).findByRole("alert")).textContent).toBe("No library.");
  });

  it("on a narrow window keeps the list in sight and closes to place", async () => {
    const { panel } = await open(LIBRARY);
    await within(panel).findByRole("textbox", { name: "Search components" });
    await page.viewport(390, 800);
    await userEvent.click(item(panel, "sofa.three") as HTMLElement);
    const card = (item(panel, "sofa.three") as HTMLElement).getBoundingClientRect();
    const place = within(panel).getByRole("button", { name: "Place in the drawing" });
    // The whole card of the chosen component is above the size fields.
    const width = within(panel).getByRole("textbox", { name: "Width (m)" }).getBoundingClientRect();
    expect(card.bottom).toBeLessThanOrEqual(width.top);
    await userEvent.click(place);
    // The sheet would cover the place to tap.
    await waitFor(() => expect(panel.isConnected).toBe(false));
  });

  it("scrolls a long list inside a narrow window", async () => {
    const many = Array.from({ length: 300 }, (_, i) => ({
      id: `c.${i}`,
      name: `Component ${i}`,
      group: "living",
      size: [1000, 1000, 1000],
    }));
    const { panel } = await open({ components: many });
    await within(panel).findByRole("textbox", { name: "Search components" });
    await page.viewport(360, 740);
    await waitFor(() => expect(panel.getBoundingClientRect().width).toBeLessThanOrEqual(360));
    expect(panel.getBoundingClientRect().bottom).toBeLessThanOrEqual(740);
    expect(panel.querySelectorAll("[data-component]")).toHaveLength(300);
    expect(panel.scrollWidth).toBeLessThanOrEqual(panel.clientWidth);
  });
});
