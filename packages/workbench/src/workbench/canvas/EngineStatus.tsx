import type { GpuStatus, StartupPhase } from "@bidcad/engine-client";
import { Button } from "@bidcad/ui-kit";
import { useEffect, useState } from "react";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";

/** After this long still starting, the canvas says the start is slow (and that it keeps going). */
export const SLOW_STARTUP_MS = 8_000;

/** The startup phases a person is told about, in order (the others are too short to name). */
const STEPS: readonly StartupPhase[] = ["worker", "wasm", "engine", "journal"];

/** The renderer's connection as the canvas shows it. */
export interface CanvasGpu {
  /** The last reported state (`null` before the renderer reported one). */
  state: GpuStatus["state"] | null;
  /** What draws once ready: `webgpu`, `webgl2` or `canvas2d` (the fallback without a GPU context). */
  backend: string | null;
  /** Connecting failed and nothing has drawn since (the renderer keeps retrying). */
  failed: boolean;
}

const NO_GPU: CanvasGpu = { state: null, backend: null, failed: false };

/**
 * The renderer's connection of the running engine (it reports `ready`, `lost`, `failed`, …); reset
 * while an engine starts or restarts. A failure stays reported through the retries that follow it
 * until something draws.
 */
export function useCanvasGpu(): CanvasGpu {
  const session = useEngineSession();
  const status = useEngineState((s) => s.status);
  const [gpu, setGpu] = useState<CanvasGpu>(NO_GPU);
  useEffect(() => {
    const engine = session.engine;
    setGpu(NO_GPU);
    if (engine === null || status !== "ready") return;
    const apply = (g: GpuStatus | null) => {
      if (g === null) return;
      setGpu((was) => ({
        state: g.state,
        backend: g.state === "ready" ? (g.backend ?? null) : was.backend,
        failed: g.state === "failed" || (was.failed && g.state !== "ready"),
      }));
    };
    apply(engine.gpu);
    return engine.onGpu(apply);
  }, [session, status]);
  return gpu;
}

/**
 * What the canvas shows while the engine is not ready: the startup phase (and, when it takes long, that
 * the machine is probably busy), the recovery after a crash, or why the engine could not start with a
 * Retry button. Once it is ready, a canvas that cannot draw (`canvasFailed`: no GPU context and no 2D
 * fallback, or a browser that cannot hand the canvas to the engine) says so. Never a blank canvas.
 */
export function EngineStatus({
  slowAfterMs = SLOW_STARTUP_MS,
  canvasFailed = false,
}: {
  slowAfterMs?: number;
  canvasFailed?: boolean;
}) {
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

  if (status === "ready" && !canvasFailed) return null;
  const blank = status === "ready";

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
        data-reason={blank ? "canvas" : status}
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
          {blank ? (
            <span className="text-lg text-text">{t("This browser cannot draw the canvas.")}</span>
          ) : null}
          {blank ? (
            <span className="text-ui">
              {t(
                "Your drawing is safe and every command still works. Update the browser, or open the drawing in another one.",
              )}
            </span>
          ) : null}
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
