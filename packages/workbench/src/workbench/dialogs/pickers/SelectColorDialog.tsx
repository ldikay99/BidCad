import type { ColorInfo } from "@bidcad/engine-client";
import { Button, cx, Field, Input, Tabs, TabsContent, TabsList, TabsTrigger } from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { useI18n } from "../../../i18n/index.ts";
import { swatchColor } from "../../palettes/format.ts";
import { useValueText } from "../../palettes/useValueText.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { NumberInput } from "../common/NumberInput.tsx";
import { GRAY_INDEXES, hexFromRgb, paletteRows, rgbFromHex, STANDARD_INDEXES, sameColor } from "./colors.ts";

export interface SelectColorDialogProps {
  /** The colour the dialog starts on. */
  value: ColorInfo;
  /**
   * The colour the dialog starts on as the engine resolved it (`#rrggbb`): the preview shows it exactly
   * while that colour stays chosen, instead of the palette's approximation.
   */
  valueRgb?: string | undefined;
  /** ByLayer and ByBlock are offered (a layer's colour is always an index or a true colour). */
  allowByLayer?: boolean;
  allowByBlock?: boolean;
  /** Called with the chosen colour on OK; a refusal (a rejected promise) keeps the dialog open. */
  onSelect: (color: ColorInfo) => void | Promise<void>;
  onClose: () => void;
}

const ROWS = paletteRows();

/** Select Color: the 255-colour index palette (with ByLayer and ByBlock) and true colour. */
export function SelectColorDialog({
  value,
  valueRgb,
  allowByLayer = false,
  allowByBlock = false,
  onSelect,
  onClose,
}: SelectColorDialogProps) {
  const { t } = useI18n();
  const words = useValueText();
  const [color, setColor] = useState<ColorInfo>(value);
  const [rgb, setRgb] = useState<[number, number, number]>(() =>
    value.kind === "rgb" ? (rgbFromHex(value.value) ?? [255, 255, 255]) : [255, 255, 255],
  );
  const ids = { index: useId(), r: useId(), g: useId(), b: useId(), hex: useId() };
  const [hexDraft, setHexDraft] = useState<string | null>(null);

  const chooseRgb = (next: [number, number, number]) => {
    setRgb(next);
    setHexDraft(null);
    setColor({ kind: "rgb", value: hexFromRgb(...next) });
  };
  const currentIndex = color.kind === "index" ? color.value : 7;
  const preview = swatchColor(color, sameColor(color, value) ? valueRgb : undefined);

  return (
    <DialogFrame
      title={t("Select Color")}
      description={t("Choose an index color or a true color.")}
      size="lg"
      onClose={onClose}
      onApply={async () => {
        await onSelect(color);
      }}
      showApply={false}
    >
      <Tabs defaultValue={value.kind === "rgb" ? "true" : "index"} className="flex flex-col">
        <TabsList aria-label={t("Color kinds")} className="border-b border-panel-border">
          <TabsTrigger value="index">{t("Index Color")}</TabsTrigger>
          <TabsTrigger value="true">{t("True Color")}</TabsTrigger>
        </TabsList>
        <TabsContent value="index" className="flex flex-col gap-2 pt-3">
          {allowByLayer || allowByBlock ? (
            <div className="flex gap-2">
              {allowByLayer ? (
                <Button
                  aria-pressed={color.kind === "byLayer"}
                  className="aria-pressed:border-accent"
                  onClick={() => setColor({ kind: "byLayer" })}
                >
                  {t("ByLayer")}
                </Button>
              ) : null}
              {allowByBlock ? (
                <Button
                  aria-pressed={color.kind === "byBlock"}
                  className="aria-pressed:border-accent"
                  onClick={() => setColor({ kind: "byBlock" })}
                >
                  {t("ByBlock")}
                </Button>
              ) : null}
            </div>
          ) : null}
          <fieldset className="m-0 flex gap-px border-0 p-0">
            <legend className="sr-only">{t("Standard colors")}</legend>
            {STANDARD_INDEXES.map((index) => (
              <Swatch key={index} index={index} chosen={color} onChoose={setColor} large />
            ))}
          </fieldset>
          <fieldset className="m-0 flex flex-col gap-px border-0 p-0">
            <legend className="sr-only">{t("Palette")}</legend>
            {ROWS.map((row) => (
              <div key={row[0]} className="flex gap-px">
                {row.map((index) => (
                  <Swatch key={index} index={index} chosen={color} onChoose={setColor} />
                ))}
              </div>
            ))}
          </fieldset>
          <fieldset className="m-0 flex gap-px border-0 p-0">
            <legend className="sr-only">{t("Grays")}</legend>
            {GRAY_INDEXES.map((index) => (
              <Swatch key={index} index={index} chosen={color} onChoose={setColor} large />
            ))}
          </fieldset>
          <Field label={t("Color index")} htmlFor={ids.index}>
            <NumberInput
              id={ids.index}
              value={currentIndex}
              integer
              min={1}
              max={255}
              onValueChange={(index) => setColor({ kind: "index", value: index })}
            />
          </Field>
        </TabsContent>
        <TabsContent value="true" className="grid grid-cols-[1fr_96px] gap-4 pt-3">
          <div className="flex flex-col gap-1">
            {(
              [
                ["r", t("Red")],
                ["g", t("Green")],
                ["b", t("Blue")],
              ] as const
            ).map(([key, label], position) => (
              <Field key={key} label={label} htmlFor={ids[key]}>
                <NumberInput
                  id={ids[key]}
                  value={rgb[position] ?? 0}
                  integer
                  min={0}
                  max={255}
                  onValueChange={(n) => {
                    const next: [number, number, number] = [rgb[0], rgb[1], rgb[2]];
                    next[position] = n;
                    chooseRgb(next);
                  }}
                />
              </Field>
            ))}
            <Field label={t("Hex")} htmlFor={ids.hex}>
              <Input
                id={ids.hex}
                value={hexDraft ?? hexFromRgb(...rgb)}
                aria-invalid={hexDraft !== null && rgbFromHex(hexDraft) === null ? true : undefined}
                onChange={(event) => {
                  const text = event.target.value;
                  setHexDraft(text);
                  const parsed = rgbFromHex(text);
                  if (parsed !== null) {
                    setRgb(parsed);
                    setColor({ kind: "rgb", value: hexFromRgb(...parsed) });
                  }
                }}
                onBlur={() => setHexDraft(null)}
              />
            </Field>
          </div>
          <div
            role="img"
            aria-label={t("Chosen color")}
            className="h-20 rounded-bc border border-field-border"
            style={{ backgroundColor: color.kind === "rgb" ? color.value : hexFromRgb(...rgb) }}
          />
        </TabsContent>
      </Tabs>
      <div className="flex items-center gap-2 text-ui">
        <span className="text-text-dim">{t("Color")}</span>
        <span
          role="img"
          aria-label={words.color(color)}
          className="block size-4 rounded-sm border border-field-border"
          style={preview === null ? undefined : { backgroundColor: preview }}
        />
        <output aria-label={t("Chosen color")} className="text-text">
          {words.color(color)}
        </output>
      </div>
    </DialogFrame>
  );
}

function Swatch({
  index,
  chosen,
  onChoose,
  large = false,
}: {
  index: number;
  chosen: ColorInfo;
  onChoose: (color: ColorInfo) => void;
  large?: boolean;
}) {
  const color: ColorInfo = { kind: "index", value: index };
  const paint = swatchColor(color);
  const pressed = sameColor(chosen, color);
  return (
    <button
      type="button"
      // The color index field is the keyboard path to every colour; the grid is for the pointer.
      tabIndex={-1}
      aria-label={String(index)}
      aria-pressed={pressed}
      title={String(index)}
      onClick={() => onChoose(color)}
      className={cx(
        "shrink-0 border border-transparent aria-pressed:border-text aria-pressed:outline-2 aria-pressed:outline-accent",
        large ? "h-5 w-8" : "h-3.5 w-[14px]",
      )}
      style={paint === null ? undefined : { backgroundColor: paint }}
    />
  );
}
