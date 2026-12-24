import { useEngineSession, useFileActions } from "../../engine/index.ts";
import { type UiState, useUiStore } from "../../state/ui.ts";
import { runCommandOrDialog, useDialogs } from "../dialogs/index.ts";
import { useOnboardingOptional } from "../onboarding/OnboardingProvider.tsx";
import { choosePdf } from "../pdf/open.ts";
import { toggleOnlyDrawing } from "../shell/onlyDrawing.ts";
import type { FileActionName } from "./layout.ts";
import type { MenuRun, PanelsItem } from "./model.ts";

/**
 * What a menu item, a toolbar button or a tool does when selected: file actions run the workbench's own
 * (pickers, downloads, the host bridge), a drawing item switches the active drawing, and everything else
 * is an engine command (`cmd.start` for interactive ones, the JSON form otherwise; a running command is
 * cancelled first, as at the desktop). The commands whose desktop form is a dialog (Options, Units, Layer
 * Properties Manager, Hatch, Insert, …) open that dialog instead; the dialog sends the command's JSON form
 * on OK. Hatch and Gradient honour HPDLGMODE: 0 keeps them on the command line.
 */
export function useRunAction(): (run: MenuRun) => void {
  const session = useEngineSession();
  const files = useFileActions();
  const dialogs = useDialogs();
  const onboarding = useOnboardingOptional();
  const ui = useUiStore();
  return (run) => {
    switch (run.type) {
      case "command":
        runCommandOrDialog(session, dialogs, run.id, run.interactive);
        return;
      case "file":
        if (run.action === "import-pdf") choosePdf(session);
        else runFile(run.action, files);
        return;
      case "dialog":
        dialogs.open({ kind: run.kind });
        return;
      case "guide":
        onboarding?.store.getState().openGettingStarted();
        return;
      case "panels":
        if (run.item === "onlyDrawing") toggleOnlyDrawing(ui);
        else switchPanel(ui.getState(), run.item);
        return;
      case "drawing":
        void session.send("doc.activate", { index: run.index });
        return;
      case "recent":
        void files.openRecent(run.id);
        return;
      case "clearRecent":
        void files.recent.clear();
        return;
    }
  };
}

/** A Panels item that shows a mark takes it away, and the other way round. */
function switchPanel(state: UiState, item: Exclude<PanelsItem, "onlyDrawing">): void {
  if (item === "showAll") {
    state.showAllPanels();
    return;
  }
  // Asking for a panel while only the drawing shows brings the panels back first.
  const hidden = state.onlyDrawing;
  if (hidden) state.setOnlyDrawing(false);
  if (item === "toolsNarrow") {
    state.setToolsNarrow(hidden || !state.regions.tools ? true : !state.toolsNarrow);
    return;
  }
  const inDock = item === "layers" || item === "properties";
  const open = state.regions[item] && (!inDock || state.regions.dock);
  state.setRegion(item, !open);
}

function runFile(
  action: Exclude<FileActionName, "import-pdf">,
  files: ReturnType<typeof useFileActions>,
): void {
  switch (action) {
    case "new":
      void files.newDrawing();
      return;
    case "new-metric":
      void files.newDrawing({ units: "metric" });
      return;
    case "new-imperial":
      void files.newDrawing({ units: "imperial" });
      return;
    case "open":
      void files.open();
      return;
    case "save":
      void files.save();
      return;
    case "save-as":
      files.requestSaveAs();
      return;
  }
}
