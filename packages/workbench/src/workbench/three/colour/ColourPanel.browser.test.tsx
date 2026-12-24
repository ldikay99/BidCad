import type { JsonValue } from "@bidcad/engine-client";
import { act, configure, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { page } from "vitest/browser";
import "../../../../test/styles.ts";
import { resetStorage } from "../../../../test/helpers.ts";
import { renderWithEngine } from "../../../../test/render.tsx";
import { openFromToolbar, show3dView, threeEngine } from "../../../../test/three.ts";
// Loaded lazily by the workbench. Here they come first, so no test waits for them on a busy machine.
import "../PanelHost.tsx";
import "../RenderPanel.tsx";
import "../View3dOverlay.tsx";
import "./ColourPanel.tsx";
import "./PictureStage.tsx";

configure({ asyncUtilTimeout: 40_000 });
vi.setConfig({ testTimeout: 120_000 });

/** Stands in for the darkroom's worker: pictures of one colour, and a list of what was asked. */
const asked = vi.hoisted(() => ({ shown: [] as string[], small: [] as string[][] }));

vi.mock("@bidcad/engine-client", async (original) => ({
  ...(await original<typeof import("@bidcad/engine-client")>()),
  renderPicture: (_: unknown, options: { width: number; height: number }) => ({
    result: Promise.resolve({
      blob: new Blob(["png"], { type: "image/png" }),
      image: null,
      ...options,
      samples: 4,
      elapsedMs: 1,
      camera: "",
      view: null,
      grade: "",
      light: new ArrayBuffer(8),
    }),
    progress: { state: "done", fraction: 1, prepared: { done: 0, total: 0 } },
    device: null,
    onDevice: () => () => undefined,
    onProgress: () => () => undefined,
    onPreview: () => () => undefined,
  }),
  Darkroom: class {
    open = () => 7;
    forget = () => undefined;
    show = async (_: number, grade: string) => {
      asked.shown.push(grade);
      return createImageBitmap(new ImageData(16, 9));
    };
    small = async (_: number, grades: string[]) => {
      asked.small.push(grades);
      return Promise.all(grades.map(() => createImageBitmap(new ImageData(16, 9))));
    };
    automatic = async () => '{"exposure":0.5}';
    file = async () => new Blob(["jpeg"]);
  },
}));

/** The grades of a drawing with one camera, as the engine keeps them. */
function drawing() {
  const grades: Record<string, JsonValue> = {};
  const said: [string, Record<string, unknown>][] = [];
  const answer = (target: string) => ({
    grade: grades[target] ?? grades[""] ?? {},
    own: target !== "" && target in grades,
    withTheirOwn: "2F" in grades ? ["Living room"] : [],
  });
  const engine = threeEngine({
    "render.look": { looks: [{ name: "natural" }, { name: "winter" }] },
    "model3d.tour.list": { tours: [{ handle: "9", name: "Visit" }] },
    "render.grade": (p) => {
      const target = typeof p.target === "string" ? p.target : "";
      if (Object.keys(p).some((k) => k !== "target")) said.push(["render.grade", p]);
      if (p.words === "nonsense") return new Error("Say it like: warmer.");
      if (p.grade !== undefined) grades[target] = p.grade as JsonValue;
      if (p.words !== undefined) grades[target] = { temperature: 16 };
      if (p.reset === true) delete grades[target];
      return answer(target) as JsonValue;
    },
  });
  return { engine, grades, said };
}

beforeEach(async () => {
  asked.shown.length = 0;
  asked.small.length = 0;
  resetStorage();
  localStorage.removeItem("bidcad:render");
  await page.viewport(1366, 768);
});

async function open() {
  const d = drawing();
  await renderWithEngine(d.engine);
  show3dView(d.engine);
  const render = await openFromToolbar("Render a picture");
  await userEvent.click(await within(render).findByRole("button", { name: "Render picture" }));
  await userEvent.click(await within(render).findByRole("button", { name: "Colour" }));
  const panel = await screen.findByRole("dialog", { name: "Colour" });
  await within(panel).findByRole("slider", { name: "Exposure" });
  return { ...d, panel };
}
const slider = (panel: HTMLElement, name: string) => within(panel).getByRole("slider", { name });

describe("the Colour palette", () => {
  it("shows the change while it is made and keeps it once", async () => {
    const { panel, said } = await open();
    await waitFor(() => expect(asked.shown).toContain(""));
    const contrast = slider(panel, "Contrast");
    contrast.focus();
    fireEvent.keyDown(contrast, { key: "PageUp" });
    await waitFor(() => expect(asked.shown.at(-1)).toBe('{"contrast":10}'));
    await waitFor(() => expect(said).toEqual([["render.grade", { grade: { contrast: 10 } }]]));
    expect(contrast.getAttribute("aria-valuetext")).toBe("+10");
    await userEvent.click(within(panel).getByRole("button", { name: "Take back Contrast" }));
    await waitFor(() => expect(said.at(-1)).toEqual(["render.grade", { grade: {} }]));
    expect(asked.shown.at(-1)).toBe("");
  });

  it("has the looks on the picture itself, with an amount", async () => {
    const { panel, said } = await open();
    await waitFor(() => expect(asked.small).toContainEqual(["", '{"look":"natural"}', '{"look":"winter"}']));
    expect(within(panel).queryByRole("slider", { name: "How much of it" })).toBeNull();
    await userEvent.click(within(panel).getByRole("button", { name: "Winter" }));
    expect(within(panel).getByRole("button", { name: "Winter" }).getAttribute("aria-pressed")).toBe("true");
    const amount = await within(panel).findByRole("slider", { name: "How much of it" });
    fireEvent.keyDown(amount, { key: "PageDown" });
    await waitFor(() => expect(said.at(-1)?.[1]).toEqual({ grade: { look: "winter", lookAmount: 90 } }));
  });

  it("gets small with what is changed most, and comes back so", async () => {
    const { panel } = await open();
    await userEvent.click(within(panel).getByRole("button", { name: "Make small to see the view" }));
    const small = await screen.findByRole("dialog", { name: "Colour" });
    expect(within(small).getAllByRole("slider")).toHaveLength(2);
    await userEvent.click(within(small).getByRole("button", { name: "Shrink to the title" }));
    expect(within(small).queryByRole("slider")).toBeNull();
    await userEvent.click(within(small).getByRole("button", { name: "Open the whole palette" }));
    await userEvent.click(within(small).getByRole("button", { name: "Show the whole palette" }));
    expect((await screen.findAllByRole("slider", { name: "Contrast" })).length).toBe(1);
  });

  it("measures, says, copies and compares", async () => {
    const { panel, said } = await open();
    await userEvent.click(within(panel).getByRole("button", { name: "Automatic" }));
    await waitFor(() => expect(said.at(-1)?.[1]).toEqual({ grade: { exposure: 0.5 } }));
    await userEvent.click(within(panel).getByRole("button", { name: "In words" }));
    const words = within(panel).getByRole("textbox", { name: "What should change?" });
    await userEvent.type(words, "nonsense{Enter}");
    expect((await within(panel).findByRole("alert")).textContent).toBe("Say it like: warmer.");
    await userEvent.clear(words);
    await userEvent.type(words, "warmer{Enter}");
    await waitFor(() => expect(slider(panel, "Warmth").getAttribute("aria-valuetext")).toBe("+16"));
    expect(within(panel).queryByRole("alert")).toBeNull();
    await userEvent.click(within(panel).getByRole("button", { name: "Copy to the other pictures" }));
    expect(said.at(-1)?.[1]).toEqual({ copyTo: "all" });
    await userEvent.click(within(panel).getByRole("button", { name: "Compare before and after" }));
    const line = await screen.findByRole("slider", { name: "Line between before and after" });
    fireEvent.keyDown(line, { key: "End" });
    expect(line.getAttribute("aria-valuenow")).toBe("100");
  });

  it("gives a camera colours of its own, and follows undo", async () => {
    const { engine, grades, panel, said } = await open();
    await userEvent.click(within(panel).getByRole("combobox", { name: "Colours of" }));
    await userEvent.click(await screen.findByRole("option", { name: "Living room" }));
    await within(panel).findByText("Living room has the colours of all pictures until you change them here.");
    fireEvent.keyDown(slider(panel, "Tint"), { key: "ArrowRight" });
    await waitFor(() => expect(said.at(-1)?.[1]).toEqual({ target: "2F", grade: { tint: 1 } }));
    await within(panel).findByText("Living room has colours of its own.");
    // Somebody undoes it.
    delete grades["2F"];
    act(() =>
      engine.pushDelta({ committed: [{ kind: "execute", id: "u", params: null, snapshot: true }] as never }),
    );
    await waitFor(() => expect(slider(panel, "Tint").getAttribute("aria-valuetext")).toBe("0"));
  });

  it("leaves most of a laptop's view free, and comes back as it was", async () => {
    const { panel } = await open();
    expect(panel.getBoundingClientRect().width).toBeLessThan(0.3 * 1366);
    expect(panel.getBoundingClientRect().bottom).toBeLessThanOrEqual(768);
    const stage = await screen.findByTestId("picture-stage");
    const canvas = await within(stage).findByRole("img");
    expect(canvas.getBoundingClientRect().left).toBeGreaterThan(panel.getBoundingClientRect().right);
    await userEvent.click(within(panel).getByRole("button", { name: "Close" }));
    expect(screen.queryByTestId("picture-stage")).toBeNull();
    const again = await openFromToolbar("Colour of the pictures");
    await within(again).findByRole("slider", { name: "Exposure" });
    await screen.findByTestId("picture-stage");
  });

  it("shapes the curve with the pointer and the keys", async () => {
    const { panel, said } = await open();
    await userEvent.click(within(panel).getByRole("button", { name: "Tones" }));
    const field = within(panel).getByRole("group", { name: "Tone curve" });
    field.scrollIntoView();
    const box = field.getBoundingClientRect();
    const at = (x: number, y: number) => ({
      clientX: box.left + x * box.width,
      clientY: box.bottom - y * box.height,
      pointerId: 1,
      button: 0,
    });
    vi.spyOn(field, "setPointerCapture").mockImplementation(() => undefined);
    fireEvent.pointerDown(field, at(0.5, 0.5));
    fireEvent.pointerMove(field, at(0.5, 0.7));
    fireEvent.pointerUp(field, at(0.5, 0.7));
    const curve = () => (said.at(-1)?.[1].grade as { curve?: number[][] } | undefined)?.curve;
    await waitFor(() => expect(curve()?.[0]?.[1]).toBeCloseTo(0.7, 1));
    const point = within(panel).getByRole("slider", { name: "Point 1 of the curve" });
    fireEvent.keyDown(point, { key: "ArrowDown" });
    await waitFor(() => expect(curve()?.[0]?.[1]).toBeCloseTo(0.68, 1));
    fireEvent.keyDown(point, { key: "Delete" });
    await waitFor(() => expect(curve()).toBeUndefined());
  });
});
