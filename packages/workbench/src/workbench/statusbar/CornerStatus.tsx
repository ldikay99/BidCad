import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { is3d } from "../three/actions.ts";
import { useHalfBox } from "../three/split.ts";
import { CoordinatesReadout } from "./CoordinatesReadout.tsx";
import { LayoutTabs } from "./LayoutTabs.tsx";

/**
 * The status that stays on a phone, where the bottom bar replaces the status bar: the layout tabs and the
 * cursor coordinates in the canvas corner (of the plan, with the 3D view beside it). It never takes space from the drawing and only its tabs take
 * pointer input. The corner belongs to the 3D tools and to an open palette while they are there.
 */
export function CornerStatus() {
  const session = useEngineSession();
  const model = useEngineState(is3d);
  const plan = useHalfBox("plan");
  const palette = useStore(session.three, (s) => s.panel !== null);
  if ((model && plan === undefined) || palette) return null;
  return (
    <div className="pointer-events-none absolute inset-0 z-(--bc-z-overlay)" style={plan}>
      <div className="absolute start-1 bottom-1 flex max-w-[calc(100%-0.5rem)] flex-col items-start rounded-bc bg-chrome-alt/80 px-1">
        <CoordinatesReadout />
        <div className="pointer-events-auto flex max-w-full min-w-0">
          <LayoutTabs />
        </div>
      </div>
    </div>
  );
}
