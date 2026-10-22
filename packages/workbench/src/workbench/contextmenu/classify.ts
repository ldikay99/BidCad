import type { ContextTarget } from "./model.ts";

/** The engine's name for model space (the first tab of the layout strip). */
const MODEL = "Model";

/** Fields where the browser's own menu (cut, copy, paste) is what a person expects. */
export function isEditable(element: Element): boolean {
  return element.closest('input, textarea, select, [contenteditable=""], [contenteditable="true"]') !== null;
}

/**
 * Which place of the workbench an element is in, for the shortcut menu. Places mark themselves with
 * `data-bc-context` (file tabs, the command line, the palettes); the canvas is its host element, and the
 * layout tabs are the tab strip of the status bar.
 */
export function classifyTarget(element: Element): ContextTarget | null {
  if (element.closest('[data-testid="canvas-host"]') !== null) return { kind: "canvas" };
  if (element.closest('[data-bc-context="commandLine"]') !== null) return { kind: "commandLine" };

  const fileTab = element.closest('[data-bc-context="fileTab"]');
  if (fileTab !== null) {
    const index = Number(fileTab.getAttribute("data-bc-doc"));
    return Number.isInteger(index) ? { kind: "fileTab", index } : null;
  }

  const strip = element.closest('footer [role="tablist"]');
  if (strip !== null) {
    const tab = element.closest('[role="tab"]');
    if (tab === null) return { kind: "layoutTab", name: null };
    const tabs = [...strip.querySelectorAll('[role="tab"]')];
    // The first tab is model space (its label is translated; its engine name is not).
    return { kind: "layoutTab", name: tabs.indexOf(tab) === 0 ? MODEL : (tab.textContent ?? "").trim() };
  }

  if (element.closest('[data-bc-context="layers"]') !== null) {
    const row = element.closest('[role="row"][data-layer]');
    return { kind: "layers", name: row?.getAttribute("data-layer") ?? null };
  }
  if (element.closest('[data-bc-context="properties"]') !== null) return { kind: "properties" };
  return null;
}
