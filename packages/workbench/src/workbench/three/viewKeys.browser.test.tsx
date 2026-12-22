import { fireEvent, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { DIALOG_TIMEOUT, resetStorage } from "../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../test/render.tsx";
import { show3dView, threeEngine } from "../../../test/three.ts";
import { isViewKey } from "./viewKeys.ts";

beforeEach(() => resetStorage());

const canvas = () => document.getElementById("bc-canvas") as HTMLCanvasElement;

describe("which keys move the 3D view", () => {
  const key = (name: string, code = name, extra = {}) => ({
    key: name,
    code,
    ctrlKey: false,
    metaKey: false,
    altKey: false,
    ...extra,
  });
  it("leaves text to the command line", () => {
    const idle = { idle: true, selected: false };
    expect(isViewKey(key("ArrowLeft"), idle)).toBe(true);
    expect(isViewKey(key("+", "Equal"), idle)).toBe(true);
    expect(isViewKey(key("Home"), idle)).toBe(true);
    expect(isViewKey(key("l", "KeyL"), idle)).toBe(false);
    expect(isViewKey(key("f", "KeyF"), idle)).toBe(false);
    expect(isViewKey(key("f", "KeyF"), { idle: true, selected: true })).toBe(true);
    expect(isViewKey(key("-", "Minus"), { idle: false, selected: false })).toBe(false);
    expect(isViewKey(key("ArrowUp"), { idle: false, selected: false })).toBe(true);
    expect(isViewKey(key("ArrowUp", "ArrowUp", { ctrlKey: true }), idle)).toBe(false);
  });
});

describe("the canvas in 3D", () => {
  async function open(over: Parameters<typeof show3dView>[1] = {}) {
    const engine = threeEngine();
    await renderWithEngine(engine);
    show3dView(engine, { objects: 3, ...over });
    await waitFor(() => expect(document.querySelector('[data-testid="view-cube"]')).toBeTruthy(), {
      timeout: DIALOG_TIMEOUT,
    });
    return engine;
  }
  const sent = (engine: Awaited<ReturnType<typeof open>>) =>
    paramsOf(engine, "input.key") as { kind: string; key: string; modifiers: { shift: boolean } }[];

  it("sends held keys once and lets them go; letters still type", async () => {
    const engine = await open();
    canvas().focus();
    fireEvent.keyDown(canvas(), { key: "ArrowLeft", code: "ArrowLeft" });
    fireEvent.keyDown(canvas(), { key: "ArrowLeft", code: "ArrowLeft", repeat: true });
    fireEvent.keyUp(canvas(), { key: "ArrowLeft", code: "ArrowLeft" });
    await waitFor(() => expect(sent(engine).map((k) => k.kind)).toEqual(["down", "up"]));
    fireEvent.keyDown(canvas(), { key: "ArrowUp", code: "ArrowUp", shiftKey: true });
    window.dispatchEvent(new Event("blur"));
    await waitFor(() => expect(sent(engine).map((k) => k.kind)).toEqual(["down", "up", "down", "up"]));
    expect(sent(engine)[2]?.modifiers.shift).toBe(true);
    await userEvent.keyboard("l");
    const line = document.querySelector<HTMLInputElement>("[data-bc-command-line]");
    await waitFor(() => expect(line?.value).toBe("l"));
    // Text waits: the arrows are the command line's.
    canvas().focus();
    fireEvent.keyDown(canvas(), { key: "ArrowLeft", code: "ArrowLeft" });
    expect(sent(engine)).toHaveLength(4);
  });

  it("shows what dragging does in the pointer", async () => {
    const engine = await open();
    const cursor = () => getComputedStyle(canvas()).cursor;
    await waitFor(() => expect(cursor()).toBe("grab"));
    const at = (x: number, button: number) => ({ clientX: 300 + x, clientY: 300, button, pointerId: 1 });
    fireEvent.pointerDown(canvas(), at(0, 0));
    expect(cursor()).toBe("grab");
    fireEvent.pointerMove(canvas(), at(30, -1));
    expect(cursor()).toBe("grabbing");
    fireEvent.pointerUp(canvas(), at(30, 0));
    expect(cursor()).toBe("grab");
    show3dView(engine, { objects: 3, tool: "zoom" });
    await waitFor(() => expect(cursor()).toBe("zoom-in"));
    show3dView(engine, { objects: 3, tool: "select" });
    await waitFor(() => expect(cursor()).toBe("none"));
  });

  it("tells two fingers on a trackpad from a wheel", async () => {
    const engine = await open();
    canvas().dispatchEvent(
      new WheelEvent("wheel", { deltaX: 3, deltaY: 7, bubbles: true, cancelable: true }),
    );
    await waitFor(() => expect(paramsOf(engine, "input.wheel")).toHaveLength(1));
    expect(paramsOf(engine, "input.wheel")[0]).toMatchObject({ deltaX: 3, deltaY: 7, trackpad: true });
  });
});
