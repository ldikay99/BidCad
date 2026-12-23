import type { ThreePanel } from "../../engine/index.ts";

/** The commands whose desktop form is one of the 3D palettes. */
export const PANEL_COMMANDS: Readonly<Record<string, ThreePanel>> = {
  component: "components",
  "material.assign": "materials",
  "material.new": "materials",
  "material.edit": "materials",
  "material.delete": "materials",
  render3d: "render",
  "render.grade": "colour",
  "render.look": "colour",
  "model3d.fromplan": "fromPlan",
  "model3d.tour.list": "tours",
  "model3d.storeys": "storeys",
  "model3d.check": "storeys",
};

/** The palette a command opens, if it opens one. */
export function panelFor(commandId: string): ThreePanel | undefined {
  return Object.hasOwn(PANEL_COMMANDS, commandId) ? PANEL_COMMANDS[commandId] : undefined;
}
