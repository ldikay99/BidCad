import type { JsonValue } from "@bidcad/engine-client";
import {
  Button,
  Checkbox,
  ColorSwatchButton,
  cx,
  Field,
  IconButton,
  parseHex,
  rgbColor,
  Select,
  Slider,
} from "@bidcad/ui-kit";
import { type KeyboardEvent, useId } from "react";
import { useI18n } from "../../../i18n/index.ts";
import { str } from "../../dialogs/common/json.ts";
import { NumberInput } from "../../dialogs/common/NumberInput.tsx";
import { useColorPickerLabels } from "../../dialogs/pickers/colorLabels.ts";
import { hexColor } from "../swatch.ts";
import {
  blendNames,
  fromSlider,
  type Layer,
  type LayerKinds,
  layerNames,
  layerValues,
  lengthText,
  maskNames,
  toSlider,
} from "./layers.ts";

type Fields = Record<string, JsonValue>;

/** One layer: a switch, how much of it, its size, and the rest under "More". */
export function LayerRow({
  layer,
  kinds,
  first,
  last,
  open,
  dragged,
  onOpen,
  onDraft,
  onChange,
  onMove,
  onRemove,
  onDrag,
  onDrop,
}: {
  layer: Layer;
  kinds: LayerKinds;
  /** The lowest and the top one. */
  first: boolean;
  last: boolean;
  open: boolean;
  dragged: boolean;
  onOpen: () => void;
  /** While a slider moves: only shown. */
  onDraft: (fields: Fields) => void;
  onChange: (fields: Fields) => void;
  /** 1 up, -1 down. */
  onMove: (by: 1 | -1) => void;
  onRemove: () => void;
  onDrag: (on: boolean) => void;
  /** Another layer is held over this one, and let go on it. */
  onDrop: (() => void) | undefined;
}) {
  const { t, locale } = useI18n();
  const labels = useColorPickerLabels();
  const moreId = useId();
  const v = layerValues(layer, kinds);
  const picture = layer.kind === "picture" ? str(layer.picture) : "";
  const kind = layerNames(t)[layer.kind] ?? layer.kind;
  const name = picture === "" ? kind : `${kind}: ${picture}`;
  const percent = (x: number) =>
    new Intl.NumberFormat(locale, { style: "percent", maximumFractionDigits: 0 }).format(x);
  const handleKey = (e: KeyboardEvent) => {
    if (e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
      e.preventDefault();
      onMove(e.key === "ArrowUp" ? 1 : -1);
    }
  };
  const slider = (
    label: string,
    value: number,
    range: readonly [number, number],
    text: string,
    fields: (v: number) => Fields,
  ) => (
    <Field label={label}>
      <div className="flex items-center gap-2">
        <Slider
          className="min-w-0 flex-1"
          label={t("{what} of {layer}", { what: label, layer: name })}
          min={range[0]}
          max={range[1]}
          value={value}
          valueText={text}
          onValueChange={(x) => onDraft(fields(x))}
          onValueCommit={(x) => onChange(fields(x))}
        />
        <span className="w-14 shrink-0 text-end text-xs text-text-dim tabular-nums">{text}</span>
      </div>
    </Field>
  );
  const choices = (names: Readonly<Record<string, string>>, all: readonly string[]) =>
    all.map((value) => ({ value, label: names[value] ?? value }));

  return (
    <li
      data-layer={layer.kind}
      onKeyDown={handleKey}
      onDragOver={(e) => {
        if (onDrop !== undefined) e.preventDefault();
      }}
      onDrop={(e) => {
        e.preventDefault();
        onDrop?.();
      }}
      className={cx(
        "flex flex-col gap-1 rounded-bc border border-panel-border bg-chrome-alt p-2",
        dragged && "opacity-50",
        !v.on && "text-text-dim",
      )}
    >
      <div className="flex items-center gap-1">
        <span
          draggable
          aria-hidden="true"
          title={t("Drag to reorder")}
          className="cursor-grab px-1 text-text-dim select-none"
          onDragStart={(e) => {
            e.dataTransfer.effectAllowed = "move";
            e.dataTransfer.setData("text/plain", name);
            onDrag(true);
          }}
          onDragEnd={() => onDrag(false)}
        >
          ⠿
        </span>
        <Checkbox
          checked={v.on}
          onCheckedChange={(on) => onChange({ on: on === true })}
          labelClassName="flex-1"
        >
          {name}
        </Checkbox>
        <IconButton icon="chevron-up" label={t("Move up")} disabled={last} onClick={() => onMove(1)} />
        <IconButton icon="chevron-down" label={t("Move down")} disabled={first} onClick={() => onMove(-1)} />
        <IconButton icon="erase" label={t("Remove {name}", { name })} onClick={onRemove} />
      </div>
      {slider(t("Amount"), Math.round(v.amount * 100), [0, 100], percent(v.amount), (x) => ({
        amount: x / 100,
      }))}
      {slider(
        t("Size"),
        toSlider(v.scale, v.scaleFrom, v.scaleTo),
        [0, 1000],
        lengthText(v.scale, locale),
        (x) => ({ scale: fromSlider(x, v.scaleFrom, v.scaleTo) }),
      )}
      <div className="flex gap-1">
        <Button aria-expanded={open} aria-controls={moreId} onClick={onOpen}>
          {open ? t("Less") : t("More")}
        </Button>
        {picture === "" ? (
          <Button onClick={() => onChange({ seed: (v.seed + 1) % 65536 })}>{t("Another arrangement")}</Button>
        ) : null}
      </div>
      {open ? (
        <div id={moreId} className="flex flex-col gap-1">
          <Field label={t("Colour")}>
            <ColorSwatchButton
              label={t("Colour of {name}", { name })}
              value={rgbColor(parseHex(hexColor(v.color ?? [1, 1, 1])) ?? { r: 255, g: 255, b: 255 })}
              labels={labels}
              closeLabel={t("Close")}
              onCommit={(c) => {
                if (c.kind === "rgb") onChange({ color: hexColor([c.r / 255, c.g / 255, c.b / 255]) });
              }}
            />
          </Field>
          {v.roughness === null
            ? null
            : slider(t("Roughness"), Math.round(v.roughness * 100), [0, 100], percent(v.roughness), (x) => ({
                roughness: x / 100,
              }))}
          {v.height === null ? null : (
            <Field label={t("Relief (mm)")}>
              <NumberInput
                aria-label={t("Relief (mm)")}
                min={-1000}
                max={1000}
                value={Number((v.height * 1000).toPrecision(4))}
                onValueChange={(x) => onChange({ height: x / 1000 })}
              />
            </Field>
          )}
          {v.speed === null
            ? null
            : slider(
                t("Speed"),
                Math.round(v.speed * 100),
                [0, Math.max(200, Math.round(v.speed * 100))],
                new Intl.NumberFormat(locale, { maximumFractionDigits: 2 }).format(v.speed),
                (x) => ({ speed: x / 100 }),
              )}
          <Field label={t("Where")}>
            <Select
              aria-label={t("Where")}
              value={v.mask.by}
              onValueChange={(by) => onChange({ mask: { by } })}
              options={choices(
                maskNames(t),
                kinds.masks.map((m) => m.by),
              )}
            />
          </Field>
          {v.mask.by === "none" ? null : (
            <div className="grid grid-cols-2 gap-1">
              {(["from", "to"] as const).map((end) => {
                const label = end === "from" ? t("None of it at") : t("All of it at");
                return (
                  <Field key={end} label={label}>
                    <NumberInput
                      aria-label={label}
                      min={-1000}
                      max={1000}
                      value={v.mask[end]}
                      onValueChange={(x) => onChange({ mask: { ...v.mask, [end]: x } })}
                    />
                  </Field>
                );
              })}
            </div>
          )}
          <Field label={t("How it mixes")}>
            <Select
              aria-label={t("How it mixes")}
              value={v.blend}
              onValueChange={(blend) => onChange({ blend })}
              options={choices(blendNames(t), kinds.blends)}
            />
          </Field>
          <Checkbox
            checked={v.space === "world"}
            onCheckedChange={(on) => onChange({ space: on === true ? "world" : "object" })}
          >
            {t("Goes on from object to object")}
          </Checkbox>
        </div>
      ) : null}
    </li>
  );
}
