import { Tabs as TabsPrimitive } from "radix-ui";
import { type CSSProperties, type KeyboardEvent, useState } from "react";
import { cx } from "../cx.ts";
import { useBreakpoint } from "../useBreakpoint.tsx";
import { ColorField } from "./ColorField.tsx";
import {
  BY_BLOCK,
  BY_LAYER,
  type ColorValue,
  colorsEqual,
  colorToRgb,
  type Hsv,
  hslToRgb,
  hsvToRgb,
  indexColor,
  parseHex,
  type Rgb,
  rgbColor,
  rgbToHex,
  rgbToHsl,
  rgbToHsv,
} from "./colorModel.ts";
import { EyedropperGlyph } from "./EyedropperGlyph.tsx";
import { IndexGrid } from "./IndexGrid.tsx";
import { type ColorPickerLabels, describeColor, fill, resolveLabels } from "./labels.ts";
import { Surface } from "./Surface.tsx";
import { Swatch } from "./Swatch.tsx";

/** Why a value was committed: a discrete choice (`pick`) or the end of a continuous adjustment (`adjust`). */
export type ColorCommitReason = "pick" | "adjust";

export interface ColorPickerProps {
  /** The current (committed) colour. */
  value: ColorValue;
  /** Live preview: fires while the user drags or types. Apply nothing permanent here. */
  onChange?: (value: ColorValue) => void;
  /**
   * Apply: fires when the user picks a colour (click, Enter, ByLayer, a recent colour, the eyedropper) or
   * finishes an adjustment (pointer released, Enter or blur in a field). One call per undo step.
   */
  onCommit?: (value: ColorValue, reason: ColorCommitReason) => void;
  /** Esc was pressed: the host drops the preview. */
  onCancel?: () => void;
  /** Recently used colours, newest first (the picker shows at most 12). The host stores them. */
  recent?: readonly ColorValue[];
  /** What ByLayer and ByBlock currently resolve to, so the preview shows the real colour. */
  resolvedColor?: ColorValue;
  /** Offer ByLayer (default true). */
  allowByLayer?: boolean;
  /** Offer ByBlock (default true). */
  allowByBlock?: boolean;
  /** The eyedropper shows only where `window.EyeDropper` exists; `false` hides it everywhere. */
  eyeDropper?: boolean;
  /** Strings (already translated); missing ones fall back to English. */
  labels?: Partial<ColorPickerLabels>;
  className?: string;
}

const MAX_RECENT = 12;

interface EyeDropperLike {
  open: (options?: { signal?: AbortSignal }) => Promise<{ sRGBHex: string }>;
}

function eyeDropperCtor(): (new () => EyeDropperLike) | null {
  if (typeof window === "undefined") return null;
  const ctor = (window as unknown as { EyeDropper?: new () => EyeDropperLike }).EyeDropper;
  return typeof ctor === "function" ? ctor : null;
}

const clampInt = (n: number, min: number, max: number) => Math.min(max, Math.max(min, Math.round(n)));
const sameRgb = (a: Rgb, b: Rgb) => a.r === b.r && a.g === b.g && a.b === b.b;

/** Parses a whole number in range; `null` for anything else (letters, empty, out of range). */
function parseInRange(text: string, min: number, max: number): number | null {
  if (!/^\s*\d{1,3}\s*$/.test(text)) return null;
  const n = Number(text);
  return n >= min && n <= max ? n : null;
}

function stepper(min: number, max: number) {
  return (current: string, direction: 1 | -1, large: boolean): number | null => {
    const base = Number.parseInt(current, 10);
    const from = Number.isFinite(base) ? base : min;
    return clampInt(from + direction * (large ? 10 : 1), min, max);
  };
}

/**
 * The BidCad colour picker (R-39): index colours (the 255-slot palette), true colour (area, hue slider, RGB,
 * HSL and hex fields), ByLayer, ByBlock, recent colours and, where the platform has one, the eyedropper.
 * Everything is BidCad's own control, keyboard operable and themed with the tokens; there is no native colour
 * input. It is a controlled component: `value` is what is applied, `onChange` previews, `onCommit` applies.
 */
export function ColorPicker({
  value,
  onChange,
  onCommit,
  onCancel,
  recent = [],
  resolvedColor,
  allowByLayer = true,
  allowByBlock = true,
  eyeDropper,
  labels: labelOverrides,
  className,
}: ColorPickerProps) {
  const labels = resolveLabels(labelOverrides);
  const bp = useBreakpoint();
  const [draft, setDraft] = useState<ColorValue>(value);
  const [seen, setSeen] = useState<ColorValue>(value);
  const [tab, setTab] = useState<"index" | "true">(value.kind === "rgb" ? "true" : "index");
  const [hsv, setHsv] = useState<Hsv>(() =>
    rgbToHsv(colorToRgb(value, resolvedColor) ?? { r: 255, g: 255, b: 255 }),
  );
  const [pendingEyedropper, setPendingEyedropper] = useState(false);

  // A new `value` from the host (after an apply, an undo, another selection) replaces the draft.
  if (!colorsEqual(seen, value)) {
    setSeen(value);
    setDraft(value);
  }

  const draftRgb = colorToRgb(draft, resolvedColor);
  // Keep the hue and saturation the user is working with when the colour is a grey or the draft changed outside.
  const hsvRgb = hsvToRgb(hsv);
  if (draftRgb !== null && !sameRgb(hsvRgb, draftRgb)) {
    const fresh = rgbToHsv(draftRgb);
    const next = { h: fresh.s === 0 || fresh.v === 0 ? hsv.h : fresh.h, s: fresh.s, v: fresh.v };
    // Only adopt a state that maps back to the draft, so this can never loop.
    if (sameRgb(hsvToRgb(next), draftRgb)) setHsv(next);
  }
  const rgb = draftRgb ?? hsvRgb;

  const change = (next: ColorValue) => {
    setDraft(next);
    onChange?.(next);
  };
  const commit = (next: ColorValue, reason: ColorCommitReason) => {
    setDraft(next);
    onChange?.(next);
    onCommit?.(next, reason);
  };
  const commitDraft = () => commit(draft, "adjust");

  const setFromHsv = (next: Hsv) => {
    setHsv(next);
    change(rgbColor(hsvToRgb(next)));
  };
  const setFromRgb = (next: Rgb) => {
    const fresh = rgbToHsv(next);
    setHsv({ h: fresh.s === 0 || fresh.v === 0 ? hsv.h : fresh.h, s: fresh.s, v: fresh.v });
    change(rgbColor(next));
  };

  const hsl = rgbToHsl(rgb);
  const hslNow = { h: hsv.h, s: hsl.s, l: hsl.l };

  const canEyedrop = eyeDropper !== false && eyeDropperCtor() !== null;
  const pickFromScreen = async () => {
    const Ctor = eyeDropperCtor();
    if (Ctor === null || pendingEyedropper) return;
    setPendingEyedropper(true);
    try {
      const result = await new Ctor().open();
      const parsed = parseHex(result.sRGBHex);
      if (parsed !== null) commit(rgbColor(parsed), "pick");
    } catch {
      // Cancelled with Esc: nothing to do.
    } finally {
      setPendingEyedropper(false);
    }
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key === "Escape" && !event.defaultPrevented) {
      onCancel?.();
    }
  };

  const columns = bp.coarse || bp.width === "xs" || bp.width === "s" ? 12 : 24;
  const selectedIndex = draft.kind === "index" ? draft.index : null;
  const recentList = recent.slice(0, MAX_RECENT);

  const channel = (key: "r" | "g" | "b", label: string) => (
    <ColorField
      label={key.toUpperCase()}
      name={label}
      display={String(rgb[key])}
      parse={(text) => parseInRange(text, 0, 255)}
      onLive={(n) => setFromRgb({ ...rgb, [key]: Number(n) })}
      onEnd={commitDraft}
      step={stepper(0, 255)}
    />
  );

  return (
    // biome-ignore lint/a11y/useSemanticElements: a labelled group of controls, not a form fieldset.
    <div
      role="group"
      aria-label={labels.title}
      className={cx("bc-color-picker", className)}
      onKeyDown={onKeyDown}
    >
      <div className="bc-color-header">
        <Swatch value={draft} resolved={resolvedColor} className="bc-color-preview" />
        <output className="bc-color-current">{describeColor(draft, labels)}</output>
        {canEyedrop ? (
          <button
            type="button"
            className="bc-color-tool"
            aria-label={labels.eyedropper}
            disabled={pendingEyedropper}
            onClick={() => {
              void pickFromScreen();
            }}
          >
            <EyedropperGlyph size={16} />
          </button>
        ) : null}
      </div>

      {allowByLayer || allowByBlock ? (
        // biome-ignore lint/a11y/useSemanticElements: a toolbar-like group of two toggle buttons.
        <div role="group" aria-label={labels.logical} className="bc-color-logical">
          {allowByLayer ? (
            <button
              type="button"
              className="bc-color-chip"
              aria-pressed={draft.kind === "bylayer"}
              onClick={() => commit(BY_LAYER, "pick")}
            >
              {labels.byLayer}
            </button>
          ) : null}
          {allowByBlock ? (
            <button
              type="button"
              className="bc-color-chip"
              aria-pressed={draft.kind === "byblock"}
              onClick={() => commit(BY_BLOCK, "pick")}
            >
              {labels.byBlock}
            </button>
          ) : null}
        </div>
      ) : null}

      <TabsPrimitive.Root value={tab} onValueChange={(next) => setTab(next === "true" ? "true" : "index")}>
        <TabsPrimitive.List className="bc-color-tabs" aria-label={labels.title}>
          <TabsPrimitive.Trigger value="index" className="bc-color-tab">
            {labels.indexTab}
          </TabsPrimitive.Trigger>
          <TabsPrimitive.Trigger value="true" className="bc-color-tab">
            {labels.trueColorTab}
          </TabsPrimitive.Trigger>
        </TabsPrimitive.List>

        <TabsPrimitive.Content value="index" className="bc-color-pane" tabIndex={-1}>
          <IndexGrid
            selected={selectedIndex}
            columns={columns}
            labels={labels}
            onPick={(index) => commit(indexColor(index), "pick")}
          />
          <div className="bc-color-fields">
            <ColorField
              label={labels.indexNumber}
              display={selectedIndex === null ? "" : String(selectedIndex)}
              parse={(text) => parseInRange(text, 1, 255)}
              onLive={(n) => change(indexColor(Number(n)))}
              onEnd={commitDraft}
              step={stepper(1, 255)}
              size={4}
            />
          </div>
        </TabsPrimitive.Content>

        <TabsPrimitive.Content value="true" className="bc-color-pane" tabIndex={-1}>
          <Surface
            label={labels.saturationBrightness}
            valueText={fill(labels.saturationBrightnessValue, {
              s: Math.round(hsv.s * 100),
              v: Math.round(hsv.v * 100),
            })}
            axes="xy"
            x={hsv.s}
            y={1 - hsv.v}
            now={hsv.s * 100}
            onMove={(x, y) => setFromHsv({ h: hsv.h, s: x, v: 1 - y })}
            onNudge={(dx, dy) =>
              setFromHsv({
                h: hsv.h,
                s: Math.min(1, Math.max(0, hsv.s + dx / 100)),
                v: Math.min(1, Math.max(0, hsv.v + dy / 100)),
              })
            }
            onEnd={commitDraft}
            className="bc-color-area"
          >
            <span
              aria-hidden="true"
              className="bc-color-area-fill"
              style={{ "--bc-hue": `hsl(${hsv.h} 100% 50%)` } as CSSProperties}
            />
          </Surface>
          <Surface
            label={labels.hueSlider}
            valueText={fill(labels.hueValue, { h: Math.round(hsv.h) })}
            axes="x"
            x={hsv.h / 360}
            y={0}
            now={(hsv.h / 360) * 100}
            onMove={(x) => setFromHsv({ ...hsv, h: Math.min(359, x * 360) })}
            onNudge={(dx) => setFromHsv({ ...hsv, h: Math.min(359, Math.max(0, hsv.h + dx)) })}
            onEnd={commitDraft}
            className="bc-color-hue"
          />
          <div className="bc-color-fields" data-group="rgb">
            {channel("r", labels.red)}
            {channel("g", labels.green)}
            {channel("b", labels.blue)}
          </div>
          <div className="bc-color-fields" data-group="hsl">
            <ColorField
              label="H"
              name={labels.hue}
              display={String(Math.round(hsv.h))}
              parse={(text) => parseInRange(text, 0, 360)}
              onLive={(n) => setFromHsv({ ...hsv, h: Math.min(359, Number(n)) })}
              onEnd={commitDraft}
              step={stepper(0, 360)}
            />
            <ColorField
              label="S"
              name={labels.saturation}
              display={String(Math.round(hslNow.s * 100))}
              parse={(text) => parseInRange(text, 0, 100)}
              onLive={(n) => setFromRgb(hslToRgb({ ...hslNow, s: Number(n) / 100 }))}
              onEnd={commitDraft}
              step={stepper(0, 100)}
            />
            <ColorField
              label="L"
              name={labels.lightness}
              display={String(Math.round(hslNow.l * 100))}
              parse={(text) => parseInRange(text, 0, 100)}
              onLive={(n) => setFromRgb(hslToRgb({ ...hslNow, l: Number(n) / 100 }))}
              onEnd={commitDraft}
              step={stepper(0, 100)}
            />
          </div>
          <div className="bc-color-fields" data-group="hex">
            <ColorField
              label="#"
              name={labels.hex}
              display={rgbToHex(rgb).slice(1)}
              size={8}
              parse={(text) => {
                const parsed = parseHex(text);
                return parsed === null ? null : rgbToHex(parsed);
              }}
              onLive={(hex) => {
                const parsed = parseHex(String(hex));
                if (parsed !== null) setFromRgb(parsed);
              }}
              onEnd={commitDraft}
            />
          </div>
        </TabsPrimitive.Content>
      </TabsPrimitive.Root>

      {recentList.length > 0 ? (
        <RecentRow
          recent={recentList}
          resolved={resolvedColor}
          labels={labels}
          onPick={(c) => commit(c, "pick")}
        />
      ) : null}
    </div>
  );
}

function RecentRow({
  recent,
  resolved,
  labels,
  onPick,
}: {
  recent: readonly ColorValue[];
  resolved: ColorValue | undefined;
  labels: ColorPickerLabels;
  onPick: (value: ColorValue) => void;
}) {
  const [focused, setFocused] = useState(0);
  const move = (event: KeyboardEvent<HTMLDivElement>) => {
    const last = recent.length - 1;
    const keys: Record<string, number> = {
      ArrowLeft: Math.max(0, focused - 1),
      ArrowRight: Math.min(last, focused + 1),
      Home: 0,
      End: last,
    };
    const next = keys[event.key];
    if (next === undefined) return;
    event.preventDefault();
    setFocused(next);
    event.currentTarget.querySelectorAll<HTMLElement>("button")[next]?.focus();
  };
  return (
    // biome-ignore lint/a11y/useSemanticElements: a labelled row of choices with one tab stop.
    <div role="group" aria-label={labels.recent} className="bc-color-recent" onKeyDown={move}>
      {recent.map((color, index) => (
        <button
          // Recent colours are a short list that can repeat a kind; the position is part of the identity.
          // biome-ignore lint/suspicious/noArrayIndexKey: the list is positional and never reordered in place.
          key={`${describeColor(color, labels)}-${index}`}
          type="button"
          tabIndex={index === focused ? 0 : -1}
          className="bc-color-recent-item"
          aria-label={describeColor(color, labels)}
          onFocus={() => setFocused(index)}
          onClick={() => onPick(color)}
        >
          <Swatch value={color} resolved={resolved} />
        </button>
      ))}
    </div>
  );
}
