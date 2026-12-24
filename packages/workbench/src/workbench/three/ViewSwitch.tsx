import { cx, Icon, type IconName } from "@bidcad/ui-kit";
import { useEffect, useId, useState } from "react";
import { useCursorState, useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { useCanvasGpu } from "../canvas/EngineStatus.tsx";
import { is3d, show3d } from "./actions.ts";
import { showSplit, wantsSplit } from "./split.ts";

export const SEGMENT = [
  "inline-flex items-center gap-1 px-2.5 text-xs font-semibold cursor-default select-none",
  "h-(--bc-control-height) text-text-dim hover:bg-control-hover",
  "aria-pressed:bg-control aria-pressed:text-accent aria-disabled:opacity-50",
  "not-first:border-s not-first:border-field-border",
];

/** How long the reason shows. */
const REASON_MS = 8000;

/**
 * The drawing shown flat, in three dimensions, or both side by side. These are the `view3d` and
 * `view3d.split` commands; the same switch sits in the corner of the canvas and in the status bar. Hidden
 * while no drawing is open. When both do not fit the choice says why, on hover and when it is pressed.
 */
export function ViewSwitch({ className }: { className?: string }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const ready = useEngineState((s) => s.status === "ready" && s.activeDoc !== null);
  const both = useEngineState(wantsSplit);
  const model = useEngineState(is3d) && !both;
  const narrow = useCursorState((s) => s.view?.narrow ?? false);
  const { failed } = useCanvasGpu();
  const reasonId = useId();
  const [asked, setAsked] = useState(0);
  const reason = failed
    ? t("The 3D view is not available in this browser.")
    : narrow
      ? t("The window is too small for the plan and the 3D view together. Make it larger.")
      : null;
  // Also when the window became too small for what was open.
  const cramped = both && reason !== null;
  const [told, setTold] = useState(false);
  useEffect(() => {
    if (!cramped && asked === 0) return;
    setTold(true);
    const timer = setTimeout(() => setTold(false), REASON_MS);
    return () => clearTimeout(timer);
  }, [cramped, asked]);
  if (!ready) return null;
  const segment = (icon: IconName, text: string, label: string, on: boolean, choose: () => void) => (
    <button
      type="button"
      aria-pressed={on}
      aria-label={label}
      title={label}
      className={cx(...SEGMENT)}
      onClick={() => {
        if (!on) choose();
      }}
    >
      <Icon name={icon} size={16} />
      <span aria-hidden="true">{text}</span>
    </button>
  );
  return (
    <div className={cx("relative shrink-0", className)}>
      <fieldset
        aria-label={t("View mode")}
        className="m-0 flex overflow-hidden rounded-bc border border-field-border bg-chrome-alt p-0"
      >
        {segment("view-2d", "2D", t("2D drawing"), !model && !both, () => void show3d(session, false))}
        <button
          type="button"
          aria-pressed={both}
          aria-label={t("Plan and 3D side by side")}
          title={reason ?? t("Plan and 3D side by side")}
          aria-disabled={reason !== null && !both}
          aria-describedby={reason === null ? undefined : reasonId}
          className={cx(...SEGMENT)}
          onClick={() => {
            // The same button is a way out, too.
            if (both) void showSplit(session, { on: false });
            else if (reason === null) void showSplit(session, { on: true });
            else setAsked((n) => n + 1);
          }}
        >
          <Icon name="view-split" size={16} />
          <span aria-hidden="true" className="hidden sm:inline">
            2D+3D
          </span>
        </button>
        {segment("cube", "3D", t("3D view"), model, () => void show3d(session, true))}
      </fieldset>
      {reason === null ? null : (
        <span id={reasonId} hidden>
          {reason}
        </span>
      )}
      {told && reason !== null ? (
        <p
          role="status"
          className="absolute end-0 z-(--bc-z-overlay) my-1 w-56 rounded-bc border border-field-border bg-chrome-alt px-2 py-1 text-xs text-text shadow"
        >
          {reason}
        </p>
      ) : null}
    </div>
  );
}
