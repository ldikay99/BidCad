import { estimateRender3d } from "@bidcad/engine-client";
import { useEffect, useState } from "react";
import { useI18n } from "../../i18n/index.ts";
import { longTime } from "./tourVideos.ts";

/** The choices settle this long before the computer is tried again. */
const PAUSE = 400;
/** From here on people leave a picture alone, ms. */
const LONG = 5 * 60_000;

/**
 * Roughly how long the pictures will take with the processor, told before they start. Only the
 * processor gives numbers beforehand: with the graphics card this is not shown.
 */
export function RenderTime({
  width,
  height,
  samples,
  pictures,
  estimate = estimateRender3d,
}: {
  width: number;
  height: number;
  samples: number;
  pictures: number;
  /** For tests. */
  estimate?: typeof estimateRender3d;
}) {
  const { t, locale } = useI18n();
  const [known, setKnown] = useState<{ key: string; ms: number } | null>(null);
  const key = `${width} ${height} ${samples}`;
  useEffect(() => {
    let live = true;
    const timer = setTimeout(() => {
      estimate({ width, height, samples }).then(
        (e) => {
          if (live) setKnown({ key: `${width} ${height} ${samples}`, ms: e.totalMs });
        },
        // Without a number nothing is promised; the picture itself says what fails.
        () => undefined,
      );
    }, PAUSE);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [width, height, samples, estimate]);
  if (pictures === 0 || known === null || known.key !== key) return null;
  return (
    <p role="status" className="text-xs text-text-dim">
      {t("It will take about {time} with the processor.", { time: longTime(known.ms * pictures, locale) })}
      {known.ms * pictures > LONG ? ` ${t("Keep this page open until it is ready.")}` : null}
    </p>
  );
}
