import { useStore } from "zustand";
import { useCursorState, useEngineSession, useEngineState } from "../../../engine/index.ts";
import { worldToScreen } from "../../canvas/view.ts";
import { is3d } from "../actions.ts";
import { shownSplit } from "../split.ts";
import { buildingOf } from "./building.ts";

/** A frame in the plan around the area of the storey the pointer is on. Nothing in the drawing changes. */
export default function StoreyOutline() {
  const session = useEngineSession();
  const area = useStore(buildingOf(session), (s) => s.hover);
  // Only where the plan is seen.
  const plan = useEngineState((s) => !is3d(s) || shownSplit(s) !== null);
  const view = useCursorState((s) => s.view);
  if (area === null || view === null || !plan) return null;
  const a = worldToScreen(view, { x: area[0][0], y: area[0][1] });
  const b = worldToScreen(view, { x: area[1][0], y: area[1][1] });
  return (
    <div className="pointer-events-none absolute inset-0 overflow-hidden" aria-hidden="true">
      <div
        data-testid="storey-outline"
        className="absolute border-2 border-accent bg-accent/10"
        style={{
          left: Math.min(a.x, b.x),
          top: Math.min(a.y, b.y),
          width: Math.abs(b.x - a.x),
          height: Math.abs(b.y - a.y),
        }}
      />
    </div>
  );
}
