import type { JsonValue } from "@bidcad/engine-client";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import "../../../test/styles.ts";
import { DIALOG_TIMEOUT, resetStorage } from "../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../test/render.tsx";
import { LAYERS_CHANGED, layer, tablesOf } from "../../../test/tables.ts";
import { type Answer, never, threeEngine } from "../../../test/three.ts";

beforeEach(async () => {
  resetStorage();
  await page.viewport(1440, 900);
});

const FOUND: JsonValue = {
  counts: { walls: 9, doors: 3, windows: 4, sofas: 1, "kitchen units": 3 },
  rooms: [{ name: "Kitchen", area: 12.5, at: [2000, 1500] }],
  plans: [{ title: "Ground floor", walls: 9, rooms: 1 }],
  assumptions: ["Walls are 2.7 m high."],
  warnings: ["One wall has no end."],
  doubtful: [{ name: "Chair?", doubt: "It may be a table.", sources: ["5A"], at: [1, 1] }],
  leftOut: [{ handle: "7C", what: "A hatch", reason: "It is not a building part." }],
  metresPerUnit: 0.001,
};

async function open(fromplan: Answer, more: Record<string, Answer> = {}) {
  const engine = threeEngine({ "model3d.fromplan": fromplan, ...more });
  await renderWithEngine(engine);
  await userEvent.click(await screen.findByRole("button", { name: "3D from Plan" }));
  return {
    engine,
    panel: await screen.findByRole("dialog", { name: "3D from Plan" }, { timeout: DIALOG_TIMEOUT }),
  };
}

const create = (panel: HTMLElement) =>
  within(panel).getByRole("button", { name: "Create 3D model" }) as HTMLButtonElement;

describe("3D from Plan", () => {
  it("looks at the plan first and waits for it", async () => {
    const { panel } = await open(never);
    expect(within(panel).getByText("Looking at the plan…")).toBeTruthy();
    expect(create(panel).disabled).toBe(true);
  });

  it("shows what was found and zooms to what needs a look", async () => {
    const { engine, panel } = await open(FOUND);
    await within(panel).findByText("Kitchen");
    expect(within(panel).getByText("12.5 m²")).toBeTruthy();
    expect(within(panel).getByText("One wall has no end.")).toBeTruthy();
    expect(within(panel).getByText("Walls are 2.7 m high.")).toBeTruthy();
    expect(create(panel).disabled).toBe(false);
    await userEvent.click(within(panel).getByRole("button", { name: /Chair\?/ }));
    await waitFor(() =>
      expect(paramsOf(engine, "cmd.execute")).toContainEqual({
        id: "zoom",
        params: { mode: "object", handles: ["5A"] },
      }),
    );
    expect(paramsOf(engine, "cmd.execute")).toContainEqual(
      expect.objectContaining({ id: "model3d.fromplan", params: { preview: true } }),
    );
  });

  it("builds with the choices made, shows the model and closes", async () => {
    const { engine, panel } = await open((params) =>
      params.preview === true ? FOUND : { message: "Model built." },
    );
    await within(panel).findByText("Kitchen");
    await userEvent.click(within(panel).getByText("Choices"));
    await userEvent.click(within(panel).getByRole("checkbox", { name: "Lamps" }));
    await waitFor(() => expect(create(panel).disabled).toBe(false));
    await userEvent.click(create(panel));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "3D from Plan" })).toBeNull());
    const calls = paramsOf(engine, "cmd.execute") as { id: string; params: unknown }[];
    expect(calls).toContainEqual({ id: "model3d.fromplan", params: { lamps: false } });
    expect(calls.map((c) => c.id)).toEqual(
      expect.arrayContaining(["view3d", "view3d.standard", "view3d.fit"]),
    );
  });

  it("lists what else is added so that it reads for one as for many", async () => {
    const { panel } = await open(FOUND);
    expect(await within(panel).findByText("sofas (1), kitchen units (3)")).toBeTruthy();
  });

  it("says why nothing can be built", async () => {
    const { panel } = await open({ counts: {}, rooms: [] });
    expect(await within(panel).findByText(/No walls were found/)).toBeTruthy();
    expect(create(panel).disabled).toBe(true);
  });

  it("shows the engine's refusal", async () => {
    const { panel } = await open(new Error("The drawing is in a layout."));
    expect((await within(panel).findByRole("alert")).textContent).toBe("The drawing is in a layout.");
  });

  const STATUS: JsonValue = {
    model: true,
    known: true,
    follow: false,
    behind: true,
    count: 4,
    changed: 3,
    added: 1,
    removed: 0,
    restored: 0,
  };

  it("offers nothing to update without a model", async () => {
    const { panel } = await open(FOUND);
    await within(panel).findByText("Kitchen");
    expect(within(panel).queryByRole("button", { name: "Update 3D model" })).toBeNull();
    expect(within(panel).queryByRole("checkbox", { name: "Keep the 3D up to date" })).toBeNull();
  });

  it("updates a model that is behind its plan and says what to look at", async () => {
    let status = STATUS;
    const { engine, panel } = await open(FOUND, {
      "model3d.status": () => status,
      "model3d.update": () => {
        status = { ...(STATUS as object), behind: false, count: 0, changed: 0, added: 0 };
        return {
          message: "Done.",
          conflicts: [
            {
              handle: "4F",
              message: "Bed 1: its position was changed twice.",
              suggestion: "",
              sources: ["5A"],
            },
          ],
        };
      },
    });
    const model = await within(panel).findByRole("region", { name: "Model of this plan" });
    expect(within(model).getByText("3 objects change · 1 is new")).toBeTruthy();
    const update = within(panel).getByRole("button", { name: "Update 3D model" }) as HTMLButtonElement;
    expect(update.disabled).toBe(false);
    await userEvent.click(update);
    const conflict = await within(model).findByRole("button", { name: /its position was changed twice/ });
    await waitFor(() => expect(within(model).getByText("The 3D model is as the plan is now.")).toBeTruthy(), {
      timeout: 4000,
    });
    expect(update.disabled).toBe(true);
    expect(paramsOf(engine, "cmd.execute")).toContainEqual(
      expect.objectContaining({ id: "model3d.update", params: {} }),
    );
    await userEvent.click(conflict);
    await waitFor(() =>
      expect(paramsOf(engine, "cmd.execute")).toContainEqual({
        id: "zoom",
        params: { mode: "object", handles: ["4F"] },
      }),
    );
  });

  it("keeps the model up to date when asked", async () => {
    let status: JsonValue = { ...(STATUS as object), behind: false, count: 0, changed: 0, added: 0 };
    const { engine, panel } = await open(FOUND, {
      "model3d.status": () => status,
      "model3d.follow": (params) => {
        status = { ...(status as object), follow: params.on === true };
        return { follow: params.on === true, message: "It follows." };
      },
    });
    const box = await within(panel).findByRole("checkbox", { name: "Keep the 3D up to date" });
    expect(box.getAttribute("aria-checked")).toBe("false");
    await userEvent.click(box);
    await waitFor(() => expect(box.getAttribute("aria-checked")).toBe("true"), { timeout: 4000 });
    expect(paramsOf(engine, "cmd.execute")).toContainEqual(
      expect.objectContaining({ id: "model3d.follow", params: { on: true } }),
    );
  });

  it("says what the engine says when the plan cannot be followed", async () => {
    const { panel } = await open(FOUND, {
      "model3d.status": { ...(STATUS as object), problem: "The plan has no walls any more." },
      "model3d.follow": new Error("The plan has no walls any more."),
    });
    expect(await within(panel).findByText("The plan has no walls any more.")).toBeTruthy();
    expect(
      (within(panel).getByRole("button", { name: "Update 3D model" }) as HTMLButtonElement).disabled,
    ).toBe(true);
    await userEvent.click(within(panel).getByRole("checkbox", { name: "Keep the 3D up to date" }));
    expect((await within(panel).findByRole("alert")).textContent).toBe("The plan has no walls any more.");
  });

  it("marks the button when the 3D is behind the plan", async () => {
    const engine = threeEngine({ "model3d.status": STATUS });
    engine.handle("query.tables", () => ({ value: tablesOf([layer("0"), layer("3D-Walls")]) }));
    await renderWithEngine(engine);
    act(() => engine.pushDelta({ tablesChanged: LAYERS_CHANGED }));
    expect(
      await screen.findByRole(
        "button",
        { name: /3D from Plan.*The plan changed after the model was made/ },
        { timeout: 4000 },
      ),
    ).toBeTruthy();
  });

  it("stays inside a narrow window with long lists, and closes with Esc", async () => {
    const rooms = Array.from({ length: 200 }, (_, i) => ({ name: `Room ${i}`, area: 10, at: [0, 0] }));
    const { panel } = await open({ counts: { walls: 4 }, rooms });
    await within(panel).findByText("Room 199");
    await page.viewport(360, 740);
    await waitFor(() => expect(panel.getBoundingClientRect().width).toBeLessThanOrEqual(360));
    const box = panel.getBoundingClientRect();
    expect(box.bottom).toBeLessThanOrEqual(740);
    expect(create(panel).getBoundingClientRect().bottom).toBeLessThanOrEqual(box.bottom);
    panel.focus();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "3D from Plan" })).toBeNull());
  });
});
