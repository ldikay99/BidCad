import type { I18n } from "@bidcad/i18n";

/** How long one hint stays before the next one replaces it. */
export const HINT_ROTATE_MS = 12_000;

/**
 * The command hints: one short line at a time, shown at the command line while it is empty and idle. Each is
 * a real alias or key of the engine (the onboarding e2e spec types each alias at the command line). Words are English
 * source text, translated where shown.
 */
export function hintTexts(t: I18n["t"]): readonly string[] {
  return [
    t("Type L for Line"),
    t("Press F8 for Ortho"),
    t("Type C for Circle"),
    t("Press F3 for Object Snap"),
    t("Type M for Move"),
    t("Type TR for Trim"),
    t("Type O for Offset"),
    t("Press Esc to cancel a command"),
    t("Press Enter to repeat the last command"),
    t("Type U to undo"),
    t("Type Z, then E to see the whole drawing"),
    t("Press F1 for the list of commands"),
  ];
}

/** The next hint's index after `index` (wraps; a list that is empty stays at 0). */
export function nextHint(index: number, count: number): number {
  return count <= 1 ? 0 : (index + 1) % count;
}
