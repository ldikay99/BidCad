import { cx } from "@bidcad/ui-kit";
import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { timelineOf } from "./control.ts";

/**
 * What the timeline waits for: the engine looks for a shot or a film, whoever asked for it, or (with `any`)
 * something else that the timeline asked for.
 */
export function Searching({ any = false, className }: { any?: boolean; className?: string }) {
  const { t } = useI18n();
  const filming = useEngineState((s) => s.loading?.stage === "filming");
  const busy = useStore(timelineOf(useEngineSession()).store, (s) => s.busy);
  if (!filming && !(any && busy)) return null;
  return (
    <output className={cx("flex min-w-0 items-center gap-2 text-xs text-text-dim", className)}>
      <span className="block h-1 w-10 shrink-0 overflow-hidden rounded-full bg-control">
        <span className="bc-loading-bar bc-loading-busy block h-full rounded-full bg-accent" />
      </span>
      <span className="truncate">{filming ? t("Looking for the best shots…") : t("Working…")}</span>
    </output>
  );
}
