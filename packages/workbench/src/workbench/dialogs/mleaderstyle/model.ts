import type { JsonValue } from "@bidcad/engine-client";
import { asArray, asObject, bool, type JsonObject, num, str } from "../common/json.ts";

/** A multileader style as `mleaderstyle` reports it. */
export interface MLeaderStyleInfo {
  name: string;
  arrowSize: number;
  textHeight: number;
  /** Space between the landing and the text. */
  landingGap: number;
  /** Length of the landing line. */
  dogleg: number;
  textStyle: string;
  annotative: boolean;
}

export interface MLeaderStyleList {
  current: string;
  styles: MLeaderStyleInfo[];
}

export function styleListFromEngine(answer: JsonValue): MLeaderStyleList {
  const o = asObject(answer);
  const styles = asArray(o.styles)
    .map((raw): MLeaderStyleInfo => {
      const s = asObject(raw);
      return {
        name: str(s.name),
        arrowSize: num(s.arrowSize, 0.18),
        textHeight: num(s.textHeight, 0.18),
        landingGap: num(s.landingGap, 0.09),
        dogleg: num(s.dogleg, 0.36),
        textStyle: str(s.textStyle, "Standard"),
        annotative: bool(s.annotative),
      };
    })
    .filter((s) => s.name !== "");
  return { current: str(o.current, "Standard"), styles };
}

/** The names of the drawing's text styles (`style.list`). */
export function textStyleNames(answer: JsonValue): string[] {
  return asArray(asObject(answer).styles)
    .map((s) => str(asObject(s).name))
    .filter((n) => n !== "");
}

export interface StyleDraft extends MLeaderStyleInfo {
  key: string;
  original: MLeaderStyleInfo | null;
}

export function draftsFromStyles(styles: readonly MLeaderStyleInfo[]): StyleDraft[] {
  return styles.map((s) => ({ ...s, key: s.name, original: s }));
}

export function newStyleDraft(key: string, name: string, basedOn: MLeaderStyleInfo): StyleDraft {
  return { ...basedOn, name, key, original: null };
}

export function uniqueStyleName(drafts: readonly { name: string }[]): string {
  const taken = new Set(drafts.map((d) => d.name.toLowerCase()));
  for (let n = 1; ; n += 1) if (!taken.has(`style${n}`)) return `Style${n}`;
}

const FIELDS = ["arrowSize", "textHeight", "landingGap", "dogleg", "textStyle", "annotative"] as const;

/**
 * The `mleaderstyle` calls that bring the engine's styles to the edited ones: one per new or changed
 * style (never making it current by editing it), then one that makes the wanted style current. The
 * engine has no rename or delete for multileader styles.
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
