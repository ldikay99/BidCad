import type { ExportPhase } from "@bidcad/engine-client";
import { useI18n } from "../../../i18n/index.ts";
import type { ExportJob } from "./jobs.ts";

/** The progress of the export running in the export worker: what it is doing and a bar (Export and Plot dialogs). */
export function ExportProgress({ running }: { running: ExportJob }) {
  const { t } = useI18n();
  const phaseLabel: Record<ExportPhase, string> = {
    snapshot: t("Taking a copy of the drawing…"),
    starting: t("Starting the exporter…"),
    reading: t("Reading the drawing…"),
    rendering: t("Making the file…"),
    done: running.printing === true ? t("Opening the print dialog…") : t("Downloading…"),
  };
  const fraction = Math.round(Math.max(0, Math.min(1, running.fraction)) * 100);
  return (
    <div className="flex flex-col gap-1 border-t border-panel-border px-5 py-2" role="status">
      <span className="truncate text-ui">
        {running.printing === true
          ? t("Preparing {name} for printing", { name: running.name })
          : t("Exporting {name}", { name: running.name })}{" "}
        — {phaseLabel[running.phase]}
      </span>
      <div
        role="progressbar"
        aria-label={t("Export progress")}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={fraction}
        className="h-1.5 w-full overflow-hidden rounded-bc bg-chrome-alt"
      >
        <div className="h-full bg-accent transition-[width]" style={{ width: `${fraction}%` }} />
      </div>
    </div>
  );
}
