import { IconButton, Select } from "@bidcad/ui-kit";
import type { ReactNode } from "react";
import { useStore } from "zustand";
import { useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { type Animation, type CameraKey, type Change, type Ease, trackChange } from "./animation.ts";
import { timelineOf } from "./control.ts";
import { EasePicker } from "./EasePicker.tsx";
import { cameraKeys, trackKeys } from "./edit.ts";
import { channelNames, easeId } from "./names.ts";
import { Quantity } from "./Quantity.tsx";
import { clock, readClock } from "./scale.ts";

/** f-numbers a person picks by what they do. */
const BLURS = [0, 8, 4, 1.8] as const;

function Strip({ label, children }: { label: string; children: ReactNode }) {
  return (
    <section
      aria-label={label}
      className="flex min-h-8 shrink-0 items-center gap-2.5 @max-[46rem]:gap-1.5 overflow-x-auto overflow-y-hidden border-t border-panel-border bg-chrome-alt px-2 py-1"
    >
      {children}
    </section>
  );
}

const agree = <T,>(list: readonly T[], same: (a: T, b: T) => boolean = Object.is): T | null => {
  const [first] = list;
  return first !== undefined && list.every((v) => same(v, first)) ? first : null;
};

/** The numbers of what is chosen; with nothing chosen, what one can do here. */
export function Inspector({ animation, fps }: { animation: Animation; fps: number }) {
  const { t } = useI18n();
  const control = timelineOf(useEngineSession());
  const marks = useStore(control.store, (s) => s.marks);
  const error = useStore(control.store, (s) => s.error);
  const cameras = cameraKeys(animation, marks);
  const rows = trackKeys(animation, marks);
  if (error !== null) {
    return (
      <Strip label={t("Chosen keys")}>
        <p role="alert" className="text-xs text-danger">
          {error}
        </p>
      </Strip>
    );
  }
  if (cameras.length > 0) return <CameraKeys animation={animation} keys={cameras} fps={fps} />;
  const row = rows[0];
  if (row !== undefined) return <TrackKeys row={row} fps={fps} />;
  return (
    <Strip label={t("Chosen keys")}>
      <p className="truncate text-xs text-text-dim">
        {animation.keys.length < 2
          ? t("Now go to another place in the 3D view and add the next key: the camera travels between them.")
          : t("Drag a key to change when the camera gets there. K adds a key, Space plays.")}
      </p>
    </Strip>
  );
}

function CameraKeys({
  animation,
  keys,
  fps,
}: {
  animation: Animation;
  keys: readonly CameraKey[];
  fps: number;
}) {
  const { t } = useI18n();
  const control = timelineOf(useEngineSession());
  const single = keys.length === 1 ? keys[0] : undefined;
  const numbers = keys.map((k) => k.key);
  const set = (fields: Omit<Change, "do">) => void control.change([{ do: "set", keys: numbers, ...fields }]);
  const eases = keys.map((k) => k.ease);
  const ease = agree(eases, (a, b) => String(a) === String(b));
  const mixed = keys.length > 1 && eases.some((e) => String(e) !== String(eases[0]));
  const easing = (e: Ease): Change => ({
    do: "set",
    keys: numbers,
    ease: e === null || e === "hold" ? e : [...e],
  });
  const blur = agree(keys.map((k) => k.blur));
  const blurs = [
    { value: "0", label: t("All sharp") },
    { value: "8", label: t("Slightly soft") },
    { value: "4", label: t("Soft behind") },
    { value: "1.8", label: t("Very soft behind") },
  ];
  if (blur !== null && !BLURS.some((b) => b === blur)) {
    blurs.push({ value: String(blur), label: t("f/{n}", { n: blur }) });
  }
  const last = animation.keys.at(-1)?.key;
  return (
    <Strip label={t("Chosen keys")}>
      <span className="shrink-0 text-ui font-semibold">
        {single ? t("Key {n}", { n: single.key }) : t("{n} keys", { n: keys.length })}
      </span>
      {single ? (
        <Quantity
          label={t("Time")}
          value={single.time}
          step={1 / fps}
          min={0}
          show={(v) => clock(v, fps)}
          read={(text) => readClock(text, fps)}
          onKeep={(v) => void control.change([{ do: "move", keys: numbers, by: v - single.time }])}
          className="w-17!"
        />
      ) : null}
      {single && single.key === last && !animation.closed ? null : (
        <EasePicker
          value={ease}
          mixed={mixed}
          onPick={(e) => void control.change([easing(e)])}
          onDraw={(e, done) => {
            if (done === false) control.preview({ changes: [easing(e)], place: (_, time) => time });
            else if (done === null) void control.settle(false);
            else void control.change([easing(e)]).then(() => control.settle(false));
          }}
        />
      )}
      <Quantity
        label={t("Lens")}
        unit="mm"
        value={agree(keys.map((k) => k.lens))}
        step={1}
        digits={1}
        min={8}
        max={300}
        onKeep={(lens) => set({ lens })}
        className="w-15!"
      />
      <Quantity
        label={t("Wait")}
        unit="s"
        value={agree(keys.map((k) => k.pause))}
        step={0.5}
        min={0}
        max={3600}
        onKeep={(pause) => set({ pause })}
        className="w-13!"
      />
      <Quantity
        label={t("Roll")}
        unit="°"
        value={agree(keys.map((k) => k.roll))}
        step={1}
        digits={1}
        min={-180}
        max={180}
        onKeep={(roll) => set({ roll })}
        className="w-13!"
      />
      <span className="flex shrink-0 items-center gap-1.5">
        <span aria-hidden="true" className="text-xs text-text-dim @max-[46rem]:hidden">
          {t("Blur")}
        </span>
        <Select
          aria-label={t("Blur")}
          value={blur === null ? "-" : String(blur)}
          options={blur === null ? [{ value: "-", label: "–", disabled: true }, ...blurs] : blurs}
          onValueChange={(v) => set({ blur: Number(v) })}
          className="w-29!"
        />
      </span>
      {blur === null || blur > 0 ? (
        <Quantity
          label={t("Sharp at")}
          value={agree(keys.map((k) => k.focus))}
          step={0.1}
          min={0}
          onKeep={(focus) => set({ focus })}
          className="w-14!"
        />
      ) : null}
      <span className="flex-1" />
      <Remove count={keys.length} />
    </Strip>
  );
}

function Remove({ count }: { count: number }) {
  const { t } = useI18n();
  const control = timelineOf(useEngineSession());
  return (
    <span className="sticky end-0 shrink-0 bg-chrome-alt">
      <IconButton
        icon="erase"
        label={count === 1 ? t("Delete the key (Delete)") : t("Delete the keys (Delete)")}
        onClick={() => void control.removeChosen()}
      />
    </span>
  );
}

function TrackKeys({ row, fps }: { row: ReturnType<typeof trackKeys>[number]; fps: number }) {
  const { t } = useI18n();
  const control = timelineOf(useEngineSession());
  const { track, chosen } = row;
  const { name, digits } = channelNames(t)[track.channel] ?? { name: track.channel, digits: 2 };
  // Everything but the sun counts in stops, or from nothing (0) to all of it (1).
  const degrees = track.channel.startsWith("sun");
  const single = chosen.length === 1 ? chosen[0] : undefined;
  const edit = (fields: Partial<{ time: number; value: number; ease: Ease }>): Change =>
    trackChange(
      track.channel,
      track.keys.map((k) => (chosen.includes(k) ? { ...k, ...fields } : k)),
    );
  /** The same keys afterwards: they are known by their moments. */
  const at = (moments: readonly number[]) => (a: Animation) => {
    const times = new Set(moments.map((v) => v.toFixed(4)));
    const now = a.tracks.find((x) => x.channel === track.channel)?.keys ?? [];
    return new Set(now.flatMap((k, i) => (times.has(k.time.toFixed(4)) ? [`${track.channel}:${i}`] : [])));
  };
  const keep = at(chosen.map((k) => k.time));
  const eases = chosen.map((k) => k.ease);
  const mixed = eases.some((e) => easeId(e) !== easeId(eases[0] ?? null));
  return (
    <Strip label={t("Chosen keys")}>
      <span className="shrink-0 text-ui font-semibold">{name}</span>
      {single ? (
        <Quantity
          label={t("Time")}
          value={single.time}
          step={1 / fps}
          min={0}
          show={(v) => clock(v, fps)}
          read={(text) => readClock(text, fps)}
          onKeep={(time) => void control.change([edit({ time })], at([time]))}
          className="w-17!"
        />
      ) : null}
      <Quantity
        label={t("Value")}
        {...(degrees ? { unit: "°" } : {})}
        value={agree(chosen.map((k) => k.value))}
        step={degrees ? 1 : 0.1}
        digits={Math.max(1, digits)}
        onKeep={(value) => void control.change([edit({ value })], keep)}
        className="w-15!"
      />
      <EasePicker
        value={eases[0] ?? null}
        mixed={mixed}
        onPick={(ease) => void control.change([edit({ ease })], keep)}
        onDraw={(ease, done) => {
          if (done === false) control.preview({ changes: [edit({ ease })], place: (_, time) => time });
          else if (done === null) void control.settle(false);
          else void control.change([edit({ ease })], keep).then(() => control.settle(false));
        }}
      />
      <span className="flex-1" />
      <Remove count={chosen.length} />
    </Strip>
  );
}
