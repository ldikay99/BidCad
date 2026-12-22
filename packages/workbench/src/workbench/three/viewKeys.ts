import type { EngineSession } from "../../engine/index.ts";
import { sendKey, type WalkKey } from "./walkKeys.ts";

const ARROWS: ReadonlySet<string> = new Set(["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"]);
const ZOOM: ReadonlySet<string> = new Set(["+", "=", "-", "_"]);

/**
 * Whether a key moves the 3D view instead of going to the command line. `idle`: no command runs;
 * `selected`: something is selected.
 */
export function isViewKey(
  e: Pick<KeyboardEvent, "key" | "code" | "ctrlKey" | "metaKey" | "altKey">,
  { idle, selected }: { idle: boolean; selected: boolean },
): boolean {
  if (e.ctrlKey || e.metaKey || e.altKey) return false;
  // A command may want a number (`-3`) or a keyword: only the arrows and Home are never text.
  if (ARROWS.has(e.code) || e.key === "Home") return true;
  if (!idle) return false;
  return ZOOM.has(e.key) || (selected && e.key.toLowerCase() === "f");
}

/**
 * The keys that move the 3D view while the canvas has the focus and nothing is typed: arrows turn, with
 * Shift they slide, + and - zoom, Home shows everything and F goes to the selection. Everything else is
 * typed into the command line as always. Returns the function that stops listening.
 */
export function captureViewKeys(session: EngineSession): () => void {
  const held = new Map<string, WalkKey>();
  const release = () => {
    for (const k of held.values()) sendKey(session, "up", k);
    held.clear();
  };
  const onCanvas = (target: EventTarget | null) =>
    target === document.body || (target instanceof HTMLCanvasElement && target.id === "bc-canvas");
  const down = (e: KeyboardEvent) => {
    if (e.defaultPrevented || e.isComposing || !onCanvas(e.target)) return;
    if (session.commandLine?.hasText() === true) return;
    const s = session.store.getState();
    if (!isViewKey(e, { idle: s.running === null, selected: s.selection.length > 0 })) return;
    e.preventDefault();
    e.stopPropagation();
    // The engine goes on by itself while a key is held.
    if (e.repeat && held.has(e.code)) return;
    const k = { key: e.key, code: e.code };
    // Shift changes what an arrow does: what it did until now ends first.
    if (held.has(e.code)) sendKey(session, "up", k);
    held.set(e.code, k);
    sendKey(session, "down", k, { shift: e.shiftKey, ctrl: false, alt: false, meta: false });
  };
  const up = (e: KeyboardEvent) => {
    const k = held.get(e.code);
    if (k === undefined) return;
    held.delete(e.code);
    sendKey(session, "up", k);
  };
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
