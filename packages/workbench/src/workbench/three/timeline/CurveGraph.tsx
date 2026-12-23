import { cx } from "@bidcad/ui-kit";
import { useStore } from "zustand";
import { useI18n } from "../../../i18n/index.ts";
import type { Animation, Change, Ease } from "./animation.ts";
import type { TimelineControl } from "./control.ts";
import { EaseHandles } from "./EaseHandles.tsx";
import { cameraMark } from "./edit.ts";
import { CHANNELS, channelNames } from "./names.ts";
import { MAX_CHANNELS } from "./prefs.ts";
import { xOf } from "./scale.ts";
import { type Curve, curveAt, curvePath } from "./useCurves.ts";

const COLOURS = ["stroke-warn", "stroke-success", "stroke-danger", "stroke-text-dim"] as const;
const DOTS = ["bg-warn", "bg-success", "bg-danger", "bg-text-dim"] as const;
const ROOM = 14;
/** Narrower than this the two points of a curve cannot be taken. */
const HANDLED = 44;

/** The key whose way to the next one is being shaped: the chosen one, else the one before the playhead. */
export function shapedKey(a: Animation, marks: ReadonlySet<string>, time: number): number | null {
  const goesOn = (key: number) => {
    const next = a.keys.find((k) => k.key === key + 1);
    const now = a.keys.find((k) => k.key === key);
    return now !== undefined && (next === undefined ? a.closed : next.shot === now.shot);
  };
  const chosen = a.keys.find((k) => marks.has(cameraMark(k.key)));
  if (chosen) return goesOn(chosen.key) ? chosen.key : null;
  const before = a.keys.findLast((k) => k.time <= time + 1e-6);
  return before && goesOn(before.key) ? before.key : null;
}

/** What moves over time as the engine tells it, and the curve of time of one stretch to shape by hand. */
export function CurveGraph({
  animation,
  curves,
  channels,
  control,
  perSecond,
  width,
  height,
}: {
  animation: Animation;
  curves: readonly Curve[];
  channels: readonly string[];
  control: TimelineControl;
  perSecond: number;
  width: number;
  height: number;
}) {
  const { t } = useI18n();
  const key = useStore(control.store, (s) => shapedKey(animation, s.marks, s.time));
  const from = animation.keys.find((k) => k.key === key);
  const to = animation.keys.find((k) => k.key === (key ?? 0) + 1);
  const begins = from === undefined ? 0 : xOf(from.time + from.pause, perSecond);
  const ends = xOf(to?.time ?? animation.seconds, perSecond);
  const easing = (e: Ease): Change => ({
    do: "set",
    keys: key === null ? [] : [key],
    ease: e === null || e === "hold" ? e : [...e],
  });
  const draw = (e: Ease, done: boolean | null) => {
    if (done === false) control.preview({ changes: [easing(e)], place: (_, time) => time });
    else if (done === null) void control.settle(false);
    else void control.change([easing(e)]).then(() => control.settle(false));
  };
  return (
    // biome-ignore lint/a11y/useSemanticElements: a drawing with two points in it is no fieldset.
    <svg
      width={width}
      height={height}
      role="group"
      aria-label={t("Curves over time")}
      className="absolute start-0 top-0 block overflow-visible"
    >
      {from === undefined ? null : (
        <rect x={begins} y={0} width={Math.max(0, ends - begins)} height={height} className="fill-accent/8" />
      )}
      {animation.keys.map((k) => (
        <path
          key={k.key}
          d={`M${xOf(k.time, perSecond).toFixed(1)} 0V${height}`}
          className="stroke-panel-border"
        />
      ))}
      <g transform={`translate(${xOf(0, perSecond)} 0)`} fill="none" strokeWidth={1.5}>
        {curves.map((c) => (
          <path
            key={c.channel}
            d={curvePath(c, animation.seconds, perSecond, height, ROOM)}
            className={COLOURS[channels.indexOf(c.channel) % COLOURS.length]}
          />
        ))}
      </g>
      {from !== undefined && ends - begins >= HANDLED ? (
        <EaseHandles
          key={from.key}
          ease={from.ease}
          box={{ x: begins, y: ROOM, width: ends - begins, height: height - 2 * ROOM }}
          onDraw={draw}
        />
      ) : null}
    </svg>
  );
}

/** Which channels are drawn, with the value each has now. */
export function ChannelList({
  curves,
  channels,
  seconds,
  control,
  onChange,
}: {
  curves: readonly Curve[];
  channels: readonly string[];
  seconds: number;
  control: TimelineControl;
  onChange: (channels: readonly string[]) => void;
}) {
  const { t, locale } = useI18n();
  const names = channelNames(t);
  return (
    <ul aria-label={t("Curves")} className="absolute inset-0 overflow-y-auto py-1">
      {CHANNELS.map((c) => {
        const at = channels.indexOf(c);
        const on = at >= 0;
        const { name, digits } = names[c] ?? { name: c, digits: 1 };
        const curve = on ? curves.find((x) => x.channel === c) : undefined;
        return (
          <li key={c}>
            <button
              type="button"
              aria-pressed={on}
              disabled={!on && channels.length >= MAX_CHANNELS}
              onClick={() => onChange(on ? channels.filter((x) => x !== c) : [...channels, c])}
              className={cx(
                "flex h-5 w-full cursor-default items-center gap-1.5 px-2 text-start text-xs text-text-dim pointer-coarse:h-8",
                "hover:bg-control-hover aria-pressed:text-text disabled:opacity-50 disabled:hover:bg-transparent",
              )}
            >
              <span
                className={cx(
                  "size-2 shrink-0 rounded-full border border-text-faint",
                  on && `${DOTS[at % DOTS.length]} border-transparent`,
                )}
              />
              <span className="min-w-0 flex-1 truncate">{name}</span>
              {curve ? (
                <Now curve={curve} seconds={seconds} control={control} digits={digits} locale={locale} />
              ) : null}
            </button>
          </li>
        );
      })}
    </ul>
  );
}

function Now({
  curve,
  seconds,
  control,
  digits,
  locale,
}: {
  curve: Curve;
  seconds: number;
  control: TimelineControl;
  digits: number;
  locale: string;
}) {
  const text = useStore(control.store, (s) => {
    const v = curveAt(curve, s.time, seconds);
    return v === null
      ? ""
      : new Intl.NumberFormat(locale, {
          // Thousands of millimetres need no hundredths.
          maximumFractionDigits: Math.abs(v) < 100 ? digits : 0,
        }).format(v);
  });
  return <span className="tabular-nums">{text}</span>;
}
