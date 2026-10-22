import type { JsonValue } from "@bidcad/engine-client";
import { asObject, bool, type JsonObject, num } from "../common/json.ts";

/** SELECTIONPREVIEW bits: preview while no command runs, and while a command asks for objects. */
const PREVIEW_IDLE = 1;
const PREVIEW_COMMAND = 2;

/** What the Options dialog edits in the engine (its profile variables and the autosave interval). */
export interface OptionsValues {
  // Display
  /** CURSORSIZE: crosshair size, percent of the screen. */
  cursorSize: number;
  lineweightDisplay: boolean;
  quickProperties: boolean;
  selectionArea: boolean;
  selectionAreaOpacity: number;
  // Open and Save
  /** SAVETIME: minutes between automatic saves (0 turns it off). */
  autosaveMinutes: number;
  // Drafting
  /** APERTURE: object snap target size, pixels. */
  aperture: number;
  snapToHatch: boolean;
  // Selection
  pickBox: number;
  /** PICKFIRST: objects may be selected before a command. */
  noun: boolean;
  /** PICKADD off: Shift adds to the selection. */
  shiftToAdd: boolean;
  /** PICKDRAG on: a window is drawn by pressing and dragging. */
  pressAndDrag: boolean;
  /** GRIPS: 0 off, 1 on, 2 on and shown on blocks' insertion points only. */
  grips: number;
  gripSize: number;
  gripObjectLimit: number;
  previewIdle: boolean;
  previewCommand: boolean;
}

export const DEFAULT_OPTIONS: OptionsValues = {
  cursorSize: 5,
  lineweightDisplay: false,
  quickProperties: false,
  selectionArea: true,
  selectionAreaOpacity: 25,
  autosaveMinutes: 10,
  aperture: 10,
  snapToHatch: false,
  pickBox: 3,
  noun: true,
  shiftToAdd: false,
  pressAndDrag: true,
  grips: 1,
  gripSize: 5,
  gripObjectLimit: 100,
  previewIdle: true,
  previewCommand: true,
};

/** The profile variables the dialog reads and writes (all of them accepted by the `options` command). */
export const OPTION_VARS = [
  "CURSORSIZE",
  "LWDISPLAY",
  "QPMODE",
  "SELECTIONAREA",
  "SELECTIONAREAOPACITY",
  "APERTURE",
  "OSNAPHATCH",
  "PICKBOX",
  "PICKFIRST",
  "PICKADD",
  "PICKDRAG",
  "GRIPS",
  "GRIPSIZE",
  "GRIPOBJLIMIT",
  "SELECTIONPREVIEW",
] as const;

/** The dialog values from the engine's profile (`options` with no parameters) and `getvar SAVETIME`. */
export function optionsFromEngine(profile: JsonValue, saveTime: JsonValue | undefined): OptionsValues {
  const p = asObject(profile);
  const d = DEFAULT_OPTIONS;
  const preview = Math.trunc(num(p.SELECTIONPREVIEW, PREVIEW_IDLE | PREVIEW_COMMAND));
  return {
    cursorSize: num(p.CURSORSIZE, d.cursorSize),
    lineweightDisplay: bool(p.LWDISPLAY, d.lineweightDisplay),
    quickProperties: bool(p.QPMODE, d.quickProperties),
    selectionArea: bool(p.SELECTIONAREA, d.selectionArea),
    selectionAreaOpacity: num(p.SELECTIONAREAOPACITY, d.selectionAreaOpacity),
    autosaveMinutes: Math.max(0, Math.trunc(num(saveTime, d.autosaveMinutes))),
    aperture: num(p.APERTURE, d.aperture),
    snapToHatch: bool(p.OSNAPHATCH, d.snapToHatch),
    pickBox: num(p.PICKBOX, d.pickBox),
    noun: bool(p.PICKFIRST, d.noun),
    shiftToAdd: !bool(p.PICKADD, !d.shiftToAdd),
    pressAndDrag: num(p.PICKDRAG, 2) === 2,
    grips: Math.min(2, Math.max(0, Math.trunc(num(p.GRIPS, d.grips)))),
    gripSize: num(p.GRIPSIZE, d.gripSize),
    gripObjectLimit: Math.max(0, Math.trunc(num(p.GRIPOBJLIMIT, d.gripObjectLimit))),
    previewIdle: (preview & PREVIEW_IDLE) !== 0,
    previewCommand: (preview & PREVIEW_COMMAND) !== 0,
  };
}

export interface OptionsChange {
  /** The `options` command's parameters: only the variables that changed. */
  profile: JsonObject;
  /** The new autosave interval, when it changed (`setvar SAVETIME`). */
  saveTime: number | null;
}

/** What to send to the engine for the edited values: nothing for what was not touched. */
export function optionsChange(
  initial: OptionsValues,
  values: OptionsValues,
  rawPreview: number,
): OptionsChange {
  const profile: JsonObject = {};
  const flag = (b: boolean) => (b ? 1 : 0);
  if (initial.cursorSize !== values.cursorSize) profile.CURSORSIZE = values.cursorSize;
  if (initial.lineweightDisplay !== values.lineweightDisplay)
    profile.LWDISPLAY = flag(values.lineweightDisplay);
  if (initial.quickProperties !== values.quickProperties) profile.QPMODE = flag(values.quickProperties);
  if (initial.selectionArea !== values.selectionArea) profile.SELECTIONAREA = flag(values.selectionArea);
  if (initial.selectionAreaOpacity !== values.selectionAreaOpacity) {
    profile.SELECTIONAREAOPACITY = values.selectionAreaOpacity;
  }
  if (initial.aperture !== values.aperture) profile.APERTURE = values.aperture;
  if (initial.snapToHatch !== values.snapToHatch) profile.OSNAPHATCH = flag(values.snapToHatch);
  if (initial.pickBox !== values.pickBox) profile.PICKBOX = values.pickBox;
  if (initial.noun !== values.noun) profile.PICKFIRST = flag(values.noun);
  if (initial.shiftToAdd !== values.shiftToAdd) profile.PICKADD = flag(!values.shiftToAdd);
  if (initial.pressAndDrag !== values.pressAndDrag) profile.PICKDRAG = values.pressAndDrag ? 2 : 0;
  if (initial.grips !== values.grips) profile.GRIPS = values.grips;
  if (initial.gripSize !== values.gripSize) profile.GRIPSIZE = values.gripSize;
  if (initial.gripObjectLimit !== values.gripObjectLimit) profile.GRIPOBJLIMIT = values.gripObjectLimit;
  if (initial.previewIdle !== values.previewIdle || initial.previewCommand !== values.previewCommand) {
    const kept = rawPreview & ~(PREVIEW_IDLE | PREVIEW_COMMAND);
    profile.SELECTIONPREVIEW =
      kept | (values.previewIdle ? PREVIEW_IDLE : 0) | (values.previewCommand ? PREVIEW_COMMAND : 0);
  }
  return {
    profile,
    saveTime: initial.autosaveMinutes === values.autosaveMinutes ? null : values.autosaveMinutes,
  };
}

export function optionsChanged(initial: OptionsValues, values: OptionsValues): boolean {
  return (Object.keys(initial) as (keyof OptionsValues)[]).some((k) => initial[k] !== values[k]);
}
