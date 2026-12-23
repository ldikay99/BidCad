import { Checkbox } from "@bidcad/ui-kit";
import { useI18n } from "../../i18n/index.ts";
import type { PlanConflict } from "./fromPlanData.ts";
import type { PlanStatus } from "./planStatus.ts";
import { useLengths } from "./storeys/lengths.ts";
import { wordsFor } from "./storeys/words.ts";

/** How the model made from the plan stands to it, and the switch that makes it follow. */
export function ModelUpdate({
  status,
  conflicts,
  busy,
  onFollow,
  onShow,
}: {
  status: PlanStatus;
  /** What the last update left to look at. */
  conflicts: readonly PlanConflict[];
  busy: boolean;
  onFollow: (on: boolean) => void;
  /** Shows objects in the drawing. */
  onShow: (conflict: PlanConflict) => void;
}) {
  const { t, tp } = useI18n();
  const words = wordsFor({ t, tp }, useLengths());
  const parts = [
    status.changed === 0 ? null : tp("{n} object changes|{n} objects change", status.changed),
    status.added === 0 ? null : tp("{n} is new|{n} are new", status.added),
    status.restored === 0 ? null : tp("{n} comes back|{n} come back", status.restored),
    status.removed === 0 ? null : tp("{n} is gone|{n} are gone", status.removed),
  ].filter((x) => x !== null);
  return (
    <section
      aria-label={t("Model of this plan")}
      className="flex flex-col gap-2 rounded-bc border border-panel-border px-2 py-2"
    >
      <div role="status">
        {!status.known ? (
          <p>{t("This model does not follow the plan yet. Update it once to begin.")}</p>
        ) : status.problem !== "" ? (
          <p className="text-warn">{status.problem}</p>
        ) : status.behind ? (
          <>
            <p className="flex items-center gap-1.5 font-semibold">
              <span aria-hidden="true" className="size-2 shrink-0 rounded-full bg-warn" />
              {t("The plan changed after the model was made.")}
            </p>
            <p className="text-text-dim">{parts.join(" · ")}</p>
          </>
        ) : (
          <p>{t("The 3D model is as the plan is now.")}</p>
        )}
      </div>
      {conflicts.length === 0 ? null : (
        <ul className="max-h-40 list-none overflow-auto">
          {conflicts.map((c, i) => {
            const said = words.conflict(c);
            return (
              // biome-ignore lint/suspicious/noArrayIndexKey: one object can be listed for two reasons.
              <li key={i}>
                <button
                  type="button"
                  className="block w-full rounded-sm px-1 py-0.5 text-start hover:bg-control-hover focus-visible:bg-control-hover"
                  onClick={() => onShow(c)}
                >
                  <span className="block">{said.message}</span>
                  {said.suggestion === "" ? null : (
                    <span className="block text-xs text-text-dim">{said.suggestion}</span>
                  )}
                </button>
              </li>
            );
          })}
        </ul>
      )}
      <Checkbox checked={status.follow} disabled={busy} onCheckedChange={(v) => onFollow(v === true)}>
        {t("Keep the 3D up to date")}
      </Checkbox>
      <p className="text-xs text-text-dim">
        {t(
          "Only what changed in the plan changes in the 3D. What you changed, added or erased yourself stays.",
        )}
      </p>
    </section>
  );
}
