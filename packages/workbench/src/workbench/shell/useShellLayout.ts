import { type ShellLayout, shellLayoutFor, useBreakpoint, type WidthClass } from "@bidcad/ui-kit";
import { useDesktopWidth } from "./useDesktopWidth.ts";

/**
 * The arrangement of the workbench for this viewport: the designed one (`shellLayoutFor`), with the tool
 * sets dock and all the status toggles kept on a 1280 px laptop (see `useDesktopWidth.ts`; the icon rail
 * and "Drafting aids" start below it).
 */
export function useShellLayout(): { layout: ShellLayout; width: WidthClass } {
  const bp = useBreakpoint();
  const designed = shellLayoutFor(bp);
  const desktop = useDesktopWidth() && bp.width === "l";
  const layout: ShellLayout = desktop ? { ...designed, tools: "dock", statusBar: "full" } : designed;
  return { layout, width: bp.width };
}
