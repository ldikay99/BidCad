import { type CSSProperties, type KeyboardEvent, memo, useRef, useState } from "react";
import { INDEX_GREY_ROW, INDEX_STANDARD_ROW, indexColorRgb, indexGridRows, rgbToHex } from "./colorModel.ts";
import { type ColorPickerLabels, describeIndex } from "./labels.ts";

export interface IndexGridProps {
  /** The selected slot, or `null` when the current colour is not an index colour. */
  selected: number | null;
  /** Hue columns of the generated range: 24 on wide screens, 12 on phones and touch screens. */
  columns: number;
  labels: ColorPickerLabels;
  /** A cell was activated (click, tap, Enter, Space). */
  onPick: (index: number) => void;
}

interface Section {
  key: string;
  caption: string;
  rows: readonly (readonly number[])[];
}

/* Opening the picker must be cheap (R-42): cell styles and names are computed once, row layouts once per column count. */
const STYLE_BY_SLOT: readonly CSSProperties[] = Array.from(
  { length: 256 },
  (_, slot) => ({ "--bc-swatch": rgbToHex(indexColorRgb(slot)) }) as CSSProperties,
);
const NAMES_BY_LABELS = new WeakMap<ColorPickerLabels, string[]>();
const ROWS_BY_COLUMNS = new Map<number, number[][]>();

function namesFor(labels: ColorPickerLabels): string[] {
  let names = NAMES_BY_LABELS.get(labels);
  if (names === undefined) {
    names = Array.from({ length: 256 }, (_, slot) => (slot === 0 ? "" : describeIndex(slot, labels)));
    NAMES_BY_LABELS.set(labels, names);
  }
  return names;
}

function rowsFor(columns: number): number[][] {
  let rows = ROWS_BY_COLUMNS.get(columns);
  if (rows === undefined) {
    rows = indexGridRows(columns);
    ROWS_BY_COLUMNS.set(columns, rows);
  }
  return rows;
}

interface CellProps {
  slot: number;
  name: string;
  selected: boolean;
  tabbable: boolean;
}

/** One colour cell. Memoised: choosing a colour re-renders two cells, not 255. Events are handled by the grid. */
const Cell = memo(function Cell({ slot, name, selected, tabbable }: CellProps) {
  return (
    // biome-ignore lint/a11y/useSemanticElements: a gridcell holds a colour choice, not tabular data.
    <button
      type="button"
      role="gridcell"
      tabIndex={tabbable ? 0 : -1}
      aria-selected={selected}
      aria-label={name}
      data-slot={slot}
      className="bc-color-cell"
      style={STYLE_BY_SLOT[slot]}
    />
  );
});

/**
 * The 255 index colours as one accessible grid: the standard colours 1 to 9, the greys 250 to 255, then the
 * generated range as hue columns by tone rows. One tab stop (roving), arrows move between cells, Home/End jump
 * to the row ends, Ctrl+Home/End to the first and last cell, Enter or Space (the button's own) picks.
 */
export function IndexGrid({ selected, columns, labels, onPick }: IndexGridProps) {
  const root = useRef<HTMLDivElement | null>(null);
  const [focused, setFocused] = useState<number>(selected ?? 1);
  const names = namesFor(labels);
  const sections: readonly Section[] = [
    { key: "standard", caption: labels.standardColors, rows: [INDEX_STANDARD_ROW] },
    { key: "greys", caption: labels.greys, rows: [INDEX_GREY_ROW] },
    { key: "all", caption: labels.allColors, rows: rowsFor(columns) },
  ];
  const rows = sections.flatMap((section) => section.rows);

  const locate = (slot: number): [number, number] => {
    for (let r = 0; r < rows.length; r += 1) {
      const c = rows[r]?.indexOf(slot) ?? -1;
      if (c >= 0) return [r, c];
    }
    return [0, 0];
  };

  const slotOf = (target: EventTarget): number | null => {
    const attribute =
      target instanceof Element ? target.closest("[data-slot]")?.getAttribute("data-slot") : null;
    return attribute === null || attribute === undefined ? null : Number(attribute);
  };

  const focusSlot = (slot: number) => {
    setFocused(slot);
    root.current?.querySelector<HTMLElement>(`[data-slot="${slot}"]`)?.focus();
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const slot = slotOf(event.target);
    if (slot === null) return;
    const [r, c] = locate(slot);
    const row = rows[r] ?? [];
    let next: number | undefined;
    switch (event.key) {
      case "ArrowLeft":
        next = row[Math.max(0, c - 1)];
        break;
      case "ArrowRight":
        next = row[Math.min(row.length - 1, c + 1)];
        break;
      case "ArrowUp": {
        const above = rows[Math.max(0, r - 1)] ?? row;
        next = above[Math.min(c, above.length - 1)];
        break;
      }
      case "ArrowDown": {
        const below = rows[Math.min(rows.length - 1, r + 1)] ?? row;
        next = below[Math.min(c, below.length - 1)];
        break;
      }
      case "Home":
        next = event.ctrlKey ? rows[0]?.[0] : row[0];
        break;
      case "End":
        next = event.ctrlKey ? rows[rows.length - 1]?.at(-1) : row[row.length - 1];
        break;
      default:
        return;
    }
    event.preventDefault();
    if (next !== undefined) focusSlot(next);
  };

  return (
    // biome-ignore lint/a11y/useSemanticElements: a grid of choices; the table element would announce data semantics.
    <div
      ref={root}
      role="grid"
      aria-label={labels.indexGrid}
      className="bc-color-grid"
      onKeyDown={onKeyDown}
      onFocus={(event) => {
        const slot = slotOf(event.target);
        if (slot !== null) setFocused(slot);
      }}
      onClick={(event) => {
        const slot = slotOf(event.target);
        if (slot === null) return;
        setFocused(slot);
        onPick(slot);
      }}
      style={{ "--bc-grid-columns": columns } as CSSProperties}
    >
      {sections.map((section) => (
        // biome-ignore lint/a11y/useSemanticElements: a group of grid rows with a name; there is no table here.
        <div key={section.key} role="rowgroup" aria-label={section.caption} className="bc-color-section">
          <span aria-hidden="true" className="bc-color-caption">
            {section.caption}
          </span>
          {section.rows.map((row) => (
            // The key is the first slot of the row: unique and stable.
            // biome-ignore lint/a11y/useSemanticElements: see the grid above.
            // biome-ignore lint/a11y/useFocusableInteractive: a row is a container; its cells take the focus.
            <div key={row[0]} role="row" className="bc-color-row" data-section={section.key}>
              {row.map((slot) => (
                <Cell
                  key={slot}
                  slot={slot}
                  name={names[slot] ?? ""}
                  selected={slot === selected}
                  tabbable={slot === focused}
                />
              ))}
            </div>
          ))}
        </div>
      ))}
    </div>
  );
}
