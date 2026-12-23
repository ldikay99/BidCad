import type { View3dInfo, View3dOptions } from "@bidcad/protocol";
import { Checkbox, Field, Slider } from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { type EngineSession, useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { errorText } from "../dialogs/common/errors.ts";
import { asObject, num, str } from "../dialogs/common/json.ts";
import { NumberInput } from "../dialogs/common/NumberInput.tsx";
import { useEngineLoad } from "../dialogs/common/useEngineLoad.ts";
import { view3dRequest } from "./actions.ts";
import { loadScene, type SceneSettings } from "./queries.ts";
import { DEFAULT_PLACE, dateText, dayName, type SunPlace, timeText } from "./sun.ts";
import { ToolPopover } from "./ToolPopover.tsx";

/** The last place and time each workbench used. */
const places = new WeakMap<EngineSession, SunPlace>();

function SunSettings({ view, settings }: { view: View3dInfo; settings: SceneSettings }) {
  const { t, locale } = useI18n();
  const session = useEngineSession();
  const [place, setPlace] = useState<SunPlace>(() => places.get(session) ?? DEFAULT_PLACE);
  const [on, setOn] = useState(settings.sun);
  const [message, setMessage] = useState<string | null>(null);
  const latitudeId = useId();
  const longitudeId = useId();
  const options = view.options;
  // Shadows and brightness are those of the drawn picture: the traced one has its own light.
  const drawn = view.mode === "materials";
  const lit = drawn || view.mode === "rendered";
  const setOptions = (patch: Partial<View3dOptions>) =>
    void view3dRequest(session, "view3d.options", { ...options, ...patch });

  /** Places the sun for this date, time and place (one `sun` command). */
  const place3d = async (next: SunPlace) => {
    places.set(session, next);
    try {
      const answer = asObject(
        await session.runCommand("sun", {
          date: dateText(next.day),
          time: timeText(next.minutes),
          latitude: next.latitude,
          longitude: next.longitude,
          on: true,
        }),
      );
      setOn(true);
      setMessage(str(answer.message) || sunText(num(answer.altitude, 0)));
    } catch (e) {
      setMessage(errorText(e));
    }
  };
  const sunText = (altitude: number) =>
    t("The sun is {n}° above the horizon.", {
      n: new Intl.NumberFormat(locale).format(Math.round(altitude)),
    });
  const move = (patch: Partial<SunPlace>) => setPlace((p) => ({ ...p, ...patch }));
  const commit = (patch: Partial<SunPlace>) => void place3d({ ...place, ...patch });

  return (
    <div className="flex flex-col gap-3">
      {lit ? null : (
        <p className="text-xs text-text-dim">{t("The sun shows in the modes Materials and Rendered.")}</p>
      )}
      <div className="grid grid-cols-2 gap-1">
        {drawn ? (
          <>
            <Checkbox checked={options.shadows} onCheckedChange={(v) => setOptions({ shadows: v === true })}>
              {t("Shadows")}
            </Checkbox>
            <Checkbox
              checked={options.contactShading}
              onCheckedChange={(v) => setOptions({ contactShading: v === true })}
            >
              {t("Soft corners")}
            </Checkbox>
            <Checkbox checked={options.ground} onCheckedChange={(v) => setOptions({ ground: v === true })}>
              {t("Ground")}
            </Checkbox>
          </>
        ) : null}
        {view.mode === "rendered" ? null : (
          <Checkbox checked={options.grid} onCheckedChange={(v) => setOptions({ grid: v === true })}>
            {t("Grid")}
          </Checkbox>
        )}
      </div>
      {drawn ? (
        <div className="flex flex-col">
          <span className="text-xs text-text-dim">{t("Brightness")}</span>
          <Slider
            label={t("Brightness")}
            min={-4}
            max={4}
            step={0.25}
            value={options.exposure}
            valueText={t("{n} stops", { n: new Intl.NumberFormat(locale).format(options.exposure) })}
            onValueChange={(exposure) => setOptions({ exposure })}
          />
        </div>
      ) : null}
      <Checkbox
        checked={on}
        onCheckedChange={(v) => {
          setOn(v === true);
          void session.executeCommand("sun", { on: v === true });
        }}
      >
        {t("Sunlight")}
      </Checkbox>
      <div className="flex flex-col">
        <span className="text-xs text-text-dim">{t("Date: {day}", { day: dayName(place.day, locale) })}</span>
        <Slider
          label={t("Day of the year")}
          min={1}
          max={365}
          value={place.day}
          valueText={dayName(place.day, locale)}
          onValueChange={(day) => move({ day })}
          onValueCommit={(day) => commit({ day })}
        />
        <span className="text-xs text-text-dim">{t("Time: {time}", { time: timeText(place.minutes) })}</span>
        <Slider
          label={t("Time of day")}
          min={0}
          max={24 * 60 - 15}
          step={15}
          value={place.minutes}
          valueText={timeText(place.minutes)}
          onValueChange={(minutes) => move({ minutes })}
          onValueCommit={(minutes) => commit({ minutes })}
        />
      </div>
      <Field label={t("Latitude")} htmlFor={latitudeId}>
        <NumberInput
          id={latitudeId}
          min={-90}
          max={90}
          value={place.latitude}
          onValueChange={(latitude) => commit({ latitude })}
        />
      </Field>
      <Field label={t("Longitude")} htmlFor={longitudeId}>
        <NumberInput
          id={longitudeId}
          min={-180}
          max={180}
          value={place.longitude}
          onValueChange={(longitude) => commit({ longitude })}
        />
      </Field>
      {message === null ? null : (
        <p role="status" className="text-xs text-text-dim">
          {message}
        </p>
      )}
    </div>
  );
}

function SunContent() {
  const { t } = useI18n();
  const view = useEngineState((s) => s.view3d);
  const { state } = useEngineLoad(loadScene);
  if (view === null || state.status !== "ready") {
    return (
      <p role={state.status === "error" ? "alert" : "status"} className="text-ui text-text-dim">
        {state.status === "error" ? state.message : t("Loading…")}
      </p>
    );
  }
  return <SunSettings view={view} settings={state.data.settings} />;
}

export function SunPopover() {
  const { t } = useI18n();
  return (
    <ToolPopover icon="sun-path" label={t("Sun and shadows")} wide>
      {() => <SunContent />}
    </ToolPopover>
  );
}
