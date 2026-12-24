import type { JsonValue } from "@bidcad/engine-client";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import "../../../../test/styles.ts";
import { DIALOG_TIMEOUT, findDialog, resetStorage } from "../../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../../test/render.tsx";
import { LAYERS_CHANGED, layer, tablesOf } from "../../../../test/tables.ts";
import { type Answer, openFromToolbar, show3dView, threeEngine } from "../../../../test/three.ts";

beforeEach(async () => {
  resetStorage();
  await page.viewport(1440, 900);
});

const read = {
  by: "plan",
  sure: 0.6,
  why: "A usual height",
  reasons: [{ code: "height-usual", params: {} }],
};

function storey(id: number, name: string, order: number): JsonValue {
  return {
    id,
    name,
    used: true,
    order,
    floor: order * 2.7,
    height: 2.7,
    repeat: 1,
    area: [
      [0, 0],
      [9000, 7000],
    ],
    align: null,
    levels: [name],
    stated: { height: read },
  };
}

const STOREYS: JsonValue = {
  storeys: [storey(1, "Ground plan", 0), storey(2, "Upper plan", 1)],
  questions: [],
  notes: [],
};

const QUESTIONS: JsonValue = {
  storeys: [storey(1, "Ground plan", 0)],
  questions: [
    {
      id: "height:1",
      about: "height",
      storey: 1,
      name: "Ground plan",
      text: "How high is it?",
      code: "height",
      params: { name: "Ground plan" },
      why: "",
      reasons: [],
      sure: 0.4,
      area: null,
      options: [
        { text: "2.7 m", code: "height-one", params: { height: 2.7 }, proposed: true },
        { text: "5.4 m", code: "height-two", params: { height: 2.7 }, proposed: false },
      ],
    },
    {
      id: "used:3",
      about: "used",
      storey: 3,
      name: "Detail",
      text: "Is it a storey?",
      code: "storey-used",
      params: { title: "Detail" },
      why: "",
      reasons: [],
      sure: 0.5,
      area: null,
      options: [{ text: "Yes", code: "used-yes", params: {}, proposed: true }],
    },
  ],
  notes: [],
};

const ERROR = {
  id: "door-low:7",
  kind: "opening-height",
  code: "door-low",
  params: { n: 1, count: 1, level: "Ground", height: 1.6 },
  severity: "error",
  message: "A door is low.",
  suggestion: "Look at it.",
  storey: 1,
  level: "Ground",
  at: [0, 0, 0],
  handles: ["9A"],
  sources: ["5A"],
  command: { id: "model3d.storeys.set", params: { storey: 1, height: 3 } },
};

const UNKNOWN = {
  id: "new:1",
  kind: "new",
  code: "something-new",
  params: {},
  severity: "warning",
  message: "The engine's own words.",
  suggestion: "",
  storey: null,
  level: null,
  at: null,
  handles: [],
  sources: [],
  command: null,
};

const CHECK: JsonValue = { findings: [UNKNOWN, ERROR], findingsMore: 0, errors: 1, dismissed: [] };
const CLEAN: JsonValue = { findings: [], findingsMore: 0, errors: 0, dismissed: [] };

async function open(answers: Record<string, Answer> = {}) {
  const engine = threeEngine({
    "model3d.storeys": STOREYS,
    "model3d.check": CHECK,
    "model3d.status": { model: false },
    ...answers,
  });
  await renderWithEngine(engine);
  show3dView(engine);
  await openFromToolbar("Storeys and checks");
  const panel = await screen.findByRole("dialog", { name: "Storeys" }, { timeout: DIALOG_TIMEOUT });
  return { engine, panel };
}

const calls = (engine: Awaited<ReturnType<typeof open>>["engine"]) => paramsOf(engine, "cmd.execute");

describe("storeys", () => {
  it("lists them from the top down with the ground line, and changes a height", async () => {
    const { engine, panel } = await open({ "model3d.storeys.set": STOREYS });
    const list = await within(panel).findByRole("list", { name: "Storeys from top to bottom" });
    expect(
      [...list.querySelectorAll("[data-storey-row]")].map((li) => li.getAttribute("data-storey")),
    ).toEqual(["2", "1"]);
    expect(within(list).getByText("Ground floor")).toBeTruthy();
    expect(within(list).getByRole("listitem", { name: "Ground line" })).toBeTruthy();
    expect(within(list).getByText("±0.00 m")).toBeTruthy();
    await userEvent.click(within(list).getByRole("button", { name: /^Upper plan/ }));
    const height = within(list).getByRole("textbox", { name: "Floor to floor (m)" });
    await userEvent.clear(height);
    await userEvent.type(height, "3,1{Enter}");
    await waitFor(() =>
      expect(calls(engine)).toContainEqual({
        id: "model3d.storeys.set",
        params: { storey: 2, height: "3.1" },
      }),
    );
  });

  it("reorders with the arrow keys and keeps the focus on the grip", async () => {
    const { engine, panel } = await open({ "model3d.storeys.reorder": STOREYS });
    const grip = await within(panel).findByRole("button", { name: "Move Upper plan (arrow keys)" });
    grip.focus();
    await userEvent.keyboard("{ArrowDown}");
    await waitFor(() =>
      expect(calls(engine)).toContainEqual({
        id: "model3d.storeys.reorder",
        params: { storeys: [2, 1] },
      }),
    );
    await waitFor(() => expect(document.activeElement).toBe(grip));
  });

  it("asks before building, and answers one question or all", async () => {
    const { engine, panel } = await open({
      "model3d.storeys": QUESTIONS,
      "model3d.storeys.accept": QUESTIONS,
    });
    expect(await within(panel).findByText("2 questions before building")).toBeTruthy();
    const first = panel.querySelector<HTMLElement>('[data-question="height:1"]') as HTMLElement;
    expect(within(first).getByText("Proposed")).toBeTruthy();
    await userEvent.click(within(first).getByRole("button", { name: /Proposed/ }));
    await waitFor(() =>
      expect(calls(engine)).toContainEqual({
        id: "model3d.storeys.accept",
        params: { answers: { "height:1": { option: 0 } }, questions: [] },
      }),
    );
    await userEvent.type(within(first).getByRole("textbox", { name: "Another height (m)" }), "3,4{Enter}");
    await waitFor(() =>
      expect(calls(engine)).toContainEqual({
        id: "model3d.storeys.accept",
        params: { answers: { "height:1": "3.4" }, questions: [] },
      }),
    );
    const all = within(panel).getByRole("button", { name: "Accept the proposals" });
    await waitFor(() => expect(all).toHaveProperty("disabled", false));
    await userEvent.click(all);
    await waitFor(() => expect(calls(engine)).toContainEqual({ id: "model3d.storeys.accept", params: {} }));
  });

  it("says why the engine refused a change", async () => {
    const { panel } = await open({ "model3d.storeys.set": new Error("That height is too low.") });
    await userEvent.click(await within(panel).findByRole("button", { name: /^Upper plan/ }));
    const height = within(panel).getByRole("textbox", { name: "Floor to floor (m)" });
    await userEvent.clear(height);
    await userEvent.type(height, "0.1{Enter}");
    expect((await within(panel).findByRole("alert")).textContent).toContain("That height is too low.");
  });
});

describe("findings", () => {
  async function checks(answers: Record<string, Answer> = {}) {
    const opened = await open(answers);
    await userEvent.click(await within(opened.panel).findByRole("tab", { name: "Checks (2)" }));
    return opened;
  }
  const item = (panel: HTMLElement, code: string) =>
    panel.querySelector<HTMLElement>(`[data-finding="${code}"]`) as HTMLElement;

  it("lists the errors first and keeps the engine's words for a code it does not know", async () => {
    const { panel } = await checks();
    expect(
      [...panel.querySelectorAll("[data-finding]")].map((li) => li.getAttribute("data-finding")),
    ).toEqual(["door-low", "something-new"]);
    expect(within(item(panel, "something-new")).getByText("The engine's own words.")).toBeTruthy();
    expect(within(item(panel, "something-new")).queryByRole("button", { name: "Correct" })).toBeNull();
  });

  it("corrects with the command the finding brings", async () => {
    const { engine, panel } = await checks({ "model3d.storeys.set": STOREYS });
    await userEvent.click(within(item(panel, "door-low")).getByRole("button", { name: "Correct" }));
    await waitFor(() =>
      expect(calls(engine)).toContainEqual({
        id: "model3d.storeys.set",
        params: { storey: 1, height: 3 },
      }),
    );
    // Without a model there is nothing to update, so there is no group to undo.
    expect(calls(engine).map((c) => (c as { id: string }).id)).not.toContain("model3d.update");
  });

  it("takes what the person says a shape is", async () => {
    const doubt = (code: string, is: readonly string[]) => ({
      ...UNKNOWN,
      id: `${code}:1`,
      kind: code,
      code,
      params: { length: 1.4, width: 0.5, thickness: 0.1 },
      answers: { id: "model3d.plan.say", params: { handles: ["5A"], alike: true }, is: [...is] },
    });
    const { engine, panel } = await checks({
      "model3d.check": {
        findings: [
          doubt("unknown-shape", ["dresser", "sideboard"]),
          doubt("maybe-wall", ["wall", "nothing"]),
        ],
        findingsMore: 0,
        errors: 0,
        dismissed: [],
      },
      "model3d.plan.say": {},
    });
    const said = (is: string) => ({
      id: "model3d.plan.say",
      params: { handles: ["5A"], alike: true, is },
    });
    const thing = within(item(panel, "unknown-shape"));
    expect(thing.queryByRole("button", { name: "Correct" })).toBeNull();
    await userEvent.click(thing.getByRole("combobox", { name: "What is it?" }));
    await userEvent.click(await screen.findByRole("option", { name: "Sideboard" }));
    await userEvent.click(thing.getByRole("button", { name: "Apply" }));
    await waitFor(() => expect(calls(engine)).toContainEqual(said("sideboard")));
    const wall = within(item(panel, "maybe-wall"));
    await waitFor(() =>
      expect(wall.getByRole<HTMLButtonElement>("button", { name: "It is nothing" }).disabled).toBe(false),
    );
    await userEvent.click(wall.getByRole("button", { name: "It is nothing" }));
    await waitFor(() => expect(calls(engine)).toContainEqual(said("nothing")));
  });

  it("makes the correction and the update of the model one step", async () => {
    const { engine, panel } = await checks({
      "model3d.status": { model: true, follow: false, behind: false, known: true, problem: "" },
      "model3d.storeys.set": STOREYS,
      "model3d.update": { conflicts: [] },
      undo: {},
    });
    await within(panel).findByRole("button", { name: "Update 3D model" });
    await userEvent.click(within(item(panel, "door-low")).getByRole("button", { name: "Correct" }));
    await waitFor(() => expect(calls(engine)).toContainEqual({ id: "undo", params: { mode: "end" } }));
    const ids = calls(engine)
      .map((c) => (c as { id: string }).id)
      .filter((id) => ["undo", "model3d.storeys.set", "model3d.update"].includes(id));
    expect(ids).toEqual(["undo", "model3d.storeys.set", "model3d.update", "undo"]);
  });

  it("dismisses with a written reason, and restores", async () => {
    const dismissed: JsonValue = {
      findings: [UNKNOWN],
      findingsMore: 0,
      errors: 0,
      dismissed: [{ ...ERROR, reason: "It is a hatch." }],
    };
    const { engine, panel } = await checks({
      "model3d.check.dismiss": dismissed,
      "model3d.check.restore": CHECK,
    });
    await userEvent.click(within(item(panel, "door-low")).getByRole("button", { name: "Dismiss…" }));
    const why = within(panel).getByRole("textbox", {
      name: "Why is this not a problem? (at least 3 characters)",
    });
    expect(document.activeElement).toBe(why);
    const send = within(panel).getByRole("button", { name: "Dismiss finding" });
    await userEvent.type(why, "It");
    expect(send).toHaveProperty("disabled", true);
    await userEvent.type(why, " is a hatch.");
    await userEvent.click(send);
    await waitFor(() =>
      expect(calls(engine)).toContainEqual({
        id: "model3d.check.dismiss",
        params: { finding: "door-low:7", reason: "It is a hatch." },
      }),
    );
    await userEvent.click(await within(panel).findByText("Dismissed (1)"));
    expect(within(panel).getByText("Reason: It is a hatch.")).toBeTruthy();
    await userEvent.click(within(panel).getByRole("button", { name: "Restore" }));
    await waitFor(() =>
      expect(calls(engine)).toContainEqual({
        id: "model3d.check.restore",
        params: { finding: "door-low:7" },
      }),
    );
  });

  it("says that nothing is wrong", async () => {
    const { panel } = await open({ "model3d.check": CLEAN });
    await userEvent.click(within(panel).getByRole("tab", { name: "Checks" }));
    expect(await within(panel).findByText("Nothing wrong was found.")).toBeTruthy();
  });
});

describe("a file made while the building has errors", () => {
  async function dialog(check: JsonValue) {
    const engine = threeEngine({ "model3d.check": check, "model3d.storeys": STOREYS, export3d: {} });
    engine.handle("query.tables", () => ({ value: tablesOf([layer("0"), layer("3D-WALLS")]) }));
    const { input } = await renderWithEngine(engine);
    act(() => engine.pushDelta({ tablesChanged: LAYERS_CHANGED }));
    await userEvent.type(input, "export3d{Enter}");
    return { engine, dialog: await findDialog("Export 3D") };
  }

  it("says so, offers to see them, and writes nothing of it into the file", async () => {
    const { engine, dialog: box } = await dialog(CHECK);
    expect(await within(box).findByText("The building has 1 open error.")).toBeTruthy();
    expect(within(box).getByRole("button", { name: "Export anyway" })).toBeTruthy();
    expect(within(box).queryByRole("button", { name: "Apply" })).toBeNull();
    await userEvent.click(within(box).getByRole("button", { name: "See them" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Export 3D" })).toBeNull());
    const panel = await screen.findByRole("dialog", { name: "Storeys" }, { timeout: DIALOG_TIMEOUT });
    expect(within(panel).getByRole("tab", { name: "Checks (2)", selected: true })).toBeTruthy();
    expect(calls(engine).map((c) => (c as { id: string }).id)).not.toContain("export3d");
  });

  it("says nothing when there is nothing wrong", async () => {
    const { dialog: box } = await dialog(CLEAN);
    await waitFor(() => expect(within(box).queryByText("Checking the building…")).toBeNull());
    expect(within(box).queryByRole("button", { name: "Export anyway" })).toBeNull();
    expect(within(box).queryByRole("button", { name: "See them" })).toBeNull();
  });
});
