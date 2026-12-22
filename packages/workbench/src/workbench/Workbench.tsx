import {
  BottomBar,
  BottomBarItem,
  type ShellLayout,
  Splitter,
  shellLayoutFor,
  useBreakpoint,
} from "@bidcad/ui-kit";
import { useEffect, useRef, useState } from "react";
import { CloseDrawingDialog, FileInput, Notices, RecoveryBanner, SaveAsDialog } from "../engine/index.ts";
import { useI18n } from "../i18n/index.ts";
import { useCanvasThemeSync } from "../state/canvasTheme.ts";
import { LAYOUT_LIMITS, useUi } from "../state/ui.ts";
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
import { Header } from "./shell/Header.tsx";
import type { ShellPanel } from "./shell/panels.ts";
import { RightDock } from "./shell/RightDock.tsx";
import { ShellPanels } from "./shell/ShellPanels.tsx";
import { useDesktopWidth } from "./shell/useDesktopWidth.ts";
import { useKeyboardInset } from "./shell/useKeyboardInset.ts";
import { useWorkbenchKeys } from "./shortcuts/useWorkbenchKeys.ts";
import { CornerStatus } from "./statusbar/CornerStatus.tsx";
import { DraftingAids, StatusBar } from "./statusbar/StatusBar.tsx";
import { DocumentTitle } from "./tabs/DocumentTitle.tsx";
import { FileTabs } from "./tabs/FileTabs.tsx";
import { StartPage } from "./tabs/StartPage.tsx";
import { ThreeLayer } from "./three/ThreeLayer.tsx";
import { QuickAccess } from "./toolbars/QuickAccess.tsx";
import { ToolRail } from "./toolbars/ToolRail.tsx";
import { ToolSets } from "./toolbars/ToolSets.tsx";
import { DrawingUnitsProvider } from "./units/DrawingUnits.tsx";

/**
 * The workbench layout: menu bar, quick-access toolbar, file tabs, tool sets, canvas with the docked
 * command line, right dock and status bar, connected to this workbench's engine. Keys pressed anywhere
 * inside follow the focus model of `useWorkbenchKeys` (typing goes to the command line).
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
  const bp = useBreakpoint();
  const designed = shellLayoutFor(bp);
  // A 1280 px laptop keeps the tool sets dock and the nine status toggles (see useDesktopWidth.ts); the icon
  // rail and "Drafting aids" start below it.
  const desktop = useDesktopWidth() && bp.width === "l";
  const layout: ShellLayout = desktop ? { ...designed, tools: "dock", statusBar: "full" } : designed;
  const toolSetsWidth = useUi((state) => state.toolSetsWidth);
  const dockWidth = useUi((state) => state.dockWidth);
  const setLayout = useUi((state) => state.setLayout);
  const [panel, setPanel] = useState<ShellPanel>(null);

  // A drawer left open while the viewport grows past its breakpoint would reopen when it shrinks again.
  // biome-ignore lint/correctness/useExhaustiveDependencies: closes whenever the arrangement of the panels changes.
  useEffect(() => setPanel(null), [layout.menu, layout.tools, layout.palettes]);

  const rows = ["auto", "auto"];
  if (layout.quickAccess === "row") rows.push("auto");
  if (layout.fileTabs === "strip") rows.push("auto");
  rows.push("minmax(0,1fr)", "auto");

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
      <Header layout={layout} width={bp.width} panel={panel} onOpen={setPanel} />
      {/* Always one grid row; empty unless a previous page left unsaved work. */}
      <div className="min-w-0">
        <RecoveryBanner />
      </div>
      {layout.quickAccess === "row" ? <QuickAccess /> : null}
      {layout.fileTabs === "strip" ? <FileTabs /> : null}
      <div className="flex min-h-0 min-w-0">
        {layout.tools === "dock" ? (
          <>
            <div style={{ width: toolSetsWidth }} className="flex min-h-0 shrink-0 flex-col">
              <ErrorBoundary>
                <ToolSets />
              </ErrorBoundary>
            </div>
            {layout.splitters ? (
              <Splitter
                orientation="vertical"
                label={t("Resize tool sets")}
                value={toolSetsWidth}
                min={LAYOUT_LIMITS.toolSetsWidth.min}
                max={LAYOUT_LIMITS.toolSetsWidth.max}
                onValueChange={(value) => setLayout("toolSetsWidth", value)}
              />
            ) : null}
          </>
        ) : null}
        {layout.tools === "rail" ? (
          <ErrorBoundary>
            <ToolRail />
          </ErrorBoundary>
        ) : null}
        <div className="flex min-h-0 min-w-0 flex-1 flex-col">
          <BlockDropTarget className="relative min-h-0 min-w-0 flex-1">
            <ErrorBoundary>
              <CanvasHost />
            </ErrorBoundary>
            <ErrorBoundary>
              <StartPage />
            </ErrorBoundary>
            <ErrorBoundary>
              <QuickProperties />
            </ErrorBoundary>
            <ThreeLayer />
            <Notices />
            <FileInput />
            {bottomBar ? <CornerStatus /> : null}
          </BlockDropTarget>
          {/* Docked below the drawing, never over it; the wrapper only marks it for the shortcut menu. */}
          <div data-bc-context="commandLine" className="min-w-0 shrink-0">
            <ErrorBoundary>
              <CommandLine compact={layout.commandLine === "docked-row"} />
            </ErrorBoundary>
          </div>
        </div>
        {layout.palettes === "dock" ? (
          <>
            {layout.splitters ? (
              <Splitter
                orientation="vertical"
                invert
                label={t("Resize palettes")}
                value={dockWidth}
                min={LAYOUT_LIMITS.dockWidth.min}
                max={LAYOUT_LIMITS.dockWidth.max}
                onValueChange={(value) => setLayout("dockWidth", value)}
              />
            ) : null}
            <div style={{ width: dockWidth }} className="flex max-w-[40%] min-h-0 shrink-0 flex-col">
              <ErrorBoundary>
                <RightDock />
              </ErrorBoundary>
            </div>
          </>
        ) : null}
      </div>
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
      <ShellPanels layout={layout} width={bp.width} panel={panel} onClose={() => setPanel(null)} />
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
