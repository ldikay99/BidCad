// Whether what lies over the drawing keeps clear of everything else that does.
import type { Page } from "@playwright/test";

/** The controls and boxes over the canvas that lie on each other: `one / other: width x height`. */
export async function overlaps(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const canvas = document.getElementById("bc-canvas");
    if (canvas === null) return ["no canvas"];
    const view = canvas.getBoundingClientRect();
    const what =
      "button, [role=radio], [role=toolbar], [role=group], [role=radiogroup], section, output, [data-testid=view-cube], [data-testid=camera-picture]";
    /** What is seen of it: a strip that scrolls hides the rest. */
    const part = (e: Element) => {
      let { left, right, top, bottom } = e.getBoundingClientRect();
      for (let p = e.parentElement; p !== null; p = p.parentElement) {
        if (getComputedStyle(p).overflow === "visible") continue;
        const r = p.getBoundingClientRect();
        left = Math.max(left, r.left);
        right = Math.min(right, r.right);
        top = Math.max(top, r.top);
        bottom = Math.min(bottom, r.bottom);
      }
      return { left, right, top, bottom };
    };
    const all = [...document.querySelectorAll<HTMLElement>(what)].flatMap((e) => {
      const r = part(e);
      const inside =
        r.left >= view.left && r.right <= view.right && r.top >= view.top && r.bottom <= view.bottom;
      const seen =
        r.right - r.left > 4 && r.bottom - r.top > 4 && getComputedStyle(e).visibility === "visible";
      return inside && seen && !e.contains(canvas) ? [{ e, r }] : [];
    });
    const name = (e: Element) =>
      e.getAttribute("aria-label") ??
      e.getAttribute("data-testid") ??
      e.textContent?.slice(0, 30) ??
      e.tagName;
    if (all.length < 20) return [`only ${all.length} controls found`];
    return all.flatMap((a, i) =>
      all.slice(i + 1).flatMap((b) => {
        if (a.e.contains(b.e) || b.e.contains(a.e)) return [];
        // The button that puts the cube away stands in the empty corner of its box.
        if (a.e.dataset.testid === "view-cube" && a.e.parentElement === b.e.parentElement) return [];
        const x = Math.min(a.r.right, b.r.right) - Math.max(a.r.left, b.r.left);
        const y = Math.min(a.r.bottom, b.r.bottom) - Math.max(a.r.top, b.r.top);
        return x > 1 && y > 1 ? [`${name(a.e)} / ${name(b.e)}: ${Math.round(x)} x ${Math.round(y)}`] : [];
      }),
    );
  });
}
