import { Button, ColorSwatchButton, Field, Input, parseHex, rgbColor, Select, Slider } from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { errorText } from "../dialogs/common/errors.ts";
import { asArray, asObject, str } from "../dialogs/common/json.ts";
import { NumberInput } from "../dialogs/common/NumberInput.tsx";
import { useEngineLoad } from "../dialogs/common/useEngineLoad.ts";
import { useColorPickerLabels } from "../dialogs/pickers/colorLabels.ts";
import { MATERIAL_DRAG } from "./drop.ts";
import { MaterialSwatch } from "./MaterialSwatch.tsx";
import { materialNames } from "./materialNames.ts";
import { MaterialStudio } from "./materials/MaterialStudio.tsx";
import { loadMaterials } from "./materialsData.ts";
import { Panel3d } from "./PanelFrame3d.tsx";
import { hexColor, isLiving, kindOf, type Material, type MaterialKind, type Rgb } from "./swatch.ts";

const PATTERNS = [
  "none",
  "woodPlanks",
  "woodGrain",
  "tiles",
  "bricks",
  "marble",
  "concrete",
  "plaster",
  "fabric",
  "grass",
  "gravel",
  "water",
  "brushed",
] as const;

const KINDS: readonly MaterialKind[] = [
  "living",
  "plain",
  "wood",
  "tiles",
  "brick",
  "stone",
  "plaster",
  "metal",
  "glass",
  "fabric",
  "plants",
  "water",
  "light",
];

/** The material library: search, apply to the selection or one of its parts, and edit. */
export default function MaterialsPanel() {
  const { t } = useI18n();
  const session = useEngineSession();
  const library = materialNames(t);
  const named = (name: string) => library[name] ?? name;
  const selection = useEngineState((s) => s.selection);
  const { state, reload } = useEngineLoad(loadMaterials);
  const [search, setSearch] = useState("");
  const [filter, setFilter] = useState<"all" | "used" | MaterialKind>("all");
  const [chosen, setChosen] = useState<string | null>(null);
  /** The chosen material is open with its layers. */
  const [studio, setStudio] = useState(false);
  const [part, setPart] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const partId = useId();
  const labels = useColorPickerLabels();
  const title = t("Materials");

  if (state.status !== "ready") {
    return (
      <Panel3d title={title}>
        <p role={state.status === "error" ? "alert" : "status"} className="p-3 text-text-dim">
          {state.status === "loading" ? t("Loading…") : state.message}
        </p>
      </Panel3d>
    );
  }
  const { materials, used } = state.data;
  const kindNames: Record<MaterialKind, string> = {
    living: t("Living surfaces"),
    plain: t("Paint and plain"),
    wood: t("Wood"),
    tiles: t("Tiles"),
    brick: t("Brick"),
    stone: t("Stone and concrete"),
    plaster: t("Plaster"),
    metal: t("Metal"),
    glass: t("Glass"),
    fabric: t("Fabric"),
    plants: t("Grass"),
    water: t("Water"),
    light: t("Glowing"),
  };
  const words = search.toLocaleLowerCase().split(/\s+/).filter(Boolean);
  const shown = materials.filter((m) => {
    const kind = kindOf(m);
    if (filter === "used" ? !used.includes(m.name) : filter !== "all" && kind !== filter) return false;
    const haystack = `${named(m.name)} ${m.name} ${kindNames[kind]} ${kind}`.toLocaleLowerCase();
    return words.every((w) => haystack.includes(w));
  });
  const current = materials.find((m) => m.name === chosen);
  const groups = KINDS.map((kind) => ({ kind, items: shown.filter((m) => kindOf(m) === kind) })).filter(
    (g) => g.items.length > 0,
  );

  const run = async (command: string, params: Record<string, unknown>, done: string) => {
    setError(null);
    setStatus(null);
    try {
      await session.runCommand(command, params as never);
      setStatus(done);
      reload();
    } catch (e) {
      setError(errorText(e));
    }
  };
  const apply = (m: Material) =>
    run(
      "material.assign",
      { handles: [...selection], material: m.name, ...(part.trim() === "" ? {} : { part: part.trim() }) },
      t("{name} applied.", { name: named(m.name) }),
    );
  const taken = (name: string) =>
    materials.some((m) => m.name.toLocaleLowerCase() === name.trim().toLocaleLowerCase());
  const edit = (m: Material, fields: Record<string, unknown>) =>
    run("material.edit", { name: m.name, ...fields }, t("{name} changed.", { name: named(m.name) }));
  const duplicate = (m: Material) => {
    const taken = new Set(materials.map((x) => x.name.toLocaleLowerCase()));
    const copy = t("{name} copy", { name: named(m.name) });
    let name = copy;
    for (let n = 2; taken.has(name.toLocaleLowerCase()); n++) name = `${copy} ${n}`;
    void run("material.new", { name, like: m.name }, t("{name} added.", { name })).then(() =>
      setChosen(name),
    );
  };
  const describe = async (text: string) => {
    setError(null);
    try {
      const made = await session.runCommand("material.describe", { text, name: text });
      const unknown = asArray(asObject(made).unknown).map((w) => str(w));
      setStatus(unknown.length === 0 ? null : t("Not understood: {words}", { words: unknown.join(", ") }));
      setSearch("");
      setFilter("all");
      setChosen(text);
      reload();
    } catch (e) {
      setError(errorText(e));
    }
  };
  const color = (rgb: Rgb) => rgbColor(parseHex(hexColor(rgb)) ?? { r: 204, g: 204, b: 204 });

  if (studio && current !== undefined)
    return (
      <Panel3d title={title} tall wide>
        <MaterialStudio
          key={current.name}
          material={current}
          looks={materials.filter((m) => isLiving(m) && m.name !== current.name)}
          named={named}
          onBack={() => setStudio(false)}
          onChanged={reload}
        />
      </Panel3d>
    );

  return (
    <Panel3d
      title={title}
      tall={current !== undefined}
      footer={
        current === undefined ? (
          <p className="text-xs text-text-dim">
            {t("Choose a material, or drag it onto an object in the drawing.")}
          </p>
        ) : (
          <div className="flex flex-col gap-1">
            <div className="flex items-center gap-2">
              <MaterialSwatch material={current} className="size-10" />
              <p className="min-w-0 flex-1 truncate font-semibold">{named(current.name)}</p>
            </div>
            <Button variant="primary" disabled={selection.length === 0} onClick={() => void apply(current)}>
              {t("Apply to selection")}
            </Button>
            <Button onClick={() => setStudio(true)}>{t("Layers and finish…")}</Button>
            <Field label={t("Only the part")} htmlFor={partId}>
              <Input
                id={partId}
                placeholder={t("whole object")}
                value={part}
                onChange={(e) => setPart(e.target.value)}
              />
            </Field>
            {selection.length === 0 ? (
              <p className="text-xs text-text-dim">{t("Select objects in the drawing first.")}</p>
            ) : null}
            <Field label={t("Colour")}>
              <ColorSwatchButton
                label={t("Colour of {name}", { name: named(current.name) })}
                value={color(current.color)}
                labels={labels}
                closeLabel={t("Close")}
                onCommit={(value) => {
                  if (value.kind === "rgb")
                    void edit(current, { color: hexColor([value.r / 255, value.g / 255, value.b / 255]) });
                }}
              />
            </Field>
            {current.pattern === "none" ? null : (
              <Field label={t("Second colour")}>
                <ColorSwatchButton
                  label={t("Second colour of {name}", { name: named(current.name) })}
                  value={color(current.color2)}
                  labels={labels}
                  closeLabel={t("Close")}
                  onCommit={(value) => {
                    if (value.kind === "rgb")
                      void edit(current, { color2: hexColor([value.r / 255, value.g / 255, value.b / 255]) });
                  }}
                />
              </Field>
            )}
            <Field label={t("Roughness")}>
              <Slider
                key={current.name + current.roughness}
                label={t("Roughness")}
                min={0}
                max={100}
                value={Math.round(current.roughness * 100)}
                onValueChange={() => undefined}
                onValueCommit={(v) => void edit(current, { roughness: v / 100 })}
              />
            </Field>
            <Field label={t("Pattern")}>
              <Select
                aria-label={t("Pattern")}
                value={current.pattern}
                onValueChange={(pattern) => void edit(current, { pattern })}
                options={PATTERNS.map((p) => ({ value: p, label: patternName(t, p) }))}
              />
            </Field>
            {current.pattern === "none" ? null : (
              <Field label={t("Pattern size (m)")}>
                <NumberInput
                  key={current.name}
                  aria-label={t("Pattern size (m)")}
                  min={0.01}
                  max={100}
                  value={current.patternSize[0]}
                  onValueChange={(v) => void edit(current, { patternSize: [v, current.patternSize[1]] })}
                />
              </Field>
            )}
            <div className="flex gap-1">
              <Button onClick={() => duplicate(current)}>{t("Duplicate")}</Button>
              <Button
                disabled={!current.inDrawing}
                onClick={() =>
                  void run(
                    "material.delete",
                    { name: current.name },
                    t("{name} deleted.", { name: named(current.name) }),
                  )
                }
              >
                {t("Delete")}
              </Button>
            </div>
            {error === null ? null : (
              <p role="alert" className="text-xs text-danger">
                {error}
              </p>
            )}
            {status === null ? null : (
              <p role="status" className="text-xs text-text-dim">
                {status}
              </p>
            )}
          </div>
        )
      }
    >
      <div className="sticky top-0 z-10 flex flex-col gap-1 border-b border-panel-border bg-panel p-2">
        <Input
          aria-label={t("Search materials")}
          placeholder={t("Search materials")}
          value={search}
          onChange={(e) => setSearch(e.target.value)}
        />
        {search.trim() === "" || taken(search) ? null : (
          <Button className="min-w-0" onClick={() => void describe(search.trim())}>
            <span className="truncate">{t("Make “{words}”", { words: search.trim() })}</span>
          </Button>
        )}
        <Select
          aria-label={t("Kind of material")}
          value={filter}
          onValueChange={(v) => setFilter(v as typeof filter)}
          options={[
            { value: "all", label: t("All materials") },
            { value: "used", label: t("In use in this drawing") },
            ...KINDS.filter((k) => materials.some((m) => kindOf(m) === k)).map((k) => ({
              value: k,
              label: kindNames[k],
            })),
          ]}
        />
      </div>
      {groups.length === 0 ? (
        <p role="status" className="p-3 text-text-dim">
          {t("No material matches.")}
        </p>
      ) : (
        groups.map((g) => (
          <section key={g.kind} aria-label={kindNames[g.kind]} className="p-2 pb-0">
            <h3 className="mb-1 text-xs font-semibold text-text-dim">{kindNames[g.kind]}</h3>
            <ul className="grid grid-cols-[repeat(auto-fill,minmax(5rem,1fr))] gap-1">
              {g.items.map((m) => (
                <li key={m.name}>
                  <button
                    type="button"
                    draggable
                    aria-pressed={m.name === chosen}
                    data-material={m.name}
                    className="flex w-full cursor-grab flex-col items-center gap-1 rounded-bc border border-panel-border p-1 text-center text-xs leading-tight [content-visibility:auto] [contain-intrinsic-size:auto_6rem] hover:bg-control-hover aria-pressed:border-accent aria-pressed:bg-control-active"
                    onClick={() => {
                      setChosen(m.name);
                      setError(null);
                      setStatus(null);
                    }}
                    onDoubleClick={() => {
                      if (selection.length > 0) void apply(m);
                    }}
                    onDragStart={(e) => {
                      e.dataTransfer.setData(MATERIAL_DRAG, m.name);
                      e.dataTransfer.effectAllowed = "copy";
                    }}
                  >
                    <MaterialSwatch material={m} />
                    <span className="line-clamp-2 break-words">{named(m.name)}</span>
                  </button>
                </li>
              ))}
            </ul>
          </section>
        ))
      )}
    </Panel3d>
  );
}

function patternName(t: ReturnType<typeof useI18n>["t"], pattern: (typeof PATTERNS)[number]): string {
  const names: Record<(typeof PATTERNS)[number], string> = {
    none: t("None"),
    woodPlanks: t("Wood planks"),
    woodGrain: t("Wood grain"),
    tiles: t("Tiles"),
    bricks: t("Bricks"),
    marble: t("Marble"),
    concrete: t("Concrete"),
    plaster: t("Plaster"),
    fabric: t("Fabric"),
    grass: t("Grass"),
    gravel: t("Gravel"),
    water: t("Water"),
    brushed: t("Brushed"),
  };
  return names[pattern];
}
