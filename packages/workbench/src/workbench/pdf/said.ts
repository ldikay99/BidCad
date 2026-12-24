// What the reader of PDF plans and the commands `pdf.*` say, in the person's language. Each message comes with a
// code and its values; its English sentence is shown only for a code that has no text here. A sentence is never
// compared or taken apart.
import { EngineError, PdfError } from "@bidcad/engine-client";
import type { I18n } from "@bidcad/i18n";
import type { PdfDoubt, PdfSheet } from "./contract.ts";

type Words = Pick<I18n, "t" | "tp">;
type Values = Readonly<Record<string, string | undefined>>;

/** The text of a doubt's code, or nothing for one that is not known or lacks a value. */
function doubtText({ t, tp }: Words, code: string, values: Values): string | undefined {
  const { written, other, of } = values;
  // A view without a title is named by its sheet, as the reader's own sentence does.
  const view = values.view ?? t("The sheet");
  const count = Number(values.count);
  switch (code) {
    case "scale-missing":
      return t(
        "{view} has no scale written on it, nor dimensions that tell one: it came in at its size on paper. Correct it with a known length.",
        { view },
      );
    case "not-to-scale":
      return t(
        "{view} says it is not to scale: it came in at its size on paper. Correct it with a known length.",
        {
          view,
        },
      );
    case "scale-differs":
      return written === undefined || other === undefined || of === undefined
        ? undefined
        : t(
            "{view} is written as {written}, but {count} of its {of} dimensions say {other}. Check a known length.",
            {
              view,
              written,
              other,
              of,
              count: values.count ?? "",
            },
          );
    case "letters-drawn":
      return Number.isFinite(count)
        ? tp(
            "{n} shape looks like a letter that the file only draws: it is on the layer “PDF Drawn letters” as a shape, not as text.|{n} shapes look like letters that the file only draws: they are on the layer “PDF Drawn letters” as shapes, not as text.",
            count,
          )
        : undefined;
    case "letters-unreadable":
      return Number.isFinite(count)
        ? tp(
            "{n} letter has no meaning in the file: its text has a gap or is missing.|{n} letters have no meaning in the file: their texts have gaps or are missing.",
            count,
          )
        : undefined;
    case "picture-unreadable":
      return t("A picture on the sheet could not be read and is missing.");
    case "pattern":
      return Number.isFinite(count)
        ? tp(
            "{n} area is filled with a pattern or a shading: it came in as solid gray.|{n} areas are filled with a pattern or a shading: they came in as solid gray.",
            count,
          )
        : undefined;
    case "cut":
      return t("The sheet has more in it than BidCad converts: a part of it is missing.");
    default:
      return undefined;
  }
}

export function doubtWords(i18n: Words, doubt: PdfDoubt): string {
  const { code, values } = doubt as PdfDoubt & { code?: string; values?: Values };
  return (code === undefined ? undefined : doubtText(i18n, code, values ?? {})) ?? doubt.message;
}

/** The text of an error's or a refusal's code, or nothing for one that is not known. */
function codeText({ t }: Words, code: string): string | undefined {
  switch (code) {
    // The reader: why a file or a sheet cannot be read.
    case "not-pdf":
      return t("This is not a PDF file.");
    case "damaged":
      return t("The PDF file is damaged and cannot be read.");
    case "password":
      return t("The PDF file is protected. Give its password to open it.");
    case "wrong-password":
      return t("That password does not open it.");
    case "protection":
      return t("The PDF file is protected in a way that cannot be opened here.");
    case "too-large":
      return t("The PDF file is too large to be read here.");
    case "no-sheet":
      return t("The PDF file has no such sheet.");
    case "sheet":
    case "unreadable":
      return t("This sheet cannot be read.");
    case "stopped":
      return t("Stopped.");
    case "crashed":
      return t(
        "The PDF reader stopped: something in the file is damaged or needs more memory than there is.",
      );
    case "not-ready":
      return t("This version cannot do that yet.");
    case "cut":
      return t("The sheet has more in it than BidCad converts: a part of it would be missing.");
    // The commands `pdf.import` and `pdf.scale`.
    case "pdf-no-sheet-to-import":
      return t("There is no sheet to import.");
    case "pdf-too-many-sheets":
      return t("Too many sheets at once: convert them in smaller groups.");
    case "pdf-picture-not-kept":
      return t("A picture of the sheet could not be kept.");
    case "pdf-too-many-pictures":
      return t("There are too many pictures of this sheet already.");
    case "pdf-scale-no-sheet":
      return t("There is no imported PDF sheet in this drawing.");
    case "pdf-scale-off-sheet":
      return t("The points are not on an imported sheet. Pick them on the sheet.");
    case "pdf-scale-unknown-name":
      return t("There is no imported sheet with that name.");
    case "pdf-scale-too-far":
      return t("The length and the distance between the points are too far apart to be a scale.");
    default:
      return undefined;
  }
}

/** What went wrong, from the reader (`PdfError`) or the engine (its refusal's `reason`). */
export function errorWords(i18n: Words, e: unknown): string {
  const said = e instanceof Error ? e.message : String(e);
  if (e instanceof PdfError) {
    const { t } = i18n;
    // `failed` is whatever else went wrong: its sentence is all that is known.
    if (e.code === "failed") return t("Something went wrong with the PDF file: {detail}", { detail: said });
    return codeText(i18n, e.code) ?? said;
  }
  if (e instanceof EngineError && e.reason !== null) return codeText(i18n, e.reason) ?? said;
  return said;
}

/** Why a sheet cannot be converted, or only in part. */
export function problemWords(i18n: Words, sheet: PdfSheet): string | undefined {
  if (sheet.problem === undefined) return undefined;
  const { problemCode } = sheet as PdfSheet & { problemCode?: string };
  return (problemCode === undefined ? undefined : codeText(i18n, problemCode)) ?? sheet.problem;
}
