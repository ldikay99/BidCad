import { Button } from "@bidcad/ui-kit";
import { useEffect, useState } from "react";
import { useI18n } from "../i18n/index.ts";
import { useEngineSession, useEngineState } from "./EngineProvider.tsx";
import { loadRecoverySummary, type RecoverySummary } from "./recovery.ts";

/** At most this many drawing names are listed; the rest are counted. */
const NAMES_SHOWN = 3;

/**
 * Shown when a previous page left unsaved work in the recovery journal (it crashed or was closed):
 * Restore replays it into this engine, Discard forgets it. It names the drawings that come back and how
 * much work they hold. Until one is chosen, nothing is journaled.
 */
export function RecoveryBanner() {
  const { t, tp, locale } = useI18n();
  const session = useEngineSession();
  const waiting = useEngineState((s) => s.previousJournal && s.status === "ready");
  const [summary, setSummary] = useState<RecoverySummary | null>(null);

  // Reads what is waiting (an external system) once, when the banner appears.
  useEffect(() => {
    if (!waiting) return;
    const id = session.engine?.instanceId ?? null;
    if (id === null) return;
    let current = true;
    void loadRecoverySummary(id).then((found) => {
      if (current) setSummary(found);
    });
    return () => {
      current = false;
    };
  }, [waiting, session]);

  if (!waiting) return null;

  const parts: string[] = [];
  if (summary !== null) {
    const shown = summary.names.slice(0, NAMES_SHOWN);
    const list = new Intl.ListFormat(locale, { style: "long", type: "conjunction" });
    const rest = summary.drawings - shown.length;
    const named = rest > 0 && shown.length > 0 ? [...shown, tp("{n} more|{n} more", rest)] : shown;
    parts.push(
      named.length === 0
        ? tp("{n} drawing|{n} drawings", summary.drawings)
        : `${tp("{n} drawing|{n} drawings", summary.drawings)}: ${list.format(named)}`,
    );
    if (summary.savedAt !== null) {
      const when = new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeStyle: "short" });
      parts.push(t("last autosave {time}", { time: when.format(summary.savedAt) }));
    }
    if (summary.changes > 0) parts.push(tp("{n} later edit|{n} later edits", summary.changes));
  }

  return (
    <section
      aria-label={t("Drawing recovery")}
      className="flex flex-wrap items-center gap-x-3 gap-y-1 border-b border-warn bg-chrome-alt px-3 py-1 text-text"
    >
      <div className="min-w-0 flex-1">
        <p>{t("Recover unsaved drawing?")}</p>
        {parts.length === 0 ? null : (
          <p data-testid="recovery-summary" className="text-xs break-words text-text-dim">
            {parts.join(" · ")}
          </p>
        )}
      </div>
      <Button variant="primary" onClick={() => void session.restoreJournal()}>
        {t("Restore")}
      </Button>
      <Button onClick={() => void session.discardJournal()}>{t("Discard")}</Button>
    </section>
  );
}
