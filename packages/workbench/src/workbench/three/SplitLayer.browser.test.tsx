import type { Split3dInfo } from "@bidcad/protocol";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, beforeEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import "../../../test/styles.ts";
import { DIALOG_TIMEOUT, resetStorage } from "../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../test/render.tsx";
import { show3dView, threeEngine } from "../../../test/three.ts";

// A busy machine takes longer to load them than a test waits.
beforeAll(() => import("./View3dOverlay.tsx"), 120_000);

beforeEach(async () => {
  resetStorage();
  await page.viewport(1440, 900);
});

const SPLIT: Split3dInfo = {
  shown: true,
  plan: { x: 0, y: 0, width: 397, height: 500 },
  model: { x: 403, y: 0, width: 397, height: 500 },
  stacked: false,
  ratio: 0.5,
  swap: false,
  direction: "auto",
  active: "plan",
};

const calls = (engine: Awaited<ReturnType<typeof open>>) =>
  (paramsOf(engine, "cmd.execute") as { id: string; params: unknown }[])
    .filter((c) => c.id.startsWith("view3d"))
    .map((c) => [c.id, c.params]);

const ratioOf = (engine: Awaited<ReturnType<typeof open>>, i: number) =>
  (calls(engine)[i] as [string, { ratio: number }])[1].ratio;

async function open(over: Partial<Split3dInfo> | null = {}) {
  const engine = threeEngine();
  await renderWithEngine(engine);
  if (over !== null) {
    show3dView(engine, { split: { ...SPLIT, ...over } });
    await screen.findByTestId("view3d-overlay", {}, { timeout: DIALOG_TIMEOUT });
  }
  return engine;
}

const third = () => {
  const [corner] = screen.getAllByRole("group", { name: "View mode" });
  return within(corner as HTMLElement).getByRole("button", { name: "Plan and 3D side by side" });
};

describe("the third choice of the switch", () => {
  it("opens both, and is a way out", async () => {
    const engine = await open(null);
    await userEvent.click(third());
    expect(calls(engine)).toEqual([["view3d.split", { on: true }]]);
    show3dView(engine, { split: SPLIT });
    expect(third().getAttribute("aria-pressed")).toBe("true");
    await userEvent.click(third());
    expect(calls(engine)[1]).toEqual(["view3d.split", { on: false }]);
    const [corner] = screen.getAllByRole("group", { name: "View mode" });
    await userEvent.click(within(corner as HTMLElement).getByRole("button", { name: "2D drawing" }));
    await userEvent.click(within(corner as HTMLElement).getByRole("button", { name: "3D view" }));
    expect(calls(engine).slice(2)).toEqual([
      ["view3d", { on: false }],
      ["view3d", { on: true }],
    ]);
  });

  it("says why when both do not fit", async () => {
    const engine = await open(null);
    const view = {
      center: { x: 0, y: 0 },
      height: 10,
      viewportWidth: 280,
      viewportHeight: 280,
      dpr: 1,
      pixelSize: 0.1,
      narrow: true,
    };
    act(() => engine.pushDelta({ view }));
    expect(third().getAttribute("aria-disabled")).toBe("true");
    await userEvent.click(third());
    expect(calls(engine)).toEqual([]);
    await waitFor(() =>
      expect(screen.getAllByRole("status").some((s) => /too small/.test(s.textContent ?? ""))).toBe(true),
    );
  });
});

describe("the divider", () => {
  const divider = () => screen.getByRole("separator", { name: "Divide the plan and the 3D view" });

  it("moves with the pointer and the keys, a double click makes halves", async () => {
    const engine = await open({ ratio: 0.5 });
    const line = await screen.findByRole("separator", { name: "Divide the plan and the 3D view" });
    const box = line.getBoundingClientRect();
    const at = { pointerId: 1, clientX: box.x + 2, clientY: box.y + 40 };
    fireEvent.pointerDown(line, at);
    fireEvent.pointerMove(line, { ...at, clientX: at.clientX + 100 });
    fireEvent.pointerUp(line, at);
    await waitFor(() => expect(calls(engine)).toHaveLength(1));
    const [, first] = calls(engine)[0] as [string, { ratio: number }];
    expect(first.ratio).toBeCloseTo(497 / 794, 3);
    line.focus();
    await userEvent.keyboard("{ArrowLeft}");
    await waitFor(() => expect(calls(engine)).toHaveLength(2));
    expect(ratioOf(engine, 1)).toBeLessThan(0.5);
    fireEvent.doubleClick(line);
    await waitFor(() => expect(calls(engine)).toHaveLength(3));
    expect(calls(engine)[2]).toEqual(["view3d.split", { ratio: 0.5 }]);
  });

  it("lies between the halves in every arrangement, over nothing of them", async () => {
    const engine = await open();
    const host = screen.getByTestId("canvas-host").getBoundingClientRect();
    await waitFor(() => expect(divider().getBoundingClientRect().x - host.x).toBe(397));
    show3dView(engine, {
      split: {
        ...SPLIT,
        stacked: true,
        swap: true,
        model: { x: 0, y: 0, width: 800, height: 200 },
        plan: { x: 0, y: 206, width: 800, height: 294 },
      },
    });
    const box = divider().getBoundingClientRect();
    expect([box.y - host.y, box.height]).toEqual([200, 6]);
    expect(divider().getAttribute("aria-orientation")).toBe("horizontal");
    // The plan is the second half now: moving the divider down makes it smaller.
    divider().focus();
    await userEvent.keyboard("{ArrowDown}");
    await waitFor(() => expect(calls(engine)).toHaveLength(1));
    expect(ratioOf(engine, 0)).toBeCloseTo(286 / 494, 3);
    await userEvent.click(screen.getByRole("button", { name: "Swap the plan and the 3D view" }));
    expect(calls(engine)[1]).toEqual(["view3d.split", { swap: false }]);
  });
});

describe("the halves", () => {
  it("leave the keyboard to the canvas when they go away under it", async () => {
    const engine = await open();
    (await screen.findByRole("separator", { name: "Divide the plan and the 3D view" })).focus();
    show3dView(engine, { on: false });
    await waitFor(() => expect(screen.queryByTestId("split-divider")).toBeNull());
    expect(document.activeElement?.id).toBe("bc-canvas");
  });

  it("have small controls where the large ones do not fit", async () => {
    const engine = await open();
    const controls = () => screen.queryByRole("group", { name: "Move the view" });
    const bar = () => screen.getByRole("toolbar", { name: "3D view tools" }).getBoundingClientRect();
    const cube = () => screen.getByTestId("view-cube").getBoundingClientRect();
    const low = (height: number) =>
      show3dView(engine, {
        split: {
          ...SPLIT,
          stacked: true,
          plan: { x: 0, y: 0, width: 390, height },
          model: { x: 0, y: height + 6, width: 390, height },
        },
      });
    low(355);
    // Under each other they are narrow: the card on moving comes first, then the buttons.
    await waitFor(() => expect(controls()).toBeNull());
    await userEvent.click(screen.getByRole("button", { name: "Got it" }));
    await waitFor(() => expect(controls()).not.toBeNull());
    await waitFor(() => expect(screen.queryByRole("button", { name: "Turn left" })).toBeNull());
    const box = controls()?.getBoundingClientRect() as DOMRect;
    expect(box.bottom).toBeLessThanOrEqual(bar().top);
    expect(box.right).toBeLessThanOrEqual(cube().left);
    // Less room: in more columns, still beside the view cube and above the tools.
    low(200);
    await waitFor(() => {
      const flat = controls()?.getBoundingClientRect() as DOMRect;
      expect(flat.height).toBeLessThan(box.height);
      expect(flat.right).toBeLessThanOrEqual(cube().left);
      expect(Math.max(flat.bottom, cube().bottom)).toBeLessThanOrEqual(bar().top);
    });
    // Hardly any room: the view cube and the toolbar stay.
    low(150);
    await waitFor(() => {
      expect(controls()).toBeNull();
      expect(cube().bottom).toBeLessThanOrEqual(bar().top);
    });
  });

  it("gives each view its controls and marks the one in use", async () => {
    const engine = await open();
    const host = screen.getByTestId("canvas-host").getBoundingClientRect();
    const overlay = screen.getByTestId("view3d-overlay").getBoundingClientRect();
    expect([overlay.x - host.x, overlay.width]).toEqual([403, 397]);
    const mark = await screen.findByTestId("half-in-use");
    expect(mark.dataset.half).toBe("plan");
    // The arrows are the drawing's while the plan is in use.
    const canvas = document.getElementById("bc-canvas") as HTMLElement;
    fireEvent.keyDown(canvas, { key: "ArrowLeft", code: "ArrowLeft" });
    expect(paramsOf(engine, "input.key")).toEqual([]);
    // Using a control of the 3D view makes it the one in use.
    await userEvent.click(screen.getByRole("button", { name: "Home view" }));
    expect(calls(engine)[0]).toEqual(["view3d.split", { active: "model" }]);
    show3dView(engine, { split: { ...SPLIT, active: "model" } });
    expect(mark.dataset.half).toBe("model");
    fireEvent.keyDown(canvas, { key: "ArrowLeft", code: "ArrowLeft" });
    await waitFor(() => expect(paramsOf(engine, "input.key")).toHaveLength(1));
  });

  it("offers what is selected in the other one", async () => {
    const engine = await open();
    act(() => engine.pushDelta({ selection: ["1F"] }));
    const canvas = document.getElementById("bc-canvas") as HTMLElement;
    const host = canvas.getBoundingClientRect();
    const menuAt = async (x: number, item: string) => {
      const at = { clientX: host.x + x, clientY: host.y + 200, button: 2, buttons: 2 };
      fireEvent.pointerDown(canvas, at);
      fireEvent.pointerUp(canvas, at);
      fireEvent.contextMenu(canvas, at);
      await userEvent.click(await screen.findByRole("menuitem", { name: item }, { timeout: DIALOG_TIMEOUT }));
      await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    };
    await menuAt(100, "Show in the 3D view");
    await waitFor(() => expect(calls(engine)).toEqual([["view3d.fit", { selection: true }]]));
    await menuAt(600, "Show in the plan");
    await waitFor(() =>
      expect(paramsOf(engine, "cmd.execute")).toContainEqual({
        id: "zoom",
        params: { mode: "object", handles: ["1F"] },
      }),
    );
  });
});

describe("what is remembered", () => {
  it("keeps the divider, and opens both again after the engine restarted", async () => {
    const engine = await open({ ratio: 0.7, swap: true });
    await waitFor(() =>
      expect(JSON.parse(localStorage.getItem("bidcad:ui") ?? "{}").state.split).toEqual({
        ratio: 0.7,
        swap: true,
        open: true,
      }),
    );
    act(() => engine.emitCrash({ reason: "panic", message: "lost", respawning: true }));
    expect(screen.queryByTestId("view3d-overlay")).toBeNull();
    act(() => engine.emitRecovered({ replayed: 1, skipped: [], needsCanvas: true }));
    await waitFor(() =>
      expect(calls(engine)).toContainEqual(["view3d.split", { ratio: 0.7, swap: true, on: true }]),
    );
  });

  it("gives a new engine the divider of last time, without opening the 3D view", async () => {
    localStorage.setItem(
      "bidcad:ui",
      JSON.stringify({ version: 2, state: { split: { ratio: 0.3, swap: false, open: true } } }),
    );
    const engine = await open(null);
    await waitFor(() => expect(calls(engine)).toEqual([["view3d.split", { ratio: 0.3, swap: false }]]));
  });
});
