import { Button } from "@bidcad/ui-kit";
import { useI18n } from "../i18n/index.ts";
import { useEngineSession, useEngineState } from "./EngineProvider.tsx";

/**
 * Shown when a previous page left unsaved work in the recovery journal (it crashed or was closed):
 * Restore replays it into this engine, Discard forgets it. Until one is chosen, nothing is journaled.
 */
export function RecoveryBanner() {
  const { t } = useI18n();
  const session = useEngineSession();
  const waiting = useEngineState((s) => s.previousJournal && s.status === "ready");
  if (!waiting) return null;
  return (
    <section
      aria-label={t("Drawing recovery")}
      className="flex items-center gap-3 border-b border-warn bg-chrome-alt px-3 py-1 text-text"
    >
      <p className="min-w-0 flex-1">{t("Recover unsaved drawing?")}</p>
      <Button variant="primary" onClick={() => void session.restoreJournal()}>
        {t("Restore")}
      </Button>
      <Button onClick={() => void session.discardJournal()}>{t("Discard")}</Button>
    </section>
  );
}
