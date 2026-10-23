import type { JsonValue } from "@bidcad/engine-client";
import { asArray, asObject, bool, type JsonObject, num, str } from "../common/json.ts";

/** A table style as `tablestyle` reports it. */
export interface TableStyleInfo {
  name: string;
  textHeight: number;
  margin: number;
  /** New tables of the style have a title row. */
  title: boolean;
  /** New tables of the style have a header row. */
  header: boolean;
}

export interface TableStyleList {
  current: string;
  styles: TableStyleInfo[];
}

/** The `tablestyle` answer; anything missing falls back to what a new style starts with. */
export function tableStylesFromEngine(answer: JsonValue): TableStyleList {
  const o = asObject(answer);
  const styles = asArray(o.styles)
    .map((raw): TableStyleInfo => {
      const s = asObject(raw);
      return {
        name: str(s.name),
        textHeight: num(s.textHeight, 0.18),
        margin: num(s.margin, 0.06),
        title: bool(s.title, true),
        header: bool(s.header, true),
      };
    })
    .filter((s) => s.name !== "");
  return { current: str(o.current, "Standard"), styles };
}

/** A style in the manager: the engine's values (absent for a new style) and the edited ones. */
export interface StyleDraft extends TableStyleInfo {
  key: string;
  original: TableStyleInfo | null;
}

export function draftsFromStyles(styles: readonly TableStyleInfo[]): StyleDraft[] {
  return styles.map((s) => ({ ...s, key: s.name, original: s }));
}

/** A new style starts like the one it is made from. */
export function newStyleDraft(key: string, name: string, basedOn: TableStyleInfo): StyleDraft {
  return { ...basedOn, name, key, original: null };
}

export function uniqueStyleName(drafts: readonly { name: string }[]): string {
  const taken = new Set(drafts.map((d) => d.name.toLowerCase()));
  for (let n = 1; ; n += 1) if (!taken.has(`style${n}`)) return `Style${n}`;
}

const FIELDS = ["textHeight", "margin", "title", "header"] as const;

/**
 * The `tablestyle` calls that bring the engine's styles to the edited ones: one per new or changed
 * style (a style is never made current by editing it), then one that makes the wanted style current.
 * The engine has no rename or delete for table styles, so a style keeps its name once it exists.
 */
export function styleCalls(
  drafts: readonly StyleDraft[],
  engineCurrent: string,
  wantedCurrentKey: string,
): JsonObject[] {
  const calls: JsonObject[] = [];
  for (const d of drafts) {
    const params: JsonObject = { name: d.name, current: false };
    let edited = d.original === null;
    for (const field of FIELDS) {
      if (d.original === null || d.original[field] !== d[field]) {
        params[field] = d[field];
        edited = true;
      }
    }
    if (edited) calls.push(params);
  }
  const wanted = drafts.find((d) => d.key === wantedCurrentKey);
  if (wanted !== undefined && wanted.name !== engineCurrent) calls.push({ name: wanted.name, current: true });
  return calls;
}

/** What the Insert Table dialog edits. */
export interface TableSettings {
  style: string;
  columns: number;
  rows: number;
  /** `null`: the engine's default for the style. */
  columnWidth: number | null;
  rowHeight: number | null;
  point: readonly [number, number];
  title: boolean;
  titleText: string;
  header: boolean;
  /** The header cells, comma separated. */
  headerText: string;
}

export const DEFAULT_TABLE: TableSettings = {
  style: "Standard",
  columns: 5,
  rows: 3,
  columnWidth: null,
  rowHeight: null,
  point: [0, 0],
  title: false,
  titleText: "",
  header: false,
  headerText: "",
};

/** The header cells typed as a comma-separated list, padded or cut to the number of columns. */
export function headerCells(text: string, columns: number): string[] {
  const cells = text.split(",").map((c) => c.trim());
  return Array.from({ length: columns }, (_, i) => cells[i] ?? "");
}

/** The JSON form of TABLE for the dialog's settings at `at`. */
export function tableParams(s: TableSettings, at: readonly [number, number]): JsonObject {
  const params: JsonObject = { at: [at[0], at[1]], rows: s.rows, cols: s.columns };
  if (s.columnWidth !== null) params.colWidth = s.columnWidth;
  if (s.rowHeight !== null) params.rowHeight = s.rowHeight;
  if (s.title) params.title = s.titleText;
  if (s.header) params.header = headerCells(s.headerText, s.columns);
  return params;
}

/** The limits the engine puts on a table (rows ≤ 2000, columns 1 to 200). */
export const TABLE_LIMITS = { rows: { min: 1, max: 2000 }, columns: { min: 1, max: 200 } } as const;
