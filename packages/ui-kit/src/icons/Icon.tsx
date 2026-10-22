import type { ComponentType } from "react";
import {
  ArcIcon,
  CircleIcon,
  CloseIcon,
  CopyIcon,
  EraseIcon,
  type IconProps,
  LayersIcon,
  LineIcon,
  MoonIcon,
  MoveIcon,
  NewIcon,
  OpenIcon,
  PlusIcon,
  PolylineIcon,
  PropertiesIcon,
  RectangleIcon,
  RedoIcon,
  RotateIcon,
  SaveIcon,
  SunIcon,
  TrimIcon,
  UndoIcon,
  ZoomExtentsIcon,
} from "./glyphs.tsx";

export const ICONS = {
  line: LineIcon,
  circle: CircleIcon,
  arc: ArcIcon,
  rectangle: RectangleIcon,
  polyline: PolylineIcon,
  move: MoveIcon,
  copy: CopyIcon,
  rotate: RotateIcon,
  trim: TrimIcon,
  erase: EraseIcon,
  layers: LayersIcon,
  properties: PropertiesIcon,
  undo: UndoIcon,
  redo: RedoIcon,
  save: SaveIcon,
  open: OpenIcon,
  new: NewIcon,
  "zoom-extents": ZoomExtentsIcon,
  sun: SunIcon,
  moon: MoonIcon,
  close: CloseIcon,
  plus: PlusIcon,
} as const satisfies Record<string, ComponentType<IconProps>>;

export type IconName = keyof typeof ICONS;

export const ICON_NAMES = Object.keys(ICONS) as IconName[];

export function Icon({ name, ...props }: IconProps & { name: IconName }) {
  const Glyph = ICONS[name];
  return <Glyph {...props} />;
}
