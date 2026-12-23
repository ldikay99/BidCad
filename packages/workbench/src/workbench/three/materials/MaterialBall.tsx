import type { MaterialPictureRequest } from "@bidcad/engine-client";
import { cx } from "@bidcad/ui-kit";
import { useEffect, useRef, useState } from "react";
import { materialPictures } from "./pictures.ts";

/** Pictures of a moving material: this many a second, and smaller. */
const MOVING_FPS = 12;
const MOVING_SIDE = 144;

let serial = 0;

/**
 * A live picture of a material in the light of a studio. It follows every change at once: a rough one
 * first, a sharp one when the hand rests.
 */
export function MaterialBall({
  material,
  shape,
  moving = false,
  busy = false,
  label,
  className,
}: {
  material: object;
  shape: MaterialPictureRequest["shape"];
  /** It changes with time. */
  moving?: boolean;
  /** A slider is held. */
  busy?: boolean;
  label: string;
  className?: string;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [key] = useState(() => `ball ${++serial}`);
  const since = useRef(performance.now());

  useEffect(() => {
    let gone = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
    const show = async (side: number) => {
      const at = performance.now();
      const time = moving ? (at - since.current) / 1000 : 0;
      const image = await materialPictures().picture(key, { material, shape, side, time });
      const c = canvas.current;
      if (image && c && !gone) {
        // The size of the picture, not of the canvas: the page scales it.
        if (c.width !== image.width) c.width = image.width;
        if (c.height !== image.height) c.height = image.height;
        const ctx = c.getContext("2d");
        ctx?.clearRect(0, 0, c.width, c.height);
        ctx?.drawImage(image, 0, 0);
      }
      image?.close();
      if (gone || !moving || still) return;
      timer = setTimeout(() => void show(side), Math.max(0, 1000 / MOVING_FPS - (performance.now() - at)));
    };
    const box = canvas.current?.clientWidth ?? 0;
    const sharp = Math.min(512, Math.round(Math.max(96, box) * Math.min(2, devicePixelRatio)));
    if (moving && !still) void show(MOVING_SIDE);
    else {
      void show(Math.min(sharp, MOVING_SIDE));
      if (!busy && sharp > MOVING_SIDE) timer = setTimeout(() => void show(sharp), 160);
    }
    return () => {
      gone = true;
      clearTimeout(timer);
    };
  }, [material, shape, moving, busy, key]);

  return <canvas ref={canvas} role="img" aria-label={label} className={cx("aspect-square", className)} />;
}
