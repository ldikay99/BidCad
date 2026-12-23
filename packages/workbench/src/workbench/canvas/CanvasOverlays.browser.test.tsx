import type { Cursor, View } from "@bidcad/engine-client";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { prompt, workbenchEngine } from "../../../test/engine.ts";
import { resetStorage } from "../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../test/render.tsx";
import { BidCadWorkbench } from "../../BidCadWorkbench.tsx";

beforeEach(() => resetStorage());

/** 800 x 600 px showing (-400,-300)..(400,300): world (x, y) is pixel (400 + x, 300 - y). */
const VIEW: View = {
  center: { x: 0, y: 0 },
  height: 600,
  viewportWidth: 800,
  viewportHeight: 600,
  dpr: 1,
  pixelSize: 1,
};

function cursor(extra: Partial<Cursor> = {}): Cursor {
  return {
    world: { x: 10, y: 10 },
    snapped: { x: 10, y: 10 },
    snap: null,
    tracking: false,
    wait: false,
    cycling: false,
    ...extra,
  };
}

function canvas(): HTMLCanvasElement {
  const c = screen.getByTestId("canvas-host").querySelector("canvas");
  if (c === null) throw new Error("no canvas");
  return c;
}

/** Moves the pointer over the canvas (the overlays follow it). */
function hover(x: number, y: number) {
  const box = canvas().getBoundingClientRect();
  canvas().dispatchEvent(
    new PointerEvent("pointermove", { clientX: box.left + x, clientY: box.top + y, bubbles: true }),
  );
}

describe("canvas overlays", () => {
  it("exposes the engine's view for placing overlays", async () => {
    const { engine } = await renderWithEngine();
    act(() => void engine.pushDelta({ view: VIEW }));
    await waitFor(() => expect(screen.getByTestId("canvas-overlays").dataset.view).toBe("0,0,1,800,600"));
  });

  it("names the snap and the tracking path beside the cursor", async () => {
    const engine = workbenchEngine();
    render(<BidCadWorkbench locale="en" engine={() => engine} />);
    await waitFor(() => expect(screen.getByTestId("canvas-host").dataset.engine).toBe("ready"));
    act(() => {
      hover(410, 290);
      engine.pushDelta({
        view: VIEW,
        cursor: cursor({
          snap: { point: { x: 10, y: 10 }, mode: 1, name: "Endpoint" },
          track: { name: "Polar", from: { x: 0, y: 0 }, distance: "3.5000", angle: "45°" },
        }),
      });
    });
    await waitFor(() => expect(screen.getByText("Endpoint")).toBeTruthy());
    expect(screen.getByText("Polar: 3.5000 < 45°")).toBeTruthy();
  });

  it("says what a click does with a door before it does it", async () => {
    const { engine } = await renderWithEngine();
    const over = (near: boolean, act_: "open" | "switchOff") =>
      act(() => {
        hover(300, 200);
        engine.pushDelta({ cursor: cursor({ hand: { act: act_, part: "leaf", near } }) });
      });
    over(false, "open");
    expect((await screen.findByTestId("hand-hint")).textContent).toBe("OpenDouble click");
    over(true, "switchOff");
    await waitFor(() => expect(screen.getByTestId("hand-hint").textContent).toBe("Switch offE"));
    act(() => engine.pushDelta({ cursor: cursor() }));
    await waitFor(() => expect(screen.queryByTestId("hand-hint")).toBeNull());
  });

  it("keeps that hint in the free part of the view", async () => {
    const { engine } = await renderWithEngine();
    const box = canvas().getBoundingClientRect();
    const at = (x: number, y: number) =>
      act(() => {
        hover(x, y);
        engine.pushDelta({ cursor: cursor({ hand: { act: "open", part: "leaf", near: false } }) });
      });
    const hint = async () => (await screen.findByTestId("hand-hint")).getBoundingClientRect();
    // On the right of the pointer, below it.
    at(100, 100);
    expect((await hint()).left).toBeGreaterThan(box.left + 100);
    expect((await hint()).top).toBeGreaterThan(box.top + 100);
    // At the right edge on its left, and in the corner above it as well.
    at(box.width - 20, 100);
    expect((await hint()).right).toBeLessThan(box.left + box.width - 20);
    at(box.width - 20, box.height - 10);
    expect((await hint()).right).toBeLessThan(box.left + box.width - 20);
    expect((await hint()).bottom).toBeLessThan(box.top + box.height - 10);
    // Beside a tool that lies over the view: not on it.
    const tool = document.createElement("button");
    tool.style.cssText = "position:absolute;left:300px;top:100px;width:60px;height:200px";
    screen.getByTestId("canvas-host").append(tool);
    try {
      at(290, 150);
      const [h, t] = [await hint(), tool.getBoundingClientRect()];
      expect(h.right).toBeLessThan(t.left);
      expect(h.width).toBeGreaterThan(60);
    } finally {
      tool.remove();
    }
  });

  it("offers a grip's options and answers its prompt with the one chosen", async () => {
    const { engine } = await renderWithEngine();
    // The option makes the grip hot: a command runs and the menu goes.
    engine.handle("grip.start", () => ({ delta: { running: "grip" } }));
    act(() => {
      engine.pushDelta({
        view: VIEW,
        cursor: cursor({
          grip: {
            handle: "2A",
            index: 2,
            at: { x: 10, y: 10 },
            menu: [{ keyword: "Lengthen", label: "Lengthen" }],
          },
        }),
      });
    });
    const menu = await screen.findByRole("menu", { name: "Grip options" });
    await userEvent.click(await screen.findByRole("menuitem", { name: "Lengthen" }));
    await waitFor(() =>
      expect(paramsOf(engine, "grip.start")).toEqual([{ handle: "2A", index: 2, keyword: "Lengthen" }]),
    );
    expect(menu.isConnected).toBe(false);
  });

  it("lists overlapping objects to choose from and picks the one chosen", async () => {
    const { engine } = await renderWithEngine();
    act(() => {
      engine.pushDelta({
        cycling: {
          x: 100,
          y: 100,
          shift: false,
          candidates: [
            { handle: "2A", kind: "Line", layer: "0" },
            { handle: "2B", kind: "Circle", layer: "Walls" },
          ],
        },
      });
    });
    const list = await screen.findByRole("menu", { name: "Choose an object" });
    const items = within(list).getAllByRole("menuitem");
    expect(items.map((i) => i.textContent)).toEqual(["LineLayer 0", "CircleLayer Walls"]);
    await waitFor(() => expect(document.activeElement).toBe(items[0]));
    await userEvent.keyboard("{ArrowDown}{Enter}");
    await waitFor(() =>
      expect(paramsOf(engine, "selection.pickCycled")).toEqual([{ handle: "2B", shift: false }]),
    );
    expect(list.isConnected).toBe(false);
  });

  it("asks for the objects under the cursor with Shift+Space", async () => {
    const { engine } = await renderWithEngine();
    engine.handle("selection.cycle", () => ({
      value: [
        { handle: "2A", kind: "Line", layer: "0" },
        { handle: "2B", kind: "Line", layer: "0" },
      ],
    }));
    act(() => hover(200, 150));
    canvas().focus();
    await userEvent.keyboard("{Shift>} {/Shift}");
    await waitFor(() => expect(engine.callsOf("selection.cycle")).toHaveLength(1));
    expect(await screen.findByRole("menu", { name: "Choose an object" })).toBeTruthy();
  });

  it("shows dynamic input only while DYN is on and a command asks for a point", async () => {
    const { engine } = await renderWithEngine();
    const base = prompt("LINE", "Specify next point", { keywords: ["Undo"] });
    if (base.active === null) throw new Error("prompt");
    base.active.base = { x: 0, y: 0 };
    act(() => {
      hover(430, 260);
      engine.pushDelta({
        view: VIEW,
        running: "line",
        prompt: base,
        cursor: cursor({ snapped: { x: 30, y: 40 } }),
      });
    });
    const distance = await screen.findByRole("textbox", { name: "Distance" });
    expect(distance).toHaveProperty("value", "50.0000");
    expect(screen.getByRole("textbox", { name: "Angle" })).toHaveProperty("value", "53");
    // Typing on the canvas goes into the fields; Enter sends one entry.
    canvas().focus();
    await userEvent.keyboard("12<30{Enter}");
    await waitFor(() => expect(paramsOf(engine, "cmd.line")).toEqual([{ text: "@12<30" }]));
    // DYN off (F12): no fields.
    await userEvent.click(screen.getByRole("button", { name: "DYN" }));
    await waitFor(() => expect(screen.queryByRole("textbox", { name: "Distance" })).toBeNull());
  });

  it("opens the prompt's options with the Down arrow", async () => {
    const { engine } = await renderWithEngine();
    act(() => {
      hover(430, 260);
      engine.pushDelta({
        view: VIEW,
        running: "line",
        prompt: prompt("LINE", "Specify next point", { keywords: ["Undo", "Close"] }),
        cursor: cursor(),
      });
    });
    await screen.findByRole("textbox", { name: "X" });
    canvas().focus();
    await userEvent.keyboard("1");
    await userEvent.keyboard("{ArrowDown}{ArrowDown}{Enter}");
    await waitFor(() =>
      expect(paramsOf(engine, "cmd.input")).toEqual([{ input: { kind: "keyword", value: "Close" } }]),
    );
  });
});
