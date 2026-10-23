import { Splitter } from "@bidcad/ui-kit";
import { useRef } from "react";
import { CloseDrawingDialog, FileInput, Notices, RecoveryBanner, SaveAsDialog } from "../engine/index.ts";
import { useI18n } from "../i18n/index.ts";
import { useCanvasThemeSync } from "../state/canvasTheme.ts";
import { LAYOUT_LIMITS, useUi } from "../state/ui.ts";
import { CanvasHost } from "./canvas/CanvasHost.tsx";
import { CommandLine } from "./cmdline/CommandLine.tsx";
import { ContextMenus } from "./contextmenu/ContextMenus.tsx";
import { DialogHost, DialogsProvider } from "./dialogs/index.ts";
import { ErrorBoundary } from "./ErrorBoundary.tsx";
import { WorkbenchMenuBar } from "./menus/MenuBar.tsx";
import { BlockDropTarget } from "./palettes/BlockDropTarget.tsx";
import { QuickProperties } from "./quickprops/QuickProperties.tsx";
import { LanguageSwitch, ThemeToggle } from "./shell/AppearanceControls.tsx";
import { RightDock } from "./shell/RightDock.tsx";
import { Wordmark } from "./shell/Wordmark.tsx";
import { useWorkbenchKeys } from "./shortcuts/useWorkbenchKeys.ts";
import { StatusBar } from "./statusbar/StatusBar.tsx";
import { FileTabs } from "./tabs/FileTabs.tsx";
import { StartPage } from "./tabs/StartPage.tsx";
import { QuickAccess } from "./toolbars/QuickAccess.tsx";
import { ToolSets } from "./toolbars/ToolSets.tsx";
import { DrawingUnitsProvider } from "./units/DrawingUnits.tsx";

/**
 * The workbench layout: menu bar, quick-access toolbar, file tabs, tool sets, canvas with the floating
 * command line, right dock and status bar, connected to this workbench's engine. Keys pressed anywhere
 * inside follow the focus model of `useWorkbenchKeys` (typing goes to the command line).
 */
export function Workbench() {
  return (
    <DialogsProvider>
      <DrawingUnitsProvider>
        <WorkbenchLayout />
      </DrawingUnitsProvider>
    </DialogsProvider>
  );
}

function WorkbenchLayout() {
  const { t } = useI18n();
  const handleKeyDown = useWorkbenchKeys();
  const rootRef = useRef<HTMLDivElement>(null);
  useCanvasThemeSync(rootRef);
  const toolSetsWidth = useUi((state) => state.toolSetsWidth);
  const dockWidth = useUi((state) => state.dockWidth);
  const setLayout = useUi((state) => state.setLayout);
  const root = (
    // biome-ignore lint/a11y/noStaticElementInteractions: the keyboard model of the whole workbench (typing goes to the command line) listens here; every control keeps its own role.
    <div
      ref={rootRef}
      className="grid size-full grid-rows-[auto_auto_auto_auto_minmax(0,1fr)_auto] overflow-hidden bg-chrome text-text"
      onKeyDown={handleKeyDown}
    >
      <header className="flex h-8 items-center gap-2 border-b border-panel-border bg-chrome-alt px-2">
        <Wordmark />
        <WorkbenchMenuBar />
        <div className="ms-auto flex items-center gap-1">
          <LanguageSwitch />
          <ThemeToggle />
        </div>
      </header>
      {/* Always one grid row; empty unless a previous page left unsaved work. */}
      <div>
        <RecoveryBanner />
      </div>
      <QuickAccess />
      <FileTabs />
      <div className="flex min-h-0">
        <div style={{ width: toolSetsWidth }} className="flex min-h-0 shrink-0 flex-col">
          <ErrorBoundary>
            <ToolSets />
          </ErrorBoundary>
        </div>
        <Splitter
          orientation="vertical"
          label={t("Resize tool sets")}
          value={toolSetsWidth}
          min={LAYOUT_LIMITS.toolSetsWidth.min}
          max={LAYOUT_LIMITS.toolSetsWidth.max}
          onValueChange={(value) => setLayout("toolSetsWidth", value)}
        />
        <BlockDropTarget className="relative min-w-0 flex-1">
          <ErrorBoundary>
            <CanvasHost />
          </ErrorBoundary>
          <ErrorBoundary>
            <StartPage />
          </ErrorBoundary>
          {/* `contents` keeps the command line where it is; the wrapper only marks it for the shortcut menu. */}
          <div data-bc-context="commandLine" className="contents">
            <ErrorBoundary>
              <CommandLine />
            </ErrorBoundary>
          </div>
          <ErrorBoundary>
            <QuickProperties />
          </ErrorBoundary>
          <Notices />
          <FileInput />
        </BlockDropTarget>
        <Splitter
          orientation="vertical"
          invert
          label={t("Resize palettes")}
          value={dockWidth}
          min={LAYOUT_LIMITS.dockWidth.min}
          max={LAYOUT_LIMITS.dockWidth.max}
          onValueChange={(value) => setLayout("dockWidth", value)}
        />
        <div style={{ width: dockWidth }} className="flex min-h-0 shrink-0 flex-col">
          <ErrorBoundary>
            <RightDock />
          </ErrorBoundary>
        </div>
      </div>
      <StatusBar />
      <SaveAsDialog />
      <CloseDrawingDialog />
      <DialogHost />
    </div>
  );
  // A secondary click anywhere in the workbench opens the shortcut menu of the place it was made in.
  return <ContextMenus>{root}</ContextMenus>;
}
