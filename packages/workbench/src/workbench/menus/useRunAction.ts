import { useEngineSession, useFileActions } from "../../engine/index.ts";
import { readVar } from "../dialogs/common/vars.ts";
import { dialogFor, useDialogs } from "../dialogs/index.ts";
import type { FileActionName } from "./layout.ts";
import type { MenuRun } from "./model.ts";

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
  return (run) => {
    switch (run.type) {
      case "command": {
        const dialog = dialogFor(run.id);
        if (dialog === undefined) {
          void session.shortcutCommand(run.id, run.interactive);
        } else if (dialog.kind === "hatch") {
          void readVar(session, "HPDLGMODE").then((mode) => {
            if (mode === 0 || mode === false) void session.shortcutCommand(run.id, run.interactive);
            else dialogs.open(dialog);
          });
        } else {
          dialogs.open(dialog);
        }
        return;
      }
      case "file":
        runFile(run.action, files);
        return;
      case "dialog":
        dialogs.open({ kind: run.kind });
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
