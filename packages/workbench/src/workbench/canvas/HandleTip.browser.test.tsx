// The handle on the selection as the person meets it: what stands beside the pointer, the number that is
// typed, the field after a click, and the switch that chooses what it is for.
import type { Cursor, HandleHint } from "@bidcad/protocol";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { DIALOG_TIMEOUT, resetStorage } from "../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../test/render.tsx";
import { openFromToolbar, show3dView, threeEngine } from "../../../test/three.ts";
import { HANDLE_STORAGE_KEY } from "../three/handlePrefs.ts";
import { handleValue } from "./handleText.ts";

beforeEach(() => resetStorage());

const canvas = () => document.getElementById("bc-canvas") as HTMLCanvasElement;

const PULLED: HandleHint = { part: "moveX", by: [1.25], wrong: false, copy: false, caught: false };

function cursor(handle: HandleHint): Cursor {
  const at = { x: 10, y: 10 };
  return { world: at, snapped: at, snap: null, tracking: false, wait: false, cycling: false, handle };
}

async function open() {
  const engine = threeEngine();
  await renderWithEngine(engine);
  show3dView(engine, { objects: 3, metresPerUnit: 1 });
  await waitFor(() => expect(document.querySelector('[data-testid="view-cube"]')).toBeTruthy(), {
    timeout: DIALOG_TIMEOUT,
  });
  const box = canvas().getBoundingClientRect();
  canvas().dispatchEvent(
    new PointerEvent("pointermove", { clientX: box.left + 200, clientY: box.top + 200, bubbles: true }),
  );
  const show = (hint: Partial<HandleHint>) =>
    act(() => void engine.pushDelta({ cursor: cursor({ ...PULLED, ...hint }) }));
  return { engine, show };
}

const keys = (engine: ReturnType<typeof threeEngine>) =>
  (paramsOf(engine, "input.key") as { key: string }[]).map((k) => k.key);

describe("the handle beside the pointer", () => {
  it("says how far, how much was typed and that it is a copy", async () => {
    const { show } = await open();
    show({});
    const tip = await screen.findByTestId("handle-hint");
    expect(tip.textContent).toBe("1.25 m");
    show({ part: "turnZ", by: [15] });
    await waitFor(() => expect(tip.textContent).toBe("15°"));
    show({ copy: true, text: "2,5", by: [2.5] });
    await waitFor(() => expect(tip.textContent).toBe("Copy2,52.5 m"));
    show({ part: "sizeX", by: [-0.2], size: 1.8 });
    await waitFor(() => expect(tip.textContent).toBe("1.8 m (−0.2)"));
  });

  it("takes what is typed while something is pulled, and leaves it to the command line otherwise", async () => {
    const { engine, show } = await open();
    canvas().focus();
    show({});
    await screen.findByTestId("handle-hint");
    await userEvent.keyboard("1.5c{Backspace}{Enter}");
    expect(keys(engine)).toEqual(["1", ".", "5", "c", "Backspace", "Enter"]);
    const line = document.querySelector<HTMLInputElement>("[data-bc-command-line]");
    expect(line?.value).toBe("");
    await userEvent.keyboard("{Escape}");
    expect(keys(engine).at(-1)).toBe("Escape");
    // With Shift held for small steps a digit is still one.
    fireEvent.keyDown(canvas(), { key: "#", code: "Digit3", shiftKey: true });
    expect(keys(engine).at(-1)).toBe("3");
    expect(paramsOf(engine, "view3d.handle")).toEqual([]);
    // Only under the pointer: typing is for the command line.
    act(
      () =>
        void engine.pushDelta({
          cursor: cursor({ part: "moveX", wrong: false, copy: false, caught: false }),
        }),
    );
    await userEvent.keyboard("l");
    await waitFor(() => expect(line?.value).toBe("l"));
  });

  it("leaves the command line its keys while the engine is still answering", async () => {
    const { engine, show } = await open();
    show({});
    await screen.findByTestId("handle-hint");
    const line = document.querySelector<HTMLInputElement>("[data-bc-command-line]");
    act(() => line?.focus());
    await userEvent.keyboard("line{Enter}");
    expect(keys(engine)).toEqual([]);
    await waitFor(() => expect(line?.value).toBe(""));
  });

  it("keeps a number begun before the engine has answered the pull", async () => {
    const { engine, show } = await open();
    canvas().focus();
    act(
      () =>
        void engine.pushDelta({
          cursor: cursor({ part: "moveX", wrong: false, copy: false, caught: false }),
        }),
    );
    const box = canvas().getBoundingClientRect();
    const at = (type: string, x: number) =>
      fireEvent(
        canvas(),
        new PointerEvent(type, {
          clientX: box.left + x,
          clientY: box.top + 200,
          bubbles: true,
          buttons: type === "pointerup" ? 0 : 1,
        }),
      );
    at("pointerdown", 200);
    at("pointermove", 230);
    await userEvent.keyboard("2.5{Enter}");
    expect(keys(engine)).toEqual([]);
    show({});
    expect(keys(engine)).toEqual(["2", ".", "5", "Enter"]);
    at("pointerup", 230);
    expect(document.querySelector<HTMLInputElement>("[data-bc-command-line]")?.value).toBe("");
  });

  it("stands beside a finger that rests after the first pull", async () => {
    const { show } = await open();
    const box = canvas().getBoundingClientRect();
    const at = (type: string, x: number) =>
      fireEvent(
        canvas(),
        new PointerEvent(type, {
          clientX: box.left + x,
          clientY: box.top + 300,
          bubbles: true,
          isPrimary: true,
          pointerId: 7,
          pointerType: "touch",
        }),
      );
    at("pointerdown", 300);
    at("pointermove", 340);
    show({});
    const tip = await screen.findByTestId("handle-hint");
    expect(tip.getBoundingClientRect().bottom).toBeLessThan(box.top + 300);
    at("pointerup", 340);
    await waitFor(() => expect(screen.queryByTestId("handle-hint")).toBeNull());
  });

  it("asks for the number after a click on a part", async () => {
    const { engine, show } = await open();
    show({ by: [0], asks: [220, 180] });
    const field = await screen.findByRole("textbox", { name: "Move along X" });
    expect(document.activeElement).toBe(field);
    await userEvent.type(field, "0.8{Enter}");
    expect(paramsOf(engine, "view3d.handle")).toEqual([
      { text: "0" },
      { text: "0." },
      { text: "0.8" },
      { act: "done" },
    ]);
  });
});

it("frames what the camera sees while it is moved", async () => {
  const { engine } = await open();
  const seen = (picture?: [number, number, number, number]) =>
    act(() => void engine.pushDelta({ cursor: { ...cursor(PULLED), ...(picture ? { picture } : {}) } }));
  seen([8, 56, 192, 108]);
  const box = (await screen.findByTestId("camera-picture")).getBoundingClientRect();
  const at = canvas().getBoundingClientRect();
  expect([box.left - at.left, box.top - at.top, box.width, box.height]).toEqual([7, 55, 194, 110]);
  seen();
  await waitFor(() => expect(screen.queryByTestId("camera-picture")).toBeNull());
});

describe("what the handle is for", () => {
  it("is chosen in the toolbar and remembered", async () => {
    const { engine } = await open();
    expect(paramsOf(engine, "view3d.handle")).toEqual([]);
    const card = await openFromToolbar("Handle on the selection: Everything");
    expect(within(card).getAllByRole("radio")).toHaveLength(5);
    await userEvent.click(within(card).getByRole("checkbox", { name: "Along the axes of the object" }));
    await userEvent.click(within(card).getByRole("radio", { name: "Turn" }));
    expect(paramsOf(engine, "view3d.handle")).toEqual([
      { mode: "all", ownAxes: true },
      { mode: "turn", ownAxes: true },
    ]);
    expect(JSON.parse(localStorage.getItem(HANDLE_STORAGE_KEY) ?? "{}").state).toEqual({
      mode: "turn",
      ownAxes: true,
    });
  });

  it("is chosen with Shift and a digit while something is selected", async () => {
    const { engine } = await open();
    canvas().focus();
    const press = (n: number) => fireEvent.keyDown(canvas(), { key: "!", code: `Digit${n}`, shiftKey: true });
    const line = document.querySelector("[data-bc-command-line]") as HTMLInputElement;
    // With nothing selected it is typed, and what is typed goes on being typed.
    press(2);
    expect(paramsOf(engine, "view3d.handle")).toEqual([]);
    await waitFor(() => expect(line.value).toBe("!"));
    await userEvent.clear(line);
    act(() => void engine.pushDelta({ selection: ["1A"] }));
    // Pressed once it is known here. Not inside a waitFor: that runs again whenever the page changes, and a
    // key that comes too early is typed into the command line, which changes the page.
    await screen.findByText("1 object selected");
    press(2);
    press(1);
    expect(paramsOf(engine, "view3d.handle")).toEqual([
      { mode: "move", ownAxes: false },
      { mode: "select", ownAxes: false },
    ]);
  });
});

it("writes lengths the way the drawing does", () => {
  const metric = { metresPerUnit: 0.001, lengthType: 2, precision: 4, locale: "en" };
  expect(handleValue("planeZ", [100, -20.5], metric)).toBe("100 ; -20.5 mm");
  expect(handleValue("moveX", [66], { ...metric, metresPerUnit: 0.0254, lengthType: 4, precision: 4 })).toBe(
    `5'-6"`,
  );
});
