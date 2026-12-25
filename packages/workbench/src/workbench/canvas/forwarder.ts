import type {
  PointerEvent as EnginePointer,
  WheelEvent as EngineWheel,
  Modifiers,
  PointerKind,
} from "@bidcad/engine-client";

/** Where coalesced input goes (the engine session's `send`). */
export interface InputSink {
  pointer(event: EnginePointer): Promise<void>;
  wheel(event: EngineWheel): Promise<void>;
}

export interface FrameScheduler {
  request(callback: () => void): number;
  cancel(handle: number): void;
}

const animationFrames: FrameScheduler = {
  request: (callback) => requestAnimationFrame(callback),
  cancel: (handle) => cancelAnimationFrame(handle),
};

/** Trackpad pinches arrive as ctrl+wheel with small deltas; this makes them zoom like a wheel. */
export const PINCH_GAIN = 6;

export function modifiersOf(e: {
  shiftKey: boolean;
  ctrlKey: boolean;
  altKey: boolean;
  metaKey: boolean;
}): Modifiers {
  return { shift: e.shiftKey, ctrl: e.ctrlKey, alt: e.altKey, meta: e.metaKey };
}

/** What the engine is told of an event over the canvas. */
export function pointerEvent(kind: PointerKind, e: PointerEvent): EnginePointer {
  const event: EnginePointer = {
    kind,
    x: e.offsetX,
    y: e.offsetY,
    button: e.button,
    buttons: e.buttons,
    modifiers: modifiersOf(e),
    time: e.timeStamp,
  };
  // The engine widens its pick, grip and snap reach for fingers; a mouse is the default.
  if (e.pointerType === "pen" || e.pointerType === "touch") {
    event.pointer = e.pointerType;
    event.pointerId = e.pointerId;
  }
  return event;
}

function sameWheel(a: EngineWheel, b: EngineWheel): boolean {
  return (
    a.deltaMode === b.deltaMode &&
    (a.trackpad ?? false) === (b.trackpad ?? false) &&
    (a.modifiers?.ctrl ?? false) === (b.modifiers?.ctrl ?? false)
  );
}

/**
 * Forwards canvas input to the engine without flooding it: pointer moves and wheel steps are coalesced
 * to at most one message per animation frame (the latest position of each finger, the summed wheel
 * delta), and new moves are not sent while the previous ones are still being answered. Presses and
 * releases go at once, in order, and replace the move of their pointer not sent yet (they carry their
 * own position).
 */
export class InputForwarder {
  readonly #sink: InputSink;
  readonly #frames: FrameScheduler;
  #frame: number | null = null;
  /** The latest move of each pointer not sent yet (the mouse has no id). */
  readonly #moves = new Map<number, EnginePointer>();
  #wheel: EngineWheel | null = null;
  #moving = false;
  #disposed = false;

  constructor(sink: InputSink, frames: FrameScheduler = animationFrames) {
    this.#sink = sink;
    this.#frames = frames;
  }

  move(event: EnginePointer): void {
    this.#moves.set(event.pointerId ?? 0, event);
    this.#schedule();
  }

  /** A press, a release or the pointer leaving: sent now. */
  button(event: EnginePointer): void {
    if (this.#disposed) return;
    this.#moves.delete(event.pointerId ?? 0);
    void this.#sink.pointer(event);
  }

  wheel(event: EngineWheel): void {
    const pending = this.#wheel;
    if (pending !== null && !sameWheel(pending, event)) {
      // Another device, or a pinch after a scroll: they mean different things and are not summed.
      this.#wheel = null;
      if (!this.#disposed) void this.#sink.wheel(pending);
    }
    const sum = this.#wheel;
    this.#wheel =
      sum === null
        ? event
        : { ...event, deltaX: sum.deltaX + event.deltaX, deltaY: sum.deltaY + event.deltaY };
    this.#schedule();
  }

  dispose(): void {
    this.#disposed = true;
    if (this.#frame !== null) this.#frames.cancel(this.#frame);
    this.#frame = null;
    this.#moves.clear();
    this.#wheel = null;
  }

  #schedule(): void {
    if (this.#disposed || this.#frame !== null) return;
    this.#frame = this.#frames.request(() => this.#flush());
  }

  #flush(): void {
    this.#frame = null;
    if (this.#disposed) return;
    const wheel = this.#wheel;
    if (wheel !== null) {
      this.#wheel = null;
      void this.#sink.wheel(wheel);
    }
    if (this.#moves.size === 0 || this.#moving) return;
    const moves = [...this.#moves.values()];
    this.#moves.clear();
    this.#moving = true;
    Promise.all(moves.map((move) => this.#sink.pointer(move))).finally(() => {
      this.#moving = false;
      if (this.#moves.size > 0) this.#schedule();
    });
  }
}
