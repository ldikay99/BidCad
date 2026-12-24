import type { JsonValue } from "@bidcad/engine-client";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import "../../../../test/styles.ts";
import { doc } from "../../../../test/engine.ts";
import { DIALOG_TIMEOUT, resetStorage } from "../../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../../test/render.tsx";
import { type Answer, threeEngine } from "../../../../test/three.ts";

beforeEach(async () => {
  resetStorage();
  await page.viewport(1440, 900);
});

const WALL: JsonValue = {
  handle: "1A",
  name: "North wall",
  category: "wall",
  material: "White paint",
  parts: {},
  min: [0, 0, 0],
  shape: {
    type: "wall",
    height: 2700,
    thickness: 200,
    openings: [{ kind: "door", width: 900, height: 2100, sill: 0, offset: 500 }],
  },
};

async function select(get: Answer, extra: Record<string, Answer> = {}) {
  const engine = threeEngine({
    "model3d.get": get,
    "model3d.materials": { materials: [{ name: "White paint" }, { name: "Brick" }] },
    level: { levels: [{ name: "Ground", elevation: 0, height: 3000 }], current: "Ground" },
    ...extra,
  });
  await renderWithEngine(engine);
  act(() => {
    engine.pushDelta({ selection: ["1A"] });
  });
  return engine;
}

const group = () => screen.findByRole("region", { name: "3D object" }, { timeout: DIALOG_TIMEOUT });

describe("3D object properties", () => {
  it("shows the wall with its doors and changes it through commands", async () => {
    const engine = await select({ objects: [WALL] }, { "model3d.set": {}, "opening.edit": {} });
    const panel = await group();
    const name = within(panel).getByRole("textbox", { name: "Name" }) as HTMLInputElement;
    expect(name.value).toBe("North wall");
    const thickness = within(panel).getByRole("textbox", { name: "Thickness (m)" });
    expect((thickness as HTMLInputElement).value).toBe("0.2");
    await userEvent.clear(thickness);
    await userEvent.type(thickness, "0.3{Enter}");
    await waitFor(() =>
      expect(paramsOf(engine, "cmd.execute")).toContainEqual({
        id: "model3d.set",
        params: { handles: ["1A"], patch: { shape: { thickness: 300 } } },
      }),
    );
    await userEvent.click(within(panel).getByRole("button", { name: /^Door 1/ }));
    await userEvent.click(within(panel).getByRole("button", { name: "Flip hinge" }));
    await waitFor(() =>
      expect(paramsOf(engine, "cmd.execute")).toContainEqual({
        id: "opening.edit",
        params: { wall: "1A", index: 0, flipHinge: true },
      }),
    );
  });

  it("opens each part with a slider, and all of a storey at once", async () => {
    const part = (n: number, name: string, share: number) => ({
      part: n,
      name,
      kind: "leaf",
      opening: 0,
      of: "doubleDoor",
      mark: "D1",
      share,
      least: 0,
      next: "open",
      moves: [{ way: "turns", degrees: 90 }],
    });
    const engine = await select(
      { objects: [WALL] },
      {
        "model3d.parts": {
          objects: [
            { object: "1A", name: "", parts: [part(0, "active leaf", 0.25), part(1, "second leaf", 0)] },
          ],
          count: 1,
        },
        "model3d.open": {},
      },
    );
    const parts = await screen.findByRole(
      "region",
      { name: "Opens and closes" },
      { timeout: DIALOG_TIMEOUT },
    );
    const slider = within(parts).getByRole("slider", { name: "How far open: First leaf · D1" });
    expect(slider.getAttribute("aria-valuetext")).toBe("25%");
    slider.focus();
    await userEvent.keyboard("{End}");
    const sent = (params: JsonValue) =>
      waitFor(() => expect(paramsOf(engine, "cmd.execute")).toContainEqual({ id: "model3d.open", params }));
    await sent({ object: "1A", part: 0, share: 1 });
    await userEvent.click(within(parts).getByRole("button", { name: "Open all" }));
    await sent({ handles: ["1A"], share: 1 });
    await userEvent.click(within(parts).getByRole("combobox", { name: "All of it in" }));
    await userEvent.click(await screen.findByRole("option", { name: "The storey Ground" }));
    await userEvent.click(within(parts).getByRole("button", { name: "Close all" }));
    await sent({ level: "Ground", share: 0 });
  });

  it("shows how open a part is when it was opened and closed again at once", async () => {
    // Both changes are done before the parts are asked for again: the answer is the one from before.
    const leaf = { part: 0, name: "active leaf", kind: "leaf", mark: "", share: 0, least: 0 };
    const engine = await select(
      { objects: [WALL] },
      { "model3d.parts": { objects: [{ object: "1A", parts: [leaf] }], count: 1 }, "model3d.open": {} },
    );
    const slider = await screen.findByRole(
      "slider",
      { name: "How far open: First leaf" },
      { timeout: DIALOG_TIMEOUT },
    );
    slider.focus();
    await userEvent.keyboard("{End}");
    expect(slider.getAttribute("aria-valuetext")).toBe("100%");
    await userEvent.click(screen.getByRole("button", { name: "Close all" }));
    act(() => {
      engine.pushDelta({ docs: [doc(0, "Drawing1", { revision: 99 })], activeDoc: 0 });
    });
    await waitFor(() => expect(slider.getAttribute("aria-valuetext")).toBe("0%"));
  });

  it("shows the engine's refusal of an opening", async () => {
    await select({ objects: [WALL] }, { "opening.remove": new Error("The wall is locked.") });
    const panel = await group();
    await userEvent.click(within(panel).getByRole("button", { name: "Delete Door 1" }));
    expect((await within(panel).findByRole("alert")).textContent).toBe("The wall is locked.");
  });

  it("shows the options of a component by their words", async () => {
    const person: JsonValue = {
      handle: "1A",
      name: "Person",
      category: "generic",
      material: "",
      parts: {},
      min: [0, 0, 0],
      shape: {
        type: "component",
        id: "person.walking",
        params: { w: 500, d: 900, h: 1700, hair: 1, seed: 3 },
      },
    };
    const engine = await select({ objects: [person] }, { "model3d.set": {} });
    const panel = await group();
    const hair = within(panel).getByRole("combobox", { name: "Hair" });
    expect(hair.textContent).toBe("Long");
    expect((within(panel).getByRole("textbox", { name: "Variant" }) as HTMLInputElement).value).toBe("3");
    await userEvent.click(hair);
    await userEvent.click(await screen.findByRole("option", { name: "Cap" }));
    await waitFor(() =>
      expect(paramsOf(engine, "cmd.execute")).toContainEqual({
        id: "model3d.set",
        params: { handles: ["1A"], patch: { shape: { params: { hair: 3 } } } },
      }),
    );
  });

  it("changes what letters say and how", async () => {
    const sign: JsonValue = {
      handle: "1A",
      name: "Text",
      category: "generic",
      material: "",
      parts: {},
      min: [0, 0, 0],
      shape: {
        type: "text",
        text: "OPEN\nALL DAY",
        font: "",
        bold: false,
        height: 400,
        depth: 80,
        spacing: 1,
        align: "center",
        radius: 0,
      },
    };
    const fonts = { stroke: "BidCad Stroke", registered: ["liberation serif"], system: [] };
    const engine = await select({ objects: [sign] }, { "model3d.set": {}, "fonts.list": fonts });
    const panel = await group();
    const text = within(panel).getByRole("textbox", { name: "Text" }) as HTMLInputElement;
    expect(text.value).toBe("OPEN\\nALL DAY");
    const sent = (shape: JsonValue) =>
      waitFor(() =>
        expect(paramsOf(engine, "cmd.execute")).toContainEqual({
          id: "model3d.set",
          params: { handles: ["1A"], patch: { shape } },
        }),
      );
    await userEvent.clear(text);
    await userEvent.type(text, "CLOSED\\nTODAY{Enter}");
    await sent({ text: "CLOSED\nTODAY" });
    await userEvent.click(within(panel).getByRole("combobox", { name: "Font" }));
    await userEvent.click(await screen.findByRole("option", { name: "liberation serif" }));
    await sent({ font: "liberation serif" });
    await userEvent.click(within(panel).getByRole("combobox", { name: "Bold" }));
    await userEvent.click(await screen.findByRole("option", { name: "Yes" }));
    await sent({ bold: true });
    // A round front may curve the other way: below zero.
    const radius = within(panel).getByRole("textbox", { name: "Radius (m)" });
    await userEvent.clear(radius);
    await userEvent.type(radius, "-4{Enter}");
    await sent({ radius: -4000 });
  });

  it("changes the rule of a building", async () => {
    const tower: JsonValue = {
      handle: "1A",
      name: "Building",
      category: "generic",
      material: "Brick",
      parts: {},
      min: [0, 0, 0],
      shape: {
        type: "building",
        tiers: [{ floors: 12, inset: 0 }],
        floorHeight: 3400,
        groundHeight: 4500,
        bay: 3000,
        front: "windows",
        ground: "shops",
        bands: "tiers",
        parapet: 1000,
        lit: 0.3,
        awnings: 0.35,
        seed: 1,
        age: 0,
        simple: false,
      },
    };
    const engine = await select({ objects: [tower] }, { "model3d.set": {} });
    const panel = await group();
    const sent = (shape: JsonValue) =>
      waitFor(() =>
        expect(paramsOf(engine, "cmd.execute")).toContainEqual({
          id: "model3d.set",
          params: { handles: ["1A"], patch: { shape } },
        }),
      );
    const type = async (name: string, text: string) => {
      const box = within(panel).getByRole("textbox", { name });
      await userEvent.clear(box);
      await userEvent.type(box, `${text}{Enter}`);
    };
    await type("Storeys", "20");
    await sent({ tiers: [{ floors: 20 }] });
    await type("Share of lit windows", "0");
    await sent({ lit: 0 });
    await type("Share of shops with an awning", "0.5");
    await sent({ awnings: 0.5 });
    await type("Age, 0 to 1", "0.8");
    await sent({ age: 0.8 });
    await type("Window spacing (m), 0 for the usual one", "2.5");
    await sent({ bay: 2500 });
    await userEvent.click(within(panel).getByRole("combobox", { name: "Fronts" }));
    await userEvent.click(await screen.findByRole("option", { name: "Curtain wall" }));
    await sent({ front: "curtain" });
    await userEvent.click(within(panel).getByRole("combobox", { name: "Detail" }));
    await userEvent.click(await screen.findByRole("option", { name: "Simple, for far away" }));
    await sent({ simple: true });
  });

  it("adds nothing when the selection holds no 3D object", async () => {
    const engine = await select(new Error("Nothing 3D is selected."));
    await waitFor(() =>
      expect((paramsOf(engine, "cmd.execute") as { id: string }[]).some((c) => c.id === "model3d.get")).toBe(
        true,
      ),
    );
    expect(screen.queryByRole("region", { name: "3D object" })).toBeNull();
  });
});
