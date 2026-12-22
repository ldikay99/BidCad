import type { LayerInfo } from "@bidcad/engine-client";
import { type StandardGroup, standardGroupOf } from "./groups.ts";

/** The ready-made views: which groups are shown, worked out from the names in this drawing. */
export type ViewId = "everything" | "clean" | "electrical" | "plumbing" | "mechanical" | "model3d" | "plan";

const SERVICES: readonly (StandardGroup | null)[] = [
  "electrical",
  "plumbing",
  "mechanical",
  "fire",
  "telecom",
];

/** A name with an annotation part (`C-ANNO`, `S-ANNO-DIMS`), whatever its discipline. */
const ANNOTATION = /(^|[-_$])anno([-_$]|$)/i;

/** Layer 0 and Defpoints belong to no group: a view that hides groups leaves them as they are. */
function isNeutral(name: string): boolean {
  return name === "0" || name.toLowerCase() === "defpoints";
}

function notPlan(name: string): boolean {
  const group = standardGroupOf(name);
  return group === "notes" || group === "model3d" || SERVICES.includes(group) || ANNOTATION.test(name);
}

/** Whether `view` shows a layer of this name; `null` leaves the layer as it is. */
export function viewShows(view: ViewId, name: string): boolean | null {
  if (view === "everything") return true;
  if (isNeutral(name)) return null;
  const group = standardGroupOf(name);
  switch (view) {
    case "clean":
      return !notPlan(name);
    // A services view is read over the walls, so the architecture stays.
    case "electrical":
    case "plumbing":
    case "mechanical":
      return group === view || group === "architecture";
    case "model3d":
      return group === "model3d";
    case "plan":
      return group !== "model3d";
  }
}

/** The views that make sense for this drawing, in menu order. */
export function availableViews(layers: readonly LayerInfo[]): ViewId[] {
  const groups = new Set(layers.map((layer) => standardGroupOf(layer.name)));
  const views: ViewId[] = ["everything"];
  if (layers.some((layer) => notPlan(layer.name))) views.push("clean");
  if (groups.has("electrical")) views.push("electrical");
  if (groups.has("plumbing")) views.push("plumbing");
  if (groups.has("mechanical")) views.push("mechanical");
  if (groups.has("model3d")) views.push("model3d", "plan");
  return views;
}
