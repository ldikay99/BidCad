import { type ColorInfo, EngineCrashed, type JsonValue } from "@bidcad/engine-client";
import { lazy, type ReactNode, Suspense } from "react";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { colorParam } from "../dialogs/pickers/colors.ts";
import { PanelFrame } from "../shell/PanelFrame.tsx";
import { colorText, STANDARD_LINEWEIGHTS_MM } from "./format.ts";
import {
  CheckField,
  ColorField,
  type Commit,
  FieldRow,
  type Option,
  ReadOnlyField,
  SelectField,
  ValueField,
} from "./properties/fields.tsx";
import {
  coordinate,
  type FieldKind,
  formatNumber,
  fromCommon,
  type GeometryField,
  type GeometryLabel,
  geometryFields,
  type PropObject,
  parseNumber,
  type Shared,
  shared,
  TRANSPARENCY_STEPS,
} from "./properties/model.ts";
import { useCurrentColor } from "./properties/useCurrentColor.ts";
import {
  type SelectionData,
  useDrawingInfo,
  useSelectionProperties,
} from "./properties/useSelectionProperties.ts";
import { useValueText } from "./useValueText.ts";

const ModelSection = lazy(() => import("./properties/ModelSection.tsx"));

/**
 * The properties palette. With a selection it shows how many objects there are, of which kinds, and
 * their common properties (layer, colour, linetype, lineweight, transparency; "varies" where they
 * differ) with the per-kind geometry of a single object; editing sends one `properties.set` to the
 * engine, which accepts or refuses it. With no selection it shows the drawing's current layer, colour,
 * linetype and units.
 */
export function PropertiesPanel({ className, headerStart }: { className?: string; headerStart?: ReactNode }) {
  const { t, tp } = useI18n();
  const data = useSelectionProperties();
  const selected = useEngineState((s) => s.selection.length);
  return (
    <PanelFrame
      title={t("Properties")}
      headerStart={headerStart}
      {...(className === undefined ? {} : { className })}
    >
      <p className="font-medium" aria-live="polite">
        {tp("{n} object selected|{n} objects selected", selected)}
      </p>
      {selected === 0 ? <DrawingProperties /> : data === null ? null : <SelectionProperties data={data} />}
      {selected === 0 ? null : (
        <Suspense fallback={null}>
          <ModelSection />
        </Suspense>
      )}
    </PanelFrame>
  );
}

function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="mt-3">
      <h3 className="mb-1 border-b border-panel-border pb-px text-xs font-semibold text-text-dim">{title}</h3>
      {children}
    </section>
  );
}

function DrawingProperties() {
  const { t } = useI18n();
  const words = useValueText();
  const session = useEngineSession();
  const info = useDrawingInfo();
  const currentColor = useCurrentColor();
  // The colour new objects get: ByLayer is the current layer's colour, as the engine resolved it.
  const currentRgb = useEngineState((s) => s.layers.find((l) => l.current)?.rgb);
  /** The colour new objects get: the `color` command; `null` when accepted, else the engine's refusal. */
  const setCurrentColor = async (chosen: ColorInfo): Promise<string | null> => {
    try {
      await session.runCommand("color", { color: colorParam(chosen) });
      return null;
    } catch (e) {
      if (e instanceof EngineCrashed) return null;
      return e instanceof Error ? e.message : String(e);
    }
  };
  if (info === null) {
    return <p className="mt-2 text-text-dim">{t("Select objects to see their properties.")}</p>;
  }
  const units = {
    0: t("Unitless"),
    1: t("Inches"),
    2: t("Feet"),
    3: t("Miles"),
    4: t("Millimeters"),
    5: t("Centimeters"),
    6: t("Meters"),
    7: t("Kilometers"),
    8: t("Microinches"),
    9: t("Mils"),
    10: t("Yards"),
  }[info.insunits ?? -1];
  return (
    <Group title={t("Drawing")}>
      <ReadOnlyField label={t("Current layer")} value={info.layer} />
      <ColorField label={t("Color")} color={currentColor} rgb={currentRgb} onCommit={setCurrentColor} />
      <ReadOnlyField label={t("Linetype")} value={words.linetype(info.linetype)} />
      <ReadOnlyField label={t("Lineweight")} value={words.engineName(info.lineweight)} />
      <ReadOnlyField label={t("Text style")} value={info.textStyle} />
      <ReadOnlyField label={t("Dimension style")} value={info.dimStyle} />
      <ReadOnlyField
        label={t("Units")}
        value={units ?? (info.insunits === undefined ? "" : t("Units code {n}", { n: info.insunits }))}
      />
    </Group>
  );
}

/**
 * The properties of the selection: the general ones and, for one object, its geometry. `compact` keeps
 * only the layer, colour and linetype with the geometry (the Quick Properties panel).
 */
export function SelectionProperties({ data, compact = false }: { data: SelectionData; compact?: boolean }) {
  const { t, locale } = useI18n();
  const words = useValueText();
  const session = useEngineSession();
  const layers = useEngineState((s) => s.layers);
  const linetypes = useEngineState((s) => s.linetypes);
  const { summary, objects } = data;
  const count = summary.count;

  /** Changes one or more properties of the selection with `properties.set`; `null` when accepted. */
  const apply = async (params: { [key: string]: JsonValue }): Promise<string | null> => {
    try {
      await session.runCommand("properties.set", params);
      return null;
    } catch (e) {
      if (e instanceof EngineCrashed) return null;
      return e instanceof Error ? e.message : String(e);
    }
  };
  const set =
    (param: string, convert: (value: string) => JsonValue | undefined = (v) => v): Commit =>
    async (value) => {
      const converted = convert(value);
      if (converted === undefined) return t("Enter a number.");
      return apply({ [param]: converted });
    };

  const layer = fromCommon(summary.common.layer, count);
  const color = fromCommon(summary.common.color, count);
  const linetype = fromCommon(summary.common.linetype, count);
  const lineweight = fromCommon(summary.common.lineweight, count);
  const ltscale = fromCommon(summary.common.ltscale, count);
  // The engine reports transparency per object only; compare what it described in detail.
  const transparency: Shared<string> =
    objects.length < count && objects.length > 0
      ? { kind: "varies" }
      : shared(objects.map((o) => o.transparency));

  const layerOptions: Option[] = layers.map((l) => ({ value: l.name, label: l.name }));
  const linetypeOptions: Option[] = linetypes.map((name) => ({ value: name, label: words.linetype(name) }));
  const lineweightOptions: Option[] = [
    { value: "ByLayer", label: t("ByLayer") },
    { value: "ByBlock", label: t("ByBlock") },
    { value: "Default", label: t("Default") },
    ...STANDARD_LINEWEIGHTS_MM.map((mm) => ({
      value: String(mm),
      label: words.lineweight(Math.round(mm * 100)),
    })),
  ];
  const transparencyOptions: Option[] = TRANSPARENCY_STEPS.map((v) => ({
    value: v,
    label: v === "ByLayer" ? t("ByLayer") : v === "ByBlock" ? t("ByBlock") : t("{n}%", { n: v }),
  }));

  const only = count === 1 && objects.length === 1 ? objects[0] : undefined;

  return (
    <>
      {compact ? null : (
        <ul aria-label={t("Object types")} className="mt-1 flex flex-wrap gap-x-3 text-xs text-text-dim">
          {summary.kinds.map((k) => (
            <li key={k.kind}>{t("{kind} ({n})", { kind: k.kind, n: k.count })}</li>
          ))}
        </ul>
      )}
      <Group title={t("General")}>
        <SelectField
          label={t("Layer")}
          value={layer.kind === "same" ? layer.value : null}
          varies={layer.kind === "varies"}
          options={layerOptions}
          onCommit={set("layer")}
        />
        <ColorField
          label={t("Color")}
          color={color.kind === "same" ? color.value : null}
          rgb={color.kind === "same" ? summary.common.rgb : null}
          onCommit={(chosen) => set("color")(colorText(chosen))}
        />
        <SelectField
          label={t("Linetype")}
          value={linetype.kind === "same" ? linetype.value : null}
          varies={linetype.kind === "varies"}
          options={linetypeOptions}
          onCommit={set("linetype")}
        />
        {compact ? null : (
          <>
            <ValueField
              label={t("Linetype scale")}
              numeric
              value={ltscale.kind === "same" ? formatNumber(ltscale.value, locale) : ""}
              {...(ltscale.kind === "varies" ? { placeholder: t("Varies") } : {})}
              onCommit={set("ltscale", numberOrUndefined)}
            />
            <SelectField
              label={t("Lineweight")}
              value={lineweight.kind === "same" ? lineweightValue(lineweight.value) : null}
              varies={lineweight.kind === "varies"}
              options={lineweightOptions}
              onCommit={set("lineweight", lineweightParam)}
            />
            <SelectField
              label={t("Transparency")}
              value={transparency.kind === "same" ? transparency.value : null}
              varies={transparency.kind === "varies"}
              options={transparencyOptions}
              onCommit={set("transparency")}
            />
          </>
        )}
      </Group>
      {only === undefined ? null : <GeometryGroup object={only} apply={apply} />}
    </>
  );
}

function numberOrUndefined(value: string): JsonValue | undefined {
  return parseNumber(value);
}

/** The select value of a lineweight in hundredths of a millimetre: a keyword or millimetres. */
function lineweightValue(value: number): string {
  if (value === -1) return "ByLayer";
  if (value === -2) return "ByBlock";
  if (value < 0) return "Default";
  return String(value / 100);
}

function lineweightParam(value: string): JsonValue {
  return value === "ByLayer" || value === "ByBlock" || value === "Default" ? value : Number(value);
}

function GeometryGroup({
  object,
  apply,
}: {
  object: PropObject;
  apply: (params: { [key: string]: JsonValue }) => Promise<string | null>;
}) {
  const { t, locale } = useI18n();
  const labels: Record<GeometryLabel, string> = {
    Start: t("Start"),
    End: t("End"),
    Center: t("Center"),
    Radius: t("Radius"),
    Diameter: t("Diameter"),
    Circumference: t("Circumference"),
    Area: t("Area"),
    Length: t("Length"),
    Angle: t("Angle"),
    "Start angle": t("Start angle"),
    "End angle": t("End angle"),
    "Arc length": t("Arc length"),
    "Total angle": t("Total angle"),
    Text: t("Text"),
    Height: t("Height"),
    Width: t("Width"),
    Rotation: t("Rotation"),
    Position: t("Position"),
    Closed: t("Closed"),
  };
  const fields = geometryFields(object.type)
    .map((field) => ({ field, value: field.read(object) }))
    .filter(
      (entry): entry is { field: GeometryField; value: number | string | boolean } =>
        entry.value !== undefined,
    );
  const bounds = object.bounds;
  if (fields.length === 0 && bounds === undefined) return null;
  const point = (p: readonly [number, number]) => `${coordinate(p[0])}, ${coordinate(p[1])}`;
  return (
    <Group title={t("Geometry")}>
      {fields.map(({ field, value }) => {
        const label = labels[field.key];
        const param = field.param;
        if (typeof value === "boolean") {
          return param === undefined ? (
            <ReadOnlyField key={field.key} label={label} value={value ? t("Yes") : t("No")} />
          ) : (
            <CheckField
              key={field.key}
              label={label}
              checked={value}
              onCommit={(next) => apply({ [param]: next })}
            />
          );
        }
        const shown = typeof value === "number" ? formatNumber(value, locale) : value;
        if (param === undefined) return <ReadOnlyField key={field.key} label={label} value={shown} />;
        return (
          <ValueField
            key={field.key}
            label={label}
            value={shown}
            numeric={isNumeric(field.kind)}
            onCommit={async (typed) => {
              if (!isNumeric(field.kind)) return apply({ [param]: typed });
              const n = parseNumber(typed);
              return n === undefined ? t("Enter a number.") : apply({ [param]: n });
            }}
          />
        );
      })}
      {bounds === undefined ? null : (
        <FieldRow label={t("Bounds")}>
          <span className="block truncate text-ui text-text-dim">{`${point(bounds[0])} – ${point(bounds[1])}`}</span>
        </FieldRow>
      )}
    </Group>
  );
}

function isNumeric(kind: FieldKind): boolean {
  return kind === "number" || kind === "angle";
}
