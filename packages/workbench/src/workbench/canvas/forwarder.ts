import type {
  PointerEvent as EnginePointer,
  WheelEvent as EngineWheel,
  Modifiers,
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

/**
 * Forwards canvas input to the engine without flooding it: pointer moves and wheel steps are coalesced
 * to at most one message per animation frame (the latest position, the summed wheel delta), and a new
 * move is not sent while the previous one is still being answered. Presses and releases go at once,
 * in order, and replace any move not sent yet (they carry their own position).
 */
export class InputForwarder {
  readonly #sink: InputSink;
  readonly #frames: FrameScheduler;
  #frame: number | null = null;
  #move: EnginePointer | null = null;
  #wheel: EngineWheel | null = null;
  #moving = false;
  #disposed = false;

  constructor(sink: InputSink, frames: FrameScheduler = animationFrames) {
    this.#sink = sink;
    this.#frames = frames;
  }

  move(event: EnginePointer): void {
    this.#move = event;
    this.#schedule();
  }

  /** A press, a release or the pointer leaving: sent now. */
  button(event: EnginePointer): void {
    if (this.#disposed) return;
    this.#move = null;
    void this.#sink.pointer(event);
  }

  wheel(event: EngineWheel): void {
    const pending = this.#wheel;
    this.#wheel =
      pending === null || pending.deltaMode !== event.deltaMode
        ? event
        : { ...event, deltaX: pending.deltaX + event.deltaX, deltaY: pending.deltaY + event.deltaY };
    this.#schedule();
  }

  dispose(): void {
    this.#disposed = true;
    if (this.#frame !== null) this.#frames.cancel(this.#frame);
    this.#frame = null;
    this.#move = null;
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
    const move = this.#move;
    if (move === null || this.#moving) return;
    this.#move = null;
    this.#moving = true;
    this.#sink.pointer(move).finally(() => {
      this.#moving = false;
      if (this.#move !== null) this.#schedule();
    });
  }
}
