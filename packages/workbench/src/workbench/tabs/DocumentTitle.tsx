import { useEffect, useRef } from "react";
import { activeDocument, useEngineSession, useEngineState } from "../../engine/index.ts";

/** The product name in the page title. */
const PRODUCT = "BidCad";

/** The page title for the drawing in front: `Plan.dxf – BidCad`, with `* ` ahead of it while it has unsaved changes. */
export function pageTitle(drawing: { title: string; dirty: boolean } | null): string {
  if (drawing === null || drawing.title.trim() === "") return PRODUCT;
  return `${drawing.dirty ? "* " : ""}${drawing.title.trim()} – ${PRODUCT}`;
}

/**
 * Keeps the browser tab's title in step with the drawing in front (QA1-029). Only the standalone app owns
 * its page: an embedded workbench leaves the host page's title alone. The title the page had is restored
 * when the workbench goes away.
 */
export function DocumentTitle() {
  const session = useEngineSession();
  const title = useEngineState((s) => {
    const doc = activeDocument(s);
    return pageTitle(doc === null ? null : { title: doc.title, dirty: doc.dirty });
  });
  const original = useRef<string | null>(null);

  useEffect(() => {
    if (!session.localFiles) return;
    original.current ??= document.title;
    document.title = title;
  }, [session, title]);

  useEffect(
    () => () => {
      if (original.current !== null) document.title = original.current;
    },
    [],
  );
  return null;
}
