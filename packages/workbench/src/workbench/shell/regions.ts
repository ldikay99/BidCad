import { useEffect, useRef } from "react";
import { type RegionKey, useUi } from "../../state/ui.ts";

/* A region that closes and comes back (REGLAS R-53). Whatever closes it leaves a button at its place that
 * opens it again, and the keyboard goes from one to the other: `useRegion` closes and reopens, and the two
 * buttons take the focus with `useFocusTarget`, under the ids `open:<region>` and `close:<region>`. */

/** Whether a region is open, and closing and opening it with the keyboard following. */
export function useRegion(key: RegionKey) {
  const open = useUi((state) => state.regions[key]);
  const setRegion = useUi((state) => state.setRegion);
  const requestFocus = useUi((state) => state.requestFocus);
  return {
    open,
    close: () => {
      setRegion(key, false);
      requestFocus(`open:${key}`);
    },
    reopen: () => {
      setRegion(key, true);
      requestFocus(`close:${key}`);
    },
  };
}

/** A ref for the control that takes the focus when one of `ids` is asked for. */
export function useFocusTarget<T extends HTMLElement = HTMLButtonElement>(...ids: readonly string[]) {
  const ref = useRef<T>(null);
  const wanted = useUi((state) => state.focusTarget !== null && ids.includes(state.focusTarget));
  const requestFocus = useUi((state) => state.requestFocus);
  useEffect(() => {
    if (!wanted || ref.current === null) return;
    ref.current.focus({ preventScroll: true });
    requestFocus(null);
  }, [wanted, requestFocus]);
  return ref;
}
