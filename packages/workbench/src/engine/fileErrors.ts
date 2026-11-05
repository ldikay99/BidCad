/**
 * Why a drawing file could not be opened, in terms a person can act on (QA1-014). The engine's own text
 * is for the "Details" disclosure only.
 *
 * A reason is picked by the stable code the engine gives with a file it could not read (the error's
 * `reason`: `file.empty`, `file.not-drawing`, …, see `FILE_ERROR_CODES`), and otherwise by a few
 * well-known words of the message; anything else is the generic reason.
 */
export type OpenFailure = "empty" | "notDrawing" | "truncated" | "tooBig" | "unreadable";

/**
 * The engine's stable file codes (the file readers' `ReadError` codes) and the reason each one explains.
 * Unknown codes fall through to the message, then to the generic reason.
 */
export const FILE_ERROR_CODES: Readonly<Record<string, OpenFailure>> = {
  "file.empty": "empty",
  "file.not-drawing": "notDrawing",
  "file.damaged": "unreadable",
  "file.truncated": "truncated",
  "file.too-large": "tooBig",
  "file.unsupported-type": "notDrawing",
  "file.dwg-unreadable": "unreadable",
  "file.svg-invalid": "unreadable",
};

/** The stable reason an error carries (`EngineError.reason`), when it has one. */
export function fileErrorCode(error: unknown): string | null {
  if (typeof error !== "object" || error === null || !("reason" in error)) return null;
  const reason = error.reason;
  return typeof reason === "string" && reason !== "" ? reason : null;
}

/** Control characters and the bytes around them are noise for a person: shown as `?`, and cut short. */
export function printable(technical: string, max = 400): string {
  // biome-ignore lint/suspicious/noControlCharactersInRegex: control characters are exactly what is stripped.
  const clean = technical.replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f]/g, "?").trim();
  return clean.length > max ? `${clean.slice(0, max)}…` : clean;
}

/** The reason for an engine message and its stable code: the code first, then the words that are known. */
export function openFailureOf(technical: string, code: string | null = null): OpenFailure {
  const byCode = code === null || !Object.hasOwn(FILE_ERROR_CODES, code) ? undefined : FILE_ERROR_CODES[code];
  if (byCode !== undefined) return byCode;
  const text = technical.toLowerCase();
  if (/\bempty\b|no data|zero bytes/.test(text)) return "empty";
  if (/unexpected end|unexpected eof|truncated|ends too early|missing eof/.test(text)) return "truncated";
  if (/too (large|big)|exceeds the limit|size limit/.test(text)) return "tooBig";
  if (/bad group code|not a dxf|not a valid dxf|binary/.test(text)) return "notDrawing";
  return "unreadable";
}

/** The reason a failed open gives a person: from the error's stable code, else its message. */
export function openFailure(error: unknown): OpenFailure {
  const technical = error instanceof Error ? error.message : String(error);
  return openFailureOf(technical, fileErrorCode(error));
}
