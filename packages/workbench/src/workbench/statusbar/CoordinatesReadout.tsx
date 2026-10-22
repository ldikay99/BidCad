import { useCursorState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";

/** Decimal places of the readout (the engine's default linear precision). */
const PLACES = 4;

export function formatCoordinates(x: number, y: number): string {
  return `${x.toFixed(PLACES)}, ${y.toFixed(PLACES)}, ${(0).toFixed(PLACES)}`;
}

/**
 * The cursor's world coordinates (snapped, as a click would place the point). The only component that
 * subscribes to the pointer-rate cursor store.
 */
export function CoordinatesReadout() {
  const { t } = useI18n();
  const x = useCursorState((s) => s.cursor?.snapped.x ?? 0);
  const y = useCursorState((s) => s.cursor?.snapped.y ?? 0);
  return (
    <output aria-label={t("Cursor coordinates")} className="min-w-52 font-mono text-text-dim tabular-nums">
      {formatCoordinates(x, y)}
    </output>
  );
}
