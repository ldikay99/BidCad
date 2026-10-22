import { Splitter } from "@bidcad/ui-kit";
import { ErrorBoundary } from "../app/ErrorBoundary.tsx";
import { useI18n } from "../i18n/index.ts";
import { LAYOUT_LIMITS, useUi } from "../state/ui.ts";
import { WorkbenchMenuBar } from "./menus/MenuBar.tsx";
import { LanguageSwitch, ThemeToggle } from "./shell/AppearanceControls.tsx";
import { CanvasRegion } from "./shell/CanvasRegion.tsx";
import { CommandLineRegion } from "./shell/CommandLineRegion.tsx";
import { RightDock } from "./shell/RightDock.tsx";
import { Wordmark } from "./shell/Wordmark.tsx";
import { StatusBar } from "./statusbar/StatusBar.tsx";
import { FileTabs } from "./tabs/FileTabs.tsx";
import { QuickAccess } from "./toolbars/QuickAccess.tsx";
import { ToolSets } from "./toolbars/ToolSets.tsx";

/**
 * The workbench layout: menu bar, quick-access toolbar, file tabs, tool sets, canvas with the floating
 * command line, right dock and status bar. It is a static shell: no engine is connected yet.
 */
export function Workbench() {
  const { t } = useI18n();
  const toolSetsWidth = useUi((state) => state.toolSetsWidth);
  const dockWidth = useUi((state) => state.dockWidth);
  const setLayout = useUi((state) => state.setLayout);
  return (
    <div className="grid h-dvh grid-rows-[auto_auto_auto_minmax(0,1fr)_auto] overflow-hidden bg-chrome text-text">
      <header className="flex h-8 items-center gap-2 border-b border-panel-border bg-chrome-alt px-2">
        <Wordmark />
        <WorkbenchMenuBar />
        <div className="ms-auto flex items-center gap-1">
          <LanguageSwitch />
          <ThemeToggle />
        </div>
      </header>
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
        <main className="relative min-w-0 flex-1">
          <ErrorBoundary>
            <CanvasRegion />
          </ErrorBoundary>
          <ErrorBoundary>
            <CommandLineRegion />
          </ErrorBoundary>
        </main>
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
    </div>
  );
}
