import { BottomBar, BottomBarItem } from "@bidcad/ui-kit";
import { type RefObject, useEffect, useLayoutEffect, useRef, useState } from "react";
import { CloseDrawingDialog, FileInput, Notices, RecoveryBanner, SaveAsDialog } from "../engine/index.ts";
import { useI18n } from "../i18n/index.ts";
import { useCanvasThemeSync } from "../state/canvasTheme.ts";
import { useUi } from "../state/ui.ts";
import { CanvasHost } from "./canvas/CanvasHost.tsx";
import { CommandLine } from "./cmdline/CommandLine.tsx";
import { ContextMenus } from "./contextmenu/ContextMenus.tsx";
import { DialogHost, DialogsProvider } from "./dialogs/index.ts";
import { ErrorBoundary } from "./ErrorBoundary.tsx";
import { GettingStartedHost } from "./onboarding/GettingStartedHost.tsx";
import { OnboardingProvider } from "./onboarding/OnboardingProvider.tsx";
import { TourHost } from "./onboarding/TourHost.tsx";
import { BlockDropTarget } from "./palettes/BlockDropTarget.tsx";
import { QuickProperties } from "./quickprops/QuickProperties.tsx";
import { DockRegion } from "./shell/DockRegion.tsx";
import { Header } from "./shell/Header.tsx";
import { OnlyDrawingButton } from "./shell/OnlyDrawingButton.tsx";
import type { ShellPanel } from "./shell/panels.ts";
import { ShellPanels } from "./shell/ShellPanels.tsx";
import { useKeyboardInset } from "./shell/useKeyboardInset.ts";
import { useShellLayout } from "./shell/useShellLayout.ts";
import { useWorkbenchKeys } from "./shortcuts/useWorkbenchKeys.ts";
import { CornerStatus } from "./statusbar/CornerStatus.tsx";
import { DraftingAids, StatusBar } from "./statusbar/StatusBar.tsx";
import { DocumentTitle } from "./tabs/DocumentTitle.tsx";
import { FileTabs } from "./tabs/FileTabs.tsx";
import { StartPage } from "./tabs/StartPage.tsx";
import { ThreeLayer } from "./three/ThreeLayer.tsx";
import { useTimelineShown } from "./three/timeline/region.ts";
import { TimelineDock } from "./three/timeline/TimelineDock.tsx";
import { QuickAccess } from "./toolbars/QuickAccess.tsx";
import { ToolsRegion } from "./toolbars/ToolsRegion.tsx";
import { DrawingUnitsProvider } from "./units/DrawingUnits.tsx";

/**
 * The workbench layout: menu bar, quick-access toolbar, file tabs, tool sets, canvas with the docked
 * command line, right dock and status bar, connected to this workbench's engine. Keys pressed anywhere
 * inside follow the focus model of `useWorkbenchKeys` (typing goes to the command line). The tools, the
 * dock and the command line's history close and come back, and "Only the drawing" puts everything else out
 * of sight, keeping it as it is.
 *
 * The arrangement follows the viewport (`shellLayoutFor`, docs/design/responsive.md): the same components
 * are docks on large screens, an icon rail with flyouts, drawers, a bottom bar or a header dropdown on
 * smaller ones. The root column is `minmax(0, 1fr)` and every row has `min-w-0`, so nothing inside can
 * widen the page.
 */
export function Workbench() {
  return (
    <DialogsProvider>
      <DrawingUnitsProvider>
        <OnboardingProvider>
          <WorkbenchLayout />
        </OnboardingProvider>
      </DrawingUnitsProvider>
    </DialogsProvider>
  );
}

function WorkbenchLayout() {
  const { t } = useI18n();
  const handleKeyDown = useWorkbenchKeys();
  const rootRef = useRef<HTMLDivElement>(null);
  useCanvasThemeSync(rootRef);
  useKeyboardInset(rootRef);
  const { layout, width } = useShellLayout();
  const only = useUi((state) => state.onlyDrawing);
  const timeline = useTimelineShown();
  const [panel, setPanel] = useState<ShellPanel>(null);

  // A drawer left open while the viewport grows past its breakpoint would reopen when it shrinks again.
  // biome-ignore lint/correctness/useExhaustiveDependencies: closes whenever the arrangement of the panels changes.
  useEffect(() => setPanel(null), [layout.menu, layout.tools, layout.palettes, only]);
  useFocusOnlyDrawing(rootRef, only);

  // What "Only the drawing" puts out of sight takes no row.
  const rows = only ? ["auto"] : ["auto", "auto"];
  if (!only && layout.quickAccess === "row") rows.push("auto");
  if (!only && layout.fileTabs === "strip") rows.push("auto");
  rows.push("minmax(0,1fr)");
  if (!only) rows.push("auto");
  const chrome = only ? "hidden" : "contents";

  const bottomBar = layout.statusBar === "bottom-bar";
  const root = (
    // biome-ignore lint/a11y/noStaticElementInteractions: the keyboard model of the whole workbench (typing goes to the command line) listens here; every control keeps its own role.
    <div
      ref={rootRef}
      className="grid size-full min-w-0 grid-cols-[minmax(0,1fr)] overflow-hidden bg-chrome pt-(--bc-safe-top) pr-(--bc-safe-right) pb-(--bc-keyboard-inset) pl-(--bc-safe-left) text-text"
      style={{ gridTemplateRows: rows.join(" ") }}
      onKeyDown={handleKeyDown}
    >
      <DocumentTitle />
      <div className={chrome}>
        <Header layout={layout} width={width} panel={panel} onOpen={setPanel} />
      </div>
      {/* Always one grid row; empty unless a previous page left unsaved work. */}
      <div className="min-w-0">
        <RecoveryBanner />
      </div>
      <div className={chrome}>
        {layout.quickAccess === "row" ? <QuickAccess /> : null}
        {layout.fileTabs === "strip" ? <FileTabs /> : null}
      </div>
      <div className="flex min-h-0 min-w-0">
        <div className={chrome}>
          {layout.tools === "dock" || layout.tools === "rail" ? (
            <ToolsRegion docked={layout.tools === "dock"} splitter={layout.splitters} />
          ) : null}
        </div>
        <div className="relative flex min-h-0 min-w-0 flex-1 flex-col">
          <BlockDropTarget className="relative min-h-0 min-w-0 flex-1">
            <ErrorBoundary>
              <CanvasHost />
            </ErrorBoundary>
            <ErrorBoundary>
              <StartPage />
            </ErrorBoundary>
            {only ? null : (
              <ErrorBoundary>
                <QuickProperties />
              </ErrorBoundary>
            )}
            <ThreeLayer />
            <Notices />
            <FileInput />
            {bottomBar && !only ? <CornerStatus /> : null}
            {only ? (
              <div className="absolute end-2 bottom-10 z-(--bc-z-dock)">
                <OnlyDrawingButton floating />
              </div>
            ) : null}
          </BlockDropTarget>
          <div className={chrome}>
            <TimelineDock />
          </div>
          {/*
           * Docked below the drawing; the wrapper only marks it for the shortcut menu. With only the drawing
           * it lies over its lower edge, so that the drawing does not move when a command starts.
           */}
          <div
            data-bc-context="commandLine"
            // Only what shows of it takes the pointer: the rest of that edge is the drawing's.
            className={
              only ? "pointer-events-none absolute inset-x-0 bottom-0 z-(--bc-z-dock)" : "min-w-0 shrink-0"
            }
          >
            <ErrorBoundary>
              <CommandLine compact={layout.commandLine === "docked-row" || timeline} floating={only} />
            </ErrorBoundary>
          </div>
        </div>
        <div className={chrome}>
          {layout.palettes === "dock" ? <DockRegion splitter={layout.splitters} /> : null}
        </div>
      </div>
      <div className={chrome}>
        {bottomBar ? (
          <BottomBar label={t("Workspace")}>
            <BottomBarItem
              icon="tool-palettes"
              label={t("Tools")}
              active={panel === "tools"}
              onClick={() => setPanel("tools")}
            />
            <BottomBarItem
              icon="layers-panel"
              label={t("Layers")}
              active={panel === "layers"}
              onClick={() => setPanel("layers")}
            />
            <BottomBarItem
              icon="properties"
              label={t("Properties")}
              active={panel === "properties"}
              onClick={() => setPanel("properties")}
            />
            <DraftingAids trigger={<BottomBarItem icon="drafting-aids" label={t("Drafting aids")} />} />
          </BottomBar>
        ) : (
          <StatusBar
            mode={layout.statusBar === "full" ? "full" : layout.statusBar === "compact" ? "compact" : "aids"}
          />
        )}
      </div>
      <ShellPanels layout={layout} width={width} panel={panel} onClose={() => setPanel(null)} />
      <SaveAsDialog />
      <CloseDrawingDialog />
      <DialogHost />
      <GettingStartedHost />
      <TourHost />
    </div>
  );
  // A secondary click anywhere in the workbench opens the shortcut menu of the place it was made in.
  return <ContextMenus>{root}</ContextMenus>;
}

/**
 * The keyboard follows "Only the drawing": what had it and went out of sight gives it to the button that
 * brings the panels back, and from that button back to the one in the status bar.
 */
function useFocusOnlyDrawing(root: RefObject<HTMLDivElement | null>, only: boolean): void {
  const was = useRef(only);
  useLayoutEffect(() => {
    if (was.current === only) return;
    was.current = only;
    const rescue = () => {
      const active = document.activeElement;
      if (active !== null && active !== document.body && active.getClientRects().length > 0) return;
      const button = root.current?.querySelector<HTMLElement>(`[data-bc-only="${only ? "exit" : "enter"}"]`);
      (button ?? root.current?.querySelector<HTMLElement>("#bc-canvas"))?.focus({ preventScroll: true });
    };
    rescue();
    // A menu that switched it gives its focus back to a menu bar that may be gone by then.
    let timer: ReturnType<typeof setTimeout> | undefined;
    const frame = requestAnimationFrame(() => {
      timer = setTimeout(rescue);
    });
    return () => {
      cancelAnimationFrame(frame);
      clearTimeout(timer);
    };
  }, [only, root]);
}
