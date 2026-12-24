import { Splitter, useBreakpoint } from "@bidcad/ui-kit";
import { useEffect, useRef, useState } from "react";
import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { tourShown, useTours } from "../tourData.ts";
import { tourPrefsOf } from "../tourPrefs.ts";
import { timelineOf } from "./control.ts";
import { EditBar } from "./EditBar.tsx";
import { EmptyTimeline } from "./EmptyTimeline.tsx";
import { Inspector } from "./Inspector.tsx";
import { PlayerBar } from "./PlayerBar.tsx";
import { clampHeight, HEIGHT, TALL, timelinePrefsOf } from "./prefs.ts";
import { clampZoom, fitZoom, timeOf, xOf } from "./scale.ts";
import { Tracks } from "./Tracks.tsx";
import { useTimelineKeys } from "./useTimelineKeys.ts";

/** Zooming with the buttons keeps this much of the width left of the playhead at least. */
const NEAR = 24;

/**
 * The timeline under the 3D view: a player, and the keys, shots and curves of the animation. Everything it
 * changes is a command of the engine, which alone knows how the camera moves.
 */
export default function Timeline() {
  const { t } = useI18n();
  const session = useEngineSession();
  const control = timelineOf(session);
  const prefs = timelinePrefsOf(session);
  // Curves, or all rows, are nothing in a low strip.
  const least = useStore(prefs, (s) => ((s.show === "curves" || s.light) && !s.slim ? TALL : HEIGHT.min));
  const height = useStore(prefs, (s) => Math.max(s.height, least));
  const small = useStore(prefs, (s) => s.slim);
  const bp = useBreakpoint();
  const slim = small || bp.short;
  const fps = useStore(tourPrefsOf(session), (s) => s.fps);
  const { tours } = useTours();
  const wanted = useStore(tourPrefsOf(session), (s) => s.tour);
  const inView = useEngineState((s) => s.view3d?.tour?.handle ?? null);
  const tour = tours === null ? null : tourShown(tours, wanted ?? inView);
  const handle = tour?.handle ?? null;
  const loading = tours === null;
  const animation = useStore(control.store, (s) => s.animation);
  const root = useRef<HTMLElement>(null);

  useEffect(() => (loading ? undefined : control.follow(handle)), [control, handle, loading]);
  // Its way is drawn, and it can be played, as long as the timeline is open.
  useEffect(() => {
    if (handle === null || inView === handle || animation?.handle !== handle) return;
    control.show(control.store.getState().time);
  }, [control, handle, inView, animation?.handle]);
  useEffect(
    () => () => {
      const t = session.store.getState().view3d?.tour;
      if (t && !t.playing && session.three.getState().panel !== "tours")
        void control.ask({ action: "close" });
    },
    [session, control],
  );

  // ---------------- zoom ----------------

  const [width, setWidth] = useState(0);
  /** `null`: everything is in sight, whatever its length. */
  const [own, setOwn] = useState<number | null>(null);
  const fitted = useStore(control.store, (s) => s.fitted ?? 0);
  const perSecond = own ?? fitZoom(fitted, width);
  const rows = () => root.current?.querySelector<HTMLElement>("[data-testid=timeline-rows]") ?? null;
  /** Zooms so that the moment at `x` of the content stays where it is. */
  const about = (factor: number, x: number) => {
    const next = clampZoom(perSecond * factor);
    const el = rows();
    const left = xOf(timeOf(x, perSecond), next) - x;
    setOwn(next);
    if (el) {
      const to = el.scrollLeft + left;
      requestAnimationFrame(() => {
        el.scrollLeft = to;
      });
    }
  };
  const zoom = {
    by: (factor: number) => {
      const el = rows();
      const x = xOf(control.store.getState().time, perSecond);
      const seen = el !== null && x >= el.scrollLeft && x <= el.scrollLeft + width;
      about(factor, seen ? x : (el?.scrollLeft ?? 0) + Math.max(NEAR, width / 2));
    },
    fit: () => {
      setOwn(null);
      control.fit();
    },
  };
  const handleKey = useTimelineKeys(zoom);

  const empty = !loading && tours.length === 0;
  const body =
    empty || !animation ? (
      <EmptyTimeline loading={!empty} low={bp.short} />
    ) : (
      <>
        <PlayerBar animation={animation} tours={tours ?? []} slim={slim} />
        {slim ? null : (
          <>
            <EditBar tour={tour} zoom={zoom} />
            <Tracks animation={animation} fps={fps} zoom={{ perSecond, about }} onWidth={setWidth} />
            <Inspector animation={animation} fps={fps} />
          </>
        )}
      </>
    );
  // On a phone that lies the view keeps its room: one row, with keys or without.
  const tall = !slim || (empty && !bp.short);
  return (
    <section
      ref={root}
      aria-label={t("Timeline")}
      data-timeline={slim ? "slim" : "whole"}
      tabIndex={-1}
      onKeyDown={handleKey}
      style={tall ? { height } : undefined}
      className="@container relative flex max-h-[62%] min-w-0 shrink-0 flex-col border-t border-panel-border bg-chrome text-text outline-none"
    >
      {tall ? (
        <Splitter
          orientation="horizontal"
          invert
          label={t("Height of the timeline")}
          value={height}
          min={least}
          max={HEIGHT.max}
          onValueChange={(v) => prefs.setState({ height: clampHeight(v) })}
          onReset={() => prefs.setState({ height: HEIGHT.initial })}
          className="absolute inset-x-0 -top-1 z-6 bg-transparent!"
        />
      ) : null}
      {body}
    </section>
  );
}
