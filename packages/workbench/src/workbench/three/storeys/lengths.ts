import { useEffect, useState } from "react";
import { useEngineSession, useEngineState } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { num } from "../../dialogs/common/json.ts";
import { readVar } from "../../dialogs/common/vars.ts";
import { useDrawingUnits } from "../../units/DrawingUnits.tsx";
import { formatLength } from "../../units/format.ts";

/*
 * The lengths of a building as the drawing writes them: metres, or feet and inches for a drawing made
 * in those (architectural or engineering lengths, or inches or feet as its unit). The engine answers in
 * metres; what is typed goes back as a text that the engine reads with its own units.
 */

const INCH = 0.0254;
const SQUARE_FOOT = 0.09290304;
/** A number alone, with a dot or a comma. */
const PLAIN = /^-?\d+(?:[.,]\d+)?$/;

export interface Lengths {
  imperial: boolean;
  /** A length in metres, with its unit. */
  length: (metres: number) => string;
  /** A floor level in metres, signed as on a section. */
  level: (metres: number) => string;
  area: (squareMetres: number) => string;
  /** The unit of a number typed alone, for the label of a field. */
  unit: string;
  /** A length in metres as the text a field starts with. */
  input: (metres: number) => string;
  /** What the engine is asked for a typed text; `null` when nothing was typed. */
  param: (text: string) => string | null;
}

export function lengthsFor(
  locale: string,
  units: { lengthType: number; precision: number; insunits: number },
): Lengths {
  const { lengthType, precision, insunits } = units;
  const imperial = lengthType === 3 || lengthType === 4 || insunits === 1 || insunits === 2;
  const number = new Intl.NumberFormat(locale, { minimumFractionDigits: 2, maximumFractionDigits: 3 });
  const plain = new Intl.NumberFormat(locale, { maximumFractionDigits: 3, useGrouping: false });
  const type = lengthType === 3 ? 3 : 4;
  const places = lengthType === 3 || lengthType === 4 ? Math.min(precision, type === 4 ? 4 : 2) : 2;
  const feet = (metres: number) => formatLength(metres / INCH, type, places);
  const length = (metres: number) => (imperial ? feet(metres) : `${number.format(metres)} m`);
  return {
    imperial,
    length,
    level: (metres) => {
      const zero = Math.abs(metres) < 0.0005;
      const text = length(zero ? 0 : metres);
      if (zero) return `±${text}`;
      return metres > 0 ? `+${text}` : text;
    },
    area: (m2) =>
      imperial
        ? `${new Intl.NumberFormat(locale, { maximumFractionDigits: 0 }).format(m2 / SQUARE_FOOT)} ft²`
        : `${new Intl.NumberFormat(locale, { maximumFractionDigits: 1 }).format(m2)} m²`,
    unit: imperial ? "in" : "m",
    input: (metres) => (imperial ? feet(metres) : plain.format(metres)),
    param: (text) => {
      const typed = text.trim();
      if (typed === "") return null;
      if (!PLAIN.test(typed)) return typed;
      const n = typed.replace(",", ".");
      return imperial ? `${n}"` : n;
    },
  };
}

/** The lengths of the active drawing. */
export function useLengths(): Lengths {
  const { locale } = useI18n();
  const session = useEngineSession();
  const { lengthType, precision } = useDrawingUnits();
  const doc = useEngineState((s) => s.activeDoc);
  const [insunits, setInsunits] = useState(0);
  // biome-ignore lint/correctness/useExhaustiveDependencies: another drawing has another unit.
  useEffect(() => {
    let live = true;
    void readVar(session, "INSUNITS").then((v) => {
      if (live) setInsunits(num(v, 0));
    });
    return () => {
      live = false;
    };
  }, [session, doc]);
  return lengthsFor(locale, { lengthType, precision, insunits });
}
