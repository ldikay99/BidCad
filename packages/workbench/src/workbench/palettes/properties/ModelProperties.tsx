import type { JsonValue } from "@bidcad/engine-client";
import { Button, IconButton } from "@bidcad/ui-kit";
import { type ReactNode, useState } from "react";
import { useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { errorText } from "../../dialogs/common/errors.ts";
import { componentNames } from "../../three/componentNames.ts";
import { componentOption } from "../../three/componentOptions.ts";
import { CATEGORIES, categoryName, categoryNames } from "../../three/labels.ts";
import { metres, units } from "../../three/lengths.ts";
import { materialNames } from "../../three/materialNames.ts";
import { type Commit, ReadOnlyField, SelectField, ValueField } from "./fields.tsx";
import { parseNumber } from "./model.ts";
import type { ModelData, ModelObject } from "./useModelObjects.ts";

/** The lens of a 35 mm camera that sees the angle `fov` (radians). */
const lensOf = (fov: number) => 18 / Math.tan(fov / 2);
const NO_MATERIAL = " none";

function same<T>(values: readonly T[]): T | null {
  return values.every((v) => v === values[0]) ? (values[0] ?? null) : null;
}

/** The properties of the selected 3D objects. Every change is one command, so it can be undone. */
export function ModelProperties({ data }: { data: ModelData }) {
  const { t, locale } = useI18n();
  const session = useEngineSession();
  const { objects, metresPerUnit: mpu } = data;
  const one = objects.length === 1 ? objects[0] : undefined;
  const handles = objects.map((o) => o.handle);
  const names = categoryNames(t);
  const library = componentNames(t);
  const finishes = materialNames(t);
  const number = new Intl.NumberFormat(locale, { maximumFractionDigits: 3, useGrouping: false });

  const run = async (command: string, params: { [key: string]: JsonValue }): Promise<string | null> => {
    try {
      await session.runCommand(command, params);
      return null;
    } catch (e) {
      return errorText(e);
    }
  };
  const patch = (p: { [key: string]: JsonValue }) => run("model3d.set", { handles, patch: p });
  const read = (text: string, apply: (n: number) => Promise<string | null>, positive = true) => {
    const n = parseNumber(text);
    return n === undefined || (positive && n <= 0) ? Promise.resolve(t("Enter a number.")) : apply(n);
  };
  const length = (value: number) => number.format(Math.round(metres(value, mpu) * 1000) / 1000);
  const lengthField = (
    key: string,
    label: string,
    pick: (o: ModelObject) => number | undefined,
    to: (units: number) => { [k: string]: JsonValue },
    positive = true,
  ) => {
    const values = objects.map(pick);
    if (values.some((v) => v === undefined)) return null;
    const shared = same(values as number[]);
    return (
      <ValueField
        key={key}
        numeric
        label={label}
        value={shared === null ? "" : length(shared)}
        {...(shared === null ? { placeholder: t("Varies") } : {})}
        onCommit={(text) => read(text, (n) => patch(to(units(n, mpu))), positive)}
      />
    );
  };
  const materialOptions = [
    { value: NO_MATERIAL, label: t("Layer colour") },
    ...data.materials.map((m) => ({ value: m, label: finishes[m] ?? m })),
  ];
  const material = (label: string, value: string | null, part?: string) => (
    <SelectField
      key={part ?? "material"}
      label={label}
      value={value === null ? null : value || NO_MATERIAL}
      varies={value === null}
      options={materialOptions}
      onCommit={(chosen) =>
        run("material.assign", {
          handles,
          material: chosen === NO_MATERIAL ? "" : chosen,
          ...(part === undefined ? {} : { part }),
        })
      }
    />
  );
  const category = same(objects.map((o) => o.category));
  const levels = data.levels.levels;
  const levelOf = (o: ModelObject) => [...levels].reverse().find((l) => l.elevation <= o.elevation + 1e-6);
  const level = same(objects.map((o) => levelOf(o)?.name ?? ""));
  const moveToLevel: Commit = async (name) => {
    const target = levels.find((l) => l.name === name);
    if (target === undefined) return null;
    for (const o of objects) {
      const from = levelOf(o);
      const elevation = target.elevation + (o.elevation - (from?.elevation ?? o.elevation));
      const refused = await run("model3d.set", { handles: [o.handle], patch: { elevation } });
      if (refused !== null) return refused;
    }
    return null;
  };

  return (
    <Group title={t("3D object")}>
      {one === undefined ? null : (
        <ValueField label={t("Name")} value={one.name} onCommit={(name) => patch({ name })} />
      )}
      {one !== undefined && one.shape === "component" ? (
        <ReadOnlyField label={t("Component")} value={library[one.component] ?? one.component} />
      ) : null}
      <SelectField
        label={t("Category")}
        value={category}
        varies={category === null}
        options={CATEGORIES.map((c) => ({ value: c, label: categoryName(names, c) }))}
        onCommit={(c) => patch({ category: c })}
      />
      {material(t("Material"), same(objects.map((o) => o.material)))}
      {one === undefined
        ? null
        : Object.entries(one.parts).map(([part, value]) =>
            material(t("Material of {part}", { part }), value, part),
          )}
      {one === undefined ? null : <AddPart materials={data.materials} handle={one.handle} run={run} />}
      {lengthField(
        "elevation",
        t("Elevation (m)"),
        (o) => o.elevation,
        (v) => ({ elevation: v }),
      )}
      {levels.length > 0 ? (
        <SelectField
          label={t("Level")}
          value={level}
          varies={level === null}
          options={levels.map((l) => ({ value: l.name, label: l.name }))}
          onCommit={moveToLevel}
        />
      ) : null}
      {(
        [
          ["w", t("Width (m)")],
          ["d", t("Depth (m)")],
          ["h", t("Height (m)")],
        ] as const
      ).map(([key, label]) =>
        lengthField(
          key,
          label,
          (o) => o.params[key],
          (v) => ({ shape: { params: { [key]: v } } }),
        ),
      )}
      {(
        [
          ["width", t("Width (m)")],
          ["height", t("Height (m)")],
          ["thickness", t("Thickness (m)")],
          ["radius", t("Radius (m)")],
          ["topRadius", t("Top radius (m)")],
        ] as const
      ).map(([key, label]) =>
        lengthField(
          key,
          label,
          (o) => o.numbers[key],
          (v) => ({ shape: { [key]: v } }),
          key !== "radius" || objects.some((o) => o.shape !== "text"),
        ),
      )}
      {one === undefined
        ? null
        : Object.entries(one.params)
            .filter(([k]) => !["w", "d", "h"].includes(k))
            .map(([key, value]) => {
              const option = componentOption(t, one.component, key);
              const set = (n: number) => patch({ shape: { params: { [key]: n } } });
              return option?.words === undefined ? (
                <ValueField
                  key={key}
                  numeric
                  label={option?.label ?? key}
                  value={number.format(value)}
                  onCommit={(text) => read(text, set, false)}
                />
              ) : (
                <SelectField
                  key={key}
                  label={option.label}
                  value={String(value)}
                  varies={false}
                  options={option.words.map((label, i) => ({ value: String(i), label }))}
                  onCommit={(v) => set(Number(v))}
                />
              );
            })}
      {one?.shape === "text" ? (
        <TextFields object={one} fonts={data.fonts} mpu={mpu} patch={patch} read={read} />
      ) : null}
      {one?.shape === "building" ? <BuildingFields object={one} mpu={mpu} patch={patch} read={read} /> : null}
      {one?.shape === "light" ? <LightFields object={one} run={run} patch={patch} read={read} /> : null}
      {one?.shape === "camera" ? (
        <ValueField
          numeric
          label={t("Lens (mm)")}
          value={number.format(Math.round(lensOf(one.numbers.fov ?? 1)))}
          onCommit={(text) => read(text, (lens) => run("camera.edit", { handle: one.handle, lens }))}
        />
      ) : null}
      {one?.shape === "wall" ? <Openings wall={one} mpu={mpu} run={run} /> : null}
    </Group>
  );
}

type Run = (command: string, params: { [key: string]: JsonValue }) => Promise<string | null>;
type Read = (
  text: string,
  apply: (n: number) => Promise<string | null>,
  positive?: boolean,
) => Promise<string | null>;

function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="mt-3" aria-label={title}>
      <h3 className="mb-1 border-b border-panel-border pb-px text-xs font-semibold text-text-dim">{title}</h3>
      {children}
    </section>
  );
}

function LightFields({
  object,
  run,
  patch,
  read,
}: {
  object: ModelObject;
  run: Run;
  patch: (p: { [key: string]: JsonValue }) => Promise<string | null>;
  read: Read;
}) {
  const { t } = useI18n();
  return (
    <>
      <ValueField
        numeric
        label={t("Power (W)")}
        value={String(object.numbers.power ?? 0)}
        onCommit={(text) => read(text, (power) => patch({ shape: { power } }))}
      />
      {object.id === "" ? null : (
        <ValueField
          numeric
          label={t("Warmth (K)")}
          value=""
          placeholder={t("2700 warm, 6500 daylight")}
          onCommit={(text) =>
            read(text, (temperature) =>
              run("model3d.apply", { document: { lights: [{ id: object.id, temperature }] } }),
            )
          }
        />
      )}
    </>
  );
}

/** The rule a building is made by. */
function BuildingFields({
  object,
  mpu,
  patch,
  read,
}: {
  object: ModelObject;
  mpu: number;
  patch: (p: { [key: string]: JsonValue }) => Promise<string | null>;
  read: Read;
}) {
  const { t, locale } = useI18n();
  const number = new Intl.NumberFormat(locale, { maximumFractionDigits: 3, useGrouping: false });
  const set = (shape: { [key: string]: JsonValue }) => patch({ shape });
  const { numbers, words } = object;
  const field = (key: string, label: string, length: boolean, positive = true) => (
    <ValueField
      key={key}
      numeric
      label={label}
      value={number.format(
        length ? Math.round(metres(numbers[key] ?? 0, mpu) * 1000) / 1000 : (numbers[key] ?? 0),
      )}
      onCommit={(text) => read(text, (n) => set({ [key]: length ? units(n, mpu) : n }), positive)}
    />
  );
  const choice = (key: string, label: string, options: { value: string; label: string }[]) => (
    <SelectField
      key={key}
      label={label}
      value={words[key] ?? null}
      varies={false}
      options={options}
      onCommit={(v) => set({ [key]: v })}
    />
  );
  return (
    <>
      {numbers.floors === undefined ? null : (
        <ValueField
          numeric
          label={t("Storeys")}
          value={number.format(numbers.floors)}
          onCommit={(text) => read(text, (floors) => set({ tiers: [{ floors: Math.round(floors) }] }))}
        />
      )}
      {field("floorHeight", t("Storey height (m)"), true)}
      {field("groundHeight", t("Ground floor height (m)"), true)}
      {choice("front", t("Fronts"), [
        { value: "windows", label: t("Windows") },
        { value: "ribbon", label: t("Bands of glass") },
        { value: "curtain", label: t("Curtain wall") },
        { value: "grid", label: t("Deep grid") },
      ])}
      {choice("ground", t("Ground floor"), [
        { value: "shops", label: t("Shops") },
        { value: "same", label: t("As the other storeys") },
        { value: "blind", label: t("No openings") },
      ])}
      {words.ground === "shops" ? field("awnings", t("Share of shops with an awning"), false, false) : null}
      {field("bay", t("Window spacing (m), 0 for the usual one"), true, false)}
      {choice("bands", t("Mouldings"), [
        { value: "none", label: t("None") },
        { value: "tiers", label: t("At the top") },
        { value: "floors", label: t("At every floor") },
      ])}
      {field("parapet", t("Parapet (m)"), true, false)}
      {field("lit", t("Share of lit windows"), false, false)}
      {field("seed", t("Variant"), false, false)}
      <SelectField
        label={t("Detail")}
        value={object.flags.simple === true ? "simple" : "full"}
        varies={false}
        options={[
          { value: "full", label: t("Full") },
          { value: "simple", label: t("Simple, for far away") },
        ]}
        onCommit={(v) => set({ simple: v === "simple" })}
      />
    </>
  );
}

/** What letters in space say, and how: the height is among the sizes every shape has. */
function TextFields({
  object,
  fonts,
  mpu,
  patch,
  read,
}: {
  object: ModelObject;
  fonts: readonly string[];
  mpu: number;
  patch: (p: { [key: string]: JsonValue }) => Promise<string | null>;
  read: Read;
}) {
  const { t, locale } = useI18n();
  const number = new Intl.NumberFormat(locale, { maximumFractionDigits: 3, useGrouping: false });
  const set = (shape: { [key: string]: JsonValue }) => patch({ shape });
  const length = (value: number | undefined) =>
    number.format(Math.round(metres(value ?? 0, mpu) * 1000) / 1000);
  const flag = (key: string, label: string) => (
    <SelectField
      label={label}
      value={object.flags[key] === true ? "yes" : "no"}
      varies={false}
      options={[
        { value: "no", label: t("No") },
        { value: "yes", label: t("Yes") },
      ]}
      onCommit={(v) => set({ [key]: v === "yes" })}
    />
  );
  return (
    <>
      <ValueField
        label={t("Text")}
        value={(object.words.text ?? "").replaceAll("\n", "\\n")}
        onCommit={(text) => set({ text: text.replaceAll("\\n", "\n") })}
      />
      <SelectField
        label={t("Font")}
        value={object.words.font ?? ""}
        varies={false}
        options={[{ value: "", label: t("Usual font") }, ...fonts.map((f) => ({ value: f, label: f }))]}
        onCommit={(font) => set({ font })}
      />
      {flag("bold", t("Bold"))}
      {flag("italic", t("Italic"))}
      <ValueField
        numeric
        label={t("Depth (m)")}
        value={length(object.numbers.depth)}
        onCommit={(text) => read(text, (n) => set({ depth: units(n, mpu) }))}
      />
      <ValueField
        numeric
        label={t("Letter spacing")}
        value={number.format(object.numbers.spacing ?? 1)}
        onCommit={(text) => read(text, (spacing) => set({ spacing }))}
      />
      <SelectField
        label={t("Alignment")}
        value={object.words.align ?? "center"}
        varies={false}
        options={[
          { value: "left", label: t("Left") },
          { value: "center", label: t("Center") },
          { value: "right", label: t("Right") },
        ]}
        onCommit={(align) => set({ align })}
      />
    </>
  );
}

/** Gives one named part of an object (frame, glass, seat) its own material. */
function AddPart({ materials, handle, run }: { materials: readonly string[]; handle: string; run: Run }) {
  const { t } = useI18n();
  const finishes = materialNames(t);
  const [part, setPart] = useState("");
  return (
    <>
      <ValueField
        label={t("Part to finish")}
        value={part}
        placeholder={t("frame, glass, seat…")}
        onCommit={async (text) => {
          setPart(text.trim());
          return null;
        }}
      />
      {part === "" ? null : (
        <SelectField
          label={t("Material of {part}", { part })}
          value={null}
          varies
          options={materials.map((m) => ({ value: m, label: finishes[m] ?? m }))}
          onCommit={async (material) => {
            const refused = await run("material.assign", { handles: [handle], material, part });
            if (refused === null) setPart("");
            return refused;
          }}
        />
      )}
    </>
  );
}

/** The doors, windows and openings of a wall. */
function Openings({ wall, mpu, run }: { wall: ModelObject; mpu: number; run: Run }) {
  const { t, locale } = useI18n();
  const number = new Intl.NumberFormat(locale, { maximumFractionDigits: 2, useGrouping: false });
  const [open, setOpen] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const kinds: Record<string, string> = {
    hole: t("Opening"),
    door: t("Door"),
    doubleDoor: t("Double door"),
    slidingDoor: t("Sliding door"),
    glassSlider: t("Glass sliding door"),
    garageDoor: t("Garage door"),
    window: t("Window"),
    slidingWindow: t("Sliding window"),
    awningWindow: t("Awning window"),
    fixedWindow: t("Fixed window"),
  };
  const length = (v: number) => number.format(Math.round(metres(v, mpu) * 100) / 100);
  const edit = async (index: number, fields: { [key: string]: JsonValue }) =>
    run("opening.edit", { wall: wall.handle, index, ...fields });
  const act = (promise: Promise<string | null>) => void promise.then(setError);
  if (wall.openings.length === 0)
    return <p className="mt-1 text-text-dim">{t("This wall has no doors or windows.")}</p>;
  return (
    <div className="mt-2">
      <h4 className="text-xs font-semibold text-text-dim">{t("Doors and windows")}</h4>
      <ul>
        {wall.openings.map((o, i) => {
          const label = `${kinds[o.kind] ?? o.kind} ${i + 1}`;
          const isDoor = /door|slider/i.test(o.kind);
          return (
            // biome-ignore lint/suspicious/noArrayIndexKey: the engine knows an opening by its index.
            <li key={i} className="border-b border-panel-border/50 py-0.5">
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  aria-expanded={open === i}
                  className="min-w-0 flex-1 truncate rounded-sm px-1 text-start hover:bg-control-hover"
                  onClick={() => setOpen(open === i ? null : i)}
                >
                  {label}{" "}
                  <span className="text-text-faint">
                    {t("{w} × {h} m", { w: length(o.width), h: length(o.height) })}
                  </span>
                </button>
                <IconButton
                  icon="erase"
                  label={t("Delete {name}", { name: label })}
                  onClick={() => act(run("opening.remove", { wall: wall.handle, index: i }))}
                />
              </div>
              {open === i ? (
                <div className="ps-2">
                  {(
                    [
                      ["width", t("Width (m)"), o.width],
                      ["height", t("Height (m)"), o.height],
                      ["sill", t("Sill (m)"), o.sill],
                    ] as const
                  ).map(([key, name, value]) => (
                    <ValueField
                      key={key}
                      numeric
                      label={name}
                      value={length(value)}
                      onCommit={(text) => {
                        const n = parseNumber(text);
                        return n === undefined || n < 0
                          ? Promise.resolve(t("Enter a number."))
                          : edit(i, { [key]: units(n, mpu) });
                      }}
                    />
                  ))}
                  {isDoor ? (
                    <div className="flex gap-1 py-0.5">
                      <Button onClick={() => act(edit(i, { flipHinge: true }))}>{t("Flip hinge")}</Button>
                      <Button onClick={() => act(edit(i, { flipSwing: true }))}>{t("Flip swing")}</Button>
                    </div>
                  ) : null}
                </div>
              ) : null}
            </li>
          );
        })}
      </ul>
      {error === null ? null : (
        <p role="alert" className="text-xs text-danger">
          {error}
        </p>
      )}
    </div>
  );
}
