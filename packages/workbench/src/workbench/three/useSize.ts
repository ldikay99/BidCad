import { type RefObject, useLayoutEffect, useState } from "react";

export interface Size {
  width: number;
  height: number;
}

/**
 * How large an element is, for controls that need their room: on a laptop, with the command line open or over a
 * timeline there is not enough for all of them at full size. `null` while nothing is laid out yet, or it is out
 * of sight: that is no lack of room.
 */
export function useSize(of: RefObject<HTMLElement | null>): Size | null {
  const [size, setSize] = useState<Size | null>(null);
  useLayoutEffect(() => {
    const el = of.current;
    if (el === null) return;
    const measure = () => {
      const [width, height] = [el.clientWidth, el.clientHeight];
      setSize((was) => {
        if (width === 0 || height === 0) return null;
        return was?.width === width && was.height === height ? was : { width, height };
      });
    };
    measure();
    const sizes = new ResizeObserver(measure);
    sizes.observe(el);
    return () => sizes.disconnect();
  }, [of]);
  return size;
}
