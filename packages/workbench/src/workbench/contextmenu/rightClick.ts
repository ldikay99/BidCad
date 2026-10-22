import type { RightClickMode } from "../../state/ui.ts";

/** What the workbench tells the right-click logic about the moment. */
export interface RightClickContext {
  /** The setting (Options > User Preferences) and its hold time in milliseconds. */
  settings(): { mode: RightClickMode; delay: number };
  /** A command is running (the prompt waits for input). */
  running(): boolean;
  /** Enter, as at the keyboard. */
  enter(): void;
  /** Shows the shortcut menu where the button went down. */
  openMenu(at: { x: number; y: number }): void;
}

/** What to do with the pointer press the canvas is about to receive. */
export type PressVerdict = "pass" | "swallow";
/** What to do with a `contextmenu` event over the canvas. */
export type MenuVerdict = "open" | "suppress";

interface Pending {
  x: number;
  y: number;
  timer: ReturnType<typeof setTimeout>;
  fired: boolean;
}

/**
 * The secondary button on the canvas. While a command runs, a quick click is Enter and holding the
 * button for the configured time shows the shortcut menu (`timed`, the default), or the button is always
 * Enter (`enter`) or always the menu (`menu`). With no command running it always shows the menu.
 *
 * It sits in front of the canvas (capture phase) instead of inside it: the canvas forwards presses to
 * the engine, which takes a secondary press for Enter at once, so a press that may turn into a menu must
 * not reach the canvas, and the Enter is sent here when the button comes up in time.
 */
export class RightClickTracker {
  readonly #context: RightClickContext;
  #pending: Pending | null = null;

  constructor(context: RightClickContext) {
    this.#context = context;
  }

  /** A pointer press on the canvas: `swallow` keeps it from the canvas (and so from the engine). */
  press(event: { button: number; pointerType: string; clientX: number; clientY: number }): PressVerdict {
    if (event.button !== 2 || event.pointerType !== "mouse") return "pass";
    this.#cancel();
    if (!this.#context.running()) return "pass";
    const { mode, delay } = this.#context.settings();
    if (mode === "enter") return "pass";
    if (mode === "menu") return "swallow";
    const pending: Pending = {
      x: event.clientX,
      y: event.clientY,
      fired: false,
      timer: setTimeout(() => {
        pending.fired = true;
        this.#context.openMenu({ x: pending.x, y: pending.y });
      }, delay),
    };
    this.#pending = pending;
    window.addEventListener("pointerup", this.#release, { capture: true, once: true });
    window.addEventListener("pointercancel", this.#abort, { capture: true, once: true });
    return "swallow";
  }

  readonly #release = (event: PointerEvent) => {
    window.removeEventListener("pointercancel", this.#abort, { capture: true });
    const pending = this.#pending;
    if (event.button !== 2 || pending === null) return;
    this.#pending = null;
    clearTimeout(pending.timer);
    // Released in time: that was a click, and a click is Enter.
    if (!pending.fired && this.#context.running()) this.#context.enter();
  };

  readonly #abort = () => {
    window.removeEventListener("pointerup", this.#release, { capture: true });
    this.#cancel();
  };

  #cancel(): void {
    if (this.#pending !== null) clearTimeout(this.#pending.timer);
    this.#pending = null;
  }

  /** A `contextmenu` event over the canvas (some systems send it on press, others on release). */
  menu(): MenuVerdict {
    if (!this.#context.running()) return "open";
    return this.#context.settings().mode === "menu" ? "open" : "suppress";
  }

  dispose(): void {
    window.removeEventListener("pointerup", this.#release, { capture: true });
    window.removeEventListener("pointercancel", this.#abort, { capture: true });
    this.#cancel();
  }
}
