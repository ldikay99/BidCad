import type { KeyboardEvent } from "react";
import { useEngineSession } from "../../../engine/index.ts";
import { timelineOf } from "./control.ts";
import { cameraMark, duplicate, move, spanOf, trackMark } from "./edit.ts";
import { timelinePrefsOf } from "./prefs.ts";

const FIELDS = 'input, textarea, [contenteditable="true"], [role="combobox"]';
const BUTTONS = "button, a[href]";

/** Room between chosen keys and their copies, seconds. */
const AFTER = 1;

/**
 * The keys of the timeline while something in it has the focus. Space plays wherever one last clicked, but a
 * button reached with the keyboard is pressed by it, as everywhere. What is not listed here goes on to the
 * workbench: undo, and typing into the command line.
 */
export function useTimelineKeys(zoom: { by: (f: number) => void; fit: () => void }) {
  const session = useEngineSession();
  const control = timelineOf(session);
  const prefs = timelinePrefsOf(session);

  /** Whether the key was one of these. */
  const act = (e: KeyboardEvent<HTMLElement>): boolean => {
    const { animation, marks, time, part } = control.store.getState();
    if (!animation) return false;
    const { ripple } = prefs.getState();
    if (e.ctrlKey || e.metaKey) {
      switch (e.key.toLowerCase()) {
        case "a":
          control.choose([
            ...animation.keys.map((k) => cameraMark(k.key)),
            ...animation.tracks.flatMap((t) => t.keys.map((_, i) => trackMark(t.channel, i))),
          ]);
          return true;
        case "c":
          return control.copy();
        case "x":
          if (control.copy()) void control.removeChosen(ripple);
          return true;
        case "v":
          void control.paste();
          return true;
        case "d": {
          const span = spanOf(animation, marks);
          if (span) void control.change(duplicate(animation, marks, span.to - span.from + AFTER));
          return true;
        }
        default:
          return false;
      }
    }
    const nudge = (by: number) => {
      const span = spanOf(animation, marks);
      if (span) void control.change(move(animation, marks, Math.max(by, -span.from), ripple).changes);
    };
    const second = control.fps;
    switch (e.key) {
      case " ":
        control.togglePlay();
        return true;
      case "ArrowLeft":
      case "ArrowRight": {
        const frames = (e.key === "ArrowLeft" ? -1 : 1) * (e.shiftKey ? second : 1);
        if (e.altKey) nudge(frames / second);
        else control.step(frames);
        return true;
      }
      case "ArrowUp":
        control.stepKey(-1);
        return true;
      case "ArrowDown":
        control.stepKey(1);
        return true;
      case "Home":
        void control.seek(0);
        return true;
      case "End":
        void control.seek(animation.seconds);
        return true;
      case "Delete":
      case "Backspace":
        void control.removeChosen(ripple);
        return true;
      case "Escape":
        if (marks.size === 0) return false;
        control.choose([]);
        return true;
      // It would repeat the last command of the drawing.
      case "Enter":
        return true;
      case "+":
      case "=":
        zoom.by(1.5);
        return true;
      case "-":
        zoom.by(1 / 1.5);
        return true;
      default:
        break;
    }
    if (e.altKey || e.shiftKey) return false;
    switch (e.key.toLowerCase()) {
      case "k":
        void control.addKey();
        return true;
      case "f":
        zoom.fit();
        return true;
      case "i":
        control.setPlay({
          repeat: "part",
          part: { from: time, to: Math.max(part?.to ?? animation.seconds, time) },
        });
        return true;
      case "o":
        control.setPlay({ repeat: "part", part: { from: Math.min(part?.from ?? 0, time), to: time } });
        return true;
      default:
        return false;
    }
  };

  return (e: KeyboardEvent<HTMLElement>) => {
    const target = e.target instanceof Element ? e.target : null;
    // What is typed in a panel it opened is not for it.
    if (e.defaultPrevented || target === null || !e.currentTarget.contains(target)) return;
    if (target.closest(FIELDS) !== null) return;
    const pressed = (e.key === " " || e.key === "Enter") && target.closest(BUTTONS) !== null;
    if (pressed && (e.key === "Enter" || target.matches(":focus-visible:not([data-mark])"))) return;
    if (!act(e)) return;
    e.preventDefault();
    e.stopPropagation();
  };
}
