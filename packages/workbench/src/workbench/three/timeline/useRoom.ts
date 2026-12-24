import { type RefObject, useLayoutEffect, useState } from "react";

/**
 * How high the 3D view is, for controls that need their room: on a laptop, with the command line open or over
 * a timeline there is not enough for all of them at full size.
 */
export function useRoom(view: RefObject<HTMLElement | null>): number {
  const [height, setHeight] = useState(Number.POSITIVE_INFINITY);
  useLayoutEffect(() => {
    const el = view.current;
    if (el === null) return;
    // Nothing is laid out yet, or the view is out of sight: that is no lack of room.
    const measure = () => setHeight(el.clientHeight || Number.POSITIVE_INFINITY);
    measure();
    const sizes = new ResizeObserver(measure);
    sizes.observe(el);
    return () => sizes.disconnect();
  }, [view]);
  return height;
}
