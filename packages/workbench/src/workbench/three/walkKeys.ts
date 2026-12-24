import type { Modifiers } from "@bidcad/engine-client";
import type { EngineSession } from "../../engine/index.ts";

/** The physical keys the engine walks with (`input.key`), by their `code`. */
export const WALK_CODES: ReadonlySet<string> = new Set([
  "KeyW",
  "KeyA",
  "KeyS",
  "KeyD",
  "KeyQ",
  "KeyE",
  "ArrowUp",
  "ArrowDown",
  "ArrowLeft",
  "ArrowRight",
  "PageUp",
  "PageDown",
]);

const EDITABLE =
  'input, textarea, [contenteditable=""], [contenteditable="true"], [role="dialog"], [role="menu"], [role="listbox"], [role="slider"]';

export interface WalkKey {
  key: string;
  code: string;
}

const NONE: Modifiers = { shift: false, ctrl: false, alt: false, meta: false };

/** A key for the 3D view, whichever half is in use when the plan is beside it. */
export function sendKey(
  session: EngineSession,
  kind: "down" | "up",
  { key, code }: WalkKey,
  modifiers: Modifiers = NONE,
  repeat = false,
): void {
  void session.input("input.key", { kind, key, code, modifiers, repeat, half: "model" });
}

/**
 * While walking, W A S D, the arrows, Q, E, Shift and Esc are the walk's, not the command line's (typing
 * would otherwise start commands). Listens before the workbench and releases held keys when it loses the
 * window. Returns the function that stops listening.
 */
export function captureWalkKeys(session: EngineSession): () => void {
  const held = new Map<string, WalkKey>();
  const release = () => {
    for (const k of held.values()) sendKey(session, "up", k);
    held.clear();
  };
  const takes = (e: KeyboardEvent) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return false;
    if (e.target instanceof Element && e.target.closest(EDITABLE) !== null) return false;
    if (e.key === "Escape") return session.store.getState().running === null;
    return e.key === "Shift" || WALK_CODES.has(e.code);
  };
  const forward = (kind: "down" | "up", e: KeyboardEvent) => {
    if (kind === "up" ? !held.has(e.code) : !takes(e)) return;
    e.preventDefault();
    e.stopPropagation();
    const k = { key: e.key, code: e.code };
    if (kind === "down") held.set(e.code, k);
    else held.delete(e.code);
    sendKey(session, kind, k, { shift: e.shiftKey, ctrl: false, alt: false, meta: false }, e.repeat);
  };
  const down = (e: KeyboardEvent) => forward("down", e);
  const up = (e: KeyboardEvent) => forward("up", e);
  window.addEventListener("keydown", down, true);
  window.addEventListener("keyup", up, true);
  window.addEventListener("blur", release);
  return () => {
    window.removeEventListener("keydown", down, true);
    window.removeEventListener("keyup", up, true);
    window.removeEventListener("blur", release);
    release();
  };
}
