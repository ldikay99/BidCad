import { Slider } from "@bidcad/ui-kit";
import { useStore } from "zustand";
import { useI18n } from "../../../i18n/index.ts";
import { momentText } from "../tourData.ts";
import type { Animation } from "./animation.ts";
import type { TimelineControl } from "./control.ts";

/** The playhead as a slider, where there is no ruler. */
export function Scrubber({ animation, control }: { animation: Animation; control: TimelineControl }) {
  const { t, locale } = useI18n();
  const time = useStore(control.store, (s) => s.time);
  return (
    <Slider
      label={t("Moment of the animation")}
      valueText={t("{time} of {total}", {
        time: momentText(time, locale),
        total: momentText(animation.seconds, locale),
      })}
      min={0}
      max={Math.max(0.1, animation.seconds)}
      step={0.1}
      value={time}
      disabled={animation.seconds <= 0}
      onValueChange={(v) => void control.seek(v)}
      className="mx-2 min-w-16 flex-3"
    />
  );
}
