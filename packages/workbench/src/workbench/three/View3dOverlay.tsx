import { Button, cx, Icon } from "@bidcad/ui-kit";
import { lazy, Suspense, useEffect } from "react";
import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { NavControls } from "./NavControls.tsx";
import { NavHints } from "./NavHints.tsx";
import { ViewCube } from "./ViewCube.tsx";
import { ViewToolbar } from "./ViewToolbar.tsx";
import { captureViewKeys } from "./viewKeys.ts";

const walkParts = () => import("./WalkOverlay.tsx");
const WalkOverlay = lazy(walkParts);
const WalkPad = lazy(() => walkParts().then((m) => ({ default: m.WalkPad })));

/**
 * Everything the 3D view draws over the canvas: the view cube with the ways to move, the toolbar, walking,
 * first-time help, and the messages (a model without objects, a computer without a graphics processor).
 */
export default function View3dOverlay() {
  const { t } = useI18n();
  const session = useEngineSession();
  const panel = useStore(session.three, (s) => s.panel);
  const wide = panel === "fromPlan" || panel === "render";
  const walking = useEngineState((s) => s.view3d?.walking ?? false);
  const approximate = useEngineState((s) => s.view3d?.approximate ?? false);
  const empty = useEngineState(
    (s) => s.view3d !== null && !s.view3d.building && s.view3d.objects === 0 && s.running === null,
  );
  // Walking has its own keys.
  useEffect(() => (walking ? undefined : captureViewKeys(session)), [session, walking]);
  // Ready before "Go inside" is pressed: its keys must answer from the first step.
  useEffect(() => void walkParts().catch(() => undefined), []);
  return (
    <div className="pointer-events-none absolute inset-0 overflow-hidden" data-testid="view3d-overlay">
      <div className="absolute top-14 right-2 flex flex-col items-end gap-1">
        <ViewCube />
        {walking ? null : <NavControls />}
      </div>
      {walking ? null : <NavHints />}
      {walking ? (
        <Suspense fallback={null}>
          <WalkOverlay />
        </Suspense>
      ) : null}
      {empty ? (
        <section
          aria-label={t("No 3D objects yet")}
          className="pointer-events-auto absolute top-1/2 left-1/2 flex w-[min(20rem,calc(100%-2rem))] -translate-x-1/2 -translate-y-1/2 flex-col items-center gap-3 rounded-bc border border-panel-border bg-chrome-alt p-4 text-center shadow-lg"
        >
          <Icon name="from-plan" size={40} />
          <p className="text-ui">{t("There are no 3D objects yet. Build the model from your floor plan.")}</p>
          <Button variant="primary" onClick={() => session.three.setState({ panel: "fromPlan" })}>
            {t("3D from Plan")}
          </Button>
        </section>
      ) : null}
      {/* On a wide window the tools move aside of an open palette. */}
      <div
        className={cx(
          "absolute inset-x-0 bottom-2 flex flex-col items-center gap-1 px-2",
          panel !== null && (wide ? "lg:ps-[27rem]" : "lg:ps-[21rem]"),
        )}
      >
        {approximate ? (
          <p
            role="status"
            className="pointer-events-auto rounded-bc bg-chrome-alt/95 px-2 py-0.5 text-xs text-warn"
          >
            {t("This computer has no graphics processor for 3D: the view is approximate.")}
          </p>
        ) : null}
        {walking ? (
          <Suspense fallback={null}>
            <WalkPad />
          </Suspense>
        ) : null}
        <ViewToolbar />
      </div>
    </div>
  );
}
