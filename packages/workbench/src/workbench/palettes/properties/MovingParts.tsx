import type { JsonValue } from "@bidcad/engine-client";
import { Button, Slider } from "@bidcad/ui-kit";
import { useEffect, useState } from "react";
import { useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { asArray, asObject, num, str } from "../../dialogs/common/json.ts";
import { partName } from "../../three/partNames.ts";
import { FieldRow, SelectField } from "./fields.tsx";
import type { ModelObject } from "./useModelObjects.ts";

/** A part of an object that opens or is switched, as `model3d.parts` has it. */
interface MovingPart {
  object: string;
  part: number;
  name: string;
  /** "leaf", "drawer", "lamp"... */
  kind: string;
  /** The door or window of a wall it belongs to, from 1; 0 for other objects. */
  opening: number;
  mark: string;
  share: number;
  least: number;
}

/** It is switched on and off, not opened. */
const switched = (p: MovingPart) => p.kind === "lamp" || p.kind === "screen";

/** With more of them the sliders would hide everything else. */
const MOST = 40;

function partsOf(value: JsonValue | undefined): MovingPart[] {
  return asArray(asObject(value).objects).flatMap((item) => {
    const o = asObject(item);
    return asArray(o.parts).map((v) => {
      const p = asObject(v);
      return {
        object: str(o.object),
        part: num(p.part, 0),
        name: str(p.name),
        kind: str(p.kind),
        opening: p.opening === undefined ? 0 : num(p.opening, 0) + 1,
        mark: str(p.mark),
        share: num(p.share, 0),
        least: num(p.least, 0),
      };
    });
  });
}

type Run = (command: string, params: { [key: string]: JsonValue }) => Promise<string | null>;

/**
 * What opens in the selection: a slider for each part, and all of it at once, also for the room or the storey
 * the selection is in. `level`: the storey of the selection.
 */
export function MovingParts({
  objects,
  level,
  run,
}: {
  objects: readonly ModelObject[];
  level: string | null;
  run: Run;
}) {
  const { t } = useI18n();
  const session = useEngineSession();
  const [parts, setParts] = useState<readonly MovingPart[]>([]);
  const [where, setWhere] = useState("selection");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let current = true;
    session
      .runCommand("model3d.parts", { handles: objects.map((o) => o.handle), limit: MOST })
      .then((v) => partsOf(v))
      .catch(() => [])
      .then((list) => {
        if (current) setParts(list);
      });
    return () => {
      current = false;
    };
  }, [session, objects]);

  const one = objects.length === 1 ? objects[0] : undefined;
  const room = one?.category === "floor" ? one : undefined;
  const places = [
    ...(parts.length > 0 ? [{ value: "selection", label: t("The selection") }] : []),
    ...(room === undefined ? [] : [{ value: "room", label: t("This room") }]),
    ...(level === null || level === ""
      ? []
      : [{ value: "level", label: t("The storey {name}", { name: level }) }]),
  ];
  // Nothing opens in it: only a floor offers its room.
  if (parts.length === 0 && room === undefined) return null;
  const chosen = places.find((p) => p.value === where) ?? places[0];
  const all = (share: number) => {
    const area: { [key: string]: JsonValue } =
      chosen?.value === "room"
        ? { room: room?.handle ?? "" }
        : chosen?.value === "level"
          ? { level: level ?? "" }
          : { handles: objects.map((o) => o.handle) };
    void run("model3d.open", { ...area, share }).then(setError);
  };
  const lights = (share: number) => {
    const area = chosen?.value === "room" ? { room: room?.handle ?? "" } : { level: level ?? "" };
    void run("model3d.open", { ...area, what: "lamps", share }).then(setError);
  };
  const many = new Set(parts.map((p) => p.opening)).size > 1;
  // Of a lamp there is nothing to open.
  const opens = chosen?.value !== "selection" || parts.some((p) => !switched(p));
  return (
    <section className="mt-3" aria-label={t("Opens and closes")}>
      <h3 className="mb-1 border-b border-panel-border pb-px text-xs font-semibold text-text-dim">
        {t("Opens and closes")}
      </h3>
      {one === undefined
        ? null
        : parts.slice(0, MOST).map((p) => {
            const name = partName(t, p.name);
            const whose = p.mark !== "" ? p.mark : many ? String(p.opening) : "";
            return (
              <Part
                key={`${p.object}-${p.part}`}
                part={p}
                label={whose === "" ? name : `${name} · ${whose}`}
                run={run}
                onError={setError}
              />
            );
          })}
      {chosen !== undefined && places.length > 1 ? (
        <SelectField
          label={t("All of it in")}
          value={chosen.value}
          varies={false}
          options={places}
          onCommit={async (v) => {
            setWhere(v);
            return null;
          }}
        />
      ) : null}
      {opens ? (
        <div className="flex gap-1 py-0.5">
          <Button onClick={() => all(1)}>{t("Open all")}</Button>
          <Button onClick={() => all(0)}>{t("Close all")}</Button>
        </div>
      ) : null}
      {chosen === undefined || chosen.value === "selection" ? null : (
        <FieldRow label={t("Lamps")}>
          <div className="flex gap-1">
            <Button onClick={() => lights(1)}>{t("Switch on")}</Button>
            <Button onClick={() => lights(0)}>{t("Switch off")}</Button>
          </div>
        </FieldRow>
      )}
      {error === null ? null : (
        <p role="alert" className="text-xs text-danger">
          {error}
        </p>
      )}
    </section>
  );
}

/** One part: the drawing follows when the slider is let go, so a drag is one step to undo. */
function Part({
  part,
  label,
  run,
  onError,
}: {
  part: MovingPart;
  label: string;
  run: Run;
  onError: (e: string | null) => void;
}) {
  const { t, locale } = useI18n();
  const [draft, setDraft] = useState<number | null>(null);
  // The engine told the parts anew: what it says counts, also when it is the value from before (opened and
  // closed again at once).
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new `part` is the trigger.
  useEffect(() => setDraft(null), [part]);
  const set = (share: number) => {
    setDraft(share);
    void run("model3d.open", { object: part.object, part: part.part, share }).then((refused) => {
      onError(refused);
      if (refused !== null) setDraft(null);
    });
  };
  if (switched(part)) {
    const on = part.share !== 0;
    return (
      <FieldRow label={label}>
        <Button aria-pressed={on} onClick={() => set(on ? 0 : 1)}>
          {on ? t("Switch off") : t("Switch on")}
        </Button>
      </FieldRow>
    );
  }
  const value = draft ?? part.share;
  const text = new Intl.NumberFormat(locale, { style: "percent", maximumFractionDigits: 0 }).format(value);
  return (
    <FieldRow label={label}>
      <div className="flex items-center gap-1.5">
        <Slider
          className="flex-1"
          label={t("How far open: {name}", { name: label })}
          valueText={text}
          min={part.least}
          max={1}
          step={0.05}
          value={value}
          onValueChange={setDraft}
          onValueCommit={set}
        />
        <span className="w-10 text-end text-xs text-text-dim tabular-nums">{text}</span>
      </div>
    </FieldRow>
  );
}
