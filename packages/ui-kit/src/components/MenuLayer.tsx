import type { ReactNode } from "react";

/**
 * What an open context or drop-down menu renders in its Radix `Portal`: an invisible catcher under the list.
 *
 * Radix's modal menus keep the page from reacting to the press that closes them by switching pointer events
 * off, and lock its scroll through `react-remove-scroll`, whose scroll lock injects an inline `<style>` element
 * a strict Content-Security-Policy blocks. These menus are built non-modal (`modal={false}`) and put this
 * catcher under the list instead: the press that dismisses the menu lands on it and goes no further. The
 * Portal takes a single child, so the catcher and the menu content share one wrapper with no box of its own.
 */
export function MenuLayer({ children }: { children: ReactNode }) {
  return (
    <div className="bc-menu-layer">
      {/* biome-ignore lint/a11y/noStaticElementInteractions: an invisible catcher, not a control; it only refuses the browser's own menu (R-40) */}
      <div
        className="bc-menu-backdrop"
        data-menu-backdrop=""
        onContextMenu={(event) => event.preventDefault()}
      />
      {children}
    </div>
  );
}
