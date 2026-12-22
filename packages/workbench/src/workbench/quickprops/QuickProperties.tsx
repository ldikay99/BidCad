import type { Point, View } from "@bidcad/engine-client";
import { useCursorState, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { worldToScreen } from "../canvas/view.ts";
import { SelectionProperties } from "../palettes/PropertiesPanel.tsx";
import { type SelectionData, useSelectionProperties } from "../palettes/properties/useSelectionProperties.ts";

/** Width of the panel, in CSS pixels. */
const WIDTH = 248;
/** Space left between the panel and the objects, and the canvas edge. */
const GAP = 14;
/** The height the panel is placed for (it scrolls beyond it). */
const MAX_HEIGHT = 300;

/**
 * Quick Properties: while QPMODE is on, a small panel beside the selected objects shows their layer,
 * colour and linetype and, for one object, its geometry; editing sends `properties.set` like the
 * Properties palette does. It is shown only while no command is running and something is selected.
 */
export function QuickProperties() {
  const on = useEngineState((s) => s.drafting?.qpmode === true);
  const selected = useEngineState((s) => s.selection.length > 0);
  const idle = useEngineState((s) => s.running === null);
  if (!on || !selected || !idle) return null;
  return <QuickPropertiesPanel />;
}

/** Where the panel goes: right of the selection's box, level with its top, kept inside the canvas. */
export function panelPosition(
  view: View,
  bounds: readonly [readonly [number, number], readonly [number, number]],
): { left: number; top: number } {
  const topRight: Point = worldToScreen(view, { x: bounds[1][0], y: bounds[1][1] });
  const topLeft: Point = worldToScreen(view, { x: bounds[0][0], y: bounds[1][1] });
  const { x: x0, y: y0 } = view.origin ?? { x: 0, y: 0 };
  const maxLeft = Math.max(GAP, x0 + view.viewportWidth - WIDTH - GAP);
  const maxTop = Math.max(GAP, y0 + view.viewportHeight - MAX_HEIGHT - GAP);
  // Right of the objects; on the left when there is no room.
  const right = topRight.x + GAP;
  const left = right <= maxLeft ? right : Math.max(GAP, topLeft.x - WIDTH - GAP);
  return {
    left: Math.min(maxLeft, Math.max(GAP, left)),
    top: Math.min(maxTop, Math.max(GAP, topRight.y)),
  };
}

/** The box around the described objects (`null` when the engine gave none). */
export function boundsOf(data: SelectionData): [[number, number], [number, number]] | null {
  let box: [[number, number], [number, number]] | null = null;
  for (const o of data.objects) {
    if (o.bounds === undefined) continue;
    const [lo, hi] = o.bounds;
    box =
      box === null
        ? [
            [lo[0], lo[1]],
            [hi[0], hi[1]],
          ]
        : [
            [Math.min(box[0][0], lo[0]), Math.min(box[0][1], lo[1])],
            [Math.max(box[1][0], hi[0]), Math.max(box[1][1], hi[1])],
          ];
  }
  return box;
}

function QuickPropertiesPanel() {
  const { t, tp } = useI18n();
  const data = useSelectionProperties();
  const view = useCursorState((s) => s.view);
  const count = useEngineState((s) => s.selection.length);
  if (data === null) return null;
  const bounds = boundsOf(data);
  // Without a view (the engine has not sent one yet) the panel waits in the corner.
  const place = bounds === null || view === null ? { left: GAP, top: GAP } : panelPosition(view, bounds);
  return (
    <section
      aria-label={t("Quick Properties")}
      data-testid="quick-properties"
      style={{ left: place.left, top: place.top, width: WIDTH, maxHeight: MAX_HEIGHT }}
      className="pointer-events-auto absolute z-(--bc-z-overlay) flex flex-col overflow-hidden rounded-bc border border-field-border bg-panel text-ui text-text shadow-lg"
    >
      <h2 className="border-b border-panel-border bg-chrome-alt px-3 py-1 text-xs font-semibold text-text-dim">
        {t("Quick Properties")}
        <span className="ms-2 font-normal">{tp("{n} object|{n} objects", count)}</span>
      </h2>
      <div className="min-h-0 flex-1 overflow-auto px-3 pb-2">
        <SelectionProperties data={data} compact />
      </div>
    </section>
  );
}
