import type { ColorInfo } from "@bidcad/engine-client";
import {
  Button,
  Checkbox,
  cx,
  Field,
  FieldGroup,
  RadioGroup,
  RadioTile,
  Select,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
} from "@bidcad/ui-kit";
import { useId, useRef, useState } from "react";
import { type EngineSession, useEngineSession, useEngineState } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { swatchColor } from "../../palettes/format.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { asArray, asObject } from "../common/json.ts";
import { Loaded } from "../common/Loaded.tsx";
import { NumberInput } from "../common/NumberInput.tsx";
import { usePick } from "../common/pick.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import { readVars } from "../common/vars.ts";
import { SelectColorDialog } from "../pickers/SelectColorDialog.tsx";
import {
  type Boundary,
  createCommand,
  createParams,
  type DrawOrder,
  editParams,
  GRADIENT_PRESETS,
  GRADIENT_SHAPES,
  type GradientShape,
  type HatchInfo,
  type HatchSettings,
  hatchesFromProperties,
  ISLAND_STYLES,
  type IslandStyle,
  ORIGIN_MODES,
  type OriginMode,
  type PatternEntry,
  patternsFromEngine,
  settingsFromHatch,
  settingsFromVars,
} from "./model.ts";
import { PatternSwatch } from "./PatternSwatch.tsx";

interface HatchData {
  settings: HatchSettings;
  patterns: PatternEntry[];
  /** The hatches selected when the dialog opened (edit mode). */
  hatches: HatchInfo[];
}

async function loadCreate(session: EngineSession): Promise<HatchData> {
  const vars = await readVars(session, ["HPNAME", "HPSCALE", "HPANG"]);
  const patterns = patternsFromEngine(await session.runCommand("hatch.patterns", {}));
  return { settings: settingsFromVars(vars), patterns, hatches: [] };
}

/** The selected hatches (`properties` describes them; other objects are skipped). */
async function selectedHatches(session: EngineSession, handles: readonly string[]): Promise<HatchInfo[]> {
  if (handles.length === 0) return [];
  return hatchesFromProperties(await session.runCommand("properties", { handles: [...handles] }));
}

async function loadEdit(session: EngineSession): Promise<HatchData> {
  const base = await loadCreate(session);
  const hatches = await selectedHatches(session, session.store.getState().selection);
  const first = hatches[0];
  return {
    ...base,
    settings: first === undefined ? base.settings : settingsFromHatch(first, base.settings),
    hatches,
  };
}

export interface HatchDialogProps {
  onClose: () => void;
  /** `edit`: change the hatches that are selected (HATCHEDIT) instead of making new ones. */
  mode?: "create" | "edit";
  /** `gradient` opens on the Gradient tab. */
  tab?: string | undefined;
}

/**
 * Hatch and Gradient: pattern, scale and angle, or a two-colour gradient, with the boundary picked from
 * internal points or closed objects. OK sends HATCH or GRADIENT (HATCHEDIT for hatches that exist).
 */
export function HatchDialog({ onClose, mode = "create", tab }: HatchDialogProps) {
  const { t } = useI18n();
  const { state } = useEngineLoad(mode === "edit" ? loadEdit : loadCreate);
  const title = mode === "edit" ? t("Hatch Edit") : t("Hatch and Gradient");
  return (
    <Loaded
      state={state}
      frame={{
        title,
        description: t("Choose the fill and the boundary of a hatch."),
        size: "xl",
        onClose,
      }}
    >
      {(data) => <HatchForm data={data} mode={mode} initialTab={tab} onClose={onClose} />}
    </Loaded>
  );
}

function HatchForm({
  data,
  mode,
  initialTab,
  onClose,
}: {
  data: HatchData;
  mode: "create" | "edit";
  initialTab: string | undefined;
  onClose: () => void;
}) {
  const { t, tp } = useI18n();
  const session = useEngineSession();
  const pick = usePick();
  const [settings, setSettings] = useState<HatchSettings>(() =>
    mode === "create" && initialTab === "gradient" ? { ...data.settings, fill: "gradient" } : data.settings,
  );
  const [patterns, setPatterns] = useState(data.patterns);
  const [boundary, setBoundary] = useState<Boundary>({ points: [], handles: [] });
  const [hatches, setHatches] = useState(data.hatches);
  const [colorPicker, setColorPicker] = useState<"color1" | "color2" | null>(null);
  const [before, setBefore] = useState(data.settings);
  const fileInput = useRef<HTMLInputElement>(null);
  const ids = {
    scale: useId(),
    angle: useId(),
    island: useId(),
    origin: useId(),
    order: useId(),
    gangle: useId(),
  };
  const selectedCount = useEngineState((s) => s.selection.length);

  const edit = (patch: Partial<HatchSettings>) => setSettings((s) => ({ ...s, ...patch }));
  const editing = mode === "edit";
  const hasBoundary = boundary.points.length + boundary.handles.length > 0;
  const editChanges = editing
    ? editParams(
        settings,
        before,
        hatches.map((h) => h.handle),
      )
    : null;

  const pickPoints = async () => {
    const outcome = await pick.start({
      mode: "points",
      message: t("Pick an internal point inside each area to hatch."),
      validate: async (point) => {
        await session.runCommand("hatchpick", { points: [[point[0], point[1]]] });
      },
    });
    if (outcome !== null && outcome.points.length > 0) {
      setBoundary((b) => ({ ...b, points: [...b.points, ...outcome.points] }));
    }
  };

  const pickObjects = async () => {
    const outcome = await pick.start({
      mode: "objects",
      message: t("Select the closed objects that bound the hatch."),
    });
    if (outcome !== null && outcome.handles.length > 0) {
      setBoundary((b) => ({ ...b, handles: [...new Set([...b.handles, ...outcome.handles])] }));
    }
  };

  const pickHatches = async () => {
    const outcome = await pick.start({ mode: "objects", message: t("Select the hatches to edit.") });
    if (outcome === null) return;
    const found = await selectedHatches(session, outcome.handles).catch(() => []);
    if (found.length === 0) return;
    setHatches(found);
    const first = found[0];
    if (first !== undefined) {
      const next = settingsFromHatch(first, settings);
      setBefore(next);
      setSettings(next);
    }
  };

  const loadPatternFile = async (file: File | undefined) => {
    if (file === undefined) return;
    const answer = await session.runCommand("hatch.patterns", { text: await file.text() });
    setPatterns(patternsFromEngine(answer));
    const added = asArray(asObject(answer).added)[0];
    if (typeof added === "string") edit({ fill: "pattern", pattern: added.toUpperCase() });
  };

  const create = async () => {
    const result = await session.runCommand(createCommand(settings), createParams(settings, boundary));
    return asArray(asObject(result).handles).filter((h): h is string => typeof h === "string");
  };

  /** What happens after new hatches exist: their place in the draw order, and the settings to remember. */
  const settle = async (handles: readonly string[]) => {
    if (settings.drawOrder === "front" && handles.length > 0) {
      await session.runCommand("draworder", { handles: [...handles], order: "front" });
    }
    if (settings.fill === "pattern") {
      for (const [name, value] of [
        ["HPNAME", settings.pattern],
        ["HPSCALE", settings.scale],
        ["HPANG", settings.angle],
      ] as const) {
        await session.runCommand("setvar", { name, value }).catch(() => undefined);
      }
    }
    setBoundary({ points: [], handles: [] });
  };

  const apply = async () => {
    if (editing) {
      if (editChanges !== null) await session.runCommand("hatchedit", editChanges);
      setBefore(settings);
      return;
    }
    await settle(await create());
  };

  /** Shows the hatch in the drawing; Accept keeps it and closes, Back takes it away and returns here. */
  const preview = async () => {
    try {
      const handles = await create();
      const accepted = await pick.start({
        mode: "confirm",
        message: t("Previewing the hatch."),
        doneLabel: t("Accept"),
        cancelLabel: t("Back"),
      });
      if (accepted === null) {
        await session.runCommand("u", {});
        return;
      }
      await settle(handles);
      onClose();
    } catch {
      // The engine's refusal shows when OK is pressed with the same settings.
    }
  };

  const title = editing ? t("Hatch Edit") : t("Hatch and Gradient");
  const color = colorPicker === null ? null : settings[colorPicker];

  return (
    <>
      {pick.bar}
      {pick.picking ? null : (
        <DialogFrame
          title={title}
          description={t("Choose the fill and the boundary of a hatch.")}
          size="xl"
          bodyClassName="h-[500px] max-h-[75vh] px-5 py-4"
          onClose={onClose}
          onApply={apply}
          unchanged={editing && editChanges === null}
          disabled={editing ? hatches.length === 0 : !hasBoundary}
          extraButtons={
            editing ? null : (
              <Button disabled={!hasBoundary} onClick={() => void preview()}>
                {t("Preview")}
              </Button>
            )
          }
        >
          <div className="grid min-h-0 flex-1 grid-cols-[1fr_260px] gap-4">
            <Tabs
              value={settings.fill}
              onValueChange={(value) => edit({ fill: value === "gradient" ? "gradient" : "pattern" })}
              className="flex min-h-0 flex-col"
            >
              <TabsList>
                <TabsTrigger value="pattern">{t("Hatch")}</TabsTrigger>
                <TabsTrigger value="gradient">{t("Gradient")}</TabsTrigger>
              </TabsList>
              <TabsContent value="pattern" className="flex min-h-0 flex-1 flex-col gap-3 pt-3">
                <PatternPicker
                  patterns={patterns}
                  value={settings.pattern}
                  onChange={(pattern) => edit({ pattern })}
                />
                <div className="grid grid-cols-2 gap-3">
                  <Field label={t("Scale")} htmlFor={ids.scale}>
                    <NumberInput
                      id={ids.scale}
                      value={settings.scale}
                      min={Number.MIN_VALUE}
                      onValueChange={(scale) => edit({ scale })}
                    />
                  </Field>
                  <Field label={t("Angle")} htmlFor={ids.angle}>
                    <NumberInput
                      id={ids.angle}
                      value={settings.angle}
                      onValueChange={(angle) => edit({ angle })}
                    />
                  </Field>
                </div>
                <div>
                  <Button onClick={() => fileInput.current?.click()}>{t("Load pattern file…")}</Button>
                  <input
                    ref={fileInput}
                    type="file"
                    accept=".pat"
                    hidden
                    aria-label={t("Pattern file")}
                    onChange={(event) => {
                      void loadPatternFile(event.target.files?.[0]);
                      event.target.value = "";
                    }}
                  />
                </div>
              </TabsContent>
              <TabsContent value="gradient" className="flex min-h-0 flex-1 flex-col gap-3 overflow-auto pt-3">
                <GradientPanel
                  settings={settings}
                  onChange={edit}
                  onPickColor={setColorPicker}
                  angleId={ids.gangle}
                />
              </TabsContent>
            </Tabs>
            <div className="flex min-h-0 flex-col gap-3 overflow-auto">
              {editing ? (
                <FieldGroup legend={t("Hatches")}>
                  <p role="status" className="text-ui">
                    {tp("{n} hatch selected|{n} hatches selected", hatches.length)}
                  </p>
                  <Button onClick={() => void pickHatches()}>{t("Select hatches")}</Button>
                  {hatches.length === 0 && selectedCount === 0 ? (
                    <p className="text-xs text-text-dim">{t("Select the hatches to edit.")}</p>
                  ) : null}
                </FieldGroup>
              ) : (
                <FieldGroup legend={t("Boundaries")}>
                  <Button onClick={() => void pickPoints()}>{t("Pick points")}</Button>
                  <Button onClick={() => void pickObjects()}>{t("Select objects")}</Button>
                  <p role="status" className="text-ui text-text-dim">
                    {hasBoundary
                      ? t("{points} and {objects}", {
                          points: tp("{n} point|{n} points", boundary.points.length),
                          objects: tp("{n} object|{n} objects", boundary.handles.length),
                        })
                      : t("Pick points or select objects to define the boundary.")}
                  </p>
                  <Button disabled={!hasBoundary} onClick={() => setBoundary({ points: [], handles: [] })}>
                    {t("Remove boundaries")}
                  </Button>
                </FieldGroup>
              )}
              <FieldGroup legend={t("Options")}>
                <Checkbox
                  checked={settings.associative}
                  onCheckedChange={(c) => edit({ associative: c === true })}
                >
                  {t("Associative")}
                </Checkbox>
                {editing ? null : (
                  <Checkbox
                    checked={settings.separate}
                    onCheckedChange={(c) => edit({ separate: c === true })}
                  >
                    {t("Create separate hatches")}
                  </Checkbox>
                )}
                <Field label={t("Island detection")} htmlFor={ids.island}>
                  <Select
                    id={ids.island}
                    value={settings.island}
                    onValueChange={(island) => edit({ island: island as IslandStyle })}
                    options={ISLAND_STYLES.map((style) => ({ value: style, label: islandLabel(style, t) }))}
                  />
                </Field>
                <Field label={t("Pattern origin")} htmlFor={ids.origin}>
                  <Select
                    id={ids.origin}
                    value={settings.originMode}
                    onValueChange={(originMode) => edit({ originMode: originMode as OriginMode })}
                    options={ORIGIN_MODES.map((origin) => ({ value: origin, label: originLabel(origin, t) }))}
                  />
                </Field>
                {editing ? null : (
                  <Field label={t("Draw order")} htmlFor={ids.order}>
                    <Select
                      id={ids.order}
                      value={settings.drawOrder}
                      onValueChange={(drawOrder) => edit({ drawOrder: drawOrder as DrawOrder })}
                      options={[
                        { value: "back", label: t("Send to back") },
                        { value: "front", label: t("Bring to front") },
                      ]}
                    />
                  </Field>
                )}
              </FieldGroup>
            </div>
          </div>
        </DialogFrame>
      )}
      {color === null || colorPicker === null ? null : (
        <SelectColorDialog
          value={color}
          allowByLayer={false}
          allowByBlock={false}
          onSelect={(chosen: ColorInfo) => edit({ [colorPicker]: chosen })}
          onClose={() => setColorPicker(null)}
        />
      )}
    </>
  );
}

function islandLabel(style: IslandStyle, t: ReturnType<typeof useI18n>["t"]): string {
  switch (style) {
    case "normal":
      return t("Normal");
    case "outer":
      return t("Outer");
    case "ignore":
      return t("Ignore");
  }
}

function originLabel(origin: OriginMode, t: ReturnType<typeof useI18n>["t"]): string {
  switch (origin) {
    case "current":
      return t("Use current origin");
    case "bottomLeft":
      return t("Bottom left");
    case "bottomRight":
      return t("Bottom right");
    case "topLeft":
      return t("Top left");
    case "topRight":
      return t("Top right");
    case "center":
      return t("Center");
  }
}

/** The pattern library as a grid of swatches; arrows move between them. */
function PatternPicker({
  patterns,
  value,
  onChange,
}: {
  patterns: readonly PatternEntry[];
  value: string;
  onChange: (name: string) => void;
}) {
  const { t } = useI18n();
  const current = patterns.find((p) => p.name === value);
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-1">
      <RadioGroup
        aria-label={t("Hatch patterns")}
        value={value}
        onValueChange={onChange}
        className="min-h-0 flex-1 flex-row flex-wrap content-start gap-1 overflow-auto rounded-bc border border-field-border bg-field p-1"
      >
        {patterns.map((p) => (
          <RadioTile key={p.name} value={p.name} aria-label={p.name} title={p.name} className="size-10">
            <PatternSwatch pattern={p} />
          </RadioTile>
        ))}
      </RadioGroup>
      <p aria-live="polite" className="truncate text-ui text-text-dim">
        {/* inline-block: an inline span has no client box in some engines, so a clipping check cannot judge it. */}
        <span className="inline-block align-bottom font-medium text-text">{current?.name ?? value}</span>
        {current !== undefined && current.description !== "" ? ` — ${current.description}` : ""}
      </p>
    </div>
  );
}

function GradientPanel({
  settings,
  onChange,
  onPickColor,
  angleId,
}: {
  settings: HatchSettings;
  onChange: (patch: Partial<HatchSettings>) => void;
  onPickColor: (which: "color1" | "color2") => void;
  angleId: string;
}) {
  const { t } = useI18n();
  const one = swatchColor(settings.color1) ?? "var(--bc-text-dim)";
  const two = swatchColor(settings.color2) ?? "var(--bc-text-dim)";
  const [first, second] = settings.gradientInverted ? [two, one] : [one, two];
  const shapeLabel: Record<GradientShape, string> = {
    LINEAR: t("Linear"),
    CYLINDER: t("Cylinder"),
    CURVED: t("Curved"),
    SPHERICAL: t("Spherical"),
    HEMISPHERICAL: t("Hemispherical"),
  };
  const background: Record<GradientShape, string> = {
    LINEAR: `linear-gradient(90deg, ${first}, ${second})`,
    CYLINDER: `linear-gradient(90deg, ${first}, ${second} 50%, ${first})`,
    CURVED: `radial-gradient(ellipse at 20% 80%, ${second}, ${first})`,
    SPHERICAL: `radial-gradient(circle at 50% 50%, ${second}, ${first})`,
    HEMISPHERICAL: `radial-gradient(circle at 50% 100%, ${second}, ${first})`,
  };
  return (
    <>
      <FieldGroup legend={t("Shape")}>
        <RadioGroup
          aria-label={t("Gradient shape")}
          value={settings.gradientShape}
          onValueChange={(shape) => onChange({ gradientShape: shape as GradientShape })}
          className="flex-row flex-wrap gap-2"
        >
          {GRADIENT_SHAPES.map((shape) => (
            <RadioTile key={shape} value={shape} aria-label={shapeLabel[shape]} title={shapeLabel[shape]}>
              <span
                className="block size-7 rounded-sm border border-field-border"
                style={{ background: background[shape] }}
              />
            </RadioTile>
          ))}
        </RadioGroup>
        <Checkbox
          checked={settings.gradientInverted}
          onCheckedChange={(c) => onChange({ gradientInverted: c === true })}
        >
          {t("Invert colors")}
        </Checkbox>
      </FieldGroup>
      <FieldGroup legend={t("Colors")}>
        <div className="flex gap-2">
          <ColorButton label={t("Color 1")} color={settings.color1} onClick={() => onPickColor("color1")} />
          <ColorButton label={t("Color 2")} color={settings.color2} onClick={() => onPickColor("color2")} />
        </div>
        <fieldset aria-label={t("Presets")} className="m-0 flex min-w-0 flex-wrap gap-2 border-0 p-0 pt-1">
          {GRADIENT_PRESETS.map((preset) => (
            <button
              key={preset.id}
              type="button"
              aria-label={presetLabel(preset.id, t)}
              title={presetLabel(preset.id, t)}
              onClick={() => onChange({ color1: preset.color1, color2: preset.color2 })}
              className="h-6 w-12 rounded-sm border border-field-border outline-none focus-visible:outline-2 focus-visible:outline-focus-ring"
              style={{
                background: `linear-gradient(90deg, ${swatchColor(preset.color1) ?? "gray"}, ${swatchColor(preset.color2) ?? "gray"})`,
              }}
            />
          ))}
        </fieldset>
      </FieldGroup>
      <FieldGroup legend={t("Orientation")}>
        <Checkbox checked={settings.centered} onCheckedChange={(c) => onChange({ centered: c === true })}>
          {t("Centered")}
        </Checkbox>
        <Field label={t("Angle")} htmlFor={angleId}>
          <NumberInput
            id={angleId}
            value={settings.gradientAngle}
            onValueChange={(gradientAngle) => onChange({ gradientAngle })}
          />
        </Field>
      </FieldGroup>
    </>
  );
}

function presetLabel(
  id: (typeof GRADIENT_PRESETS)[number]["id"],
  t: ReturnType<typeof useI18n>["t"],
): string {
  switch (id) {
    case "blueWhite":
      return t("Blue to white");
    case "redYellow":
      return t("Red to yellow");
    case "greenCyan":
      return t("Green to cyan");
    case "magentaWhite":
      return t("Magenta to white");
    case "grayRamp":
      return t("Gray ramp");
  }
}

function ColorButton({ label, color, onClick }: { label: string; color: ColorInfo; onClick: () => void }) {
  return (
    <Button onClick={onClick} className="gap-2">
      <span
        aria-hidden="true"
        className={cx("block size-4 rounded-sm border border-field-border")}
        style={{ background: swatchColor(color) ?? "transparent" }}
      />
      {label}
    </Button>
  );
}
