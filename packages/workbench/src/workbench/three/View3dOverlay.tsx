import { Button, cx, Icon } from "@bidcad/ui-kit";
import { lazy, type PointerEvent, Suspense, useEffect, useRef } from "react";
import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { useUi } from "../../state/ui.ts";
import { keepMovement } from "./movePrefs.ts";
import { NavControls } from "./NavControls.tsx";
import { NavHints } from "./NavHints.tsx";
import { Overlay3dPart } from "./Overlay3dPart.tsx";
import { ASIDE_NARROW, ASIDE_WIDE } from "./panelWidths.ts";
import { in3d, showSplit, useFocusBack, useHalfBox } from "./split.ts";
import { useRoom } from "./timeline/useRoom.ts";
import { WayHint } from "./timeline/WayHint.tsx";
import { ViewCube } from "./ViewCube.tsx";
import { ViewToolbar } from "./ViewToolbar.tsx";
import { captureViewKeys } from "./viewKeys.ts";

const walkParts = () => import("./WalkOverlay.tsx");
const WalkOverlay = lazy(walkParts);
const WalkFoot = lazy(() => walkParts().then((m) => ({ default: m.WalkFoot })));

const ModeStatus = lazy(() => import("./ModeStatus.tsx"));

/** In a narrower half the first-time card does not fit beside the switch of the views. */
const NARROW = 480;
/** Lower halves than this have room for the small controls only. */
const LOW = 560;
/** Lower than this not under the view cube: at the other edge. */
const LOWER = 420;
/** And lower than this nowhere: the wheel, drags, fingers and the toolbar do the same. */
const FLAT = 300;
/** What the switch of the views above takes of it. */
const SWITCH = 40;

/**
 * Everything the 3D view draws over the canvas: the view cube with the ways to move, the toolbar, walking,
 * first-time help, and the messages (a model without objects, a computer without a graphics processor).
 */
export default function View3dOverlay() {
  const { t } = useI18n();
  const session = useEngineSession();
  const panel = useStore(session.three, (s) => s.panel);
  const wide = panel === "fromPlan" || panel === "render" || panel === "tours" || panel === "storeys";
  // A palette shrunk to its title is above the tools, not beside them.
  const aside = useUi((s) => panel !== null && !s.shrunkPanels.includes(panel));
  // Only the drawing: what remains is what walking needs.
  const only = useUi((s) => s.onlyDrawing);
  const drawn = useEngineState((s) => (s.view3d?.objects ?? 0) > 0);
  const walking = useEngineState((s) => s.view3d?.walking ?? false);
  const approximate = useEngineState((s) => s.view3d?.approximate ?? false);
  const rendered = useEngineState((s) => s.view3d?.mode === "rendered");
  const empty = useEngineState(
    (s) => s.view3d !== null && !s.view3d.building && s.view3d.objects === 0 && s.running === null,
  );
  const box = useHalfBox("model");
  // Beside the plan the keys are for the half in use.
  const used = useEngineState(in3d);
  // Walking has its own keys.
  useEffect(() => (walking || !used ? undefined : captureViewKeys(session)), [session, walking, used]);
  // Whoever uses its controls works here from then on; a command of the plan goes on there.
  const use = (e: PointerEvent) => {
    // Reading how to move is not working here yet.
    if (e.target instanceof Element && e.target.closest("[data-hints]") !== null) return;
    if (!used && session.store.getState().running === null) void showSplit(session, { active: "model" });
  };
  useEffect(() => keepMovement(session), [session]);
  const root = useRef<HTMLDivElement>(null);
  useFocusBack(root);
  const room = useRoom(root);
  const height = typeof box?.height === "number" ? box.height : room;
  // The switch of the views is above, unless this is the lower half.
  const under = box === undefined || box.top === 0;
  // Ready before "Go inside" is pressed: its keys must answer from the first step.
  useEffect(() => void walkParts().catch(() => undefined), []);
  return (
    <div
      ref={root}
      className="pointer-events-none absolute inset-0 overflow-hidden"
      style={box}
      onPointerDownCapture={use}
      data-testid="view3d-overlay"
    >
      <div
        className={cx(
          "absolute flex gap-1",
          under ? "top-14" : "top-2",
          height < LOWER
            ? "inset-x-2 flex-row-reverse items-start justify-between"
            : "right-2 flex-col items-end",
        )}
      >
        {only ? null : (
          <>
            <Overlay3dPart
              region="viewCube"
              tab={t("View cube")}
              icon="cube"
              openName={t("Open the view cube")}
              closeName={t("Hide the view cube")}
            >
              {/* In a half with hardly any room the toolbar below wraps to three rows. */}
              <ViewCube small={height < FLAT} />
            </Overlay3dPart>
            {walking || height < (under ? FLAT + SWITCH : FLAT) || !drawn ? null : (
              <Overlay3dPart
                region="navigation"
                tab={t("Navigation")}
                icon="orbit"
                openName={t("Open the navigation buttons")}
                closeName={t("Hide the navigation buttons")}
                closeAt="before"
              >
                <NavControls compact={height < LOW} />
              </Overlay3dPart>
            )}
          </>
        )}
      </div>
      {walking || only ? null : <NavHints under={under && Number(box?.width) < NARROW} />}
      {walking ? (
        <Suspense fallback={null}>
          <WalkOverlay />
        </Suspense>
      ) : null}
      {empty && !only ? (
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
          "absolute inset-x-0 bottom-2 @container flex flex-col items-center gap-1 px-2",
          aside && !only && box === undefined && (wide ? ASIDE_WIDE : ASIDE_NARROW),
        )}
      >
        {approximate && !only ? (
          <p
            role="status"
            className="pointer-events-auto rounded-bc bg-chrome-alt/95 px-2 py-0.5 text-xs text-warn"
          >
            {t("This computer has no graphics processor for 3D: the view is approximate.")}
          </p>
        ) : null}
        {rendered && !empty ? (
          // Mounted while out of sight: it is what keeps the realistic picture being made.
          <div className={only ? "hidden" : "contents"}>
            <Suspense fallback={null}>
              <ModeStatus />
            </Suspense>
          </div>
        ) : null}
        {walking ? (
          <Suspense fallback={null}>
            <WalkFoot />
          </Suspense>
        ) : null}
        {only ? null : <WayHint />}
        {only ? null : (
          <Overlay3dPart
            region="view3dToolbar"
            tab={t("3D view tools")}
            icon="cube"
            openName={t("Open the 3D view tools")}
            closeName={t("Hide the 3D view tools")}
            closeAt="above"
          >
            <ViewToolbar low={height < LOWER} />
          </Overlay3dPart>
        )}
      </div>
    </div>
  );
}
