import type { EngineSession } from "../../engine/index.ts";
import { HANDLE_MODES, handlePrefsOf } from "./handlePrefs.ts";
import { sendKey } from "./walkKeys.ts";

/** Keys that make or end a number, or a copy. */
const NUMBER = /^[0-9.,'"/+-]$|^[a-zA-Z ]$/;

/** What a number begins with. */
const BEGINS = /^[0-9.,+-]$/;

const DIGIT = /^Digit([1-5])$/;

const WRITTEN = "input, textarea, select, [contenteditable=true]";

/** Where keys are for something else: what is written, and what lies over the drawing. */
const ELSEWHERE =
  "input, textarea, select, [contenteditable=true], [role=dialog], [role=menu], [role=menubar], [role=listbox], [role=grid], [role=tree]";

/** Shift+1 to Shift+5 while something is selected: what the handle is for. */
function choose(session: EngineSession, e: KeyboardEvent): boolean {
  const n = DIGIT.exec(e.code)?.[1];
  if (n === undefined || !e.shiftKey || e.altKey) return false;
  // A button of the toolbar that was just used may have the focus still.
  if (e.target instanceof Element && e.target.closest(ELSEWHERE) !== null) return false;
  const s = session.store.getState();
  if (s.running !== null || s.selection.length === 0 || s.view3d?.walking === true) return false;
  if (session.commandLine?.hasText() === true) return false;
  const mode = HANDLE_MODES[Number(n) - 1];
  if (mode === undefined) return false;
  handlePrefsOf(session).setState({ mode });
  return true;
}

/** A pointer that went so far from where it was pressed pulls, pixels. */
const PULLS = 3;

/**
 * While something is pulled with the handle what is typed is for it, and not for the command line: a
 * number, its unit, C for a copy, Enter and Escape. Otherwise Shift with a digit chooses what the handle
 * is for. A number begun before the engine has answered the pull waits for that answer. Returns the function
 * that stops listening.
 */
export function captureHandleKeys(session: EngineSession): () => void {
  let pressed: { x: number; y: number } | null = null;
  let pulls = false;
  let early: { key: string; code: string }[] = [];
  const send = () => {
    for (const k of early) sendKey(session, "down", k);
    early = [];
  };
  const press = (e: PointerEvent) => {
    pressed = e.button === 0 && e.target instanceof HTMLCanvasElement ? { x: e.clientX, y: e.clientY } : null;
    pulls = false;
  };
  const move = (e: PointerEvent) => {
    if (pressed !== null && Math.hypot(e.clientX - pressed.x, e.clientY - pressed.y) > PULLS) pulls = true;
  };
  const release = () => {
    send();
    pressed = null;
    pulls = false;
  };
  const answered = session.cursor.subscribe((s) => {
    if (early.length > 0 && s.cursor?.handle?.by !== undefined) send();
  });
  const down = (e: KeyboardEvent) => {
    const hint = session.cursor.getState().cursor?.handle;
    if (e.isComposing || e.ctrlKey || e.metaKey) return;
    // Pulling has the focus on the drawing: who writes elsewhere is done with it, answered or not.
    if (e.target instanceof Element && e.target.closest(WRITTEN) !== null) return;
    // Shift is held for small steps: a digit is a digit all the same.
    const key = e.shiftKey ? (/^Digit([0-9])$/.exec(e.code)?.[1] ?? e.key) : e.key;
    const typed = NUMBER.test(key) || key === "Backspace" || key === "Enter";
    if (hint?.by === undefined) {
      if (hint != null && pulls && typed && (early.length > 0 || BEGINS.test(key))) {
        e.preventDefault();
        e.stopPropagation();
        early.push({ key, code: e.code });
        return;
      }
      // A keyboard whose digits are typed with Shift types them.
      if (/^[0-9]$/.test(e.key) || !choose(session, e)) return;
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    if (hint.asks !== undefined || (!typed && key !== "Escape")) return;
    e.preventDefault();
    e.stopPropagation();
    sendKey(session, "down", { key, code: e.code });
  };
  window.addEventListener("keydown", down, true);
  window.addEventListener("pointerdown", press, true);
  window.addEventListener("pointermove", move, true);
  window.addEventListener("pointerup", release, true);
  window.addEventListener("pointercancel", release, true);
  return () => {
    answered();
    window.removeEventListener("keydown", down, true);
    window.removeEventListener("pointerdown", press, true);
    window.removeEventListener("pointermove", move, true);
    window.removeEventListener("pointerup", release, true);
    window.removeEventListener("pointercancel", release, true);
  };
}
