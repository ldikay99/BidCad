// Which sheets are marked to be converted, and how: pure logic of the strip.
import type { PdfSheet } from "./contract.ts";

export interface Choice {
  /** Places in the file, 1 the first. */
  readonly marked: ReadonlySet<number>;
  /** The sheet in front. */
  readonly front: number;
  /** Where a range starts, and what was marked when it was set. */
  readonly anchor: number;
  readonly base: ReadonlySet<number>;
}

/** Nothing is marked at the start, except when the file has one sheet. */
export function startChoice(count: number): Choice {
  const marked = new Set(count === 1 ? [1] : []);
  return { marked, front: 1, anchor: 1, base: marked };
}

/** Brings a sheet to the front; a following range starts here. */
export function bringToFront(choice: Choice, sheet: number): Choice {
  return { marked: choice.marked, front: sheet, anchor: sheet, base: choice.marked };
}

export function toggle(choice: Choice, sheet: number): Choice {
  const marked = new Set(choice.marked);
  if (!marked.delete(sheet)) marked.add(sheet);
  return { marked, front: sheet, anchor: sheet, base: marked };
}

export function setMarked(choice: Choice, sheet: number, on: boolean): Choice {
  return choice.marked.has(sheet) === on ? choice : toggle(choice, sheet);
}

/** Marks from the anchor to `sheet`, in the order shown, on top of what was marked before the range. */
export function markRange(choice: Choice, sheet: number, shown: readonly number[]): Choice {
  const from = shown.indexOf(choice.anchor);
  const to = shown.indexOf(sheet);
  if (to < 0) return choice;
  if (from < 0) return toggle(choice, sheet);
  const marked = new Set(choice.base);
  for (const s of shown.slice(Math.min(from, to), Math.max(from, to) + 1)) marked.add(s);
  return { ...choice, marked, front: sheet };
}

/** Marks every sheet shown; those the filter hides stay as they are. */
export function markAll(choice: Choice, shown: readonly number[]): Choice {
  const marked = new Set(choice.marked);
  for (const s of shown) marked.add(s);
  return { ...choice, marked, base: marked };
}

export function markNone(choice: Choice, shown: readonly number[]): Choice {
  const marked = new Set(choice.marked);
  for (const s of shown) marked.delete(s);
  return { ...choice, marked, base: marked };
}

/** A drawing: lines, with or without pictures. Lists of notes, scans and empty sheets are not. */
export function isDrawing(sheet: PdfSheet): boolean {
  return sheet.kind === "lines" || sheet.kind === "mixed";
}

/** Of the sheets shown, the drawings and nothing else (what the filter hides stays). */
export function markDrawings(
  choice: Choice,
  shown: readonly number[],
  sheets: ReadonlyMap<number, PdfSheet>,
): Choice {
  const marked = new Set(choice.marked);
  for (const s of shown) {
    const sheet = sheets.get(s);
    if (sheet !== undefined && isDrawing(sheet)) marked.add(s);
    else marked.delete(s);
  }
  return { ...choice, marked, base: marked };
}

function words(text: string): string {
  return text.toLocaleLowerCase().replace(/[\s\-_.]+/g, "");
}

/**
 * The sheets whose number or title has the text ("a1" finds "A-101"), or whose place in the file it is. A
 * sheet that is not described yet only matches its place.
 */
export function filterSheets(count: number, sheets: ReadonlyMap<number, PdfSheet>, text: string): number[] {
  const all = Array.from({ length: count }, (_, i) => i + 1);
  const wanted = words(text);
  if (wanted === "") return all;
  return all.filter((place) => {
    if (String(place) === wanted) return true;
    const sheet = sheets.get(place);
    if (sheet === undefined) return false;
    return [sheet.number, sheet.label, sheet.title].some((v) => v !== undefined && words(v).includes(wanted));
  });
}

/** The number of a sheet as a person calls it. */
export function sheetNumber(sheet: PdfSheet): string {
  return sheet.number ?? sheet.label;
}
