/**
 * The page scroll lock of the modal surfaces (dialogs, sheets, modal drawers).
 *
 * Radix locks the page through `react-remove-scroll`, which injects a `<style>` element into `<head>`; a host
 * that sends `style-src 'self'` without `'unsafe-inline'` blocks that element and reports a violation. This
 * lock writes to `document.body.style` instead (the CSSOM, which `style-src` does not govern), counts the
 * surfaces that hold it and restores what the page had when the last one lets go.
 */
let holders = 0;
let saved: { overflow: string; paddingRight: string } | null = null;

/** Locks the page's scroll; the returned function releases this hold (calling it twice is harmless). */
export function lockPageScroll(): () => void {
  const { body, documentElement } = document;
  if (holders === 0) {
    saved = { overflow: body.style.overflow, paddingRight: body.style.paddingRight };
    // The scrollbar's width, so the page does not shift sideways when the bar disappears.
    const bar = window.innerWidth - documentElement.clientWidth;
    if (bar > 0) body.style.paddingRight = `calc(${getComputedStyle(body).paddingRight} + ${bar}px)`;
    body.style.overflow = "hidden";
    body.setAttribute("data-bc-scroll-locked", "");
  }
  holders += 1;
  let released = false;
  return () => {
    if (released) return;
    released = true;
    holders -= 1;
    if (holders > 0 || saved === null) return;
    body.style.overflow = saved.overflow;
    body.style.paddingRight = saved.paddingRight;
    body.removeAttribute("data-bc-scroll-locked");
    saved = null;
  };
}
