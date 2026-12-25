import { Button, cx, Icon } from "@bidcad/ui-kit";
import { lazy, type PointerEvent, Suspense, useEffect, useRef } from "react";
import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { useUi } from "../../state/ui.ts";
import { view3dRequest } from "./actions.ts";
import { keepMovement } from "./movePrefs.ts";
import { NavControls } from "./NavControls.tsx";
import { NavHints, useNavHints } from "./NavHints.tsx";
import { Overlay3dPart } from "./Overlay3dPart.tsx";
import { cornerOf, EDGE, toolRows, UNDER_SWITCH, UNDER_SWITCH_FINGER } from "./overlayRoom.ts";
import { ASIDE_NARROW, ASIDE_WIDE } from "./panelWidths.ts";
import { in3d, showSplit, useFocusBack, useHalfBox } from "./split.ts";
import { WayHint } from "./timeline/WayHint.tsx";
import { useSize } from "./useSize.ts";
import { ViewCube } from "./ViewCube.tsx";
import { ViewToolbar } from "./ViewToolbar.tsx";
import { captureViewKeys } from "./viewKeys.ts";
import { touches } from "./WalkSticks.tsx";

const walkParts = () => import("./WalkOverlay.tsx");
const WalkOverlay = lazy(walkParts);
const WalkCard = lazy(() => walkParts().then((m) => ({ default: m.WalkCard })));
const WalkFoot = lazy(() => walkParts().then((m) => ({ default: m.WalkFoot })));

const ModeStatus = lazy(() => import("./ModeStatus.tsx"));

/** In a narrower view the first-time card and the walking bar do not fit beside the switches above. */
const NARROW = 600;
/** From this width on the card on moving fits beside them; below them only where the view is `TALL`. */
const WIDE = 740;
const TALL = 330;
/** The switches above have names from this width on, and how wide they are then and before (see `MoveSwitch`). */
const NAMED = 672;
const SWITCHES = { pictures: 256, named: 432 } as const;
/** In a lower view the tools take as few rows as they can. */
const LOW = 560;
/** A lower view has no room for the tools while a card is read, or while two sticks are in its corners. */
const FLAT = 290;
/** From this width on the card on walking stands beside the walking bar. */
const BESIDE = 640;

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
  const size = useSize(root);
  const height = size?.height ?? Number.POSITIVE_INFINITY;
  const width = size?.width ?? Number.POSITIVE_INFINITY;
  const finger = touches();
  const hints = useNavHints();
  const card = hints.shown && !walking && !only;
  // What stands at the lower edge, and of it what is there also when the card on walking is read.
  const foot = useRef<HTMLDivElement>(null);
  const tools = useRef<HTMLDivElement>(null);
  const footHeight = useSize(foot)?.height ?? 0;
  const toolsHeight = useSize(tools)?.height ?? 0;
  const tight = height < FLAT && (card || (walking && finger));
  // The switch of the views is above, unless this is the lower half.
  const under = box === undefined || box.top === 0;
  const top = under ? (finger ? UNDER_SWITCH_FINGER : UNDER_SWITCH) : EDGE;
  const cubeOpen = useUi((s) => s.regions.viewCube);
  const corner = cornerOf(height - top - footHeight - 2 * EDGE, { finger, cubeOpen });
  // Where the card on moving would reach over them it comes first, then they.
  const moves = walking || !drawn || (card && (width < NARROW || corner.beside)) ? null : corner.moves;
  const ways = useRef<HTMLDivElement>(null);
  const waysWidth = useSize(ways)?.width ?? 0;
  const left = moves !== null && corner.beside && !only ? waysWidth : 0;
  useEffect(() => session.three.setState({ edge: { tools: footHeight, left } }), [session, footHeight, left]);
  useEffect(() => () => session.three.setState({ edge: null }), [session]);
  // The picture of a camera that is moved is the engine's: it stands beside them.
  useEffect(() => {
    if (left === 0) return;
    const tell = (px: number) => void view3dRequest(session, "view3d.handle", { left: px });
    tell(left);
    return () => tell(0);
  }, [session, left]);
  const beneath = under && width < NARROW;
  const below = beneath || (under && width < WIDE && height > TALL);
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
          // At the other edge they leave the middle to the model.
          corner.beside
            ? "inset-x-2 flex-row-reverse items-start justify-between"
            : "right-2 flex-col items-end",
        )}
        style={{ top }}
      >
        {only || corner.cube === null ? null : (
          <Overlay3dPart
            region="viewCube"
            tab={t("View cube")}
            icon="cube"
            openName={t("Open the view cube")}
            closeName={t("Hide the view cube")}
          >
            <ViewCube small={corner.cube === "small"} />
          </Overlay3dPart>
        )}
        <div ref={ways} className="empty:hidden">
          {only || moves === null ? null : (
            <Overlay3dPart
              region="navigation"
              tab={t("Navigation")}
              icon="orbit"
              openName={t("Open the navigation buttons")}
              closeName={t("Hide the navigation buttons")}
              closeAt="before"
            >
              <NavControls size={moves} />
            </Overlay3dPart>
          )}
        </div>
      </div>
      {card ? (
        <NavHints
          under={below}
          most={below || !under ? undefined : width - (width < NAMED ? SWITCHES.pictures : SWITCHES.named)}
          asked={hints.asked}
          onClose={hints.close}
        />
      ) : null}
      {walking ? (
        <Suspense fallback={null}>
          <WalkOverlay
            under={beneath}
            // Between the sticks, where they leave it no height.
            inside={tight}
            most={height - (beneath ? UNDER_SWITCH : EDGE) - (tight ? 0 : toolsHeight) - 2 * EDGE}
            wide={width >= BESIDE && !tight}
          />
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
        ref={foot}
        className={cx(
          "absolute inset-x-0 bottom-2 @container flex flex-col items-center gap-1 px-2",
          aside && !only && box === undefined && (wide ? ASIDE_WIDE : ASIDE_NARROW),
        )}
      >
        {walking ? (
          <Suspense fallback={null}>
            <WalkCard wide={width >= BESIDE && !tight} />
          </Suspense>
        ) : null}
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
        <div ref={tools} className="flex w-full flex-col items-center gap-1">
          {walking ? (
            <Suspense fallback={null}>
              <WalkFoot tight={tight} />
            </Suspense>
          ) : null}
          {only ? null : <WayHint />}
          {only || tight ? null : (
            <Overlay3dPart
              region="view3dToolbar"
              tab={t("3D view tools")}
              icon="cube"
              openName={t("Open the 3D view tools")}
              closeName={t("Hide the 3D view tools")}
              // Above them are the switches when there is hardly any height.
              closeAt={height < FLAT ? "before" : "above"}
            >
              <ViewToolbar low={height < LOW} flat={height < FLAT} rows={toolRows(height, top, finger)} />
            </Overlay3dPart>
          )}
        </div>
      </div>
    </div>
  );
}
