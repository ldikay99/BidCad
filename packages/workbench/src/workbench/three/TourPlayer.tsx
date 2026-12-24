import { Checkbox, IconButton, Select, Slider } from "@bidcad/ui-kit";
import { useState } from "react";
import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { goAhead, usePlaying, usePut } from "./ahead.ts";
import { askTour, momentText, type Tour } from "./tourData.ts";

const SPEEDS = [0.5, 1, 2, 4] as const;
/** Steps of the scrubber, seconds. */
const STEP = 0.1;

/** Play, pause and scrub a tour in the 3D view. */
export function TourPlayer({ tour }: { tour: Tour }) {
  const { t, locale } = useI18n();
  const session = useEngineSession();
  const shown = useEngineState((s) => (s.view3d?.tour?.handle === tour.handle ? s.view3d.tour : null));
  const at = useStore(session.camera, (s) => s.camera?.tourTime ?? null);
  const [speed, setSpeed] = useState(1);
  const [repeat, setRepeat] = useState(false);
  const playing = usePlaying(tour.handle);
  const put = usePut(tour.handle);
  const time = put ?? (shown === null || at === null ? 0 : Math.min(at, tour.seconds));
  const ready = tour.seconds > 0;
  const ask = (params: {
    action: "play" | "pause" | "seek";
    time?: number;
    speed?: number;
    repeat?: boolean;
  }) =>
    void goAhead(
      session,
      { tour: tour.handle, playing: params.action === "play", time: params.time ?? null },
      async () => (await askTour(session, { tour: tour.handle, ...params })) !== null,
    );
  return (
    <section aria-label={t("Playback")} className="flex flex-col gap-1">
      <div className="flex items-center gap-2">
        <IconButton
          icon={playing ? "pause" : "play"}
          label={playing ? t("Pause") : t("Play")}
          disabled={!ready}
          onClick={() => ask(playing ? { action: "pause" } : { action: "play", speed, repeat })}
        />
        <Slider
          label={t("Moment of the tour")}
          valueText={t("{time} of {total}", {
            time: momentText(time, locale),
            total: momentText(tour.seconds, locale),
          })}
          min={0}
          max={Math.max(STEP, tour.seconds)}
          step={STEP}
          value={time}
          disabled={!ready}
          onValueChange={(v) => ask({ action: "seek", time: v })}
          className="min-w-0 flex-1"
        />
        <span aria-hidden="true" className="shrink-0 text-xs text-text-dim tabular-nums">
          {t("{time} / {total}", { time: momentText(time, locale), total: momentText(tour.seconds, locale) })}
        </span>
      </div>
      <div className="flex items-center justify-between gap-3">
        <Checkbox
          checked={repeat}
          onCheckedChange={(v) => {
            setRepeat(v === true);
            if (playing) ask({ action: "play", speed, repeat: v === true });
          }}
        >
          {t("Repeat")}
        </Checkbox>
        <div className="w-24 shrink-0">
          <Select
            aria-label={t("Speed")}
            value={String(speed)}
            onValueChange={(v) => {
              setSpeed(Number(v));
              if (playing) ask({ action: "play", speed: Number(v), repeat });
            }}
            options={SPEEDS.map((v) => ({
              value: String(v),
              label: t("{n}×", { n: new Intl.NumberFormat(locale).format(v) }),
            }))}
          />
        </div>
      </div>
      {ready ? null : (
        <p className="text-xs text-text-dim">
          {t("Go to another place in the 3D view and add it as the next stop.")}
        </p>
      )}
    </section>
  );
}
