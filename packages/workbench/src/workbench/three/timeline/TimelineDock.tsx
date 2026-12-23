import { lazy, Suspense } from "react";
import { useEngineState } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { ErrorBoundary } from "../../ErrorBoundary.tsx";
import { ClosedStrip } from "../../shell/ClosedStrip.tsx";
import { is3d } from "../actions.ts";
import { useTimelineRegion } from "./region.ts";

const Timeline = lazy(() => import("./Timeline.tsx"));

/** The place of the timeline under the canvas, or the strip that brings it back: only with the 3D view. */
export function TimelineDock() {
  const { t } = useI18n();
  const on = useEngineState((s) => s.status === "ready" && is3d(s));
  const region = useTimelineRegion();
  if (!on) return null;
  if (region.strip)
    return (
      <ClosedStrip
        edge="bottom"
        tabs={[
          {
            label: t("Timeline"),
            name: t("Open Timeline"),
            icon: "timeline",
            focusIds: ["open:timeline"],
            onOpen: region.reopen,
          },
        ]}
      />
    );
  if (!region.open) return null;
  return (
    <ErrorBoundary>
      <Suspense fallback={null}>
        <Timeline />
      </Suspense>
    </ErrorBoundary>
  );
}
