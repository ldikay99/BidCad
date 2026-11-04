import { useCursorState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { useDrawingUnits } from "../units/DrawingUnits.tsx";
import { formatPoint } from "../units/format.ts";

/**
 * The cursor's world coordinates (snapped, as a click would place the point). The only component that
 * subscribes to the pointer-rate cursor store.
 */
export function CoordinatesReadout() {
  const { t } = useI18n();
  const x = useCursorState((s) => s.cursor?.snapped.x ?? 0);
  const y = useCursorState((s) => s.cursor?.snapped.y ?? 0);
  // The drawing's own length type and precision (Format > Units), not a fixed format.
  const { lengthType, precision } = useDrawingUnits();
  return (
    <output
      aria-label={t("Cursor coordinates")}
      className="min-w-0 shrink truncate font-mono text-text-dim tabular-nums min-[640px]:min-w-52"
    >
      {formatPoint(x, y, lengthType, precision)}
    </output>
  );
}
