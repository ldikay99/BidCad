// The conversion of the marked sheets: the reader converts them, `pdf.import` puts them in the drawing (one
// undo), and the view goes to what came in. Nothing of the drawing is worked out here.
import { PdfError, placePdfPlan } from "@bidcad/engine-client";
import type { FileActions } from "../../engine/files.ts";
import type { EngineSession } from "../../engine/session.ts";
import type { PdfImported, PdfImportOptions, PdfProgress, PdfReaderLike } from "./contract.ts";

export interface ConvertJob {
  readonly reader: PdfReaderLike;
  readonly options: PdfImportOptions;
  /** The file's name: pictures of the sheets are kept beside it. */
  readonly name: string;
  readonly signal: AbortSignal;
  readonly onProgress: (progress: PdfProgress) => void;
}

export async function convertSheets(
  session: EngineSession,
  files: FileActions,
  { reader, options, name, signal, onProgress }: ConvertJob,
): Promise<PdfImported> {
  const of = options.sheets.length;
  onProgress({ stage: "converting", sheet: options.sheets[0] ?? 0, done: 0, of, fraction: 0 });
  const plan = await reader.convert(options, { signal, onProgress });
  if (signal.aborted) throw new PdfError("stopped", "Stopped.");
  onProgress({ stage: "placing", sheet: 0, done: of, of, fraction: 1 });
  if (session.store.getState().activeDoc === null) await files.createDrawing({});
  const engine = session.engine;
  if (engine === null) throw new PdfError("failed", "The engine is not running.");
  // One command and one undo, after what was asked of the engine before.
  const result = await session.together(() => placePdfPlan(engine, plan, { name }));
  await showSheets(session, result);
  return result;
}

/** The corners around all of them, or `null`. */
export function around(
  areas: ReadonlyArray<[[number, number], [number, number]] | undefined>,
): [[number, number], [number, number]] | null {
  let found: [[number, number], [number, number]] | null = null;
  for (const area of areas) {
    if (area === undefined) continue;
    const [a, b] = area;
    found =
      found === null
        ? [
            [a[0], a[1]],
            [b[0], b[1]],
          ]
        : [
            [Math.min(found[0][0], a[0]), Math.min(found[0][1], a[1])],
            [Math.max(found[1][0], b[0]), Math.max(found[1][1], b[1])],
          ];
  }
  return found;
}

async function showSheets(session: EngineSession, result: PdfImported): Promise<void> {
  const area = around(result.sheets.map((s) => s.area));
  if (area === null) return;
  // Only the view: a refusal is nothing the person has to hear about.
  await session.runCommand("zoom", { mode: "window", p1: area[0], p2: area[1] }).catch(() => undefined);
}
