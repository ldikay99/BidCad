import { useEffect, useEffectEvent, useRef } from "react";
import type { TimelineControl } from "./control.ts";
import { xOf } from "./scale.ts";

/**
 * The line of the present moment over all rows. It moves with the camera at every frame, so it is placed by
 * hand, without rendering.
 */
export function Playhead({
  control,
  perSecond,
  onMove,
}: {
  control: TimelineControl;
  perSecond: number;
  /** Where it went, CSS pixels of the content; to keep it in sight. */
  onMove: (x: number) => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const tell = useEffectEvent(onMove);
  useEffect(() => {
    const place = (time: number) => {
      const x = xOf(time, perSecond);
      if (ref.current) ref.current.style.transform = `translateX(${x}px)`;
      return x;
    };
    place(control.store.getState().time);
    return control.store.subscribe((s, was) => {
      if (s.time !== was.time) tell(place(s.time));
    });
  }, [control, perSecond]);
  return (
    <div
      ref={ref}
      aria-hidden="true"
      data-testid="playhead"
      className="pointer-events-none absolute inset-y-0 left-0 z-3 w-0"
    >
      <span className="absolute inset-y-0 -left-px w-0.5 bg-text" />
      <svg aria-hidden="true" width="13" height="14" className="absolute top-0 -left-[6.5px] fill-text">
        <path d="M1 0h11v8l-5.5 6L1 8z" />
      </svg>
    </div>
  );
}
