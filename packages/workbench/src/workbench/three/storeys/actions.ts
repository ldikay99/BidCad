import type { EngineSession } from "../../../engine/index.ts";
import { is3d } from "../actions.ts";
import { shownSplit } from "../split.ts";
import type { Area, Finding, Storey } from "./data.ts";

/** The view height, in drawing units, for a place with no objects: a few rooms around it. */
const AROUND = 8;

/**
 * Both views go to what a finding is about, and it is selected: the plan to the lines it comes from, the
 * 3D to its objects. The view in use stays the view in use.
 */
export async function showFinding(
  session: EngineSession,
  finding: Finding,
  storey: Storey | undefined,
  metresPerUnit: number,
): Promise<void> {
  const state = session.store.getState();
  const solid = is3d(state) || shownSplit(state) !== null;
  const objects = [...finding.handles];
  const lines = [...finding.sources];
  const flat = lines.length > 0 ? lines : objects;
  const picked = [...new Set([...objects, ...lines])];
  await session.together(() =>
    Promise.all([
      picked.length === 0 ? null : session.send("selection.set", { handles: picked }),
      flat.length > 0
        ? session.executeCommand("zoom", { mode: "object", handles: flat })
        : zoomTo(session, finding, storey?.area ?? null, metresPerUnit),
      objects.length === 0 ? null : session.executeCommand("view3d.fit", { handles: objects }),
    ]),
  );
  // Fitting the 3D turns it on: the person who looks at the plan keeps looking at it.
  if (objects.length > 0 && !solid) await session.executeCommand("view3d", { on: false });
}

/** A finding with nothing to select: the area of its storey, or the place itself. */
function zoomTo(
  session: EngineSession,
  finding: Finding,
  area: Area | null,
  metresPerUnit: number,
): Promise<unknown> | null {
  if (area !== null) {
    return session.executeCommand("zoom", { mode: "window", p1: [...area[0]], p2: [...area[1]] });
  }
  if (finding.at === null) return null;
  return session.executeCommand("zoom", {
    mode: "center",
    center: [finding.at[0], finding.at[1]],
    height: AROUND / metresPerUnit,
  });
}

/** Zooms the plan to the area of a storey. */
export function showArea(session: EngineSession, area: Area): Promise<unknown> {
  return session.executeCommand("zoom", { mode: "window", p1: [...area[0]], p2: [...area[1]] });
}
