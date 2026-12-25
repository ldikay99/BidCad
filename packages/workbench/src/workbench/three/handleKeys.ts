import type { PointerEvent as EnginePointer } from "@bidcad/engine-client";
import type { EngineSession } from "../../engine/index.ts";
import { pointerEvent } from "../canvas/forwarder.ts";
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

/** A pointer that went so far from where it was pressed pulls, pixels: the engine's `CLICK_SLOP`. */
const PULLS = 4;

/** A press on the drawing. */
interface Press {
  id: number;
  touch: boolean;
  x: number;
  y: number;
  /** The last place that was far enough to pull. */
  far: EnginePointer | null;
  /** Enter or Escape ended the pull, though the button is still down. */
  over: boolean;
}

/**
 * While something is pulled with the handle what is typed is for it, and not for the command line: a
 * number, its unit, C for a copy, Enter and Escape. Otherwise Shift with a digit chooses what the handle
 * is for. A number begun before the engine has answered the pull waits for that answer. The engine may be
 * a second behind, so whether a pull is over is known here, by the button and by Enter and Escape, and not
 * by its last answer. A pull whose release never came (the window lost the pointer) is given up. Returns the
 * function that stops listening.
 */
export function captureHandleKeys(session: EngineSession): () => void {
  let pressed: Press | null = null;
  let early: { key: string; code: string }[] = [];
  const hintOf = () => session.cursor.getState().cursor?.handle;
  const send = () => {
    for (const k of early) sendKey(session, "down", k);
    early = [];
  };
  /** Nobody let go of it: it goes back. Fingers have an event of their own for that. */
  const giveUp = () => {
    // What ended it may not have been sent yet.
    const held = pressed?.over === false || early.length > 0;
    early = [];
    if (held && pressed?.far != null && !pressed.touch && hintOf() != null)
      void session.input("input.pointer", { ...pressed.far, kind: "leave", buttons: 0 });
    pressed = null;
  };
  const press = (e: PointerEvent) => {
    // Another finger beside the one that pulls.
    if (pressed !== null && e.pointerId !== pressed.id && !e.isPrimary) return;
    giveUp();
    if (e.button !== 0 || !(e.target instanceof HTMLCanvasElement)) return;
    const touch = e.pointerType === "touch";
    pressed = { id: e.pointerId, touch, x: e.clientX, y: e.clientY, far: null, over: false };
  };
  const move = (e: PointerEvent) => {
    if (pressed === null || e.pointerId !== pressed.id) return;
    if (!pressed.touch && (e.buttons & 1) === 0) giveUp();
    else if (Math.hypot(e.clientX - pressed.x, e.clientY - pressed.y) > PULLS)
      pressed.far = pointerEvent("move", e);
  };
  const release = (e: PointerEvent) => {
    if (e.pointerId !== pressed?.id) return;
    // The engine may not have been told yet that it was pulled: a number is only for what was.
    if (early.length > 0 && pressed.far !== null) void session.input("input.pointer", pressed.far);
    send();
    pressed = null;
  };
  const cancel = (e: PointerEvent) => {
    if (e.pointerId === pressed?.id) giveUp();
  };
  const answered = session.cursor.subscribe((s) => {
    if (early.length > 0 && s.cursor?.handle?.by !== undefined) send();
  });
  const down = (e: KeyboardEvent) => {
    const hint = hintOf();
    if (e.isComposing || e.ctrlKey || e.metaKey) return;
    // Pulling has the focus on the drawing: who writes elsewhere is done with it, answered or not.
    if (e.target instanceof Element && e.target.closest(WRITTEN) !== null) return;
    if (hint?.asks !== undefined) return;
    const pull = pressed?.over === false ? pressed : null;
    // Shift is held for small steps: a digit is a digit all the same.
    const key = e.shiftKey ? (/^Digit([0-9])$/.exec(e.code)?.[1] ?? e.key) : e.key;
    const ends = key === "Enter" || key === "Escape";
    const typed = NUMBER.test(key) || key === "Backspace" || ends;
    const told = hint?.by !== undefined;
    const waits =
      hint != null && pull?.far != null && (early.length > 0 || BEGINS.test(key) || key === "Escape");
    if (pull === null || !typed || !(told || waits)) {
      if (pull !== null && told) return;
      // A keyboard whose digits are typed with Shift types them.
      if (/^[0-9]$/.test(e.key) || !choose(session, e)) return;
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    e.preventDefault();
    e.stopPropagation();
    if (ends) pull.over = true;
    if (!told) early.push({ key, code: e.code });
    // Space is for between a number and its unit; alone it would repeat the last command.
    else if (key !== " " || hint.text !== undefined) sendKey(session, "down", { key, code: e.code });
  };
  window.addEventListener("keydown", down, true);
  window.addEventListener("pointerdown", press, true);
  window.addEventListener("pointermove", move, true);
  window.addEventListener("pointerup", release, true);
  window.addEventListener("pointercancel", cancel, true);
  return () => {
    answered();
    window.removeEventListener("keydown", down, true);
    window.removeEventListener("pointerdown", press, true);
    window.removeEventListener("pointermove", move, true);
    window.removeEventListener("pointerup", release, true);
    window.removeEventListener("pointercancel", cancel, true);
  };
}
