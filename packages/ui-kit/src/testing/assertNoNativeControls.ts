/*
 * DOM check for the no-native-controls rule (R-40): call it on a rendered container in a browser or jsdom
 * test and it throws when the markup contains a native drop-down, list, picker, spin box, slider, native
 * tooltip (`title`) or an unthemed checkbox / radio.
 */

export type NativeKind =
  | "select"
  | "datalist"
  | "input-list"
  | "input-color"
  | "input-date"
  | "input-number"
  | "input-range"
  | "input-checkbox-radio"
  | "title-attribute"
  | "svg-title";

export interface NativeControlFinding {
  kind: NativeKind;
  /** A short selector-like description of the element. */
  element: string;
}

export interface NativeControlOptions {
  /** Kinds to ignore, for a screen that has not been migrated yet. */
  allow?: readonly NativeKind[];
}

const DATE_TYPES = ["date", "time", "datetime-local", "month", "week"];

/** A hidden form shim (Radix renders one next to a select or checkbox inside a form): not a visible control. */
function isHiddenShim(element: Element): boolean {
  return element.getAttribute("aria-hidden") === "true" && element.getAttribute("tabindex") === "-1";
}

function describe(element: Element): string {
  const type = element.getAttribute("type");
  const label = element.getAttribute("aria-label") ?? element.getAttribute("title") ?? "";
  return `<${element.localName}${type === null ? "" : ` type="${type}"`}${label === "" ? "" : ` "${label}"`}>`;
}

/** Lists the native controls and native tooltips inside `root`. */
export function findNativeControls(
  root: ParentNode,
  options: NativeControlOptions = {},
): NativeControlFinding[] {
  const allow = new Set(options.allow ?? []);
  const found: NativeControlFinding[] = [];
  const add = (kind: NativeKind, element: Element) => {
    if (!allow.has(kind)) found.push({ kind, element: describe(element) });
  };

  for (const element of root.querySelectorAll("select")) if (!isHiddenShim(element)) add("select", element);
  for (const element of root.querySelectorAll("datalist")) add("datalist", element);
  for (const element of root.querySelectorAll("input[list]")) add("input-list", element);
  for (const element of root.querySelectorAll("input")) {
    const type = (element.getAttribute("type") ?? "text").toLowerCase();
    if (type === "color") add("input-color", element);
    else if (DATE_TYPES.includes(type)) add("input-date", element);
    else if (type === "number") add("input-number", element);
    else if (type === "range") add("input-range", element);
    else if ((type === "checkbox" || type === "radio") && !isHiddenShim(element)) {
      add("input-checkbox-radio", element);
    }
  }
  for (const element of root.querySelectorAll("[title]")) add("title-attribute", element);
  for (const element of root.querySelectorAll("svg title")) add("svg-title", element);
  return found;
}

/** Throws when `root` contains a native control or a native tooltip. */
export function assertNoNativeControls(root: ParentNode, options: NativeControlOptions = {}): void {
  const found = findNativeControls(root, options);
  if (found.length > 0) {
    const lines = found.map((f) => `  ${f.kind}: ${f.element}`).join("\n");
    throw new Error(`Native controls found (R-40):\n${lines}`);
  }
}
