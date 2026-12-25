import { type RefObject, useLayoutEffect, useState } from "react";

/**
 * Which of the tools stay in one row of `room` pixels, by their widths, when the others go behind a button of
 * `more` pixels: the ones in use first, then as many as fit in their order. All of them where all fit.
 */
export function inOneRow(
  tools: readonly { width: number; used: boolean }[],
  room: number,
  gap: number,
  more: number,
): boolean[] {
  const wide = (w: number) => (w > 0 ? w + gap : 0);
  if (tools.reduce((sum, x) => sum + wide(x.width), -gap) <= room) return tools.map(() => true);
  let left = room - more - tools.reduce((sum, x) => sum + (x.used ? wide(x.width) : 0), 0);
  let full = false;
  return tools.map((x) => {
    if (x.used) return true;
    // Nothing further on takes the place of one that did not fit.
    full ||= wide(x.width) > left;
    if (!full) left -= wide(x.width);
    return !full;
  });
}

/** How many rows they take when each row gets as many as fit in it. */
export function rowsOf(widths: readonly number[], room: number, gap: number): number {
  let [rows, left] = [1, room];
  for (const w of widths) {
    if (w <= 0) continue;
    if (w > left && left < room) [rows, left] = [rows + 1, room];
    left -= w + gap;
  }
  return rows;
}

const IN_USE = '[aria-pressed="true"], [aria-expanded="true"], [role="radiogroup"]';

/**
 * Keeps the children of `bar` marked with `data-tool` in one row while `on`: answers with the numbers of those
 * that have no room. These stay laid out but out of sight, and so does the button marked `data-more` while
 * nothing is behind it, so that they can be measured. Where `most` rows are enough for all of them nothing goes
 * out of sight: a second row is better than a button nobody finds.
 */
export function useOneRow(bar: RefObject<HTMLElement | null>, on: boolean, most = 1): ReadonlySet<string> {
  const [over, setOver] = useState("");
  useLayoutEffect(() => {
    const el = bar.current;
    const around = el?.parentElement?.parentElement;
    if (!on || !el || !around) {
      setOver("");
      return;
    }
    // What stands in the row beside the bar, as the button that puts it away does in a low view.
    const beside = [...(el.parentElement?.children ?? [])].filter((x) => x !== el) as HTMLElement[];
    const measure = () => {
      const tools = [...el.querySelectorAll<HTMLElement>(":scope > [data-tool]")];
      const [outer, inner] = [getComputedStyle(around), getComputedStyle(el)];
      const px = (v: string) => Number.parseFloat(v) || 0;
      const edges = el.offsetWidth - el.clientWidth + px(inner.paddingLeft) + px(inner.paddingRight);
      const row = px(getComputedStyle(el.parentElement ?? el).columnGap);
      const taken = beside
        .filter((x) => getComputedStyle(x).position !== "absolute")
        .reduce((sum, x) => sum + x.offsetWidth + row, 0);
      const room = around.clientWidth - px(outer.paddingLeft) - px(outer.paddingRight) - edges - taken;
      const gap = px(inner.columnGap);
      if (
        rowsOf(
          tools.map((x) => x.offsetWidth),
          room,
          gap,
        ) <= most
      ) {
        setOver("");
        return;
      }
      const fit = inOneRow(
        tools.map((x) => ({
          width: x.offsetWidth,
          used: x.querySelector(IN_USE) !== null || x.contains(document.activeElement),
        })),
        room,
        gap,
        el.querySelector<HTMLElement>(":scope > [data-more]")?.offsetWidth ?? 0,
      );
      setOver(tools.flatMap((x, i) => (fit[i] ? [] : [x.dataset.tool ?? ""])).join(" "));
    };
    measure();
    const sizes = new ResizeObserver(measure);
    sizes.observe(around);
    for (const x of beside) sizes.observe(x);
    for (const x of el.querySelectorAll(":scope > [data-tool]")) sizes.observe(x);
    const uses = new MutationObserver(measure);
    uses.observe(el, { subtree: true, attributeFilter: ["aria-pressed", "aria-expanded"] });
    return () => {
      sizes.disconnect();
      uses.disconnect();
    };
  }, [bar, on, most]);
  return new Set(over === "" ? [] : over.split(" "));
}
