/** Pixels between a point and the label that names it. */
export const TIP_OFFSET = 14;

/** Pixels from the middle of a finger to a label above it. */
const FINGER = 44;

/** Pixels that stay free between a label and the edge of the view. */
const EDGE = 4;

/** Whether the canvas itself is at a point of the page, and no tool that lies over it. */
function open(x: number, y: number): boolean {
  return document.elementFromPoint(x, y) instanceof HTMLCanvasElement;
}

/**
 * Puts a label beside the pointer where the view is free: below it on the right, else on its left, else
 * above it. The view is the label's parent; what lies over it (tools, palettes) is not covered as long as
 * there is another side. `finger`: a finger is there and would cover it, so it goes higher.
 */
export function placeTip(tip: HTMLElement, at: { x: number; y: number }, finger = false): void {
  const view = tip.parentElement?.getBoundingClientRect();
  if (view === undefined) return;
  const { width, height } = tip.getBoundingClientRect();
  const [right, below] = [at.x + TIP_OFFSET, at.y + TIP_OFFSET];
  const [left, above] = [at.x - TIP_OFFSET - width, at.y - (finger ? FINGER : TIP_OFFSET) - height];
  const middle = { x: at.x - width / 2, y: above };
  const sides = [
    ...(finger ? [middle, { x: right, y: above }, { x: left, y: above }] : []),
    { x: right, y: below },
    { x: left, y: below },
    { x: right, y: above },
    { x: left, y: above },
  ];
  const inside = sides.filter(
    ({ x, y }) =>
      x >= EDGE && y >= EDGE && x + width <= view.width - EDGE && y + height <= view.height - EDGE,
  );
  const free = inside.find(({ x, y }) =>
    [0, width / 2, width].every((dx) =>
      [0, height].every((dy) => open(view.left + x + dx, view.top + y + dy)),
    ),
  );
  const { x, y } = free ?? inside[0] ?? { x: right, y: below };
  // A view smaller than the label shows its beginning.
  tip.style.left = `${Math.max(EDGE, Math.min(x, view.width - EDGE - width))}px`;
  tip.style.top = `${Math.max(EDGE, Math.min(y, view.height - EDGE - height))}px`;
}
