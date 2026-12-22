import { describe, expect, it } from "vitest";
import type { FrameScheduler } from "./forwarder.ts";
import { LASSO_HOLD_MS } from "./gesture.ts";
import {
  composeNudges,
  LONG_PRESS_MS,
  NudgeSender,
  nudgeOf,
  type PinchStep,
  pinchStep,
  RawTouches,
  TOUCH_SETTLE_MS,
  TOUCH_SLOP,
  TouchGestures,
  type TouchSample,
  type TouchTimers,
  type ViewNudge,
} from "./touch.ts";

/** Timers and frames run by hand. */
function clock() {
  let now = 0;
  let next = 1;
  const timers = new Map<number, { at: number; callback: () => void }>();
  const frames = new Map<number, () => void>();
  const t: TouchTimers = {
    set: (callback, ms) => {
      const id = next++;
      timers.set(id, { at: now + ms, callback });
      return id;
    },
    clear: (handle) => {
      timers.delete(handle as number);
    },
  };
  const f: FrameScheduler = {
    request: (callback) => {
      const id = next++;
      frames.set(id, callback);
      return id;
    },
    cancel: (handle) => {
      frames.delete(handle);
    },
  };
  return {
    timers: t,
    frames: f,
    get now() {
      return now;
    },
    advance(ms: number) {
      now += ms;
      for (const [id, timer] of [...timers]) {
        if (timer.at <= now) {
          timers.delete(id);
          timer.callback();
        }
      }
    },
    frame() {
      const pending = [...frames.values()];
      frames.clear();
      for (const callback of pending) callback();
    },
  };
}

type Call =
  | ["press", number, number, boolean]
  | ["drag", number, number]
  | ["release", number, number]
  | ["abort"]
  | ["pinch", PinchStep]
  | ["longPress", number, number];

function setup() {
  const c = clock();
  const calls: Call[] = [];
  const gestures = new TouchGestures(
    {
      press: (at, held) => calls.push(["press", at.x, at.y, held]),
      drag: (at) => calls.push(["drag", at.x, at.y]),
      release: (at) => calls.push(["release", at.x, at.y]),
      abort: () => calls.push(["abort"]),
      pinch: (step) => calls.push(["pinch", step]),
      longPress: (at) => calls.push(["longPress", at.x, at.y]),
    },
    c.timers,
    c.frames,
  );
  const at = (id: number, x: number, y: number): TouchSample => ({
    id,
    x,
    y,
    clientX: x + 100,
    clientY: y + 50,
    t: c.now,
  });
  return { c, calls, gestures, at };
}

describe("touch gestures", () => {
  it("replays a tap as a press and a release where the finger touched", () => {
    const { c, calls, gestures, at } = setup();
    gestures.down(at(1, 100, 100));
    expect(calls).toEqual([]);
    c.advance(60);
    gestures.move(at(1, 103, 102));
    gestures.up(at(1, 104, 102));
    expect(calls).toEqual([
      ["press", 100, 100, false],
      ["release", 100, 100],
    ]);
    expect(gestures.state).toBe("idle");
  });

  it("replays a one-finger drag as a press at the touch point followed by the moves", () => {
    const { c, calls, gestures, at } = setup();
    gestures.down(at(1, 100, 100));
    c.advance(TOUCH_SETTLE_MS + 10);
    gestures.move(at(1, 100 + TOUCH_SLOP + 2, 100));
    gestures.move(at(1, 160, 130));
    gestures.up(at(1, 170, 140));
    expect(calls).toEqual([
      ["press", 100, 100, false],
      ["drag", 110, 100],
      ["drag", 160, 130],
      ["release", 170, 140],
    ]);
  });

  it("waits for the touch to settle before a quick drag starts, then starts it by itself", () => {
    const { c, calls, gestures, at } = setup();
    gestures.down(at(1, 100, 100));
    c.advance(10);
    gestures.move(at(1, 130, 100));
    expect(calls).toEqual([]);
    c.advance(TOUCH_SETTLE_MS);
    expect(calls).toEqual([
      ["press", 100, 100, false],
      ["drag", 130, 100],
    ]);
  });

  it("makes a lasso of a drag after the finger rested, as with a mouse", () => {
    const { c, calls, gestures, at } = setup();
    gestures.down(at(1, 100, 100));
    c.advance(LASSO_HOLD_MS + 20);
    gestures.move(at(1, 140, 100));
    expect(calls[0]).toEqual(["press", 100, 100, true]);
  });

  it("turns a quick flick (lifted before it settled) into a drag", () => {
    const { c, calls, gestures, at } = setup();
    gestures.down(at(1, 100, 100));
    c.advance(20);
    gestures.move(at(1, 150, 100));
    gestures.up(at(1, 160, 100));
    expect(calls).toEqual([
      ["press", 100, 100, false],
      ["drag", 150, 100],
      ["release", 160, 100],
    ]);
  });

  it("cancels the first finger's press when a second finger lands, and pinches", () => {
    const { c, calls, gestures, at } = setup();
    gestures.down(at(1, 100, 100));
    c.advance(30);
    gestures.down(at(2, 200, 100));
    expect(gestures.state).toBe("pinch");
    gestures.move(at(1, 50, 100));
    gestures.move(at(2, 250, 100));
    c.frame();
    gestures.up(at(1, 50, 100));
    gestures.up(at(2, 250, 100));
    c.advance(LONG_PRESS_MS * 2);
    expect(calls).toEqual([["pinch", { factor: 2, from: { x: 150, y: 100 }, to: { x: 150, y: 100 } }]]);
    expect(gestures.state).toBe("idle");
  });

  it("pans with two fingers moving together, one step per frame", () => {
    const { calls, gestures, at } = setup();
    gestures.down(at(1, 100, 100));
    gestures.down(at(2, 200, 100));
    gestures.move(at(1, 110, 100));
    gestures.move(at(2, 210, 100));
    gestures.move(at(1, 120, 105));
    gestures.move(at(2, 220, 105));
    expect(calls).toEqual([]);
    gestures.up(at(2, 220, 105));
    // The lifted finger flushes the motion so far.
    expect(calls).toEqual([["pinch", { factor: 1, from: { x: 150, y: 100 }, to: { x: 170, y: 105 } }]]);
    // The finger left behind does nothing.
    gestures.move(at(1, 300, 300));
    gestures.up(at(1, 300, 300));
    expect(calls).toHaveLength(1);
  });

  it("opens the shortcut menu for a finger held still, and nothing else", () => {
    const { c, calls, gestures, at } = setup();
    gestures.down(at(1, 100, 100));
    c.advance(LONG_PRESS_MS - 1);
    gestures.move(at(1, 100 + TOUCH_SLOP, 100));
    expect(calls).toEqual([]);
    c.advance(1);
    expect(calls).toEqual([["longPress", 100, 100]]);
    gestures.move(at(1, 200, 200));
    gestures.up(at(1, 200, 200));
    expect(calls).toHaveLength(1);
  });

  it("has no long press once the finger moved", () => {
    const { c, calls, gestures, at } = setup();
    gestures.down(at(1, 100, 100));
    c.advance(TOUCH_SETTLE_MS);
    gestures.move(at(1, 130, 100));
    c.advance(LONG_PRESS_MS * 2);
    expect(calls.some((call) => call[0] === "longPress")).toBe(false);
  });

  it("ignores a second finger once a one-finger drag is under way", () => {
    const { c, calls, gestures, at } = setup();
    gestures.down(at(1, 100, 100));
    c.advance(TOUCH_SETTLE_MS);
    gestures.move(at(1, 130, 100));
    gestures.down(at(2, 300, 300));
    gestures.move(at(2, 320, 300));
    gestures.up(at(2, 320, 300));
    gestures.move(at(1, 140, 100));
    gestures.up(at(1, 140, 100));
    expect(calls.map((call) => call[0])).toEqual(["press", "drag", "drag", "release"]);
  });

  it("starts afresh after a reset, even when a finger's release was lost", () => {
    const { calls, gestures, at } = setup();
    gestures.down(at(1, 100, 100));
    gestures.down(at(2, 200, 100));
    gestures.up(at(2, 200, 100));
    expect(gestures.state).toBe("done");
    gestures.reset();
    gestures.down(at(7, 50, 50));
    gestures.up(at(7, 50, 50));
    expect(calls).toEqual([
      ["press", 50, 50, false],
      ["release", 50, 50],
    ]);
  });

  it("forgets a finger the system took, aborting a drag", () => {
    const { c, calls, gestures, at } = setup();
    gestures.down(at(1, 100, 100));
    gestures.cancel(at(1, 100, 100));
    c.advance(LONG_PRESS_MS);
    expect(calls).toEqual([]);
    gestures.down(at(3, 100, 100));
    c.advance(TOUCH_SETTLE_MS);
    gestures.move(at(3, 130, 100));
    gestures.cancel(at(3, 130, 100));
    expect(calls.map((call) => call[0])).toEqual(["press", "drag", "abort"]);
    expect(gestures.state).toBe("idle");
  });
});

describe("pinch steps", () => {
  it("zooms by the ratio of the finger spreads about the old midpoint", () => {
    const step = pinchStep({ mid: { x: 10, y: 20 }, spread: 50 }, { mid: { x: 30, y: 20 }, spread: 100 });
    expect(step).toEqual({ factor: 2, from: { x: 10, y: 20 }, to: { x: 30, y: 20 } });
    expect(pinchStep({ mid: { x: 1, y: 1 }, spread: 5 }, { mid: { x: 1, y: 1 }, spread: 5 })).toBeNull();
  });

  it("never zooms wildly or with fingers on top of each other", () => {
    expect(pinchStep({ mid: { x: 0, y: 0 }, spread: 0 }, { mid: { x: 0, y: 5 }, spread: 80 })?.factor).toBe(
      1,
    );
    expect(pinchStep({ mid: { x: 0, y: 0 }, spread: 2 }, { mid: { x: 0, y: 0 }, spread: 900 })?.factor).toBe(
      8,
    );
  });

  it("keeps the drawing point under the old midpoint under the new one", () => {
    const size = { width: 800, height: 600 };
    const step: PinchStep = { factor: 2, from: { x: 600, y: 200 }, to: { x: 620, y: 210 } };
    const n = nudgeOf(step, size);
    // Zoom about the centre (400, 300), then pan: where does the screen point `from` end up?
    const zoomed = { x: 400 + (600 - 400) * n.factor, y: 300 + (200 - 300) * n.factor };
    expect({ x: zoomed.x + n.dx, y: zoomed.y + n.dy }).toEqual(step.to);
  });

  it("folds nudges together as if applied one after the other", () => {
    const apply = (n: ViewNudge, x: number) => 400 + (x - 400) * n.factor + n.dx;
    const a: ViewNudge = { factor: 1.5, dx: 10, dy: -4 };
    const b: ViewNudge = { factor: 0.5, dx: -3, dy: 7 };
    const ab = composeNudges(a, b);
    expect(apply(ab, 123)).toBeCloseTo(apply(b, apply(a, 123)));
    expect(ab.dy).toBeCloseTo(-4 * 0.5 + 7);
  });
});

describe("nudge sender", () => {
  it("sends one nudge at a time and folds the ones that wait", async () => {
    const sent: ViewNudge[] = [];
    let answer: () => void = () => undefined;
    const sender = new NudgeSender((n) => {
      sent.push(n);
      return new Promise<void>((done) => {
        answer = done;
      });
    });
    sender.push({ factor: 2, dx: 1, dy: 0 });
    sender.push({ factor: 2, dx: 0, dy: 1 });
    sender.push({ factor: 1, dx: 5, dy: 0 });
    expect(sent).toEqual([{ factor: 2, dx: 1, dy: 0 }]);
    answer();
    await new Promise((done) => setTimeout(done, 0));
    expect(sent).toEqual([
      { factor: 2, dx: 1, dy: 0 },
      { factor: 2, dx: 5, dy: 1 },
    ]);
    sender.dispose();
    sender.push({ factor: 3, dx: 0, dy: 0 });
    answer();
    await new Promise((done) => setTimeout(done, 0));
    expect(sent).toHaveLength(2);
  });
});

describe("fingers the engine reads itself (the 3D view)", () => {
  const sample = (id: number, x: number, y: number): TouchSample => ({
    id,
    x,
    y,
    clientX: x,
    clientY: y,
    t: 0,
  });
  function raw() {
    const c = clock();
    const sent: string[] = [];
    const touches = new RawTouches(
      {
        send: (kind, at) => sent.push(`${kind} ${at.id} ${at.x},${at.y}`),
        longPress: (at) => sent.push(`long ${at.id}`),
      },
      c.timers,
    );
    return { c, sent, touches };
  }

  it("forwards every finger as it is: two of them turn into a pan and a pinch in the engine", () => {
    const { c, sent, touches } = raw();
    touches.down(sample(1, 10, 10));
    touches.down(sample(2, 90, 10));
    touches.move(sample(1, 5, 10));
    touches.move(sample(2, 95, 10));
    touches.up(sample(1, 5, 10));
    touches.cancel(sample(2, 95, 10));
    c.advance(LONG_PRESS_MS * 2);
    expect(sent).toEqual([
      "down 1 10,10",
      "down 2 90,10",
      "move 1 5,10",
      "move 2 95,10",
      "up 1 5,10",
      "leave 2 95,10",
    ]);
  });

  it("keeps a finger held still: taken back without a click, then the long press", () => {
    const { c, sent, touches } = raw();
    touches.down(sample(1, 10, 10));
    // A little wandering is still a hold, and is not sent.
    touches.move(sample(1, 10 + TOUCH_SLOP, 10));
    c.advance(LONG_PRESS_MS);
    expect(sent).toEqual(["down 1 10,10", "leave 1 10,10", "long 1"]);
    touches.up(sample(1, 10, 10));
    expect(sent).toHaveLength(3);
  });

  it("is no long press once the finger moves, and reset lets every finger go", () => {
    const { c, sent, touches } = raw();
    touches.down(sample(1, 10, 10));
    touches.move(sample(1, 60, 10));
    c.advance(LONG_PRESS_MS);
    touches.reset();
    expect(sent).toEqual(["down 1 10,10", "move 1 60,10", "leave 1 10,10"]);
    expect(touches.has(1)).toBe(false);
  });
});
