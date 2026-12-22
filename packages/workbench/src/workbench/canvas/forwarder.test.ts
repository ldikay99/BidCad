import type { PointerEvent as EnginePointer, WheelEvent as EngineWheel } from "@bidcad/engine-client";
import { describe, expect, it } from "vitest";
import { type FrameScheduler, InputForwarder } from "./forwarder.ts";

function frames() {
  let queue: Array<() => void> = [];
  const scheduler: FrameScheduler = {
    request: (cb) => queue.push(cb),
    cancel: () => {
      queue = [];
    },
  };
  return {
    scheduler,
    pending: () => queue.length,
    tick: () => {
      const run = queue;
      queue = [];
      for (const cb of run) cb();
    },
  };
}

const mods = { shift: false, ctrl: false, alt: false, meta: false };
const at = (kind: EnginePointer["kind"], x: number, y: number): EnginePointer => ({
  kind,
  x,
  y,
  button: kind === "move" ? -1 : 0,
  buttons: 0,
  modifiers: mods,
  time: 0,
});
const wheel = (deltaY: number, deltaMode = 0): EngineWheel => ({
  x: 1,
  y: 2,
  deltaX: 0,
  deltaY,
  deltaMode,
  modifiers: mods,
});

function sink() {
  const sent: Array<EnginePointer | EngineWheel> = [];
  const resolvers: Array<() => void> = [];
  return {
    sent,
    answer: () => resolvers.shift()?.(),
    pointer: (e: EnginePointer) => {
      sent.push(e);
      return new Promise<void>((resolve) => resolvers.push(resolve));
    },
    wheel: (e: EngineWheel) => {
      sent.push(e);
      return Promise.resolve();
    },
  };
}

describe("input forwarding", () => {
  it("sends one move per frame: the latest position", () => {
    const f = frames();
    const s = sink();
    const fw = new InputForwarder(s, f.scheduler);
    fw.move(at("move", 1, 1));
    fw.move(at("move", 2, 2));
    fw.move(at("move", 3, 3));
    expect(f.pending()).toBe(1);
    expect(s.sent).toEqual([]);
    f.tick();
    expect(s.sent).toEqual([at("move", 3, 3)]);
  });

  it("waits for the previous move's answer before sending another", async () => {
    const f = frames();
    const s = sink();
    const fw = new InputForwarder(s, f.scheduler);
    fw.move(at("move", 1, 1));
    f.tick();
    fw.move(at("move", 2, 2));
    f.tick();
    expect(s.sent).toHaveLength(1);
    s.answer();
    await Promise.resolve();
    await Promise.resolve();
    f.tick();
    expect(s.sent).toEqual([at("move", 1, 1), at("move", 2, 2)]);
  });

  it("sends presses at once and drops the move they overtake", () => {
    const f = frames();
    const s = sink();
    const fw = new InputForwarder(s, f.scheduler);
    fw.move(at("move", 1, 1));
    fw.button(at("down", 5, 5));
    f.tick();
    expect(s.sent).toEqual([at("down", 5, 5)]);
  });

  it("keeps the latest move of every finger, and a press drops only its own", async () => {
    const f = frames();
    const s = sink();
    const fw = new InputForwarder(s, f.scheduler);
    const finger = (id: number, x: number): EnginePointer => ({ ...at("move", x, x), pointerId: id });
    fw.move(finger(7, 1));
    fw.move(finger(8, 2));
    fw.move(finger(7, 3));
    f.tick();
    expect(s.sent).toEqual([finger(7, 3), finger(8, 2)]);
    s.answer();
    s.answer();
    fw.move(finger(7, 4));
    fw.move(finger(8, 5));
    const up: EnginePointer = { ...at("up", 9, 9), pointerId: 7 };
    fw.button(up);
    // Both moves were answered: the other finger's waiting move goes now.
    await new Promise((done) => setTimeout(done, 0));
    f.tick();
    expect(s.sent.slice(2)).toEqual([up, finger(8, 5)]);
  });

  it("sums wheel steps of a frame", () => {
    const f = frames();
    const s = sink();
    const fw = new InputForwarder(s, f.scheduler);
    fw.wheel(wheel(100));
    fw.wheel(wheel(-30));
    f.tick();
    expect(s.sent).toEqual([wheel(70)]);
    fw.wheel(wheel(1, 1));
    fw.wheel(wheel(2, 0));
    f.tick();
    expect(s.sent.at(-1)).toEqual(wheel(2, 0));
  });

  it("does not sum a scroll of two fingers and a pinch, and loses neither", () => {
    const f = frames();
    const s = sink();
    const fw = new InputForwarder(s, f.scheduler);
    const scroll = { ...wheel(5), trackpad: true };
    const pinch = { ...wheel(-9), trackpad: true, modifiers: { ...mods, ctrl: true } };
    fw.wheel(scroll);
    fw.wheel(scroll);
    fw.wheel(pinch);
    f.tick();
    expect(s.sent).toEqual([{ ...scroll, deltaY: 10 }, pinch]);
  });

  it("sends nothing after dispose", () => {
    const f = frames();
    const s = sink();
    const fw = new InputForwarder(s, f.scheduler);
    fw.move(at("move", 1, 1));
    fw.dispose();
    f.tick();
    fw.button(at("down", 1, 1));
    expect(s.sent).toEqual([]);
  });
});
