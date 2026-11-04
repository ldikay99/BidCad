import { useRef } from "react";

/**
 * Focus hand-off for modal surfaces that are opened from menus and commands rather than from a Radix
 * Trigger: remember who had focus when the surface opened and give focus back to it on close (when it is
 * still on the page). Spread the result on a Radix `Dialog.Content`.
 */
export function useOpenerFocus() {
  const opener = useRef<HTMLElement | null>(null);
  return {
    onOpenAutoFocus: () => {
      opener.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    },
    onCloseAutoFocus: (event: Event) => {
      const target = opener.current;
      opener.current = null;
      if (target?.isConnected) {
        event.preventDefault();
        target.focus();
      }
    },
  };
}
