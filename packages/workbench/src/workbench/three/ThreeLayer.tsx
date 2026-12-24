import { Button, Icon } from "@bidcad/ui-kit";
import { lazy, Suspense, useEffect, useRef, useState } from "react";
import { useStore } from "zustand";
import { activeDocument, useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { useUi, useUiStore } from "../../state/ui.ts";
import { ErrorBoundary } from "../ErrorBoundary.tsx";
import { is3d } from "./actions.ts";
import { acceptDrops } from "./drop.ts";
import { MoveSwitch } from "./MoveSwitch.tsx";
import { keepMode } from "./modes.ts";
import { usePlanStatus } from "./planStatus.ts";
import { keepSplit, wantsSplit } from "./split.ts";
import { ViewSwitch } from "./ViewSwitch.tsx";

const View3dOverlay = lazy(() => import("./View3dOverlay.tsx"));
const SplitLayer = lazy(() => import("./SplitLayer.tsx"));
const PanelHost = lazy(() => import("./PanelHost.tsx"));
const RenderFrame = lazy(() => import("./RenderFrame.tsx"));
const PictureStage = lazy(() => import("./colour/PictureStage.tsx"));
const StoreyOutline = lazy(() => import("./storeys/StoreyOutline.tsx"));

/**
 * The 3D layer of the canvas: the 2D / 3D switch in its corner and, when asked for, the 3D view's
 * controls (over its half when the plan is beside it), the divider and the floating palettes. Their code is loaded only when first used.
 */
export function ThreeLayer() {
  const { t } = useI18n();
  const session = useEngineSession();
  const ready = useEngineState((s) => s.status === "ready" && s.activeDoc !== null);
  const on = useEngineState(is3d);
  const drawn = useEngineState((s) => (activeDocument(s)?.entities ?? 0) > 0);
  const both = useEngineState(wantsSplit);
  const panel = useStore(session.three, (s) => s.panel);
  const ui = useUiStore();
  // Only the drawing: the palette that was open goes out of sight with the panels; one that a command opens
  // meanwhile is what that command needs, and shows.
  const only = useUi((s) => s.onlyDrawing);
  const [entry, setEntry] = useState({ only: false, panel });
  if (entry.only !== only) setEntry({ only, panel: only ? panel : null });
  else if (only && entry.panel !== null && entry.panel !== panel) setEntry({ only, panel: null });
  const putAway = only && panel !== null && panel === entry.panel;
  useEffect(() => keepSplit(session, ui), [session, ui]);
  useEffect(() => keepMode(session, ui), [session, ui]);
  const behind = usePlanStatus().status?.behind === true;
  useEffect(() => {
    if (!ready) session.three.setState({ panel: null });
  }, [ready, session]);
  const anchor = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    const node = anchor.current;
    return node === null ? undefined : acceptDrops(node, session);
  }, [session]);
  if (!ready) return <span ref={anchor} hidden />;
  return (
    <>
      <span ref={anchor} hidden />
      {/* Under the 3D view's controls, which stay bright. */}
      {panel === "render" && !putAway ? (
        <ErrorBoundary>
          <Suspense fallback={null}>
            <RenderFrame shown={on} />
          </Suspense>
        </ErrorBoundary>
      ) : null}
      {panel === "colour" ? (
        <ErrorBoundary>
          <Suspense fallback={null}>
            <PictureStage />
          </Suspense>
        </ErrorBoundary>
      ) : null}
      {on ? (
        <ErrorBoundary>
          <Suspense fallback={null}>
            <View3dOverlay />
          </Suspense>
        </ErrorBoundary>
      ) : null}
      {panel === "storeys" && !putAway ? (
        <ErrorBoundary>
          <Suspense fallback={null}>
            <StoreyOutline />
          </Suspense>
        </ErrorBoundary>
      ) : null}
      {both ? (
        <ErrorBoundary>
          <Suspense fallback={null}>
            <SplitLayer />
          </Suspense>
        </ErrorBoundary>
      ) : null}
      <div className="pointer-events-none absolute inset-x-2 top-2 z-(--bc-z-dock) @container flex items-center justify-end gap-1 *:pointer-events-auto">
        {!only && ((!on && drawn) || behind) ? (
          <Button onClick={() => session.three.setState({ panel: "fromPlan" })}>
            <Icon name="from-plan" size={16} />
            <span className="sr-only sm:not-sr-only">{t("3D from Plan")}</span>
            {behind ? (
              <span className="size-2 shrink-0 rounded-full bg-warn">
                <span className="sr-only">{t("The plan changed after the model was made.")}</span>
              </span>
            ) : null}
          </Button>
        ) : null}
        {on && !both && !only ? <MoveSwitch /> : null}
        <ViewSwitch />
      </div>
      {panel === null ? null : (
        <div className={putAway ? "hidden" : "contents"}>
          <ErrorBoundary>
            <Suspense fallback={null}>
              <PanelHost panel={panel} />
            </Suspense>
          </ErrorBoundary>
        </div>
      )}
    </>
  );
}
