import type { Darkroom } from "@bidcad/engine-client";
import { cx } from "@bidcad/ui-kit";
import { useEffect, useRef, useState } from "react";
import { useI18n } from "../../../i18n/index.ts";
import { type Grade, gradeText, lookName, lookOf } from "./grades.ts";

/** Longest side of a preview, twice what it takes on the screen. */
const SIDE = 176;

/** A picture made elsewhere. Without a `label` what is beside it tells what it is. */
export function Drawn({
  image,
  label,
  className,
}: {
  image: ImageBitmap | null;
  label?: string;
  className?: string;
}) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const canvas = ref.current;
    if (canvas === null || image === null || image.width === 0) return;
    canvas.width = image.width;
    canvas.height = image.height;
    canvas.getContext("2d")?.drawImage(image, 0, 0);
  }, [image]);
  return label === undefined ? (
    <span aria-hidden="true" className="contents">
      <canvas ref={ref} className={className} />
    </span>
  ) : (
    <canvas ref={ref} role="img" aria-label={label} className={className} />
  );
}

/** The picture itself with every look, small. */
function usePreviews(darkroom: Darkroom, light: number | null, names: readonly string[]) {
  const [made, setMade] = useState<{ light: number; images: ImageBitmap[] } | null>(null);
  useEffect(() => {
    if (light === null || names.length === 0) return;
    let live = true;
    const grades = names.map((look) => gradeText(look === "" ? {} : { look }));
    darkroom.small(light, grades, SIDE).then(
      (images) => {
        if (live) setMade({ light, images });
        else for (const i of images) i.close();
      },
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [darkroom, light, names]);
  useEffect(
    () => () => {
      for (const i of made?.images ?? []) i.close();
    },
    [made],
  );
  return light !== null && made !== null ? made.images : [];
}

/** The ready-made looks, each on the picture itself. */
export function LookGrid({
  darkroom,
  light,
  names,
  grade,
  onPick,
}: {
  darkroom: Darkroom;
  light: number | null;
  /** The first is "": none. */
  names: readonly string[];
  grade: Grade;
  onPick: (look: string) => void;
}) {
  const { t } = useI18n();
  const previews = usePreviews(darkroom, light, names);
  const chosen = lookOf(grade);
  return (
    <fieldset aria-label={t("Looks")} className="m-0 grid min-w-0 border-0 p-0 grid-cols-3 gap-1">
      {names.map((name, i) => (
        <button
          key={name}
          type="button"
          aria-pressed={name === chosen}
          onClick={() => onPick(name)}
          className={cx(
            "flex min-w-0 cursor-pointer flex-col gap-0.5 rounded-bc border bg-field p-0.5 text-start hover:border-accent",
            name === chosen ? "border-accent outline outline-1 outline-accent" : "border-panel-border",
          )}
        >
          {previews[i] === undefined ? null : (
            <Drawn image={previews[i]} className="h-12 w-full rounded-sm object-cover" />
          )}
          <span className="line-clamp-2 px-0.5 text-xs leading-tight text-text">
            {name === "" ? t("None") : lookName(t, name)}
          </span>
        </button>
      ))}
    </fieldset>
  );
}
