import { lazy, Suspense } from "react";
import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../../engine/index.ts";
import { ErrorBoundary } from "../../ErrorBoundary.tsx";
import { is3d } from "../actions.ts";
import { timelinePrefsOf } from "./prefs.ts";

const Timeline = lazy(() => import("./Timeline.tsx"));

/** The place of the timeline under the canvas: it takes room only while it is open and the 3D view is on. */
export function TimelineDock() {
  const session = useEngineSession();
  const on = useEngineState((s) => s.status === "ready" && is3d(s));
  const open = useStore(timelinePrefsOf(session), (s) => s.open);
  if (!on || !open) return null;
  return (
    <ErrorBoundary>
      <Suspense fallback={null}>
        <Timeline />
      </Suspense>
    </ErrorBoundary>
  );
}
