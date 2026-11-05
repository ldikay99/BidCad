import { BidCadLogo, Button } from "@bidcad/ui-kit";
import type { DragEvent } from "react";
import { useStore } from "zustand";
import { useEngineState, useFileActions, useRecentEntries } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { lastUsed } from "../../recent/model.ts";
import { useDialogs } from "../dialogs/index.ts";
import { useOnboarding } from "../onboarding/OnboardingProvider.tsx";
import { SampleCards } from "../onboarding/SampleCards.tsx";

/**
 * What the drawing area shows while no drawing is open: new metric or imperial drawing, open a file, the
 * guided tour, the sample drawings, the recent files (standalone mode) and a hint that a DXF file can be
 * dropped here. Every button is the same file action the File menu runs; the canvas stays mounted underneath.
 */
export function StartPage() {
  const { t, locale } = useI18n();
  const files = useFileActions();
  const dialogs = useDialogs();
  const onboarding = useOnboarding();
  const resumeStep = useStore(onboarding.store, (s) => (s.finished ? 0 : s.step));
  const empty = useEngineState((s) => s.status === "ready" && s.docs.length === 0);
  const recent = useRecentEntries();
  if (!empty) return null;

  const when = new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeStyle: "short" });

  const handleDragOver = (event: DragEvent<HTMLElement>) => {
    if (!event.dataTransfer.types.includes("Files")) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = "copy";
  };
  const handleDrop = (event: DragEvent<HTMLElement>) => {
    if (event.dataTransfer.files.length === 0) return;
    event.preventDefault();
    void files.openFiles([...event.dataTransfer.files]);
  };

  return (
    <section
      aria-label={t("Start")}
      data-testid="start-page"
      onDragOver={handleDragOver}
      onDrop={handleDrop}
      className="absolute inset-0 flex overflow-auto bg-canvas p-4 text-text min-[640px]:p-6"
    >
      <div className="m-auto flex w-full max-w-[720px] min-w-0 flex-col gap-6">
        <header className="flex items-center gap-3">
          <BidCadLogo variant="mark" size={40} className="text-text" />
          <div>
            <h1 className="text-2xl font-semibold">BidCad</h1>
            <p className="text-text-dim">{t("Start a drawing or open one.")}</p>
          </div>
        </header>
        <div className="flex flex-wrap gap-2">
          <Button variant="primary" onClick={() => void files.newDrawing({ units: "metric" })}>
            {t("New Drawing (Metric)")}
          </Button>
          <Button onClick={() => void files.newDrawing({ units: "imperial" })}>
            {t("New Drawing (Imperial)")}
          </Button>
          <Button onClick={() => dialogs.open({ kind: "newDrawing" })}>{t("New Drawing...")}</Button>
          <Button onClick={() => void files.open()}>{t("Open…")}</Button>
          <Button onClick={() => void onboarding.startTour()}>
            {resumeStep > 0 ? t("Continue the tour") : t("Take the tour")}
          </Button>
        </div>
        <section aria-labelledby="bc-start-samples" className="flex flex-col gap-2">
          <h2 id="bc-start-samples" className="text-xs font-semibold text-text-dim">
            {t("Sample drawings")}
          </h2>
          <SampleCards />
        </section>
        {recent === null ? null : (
          <section aria-labelledby="bc-start-recent" className="flex flex-col gap-2">
            <h2 id="bc-start-recent" className="text-xs font-semibold text-text-dim">
              {t("Recent Files")}
            </h2>
            {recent.length === 0 ? (
              <p className="text-text-dim">{t("No recent files")}</p>
            ) : (
              <ul className="m-0 flex list-none flex-col gap-px p-0">
                {recent.map((entry) => (
                  <li key={entry.id}>
                    <button
                      type="button"
                      onClick={() => void files.openRecent(entry.id)}
                      className="flex w-full items-baseline justify-between gap-4 rounded-bc px-2 py-1 text-start hover:bg-control-hover focus-visible:outline-2 focus-visible:outline-focus-ring"
                    >
                      <span className="min-w-0 truncate">{entry.name}</span>
                      <time
                        dateTime={new Date(lastUsed(entry)).toISOString()}
                        className="shrink-0 text-xs text-text-dim"
                      >
                        {when.format(lastUsed(entry))}
                      </time>
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </section>
        )}
        <p className="text-text-dim">{t("Drag a DXF file here to open it.")}</p>
      </div>
    </section>
  );
}
