import { useEngineSession, useFileActions } from "../../engine/index.ts";
import type { FileActionName } from "./layout.ts";
import type { MenuRun } from "./model.ts";

/**
 * What a menu item, a toolbar button or a tool does when selected: file actions run the workbench's own
 * (pickers, downloads, the host bridge), a drawing item switches the active drawing, and everything else
 * is an engine command (`cmd.start` for interactive ones, the JSON form otherwise; a running command is
 * cancelled first, as at the desktop).
 */
export function useRunAction(): (run: MenuRun) => void {
  const session = useEngineSession();
  const files = useFileActions();
  return (run) => {
    switch (run.type) {
      case "command":
        void session.shortcutCommand(run.id, run.interactive);
        return;
      case "file":
        runFile(run.action, files);
        return;
      case "drawing":
        void session.send("doc.activate", { index: run.index });
        return;
    }
  };
}

function runFile(action: FileActionName, files: ReturnType<typeof useFileActions>): void {
  switch (action) {
    case "new-metric":
      void files.newDrawing(true);
      return;
    case "new-imperial":
      void files.newDrawing(false);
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
