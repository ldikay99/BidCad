import type { Loading, LoadingStage } from "@bidcad/protocol";
import { Button, cx } from "@bidcad/ui-kit";
import { useEffect, useState } from "react";
import { useStore } from "zustand";
import { type EngineSession, useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { show3d } from "../three/actions.ts";
import { useHalfBox } from "../three/split.ts";
import { SLOW_STARTUP_MS } from "./EngineStatus.tsx";

/** Work shorter than this is not worth a message. */
export const LOADING_DELAY_MS = 300;
/** One piece of work follows another this closely: the message stays. */
const LINGER_MS = 150;

/** From the lower edge of the view to its tools, and from them to a note above them, pixels. */
const ABOVE_TOOLS = 16;

/** Work that goes on beside a drawing that can already be used. */
const BESIDE: ReadonlySet<LoadingStage> = new Set(["plants", "details"]);

/** Those whose parts are things one can count; the others are told in hundredths. */
const COUNTED: ReadonlySet<LoadingStage> = new Set(["scene", "plants", "details"]);

/** What is on its way, `null` for nothing and for what lasts less than `delayMs`. */
function useShown(now: Loading | null, delayMs: number): Loading | null {
  const [shown, setShown] = useState(false);
  const [last, setLast] = useState<Loading | null>(null);
  const active = now !== null;
  useEffect(() => {
    const timer = setTimeout(() => setShown(active), active ? delayMs : LINGER_MS);
    return () => clearTimeout(timer);
  }, [active, delayMs]);
  useEffect(() => {
    if (now !== null) setLast(now);
  }, [now]);
  return shown ? (now ?? last) : null;
}

/** What a stage is called. */
function useStageText(): (stage: LoadingStage) => string {
  const { t } = useI18n();
  const what: Record<LoadingStage, string> = {
    reading: t("Reading the file"),
    building: t("Building the drawing"),
    drawing: t("Drawing it on the screen"),
    scene: t("Preparing the 3D view"),
    plants: t("Adding the plants"),
    details: t("Adding textures"),
    fromPlan: t("Creating the 3D model"),
    importing: t("Bringing in the 3D file"),
    filming: t("Looking for the best shots…"),
    exporting: t("Writing the 3D file"),
    saving: t("Saving the drawing"),
    working: t("Working…"),
  };
  return (stage) => what[stage];
}

const useNow = () => useEngineState((s) => (s.status === "ready" ? (s.loading ?? s.waiting) : null));

function Bar({ part }: { part: number | null }) {
  return (
    <span
      className="block h-1 w-full overflow-hidden rounded-full bg-control"
      data-testid="loading-bar"
      data-part={part === null ? "unknown" : part.toFixed(2)}
    >
      <span
        className={cx(
          "bc-loading-bar block h-full rounded-full bg-accent",
          part === null && "bc-loading-busy",
        )}
        style={part === null ? undefined : { transform: `scaleX(${part})` }}
      />
    </span>
  );
}

/** Esc ends work that can be ended, wherever the focus is. */
function useEscStops(session: EngineSession): void {
  const stops = useNow()?.stop !== undefined;
  useEffect(() => {
    if (!stops) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || !session.stopWork()) return;
      // It closes no dialog and clears no selection as well.
      e.preventDefault();
      e.stopPropagation();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [stops, session]);
}

/** The same for a dialog that covers the canvas while the engine does what it asked for. */
export function LoadingLine({ delayMs = LOADING_DELAY_MS }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const loading = useShown(useNow(), delayMs);
  const what = useStageText();
  if (loading === null) return null;
  return (
    <output
      data-testid="loading-line"
      className="flex flex-col gap-1.5 border-t border-panel-border px-5 py-2 text-ui text-text-dim"
    >
      <span className="flex items-center justify-between gap-2">
        {what(loading.stage)}
        {loading.stop === undefined ? null : (
          <Button onClick={() => session.stopWork()}>{t("Cancel")}</Button>
        )}
      </span>
      <Bar part={loading.total > 0 ? Math.min(1, loading.done / loading.total) : null} />
    </output>
  );
}

/**
 * What the canvas is waiting for: a file being read and drawn, the 3D view being prepared, a 3D model
 * being made, a file being written. It appears when that takes long enough to notice, says how far it is
 * when that is known, and never stands in the way: once the model can be used it shrinks to a note in the
 * corner while plants and textures arrive. Work that can be stopped has a Cancel button, and Esc does the same.
 */
export function LoadingOverlay({ delayMs = LOADING_DELAY_MS, slowAfterMs = SLOW_STARTUP_MS }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const what = useStageText();
  const loading = useShown(useNow(), delayMs);
  useEscStops(session);
  const walking = useEngineState((s) => s.view3d?.walking ?? false);
  const model = useHalfBox("model");
  const edge = useStore(session.three, (s) => s.edge);
  const visible = loading !== null;
  const [slow, setSlow] = useState(false);
  useEffect(() => {
    setSlow(false);
    if (!visible) return;
    const timer = setTimeout(() => setSlow(true), slowAfterMs);
    return () => clearTimeout(timer);
  }, [visible, slowAfterMs]);
  if (loading === null) return null;

  const { stage, done, total, stop } = loading;
  // The plan beside the 3D view can be used meanwhile.
  const box = stage === "scene" || BESIDE.has(stage) ? model : undefined;
  const known = total > 0;
  const part = known ? Math.min(1, done / total) : null;
  const count = known && COUNTED.has(stage) ? t("{done} of {total}", { done, total }) : null;
  const bar = <Bar part={part} />;

  // The model can already be used: a note in the corner.
  if (BESIDE.has(stage) || (stage === "scene" && done > 0)) {
    return (
      <div className="pointer-events-none absolute inset-0 z-(--bc-z-dock)" style={box}>
        <output
          data-testid="loading"
          data-stage={stage}
          className={cx(
            "absolute flex w-56 flex-col gap-1.5 rounded-bc border border-field-border bg-chrome-alt/95 px-2.5 py-1.5 text-xs text-text-dim",
            // Where the arrows for walking are not, nor the tools on their rows.
            walking ? "top-44 right-2" : edge?.left ? "right-12" : "left-2",
            walking || edge !== null
              ? ""
              : box === undefined
                ? "bottom-48 sm:bottom-14 sm:pointer-coarse:bottom-20"
                : "bottom-24",
          )}
          style={walking || edge === null ? undefined : { bottom: edge.tools + ABOVE_TOOLS }}
        >
          <span className="flex justify-between gap-2">
            <span>{what(stage)}</span>
            {count === null ? null : <span className="tabular-nums">{count}</span>}
          </span>
          {bar}
        </output>
      </div>
    );
  }
  return (
    <div
      className="pointer-events-none absolute inset-0 z-(--bc-z-dock) flex items-center justify-center p-4"
      style={box}
    >
      <div className="flex w-[min(22rem,100%)] flex-col items-center gap-3 rounded-bc border border-field-border bg-chrome-alt px-4 py-3 text-center text-text-dim shadow-lg">
        <output data-testid="loading" data-stage={stage} className="flex w-full flex-col items-center gap-2">
          <span className="text-lg text-text">{what(stage)}</span>
          {bar}
          {count === null ? null : <span className="text-ui tabular-nums">{count}</span>}
          {slow ? (
            <span className="text-ui">
              {t(
                "This is taking longer than usual, probably because the computer is busy. It keeps going on its own.",
              )}
            </span>
          ) : null}
        </output>
        {stage === "scene" || stop !== undefined ? (
          <Button
            className="pointer-events-auto"
            onClick={() => {
              if (stop === undefined) void show3d(session, false);
              else session.stopWork();
            }}
          >
            {t("Cancel")}
          </Button>
        ) : null}
      </div>
    </div>
  );
}
