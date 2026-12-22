import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { RightClickMode } from "../../state/ui.ts";
import { RightClickTracker } from "./rightClick.ts";

const at = (x: number, y: number) => ({ button: 2, pointerType: "mouse", clientX: x, clientY: y });
const send = (type: string, x: number, y: number) =>
  window.dispatchEvent(
    new PointerEvent(type, { button: type === "pointermove" ? -1 : 2, clientX: x, clientY: y }),
  );

describe("the secondary button in the 3D view", () => {
  let mode: RightClickMode;
  let running: boolean;
  const enter = vi.fn();
  const openMenu = vi.fn();
  let tracker: RightClickTracker;

  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "performance"] });
    mode = "timed";
    running = false;
    enter.mockClear();
    openMenu.mockClear();
    tracker = new RightClickTracker({
      settings: () => ({ mode, delay: 250 }),
      running: () => running,
      enter,
      openMenu,
    });
  });
  afterEach(() => {
    tracker.dispose();
    vi.useRealTimers();
  });

  it("slides without a menu: neither the system's event nor the release opens one", () => {
    expect(tracker.press(at(10, 10), true)).toBe("pass");
    // Linux and Mac send it with the press.
    expect(tracker.menu()).toBe("suppress");
    send("pointermove", 40, 10);
    send("pointerup", 80, 10);
    // Windows sends it with the release.
    expect(tracker.menu()).toBe("suppress");
    expect(openMenu).not.toHaveBeenCalled();
    // The keyboard's menu key works again a moment later.
    vi.advanceTimersByTime(200);
    expect(tracker.menu()).toBe("open");
  });

  it("opens the menu once for a click that did not move", () => {
    tracker.press(at(10, 10), true);
    send("pointermove", 12, 11);
    send("pointerup", 12, 11);
    expect(tracker.menu()).toBe("suppress");
    expect(openMenu).toHaveBeenCalledExactlyOnceWith({ x: 10, y: 10 });
  });

  it("notices a drag whose moves only come with the release", () => {
    tracker.press(at(10, 10), true);
    send("pointerup", 60, 10);
    expect(openMenu).not.toHaveBeenCalled();
  });

  it.each<RightClickMode>(["timed", "enter"])("is Enter for a click during a command (%s)", (m) => {
    mode = m;
    running = true;
    expect(tracker.press(at(10, 10), true)).toBe("pass");
    send("pointerup", 10, 10);
    expect(enter).toHaveBeenCalledOnce();
    expect(openMenu).not.toHaveBeenCalled();
    tracker.press(at(10, 10), true);
    send("pointermove", 90, 10);
    send("pointerup", 90, 10);
    expect(enter).toHaveBeenCalledOnce();
  });

  it("shows the menu when it is held during a command, or always when the setting says so", () => {
    running = true;
    tracker.press(at(10, 10), true);
    vi.advanceTimersByTime(300);
    expect(openMenu).toHaveBeenCalledOnce();
    send("pointerup", 10, 10);
    mode = "menu";
    tracker.press(at(20, 20), true);
    send("pointerup", 20, 20);
    expect(openMenu).toHaveBeenCalledTimes(2);
    expect(enter).not.toHaveBeenCalled();
  });
});
