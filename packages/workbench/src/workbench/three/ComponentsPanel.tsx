import type { JsonValue } from "@bidcad/engine-client";
import { Button, Field, Input, Select } from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { type EngineSession, useEngineSession } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { errorText } from "../dialogs/common/errors.ts";
import { asArray, asObject, num, str } from "../dialogs/common/json.ts";
import { NumberInput } from "../dialogs/common/NumberInput.tsx";
import { useEngineLoad } from "../dialogs/common/useEngineLoad.ts";
import { componentNames, groupNames } from "./componentNames.ts";
import { componentOption } from "./componentOptions.ts";
import { COMPONENT_DRAG } from "./drop.ts";
import { lengthText, metres, units } from "./lengths.ts";
import { Panel3d } from "./PanelFrame3d.tsx";
import { PlanSymbol } from "./PlanSymbol.tsx";
import { placeComponent, type Size } from "./placing.ts";
import { loadScene } from "./queries.ts";

export interface LibraryComponent {
  id: string;
  name: string;
  group: string;
  size: readonly [number, number, number];
  /** Every number it takes, with its usual value. */
  params: Readonly<Record<string, number>>;
}

export function libraryOf(value: JsonValue | undefined): LibraryComponent[] {
  return asArray(asObject(value).components).map((c) => {
    const o = asObject(c);
    const size = asArray(o.size);
    return {
      id: str(o.id),
      name: str(o.name),
      group: str(o.group),
      size: [num(size[0], 1), num(size[1], 1), num(size[2], 1)],
      params: Object.fromEntries(Object.entries(asObject(o.params)).map(([k, v]) => [k, num(v, 0)])),
    };
  });
}

/** The words typed must all be found in the name (in the person's language or English), id or group. */
export function matches(words: string, texts: readonly string[]): boolean {
  const haystack = texts.join(" ").toLocaleLowerCase();
  return words
    .toLocaleLowerCase()
    .split(/\s+/)
    .every((w) => haystack.includes(w));
}

async function loadLibrary(session: EngineSession) {
  const [library, scene] = await Promise.all([
    session.runCommand("model3d.components", {}),
    loadScene(session),
  ]);
  return { components: libraryOf(library), metresPerUnit: scene.metresPerUnit };
}

/** The component library: search, pick one, edit its size and place it in the drawing. */
export default function ComponentsPanel() {
  const { t, locale } = useI18n();
  const session = useEngineSession();
  const names = componentNames(t);
  const groups = groupNames(t);
  const { state } = useEngineLoad(loadLibrary);
  const [search, setSearch] = useState("");
  const [group, setGroup] = useState("all");
  const [chosen, setChosen] = useState<string | null>(null);
  const [size, setSize] = useState<Size | null>(null);
  const [options, setOptions] = useState<Readonly<Record<string, number>>>({});
  const [error, setError] = useState<string | null>(null);
  const searchId = useId();
  const widthId = useId();
  const depthId = useId();
  const heightId = useId();
  const title = t("Components");

  if (state.status !== "ready") {
    return (
      <Panel3d title={title}>
        <p role={state.status === "error" ? "alert" : "status"} className="p-3 text-text-dim">
          {state.status === "loading" ? t("Loading…") : state.message}
        </p>
      </Panel3d>
    );
  }
  const { components, metresPerUnit } = state.data;
  const shown = components.filter(
    (c) =>
      (group === "all" || c.group === group) &&
      matches(search, [names[c.id] ?? c.name, c.name, c.id, groups[c.group] ?? c.group, c.group]),
  );
  const present = [...new Set(components.map((c) => c.group))];
  const current = components.find((c) => c.id === chosen);
  const text = (v: number) => lengthText(v, metresPerUnit, locale);
  const choose = (c: LibraryComponent) => {
    setChosen(c.id);
    setSize(null);
    setOptions({});
    setError(null);
  };
  const place = (c: LibraryComponent, at?: { x: number; y: number }) => {
    setError(null);
    // A narrow window's sheet would cover where to tap.
    if (window.matchMedia("(width < 40rem)").matches) session.three.setState({ panel: null });
    const own = c.id === chosen;
    placeComponent(session, c.id, own ? size : null, own ? options : {}, at).catch((e: unknown) =>
      setError(errorText(e)),
    );
  };
  const edit = (patch: Partial<Record<keyof Size, number>>) => {
    if (current === undefined) return;
    const [width, depth, height] = current.size;
    const base = size ?? { width, depth, height };
    const next = { ...base };
    for (const [key, value] of Object.entries(patch) as [keyof Size, number][]) {
      next[key] = units(value, metresPerUnit);
    }
    setSize(next);
  };

  return (
    <Panel3d
      title={title}
      tall={current !== undefined}
      footer={
        current === undefined ? (
          <p className="text-xs text-text-dim">
            {t("Choose a component to place it, or drag it onto the drawing.")}
          </p>
        ) : (
          <div className="flex flex-col gap-1">
            <p className="truncate font-semibold">{names[current.id] ?? current.name}</p>
            {(
              [
                [widthId, "width", t("Width (m)"), 0],
                [depthId, "depth", t("Depth (m)"), 1],
                [heightId, "height", t("Height (m)"), 2],
              ] as const
            ).map(([id, key, label, i]) => (
              <Field key={key} label={label} htmlFor={id}>
                <NumberInput
                  id={id}
                  min={0.01}
                  max={1000}
                  value={Math.round(metres(size?.[key] ?? current.size[i] ?? 1, metresPerUnit) * 1000) / 1000}
                  onValueChange={(v) => edit({ [key]: v })}
                />
              </Field>
            ))}
            {Object.entries(current.params).map(([param, usual]) => {
              const option = componentOption(t, current.id, param);
              if (option?.words === undefined) return null;
              return (
                <Field key={param} label={option.label}>
                  <Select
                    aria-label={option.label}
                    value={String(options[param] ?? usual)}
                    onValueChange={(v) => setOptions({ ...options, [param]: Number(v) })}
                    options={option.words.map((label, i) => ({ value: String(i), label }))}
                  />
                </Field>
              );
            })}
            <Button variant="primary" onClick={() => place(current)}>
              {t("Place in the drawing")}
            </Button>
            <p className="text-xs text-text-dim">{t("Then click where it goes. Esc stops.")}</p>
            {error === null ? null : (
              <p role="alert" className="text-xs text-danger">
                {error}
              </p>
            )}
          </div>
        )
      }
    >
      <div className="sticky top-0 z-10 flex flex-col gap-1 border-b border-panel-border bg-panel p-2">
        <Input
          id={searchId}
          aria-label={t("Search components")}
          placeholder={t("Search components")}
          value={search}
          onChange={(e) => setSearch(e.target.value)}
        />
        <Select
          aria-label={t("Room or kind")}
          value={group}
          onValueChange={setGroup}
          options={[
            { value: "all", label: t("All rooms and kinds") },
            ...present.map((g) => ({ value: g, label: groups[g] ?? g })),
          ]}
        />
      </div>
      {shown.length === 0 ? (
        <p role="status" className="p-3 text-text-dim">
          {t("No component matches.")}
        </p>
      ) : (
        <ul aria-label={title} className="grid grid-cols-[repeat(auto-fill,minmax(6rem,1fr))] gap-1 p-2">
          {shown.map((c) => (
            <li key={c.id}>
              <button
                type="button"
                draggable
                aria-pressed={c.id === chosen}
                data-component={c.id}
                className="flex w-full cursor-grab flex-col items-center gap-1 rounded-bc border border-panel-border p-1 text-center text-xs leading-tight [content-visibility:auto] [contain-intrinsic-size:auto_6.5rem] hover:bg-control-hover aria-pressed:border-accent aria-pressed:bg-control-active"
                onClick={() => choose(c)}
                onDoubleClick={() => place(c)}
                onDragStart={(e) => {
                  e.dataTransfer.setData(COMPONENT_DRAG, c.id);
                  e.dataTransfer.effectAllowed = "copy";
                  choose(c);
                }}
              >
                <PlanSymbol id={c.id} width={c.size[0]} depth={c.size[1]} />
                <span className="line-clamp-2">{names[c.id] ?? c.name}</span>
                <span className="text-text-faint">
                  {t("{w} × {d} m", { w: text(c.size[0]), d: text(c.size[1]) })}
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </Panel3d>
  );
}
