import type { JsonValue } from "@bidcad/engine-client";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import "../../../test/styles.ts";
import { DIALOG_TIMEOUT, resetStorage } from "../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../test/render.tsx";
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

async function open(fromplan: Answer) {
  const engine = threeEngine({ "model3d.fromplan": fromplan });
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
