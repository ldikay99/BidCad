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
import { chosenPicture, renderPrefsOf } from "./renderPrefs.ts";

/** How the picture lies on the view: the view dashed, the picture filled, to scale. */
function FramingDiagram({ picture, view }: { picture: Size; view: Size }) {
  const ratio = heightOverView(picture, view);
  // Heights in units of the view's height; the box holds the taller of the two.
  const tallest = Math.max(1, ratio);
  const width = 56;
  const viewHeight = (width * view.height) / view.width;
  const scale = Math.min(1, 56 / (viewHeight * tallest));
  const w = width * scale;
  const h = viewHeight * scale;
  const box = h * tallest;
  return (
    <svg
      aria-hidden="true"
      focusable="false"
      width={w + 4}
      height={box + 4}
      viewBox={`0 0 ${w + 4} ${box + 4}`}
      className="shrink-0"
    >
      <rect
        x="2"
        y={2 + (box - h * ratio) / 2}
        width={w}
        height={h * ratio}
        className="fill-accent/30 stroke-accent"
      />
      <rect
        x="2"
        y={2 + (box - h) / 2}
        width={w}
        height={h}
        className="fill-none stroke-text"
        strokeDasharray="3 2"
      />
    </svg>
  );
}

/** What of the view will be in the picture, in words and as a drawing. */
function Framing({ picture }: { picture: Size }) {
  const { t, locale } = useI18n();
  const prefs = renderPrefsOf(useEngineSession());
  const view = useStore(prefs, (s) => s.view);
  const current = useStore(prefs, (s) => s.cameras.includes(""));
  const on = useEngineState(is3d);
  const times = (n: number) => new Intl.NumberFormat(locale, { maximumFractionDigits: 1 }).format(n);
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
          ? t(
              "The picture is as wide as the view and {n} times as tall: it also takes in what is above and below.",
              { n: times(ratio) },
            )
          : ratio < 0.99
            ? t("The picture is as wide as the view. What is dimmed above and below stays out.")
            : t("The picture is what the view shows.")}
      </p>
    </div>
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
  const widthId = useId();
  const heightId = useId();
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
          <Field label={t("Width (pixels)")} htmlFor={widthId}>
            <NumberInput
              id={widthId}
              integer
              min={MIN_SIDE}
              max={MAX_SIDE}
              value={state.custom.width}
              onValueChange={(width) => prefs.getState().setCustom({ width })}
            />
          </Field>
          <Field label={t("Height (pixels)")} htmlFor={heightId}>
            <NumberInput
              id={heightId}
              integer
              min={MIN_SIDE}
              max={MAX_SIDE}
              value={state.custom.height}
              onValueChange={(height) => prefs.getState().setCustom({ height })}
            />
          </Field>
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
