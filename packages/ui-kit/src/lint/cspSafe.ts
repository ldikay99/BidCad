/*
 * Source scanner for the strict content security policy (`style-src 'self'`, no `'unsafe-inline'`). Some Radix
 * primitives inject an inline `<style>` element or a `style` attribute that the policy blocks:
 *
 *  - `Dialog.Overlay` (and the alert dialog's): it wraps `react-remove-scroll`; use `ModalOverlay` from the UI kit;
 *  - `Select`: it also scroll-locks and measures through inline styles; use the UI kit `Select` (a Popover);
 *  - a modal `DropdownMenu` or `ContextMenu` (`modal` is true unless it says `modal={false}`): same lock;
 *  - `react-remove-scroll`, imported directly.
 *
 * Like the native-controls scanner it is text in, violations out: it blanks comments, learns which local names
 * are bound to Radix primitives from the file's imports, and looks at the tags that use them. A file that does
 * not import Radix has nothing to report, so the UI kit components that wrap the primitives correctly (they use
 * `ModalOverlay`, a Popover-based select and `modal={false}`) pass without an allow-list.
 */
import { blankComments } from "./nativeControls.ts";

export type CspRule = "radix-overlay" | "radix-select" | "radix-modal-menu" | "remove-scroll";

export interface CspViolation {
  file: string;
  /** 1-based line of the offending import or tag. */
  line: number;
  rule: CspRule;
  /** What to use instead. */
  fix: string;
  /** The offending text, trimmed. */
  excerpt: string;
}

const FIXES: Record<CspRule, string> = {
  "radix-overlay":
    "use ModalOverlay from @bidcad/ui-kit (Dialog, Sheet and Drawer already do); never Dialog.Overlay",
  "radix-select": "use Select from @bidcad/ui-kit (built on the Popover); never the Radix Select",
  "radix-modal-menu":
    "pass modal={false} to the menu root, or use ContextMenu, MenuBar or OverflowMenu from @bidcad/ui-kit",
  "remove-scroll":
    "lock the page's scroll through document.body.style and data-bc-scroll-locked, as the UI kit does",
};

/** Radix primitives that carry an overlay. */
const DIALOGS = new Set(["Dialog", "AlertDialog"]);
/** Radix primitives that are modal unless told otherwise. */
const MENUS = new Set(["DropdownMenu", "ContextMenu"]);

/** `@radix-ui/react-dialog` -> `Dialog`, `@radix-ui/react-dropdown-menu` -> `DropdownMenu`. */
function primitiveOfPackage(name: string): string {
  return name
    .replace(/^@radix-ui\/react-/, "")
    .split("-")
    .map((word) => word.charAt(0).toUpperCase() + word.slice(1))
    .join("");
}

interface Hit {
  index: number;
  text: string;
}

interface Bindings {
  /** Local name -> Radix primitive name (`DialogPrimitive` -> `Dialog`). */
  readonly local: Map<string, string>;
  /** A named `Overlay` imported straight from a dialog package. */
  readonly overlayNames: Set<string>;
  /** Radix `Select` imports. */
  readonly selects: Hit[];
  readonly removeScroll: Hit[];
}

function readBindings(text: string): Bindings {
  const local = new Map<string, string>();
  const overlayNames = new Set<string>();
  const selects: Hit[] = [];
  const removeScroll: Hit[] = [];
  const importPattern = /import\s+(type\s+)?([^;]*?)\s+from\s+(["'])([^"']+)\3/g;
  for (const match of text.matchAll(importPattern)) {
    if (match[1] !== undefined) continue;
    const clause = match[2] ?? "";
    const from = match[4] ?? "";
    const hit = { index: match.index, text: match[0] };
    if (/^react-remove-scroll(\/|$)/.test(from)) removeScroll.push(hit);
    const umbrella = from === "radix-ui";
    const scoped = /^@radix-ui\/react-[a-z-]+$/.test(from);
    if (!umbrella && !scoped) continue;
    const package_ = primitiveOfPackage(from);
    if (scoped && package_ === "Select") selects.push(hit);
    const namespace = /\*\s+as\s+([A-Za-z0-9_$]+)/.exec(clause);
    if (namespace?.[1] !== undefined && scoped) local.set(namespace[1], package_);
    const defaultName = /^([A-Za-z0-9_$]+)\s*(,|$)/.exec(clause);
    if (defaultName?.[1] !== undefined && scoped) local.set(defaultName[1], package_);
    const braces = /\{([^}]*)\}/.exec(clause)?.[1] ?? "";
    for (const part of braces.split(",")) {
      const [name, alias] = part
        .trim()
        .replace(/^type\s+/, "")
        .split(/\s+as\s+/);
      if (name === undefined || name === "") continue;
      const bound = alias ?? name;
      if (umbrella) {
        local.set(bound, name);
        if (name === "Select") selects.push(hit);
      } else {
        // `import { Overlay, Root } from "@radix-ui/react-dialog"`.
        if (name === "Overlay" && DIALOGS.has(package_)) overlayNames.add(bound);
        if (name === "Root") local.set(bound, `${package_}.Root`);
      }
    }
  }
  return { local, overlayNames, selects, removeScroll };
}

function lineOf(text: string, index: number): number {
  let line = 1;
  for (let i = 0; i < index; i += 1) if (text[i] === "\n") line += 1;
  return line;
}

/** The opening tag starting at `from` (the `<`): up to the `>` that closes it, braces and quotes skipped. */
function openingTag(text: string, from: number): string {
  let depth = 0;
  let quote: string | null = null;
  for (let i = from; i < text.length; i += 1) {
    const c = text[i] ?? "";
    if (quote !== null) {
      if (c === "\\") i += 1;
      else if (c === quote) quote = null;
    } else if (c === '"' || c === "'" || c === "`") quote = c;
    else if (c === "{") depth += 1;
    else if (c === "}") depth -= 1;
    else if (c === ">" && depth === 0) return text.slice(from, i + 1);
  }
  return text.slice(from, from + 120);
}

const shorten = (text: string) => text.replace(/\s+/g, " ").trim().slice(0, 120);
const NON_MODAL = /\bmodal\s*=\s*\{\s*false\s*\}/;

/** Reports what a strict content security policy cannot live with, in one source file's text. */
export function scanSourceForCspHazards(source: string, file = "<source>"): CspViolation[] {
  const text = blankComments(source);
  const found: CspViolation[] = [];
  const add = (rule: CspRule, index: number, shown: string) =>
    found.push({ file, line: lineOf(text, index), rule, fix: FIXES[rule], excerpt: shorten(shown) });

  const bindings = readBindings(text);
  for (const hit of bindings.removeScroll) add("remove-scroll", hit.index, hit.text);
  for (const hit of bindings.selects) add("radix-select", hit.index, hit.text);

  // `<Dialog.Overlay`, `<DialogPrimitive.Overlay`, `<Overlay` (named import), `<DropdownMenu.Root`.
  for (const match of text.matchAll(/<([A-Za-z0-9_$]+)(?:\.([A-Za-z0-9_$]+))?(?![A-Za-z0-9_$])/g)) {
    const owner = match[1] ?? "";
    const member = match[2];
    const primitive = bindings.local.get(owner);
    if (member === undefined) {
      if (bindings.overlayNames.has(owner)) add("radix-overlay", match.index, openingTag(text, match.index));
      const tag = openingTag(text, match.index);
      const [base, part] = (primitive ?? "").split(".");
      if (part === "Root" && base !== undefined && MENUS.has(base) && !NON_MODAL.test(tag)) {
        add("radix-modal-menu", match.index, tag);
      }
      continue;
    }
    if (primitive === undefined) continue;
    const tag = openingTag(text, match.index);
    if (member === "Overlay" && DIALOGS.has(primitive)) add("radix-overlay", match.index, tag);
    if (member === "Root" && MENUS.has(primitive) && !NON_MODAL.test(tag))
      add("radix-modal-menu", match.index, tag);
  }
  return found.sort((a, b) => a.line - b.line);
}

/** One line per violation, for assertion messages. */
export function formatCspViolations(violations: readonly CspViolation[]): string {
  return violations.map((v) => `${v.file}:${v.line} [${v.rule}] ${v.excerpt}\n    -> ${v.fix}`).join("\n");
}
