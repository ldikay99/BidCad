// The sheet in front, large: the light table. Wheel, pinch and buttons zoom, dragging moves.
import { Checkbox, cx, IconButton } from "@bidcad/ui-kit";
import { type KeyboardEvent, type PointerEvent, useEffect, useLayoutEffect, useRef, useState } from "react";
import { useI18n } from "../../i18n/index.ts";
import { sheetNumber } from "./choice.ts";
import type { PdfPixels, PdfReaderLike, PdfSheet } from "./contract.ts";
import type { PictureCache } from "./pictures.ts";
import { SheetCanvas } from "./SheetCanvas.tsx";
import { errorWords, problemWords } from "./said.ts";
import { type Box, clamp, FIT, fitted, pictureSide, type View, zoomAt } from "./view.ts";

export interface LargeViewProps {
  reader: PdfReaderLike;
  pictures: PictureCache;
  place: number;
  sheet: PdfSheet | undefined;
  marked: boolean;
  onToggle: () => void;
  /** To the previous (-1) or next (1) sheet. */
  onStep: (step: -1 | 1) => void;
  /** Only the sheet is shown (Enter or a double click in the strip). */
  large: boolean;
  onLarge: (large: boolean) => void;
}

const STEP = 1.4;

export function LargeView({
  reader,
  pictures,
  place,
  sheet,
  marked,
  onToggle,
  onStep,
  large,
  onLarge,
}: LargeViewProps) {
  const i18n = useI18n();
  const { t } = i18n;
  const problem = sheet === undefined ? undefined : problemWords(i18n, sheet);
  const area = useRef<HTMLDivElement>(null);
  const [box, setBox] = useState<Box>({ width: 0, height: 0 });
  const [looking, setLooking] = useState<{ place: number; view: View }>({ place, view: FIT });
  // A new sheet starts whole.
  const view = looking.place === place ? looking.view : FIT;
  const thumbnail = pictures.peek(place);
  const shape =
    sheet !== undefined && sheet.width > 0 && sheet.height > 0
      ? sheet
      : (thumbnail ?? { width: 36, height: 24 });
  const paper = fitted(box, shape);
  const side = box.width === 0 ? 0 : pictureSide(paper, view.zoom, window.devicePixelRatio || 1);
  const picture = useLargePicture(reader, place, side);

  useEffect(() => {
    const element = area.current;
    if (element === null) return;
    const observer = new ResizeObserver(([entry]) => {
      if (entry !== undefined) setBox({ width: entry.contentRect.width, height: entry.contentRect.height });
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  // Shown alone, the sheet takes the keys: arrows to the next one, Space to mark, Enter or Esc back.
  useEffect(() => {
    if (large) area.current?.focus({ preventScroll: true });
  }, [large]);

  const set = (next: View) => setLooking({ place, view: next });
  const zoom = (factor: number, px = 0, py = 0) => set(zoomAt(view, factor, px, py, box, paper));

  // The listeners below outlive a render and must see the view as it is now.
  const live = useRef({ view, box, paper, place });
  useLayoutEffect(() => {
    live.current = { view, box, paper, place };
  });

  useEffect(() => {
    const element = area.current;
    if (element === null) return;
    const onWheel = (event: WheelEvent) => {
      event.preventDefault();
      const now = live.current;
      const bounds = element.getBoundingClientRect();
      const unit = event.deltaMode === WheelEvent.DOM_DELTA_LINE ? 40 : 1;
      const next = zoomAt(
        now.view,
        Math.exp(-event.deltaY * unit * 0.0016),
        event.clientX - bounds.left - bounds.width / 2,
        event.clientY - bounds.top - bounds.height / 2,
        now.box,
        now.paper,
      );
      live.current = { ...now, view: next };
      setLooking({ place: now.place, view: next });
    };
    element.addEventListener("wheel", onWheel, { passive: false });
    return () => element.removeEventListener("wheel", onWheel);
  }, []);

  // One finger or the mouse moves the sheet; two fingers zoom it.
  const pointers = useRef(new Map<number, { x: number; y: number }>());

  const handleDown = (event: PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    pointers.current.set(event.pointerId, { x: event.clientX, y: event.clientY });
  };

  const handleMove = (event: PointerEvent<HTMLDivElement>) => {
    const before = pointers.current.get(event.pointerId);
    if (before === undefined) return;
    const now = { x: event.clientX, y: event.clientY };
    const other = [...pointers.current].find(([key]) => key !== event.pointerId)?.[1];
    pointers.current.set(event.pointerId, now);
    const current = live.current;
    let next: View;
    if (other === undefined) {
      next = clamp(
        {
          zoom: current.view.zoom,
          x: current.view.x + now.x - before.x,
          y: current.view.y + now.y - before.y,
        },
        current.box,
        current.paper,
      );
    } else {
      const was = Math.hypot(before.x - other.x, before.y - other.y);
      const is = Math.hypot(now.x - other.x, now.y - other.y);
      const bounds = event.currentTarget.getBoundingClientRect();
      next = zoomAt(
        current.view,
        was > 0 ? is / was : 1,
        (now.x + other.x) / 2 - bounds.left - bounds.width / 2,
        (now.y + other.y) / 2 - bounds.top - bounds.height / 2,
        current.box,
        current.paper,
      );
    }
    live.current = { ...current, view: next };
    set(next);
  };

  const handleUp = (event: PointerEvent<HTMLDivElement>) => {
    pointers.current.delete(event.pointerId);
  };

  const handleKey = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    const pan = (x: number, y: number) =>
      set(clamp({ zoom: view.zoom, x: view.x + x, y: view.y + y }, box, paper));
    const zoomed = view.zoom > 1;
    if (event.key === "+" || event.key === "=") zoom(STEP);
    else if (event.key === "-") zoom(1 / STEP);
    else if (event.key === "0") set(FIT);
    else if (event.key === "ArrowLeft") {
      if (zoomed) pan(60, 0);
      else onStep(-1);
    } else if (event.key === "ArrowRight") {
      if (zoomed) pan(-60, 0);
      else onStep(1);
    } else if (event.key === "ArrowUp") {
      if (zoomed) pan(0, 60);
      else onStep(-1);
    } else if (event.key === "ArrowDown") {
      if (zoomed) pan(0, -60);
      else onStep(1);
    } else if (event.key === " ") onToggle();
    else if (event.key === "Enter") onLarge(!large);
    else return;
    event.preventDefault();
    event.stopPropagation();
  };

  const name = sheet === undefined ? t("Page {page}", { page: place }) : sheetNumber(sheet);
  const percent = Math.round(view.zoom * 100);

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex shrink-0 flex-wrap items-center gap-x-3 gap-y-1 px-3 py-1">
        <h3 className="m-0 flex min-w-0 flex-1 items-baseline gap-3">
          <span className="shrink-0 text-lg font-semibold tabular-nums">{name}</span>
          <span className="truncate text-ui text-text-dim">{sheet?.title ?? ""}</span>
        </h3>
        <Checkbox checked={marked} onCheckedChange={onToggle}>
          {t("Convert this sheet")}
        </Checkbox>
        <div className="flex items-center gap-1">
          <IconButton
            icon="zoom-out"
            label={t("Zoom out")}
            disabled={view.zoom <= 1}
            onClick={() => zoom(1 / STEP)}
          />
          <IconButton icon="zoom-extents" label={t("Show the whole sheet")} onClick={() => set(FIT)} />
          <IconButton icon="zoom-in" label={t("Zoom in")} onClick={() => zoom(STEP)} />
          <IconButton
            icon={large ? "close" : "zoom-window"}
            label={large ? t("Back to all sheets") : t("Show this sheet large")}
            onClick={() => onLarge(!large)}
          />
        </div>
      </div>
      {/* biome-ignore lint/a11y/useSemanticElements: a fieldset would not take the keys and the pointer. */}
      <div
        ref={area}
        role="group"
        aria-label={t("Sheet {name}, zoom {percent}%", { name, percent })}
        // biome-ignore lint/a11y/noNoninteractiveTabindex: zoom and pan are done with the keys here.
        tabIndex={0}
        data-testid="sheet-view"
        data-zoom={percent}
        onKeyDown={handleKey}
        onPointerDown={handleDown}
        onPointerMove={handleMove}
        onPointerUp={handleUp}
        onPointerCancel={handleUp}
        onDoubleClick={() => (view.zoom > 1 ? set(FIT) : zoom(STEP * STEP))}
        className={cx(
          "relative min-h-0 flex-1 touch-none select-none overflow-hidden bg-canvas",
          "outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus-ring",
          view.zoom > 1 && "cursor-grab active:cursor-grabbing",
        )}
      >
        <div
          className="absolute start-1/2 top-1/2 shadow-2xl"
          style={{
            width: paper.width,
            height: paper.height,
            transform: `translate(${view.x - paper.width / 2}px, ${view.y - paper.height / 2}px) scale(${view.zoom})`,
          }}
        >
          <SheetCanvas pixels={picture.pixels ?? thumbnail} className="size-full" />
        </div>
        {picture.failed === null ? null : (
          <p role="alert" className="absolute inset-x-0 top-2 m-0 px-4 text-center text-ui text-warn">
            {errorWords(i18n, picture.failed)}
          </p>
        )}
      </div>
      {/* Under the sheet, never over it: what is wrong with it is often exactly where a note would lie. */}
      {problem === undefined ? null : (
        <p className="m-0 max-h-12 shrink-0 overflow-auto border-t border-panel-border px-3 py-1 text-ui text-warn">
          {problem}
        </p>
      )}
    </div>
  );
}

/**
 * The large picture of the sheet in front, one at a time: asked for a moment after the size settles, and the
 * one before stays on screen until the sharper one arrives.
 */
function useLargePicture(
  reader: PdfReaderLike,
  place: number,
  side: number,
): { pixels: PdfPixels | undefined; failed: unknown } {
  const [had, setHad] = useState<{ place: number; pixels?: PdfPixels; failed: unknown }>({
    place,
    failed: null,
  });

  useEffect(() => {
    if (side === 0) return;
    const controller = new AbortController();
    const timer = setTimeout(() => {
      reader.picture(place, side, { signal: controller.signal }).then(
        (pixels) => {
          if (!controller.signal.aborted) setHad({ place, pixels, failed: null });
        },
        (e: unknown) => {
          if (!controller.signal.aborted) setHad({ place, failed: e });
        },
      );
    }, 120);
    return () => {
      clearTimeout(timer);
      controller.abort();
    };
  }, [reader, place, side]);

  const mine = had.place === place ? had : undefined;
  return { pixels: mine?.pixels, failed: mine?.failed ?? null };
}
