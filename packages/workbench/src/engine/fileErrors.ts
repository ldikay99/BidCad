/**
 * Why a drawing file could not be opened, in terms a person can act on (QA1-014). The engine's own text
 * (a parser's line and group code, raw bytes) is for the "Details" disclosure only.
 *
 * A reason is picked by the stable error code the file readers attach to their messages (a bracketed
 * token such as `[dxf.empty]`, see `FILE_ERROR_CODES`), and otherwise by a few well-known parser
 * messages; anything else is the generic reason.
 */
export type OpenFailure = "empty" | "notDrawing" | "truncated" | "tooBig" | "unreadable";

/** The stable codes the file readers use, and the reason each one explains. Unknown codes fall through. */
export const FILE_ERROR_CODES: Readonly<Record<string, OpenFailure>> = {
  "dxf.empty": "empty",
  "dxf.not_dxf": "notDrawing",
  "dxf.bad_group_code": "notDrawing",
  "dxf.truncated": "truncated",
  "dxf.unexpected_eof": "truncated",
  "dxf.too_large": "tooBig",
  "io.too_large": "tooBig",
};

/** `[dxf.empty]`, `[io.too_large]`: a lower-case dotted code in square brackets anywhere in the message. */
const CODE_TOKEN = /\[([a-z][a-z0-9_]*(?:\.[a-z0-9_]+)+)\]/;

/** The stable error code a message carries, when it has one. */
export function fileErrorCode(technical: string): string | null {
  return CODE_TOKEN.exec(technical)?.[1] ?? null;
}

/** Control characters and the bytes around them are noise for a person: shown as `?`, and cut short. */
export function printable(technical: string, max = 400): string {
  // biome-ignore lint/suspicious/noControlCharactersInRegex: control characters are exactly what is stripped.
  const clean = technical.replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f]/g, "?").trim();
  return clean.length > max ? `${clean.slice(0, max)}…` : clean;
}

/** The reason for an engine message: its stable code first, then the parser messages that are known. */
export function openFailureOf(technical: string): OpenFailure {
  const code = fileErrorCode(technical);
  const byCode = code === null ? undefined : FILE_ERROR_CODES[code];
  if (byCode !== undefined) return byCode;
  const text = technical.toLowerCase();
  if (/\bempty\b|no data|zero bytes/.test(text)) return "empty";
  if (/unexpected end|unexpected eof|truncated|ends too early|missing eof/.test(text)) return "truncated";
  if (/too (large|big)|exceeds the limit|size limit/.test(text)) return "tooBig";
  if (/bad group code|not a dxf|not a valid dxf|binary/.test(text)) return "notDrawing";
  return "unreadable";
}
