import { useRef } from "react";

/**
 * Esc that a suggestion list is using (an open `Combobox`) closes that list only: the surface around it stays.
 * Radix listens for Esc on the document before any React handler runs, so the surface has to ask the
 * list; pass this as `onEscapeKeyDown` of the Radix content.
 */
export function keepEscapeForOpenList(event: KeyboardEvent): void {
  const target = event.target;
  if (target instanceof Element && target.closest('[data-bc-combobox][aria-expanded="true"]') !== null) {
    event.preventDefault();
  }
}

/**
 * A press on a suggestion list is not "outside" the surface around the field: the list is portaled out of
 * it, so Radix would otherwise dismiss the surface when an option is clicked. Pass as `onInteractOutside`.
 */
export function keepPressOnList(event: Event): void {
  const target = event.target;
  if (target instanceof Element && target.closest(".bc-listbox") !== null) event.preventDefault();
}

/**
 * Focus hand-off for modal surfaces that are opened from menus and commands rather than from a Radix
 * Trigger: remember who had focus when the surface opened and give focus back to it on close (when it is
 * still on the page). Spread the result on a Radix `Dialog.Content`.
 */
export function useOpenerFocus() {
  const opener = useRef<HTMLElement | null>(null);
  return {
    onEscapeKeyDown: keepEscapeForOpenList,
    onInteractOutside: keepPressOnList,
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
