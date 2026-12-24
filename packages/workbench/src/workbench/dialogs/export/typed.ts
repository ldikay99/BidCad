import { useEffect } from "react";
import { useEngineSession } from "../../../engine/index.ts";
import { choosePdf } from "../../pdf/open.ts";
import { panelFor } from "../../three/panels.ts";
import { useDialogs } from "../DialogsProvider.tsx";
import { dialogFor } from "../model.ts";

/** The dialogs whose commands open them when typed alone at `Command:`: files are made in the export worker; the managers have no prompts of their own. */
const TYPED_KINDS: ReadonlySet<string> = new Set([
  "export",
  "plot",
  "pageSetup",
  "plotStyles",
  "parameters",
  "constraints",
  "quickCalc",
  "xrefs",
  "views",
  "viewports",
  "export3d",
  "import3d",
  "schedules",
  "levels",
  "sceneSettings",
]);

/**
 * EXPORT, EXPORTPDF, PLOT (PRINT) and PREVIEW typed alone at `Command:` open the Export or Plot dialog, and
 * PAGESETUP, STYLESMANAGER and PLOTSTYLE the page setup and plot style managers, and PARAMETERS, CONSTRAINTSETTINGS,
 * CAL (QuickCalc), XREF, XATTACH, VIEW and VPORTS their dialogs, as their menu items and
 * tools do: the files are then made in the export worker and the editing engine stays free.
 * Anything typed after the name on the same line (`export pdf plan.pdf`) still goes to the engine's own
 * prompts, and scripts and automation keep the commands' JSON forms.
 */
export function useExportTypedCommands(): void {
  const session = useEngineSession();
  const dialogs = useDialogs();
  useEffect(() => {
    session.setTypedCommandHandler((id) => {
      // PDF.IMPORT alone at `Command:`: the sheets are chosen in their window.
      if (id === "pdf.import") {
        choosePdf(session);
        return true;
      }
      // Pictures are made by the Render palette (the engine refuses them in the browser), 3D from Plan
      // shows what it found before it builds, and the storeys are worked on in their palette.
      const panel = panelFor(id);
      if (panel === "render" || panel === "fromPlan" || panel === "storeys") {
        session.three.setState({ panel });
        return true;
      }
      const request = dialogFor(id);
      if (request === undefined || !TYPED_KINDS.has(request.kind)) return false;
      dialogs.open(request);
      return true;
    });
    return () => session.setTypedCommandHandler(null);
  }, [session, dialogs]);
}
