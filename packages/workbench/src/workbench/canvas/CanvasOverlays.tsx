import { useLayoutEffect, useRef } from "react";
import { useCursorState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { DynamicInput } from "../dyninput/DynamicInput.tsx";
import { CyclingMenu } from "./CyclingMenu.tsx";
import { GripMenu } from "./GripMenu.tsx";
import { CameraPicture, HandleTip } from "./HandleTip.tsx";
import { MTextEditor } from "./MTextEditor.tsx";
import { placeTip, TIP_OFFSET } from "./tip.ts";
import { useCanvasLabels } from "./useCanvasLabels.ts";
import { viewAttribute, worldToScreen } from "./view.ts";

/**
 * What the interface draws over the canvas (the engine draws the rest: crosshair, snap markers, grips,
 * windows): tooltips naming the snap and the tracking path, the selection-cycling badge, the lasso
 * being drawn, the grip menu, the selection-cycling list, dynamic input and the in-place MTEXT editor. Placed from the engine's
 * view; only the cursor store (pointer rate) re-renders them.
 */
export function CanvasOverlays() {
  const view = useCursorState((s) => s.view);
  return (
    <div
      data-testid="canvas-overlays"
      data-view={viewAttribute(view)}
      className="pointer-events-none absolute inset-0 overflow-hidden"
    >
      <LassoOutline />
      <SnapTooltip />
      <TrackingTooltip />
      <HandTooltip />
      <CameraPicture />
      <HandleTip />
      <CyclingBadge />
      <GripMenu />
      <CyclingMenu />
      <DynamicInput />
      <MTextEditor />
    </div>
  );
}

const TIP_CLASS =
  "absolute z-(--bc-z-overlay) whitespace-nowrap rounded-sm border border-field-border bg-chrome-alt px-1.5 py-0.5 text-xs text-text shadow";

function SnapTooltip() {
  const label = useCanvasLabels();
  const snap = useCursorState((s) => s.cursor?.snap ?? null);
  const view = useCursorState((s) => s.view);
  const inside = useCursorState((s) => s.pointer !== null);
  if (snap === null || view === null || !inside) return null;
  const at = worldToScreen(view, snap.point);
  return (
    <div className={TIP_CLASS} style={{ left: at.x + TIP_OFFSET, top: at.y + TIP_OFFSET }}>
      <span className="text-(--bc-snap)">{label(snap.name)}</span>
    </div>
  );
}

function TrackingTooltip() {
  const { t } = useI18n();
  const label = useCanvasLabels();
  const track = useCursorState((s) => s.cursor?.track ?? null);
  const snapped = useCursorState((s) => s.cursor?.snapped ?? null);
  const hasSnap = useCursorState((s) => (s.cursor?.snap ?? null) !== null);
  const view = useCursorState((s) => s.view);
  const inside = useCursorState((s) => s.pointer !== null);
  if (track === null || snapped === null || view === null || !inside) return null;
  const at = worldToScreen(view, snapped);
  // Below the snap name when both show.
  const top = at.y + TIP_OFFSET + (hasSnap ? 22 : 0);
  return (
    <div className={TIP_CLASS} style={{ left: at.x + TIP_OFFSET, top }}>
      {t("{name}: {distance} < {angle}", {
        name: label(track.name),
        distance: track.distance,
        angle: track.angle,
      })}
    </div>
  );
}

/** What a click does with the door, drawer or lamp under the pointer, before it does. */
function HandTooltip() {
  const { t } = useI18n();
  const hand = useCursorState((s) => s.cursor?.hand ?? null);
  const pointer = useCursorState((s) => s.pointer);
  const tip = useRef<HTMLDivElement>(null);
  // Its size is known when it is there, and changes with what it says.
  useLayoutEffect(() => {
    if (tip.current !== null && pointer !== null) placeTip(tip.current, pointer);
  });
  if (hand === null || pointer === null) return null;
  const acts = { open: t("Open"), close: t("Close"), switchOn: t("Switch on"), switchOff: t("Switch off") };
  return (
    <div ref={tip} data-testid="hand-hint" className={TIP_CLASS}>
      {acts[hand.act]}
      <span className="ms-1.5 text-text-faint">{hand.near ? "E" : t("Double click")}</span>
    </div>
  );
}

function CyclingBadge() {
  const { t } = useI18n();
  const cycling = useCursorState((s) => s.cursor?.cycling ?? false);
  const pointer = useCursorState((s) => s.pointer);
  if (!cycling || pointer === null) return null;
  return (
    <div
      role="img"
      aria-label={t("Overlapping objects: click to choose one")}
      className="absolute z-(--bc-z-overlay) size-3"
      style={{ left: pointer.x + 10, top: pointer.y - 22 }}
    >
      <span className="absolute start-0 top-0 size-2 border border-(--bc-selection) bg-chrome-alt" />
      <span className="absolute start-1 top-1 size-2 border border-(--bc-selection) bg-chrome-alt" />
    </div>
  );
}

function LassoOutline() {
  const lasso = useCursorState((s) => s.lasso);
  if (lasso === null || lasso.points.length < 2) return null;
  const points = lasso.points.map((p) => `${p.x},${p.y}`).join(" ");
  return (
    <svg
      data-testid="lasso"
      data-crossing={lasso.crossing ? "" : undefined}
      className="absolute inset-0 size-full"
      aria-hidden="true"
    >
      <polygon
        points={points}
        fill={lasso.crossing ? "var(--bc-success)" : "var(--bc-selection)"}
        fillOpacity={0.12}
        stroke={lasso.crossing ? "var(--bc-success)" : "var(--bc-selection)"}
        strokeWidth={1}
        strokeDasharray={lasso.crossing ? "6 4" : undefined}
      />
    </svg>
  );
}
