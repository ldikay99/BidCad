import type { JsonValue } from "@bidcad/engine-client";
import { Button } from "@bidcad/ui-kit";
import { useEffect, useState } from "react";
import { useEngineSession } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { errorText } from "../dialogs/common/errors.ts";
import { askTour, findingsOf, type Tour, type TourFinding } from "./tourData.ts";

/** Looking the way over takes the engine a moment: only once the person stops changing it. */
const SETTLED_MS = 700;
const SHOWN = 6;

/** What the camera would go through, each with a way to see it and one to correct it. */
export function TourFindings({
  tour,
  changes,
  wait,
  onFix,
}: {
  tour: Tour;
  changes: number;
  /** Not now: the view is moving. */
  wait: boolean;
  onFix: (id: string, params: Record<string, string | number | boolean>) => Promise<JsonValue | null>;
}) {
  const { t } = useI18n();
  const session = useEngineSession();
  const [found, setFound] = useState<readonly TourFinding[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const single = tour.stops.length < 2;
  // biome-ignore lint/correctness/useExhaustiveDependencies: `changes` is the trigger.
  useEffect(() => {
    if (single || wait) return;
    let live = true;
    const timer = setTimeout(() => {
      session.runCommand("model3d.tour.check", { tour: tour.handle }).then(
        (v) => {
          if (!live) return;
          setFound(findingsOf(v));
          setError(null);
        },
        (e: unknown) => live && setError(errorText(e)),
      );
    }, SETTLED_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [session, tour.handle, changes, single, wait]);
  if (single) return null;
  if (error !== null) {
    return (
      <p role="alert" className="text-xs text-danger">
        {error}
      </p>
    );
  }
  if (found === null) return null;
  if (found.length === 0) {
    return (
      <p role="status" className="text-xs text-text-dim">
        {t("Nothing is in the way of the camera.")}
      </p>
    );
  }
  return (
    <section aria-label={t("In the way")} className="flex flex-col gap-1">
      <ul className="flex flex-col gap-1">
        {found.slice(0, SHOWN).map((f) => (
          <li
            key={f.message}
            className="flex flex-col gap-1 rounded-bc border border-panel-border bg-chrome-alt p-2"
          >
            <p className="text-xs">{f.message}</p>
            <div className="flex flex-wrap gap-1">
              <Button
                onClick={() =>
                  void askTour(session, {
                    action: "seek",
                    tour: tour.handle,
                    time: f.seconds ?? tour.stops.find((s) => s.stop === f.stop)?.arrival ?? 0,
                  })
                }
              >
                {t("See it")}
              </Button>
              {f.fix === null ? null : (
                <Button
                  variant="primary"
                  onClick={() => {
                    if (f.fix !== null)
                      void onFix(f.fix.command, f.fix.params as Record<string, string | number | boolean>);
                  }}
                >
                  {f.fix.command === "model3d.tour.route" ? t("Go round it") : t("Open the door")}
                </Button>
              )}
            </div>
          </li>
        ))}
      </ul>
      {found.length > SHOWN ? (
        <p className="text-xs text-text-dim">{t("And {n} more.", { n: found.length - SHOWN })}</p>
      ) : null}
    </section>
  );
}
