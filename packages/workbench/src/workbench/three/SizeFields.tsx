import { Button, Checkbox, Field, Select } from "@bidcad/ui-kit";
import { useId } from "react";
import { useStore } from "zustand";
import { useShallow } from "zustand/react/shallow";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { NumberInput } from "../dialogs/common/NumberInput.tsx";
import { is3d } from "./actions.ts";
import { SaveSize } from "./OwnSizes.tsx";
import {
  fits,
  heightOverView,
  largestFit,
  MAX_SIDE,
  MIN_SIDE,
  pixels,
  type Resolution,
  resolutionsFor,
  resolutionValue,
  type Size,
  tallerThanView,
} from "./renderFormats.ts";
import { chosenPicture, MAX_DPI, MIN_DPI, renderPrefsOf, SIZE_UNITS, type SizeUnit } from "./renderPrefs.ts";

/** How the picture lies on the view: the view dashed, the picture filled, to scale. */
function FramingDiagram({ picture, view }: { picture: Size; view: Size }) {
  const ratio = heightOverView(picture, view);
  const scale = Math.min(56 / view.width, 56 / view.height);
  const [w, h] = [view.width * scale, view.height * scale];
  // The largest box of the picture's shape in the view.
  const [pw, ph] = [w / Math.max(1, ratio), h * Math.min(1, ratio)];
  return (
    <svg
      aria-hidden="true"
      focusable="false"
      width={w + 4}
      height={h + 4}
      viewBox={`0 0 ${w + 4} ${h + 4}`}
      className="shrink-0"
    >
      <rect
        x={2 + (w - pw) / 2}
        y={2 + (h - ph) / 2}
        width={pw}
        height={ph}
        className="fill-accent/30 stroke-accent"
      />
      <rect x="2" y="2" width={w} height={h} className="fill-none stroke-text" strokeDasharray="3 2" />
    </svg>
  );
}

/** What of the view will be in the picture, in words and as a drawing. */
function Framing({ picture }: { picture: Size }) {
  const { t } = useI18n();
  const prefs = renderPrefsOf(useEngineSession());
  const view = useStore(prefs, (s) => s.view);
  const current = useStore(prefs, (s) => s.cameras.includes(""));
  const on = useEngineState(is3d);
  if (!current) {
    return (
      <p className="text-xs text-text-dim">
        {t("A saved camera keeps its own view. Tick Current view to frame the picture here.")}
      </p>
    );
  }
  if (!on || view === null || view.width <= 0 || view.height <= 0) {
    return <p className="text-xs text-text-dim">{t("Turn on the 3D view to see the frame.")}</p>;
  }
  const ratio = heightOverView(picture, view);
  return (
    <div className="flex items-center gap-2">
      <FramingDiagram picture={picture} view={view} />
      <p className="min-w-0 text-xs text-text-dim">
        {tallerThanView(picture, view)
          ? t("The picture is as tall as the view. What is dimmed at the sides stays out.")
          : ratio < 0.99
            ? t("The picture is as wide as the view. What is dimmed above and below stays out.")
            : t("The picture is what the view shows.")}
      </p>
    </div>
  );
}

/** The person's own size: in pixels, or as large as it is printed. */
function OwnSize() {
  const { t } = useI18n();
  const prefs = renderPrefsOf(useEngineSession());
  const { custom, unit, dpi } = useStore(
    prefs,
    useShallow((s) => ({ custom: s.custom, unit: s.unit, dpi: s.dpi })),
  );
  const widthId = useId();
  const heightId = useId();
  const dpiId = useId();
  const units: Record<SizeUnit, string> = { px: t("Pixels"), cm: t("Centimetres"), in: t("Inches") };
  const labels: Record<SizeUnit, [string, string]> = {
    px: [t("Width (pixels)"), t("Height (pixels)")],
    cm: [t("Width (cm)"), t("Height (cm)")],
    in: [t("Width (inches)"), t("Height (inches)")],
  };
  const perUnit = unit === "px" ? 1 : unit === "cm" ? dpi / 2.54 : dpi;
  const shown = (n: number) => (unit === "px" ? n : Math.round((n / perUnit) * 100) / 100);
  const field = (id: string, label: string, side: "width" | "height") => (
    <Field label={label} htmlFor={id}>
      <NumberInput
        id={id}
        integer={unit === "px"}
        min={MIN_SIDE / perUnit}
        max={MAX_SIDE / perUnit}
        value={shown(custom[side])}
        onValueChange={(n) =>
          prefs.getState().setCustom({
            [side]: Math.min(MAX_SIDE, Math.max(MIN_SIDE, Math.round(n * perUnit))),
          })
        }
      />
    </Field>
  );
  return (
    <>
      <Field label={t("Measured in")}>
        <Select
          aria-label={t("Measured in")}
          value={unit}
          onValueChange={(v) => prefs.setState({ unit: v as SizeUnit })}
          options={SIZE_UNITS.map((value) => ({ value, label: units[value] }))}
          className="w-full"
        />
      </Field>
      {field(widthId, labels[unit][0], "width")}
      {field(heightId, labels[unit][1], "height")}
      {unit === "px" ? null : (
        <Field label={t("Dots per inch")} htmlFor={dpiId}>
          <NumberInput
            id={dpiId}
            integer
            min={MIN_DPI}
            max={MAX_DPI}
            value={dpi}
            onValueChange={(next) => {
              // It stays as large on paper.
              const side = (n: number) =>
                Math.min(MAX_SIDE, Math.max(MIN_SIDE, Math.round((n / dpi) * next)));
              prefs.setState({ dpi: next });
              prefs.getState().setCustom({ width: side(custom.width), height: side(custom.height) });
            }}
          />
        </Field>
      )}
    </>
  );
}

/** How many pixels, the person's own width and height, and what the frame will hold. */
export function SizeFields() {
  const { t, locale } = useI18n();
  const prefs = renderPrefsOf(useEngineSession());
  const state = useStore(
    prefs,
    useShallow((s) => ({
      shape: s.shape,
      turned: s.turned,
      custom: s.custom,
      view: s.view,
      resolution: s.resolution,
      quality: s.quality,
      thirds: s.thirds,
    })),
  );
  const { resolution, size, fits: fitting } = chosenPicture(state);
  const custom = state.shape === "custom";
  const names: Partial<Record<Resolution, string>> = { s360: t("Small") };
  const sizeFor = (r: Resolution) => {
    if (!custom) return pixels(state, r);
    // An own size keeps its shape and takes the short side asked for.
    return pixels({ ...state, shape: "screen", view: state.custom }, r);
  };
  const options = resolutionsFor(state.shape).map((r) => {
    const s = sizeFor(r);
    const values = { w: s.width, h: s.height, n: resolutionValue(r) };
    const label = r.startsWith("d")
      ? t("{n} dpi ({w} × {h})", values)
      : names[r] !== undefined
        ? t("{name} ({w} × {h})", { ...values, name: names[r] as string })
        : t("{n}p ({w} × {h})", values);
    return { value: r as string, label: fits(s) ? label : t("{size}, too large here", { size: label }) };
  });
  const pick = (value: string) => {
    if (value === "custom") return prefs.getState().choose("custom");
    const r = value as Resolution;
    if (custom) prefs.getState().setCustom(sizeFor(r));
    else prefs.setState({ resolution: r });
  };
  const largest = fitting ? size : largestFit(size);
  const megapixels = new Intl.NumberFormat(locale, { maximumFractionDigits: 1 }).format(
    (size.width * size.height) / 1e6,
  );
  return (
    <div className="flex flex-col gap-2">
      <Field label={t("Size")}>
        <Select
          aria-label={t("Size")}
          value={custom ? "custom" : resolution}
          onValueChange={pick}
          options={[...options, { value: "custom", label: t("Custom size") }]}
          className="w-full"
        />
      </Field>
      {custom ? (
        <>
          <OwnSize />
          <p className="text-xs text-text-dim">
            {t("Each side from {min} to {max} pixels.", { min: MIN_SIDE, max: MAX_SIDE })}
          </p>
          <SaveSize />
        </>
      ) : null}
      <p className="text-xs text-text-dim" data-testid="render-pixels">
        {t("{w} × {h} pixels, {mp} MP", { w: size.width, h: size.height, mp: megapixels })}
      </p>
      {fitting ? null : (
        <div className="flex flex-col items-start gap-1">
          <p role="alert" className="text-xs text-danger">
            {t(
              "This is more than the page has memory for. The largest picture of this shape here is {w} × {h}.",
              { w: largest.width, h: largest.height },
            )}
          </p>
          <Button
            onClick={() => {
              prefs.getState().setCustom(largest);
              prefs.getState().choose("custom");
            }}
          >
            {t("Use {w} × {h}", { w: largest.width, h: largest.height })}
          </Button>
        </div>
      )}
      <Framing picture={size} />
      <Checkbox checked={state.thirds} onCheckedChange={(v) => prefs.setState({ thirds: v === true })}>
        {t("Thirds lines in the view")}
      </Checkbox>
    </div>
  );
}
