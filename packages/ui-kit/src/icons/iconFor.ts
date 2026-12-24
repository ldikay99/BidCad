import type { ComponentType } from "react";
import type { IconProps } from "./core.tsx";
import { ICON_NAMES, ICONS, type IconName } from "./registry.ts";

/*
 * Command id -> icon. Command ids and their short aliases are functional identifiers, never translated.
 * The registry name always wins; the alias table maps the other spellings a command can be known by
 * (typed shortcuts, dotted catalogue ids such as "draw.line", camel-cased ids).
 */
const ALIASES: Readonly<Record<string, IconName>> = {
  // File
  qnew: "new",
  qsave: "save",
  saveas: "save-as",
  plot: "print",
  exp: "export",
  closeall: "close",
  // Edit
  u: "undo",
  cutclip: "cut",
  copyclip: "copy",
  pasteclip: "paste",
  delete: "erase",
  e: "erase",
  qselect: "quick-select",
  selectwindow: "select-window",
  selectcrossing: "select-crossing",
  // Draw
  l: "line",
  pline: "polyline",
  pl: "polyline",
  c: "circle",
  a: "arc",
  el: "ellipse",
  rectang: "rectangle",
  rect: "rectangle",
  rec: "rectangle",
  pol: "polygon",
  spl: "spline",
  po: "point",
  xl: "xline",
  doughnut: "donut",
  do: "donut",
  h: "hatch",
  bhatch: "hatch",
  reg: "region",
  bo: "boundary",
  dtext: "text",
  dt: "text",
  mt: "mtext",
  t: "mtext",
  // Modify
  m: "move",
  co: "copy-object",
  cp: "copy-object",
  copyobject: "copy-object",
  ro: "rotate",
  sc: "scale",
  mi: "mirror",
  s: "stretch",
  o: "offset",
  tr: "trim",
  ex: "extend",
  f: "fillet",
  cha: "chamfer",
  br: "break",
  j: "join",
  x: "explode",
  arrayrect: "array-rect",
  arraypolar: "array-polar",
  arraypath: "array-path",
  len: "lengthen",
  al: "align",
  ma: "matchprop",
  dr: "draworder",
  // Annotate
  dimlinear: "dim-linear",
  dli: "dim-linear",
  dimaligned: "dim-aligned",
  dal: "dim-aligned",
  dimangular: "dim-angular",
  dan: "dim-angular",
  dimradius: "dim-radius",
  dra: "dim-radius",
  dimdiameter: "dim-diameter",
  ddi: "dim-diameter",
  dimarc: "dim-arc",
  dimordinate: "dim-ordinate",
  dimbaseline: "dim-baseline",
  dimcontinue: "dim-continue",
  tol: "tolerance",
  centermark: "center-mark",
  // Layers
  layer: "layers",
  la: "layers",
  layon: "layer-on",
  layoff: "layer-off",
  layfrz: "freeze",
  laythw: "thaw",
  laylck: "lock",
  layulk: "unlock",
  layiso: "isolate",
  laymcur: "make-current",
  layerp: "layer-previous",
  // Blocks
  block: "block-create",
  b: "block-create",
  i: "insert",
  bedit: "block-editor",
  attdef: "attribute",
  xr: "xref",
  // View
  p: "pan",
  zoomwindow: "zoom-window",
  zoomextents: "zoom-extents",
  zoomin: "zoom-in",
  zoomout: "zoom-out",
  zoomprevious: "zoom-previous",
  view: "named-views",
  namedviews: "named-views",
  vports: "viewports",
  re: "regen",
  // Status toggles
  dynin: "dyninput",
  lweight: "lineweight",
  qp: "quick-properties",
  quickproperties: "quick-properties",
  selectioncycling: "selection-cycling",
  annoscale: "annotation-scale",
  // Inquiry
  dist: "distance",
  di: "distance",
  aa: "area",
  id: "id-point",
  idpoint: "id-point",
  li: "list",
  ls: "list",
  me: "measure",
  // Panels
  props: "properties",
  pr: "properties",
  layerspanel: "layers-panel",
  blockspanel: "blocks-panel",
  toolpalettes: "tool-palettes",
  qc: "quickcalc",
  commandline: "command-line",
  options: "settings",
  op: "settings",
  // 3D
  box: "solid-box",
  wedge: "solid-wedge",
  we: "solid-wedge",
  cylinder: "solid-cylinder",
  cone: "solid-cone",
  pyramid: "solid-pyramid",
  sphere: "solid-sphere",
  torus: "solid-torus",
  text3d: "solid-text",
  building: "building",
  convtosolid: "convert-solid",
  floor: "floor-slab",
  window: "house-window",
  opening: "wall-opening",
  "opening-edit": "wall-opening",
  "opening-remove": "wall-opening",
  "model3d-schedule": "schedule",
  level: "levels",
  "level-new": "levels",
  "level-edit": "levels",
  "level-delete": "levels",
  component: "furniture",
  light: "light-bulb",
  "camera-edit": "camera-aim",
  "scene-settings": "sun-path",
  "material-assign": "material",
  "material-new": "material",
  "material-edit": "material",
  "material-delete": "material",
  "picture-add": "material",
  "picture-delete": "material",
  mat: "material",
  shell3d: "hollow",
  interfere: "clash",
  "3dmove": "move-3d",
  "3drotate": "rotate-3d",
  "3dscale": "scale-3d",
  "3dalign": "align-3d",
  mirror3d: "mirror-3d",
  "3darray": "array-3d",
  placeon: "place-on",
  "model3d-measure": "measure-3d",
  import3d: "import-3d",
  export3d: "export-3d",
  render3d: "render",
  "render-grade": "picture-colour",
  "render-look": "picture-colour",
  "model3d-fromplan": "from-plan",
  "model3d-views": "view-2d",
  "model3d-tour-rooms": "tour",
  "model3d-tour-orbit": "tour",
  "model3d-tour-cameras": "tour",
  "model3d-tour-new": "tour",
  "model3d-tour-edit": "tour",
  "model3d-tour-delete": "tour",
  "model3d-tour-list": "tour",
  "model3d-tour-addstop": "tour",
  "model3d-tour-editstop": "tour",
  "model3d-tour-movestop": "tour",
  "model3d-tour-deletestop": "tour",
  "model3d-tour-check": "tour",
  "model3d-tour-route": "tour",
  "model3d-tour-record": "tour",
  "model3d-tour-path": "tour",
  view3d: "cube",
  "view3d-split": "view-split",
  "view3d-mode": "mode-materials",
  "view3d-style": "view-style",
  "view3d-standard": "cube",
  "view3d-fit": "view-fit",
  "view3d-camera": "camera",
  "view3d-get": "cube",
  "view3d-fromcamera": "camera",
  "view3d-tocamera": "camera",
  "3dorbit": "orbit",
};

function resolve(key: string): IconName | undefined {
  if (key === "") return undefined;
  if (Object.hasOwn(ICONS, key)) return key as IconName;
  return Object.hasOwn(ALIASES, key) ? ALIASES[key] : undefined;
}

/** The icon name for a command id or alias (case-insensitive, `.` and `_` read as `-`), if there is one. */
export function iconNameFor(commandId: string): IconName | undefined {
  const normal = commandId
    .trim()
    .toLowerCase()
    .replace(/^[_'-]+/, "")
    .replace(/[._\s]+/g, "-");
  const whole = resolve(normal);
  if (whole !== undefined) return whole;
  const segments = normal.split("-");
  // Catalogue ids such as "draw-line" or "modify-trim": try the trailing words, longest first.
  for (let i = 1; i < segments.length; i += 1) {
    const found = resolve(segments.slice(i).join("-"));
    if (found !== undefined) return found;
  }
  return undefined;
}

/** The icon component for a command id, or `undefined` when the command has no icon. */
export function iconFor(commandId: string): ComponentType<IconProps> | undefined {
  const name = iconNameFor(commandId);
  return name === undefined ? undefined : ICONS[name];
}

/** Every command spelling that resolves to an icon (registry names plus aliases). Used by tests. */
export function knownIconAliases(): readonly string[] {
  return [...ICON_NAMES, ...Object.keys(ALIASES)];
}
