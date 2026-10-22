import type { GripHover } from "@bidcad/engine-client";
import { useEffect, useState } from "react";
import { useCursorState, useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { useCanvasLabels } from "./useCanvasLabels.ts";
import { worldToScreen } from "./view.ts";

/** How long (ms) the menu stays after the cursor leaves its grip, so the pointer can reach it. */
export const GRIP_MENU_GRACE_MS = 600;

function sameGrip(a: GripHover | null, b: GripHover | null): boolean {
  return a?.handle === b?.handle && a?.index === b?.index;
}

/**
 * The menu of a multifunctional grip (polyline vertices and midpoints, line and arc ends, the arc
 * midpoint): shown beside the grip while the cursor rests on it, with the options the engine lists
 * (Add Vertex, Remove Vertex, Convert to Arc, Lengthen…). Choosing one makes the grip hot and answers
 * its prompt with that option; the rest happens at the command line like any prompt.
 */
export function GripMenu() {
  const { t } = useI18n();
  const label = useCanvasLabels();
  const session = useEngineSession();
  const grip = useCursorState((s) => s.cursor?.grip ?? null);
  const view = useCursorState((s) => s.view);
  const gripsize = useEngineState((s) => s.drafting?.gripsize ?? 5);
  const running = useEngineState((s) => s.running);
  const [kept, setKept] = useState<GripHover | null>(null);
  const [hovered, setHovered] = useState(false);

  // Remember the grip the cursor rests on; forget it a moment after the cursor left it (the timer is
  // the external thing synchronized here) unless the pointer is on the menu.
  useEffect(() => {
    if (grip !== null) {
      if (!sameGrip(grip, kept)) setKept(grip);
      return;
    }
    if (hovered || kept === null) return;
    const id = setTimeout(() => setKept(null), GRIP_MENU_GRACE_MS);
    return () => clearTimeout(id);
  }, [grip, kept, hovered]);

  const shown = grip ?? kept;
  if (shown === null || view === null || running !== null || shown.menu.length === 0) return null;
  const at = worldToScreen(view, shown.at);
  const gap = gripsize + 6;
  return (
    <div
      role="menu"
      aria-label={t("Grip options")}
      data-testid="grip-menu"
      className="pointer-events-auto absolute z-(--bc-z-menu) min-w-36 rounded-sm border border-field-border bg-chrome-alt py-0.5 text-xs text-text shadow-lg"
      style={{ left: at.x + gap, top: at.y + gap }}
      onPointerEnter={() => setHovered(true)}
      onPointerLeave={() => {
        setHovered(false);
        setKept(null);
      }}
    >
      {shown.menu.map((item) => (
        <button
          key={item.keyword}
          type="button"
          role="menuitem"
          className="block w-full cursor-pointer px-2 py-0.5 text-start hover:bg-accent hover:text-text-on-accent"
          onClick={() => {
            setKept(null);
            setHovered(false);
            void session.gripOption(shown.handle, shown.index, item.keyword);
          }}
        >
          {label(item.label)}
        </button>
      ))}
    </div>
  );
}
