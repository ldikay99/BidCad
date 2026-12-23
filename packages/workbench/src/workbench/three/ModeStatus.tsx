import type { LiveRenderState } from "@bidcad/engine-client";
import { useEffect } from "react";
import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { isCut, keepLive, liveOf } from "./modeLive.ts";

/** Traces the picture of the mode Rendered while it is mounted, and says in a line how far it is. */
export default function ModeStatus() {
  const { t } = useI18n();
  const session = useEngineSession();
  useEffect(() => keepLive(session), [session]);
  const live = useStore(liveOf(session), (s) => s.live);
  const cut = useEngineState(isCut);
  const progress = (s: LiveRenderState): string => {
    switch (s.phase) {
      case "failed":
        return t("The realistic picture could not be made: {why}", { why: s.why });
      case "done":
        return t("Realistic picture finished");
      case "refining":
        return s.samples > 0
          ? t("Realistic picture: {n} of {total} samples", { n: s.samples, total: s.limit })
          : t("Making the realistic picture");
      case "preparing":
        return t("Preparing the realistic picture");
      default:
        return t("The realistic picture starts when the view rests");
    }
  };
  if (!cut && live === null) return null;
  return (
    <div className="pointer-events-auto rounded-bc bg-chrome-alt/95 px-2 py-0.5 text-center text-xs text-text-dim">
      <p data-testid="live-status" data-phase={cut ? "cut" : live?.phase} data-samples={live?.samples ?? 0}>
        {cut || live === null
          ? t("A cut model has no realistic picture: remove the section to see one.")
          : progress(live)}
      </p>
      {!cut && live?.on === "processor" && live.phase !== "failed" ? (
        <p title={live.why}>
          {t("The processor makes it, because the graphics card cannot: it is smaller and takes longer.")}
        </p>
      ) : null}
    </div>
  );
}
