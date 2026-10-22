import { useI18n } from "../../i18n/index.ts";

/**
 * Static host region for the drawing canvas. The canvas interaction work (input capture, focus model,
 * OffscreenCanvas transfer) replaces this with `workbench/canvas/CanvasHost`.
 */
export function CanvasRegion() {
  const { t } = useI18n();
  return (
    <div className="absolute inset-0 bg-canvas">
      {/* biome-ignore lint/a11y/noInteractiveElementToNoninteractiveRole: the canvas is an application surface that takes keyboard and pointer input. */}
      <canvas
        id="bc-canvas"
        data-testid="canvas-host"
        className="block size-full"
        tabIndex={0}
        role="application"
        aria-label={t("Drawing canvas")}
      />
      <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
        <output className="rounded-bc border border-field-border bg-chrome-alt px-4 py-2 text-lg text-text-dim">
          {t("Engine not loaded")}
        </output>
      </div>
    </div>
  );
}
