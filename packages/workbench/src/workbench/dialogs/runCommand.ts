import type { EngineSession } from "../../engine/index.ts";
import { readVar } from "./common/vars.ts";
import type { DialogsApi } from "./DialogsProvider.tsx";
import { dialogFor } from "./model.ts";

/**
 * Starts a command the way a person asking for it by name expects: the commands whose desktop form is a
 * dialog (Options, Units, Layer Properties Manager, Command Reference, …) open that dialog, whose OK sends
 * the command's JSON form; everything else is an engine command (`cmd.start` for interactive ones, the
 * JSON form otherwise; a running command is cancelled first). Hatch and Gradient honour HPDLGMODE: 0 keeps
 * them on the command line. Menus, tools, shortcuts and the Command Reference all start commands here.
 */
export function runCommandOrDialog(
  session: EngineSession,
  dialogs: DialogsApi,
  id: string,
  interactive: boolean,
): void {
  const dialog = dialogFor(id);
  if (dialog === undefined) {
    void session.shortcutCommand(id, interactive);
  } else if (dialog.kind === "hatch") {
    void readVar(session, "HPDLGMODE").then((mode) => {
      if (mode === 0 || mode === false) void session.shortcutCommand(id, interactive);
      else dialogs.open(dialog);
    });
  } else {
    dialogs.open(dialog);
  }
}
