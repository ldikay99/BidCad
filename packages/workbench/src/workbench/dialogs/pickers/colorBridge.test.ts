import { createI18n } from "@bidcad/i18n";
import es from "@bidcad/i18n/catalogs/es.json";
import { type ColorValue, DEFAULT_COLOR_PICKER_LABELS, indexColor, rgbColor } from "@bidcad/ui-kit";
import { describe, expect, it } from "vitest";
import { colorPickerLabels } from "./colorLabels.ts";
import { fromColorValue, toColorValue, toResolvedValue } from "./colorValue.ts";
import { MAX_RECENT_COLORS, withRecent } from "./recentColors.ts";

describe("engine colours and the picker's values", () => {
  it("round-trips every kind of colour", () => {
    for (const color of [
      { kind: "byLayer" },
      { kind: "byBlock" },
      { kind: "index", value: 30 },
      { kind: "rgb", value: "#336699" },
    ] as const) {
      expect(fromColorValue(toColorValue(color))).toEqual(color);
    }
  });

  it("writes true colours as lower-case #rrggbb and reads them from any case", () => {
    expect(fromColorValue(rgbColor({ r: 255, g: 128, b: 0 }))).toEqual({ kind: "rgb", value: "#ff8000" });
    expect(toColorValue({ kind: "rgb", value: "#FF8000" })).toEqual({ kind: "rgb", r: 255, g: 128, b: 0 });
  });

  it("falls back to index 7 for a true colour it cannot read, never throwing", () => {
    expect(toColorValue({ kind: "rgb", value: "nonsense" })).toEqual({ kind: "index", index: 7 });
  });

  it("reads what the engine resolved a colour to, or nothing", () => {
    expect(toResolvedValue("#c8641e")).toEqual({ kind: "rgb", r: 200, g: 100, b: 30 });
    expect(toResolvedValue("c8641e")).toEqual({ kind: "rgb", r: 200, g: 100, b: 30 });
    expect(toResolvedValue(undefined)).toBeUndefined();
    expect(toResolvedValue(null)).toBeUndefined();
    expect(toResolvedValue("")).toBeUndefined();
  });
});

describe("recent colours", () => {
  it("puts the newest first, drops a repeat and keeps at most twelve", () => {
    let list: readonly ColorValue[] = [];
    for (let i = 1; i <= 15; i += 1) list = withRecent(list, indexColor(i));
    expect(list).toHaveLength(MAX_RECENT_COLORS);
    expect(list[0]).toEqual(indexColor(15));
    list = withRecent(list, indexColor(10));
    expect(list[0]).toEqual(indexColor(10));
    expect(list.filter((c) => c.kind === "index" && c.index === 10)).toHaveLength(1);
  });

  it("does not remember ByLayer or ByBlock: the picker offers them as buttons", () => {
    expect(withRecent([], { kind: "bylayer" })).toEqual([]);
    expect(withRecent([indexColor(1)], { kind: "byblock" })).toEqual([indexColor(1)]);
  });
});

describe("the picker's strings", () => {
  it("are complete in English: every label is text, as the picker's defaults are", () => {
    const labels = colorPickerLabels(createI18n({ locale: "en" }));
    expect(Object.keys(labels).sort()).toEqual(Object.keys(DEFAULT_COLOR_PICKER_LABELS).sort());
    expect(Object.keys(labels.names).sort()).toEqual(Object.keys(DEFAULT_COLOR_PICKER_LABELS.names).sort());
    expect(labels.indexColor).toBe("Index {n}");
  });

  it("are translated to Spanish, with every placeholder kept", () => {
    const labels = colorPickerLabels(createI18n({ locale: "es", catalogs: { es } }));
    expect(labels.indexColor).toBe("Índice {n}");
    expect(labels.trueColor).toBe("Rojo {r}, verde {g}, azul {b} ({hex})");
    expect(labels.saturationBrightnessValue).toBe("Saturación {s} %, brillo {v} %");
    expect(labels.hueValue).toBe("{h} grados");
    expect(labels.names.darkGrey).toBe("Gris oscuro");
    expect(labels.indexTab).toBe("Color indexado");
    expect(labels.recent).toBe("Colores recientes");
    expect(labels.logical).toBe("Colores lógicos");
    expect(labels.eyedropper).toBe("Tomar un color de la pantalla");
  });

  it("is built once per translator", () => {
    const i18n = createI18n({ locale: "en" });
    expect(colorPickerLabels(i18n)).toBe(colorPickerLabels(i18n));
  });
});
