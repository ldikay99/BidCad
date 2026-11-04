import type { StartupPhase } from "@bidcad/engine-client";
import { Button } from "@bidcad/ui-kit";
import { useEffect, useState } from "react";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";

/** After this long still starting, the canvas says the start is slow (and that it keeps going). */
export const SLOW_STARTUP_MS = 8_000;

/** The startup phases a person is told about, in order (the others are too short to name). */
const STEPS: readonly StartupPhase[] = ["worker", "wasm", "engine", "journal"];

/**
 * What the canvas shows while the engine is not ready: the startup phase (and, when it takes long, that
 * the machine is probably busy), the recovery after a crash, or why the engine could not start with a
 * Retry button. Never a blank canvas.
 */
export function EngineStatus({ slowAfterMs = SLOW_STARTUP_MS }: { slowAfterMs?: number }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const status = useEngineState((s) => s.status);
  const phase = useEngineState((s) => s.startupPhase);
  const failure = useEngineState((s) => s.failure);
  const [slow, setSlow] = useState(false);

  const starting = status === "starting";
  useEffect(() => {
    setSlow(false);
    if (!starting) return;
    const timer = setTimeout(() => setSlow(true), slowAfterMs);
    return () => clearTimeout(timer);
  }, [starting, slowAfterMs]);

  if (status === "ready") return null;

  const phases: Partial<Record<StartupPhase, string>> = {
    worker: t("Loading the engine"),
    wasm: t("Preparing the engine"),
    engine: t("Creating the drawing"),
    journal: t("Checking for unsaved work"),
  };
  const step = STEPS.indexOf(phase);
  const detail = phases[phase];

  return (
    <div className="pointer-events-none absolute inset-0 flex items-center justify-center p-4">
      <div
        data-testid="engine-status"
        className="pointer-events-auto flex max-w-[min(480px,100%)] flex-col items-center gap-2 rounded-bc border border-field-border bg-chrome-alt px-4 py-3 text-center text-text-dim"
      >
        <output className="flex flex-col items-center gap-1">
          {starting ? <span className="text-lg">{t("Starting the drawing engine…")}</span> : null}
          {starting && detail !== undefined && step >= 0 ? (
            <span className="text-ui">
              {t("Step {step} of {count}: {phase}", { step: step + 1, count: STEPS.length, phase: detail })}
            </span>
          ) : null}
          {starting && slow ? (
            <span className="text-ui">
              {t(
                "This is taking longer than usual, probably because the computer is busy. It keeps going on its own.",
              )}
            </span>
          ) : null}
          {status === "recovering" ? <span className="text-lg">{t("Recovering the drawing…")}</span> : null}
          {status === "failed" ? (
            <span className="text-lg text-text">{t("The drawing engine could not start.")}</span>
          ) : null}
          {status === "failed" && failure !== null ? <span className="block text-ui">{failure}</span> : null}
        </output>
        {status === "failed" ? (
          <Button variant="primary" onClick={() => session.retry()}>
            {t("Retry")}
          </Button>
        ) : null}
      </div>
    </div>
  );
}
