import { Button, Dialog, DialogFooter } from "@bidcad/ui-kit";
import { useStore } from "zustand";
import { useI18n } from "../../i18n/index.ts";
import { useOnboarding } from "./OnboardingProvider.tsx";
import { SampleCards } from "./SampleCards.tsx";
import { STEP_COUNT } from "./steps.ts";

/**
 * Help > Getting Started: the tour (start, resume or take it again) and the sample drawings, for the
 * person who is past the first-run offer or has a drawing open and no Start page in sight.
 */
export function GettingStarted() {
  const { t } = useI18n();
  const { store, startTour } = useOnboarding();
  const open = useStore(store, (s) => s.gettingStarted);
  const step = useStore(store, (s) => s.step);
  const finished = useStore(store, (s) => s.finished);
  const resumable = !finished && step > 0;
  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next) store.getState().closeGettingStarted();
      }}
      title={t("Getting Started")}
      description={t("Take the tour or open a sample drawing to see what BidCad can do.")}
      size="lg"
      footer={
        <DialogFooter>
          <Button onClick={() => store.getState().closeGettingStarted()}>{t("Close")}</Button>
        </DialogFooter>
      }
    >
      <div className="flex flex-col gap-4">
        <section aria-labelledby="bc-gs-tour" className="flex flex-col gap-2">
          <h3 id="bc-gs-tour" className="m-0 text-xs font-semibold text-text-dim">
            {t("Your first drawing")}
          </h3>
          <p className="m-0">
            {t("A short tour: draw a line, snap, change a colour, add a layer, undo and save.")}
          </p>
          <div className="flex flex-wrap gap-2">
            {resumable ? (
              <Button variant="primary" onClick={() => void startTour()}>
                {t("Continue the tour (step {n} of {total})", {
                  n: String(step + 1),
                  total: String(STEP_COUNT),
                })}
              </Button>
            ) : null}
            <Button
              variant={resumable ? "default" : "primary"}
              onClick={() => void startTour({ restart: true })}
            >
              {resumable || finished ? t("Start the tour again") : t("Start the tour")}
            </Button>
          </div>
        </section>
        <section aria-labelledby="bc-gs-samples" className="flex flex-col gap-2">
          <h3 id="bc-gs-samples" className="m-0 text-xs font-semibold text-text-dim">
            {t("Sample drawings")}
          </h3>
          <SampleCards />
        </section>
      </div>
    </Dialog>
  );
}
