import type { I18n } from "@bidcad/i18n";
import type { PdfProgress, PdfSheetKind, PdfView } from "./contract.ts";

/** What a sheet mostly holds, in plain words. */
export function kindWords(t: I18n["t"], kind: PdfSheetKind): string {
  switch (kind) {
    case "lines":
      return t("Drawing");
    case "mixed":
      return t("Drawing with pictures");
    case "picture":
      return t("Picture or scan");
    case "text":
      return t("Mostly notes");
    case "empty":
      return t("Empty");
  }
}

/** How sure the scale of a view is, and why: what the dimensions drawn on it say. */
export function sureWords({ t, tp }: Pick<I18n, "t" | "tp">, view: PdfView): string {
  switch (view.sure) {
    case "sure":
      return view.agree === 0
        ? t("The scale is sure")
        : tp("The scale is sure: {n} dimension agrees|The scale is sure: {n} dimensions agree", view.agree);
    case "likely":
      if (view.agree > 0) {
        return tp(
          "The scale is likely, by {n} dimension: check a known length|The scale is likely, by {n} dimensions: check a known length",
          view.agree,
        );
      }
      return view.disagree > 0
        ? t("The scale is likely: its dimensions do not tell. Check a known length")
        : t("The scale is likely: there is no dimension to check it with");
    case "doubtful":
      return t("The scale is doubtful: its dimensions say something else");
    case "unknown":
      return t("Scale unknown: it came in at its paper size");
  }
}

/** Where the conversion is, for the person who waits. */
export function stageWords(t: I18n["t"], progress: PdfProgress, name: string): string {
  switch (progress.stage) {
    case "opening":
      return t("Opening the file");
    case "looking":
      return t("Looking at the sheets");
    case "converting":
      return t("Converting {sheet} ({n} of {of})", {
        sheet: name,
        n: Math.min(progress.done + 1, progress.of),
        of: progress.of,
      });
    case "placing":
      return t("Adding it to the drawing");
  }
}

/** How much of the whole conversion is done, 0 to 1. */
export function progressShare(progress: PdfProgress): number {
  if (progress.stage === "placing") return 1;
  if (progress.of <= 0) return 0;
  return Math.min(1, Math.max(0, (progress.done + progress.fraction) / progress.of));
}
