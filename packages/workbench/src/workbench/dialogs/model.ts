/** The dialogs of the workbench. Each one reads its values from the engine and applies them with commands. */
export type DialogKind =
  | "options"
  | "newDrawing"
  | "draftingSettings"
  | "units"
  | "layerManager"
  | "linetypeManager"
  | "textStyle"
  | "dimStyle"
  | "pointStyle"
  | "selectColor"
  | "lineweight"
  | "hatch"
  | "hatchEdit"
  | "insertBlock"
  | "attributeManager"
  | "editAttributes"
  | "insertTable"
  | "tableStyle"
  | "mleaderStyle"
  | "quickSelect"
  | "find"
  | "aliases"
  | "shortcuts"
  | "about"
  | "commandReference"
  | "export"
  | "plot"
  | "pageSetup"
  | "plotStyles"
  | "parameters"
  | "constraints"
  | "quickCalc"
  | "xrefs"
  | "views"
  | "viewports"
  | "fonts"
  | "export3d"
  | "import3d"
  | "schedules"
  | "levels"
  | "sceneSettings";

/** A request to open a dialog, optionally on a given tab. */
export interface DialogRequest {
  readonly kind: DialogKind;
  readonly tab?: string;
  /** The block an Insert dialog opens on. */
  readonly block?: string;
}

/**
 * The commands whose desktop form is a dialog. A menu item, a tool or a context menu entry for one of
 * them opens the dialog instead of starting the command-line version; the command itself keeps its JSON
 * form (what the dialog calls on OK) and is never opened by programmatic calls.
 */
export const DIALOG_COMMANDS: Readonly<Record<string, DialogRequest>> = {
  new: { kind: "newDrawing" },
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
  hatch: { kind: "hatch" },
  gradient: { kind: "hatch", tab: "gradient" },
  hatchedit: { kind: "hatchEdit" },
  insert: { kind: "insertBlock" },
  battman: { kind: "attributeManager" },
  attedit: { kind: "editAttributes" },
  table: { kind: "insertTable" },
  tablestyle: { kind: "tableStyle" },
  mleaderstyle: { kind: "mleaderStyle" },
  qselect: { kind: "quickSelect" },
  find: { kind: "find" },
  aliasedit: { kind: "aliases" },
  // The Help menu: each one is also a command (its JSON form reports what the dialog shows).
  "help.about": { kind: "about" },
  "help.commands": { kind: "commandReference" },
  "help.shortcuts": { kind: "shortcuts" },
  // Files made in the export worker, so the editing engine stays free (typed at `Command:` they open the
  // dialog too, see `dialogs/export/typed.ts`); the tab presets the format.
  export: { kind: "export" },
  exportpdf: { kind: "export", tab: "pdf" },
  // Plotting: the Plot dialog (settings from the layout's page setup, a live preview, progress and Cancel).
  plot: { kind: "plot" },
  preview: { kind: "plot", tab: "preview" },
  pagesetup: { kind: "pageSetup" },
  stylesmanager: { kind: "plotStyles" },
  plotstyle: { kind: "plotStyles" },
  // Parametric drawing: the Parameters Manager and the constraint options (both keep their JSON forms).
  parameters: { kind: "parameters" },
  constraintsettings: { kind: "constraints" },
  // QuickCalc (CAL's palette form), the external references palette, named views and viewport arrangements.
  cal: { kind: "quickCalc" },
  xref: { kind: "xrefs" },
  xattach: { kind: "xrefs", tab: "attach" },
  view: { kind: "views" },
  vports: { kind: "viewports" },
  // The Fonts manager: the drawing's fonts, the person's own fonts and the installed ones.
  fonts: { kind: "fonts" },
  // 3D: files in and out, the schedules, levels and the scene.
  export3d: { kind: "export3d" },
  import3d: { kind: "import3d" },
  "model3d.schedule": { kind: "schedules" },
  level: { kind: "levels" },
  "level.new": { kind: "levels" },
  "level.edit": { kind: "levels" },
  "level.delete": { kind: "levels" },
  "scene.settings": { kind: "sceneSettings" },
};

/** The dialog a command opens, if it is a dialog command. */
export function dialogFor(commandId: string): DialogRequest | undefined {
  return Object.hasOwn(DIALOG_COMMANDS, commandId) ? DIALOG_COMMANDS[commandId] : undefined;
}
