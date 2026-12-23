import { cx } from "@bidcad/ui-kit";
import { useEffect, useRef } from "react";
import { livingSwatch } from "./materials/pictures.ts";
import { isLiving, type Material, SWATCH_PIXELS, swatchOf } from "./swatch.ts";

/** A material's picture (decorative: its name is beside it). */
export function MaterialSwatch({ material, className }: { material: Material; className?: string }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const ctx = ref.current?.getContext("2d");
    if (!ctx) return;
    const draw = (picture: CanvasImageSource) => {
      ctx.clearRect(0, 0, SWATCH_PIXELS, SWATCH_PIXELS);
      ctx.drawImage(picture, 0, 0, SWATCH_PIXELS, SWATCH_PIXELS);
    };
    draw(swatchOf(material));
    if (!isLiving(material)) return;
    let gone = false;
    void livingSwatch(material).then((picture) => {
      if (picture !== null && !gone) draw(picture);
    });
    return () => {
      gone = true;
    };
  }, [material]);
  return (
    <span aria-hidden="true" className={cx("block size-14 shrink-0", className)}>
      <canvas ref={ref} width={SWATCH_PIXELS} height={SWATCH_PIXELS} className="size-full rounded-sm" />
    </span>
  );
}
