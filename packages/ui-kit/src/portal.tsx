import { createContext, useContext } from "react";

/**
 * The element menus, dialogs and tooltips render into. An embedding host supplies one that carries the
 * `.bidcad-root` scope and the theme attribute, so overlays stay styled without touching the page.
 * Without a provider overlays use `document.body`, as Radix does by default.
 */
const PortalContainerContext = createContext<HTMLElement | null>(null);

export const PortalContainerProvider = PortalContainerContext.Provider;

/** The overlay container, or `null` for the default (`document.body`). */
export function usePortalContainer(): HTMLElement | null {
  return useContext(PortalContainerContext);
}
