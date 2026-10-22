import { createRoot } from "react-dom/client";
import { BidCadWorkbench, type BidCadWorkbenchProps } from "./BidCadWorkbench.tsx";
import type { WorkbenchLocale, WorkbenchTheme } from "./scope/BidCadScope.tsx";

export type MountOptions = BidCadWorkbenchProps;

export interface MountedBidCad {
  /** Removes the workbench and everything it added to the page. */
  unmount(): void;
  setTheme(theme: WorkbenchTheme): void;
  setLocale(locale: WorkbenchLocale): void;
}

/**
 * Framework-agnostic entry point: mounts the workbench into `element` with its own React root, so a host
 * that is not React (or runs another React tree) can embed it.
 */
export function mountBidCad(element: HTMLElement, options: MountOptions = {}): MountedBidCad {
  const root = createRoot(element);
  let current: MountOptions = { ...options };
  let mounted = true;

  const render = () => {
    if (mounted) root.render(<BidCadWorkbench {...current} />);
  };
  render();

  return {
    unmount() {
      if (!mounted) return;
      mounted = false;
      root.unmount();
    },
    setTheme(theme) {
      current = { ...current, theme };
      render();
    },
    setLocale(locale) {
      current = { ...current, locale };
      render();
    },
  };
}
