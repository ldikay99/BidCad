import { cx, Icon } from "@bidcad/ui-kit";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { is3d, show3d } from "./actions.ts";

const SEGMENT = [
  "inline-flex items-center gap-1 px-2.5 text-xs font-semibold cursor-default select-none",
  "h-(--bc-control-height) text-text-dim hover:bg-control-hover",
  "aria-pressed:bg-control aria-pressed:text-accent",
];

/**
 * The drawing shown flat or in three dimensions. It is the `view3d` command; the same switch sits in the
 * corner of the canvas and in the status bar. Hidden while no drawing is open.
 */
export function ViewSwitch({ className }: { className?: string }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const ready = useEngineState((s) => s.status === "ready" && s.activeDoc !== null);
  const on = useEngineState(is3d);
  if (!ready) return null;
  return (
    <fieldset
      aria-label={t("View mode")}
      className={cx(
        "m-0 flex shrink-0 overflow-hidden rounded-bc border border-field-border bg-chrome-alt p-0",
        className,
      )}
    >
      <button
        type="button"
        aria-pressed={!on}
        aria-label={t("2D drawing")}
        className={cx(...SEGMENT)}
        onClick={() => {
          if (on) void show3d(session, false);
        }}
      >
        <Icon name="view-2d" size={16} />
        <span aria-hidden="true">2D</span>
      </button>
      <button
        type="button"
        aria-pressed={on}
        aria-label={t("3D view")}
        className={cx(...SEGMENT, "border-s border-field-border")}
        onClick={() => {
          if (!on) void show3d(session, true);
        }}
      >
        <Icon name="cube" size={16} />
        <span aria-hidden="true">3D</span>
      </button>
    </fieldset>
  );
}
