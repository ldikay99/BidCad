import { cx, Icon, IconButton } from "@bidcad/ui-kit";
import { useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from "react";
import { useStore } from "zustand";
import { useShallow } from "zustand/react/shallow";
import { useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { type Animation, TRACKS } from "./animation.ts";
import { ChannelList, CurveGraph } from "./CurveGraph.tsx";
import { timelineOf } from "./control.ts";
import { cameraMark, type Draft, type MarkId, type Marks, spanOf, timeOfMark, trackMark } from "./edit.ts";
import { KeyMark } from "./KeyMark.tsx";
import { channelNames, shotName } from "./names.ts";
import { Playhead } from "./Playhead.tsx";
import { timelinePrefsOf } from "./prefs.ts";
import { RULER, Ruler } from "./Ruler.tsx";
import { PAD, timeOf, xOf } from "./scale.ts";
import { curvePath, useCurves } from "./useCurves.ts";
import { addTo, NAMES, usePresses } from "./usePresses.ts";

/** The rows, CSS pixels. */
const SHOTS = 24;
const KEYS = 30;
const ROW = 24;
/** The least of the graph of the curves. */
const GRAPH = 72;
/** Marks this far outside are drawn too, so that none appears late. */
const MARGIN = 60;

export interface Zoom {
  perSecond: number;
  /** Zooms so that the moment under `x` (of the content) stays there. */
  about: (factor: number, x: number) => void;
}

/** The ruler, the rows and the curves in one box that scrolls; every press and drag on them ends here. */
export function Tracks({
  animation,
  fps,
  zoom,
  onWidth,
}: {
  animation: Animation;
  fps: number;
  zoom: Zoom;
  /** The room for the rows, without the names. */
  onWidth: (width: number) => void;
}) {
  const { t } = useI18n();
  const session = useEngineSession();
  const control = timelineOf(session);
  const prefs = timelinePrefsOf(session);
  const { show, channels, light } = useStore(
    prefs,
    useShallow((s) => ({ show: s.show, channels: s.channels, light: s.light })),
  );
  const marks = useStore(control.store, (s) => s.marks);
  const current = useStore(control.store, (s) => s.current);
  const gone = useStore(control.store, (s) => s.gone);
  const draft = useStore(control.store, (s) => s.draft);
  const hover = useStore(control.store, (s) => s.hover);
  const { perSecond } = zoom;
  const box = useRef<HTMLDivElement>(null);
  const [view, setView] = useState({ left: 0, width: 600, height: 120 });
  const names = channelNames(t);
  const curvesShown = show === "curves";
  const drawn = curvesShown ? channels : light ? animation.tracks.map((x) => x.channel) : [];
  const curves = useCurves(animation, drawn);

  const tell = useEffectEvent(onWidth);
  useLayoutEffect(() => {
    const el = box.current;
    if (el === null) return;
    const read = () => {
      setView((v) => {
        const next = { left: el.scrollLeft, width: el.clientWidth - NAMES, height: el.clientHeight };
        return next.left === v.left && next.width === v.width && next.height === v.height ? v : next;
      });
      tell(el.clientWidth - NAMES);
    };
    read();
    const sizes = new ResizeObserver(read);
    sizes.observe(el);
    el.addEventListener("scroll", read, { passive: true });
    return () => {
      sizes.disconnect();
      el.removeEventListener("scroll", read);
    };
  }, []);

  // The wheel with Ctrl (and two fingers that spread) zooms about the pointer.
  const about = useEffectEvent(zoom.about);
  useEffect(() => {
    const el = box.current;
    if (el === null) return;
    const wheel = (e: WheelEvent) => {
      if (e.ctrlKey || e.metaKey) {
        e.preventDefault();
        const x = e.clientX - el.getBoundingClientRect().left - NAMES + el.scrollLeft;
        about(Math.exp(-e.deltaY * (e.deltaMode === 0 ? 0.004 : 0.12)), x);
      } else if (e.deltaX === 0 && !e.shiftKey && el.scrollHeight <= el.clientHeight + 1) {
        // Nothing to go down to: along time.
        el.scrollLeft += e.deltaMode === 0 ? e.deltaY : e.deltaY * 30;
        e.preventDefault();
      }
    };
    el.addEventListener("wheel", wheel, { passive: false });
    return () => el.removeEventListener("wheel", wheel);
  }, []);

  const seconds = animation.seconds;
  const content = Math.max(view.width, xOf(seconds + 2, perSecond) + PAD);
  const shown = {
    from: timeOf(view.left - MARGIN, perSecond),
    to: timeOf(view.left + view.width + MARGIN, perSecond),
  };
  const place = draft?.place ?? ((_: MarkId, time: number) => time);
  const inSight = (time: number) => time >= shown.from && time <= shown.to;
  const tabTo = current ?? cameraMark(animation.keys[0]?.key ?? 1);

  const rows = TRACKS.map((channel) => ({
    channel: channel as string,
    keys: animation.tracks.find((x) => x.channel === channel)?.keys ?? [],
  })).concat(animation.tracks.filter((x) => !TRACKS.some((c) => c === x.channel)).map((x) => ({ ...x })));

  const { down, double, over, snapped, frame, carried } = usePresses({
    box,
    animation,
    rows,
    fps,
    perSecond,
  });

  /** Keeps the playhead in sight while it plays. */
  const follow = (x: number) => {
    const el = box.current;
    if (el === null || !control.playing) return;
    const width = el.clientWidth - NAMES;
    if (x < el.scrollLeft || x > el.scrollLeft + width - 8) el.scrollLeft = Math.max(0, x - 24);
  };

  // ---------------- drawing ----------------

  const span = marks.size > 1 ? spanOf(animation, marks) : null;
  const bracket =
    span === null || span.to - span.from < 1e-6
      ? null
      : (() => {
          const at = [...marks].map((m) => place(m, timeOfMark(animation, m) ?? 0));
          return { from: Math.min(...at), to: Math.max(...at) };
        })();
  const graphHeight = Math.max(GRAPH, view.height - RULER - KEYS);
  const order = carried === null ? null : animation.shots.filter((s) => s.shot !== carried.shot);
  const caret =
    carried === null || order === null
      ? null
      : (order[carried.place]?.from ?? animation.shots.at(-1)?.to ?? 0);
  const name = (text: string, height: number, extra?: React.ReactNode, className?: string) => (
    <div
      data-names=""
      style={{ height, width: NAMES }}
      className={cx(
        "sticky left-0 z-4 flex shrink-0 items-center gap-1 border-e border-panel-border bg-chrome-alt ps-2 text-xs text-text-dim",
        className,
      )}
    >
      <span className="min-w-0 flex-1 truncate">{text}</span>
      {extra}
    </div>
  );
  const seam = "border-b border-panel-border/60";
  const lit = rows.some((x) => x.keys.length > 0);
  const built = rows.some((x) => x.channel === "build" || x.channel === "plan");

  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: presses are handled in one place for all marks, which are buttons of their own; the keys are the timeline's.
    <div
      ref={box}
      data-testid="timeline-rows"
      className="relative min-h-0 flex-1 overflow-auto overscroll-contain border-t border-panel-border bg-field select-none"
      onPointerDown={down}
      onDoubleClick={double}
      onPointerOver={over}
      onPointerLeave={() => control.hover(null)}
    >
      <div style={{ width: NAMES + content }} className="relative flex min-h-full flex-col">
        {/* The ruler stays above. */}
        <div
          style={{ height: RULER }}
          className="sticky top-0 z-5 flex shrink-0 border-b border-panel-border bg-chrome-alt"
        >
          {name("", RULER - 1)}
          <div className="relative flex-1">
            <Ruler
              animation={animation}
              control={control}
              perSecond={perSecond}
              fps={fps}
              from={shown.from}
              to={shown.to}
            />
          </div>
        </div>
        {curvesShown ? null : (
          <div style={{ height: SHOTS }} className={cx("flex shrink-0", seam)}>
            {name(t("Shots"), SHOTS - 1)}
            <div className="relative flex-1">
              {animation.shots.map((s) => {
                const own = animation.keys.filter((k) => k.key >= s.first && k.key <= s.last);
                const all = own.length > 0 && own.every((k) => marks.has(cameraMark(k.key)));
                const lifted = carried?.shot === s.shot;
                return (
                  <button
                    key={s.shot}
                    type="button"
                    data-shot={s.shot}
                    aria-pressed={all}
                    style={{
                      left: xOf(s.from, perSecond),
                      width: Math.max(6, (s.to - s.from) * perSecond - 1),
                      ...(lifted ? { transform: `translateX(${carried.dx}px)` } : {}),
                    }}
                    className={cx(
                      "absolute inset-y-0.5 cursor-default touch-none truncate rounded-sm border px-1.5 text-start text-xs outline-none",
                      "focus-visible:outline-2 focus-visible:outline-focus-ring",
                      all
                        ? "border-accent bg-accent/35 text-text"
                        : "border-accent/40 bg-accent/15 text-text-dim hover:bg-accent/25",
                      lifted && "z-2 opacity-80 shadow-lg",
                    )}
                  >
                    {shotName(t, s)}
                  </button>
                );
              })}
              {caret === null ? null : (
                <span
                  style={{ left: xOf(caret, perSecond) - 1.5 }}
                  className="absolute inset-y-0 z-3 w-0.75 rounded-full bg-accent"
                />
              )}
            </div>
          </div>
        )}
        <div style={{ height: KEYS }} className={cx("flex shrink-0", seam)}>
          {name(t("Camera"), KEYS - 1)}
          <div data-lane="camera" className="relative flex-1">
            <Stretches animation={animation} gone={gone} place={place} perSecond={perSecond} />
            {animation.keys.map((k) => {
              const mark = cameraMark(k.key);
              const time = place(mark, k.time);
              return inSight(time) ? (
                <KeyMark
                  key={mark}
                  mark={mark}
                  x={xOf(time, perSecond)}
                  chosen={marks.has(mark)}
                  gone={gone.has(mark)}
                  current={mark === tabTo}
                  hovered={hover === k.key}
                  name={t("Key {n}", { n: k.key })}
                  time={time}
                />
              ) : null;
            })}
            {bracket === null ? null : (
              <div
                style={{ left: xOf(bracket.from, perSecond), width: (bracket.to - bracket.from) * perSecond }}
                className="pointer-events-none absolute top-0.5 h-0.5 rounded-full bg-accent"
              >
                {(["from", "to"] as const).map((end) => (
                  <span
                    key={end}
                    data-stretch={end}
                    className={cx(
                      "pointer-events-auto absolute -top-1 h-2.5 w-3 cursor-col-resize touch-none after:absolute after:inset-y-0 after:w-1 after:rounded-full after:bg-accent",
                      end === "from" ? "-left-2 after:left-1" : "-right-2 after:right-1",
                    )}
                  />
                ))}
              </div>
            )}
          </div>
        </div>
        {curvesShown ? (
          <div style={{ height: graphHeight }} className="flex shrink-0">
            {name("", graphHeight, null, "relative p-0!")}
            <div className="relative flex-1 overflow-hidden">
              <CurveGraph
                animation={animation}
                curves={curves}
                channels={channels}
                control={control}
                perSecond={perSecond}
                width={content}
                height={graphHeight}
              />
            </div>
          </div>
        ) : (
          <>
            <div style={{ height: ROW - 2 }} className={cx("flex shrink-0", seam)}>
              <div
                data-names=""
                style={{ width: NAMES }}
                className="sticky left-0 z-4 flex shrink-0 border-e border-panel-border bg-chrome-alt"
              >
                <button
                  type="button"
                  aria-expanded={light}
                  onClick={() => prefs.setState({ light: !light })}
                  className="flex w-full cursor-default items-center gap-0.5 ps-1 text-start text-xs text-text-dim hover:bg-control-hover hover:text-text"
                >
                  <Icon name={light ? "chevron-down" : "chevron-right"} size={12} />
                  <span className="truncate">{built ? t("Building and light") : t("Sun and light")}</span>
                </button>
              </div>
              <div className="relative flex-1">
                {light || !lit
                  ? null
                  : rows.flatMap((x) =>
                      x.keys.map((k, i) => (
                        <span
                          key={trackMark(x.channel, i)}
                          style={{ left: xOf(k.time, perSecond) - 2 }}
                          className="absolute top-1/2 size-1 -translate-y-1/2 rounded-full bg-text-faint"
                        />
                      )),
                    )}
              </div>
            </div>
            {light
              ? rows.map((x) => {
                  const label = names[x.channel]?.name ?? x.channel;
                  const curve = x.keys.length > 0 ? curves.find((c) => c.channel === x.channel) : undefined;
                  return (
                    <div key={x.channel} style={{ height: ROW }} className={cx("flex shrink-0", seam)}>
                      {name(
                        label,
                        ROW - 1,
                        <IconButton
                          icon="plus"
                          iconSize={12}
                          label={t("Add a key of {name} here", { name: label })}
                          onClick={() => void addTo(control, x, control.store.getState().time)}
                          className="size-5!"
                        />,
                        "pe-1",
                      )}
                      <div data-lane={x.channel} className="relative flex-1">
                        {curve === undefined ? null : (
                          <svg aria-hidden="true" className="absolute inset-0 size-full overflow-visible">
                            <path
                              d={curvePath(curve, seconds, perSecond, ROW, 5)}
                              transform={`translate(${PAD} 0)`}
                              className="fill-none stroke-warn/60"
                            />
                          </svg>
                        )}
                        {x.keys.map((k, i) => {
                          const mark = trackMark(x.channel, i);
                          const time = place(mark, k.time);
                          return inSight(time) ? (
                            <KeyMark
                              key={mark}
                              small
                              mark={mark}
                              x={xOf(time, perSecond)}
                              chosen={marks.has(mark)}
                              gone={gone.has(mark)}
                              current={mark === tabTo}
                              name={`${label} ${Number(k.value.toFixed(2))}`}
                              time={time}
                            />
                          ) : null;
                        })}
                      </div>
                    </div>
                  );
                })
              : null}
          </>
        )}
        {/* After the end there is nothing yet. */}
        <div
          aria-hidden="true"
          style={{ left: NAMES + xOf(seconds, perSecond), top: RULER }}
          className="pointer-events-none absolute right-0 bottom-0 border-s border-text-faint/50 bg-chrome/45"
        />
        <div
          style={{ left: NAMES }}
          className="pointer-events-none absolute inset-y-0 right-0 overflow-x-clip"
        >
          {snapped === null ? null : (
            <span
              data-testid="snap-line"
              style={{ left: xOf(snapped, perSecond) - 0.5 }}
              className="absolute inset-y-0 z-3 w-px bg-accent"
            />
          )}
          {frame === null ? null : (
            <span
              style={{ left: frame.x, top: frame.y, width: frame.width, height: frame.height }}
              className="absolute z-3 border border-accent bg-accent/15"
            />
          )}
        </div>
        <div style={{ left: NAMES }} className="pointer-events-none absolute top-0 bottom-0 z-5 w-0">
          <Playhead control={control} perSecond={perSecond} onMove={follow} />
        </div>
      </div>
      {curvesShown ? (
        <ChannelPanel height={graphHeight}>
          <ChannelList
            curves={curves}
            channels={channels}
            seconds={seconds}
            control={control}
            onChange={(next) => prefs.setState({ channels: next })}
          />
        </ChannelPanel>
      ) : null}
    </div>
  );
}

/** The names of the curves over the column of the names; it stays when the rows scroll. */
function ChannelPanel({ height, children }: { height: number; children: React.ReactNode }) {
  return (
    <div
      data-names=""
      style={{ height, width: NAMES - 1, marginTop: -height }}
      className="sticky bottom-0 left-0 z-6 bg-chrome-alt"
    >
      {children}
    </div>
  );
}

/** The way between the keys: a line, dashed where the camera stays and then jumps; a bar where it waits. */
function Stretches({
  animation,
  gone,
  place,
  perSecond,
}: {
  animation: Animation;
  gone: Marks;
  place: Draft["place"];
  perSecond: number;
}) {
  const middle = (KEYS - 1) / 2;
  let line = "";
  let held = "";
  let wait = "";
  const at = animation.keys
    .filter((k) => !gone.has(cameraMark(k.key)))
    .map((k) => ({ k, time: place(cameraMark(k.key), k.time) }))
    .sort((a, b) => a.time - b.time);
  for (const [i, { k, time }] of at.entries()) {
    const x = xOf(time, perSecond);
    const go = xOf(time + k.pause, perSecond);
    if (k.pause > 0) wait += `M${x.toFixed(1)} ${middle}H${go.toFixed(1)}`;
    const next = at[i + 1];
    if (next === undefined ? !animation.closed : next.k.shot !== k.shot) continue;
    const to = xOf(next?.time ?? animation.seconds, perSecond);
    const d = `M${go.toFixed(1)} ${middle}H${to.toFixed(1)}`;
    if (k.ease === "hold") held += d;
    else line += d;
  }
  return (
    <svg aria-hidden="true" className="pointer-events-none absolute inset-0 size-full overflow-visible">
      <path d={line} className="stroke-text-faint/60" />
      <path d={held} className="stroke-text-faint/60" strokeDasharray="2 4" />
      <path d={wait} className="stroke-text-faint/50" strokeWidth={6} />
    </svg>
  );
}
