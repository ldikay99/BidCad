import { useEffect, useRef } from "react";
import { useStore } from "zustand";
import { useI18n } from "../../../i18n/index.ts";
import { momentText } from "../tourData.ts";
import type { Animation } from "./animation.ts";
import type { TimelineControl } from "./control.ts";
import { ticks, xOf } from "./scale.ts";

export const RULER = 22;

/**
 * Seconds and images over the rows. Pressing or dragging it moves the playhead (the rows' own handler does
 * that); the band of the part that is repeated has a handle at each end.
 */
export function Ruler({
  animation,
  control,
  perSecond,
  fps,
  from,
  to,
}: {
  animation: Animation;
  control: TimelineControl;
  perSecond: number;
  fps: number;
  /** The moments in sight. */
  from: number;
  to: number;
}) {
  const { t, locale } = useI18n();
  const part = useStore(control.store, (s) => (s.repeat === "part" ? s.part : null));
  const ref = useRef<HTMLDivElement>(null);
  const { seconds } = animation;
  // It moves at every frame while the animation plays: written by hand, without rendering.
  useEffect(() => {
    const write = (time: number) => {
      ref.current?.setAttribute("aria-valuenow", time.toFixed(2));
      ref.current?.setAttribute(
        "aria-valuetext",
        t("{time} of {total}", { time: momentText(time, locale), total: momentText(seconds, locale) }),
      );
    };
    write(control.store.getState().time);
    return control.store.subscribe((s, was) => {
      if (s.time !== was.time) write(s.time);
    });
  }, [control, seconds, t, locale]);
  const list = ticks(from, to, perSecond, fps);
  return (
    <div
      ref={ref}
      role="slider"
      tabIndex={0}
      aria-label={t("Playhead")}
      aria-valuemin={0}
      aria-valuemax={Number(seconds.toFixed(2))}
      aria-valuenow={0}
      data-ruler=""
      className="absolute inset-0 cursor-ew-resize touch-none select-none outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus-ring"
    >
      <svg width="100%" height={RULER} aria-hidden="true" className="absolute inset-0 overflow-visible">
        <path
          d={list
            .map((k) => `M${xOf(k.time, perSecond).toFixed(1)} ${RULER}v${k.label === null ? -4 : -8}`)
            .join("")}
          className="stroke-text-faint/70"
        />
        {list.map((k) =>
          k.label === null ? null : (
            <text
              key={k.time}
              x={xOf(k.time, perSecond) + 4}
              y={12}
              className="fill-text-dim text-[10px] tabular-nums"
            >
              {k.label}
            </text>
          ),
        )}
      </svg>
      {part === null ? null : (
        <div
          data-testid="part"
          className="absolute bottom-0 h-1.5 bg-accent/60"
          style={{ left: xOf(part.from, perSecond), width: Math.max(2, (part.to - part.from) * perSecond) }}
        >
          <span
            data-part="from"
            className="absolute -top-1.5 -left-1 h-3 w-2 cursor-col-resize rounded-sm bg-accent"
          />
          <span
            data-part="to"
            className="absolute -top-1.5 -right-1 h-3 w-2 cursor-col-resize rounded-sm bg-accent"
          />
        </div>
      )}
    </div>
  );
}
