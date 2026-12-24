import { cx } from "@bidcad/ui-kit";
import { useLayoutEffect, useRef } from "react";
import type { PdfPixels } from "./contract.ts";

/** The pixels of a sheet's picture, at any size the box gives them. */
export function SheetCanvas({ pixels, className }: { pixels: PdfPixels | undefined; className?: string }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useLayoutEffect(() => {
    const canvas = ref.current;
    if (canvas === null || pixels === undefined) return;
    canvas.width = pixels.width;
    canvas.height = pixels.height;
    canvas.getContext("2d")?.putImageData(new ImageData(pixels.rgba, pixels.width, pixels.height), 0, 0);
  }, [pixels]);
  return (
    // biome-ignore lint/a11y/noAriaHiddenOnFocusable: a canvas takes no focus; its sheet names it.
    <canvas
      ref={ref}
      aria-hidden="true"
      data-drawn={pixels === undefined ? undefined : ""}
      className={cx("object-contain", pixels === undefined && "invisible", className)}
    />
  );
}
