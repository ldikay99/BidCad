import { cx, IconButton, Select } from "@bidcad/ui-kit";
import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { useFocusTarget } from "../../shell/regions.ts";
import type { Tour } from "../tourData.ts";
import { tourPrefsOf } from "../tourPrefs.ts";
import type { Animation } from "./animation.ts";
import { shotAt } from "./animation.ts";
import { type Repeat, timelineOf } from "./control.ts";
import { spanOf } from "./edit.ts";
import { timelinePrefsOf } from "./prefs.ts";
import { useTimelineRegion } from "./region.ts";
import { Scrubber } from "./Scrubber.tsx";
import { clock } from "./scale.ts";
import { TimeField } from "./TimeField.tsx";
import { useWaySwitch } from "./way.ts";

const SPEEDS = [0.25, 0.5, 1, 2, 4] as const;

const DIVIDER = <span aria-hidden="true" className="mx-1 h-4 w-px shrink-0 bg-field-border" />;

/** Play, go from key to key, and how it plays: all there is of the timeline when it is small. */
export function PlayerBar({
  animation,
  tours,
  slim,
}: {
  animation: Animation;
  tours: readonly Tour[];
  slim: boolean;
}) {
  const { t, locale } = useI18n();
  const session = useEngineSession();
  const control = timelineOf(session);
  const prefs = timelinePrefsOf(session);
  const fps = useStore(tourPrefsOf(session), (s) => s.fps);
  const playing = useEngineState(
    (s) => s.view3d?.tour?.playing === true && s.view3d.tour.handle === animation.handle,
  );
  const speed = useStore(control.store, (s) => s.speed);
  const repeat = useStore(control.store, (s) => s.repeat);
  const region = useTimelineRegion();
  const closer = useFocusTarget("close:timeline");
  const look = useStore(control.store, (s) => s.look);
  const way = useWaySwitch();
  const ready = animation.seconds > 0;

  const repeatAs = (next: Repeat) => {
    const { part, marks, time } = control.store.getState();
    if (next !== "part" || part !== null) {
      control.setPlay({ repeat: next });
      return;
    }
    // What is chosen, else the shot of this moment.
    const chosen = marks.size > 1 ? spanOf(animation, marks) : null;
    const shot = shotAt(animation, time);
    control.setPlay({
      repeat: next,
      part: chosen ?? { from: shot?.from ?? 0, to: shot?.to ?? animation.seconds },
    });
  };

  return (
    <div
      role="toolbar"
      aria-label={t("Player")}
      className="flex min-h-9 shrink-0 items-center gap-0.5 border-b border-panel-border bg-chrome-alt px-1"
    >
      <div className="hidden w-32 shrink-0 @min-[44rem]:block @min-[60rem]:w-44">
        <Select
          aria-label={t("Animation")}
          value={animation.handle}
          onValueChange={(tour) => tourPrefsOf(session).setState({ tour })}
          options={tours.map((x) => ({ value: x.handle, label: x.name }))}
          className="w-full"
        />
      </div>
      <span className="flex-1" />
      <IconButton
        icon="to-start"
        label={t("To the start (Home)")}
        onClick={() => void control.seek(0)}
        className="hidden @min-[36rem]:inline-flex"
      />
      <IconButton icon="key-previous" label={t("Key before (Up)")} onClick={() => control.stepKey(-1)} />
      <IconButton
        icon="frame-back"
        label={t("One image back (Left)")}
        onClick={() => control.step(-1)}
        className="hidden @min-[48rem]:inline-flex"
      />
      <IconButton
        icon={playing ? "pause" : "play"}
        iconSize={20}
        label={playing ? t("Pause (Space)") : t("Play (Space)")}
        disabled={!ready}
        onClick={() => control.togglePlay()}
        className="w-9! bg-control! hover:bg-control-hover!"
      />
      <IconButton
        icon="frame-forward"
        label={t("One image on (Right)")}
        onClick={() => control.step(1)}
        className="hidden @min-[48rem]:inline-flex"
      />
      <IconButton icon="key-next" label={t("Key after (Down)")} onClick={() => control.stepKey(1)} />
      <IconButton
        icon="to-end"
        label={t("To the end (End)")}
        onClick={() => void control.seek(animation.seconds)}
        className="hidden @min-[36rem]:inline-flex"
      />
      <span className="ms-1.5 flex items-center gap-1.5">
        <TimeField control={control} fps={fps} />
        <span className="hidden font-mono text-ui whitespace-nowrap text-text-dim tabular-nums @min-[40rem]:inline">
          {t("/ {total}", { total: clock(animation.seconds, fps) })}
        </span>
      </span>
      {slim ? <Scrubber animation={animation} control={control} /> : <span className="flex-1" />}
      <div className="hidden w-28 shrink-0 @min-[34rem]:block">
        <Select
          aria-label={t("At the end")}
          value={repeat}
          onValueChange={(v) => repeatAs(v as Repeat)}
          options={[
            { value: "once", label: t("Play once") },
            { value: "all", label: t("Repeat all") },
            { value: "part", label: t("Repeat a part") },
          ]}
          className="w-full"
        />
      </div>
      <div className="hidden w-16 shrink-0 @min-[54rem]:block">
        <Select
          aria-label={t("Speed")}
          value={String(speed)}
          onValueChange={(v) => control.setPlay({ speed: Number(v) })}
          options={SPEEDS.map((v) => ({
            value: String(v),
            label: t("{n}×", { n: new Intl.NumberFormat(locale).format(v) }),
          }))}
          className="w-full"
        />
      </div>
      {DIVIDER}
      <IconButton
        icon="camera"
        label={
          look === "camera"
            ? t("You look through the camera. Press to see it from outside")
            : t("You see the camera from outside. Press to look through it")
        }
        aria-pressed={look === "camera"}
        onClick={() => control.look(look === "camera" ? "free" : "camera")}
        className={cx("aria-pressed:bg-control aria-pressed:text-accent")}
      />
      <IconButton
        icon="camera-way"
        label={way.shown ? t("Hide the way of the camera") : t("Show the way of the camera")}
        aria-pressed={way.shown}
        onClick={() => way.show(!way.shown)}
        className="aria-pressed:bg-control aria-pressed:text-accent"
      />
      {DIVIDER}
      <IconButton
        icon={slim ? "chevron-up" : "chevron-down"}
        label={slim ? t("Show the whole timeline") : t("Only the player")}
        aria-expanded={!slim}
        onClick={() => prefs.setState({ slim: !slim })}
      />
      <IconButton ref={closer} icon="close" label={t("Close the timeline")} onClick={region.close} />
    </div>
  );
}
