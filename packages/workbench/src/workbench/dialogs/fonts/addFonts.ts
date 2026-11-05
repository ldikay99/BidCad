import { UserFontError, type UserFontRefusal, userFontLibrary } from "@bidcad/engine-client";
import type { EngineSession } from "../../../engine/index.ts";

/** A font file the library did not take, and why. */
export interface FontRefusal {
  readonly file: string;
  readonly reason: UserFontRefusal | "other";
  readonly message: string;
}

/** What adding font files did. */
export interface AddedFonts {
  readonly added: string[];
  readonly refused: FontRefusal[];
}

/** A refusal as data (the dialog and the notice word it). */
export function refusalOf(file: string, e: unknown): FontRefusal {
  if (e instanceof UserFontError) return { file: e.file || file, reason: e.reason, message: e.message };
  return { file, reason: "other", message: e instanceof Error ? e.message : String(e) };
}

/**
 * Adds font files to this browser's library and registers them with the engine (the open drawings are
 * redrawn with them). They stay on this computer.
 */
export async function addFontFiles(session: EngineSession, files: readonly File[]): Promise<AddedFonts> {
  const added: string[] = [];
  const refused: FontRefusal[] = [];
  const engine = session.engine;
  for (const file of files) {
    if (engine === null) {
      refused.push({ file: file.name, reason: "engine", message: "the engine is not ready" });
      continue;
    }
    try {
      added.push((await userFontLibrary().add(engine, file)).name);
    } catch (e) {
      refused.push(refusalOf(file.name, e));
    }
  }
  return { added, refused };
}
