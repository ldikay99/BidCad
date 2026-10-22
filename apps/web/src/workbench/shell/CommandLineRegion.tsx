import { useI18n } from "../../i18n/index.ts";

/**
 * Static, visual-only floating command line. The command line work (prompt state machine, history,
 * autocomplete) replaces this with `workbench/cmdline/CommandLine`.
 */
export function CommandLineRegion() {
  const { t } = useI18n();
  return (
    <div className="absolute inset-x-3 bottom-3 z-(--bc-z-dock) overflow-hidden rounded-bc border border-cmd-border bg-cmd-bg font-mono text-cmd-text shadow-lg">
      <div
        role="log"
        aria-label={t("Command history")}
        className="max-h-20 min-h-8 overflow-auto px-3 py-1 text-text-dim"
      >
        <p>{t("Engine not loaded. Commands are unavailable until it starts.")}</p>
      </div>
      <div className="flex items-center gap-2 border-t border-cmd-border px-3 py-1">
        <span className="text-cmd-prompt">{t("Command:")}</span>
        <input
          readOnly
          aria-label={t("Command line")}
          placeholder={t("Type a command")}
          className="min-w-0 flex-1 bg-transparent text-cmd-text outline-none placeholder:text-text-faint"
        />
      </div>
    </div>
  );
}
