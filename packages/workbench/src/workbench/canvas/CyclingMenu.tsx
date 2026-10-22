import { type KeyboardEvent, useEffect, useRef } from "react";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { useCanvasLabels } from "./useCanvasLabels.ts";

/**
 * Selection cycling: when a click lands on overlapping objects (SELECTIONCYCLING) or Shift+Space asks
 * for them, a small list beside the cursor names each one (type and layer, nearest first); choosing one
 * picks it as a click on it alone would. Esc or a click elsewhere closes it.
 */
export function CyclingMenu() {
  const { t } = useI18n();
  const label = useCanvasLabels();
  const session = useEngineSession();
  const cycling = useEngineState((s) => s.cycling);
  const listRef = useRef<HTMLDivElement>(null);

  // The list takes the keyboard focus when it opens (arrows, Enter, Esc).
  useEffect(() => {
    if (cycling === null) return;
    listRef.current?.querySelector<HTMLButtonElement>('[role="menuitem"]')?.focus({ preventScroll: true });
  }, [cycling]);

  if (cycling === null) return null;

  const close = () => {
    session.dismissCycling();
    session.commandLine?.focus();
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const items = [...(listRef.current?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]') ?? [])];
    const at = items.indexOf(document.activeElement as HTMLButtonElement);
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const n = items.length;
      const next = event.key === "ArrowDown" ? (at + 1) % n : (at - 1 + n) % n;
      items[next]?.focus();
    } else if (event.key === "Escape") {
      event.preventDefault();
      close();
    }
  };

  return (
    <div
      ref={listRef}
      role="menu"
      aria-label={t("Choose an object")}
      data-testid="cycling-menu"
      className="pointer-events-auto absolute z-(--bc-z-menu) min-w-44 rounded-sm border border-field-border bg-chrome-alt py-0.5 text-xs text-text shadow-lg"
      style={{ left: cycling.x + 12, top: cycling.y + 12 }}
      onKeyDown={handleKeyDown}
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget as Node | null)) session.dismissCycling();
      }}
    >
      {cycling.candidates.map((c) => (
        <button
          key={c.handle}
          type="button"
          role="menuitem"
          data-handle={c.handle}
          className="flex w-full cursor-pointer gap-3 px-2 py-0.5 text-start hover:bg-accent hover:text-text-on-accent focus:bg-accent focus:text-text-on-accent focus:outline-none"
          onClick={() => {
            void session.pickCycled(c.handle, cycling.shift);
            session.commandLine?.focus();
          }}
        >
          <span>{label(c.kind)}</span>
          <span className="ms-auto text-text-dim">{t("Layer {name}", { name: c.layer })}</span>
        </button>
      ))}
    </div>
  );
}
