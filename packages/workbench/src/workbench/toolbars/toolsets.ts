import type { IconName } from "@bidcad/ui-kit";

/**
 * The curated tool sets (the tabs of the left panel) and the quick-access toolbar: which commands each
 * shows, in order. The label, shortcut and enabled state of every tool come from the engine's registry;
 * the icon is the command's own (`iconOf`) unless one is named here. A command the registry does not
 * know yet is left out; a test checks every id below against the real registry and that each has an
 * icon.
 */

export interface ToolEntry {
  /** The command id (`cmd.start(id)` when it is interactive). */
  readonly id: string;
  /** Overrides the command's own icon. */
  readonly icon?: IconName;
}

export type ToolSetId =
  | "draw"
  | "modify"
  | "annotate"
  | "layers"
  | "blocks"
  | "properties"
  | "utilities"
  | "view"
  | "three";

export interface ToolSetLayout {
  readonly id: ToolSetId;
  /** Source text of the tab's name (a catalog key). */
  readonly label:
    | "Draw"
    | "Modify"
    | "Annotate"
    | "Layers"
    | "Blocks"
    | "Properties"
    | "Utilities"
    | "View"
    | "3D";
  readonly tools: readonly ToolEntry[];
}

/** The glyph of each tool set on the icon rail (the tab label is not shown there). */
export const TOOL_SET_ICON: Readonly<Record<ToolSetId, IconName>> = {
  draw: "line",
  modify: "move",
  annotate: "text",
  layers: "layers",
  blocks: "blocks-panel",
  properties: "properties",
  utilities: "settings",
  view: "zoom-extents",
  three: "cube",
};

export const TOOL_SETS: readonly ToolSetLayout[] = [
  {
    id: "draw",
    label: "Draw",
    tools: [
      { id: "line" },
      { id: "pline" },
      { id: "circle" },
      { id: "arc" },
      { id: "rectang" },
      { id: "polygon" },
      { id: "ellipse" },
      { id: "spline" },
      { id: "point" },
      { id: "xline" },
      { id: "ray" },
      { id: "donut" },
      { id: "hatch" },
      { id: "gradient" },
      { id: "region" },
      { id: "boundary" },
      { id: "revcloud" },
      { id: "wipeout" },
    ],
  },
  {
    id: "modify",
    label: "Modify",
    tools: [
      { id: "move" },
      { id: "copy", icon: "copy-object" },
      { id: "rotate" },
      { id: "scale" },
      { id: "mirror" },
      { id: "stretch" },
      { id: "offset" },
      { id: "trim" },
      { id: "extend" },
      { id: "fillet" },
      { id: "chamfer" },
      { id: "break" },
      { id: "join" },
      { id: "explode" },
      { id: "arrayrect" },
      { id: "arraypolar" },
      { id: "arraypath" },
      { id: "lengthen" },
      { id: "align" },
      { id: "draworder" },
      { id: "erase" },
    ],
  },
  {
    id: "annotate",
    label: "Annotate",
    tools: [
      { id: "text" },
      { id: "mtext" },
      { id: "table" },
      { id: "dimlinear" },
      { id: "dimaligned" },
      { id: "dimangular" },
      { id: "dimradius" },
      { id: "dimdiameter" },
      { id: "dimarc" },
      { id: "dimordinate" },
      { id: "dimbaseline" },
      { id: "dimcontinue" },
      { id: "qdim", icon: "dim-linear" },
      { id: "leader" },
      { id: "mleader" },
      { id: "tolerance" },
      { id: "centermark" },
    ],
  },
  {
    id: "layers",
    label: "Layers",
    tools: [
      { id: "layer" },
      { id: "layer.current" },
      { id: "layiso" },
      { id: "layfrz" },
      { id: "laythw" },
      { id: "layoff" },
      { id: "layon" },
      { id: "laylck" },
      { id: "layulk" },
      { id: "layerp" },
    ],
  },
  {
    id: "blocks",
    label: "Blocks",
    tools: [
      { id: "block" },
      { id: "insert" },
      { id: "bedit" },
      { id: "attdef" },
      { id: "xattach", icon: "xref" },
      { id: "xref" },
    ],
  },
  {
    id: "properties",
    label: "Properties",
    tools: [
      { id: "properties" },
      { id: "matchprop" },
      { id: "qselect" },
      { id: "lweight" },
      { id: "qpmode", icon: "quick-properties" },
      { id: "selectioncycling" },
      { id: "transparencydisplay", icon: "transparency" },
    ],
  },
  {
    id: "utilities",
    label: "Utilities",
    tools: [
      { id: "dist" },
      { id: "area" },
      { id: "id" },
      { id: "list" },
      { id: "cal", icon: "quickcalc" },
      { id: "dsettings", icon: "settings" },
      { id: "options", icon: "settings" },
    ],
  },
  {
    id: "view",
    label: "View",
    tools: [
      { id: "zoom.extents" },
      { id: "zoom.window" },
      { id: "zoom.in" },
      { id: "zoom.out" },
      { id: "zoom.previous" },
      { id: "pan" },
      { id: "3dorbit", icon: "orbit" },
      { id: "regen" },
      { id: "view" },
      { id: "vports" },
    ],
  },
  {
    id: "three",
    label: "3D",
    tools: [
      { id: "model3d.fromplan" },
      { id: "view3d" },
      { id: "view3d.split" },
      { id: "view3d.mode" },
      { id: "box" },
      { id: "cylinder" },
      { id: "sphere" },
      { id: "extrude" },
      { id: "presspull" },
      { id: "wall" },
      { id: "floor" },
      { id: "roof" },
      { id: "door" },
      { id: "window" },
      { id: "stair" },
      { id: "component" },
      { id: "light" },
      { id: "camera" },
      { id: "material.assign" },
      { id: "3dmove" },
      { id: "3drotate" },
      { id: "model3d.measure" },
      { id: "model3d.schedule" },
      { id: "export3d" },
      { id: "render3d" },
    ],
  },
];

/** The quick-access toolbar: file actions the workbench runs itself, then registry commands. */
export type QuickEntry = { readonly file: "new" | "open" | "save" | "save-as" } | { readonly id: string };

export const QUICK_ACCESS: readonly (QuickEntry | "-")[] = [
  { file: "new" },
  { file: "open" },
  { file: "save" },
  { file: "save-as" },
  "-",
  { id: "u" },
  { id: "redo" },
  "-",
  { id: "plot" },
];
