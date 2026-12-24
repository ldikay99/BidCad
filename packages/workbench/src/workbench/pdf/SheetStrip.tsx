// biome-ignore-all lint/a11y/useSemanticElements: a virtualized strip cannot be a <select>: the ARIA listbox roles carry the semantics.
// biome-ignore-all lint/a11y/useFocusableInteractive: the listbox is the one tab stop (aria-activedescendant).
// biome-ignore-all lint/a11y/useKeyWithClickEvents: the keys of the sheets are on the listbox.
// The horizontal strip of all sheets: only those on the screen (and their neighbours) exist and have pictures.
import { cx, Icon } from "@bidcad/ui-kit";
import { defaultRangeExtractor, useVirtualizer } from "@tanstack/react-virtual";
import { type KeyboardEvent, type MouseEvent, useEffect, useId, useRef, useState } from "react";
import { useI18n } from "../../i18n/index.ts";
import { bringToFront, type Choice, markAll, markRange, sheetNumber, toggle } from "./choice.ts";
import type { PdfPixels, PdfSheet } from "./contract.ts";
import type { PictureCache } from "./pictures.ts";
import { SheetCanvas } from "./SheetCanvas.tsx";
import { problemWords } from "./said.ts";
import { kindWords } from "./words.ts";

/** Width of one sheet in the strip, and the height of the strip, in CSS pixels. */
const SIZE = {
  wide: { item: 176, height: 184 },
  narrow: { item: 128, height: 148 },
  // A phone held sideways: the sheet above needs the height.
  short: { item: 120, height: 112 },
} as const;

export interface SheetStripProps {
  pictures: PictureCache;
  sheets: ReadonlyMap<number, PdfSheet>;
  /** The places shown, in order (what the filter leaves). */
  shown: readonly number[];
  choice: Choice;
  onChoice: (choice: Choice) => void;
  /** Enter or a double click: see the sheet large. */
  onLarge: (sheet: number) => void;
  size: keyof typeof SIZE;
}

export function SheetStrip({
  pictures,
  sheets,
  shown,
  choice,
  onChoice,
  onLarge,
  size: fit,
}: SheetStripProps) {
  "use no memo"; // `useVirtualizer` returns a stable object that changes inside: memoized items would not scroll.
  const i18n = useI18n();
  const { t } = i18n;
  const id = useId();
  const scroller = useRef<HTMLDivElement>(null);
  const size = SIZE[fit];
  const frontAt = shown.indexOf(choice.front);
  const virtualizer = useVirtualizer({
    horizontal: true,
    count: shown.length,
    getScrollElement: () => scroller.current,
    estimateSize: () => size.item,
    overscan: 3,
    // The sheet in front always exists, so that `aria-activedescendant` names something.
    rangeExtractor: (range) => {
      const visible = defaultRangeExtractor(range);
      return frontAt < 0 || visible.includes(frontAt) ? visible : [...visible, frontAt].sort((a, b) => a - b);
    },
  });

  // biome-ignore lint/correctness/useExhaustiveDependencies: the virtualizer is the same object every render.
  useEffect(() => {
    if (frontAt >= 0) virtualizer.scrollToIndex(frontAt, { align: "auto" });
  }, [frontAt]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: the size changes what an index means on screen.
  useEffect(() => virtualizer.measure(), [size.item]);

  // The keys start here: when the sheets appear and on the way back from the large view. Never out of a
  // field someone is typing in (the strip comes back while a filter is typed).
  useEffect(() => {
    if (!(document.activeElement instanceof HTMLInputElement))
      scroller.current?.focus({ preventScroll: true });
  }, []);

  // The wheel moves along the strip, whichever way it turns.
  useEffect(() => {
    const element = scroller.current;
    if (element === null) return;
    const onWheel = (event: WheelEvent) => {
      if (event.ctrlKey || Math.abs(event.deltaY) <= Math.abs(event.deltaX)) return;
      const unit = event.deltaMode === WheelEvent.DOM_DELTA_LINE ? 40 : 1;
      element.scrollLeft += event.deltaY * unit;
      event.preventDefault();
    };
    element.addEventListener("wheel", onWheel, { passive: false });
    return () => element.removeEventListener("wheel", onWheel);
  }, []);

  const go = (to: number, extend: boolean) => {
    const sheet = shown[Math.min(Math.max(to, 0), shown.length - 1)];
    if (sheet === undefined) return;
    onChoice(extend ? markRange(choice, sheet, shown) : bringToFront(choice, sheet));
  };

  const handleKey = (event: KeyboardEvent<HTMLDivElement>) => {
    const at = Math.max(frontAt, 0);
    const page = Math.max(1, Math.floor((scroller.current?.clientWidth ?? size.item) / size.item) - 1);
    const command = event.ctrlKey || event.metaKey;
    if (command && event.key.toLowerCase() === "a") onChoice(markAll(choice, shown));
    else if (command || event.altKey) return;
    else if (event.key === "ArrowLeft" || event.key === "ArrowUp") go(at - 1, event.shiftKey);
    else if (event.key === "ArrowRight" || event.key === "ArrowDown") go(at + 1, event.shiftKey);
    else if (event.key === "PageUp") go(at - page, event.shiftKey);
    else if (event.key === "PageDown") go(at + page, event.shiftKey);
    else if (event.key === "Home") go(0, event.shiftKey);
    else if (event.key === "End") go(shown.length - 1, event.shiftKey);
    else if (event.key === " ") {
      const sheet = shown[at];
      if (sheet !== undefined)
        onChoice(event.shiftKey ? markRange(choice, sheet, shown) : toggle(choice, sheet));
    } else if (event.key === "Enter") {
      const sheet = shown[at];
      if (sheet !== undefined) onLarge(sheet);
    } else return;
    event.preventDefault();
    event.stopPropagation();
  };

  const handleClick = (event: MouseEvent, sheet: number) => {
    const onMark = event.target instanceof Element && event.target.closest("[data-mark]") !== null;
    if (event.shiftKey) onChoice(markRange(choice, sheet, shown));
    else if (onMark || event.ctrlKey || event.metaKey) onChoice(toggle(choice, sheet));
    else onChoice(bringToFront(choice, sheet));
    scroller.current?.focus({ preventScroll: true });
  };

  return (
    <div
      ref={scroller}
      role="listbox"
      aria-label={t("Sheets of the file")}
      aria-multiselectable="true"
      aria-orientation="horizontal"
      aria-activedescendant={frontAt < 0 ? undefined : `${id}-${choice.front}`}
      tabIndex={0}
      data-testid="sheet-strip"
      onKeyDown={handleKey}
      // Shift+click marks a range; it must not select the page's text.
      onMouseDown={(event) => {
        if (event.shiftKey) event.preventDefault();
      }}
      // The sheet in front shows where the keys are: a ring round the whole strip would be cut at two sides.
      className="group/strip shrink-0 select-none overflow-x-auto overflow-y-hidden outline-none!"
      style={{ height: size.height }}
    >
      <div className="relative h-full" style={{ width: virtualizer.getTotalSize() }}>
        {virtualizer.getVirtualItems().map((item) => {
          const place = shown[item.index];
          if (place === undefined) return null;
          const sheet = sheets.get(place);
          const marked = choice.marked.has(place);
          const front = place === choice.front;
          const name = sheet === undefined ? String(place) : sheetNumber(sheet);
          const kind = sheet === undefined ? t("Reading…") : kindWords(t, sheet.kind);
          return (
            <div
              key={place}
              id={`${id}-${place}`}
              role="option"
              aria-selected={marked}
              aria-setsize={shown.length}
              aria-posinset={item.index + 1}
              aria-label={t("{name}, page {page}, {kind}", {
                name: sheet?.title === undefined ? name : `${name} ${sheet.title}`,
                page: place,
                kind: sheet?.problem === undefined ? kind : `${kind}, ${problemWords(i18n, sheet)}`,
              })}
              data-sheet={place}
              onClick={(event) => handleClick(event, place)}
              onDoubleClick={(event) => {
                if (!(event.target instanceof Element && event.target.closest("[data-mark]") !== null))
                  onLarge(place);
              }}
              className={cx(
                "absolute top-0 flex h-full cursor-default flex-col gap-1 rounded-bc p-2",
                front &&
                  "bg-control group-focus-visible/strip:outline-2 group-focus-visible/strip:-outline-offset-2 group-focus-visible/strip:outline-focus-ring",
                !front && "hover:bg-control-hover",
              )}
              style={{ left: item.start, width: item.size }}
            >
              <div
                className={cx(
                  "relative min-h-0 flex-1 rounded-sm border bg-field motion-safe:transition-transform",
                  marked ? "-translate-y-1 border-accent outline-2 outline-accent" : "border-panel-border",
                )}
              >
                <Thumbnail pictures={pictures} sheet={place} />
                <span
                  data-mark=""
                  data-checked={marked || undefined}
                  aria-hidden="true"
                  className="absolute start-0 top-0 flex size-8 items-start justify-start p-1"
                >
                  <span
                    className={cx(
                      "flex size-5 items-center justify-center rounded-sm border",
                      marked ? "border-accent bg-accent text-text-on-accent" : "border-field-border bg-panel",
                    )}
                  >
                    {marked ? <Icon name="check" size={16} /> : null}
                  </span>
                </span>
              </div>
              <div className="min-w-0 leading-tight">
                <div className="flex items-baseline justify-between gap-2">
                  <span className="truncate text-ui font-semibold tabular-nums">{name}</span>
                  <span className="shrink-0 text-xs text-text-dim tabular-nums">
                    {t("p. {page}", { page: place })}
                  </span>
                </div>
                {fit !== "wide" ? null : (
                  <div className="truncate text-xs text-text-dim">{sheet?.title ?? "\u00a0"}</div>
                )}
                <div
                  className={cx(
                    "truncate text-xs",
                    sheet?.problem === undefined ? "text-text-faint" : "text-warn",
                  )}
                >
                  {sheet?.problem === undefined ? kind : t("Has a problem")}
                </div>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}

/** Asks for the picture when the sheet comes into view and stops asking when it leaves. */
function Thumbnail({ pictures, sheet }: { pictures: PictureCache; sheet: number }) {
  const [picture, setPicture] = useState<{ pixels: PdfPixels | undefined; failed: boolean }>(() => ({
    pixels: pictures.peek(sheet),
    failed: false,
  }));
  const { t } = useI18n();

  useEffect(() => {
    const controller = new AbortController();
    pictures.get(sheet, controller.signal).then(
      (pixels) => {
        if (!controller.signal.aborted) setPicture({ pixels, failed: false });
      },
      () => {
        if (!controller.signal.aborted) setPicture({ pixels: undefined, failed: true });
      },
    );
    return () => controller.abort();
  }, [pictures, sheet]);

  if (picture.failed) {
    return (
      <span className="absolute inset-0 flex items-center justify-center p-2 text-center text-xs text-text-dim">
        {t("No picture")}
      </span>
    );
  }
  return <SheetCanvas pixels={picture.pixels} className="absolute inset-0 size-full" />;
}
