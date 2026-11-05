import { useEffect } from "react";
import { useEngineSession } from "../../../engine/index.ts";
import { useDialogs } from "../DialogsProvider.tsx";
import { dialogFor } from "../model.ts";

/**
 * EXPORT, EXPORTPDF, PLOT (PRINT) and PREVIEW typed alone at `Command:` open the Export dialog, as their
 * menu items and tools do: the files are then made in the export worker and the editing engine stays free.
 * Anything typed after the name on the same line (`export pdf plan.pdf`) still goes to the engine's own
 * prompts, and scripts and automation keep the commands' JSON forms.
 */
export function useExportTypedCommands(): void {
  const session = useEngineSession();
  const dialogs = useDialogs();
  useEffect(() => {
    session.setTypedCommandHandler((id) => {
      const request = dialogFor(id);
      if (request?.kind !== "export") return false;
      dialogs.open(request);
      return true;
    });
    return () => session.setTypedCommandHandler(null);
  }, [session, dialogs]);
}
