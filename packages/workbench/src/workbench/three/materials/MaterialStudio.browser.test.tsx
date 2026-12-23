import type { JsonValue, MaterialPictureRequest } from "@bidcad/engine-client";
import { fireEvent, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { page } from "vitest/browser";
import "../../../../test/styles.ts";
import { resetStorage } from "../../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../../test/render.tsx";
import { openFromToolbar, show3dView, threeEngine } from "../../../../test/three.ts";
import { setMaterialPictures } from "./pictures.ts";

type Raw = Record<string, JsonValue>;

const material = (name: string, layers: JsonValue[] = [], more: Raw = {}): Raw => ({
  name,
  color: [0.6, 0.4, 0.2],
  roughness: 0.5,
  pattern: "none",
  patternSize: [1, 1],
  inDrawing: true,
  ...(layers.length === 0 ? {} : { layers }),
  ...more,
});

const KINDS: JsonValue = {
  most: 6,
  kinds: [
    {
      kind: "moss",
      about: "",
      amount: 0.5,
      scale: 0.2,
      scaleFrom: 0.02,
      scaleTo: 2,
      blend: "mix",
      space: "object",
      color: [0.1, 0.2, 0.05],
      roughness: 0.9,
      height: 0.01,
    },
    {
      kind: "ripples",
      about: "",
      amount: 0.5,
      scale: 0.5,
      scaleFrom: 0.05,
      scaleTo: 10,
      blend: "mix",
      space: "world",
      speed: 1,
    },
  ],
  masks: [
    { by: "none", from: 0, to: 1 },
    { by: "height", from: 0, to: 1 },
  ],
  blends: ["mix", "multiply", "screen", "add"],
};

const picture = vi.fn(async (_key: string, r: MaterialPictureRequest) =>
  createImageBitmap(new ImageData(r.side, r.side)),
);

beforeEach(async () => {
  resetStorage();
  picture.mockClear();
  setMaterialPictures({ picture });
  await page.viewport(1440, 900);
});
afterEach(() => setMaterialPictures(null));

/** An engine that keeps one material, "Wall", and does what the commands say to its layers. */
async function open(layers: JsonValue[]) {
  let wall = material("Wall", layers);
  const own = (p: Record<string, unknown>) => {
    const { name: _n, layer: _l, to: _t, ...fields } = p;
    return fields as Raw;
  };
  const list = () => (Array.isArray(wall.layers) ? [...wall.layers] : []) as Raw[];
  const put = (all: Raw[]) => {
    wall = { ...wall, layers: all };
    return { material: wall };
  };
  const engine = threeEngine({
    "model3d.materials": () => ({
      materials: [wall, material("Mossy", [{ kind: "moss", amount: 0.9 }], { inDrawing: false })],
    }),
    "model3d.list": { objects: [] },
    "material.layer.kinds": KINDS,
    "material.layer.add": (p) => put([...list(), own(p)]),
    "material.layer.set": (p) => put(list().map((l, i) => (i === p.layer ? { ...l, ...own(p) } : l))),
    "material.layer.remove": (p) => put(list().filter((_, i) => i !== p.layer)),
    "material.layer.move": (p) => {
      const all = list();
      all.splice(p.to as number, 0, ...all.splice(p.layer as number, 1));
      return put(all);
    },
    "material.edit": (p) => {
      wall = { ...wall, ...own(p) };
      return { material: wall };
    },
    "material.describe": (p) => {
      wall = material(String(p.name), [{ kind: "moss" }]);
      return { material: wall, understood: ["brick"], unknown: ["purring"], inDrawing: true };
    },
  });
  await renderWithEngine(engine);
  show3dView(engine);
  const panel = await openFromToolbar("Materials");
  const search = await within(panel).findByRole("textbox", { name: "Search materials" });
  return { engine, panel, search };
}

async function studio(layers: JsonValue[]) {
  const all = await open(layers);
  await userEvent.click(all.panel.querySelector('[data-material="Wall"]') as HTMLElement);
  await userEvent.click(within(all.panel).getByRole("button", { name: "Layers and finish…" }));
  await within(all.panel).findByRole("combobox", { name: "Add a layer" });
  return all;
}

const rows = (panel: HTMLElement) =>
  [...panel.querySelectorAll<HTMLElement>("[data-layer]")].map((r) => r.dataset.layer);
const row = (panel: HTMLElement, kind: string) =>
  within(panel.querySelector(`[data-layer="${kind}"]`) as HTMLElement);
const ran = (engine: Parameters<typeof paramsOf>[0], id: string) =>
  paramsOf(engine, "cmd.execute")
    .filter((c) => (c as { id: string }).id === id)
    .map((c) => (c as { params: unknown }).params);

describe("the layers of a material", () => {
  it("adds a layer and shows the picture with it", async () => {
    const { engine, panel } = await studio([]);
    expect(within(panel).getByText("No layers yet: add one, or take a ready-made look.")).toBeTruthy();
    await userEvent.click(within(panel).getByRole("combobox", { name: "Add a layer" }));
    await userEvent.click(await within(document.body).findByRole("option", { name: "Moss" }));
    await waitFor(() => expect(rows(panel)).toEqual(["moss"]));
    expect(ran(engine, "material.layer.add")).toEqual([{ name: "Wall", kind: "moss" }]);
    await waitFor(() =>
      expect(picture.mock.lastCall?.[1].material).toMatchObject({ layers: [{ kind: "moss" }] }),
    );
  });

  it("follows a slider in the picture and changes the drawing once, at the end", async () => {
    const { engine, panel } = await studio([{ kind: "moss", amount: 0.5 }]);
    const amount = row(panel, "moss").getByRole("slider", { name: "Amount of Moss" });
    fireEvent.keyDown(amount, { key: "ArrowRight" });
    await waitFor(() => expect(ran(engine, "material.layer.set")).toHaveLength(1));
    expect(ran(engine, "material.layer.set")[0]).toEqual({ name: "Wall", layer: 0, amount: 0.51 });
    await waitFor(() =>
      expect(picture.mock.lastCall?.[1].material).toMatchObject({ layers: [{ kind: "moss", amount: 0.51 }] }),
    );
  });

  it("lists the top layer first, and reorders, switches off and removes", async () => {
    const { engine, panel } = await studio([{ kind: "moss" }, { kind: "ripples" }]);
    expect(rows(panel)).toEqual(["ripples", "moss"]);
    await userEvent.click(row(panel, "moss").getByRole("button", { name: "Move up" }));
    await waitFor(() => expect(rows(panel)).toEqual(["moss", "ripples"]));
    expect(ran(engine, "material.layer.move")).toEqual([{ name: "Wall", layer: 0, to: 1 }]);
    await userEvent.click(row(panel, "moss").getByRole("checkbox", { name: "Moss" }));
    await waitFor(() => expect(ran(engine, "material.layer.set").at(-1)).toMatchObject({ on: false }));
    await userEvent.click(row(panel, "ripples").getByRole("button", { name: "Remove Ripples" }));
    await waitFor(() => expect(rows(panel)).toEqual(["moss"]));
  });

  it("reorders by dragging", async () => {
    const { engine, panel } = await studio([{ kind: "moss" }, { kind: "ripples" }]);
    const item = (kind: string) => panel.querySelector(`[data-layer="${kind}"]`) as HTMLElement;
    const data = new DataTransfer();
    fireEvent.dragStart(item("ripples").querySelector("[draggable]") as HTMLElement, { dataTransfer: data });
    fireEvent.dragOver(item("moss"), { dataTransfer: data });
    fireEvent.drop(item("moss"), { dataTransfer: data });
    await waitFor(() => expect(rows(panel)).toEqual(["moss", "ripples"]));
    expect(ran(engine, "material.layer.move")).toEqual([{ name: "Wall", layer: 1, to: 0 }]);
  });

  it("keeps the rest under More, with speed only for what moves", async () => {
    const { engine, panel } = await studio([{ kind: "moss" }, { kind: "ripples" }]);
    const moss = row(panel, "moss");
    expect(moss.queryByRole("slider", { name: "Roughness of Moss" })).toBeNull();
    await userEvent.click(moss.getByRole("button", { name: "More" }));
    expect(moss.getByRole("slider", { name: "Roughness of Moss" })).toBeTruthy();
    expect(moss.queryByRole("slider", { name: "Speed of Moss" })).toBeNull();
    await userEvent.click(moss.getByRole("combobox", { name: "Where" }));
    await userEvent.click(await within(document.body).findByRole("option", { name: "By height" }));
    await waitFor(() =>
      expect(ran(engine, "material.layer.set").at(-1)).toEqual({
        name: "Wall",
        layer: 0,
        mask: { by: "height" },
      }),
    );
    await userEvent.click(row(panel, "ripples").getByRole("button", { name: "More" }));
    expect(row(panel, "ripples").getByRole("slider", { name: "Speed of Ripples" })).toBeTruthy();
  });

  it("takes a ready-made look, compares with how it was and goes back to it", async () => {
    const { engine, panel } = await studio([{ kind: "ripples", amount: 0.3 }]);
    await userEvent.click(within(panel).getByRole("button", { name: "Ready-made looks" }));
    const look = await waitFor(() => {
      const found = document.querySelector<HTMLElement>('[data-look="Mossy"]');
      if (found === null) throw new Error("no look yet");
      return found;
    });
    await userEvent.click(look);
    await waitFor(() => expect(rows(panel)).toEqual(["moss"]));
    await userEvent.click(within(panel).getByRole("button", { name: "As it was" }));
    await waitFor(() =>
      expect(picture.mock.lastCall?.[1].material).toMatchObject({ layers: [{ kind: "ripples" }] }),
    );
    await userEvent.click(within(panel).getByRole("button", { name: "Reset" }));
    await waitFor(() => expect(rows(panel)).toEqual(["ripples"]));
    expect(ran(engine, "material.edit").at(-1)).toMatchObject({
      name: "Wall",
      sheen: 0,
      layers: [{ kind: "ripples", amount: 0.3 }],
    });
  });

  it("asks for pictures of other moments only when something moves", async () => {
    const { panel } = await studio([{ kind: "moss" }]);
    await waitFor(() => expect(picture).toHaveBeenCalled());
    expect(picture.mock.calls.every(([, r]) => !r.time)).toBe(true);
    await userEvent.click(within(panel).getByRole("combobox", { name: "Add a layer" }));
    await userEvent.click(await within(document.body).findByRole("option", { name: "Ripples" }));
    await waitFor(() => expect(picture.mock.calls.some(([, r]) => (r.time ?? 0) > 0)).toBe(true));
  });

  it("makes a material from the words of the search and says which it did not know", async () => {
    const { engine, panel, search } = await open([]);
    await userEvent.type(search, "purring brick");
    await userEvent.click(within(panel).getByRole("button", { name: "Make “purring brick”" }));
    await within(panel).findByText("Not understood: purring");
    expect(ran(engine, "material.describe")).toEqual([{ text: "purring brick", name: "purring brick" }]);
    expect(within(panel).getByRole("button", { name: "Layers and finish…" })).toBeTruthy();
  });

  it("keeps the picture in sight while a slider further down is used", async () => {
    const { panel } = await studio([{ kind: "moss" }, { kind: "ripples" }, { kind: "moss" }]);
    await page.viewport(1366, 768);
    const last = within(panel).getAllByRole("slider").at(-1);
    last?.scrollIntoView({ block: "end" });
    const box = () =>
      within(panel)
        .getByRole("img", { name: /^Picture of/ })
        .getBoundingClientRect();
    await waitFor(() => expect(box().top).toBeGreaterThanOrEqual(panel.getBoundingClientRect().top));
    expect(box().height).toBeGreaterThan(120);
    expect(last?.getBoundingClientRect().top).toBeGreaterThan(box().bottom);
  });

  it("fits a phone", async () => {
    const { panel } = await studio([{ kind: "moss" }, { kind: "ripples" }]);
    await userEvent.click(row(panel, "moss").getByRole("button", { name: "More" }));
    await page.viewport(360, 740);
    await waitFor(() => expect(panel.getBoundingClientRect().width).toBeLessThanOrEqual(360));
    expect(panel.getBoundingClientRect().bottom).toBeLessThanOrEqual(740);
    expect(panel.scrollWidth).toBeLessThanOrEqual(panel.clientWidth);
    for (const e of panel.querySelectorAll("button, [role=slider]"))
      expect(e.getBoundingClientRect().right).toBeLessThanOrEqual(360);
  });
});
