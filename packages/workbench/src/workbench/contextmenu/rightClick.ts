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
  timer: ReturnType<typeof setTimeout> | null;
  /** The menu opened already (the button was held). */
  fired: boolean;
  /** Dragging with this press slides the view: it counts as a click only while it does not move. */
  slides: boolean;
}

/** Pixels the pointer may move between press and release and still count as a click (as the engine). */
const CLICK_SLOP = 4;
/** Some systems send `contextmenu` right after the release (ms). */
const LATE_MENU_MS = 100;

/**
 * The secondary button on the canvas. While a command runs, a quick click is Enter and holding the
 * button for the configured time shows the shortcut menu (`timed`, the default), or the button is always
 * Enter (`enter`) or always the menu (`menu`). With no command running it always shows the menu.
 *
 * In the 3D view dragging with the button slides the model. There every press goes to the canvas too, the
 * engine never takes it for Enter, and only a press that did not move is a click: Enter or the menu when
 * the button comes up.
 *
 * It sits in front of the canvas (capture phase) instead of inside it: the canvas forwards presses to
 * the engine, which takes a secondary press for Enter at once, so a press that may turn into a menu must
 * not reach the canvas, and the Enter is sent here when the button comes up in time.
 */
export class RightClickTracker {
  readonly #context: RightClickContext;
  #pending: Pending | null = null;
  /** Until when a `contextmenu` event belongs to a press answered already. */
  #quietUntil = 0;

  constructor(context: RightClickContext) {
    this.#context = context;
  }

  /** A pointer press on the canvas: `swallow` keeps it from the canvas (and so from the engine). */
  press(
    event: { button: number; pointerType: string; clientX: number; clientY: number },
    slides = false,
  ): PressVerdict {
    if (event.button !== 2 || event.pointerType !== "mouse") return "pass";
    this.#cancel();
    const { mode, delay } = this.#context.settings();
    if (slides) {
      this.#wait(event, true, this.#context.running() && mode === "timed" ? delay : null);
      window.addEventListener("pointermove", this.#move, { capture: true });
      return "pass";
    }
    if (!this.#context.running()) return "pass";
    if (mode === "enter") return "pass";
    if (mode === "menu") return "swallow";
    this.#wait(event, false, delay);
    return "swallow";
  }

  /** Keeps the press until it is released, moves away or is held for `delay` (`null`: no menu then). */
  #wait(event: { clientX: number; clientY: number }, slides: boolean, delay: number | null): void {
    const pending: Pending = { x: event.clientX, y: event.clientY, fired: false, slides, timer: null };
    if (delay !== null) {
      pending.timer = setTimeout(() => {
        pending.fired = true;
        this.#context.openMenu({ x: pending.x, y: pending.y });
      }, delay);
    }
    this.#pending = pending;
    window.addEventListener("pointerup", this.#release, { capture: true });
    window.addEventListener("pointercancel", this.#abort, { capture: true });
  }

  readonly #move = (event: PointerEvent) => {
    const pending = this.#pending;
    if (pending === null || Math.hypot(event.clientX - pending.x, event.clientY - pending.y) <= CLICK_SLOP)
      return;
    // The view slides: no click any more, and no menu when the button comes up.
    pending.fired = true;
    if (pending.timer !== null) clearTimeout(pending.timer);
    window.removeEventListener("pointermove", this.#move, { capture: true });
  };

  readonly #release = (event: PointerEvent) => {
    const pending = this.#pending;
    if (event.button !== 2 || pending === null) return;
    // The last moves may come with the release only.
    if (pending.slides) this.#move(event);
    this.#cancel();
    if (pending.slides) this.#quietUntil = performance.now() + LATE_MENU_MS;
    if (pending.fired) return;
    // Released in time: that was a click, and a click is Enter during a command.
    const running = this.#context.running();
    if (pending.slides && (!running || this.#context.settings().mode === "menu"))
      this.#context.openMenu({ x: pending.x, y: pending.y });
    else if (running) this.#context.enter();
  };

  readonly #abort = () => this.#cancel();

  #cancel(): void {
    window.removeEventListener("pointermove", this.#move, { capture: true });
    window.removeEventListener("pointerup", this.#release, { capture: true });
    window.removeEventListener("pointercancel", this.#abort, { capture: true });
    if (this.#pending !== null && this.#pending.timer !== null) clearTimeout(this.#pending.timer);
    this.#pending = null;
  }

  /** A `contextmenu` event over the canvas (some systems send it on press, others on release). */
  menu(): MenuVerdict {
    // The press is still undecided, or was answered when the button came up.
    if (this.#pending?.slides === true || performance.now() < this.#quietUntil) return "suppress";
    if (!this.#context.running()) return "open";
    return this.#context.settings().mode === "menu" ? "open" : "suppress";
  }

  dispose(): void {
    this.#cancel();
  }
}
