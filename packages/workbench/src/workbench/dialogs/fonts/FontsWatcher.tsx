import { lazy, Suspense, useEffect, useState } from "react";
import { activeDocument, useEngineSession, useEngineState, useFileActions } from "../../../engine/index.ts";
import type { FontRefusal } from "./addFonts.ts";

/** Font files, by name (drawings are everything else a drop carries). */
const FONT_FILE = /\.(ttf|otf|ttc|otc|shx)$/i;
/**
 * How long after a drawing becomes active its fonts are checked: the bundled stand-ins it needs are
 * fetched and registered first, so only fonts nothing can draw are reported.
 */
const CHECK_DELAY_MS = 1500;
/** Drawings whose fonts were checked (once per drawing for the life of the page). */
const checked = new Set<string>();

/** What the watcher tells the person. */
export type FontsNotice =
  | { readonly kind: "missing"; readonly names: readonly string[] }
  | { readonly kind: "added"; readonly names: readonly string[]; readonly refused: readonly FontRefusal[] };

const FontsNoticeCard = lazy(() =>
  import("./FontsNoticeCard.tsx").then((m) => ({ default: m.FontsNoticeCard })),
);

/**
 * Always mounted with the dialog host: tells the person once per drawing which fonts it names that
 * nothing can draw (they are drawn with substitutes), and takes font files dropped on the workbench
 * (alone or with drawings) into the person's font library before the drawings open. The notice and the
 * font code load only when needed.
 */
export function FontsWatcher({ onOpenManager }: { onOpenManager: () => void }) {
  const session = useEngineSession();
  const files = useFileActions();
  const ready = useEngineState((s) => s.status === "ready");
  const uid = useEngineState((s) => activeDocument(s)?.uid ?? null);
  const [notice, setNotice] = useState<FontsNotice | null>(null);

  useEffect(() => {
    if (!ready || uid === null || checked.has(uid)) return;
    checked.add(uid);
    let cancelled = false;
    const timer = setTimeout(() => {
      void (async () => {
        try {
          const { fontsFromEngine, missingForNotice } = await import("./model.ts");
          const status = fontsFromEngine(await session.runCommand("fonts", {}));
          if (cancelled || activeDocument(session.store.getState())?.uid !== uid) return;
          const names = missingForNotice(status);
          if (names.length > 0) setNotice({ kind: "missing", names });
        } catch {
          // The engine is restarting or the drawing closed: nothing to tell.
        }
      })();
    }, CHECK_DELAY_MS);
    return () => {
      cancelled = true;
      clearTimeout(timer);
      // Switched away before the check ran: check again when it is active again.
      checked.delete(uid);
    };
  }, [ready, uid, session]);

  useEffect(() => {
    const onDrop = (event: DragEvent) => {
      const all = [...(event.dataTransfer?.files ?? [])];
      const fonts = all.filter((f) => FONT_FILE.test(f.name));
      if (fonts.length === 0) return;
      // Font files never open as drawings: they join the library, then any drawings open with them.
      event.preventDefault();
      event.stopPropagation();
      const drawings = all.filter((f) => !FONT_FILE.test(f.name));
      void (async () => {
        try {
          const { addFontFiles } = await import("./addFonts.ts");
          const result = await addFontFiles(session, fonts);
          setNotice({ kind: "added", names: result.added, refused: result.refused });
        } catch {
          // Reported per file by addFontFiles; a failure to load it leaves the drawings to open.
        }
        if (drawings.length > 0) await files.openFiles(drawings);
      })();
    };
    globalThis.addEventListener("drop", onDrop, true);
    return () => globalThis.removeEventListener("drop", onDrop, true);
  }, [session, files]);

  if (notice === null) return null;
  return (
    <Suspense fallback={null}>
      <FontsNoticeCard
        notice={notice}
        onOpenManager={() => {
          setNotice(null);
          onOpenManager();
        }}
        onDismiss={() => setNotice(null)}
      />
    </Suspense>
  );
}
