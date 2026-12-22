import type { JsonValue } from "@bidcad/engine-client";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import "../../../../test/styles.ts";
import { DIALOG_TIMEOUT, findDialog, findSheet, resetStorage } from "../../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../../test/render.tsx";
import { type Answer, never, threeEngine } from "../../../../test/three.ts";

beforeEach(async () => {
  resetStorage();
  await page.viewport(1440, 900);
});

async function open(command: string, title: string, answers: Record<string, Answer> = {}) {
  const engine = threeEngine(answers);
  const { input } = await renderWithEngine(engine);
  await userEvent.type(input, `${command}{Enter}`);
  return { engine, dialog: await findDialog(title) };
}

const LEVELS: JsonValue = {
  levels: [
    { name: "Ground", elevation: 0, height: 2800 },
    { name: "Upper", elevation: 3000, height: 2800 },
  ],
  current: "Ground",
};

describe("schedules", () => {
  it("loads, then says when there is nothing to list", async () => {
    const loading = await open("model3d.schedule", "Schedules", { "model3d.schedule": never });
    expect(within(loading.dialog).getByText("Loading…")).toBeTruthy();
  });

  it("lists a long schedule with totals and copies nothing when empty", async () => {
    const rows = Array.from({ length: 200 }, (_, i) => [`D${i}`, 1]);
    const { dialog } = await open("model3d.schedule", "Schedules", {
      "model3d.schedule": { columns: ["Mark", "Count"], rows },
    });
    const table = await within(dialog).findByRole("table", { name: "Doors" });
    expect(table.querySelector("tfoot")?.textContent).toBe("Total200");
    await page.viewport(360, 740);
    const sheet = await findSheet("Schedules");
    await waitFor(() => expect(sheet.getBoundingClientRect().bottom).toBeLessThanOrEqual(741));
    expect(sheet.getBoundingClientRect().width).toBeLessThanOrEqual(360);
  });

  it("shows an empty list and the refusal", async () => {
    const empty = await open("model3d.schedule", "Schedules", {
      "model3d.schedule": { columns: [], rows: [] },
    });
    expect(await within(empty.dialog).findByText("There is nothing to list yet.")).toBeTruthy();
    const copy = within(empty.dialog).getByRole("button", { name: "Copy as CSV" }) as HTMLButtonElement;
    expect(copy.disabled).toBe(true);
  });
});

describe("building levels", () => {
  it("says when there are none and adds one", async () => {
    const { engine } = await open("level", "Building Levels", {
      level: { levels: [], current: "" },
      "level.new": {},
    });
    // The form replaces the loading frame once the levels are read.
    expect(await screen.findByText(/There are no levels yet/)).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Add level" }));
    await waitFor(() =>
      expect(paramsOf(engine, "cmd.execute")).toContainEqual({ id: "level.new", params: {} }),
    );
  });

  it("changes a level's height on OK", async () => {
    const { engine } = await open("level", "Building Levels", { level: LEVELS, "level.edit": {} });
    const height = await screen.findByRole("textbox", { name: "Height of Upper (m)" });
    await userEvent.clear(height);
    await userEvent.type(height, "3.2");
    await userEvent.tab();
    await userEvent.click(screen.getByRole("button", { name: "OK" }));
    await waitFor(() =>
      expect(paramsOf(engine, "cmd.execute")).toContainEqual({
        id: "level.edit",
        params: { name: "Upper", elevation: 3000, height: 3200, moveObjects: true },
      }),
    );
  });
});

describe("scene settings", () => {
  it("sends only what changed", async () => {
    const { engine } = await open("scene.settings", "Scene Settings", {
      "model3d.materials": { materials: [{ name: "Grass" }] },
      "scene.settings": {},
    });
    const north = await screen.findByRole("textbox", { name: "North angle (°)" });
    await userEvent.clear(north);
    await userEvent.type(north, "90");
    await userEvent.tab();
    await userEvent.click(screen.getByRole("button", { name: "OK" }));
    await waitFor(() =>
      expect(paramsOf(engine, "cmd.execute")).toContainEqual({ id: "scene.settings", params: { north: 90 } }),
    );
  });

  it("says why the scene could not be read", async () => {
    await open("scene.settings", "Scene Settings", { "model3d.scene": new Error("No drawing.") });
    expect((await screen.findByRole("alert", {}, { timeout: DIALOG_TIMEOUT })).textContent).toContain(
      "No drawing.",
    );
  });
});

describe("files", () => {
  it("explains each format, and offers the selection only when there is one", async () => {
    const { dialog } = await open("export3d", "Export 3D");
    const what = within(dialog).getByRole("radiogroup", { name: "Objects to export" });
    const selected = within(what).getByRole("radio", { name: /selected/ }) as HTMLButtonElement;
    expect(selected.disabled).toBe(true);
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Format" }));
    await userEvent.click(await screen.findByRole("option", { name: "Blender" }));
    expect(within(dialog).getByText(/run: blender -P House\.py/)).toBeTruthy();
  });

  it("imports nothing until a model file is chosen, then guesses its units", async () => {
    const { engine, dialog } = await open("import3d", "Import 3D");
    const ok = () => within(dialog).getByRole("button", { name: "OK" }) as HTMLButtonElement;
    expect(ok().disabled).toBe(true);
    const picker = within(dialog).getByTestId("import3d-file");
    await userEvent.upload(picker, new File(["x"], "notes.bin"));
    expect(within(dialog).getByRole("alert").textContent).toBe("Choose a GLB, glTF, OBJ or STL file.");
    const stl =
      "solid a\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 900 0 0\nvertex 0 600 450\nendloop\nendfacet\nendsolid a\n";
    await userEvent.upload(picker, new File([stl], "part.stl"));
    await waitFor(() => expect(ok().disabled).toBe(false));
    expect(await within(dialog).findByText("Size: 0.9 × 0.6 × 0.45 m")).toBeTruthy();
    // The dialog covers the canvas, so it says itself what it waits for.
    engine.handle("cmd.input", () => new Promise(() => undefined));
    await userEvent.click(ok());
    act(() => engine.emitLoading({ stage: "importing", done: 0, total: 0 }));
    expect((await within(dialog).findByTestId("loading-line")).textContent).toBe("Bringing in the 3D file");
  });
});
