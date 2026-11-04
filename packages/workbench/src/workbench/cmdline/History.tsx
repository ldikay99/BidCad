import { WithTooltip } from "@bidcad/ui-kit";
import { useVirtualizer } from "@tanstack/react-virtual";
import { useEffect, useRef } from "react";
import { type HistoryLine, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { historyLineText } from "./historyText.ts";

/** Height of one history line in CSS pixels (12 px text, 1.5 line height). */
export const HISTORY_ROW = 18;

const KIND_CLASS: Record<HistoryLine["kind"], string> = {
  engine: "text-cmd-text",
  error: "text-danger",
};

/**
 * The command history: every line the engine logged (answered prompts included) and refused requests, virtualized
 * (up to 5000 lines). It stays scrolled to the newest line unless the person scrolled up to read.
 * Lines are selectable text, so they can be copied. Announcements go through the separate live region
 * of the command line (a virtualized list unmounts rows, which must never be the live region).
 */
export function History({ expanded, compact = false }: { expanded: boolean; compact?: boolean }) {
  "use no memo"; // TanStack Virtual's instance changes in place; the compiler must not cache reads of it.
  const { t } = useI18n();
  const commandWord = t("Command:");
  const lines = useEngineState((s) => s.history);
  const scrollRef = useRef<HTMLDivElement>(null);
  const pinned = useRef(true);
  const virtualizer = useVirtualizer({
    count: lines.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => HISTORY_ROW,
    overscan: 8,
    getItemKey: (index) => lines[index]?.id ?? index,
  });

  // Follow new lines (and the panel growing with F2) while pinned to the bottom.
  // biome-ignore lint/correctness/useExhaustiveDependencies: the panel's height changes with `expanded`, so the newest line must be scrolled into view again.
  useEffect(() => {
    if (pinned.current && lines.length > 0) virtualizer.scrollToIndex(lines.length - 1, { align: "end" });
  }, [lines.length, expanded, virtualizer]);

  return (
    <div
      ref={scrollRef}
      role="log"
      aria-label={t("Command history")}
      aria-live="off"
      // biome-ignore lint/a11y/noNoninteractiveTabindex: the history scrolls and its text is selected with the keyboard.
      tabIndex={0}
      // Compact (small screens): hidden until expanded, then at most 40 % of the viewport height.
      className={
        expanded
          ? compact
            ? "h-[min(40dvh,320px)] overflow-auto px-3 py-1 select-text"
            : "h-[min(50vh,480px)] overflow-auto px-3 py-1 select-text"
          : compact
            ? "hidden"
            : "h-[62px] overflow-auto px-3 py-1 select-text"
      }
      onScroll={(event) => {
        const el = event.currentTarget;
        pinned.current = el.scrollHeight - el.scrollTop - el.clientHeight < HISTORY_ROW;
      }}
    >
      <div className="relative w-full" style={{ height: virtualizer.getTotalSize() }}>
        {virtualizer.getVirtualItems().map((item) => {
          const line = lines[item.index];
          if (line === undefined) return null;
          const shown = historyLineText(line.text, commandWord);
          return (
            <WithTooltip key={line.id} label={shown} side="top" onlyWhenTruncated>
              <p
                className={`absolute inset-x-0 top-0 overflow-hidden text-ellipsis whitespace-pre ${KIND_CLASS[line.kind]}`}
                style={{ height: HISTORY_ROW, transform: `translateY(${item.start}px)` }}
              >
                {shown}
              </p>
            </WithTooltip>
          );
        })}
      </div>
    </div>
  );
}
