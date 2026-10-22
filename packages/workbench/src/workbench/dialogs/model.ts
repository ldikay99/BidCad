/** The dialogs of the workbench (batch A). Each one reads its values from the engine and applies them with commands. */
export type DialogKind =
  | "options"
  | "draftingSettings"
  | "units"
  | "layerManager"
  | "linetypeManager"
  | "textStyle"
  | "dimStyle"
  | "pointStyle"
  | "selectColor"
  | "lineweight";

/** A request to open a dialog, optionally on a given tab. */
export interface DialogRequest {
  readonly kind: DialogKind;
  readonly tab?: string;
}

/**
 * The commands whose desktop form is a dialog. A menu item, a tool or a context menu entry for one of
 * them opens the dialog instead of starting the command-line version; the command itself keeps its JSON
 * form (what the dialog calls on OK) and is never opened by programmatic calls.
 */
export const DIALOG_COMMANDS: Readonly<Record<string, DialogRequest>> = {
  options: { kind: "options" },
  dsettings: { kind: "draftingSettings" },
  units: { kind: "units" },
  layer: { kind: "layerManager" },
  linetype: { kind: "linetypeManager" },
  style: { kind: "textStyle" },
  dimstyle: { kind: "dimStyle" },
  "dimstyle.dimension": { kind: "dimStyle" },
  ddptype: { kind: "pointStyle" },
  color: { kind: "selectColor" },
  lweight: { kind: "lineweight" },
};

/** The dialog a command opens, if it is a dialog command. */
export function dialogFor(commandId: string): DialogRequest | undefined {
  return Object.hasOwn(DIALOG_COMMANDS, commandId) ? DIALOG_COMMANDS[commandId] : undefined;
}
