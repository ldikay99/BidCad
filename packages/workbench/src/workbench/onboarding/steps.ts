import type { I18n } from "@bidcad/i18n";
import type { Scope } from "./scope.ts";

/**
 * "Your first drawing": the seven steps of the guided tour. A step names the real control it points at
 * (found in the page by its accessible name, with a fallback for layouts where that control sits behind a
 * button, as on a phone) and says, from the engine's state alone, when the person has done it
 * (`isDone`): the tour never asks for a click on "Next" to move on, though it always allows one.
 */

export type StepId = "line" | "typed" | "snap" | "colour" | "layer" | "undo" | "save";

export const STEP_IDS: readonly StepId[] = ["line", "typed", "snap", "colour", "layer", "undo", "save"];
export { STEP_COUNT } from "./stepCount.ts";

/** What the tour reads from the engine's mirror. Plain numbers and flags: cheap to compare. */
export interface Progress {
  /** The active drawing (a new one restarts what a step measures). */
  docUid: string | null;
  entities: number;
  /** The running command, `null` when idle. */
  running: string | null;
  layers: number;
  /** Running object snap is on. */
  osnapOn: boolean;
  /** Coordinates typed at the command line so far. */
  typedPoints: number;
  /** Committed commands that changed a colour, since the tour started. */
  colourChanges: number;
  /** Committed undo commands, since the tour started. */
  undos: number;
  /** The Save As dialog is open. */
  saveAsOpen: boolean;
  /** Id of the newest "Drawing saved" notice (0: none yet). */
  savedNotice: number;
}

export const NO_PROGRESS: Progress = {
  docUid: null,
  entities: 0,
  running: null,
  layers: 0,
  osnapOn: false,
  typedPoints: 0,
  colourChanges: 0,
  undos: 0,
  saveAsOpen: false,
  savedNotice: 0,
};

/** A line (or anything) was drawn since the step began and its command has ended. */
function drewSince(now: Progress, start: Progress): boolean {
  return now.entities > start.entities && now.running === null;
}

/** Has the person done what the step asks? `start` is what the engine showed when the step began. */
export function isDone(id: StepId, now: Progress, start: Progress): boolean {
  switch (id) {
    case "line":
      return drewSince(now, start);
    case "typed":
      return drewSince(now, start) && now.typedPoints > start.typedPoints;
    case "snap":
      return now.osnapOn && drewSince(now, start);
    case "colour":
      return now.colourChanges > start.colourChanges;
    case "layer":
      return now.layers > start.layers;
    case "undo":
      return now.undos > start.undos;
    case "save":
      return now.saveAsOpen || now.savedNotice > start.savedNotice;
  }
}

/** A typed answer that is a point: `20,30`, `-5, 2.5`, `@10<45`, `1,2,3`. */
const POINT_TEXT = /^\s*@?-?\d*\.?\d+\s*(?:,|<)\s*-?\d*\.?\d+/;

export function isTypedPoint(text: string): boolean {
  return POINT_TEXT.test(text);
}

/** A committed command id that changed a colour (the colour picker of a layer, an object or the current colour). */
const COLOUR_COMMAND = /colou?r|chprop|properties\.set|^layer\.(set|modify|new)/i;

export function changesColour(id: string): boolean {
  return COLOUR_COMMAND.test(id);
}

/** An undo, by the name or alias the engine gives the committed record. */
export function isUndo(id: string): boolean {
  return /^(u|undo)$/i.test(id);
}

// ---------------------------------------------------------------- where each step points

/** The visible element with this accessible name (a button, a tab, a menu item) under `root`. */
export function byLabel(root: Scope, label: string, tag = "button"): HTMLElement | null {
  const escaped = label.replaceAll("\\", "\\\\").replaceAll('"', '\\"');
  return firstVisible(root.queryAll(`${tag}[aria-label="${escaped}"]`));
}

/** The visible element matching a selector. */
export function bySelector(root: Scope, selector: string): HTMLElement | null {
  return firstVisible(root.queryAll(selector));
}

/** The visible button with this text (the status bar's SNAP, OSNAP, ... toggles). */
export function byText(root: Scope, text: string, selector = "button"): HTMLElement | null {
  const all = root.queryAll(selector).filter((el) => el.textContent?.trim() === text);
  return firstVisible(all);
}

function firstVisible(elements: Iterable<HTMLElement>): HTMLElement | null {
  for (const el of elements) {
    const rect = el.getBoundingClientRect();
    if (rect.width < 1 || rect.height < 1) continue;
    if (rect.bottom < 0 || rect.right < 0 || rect.top > window.innerHeight || rect.left > window.innerWidth) {
      continue;
    }
    // A control behind a modal drawer is `aria-hidden` but still on screen: the card may point at it.
    if (el.closest("[inert]") !== null) continue;
    return el;
  }
  return null;
}

/** One way to reach a step's control: where it points and what the card says while it does. */
export interface Anchor {
  find(root: Scope): HTMLElement | null;
  body: string;
}

/** A step as the card shows it. Every string is translated here, where `t` is at hand. */
export interface Step {
  id: StepId;
  title: string;
  /** Tried in order; the first whose control is on screen wins. The last always finds something. */
  anchors: readonly Anchor[];
}

const commandLine = (root: Scope, t: I18n["t"]) =>
  bySelector(root, `input[aria-label="${t("Command line")}"]`);

/** The tour's steps, in the person's language. */
export function buildSteps(t: I18n["t"]): readonly Step[] {
  return [
    {
      id: "line",
      title: t("Draw a line"),
      anchors: [
        {
          find: (root) => bySelector(root, 'button[data-command="line"]'),
          body: t("Choose Line, pick two points on the drawing, then press Enter to finish."),
        },
        {
          find: (root) => byLabel(root, t("Tools")),
          body: t("Open Tools and choose Line, pick two points on the drawing, then press Enter."),
        },
        {
          find: (root) => commandLine(root, t),
          body: t("Type L and press Enter, pick two points on the drawing, then press Enter."),
        },
      ],
    },
    {
      id: "typed",
      title: t("Draw by typing coordinates"),
      anchors: [
        {
          find: (root) => commandLine(root, t),
          body: t(
            "Type L and Enter, then 20,20 and Enter, then 80,60 and Enter, then Enter again to finish.",
          ),
        },
      ],
    },
    {
      id: "snap",
      title: t("Snap to an object"),
      anchors: [
        {
          find: (root) => byText(root, "OSNAP"),
          body: t(
            "Keep OSNAP on, then start a new line at the end of a line you drew: the cursor jumps to it.",
          ),
        },
        {
          find: (root) => byLabel(root, t("Drafting aids")),
          body: t("Open Drafting aids and switch OSNAP on, then start a line at the end of another line."),
        },
      ],
    },
    {
      id: "colour",
      title: t("Change a colour"),
      anchors: [
        {
          find: (root) => bySelector(root, '[data-bc-context="properties"] button[aria-label^="Color"]'),
          body: t("Click the colour swatch and pick a colour. Select an object first to recolour it."),
        },
        {
          find: (root) => byLabel(root, t("Properties")),
          body: t("Open Properties, then click the colour swatch and pick a colour."),
        },
      ],
    },
    {
      id: "layer",
      title: t("Add a layer"),
      anchors: [
        {
          find: (root) => byLabel(root, t("New layer")),
          body: t("Layers keep a drawing organised. Press New layer, type a name and press Enter."),
        },
        {
          find: (root) => byLabel(root, t("Layers")),
          body: t("Open Layers, then press New layer, type a name and press Enter."),
        },
      ],
    },
    {
      id: "undo",
      title: t("Undo a change"),
      anchors: [
        {
          find: (root) => byLabel(root, t("Undo")),
          body: t("Made a mistake? Press Undo, or Ctrl+Z, to take back the last change."),
        },
      ],
    },
    {
      id: "save",
      title: t("Save your drawing"),
      anchors: [
        {
          find: (root) => byLabel(root, t("Save")),
          body: t("Press Save, or Ctrl+S, choose a name and confirm: your drawing is kept as a DXF file."),
        },
        {
          find: (root) => byLabel(root, t("Menu")),
          body: t("Open Menu, then File, then Save: your drawing is kept as a DXF file."),
        },
      ],
    },
  ];
}
