import { cx } from "@bidcad/ui-kit";
import { useEffect, useRef } from "react";
import { type Material, SWATCH_PIXELS, swatchOf } from "./swatch.ts";

/** A material's picture (decorative: its name is beside it). */
export function MaterialSwatch({ material, className }: { material: Material; className?: string }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const ctx = ref.current?.getContext("2d");
    if (!ctx) return;
    ctx.clearRect(0, 0, SWATCH_PIXELS, SWATCH_PIXELS);
    ctx.drawImage(swatchOf(material), 0, 0);
  }, [material]);
  return (
    <span aria-hidden="true" className={cx("block size-14 shrink-0", className)}>
      <canvas ref={ref} width={SWATCH_PIXELS} height={SWATCH_PIXELS} className="size-full rounded-sm" />
    </span>
  );
}
