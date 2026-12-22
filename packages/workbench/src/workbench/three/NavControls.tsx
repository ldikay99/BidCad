import type { Tool3d } from "@bidcad/protocol";
import { cx, Icon, type IconName } from "@bidcad/ui-kit";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { view3dRequest } from "./actions.ts";
import { HoldButton } from "./HoldButton.tsx";

const CELL =
  "inline-flex items-center justify-center rounded-bc border border-field-border bg-chrome-alt text-text cursor-default select-none hover:bg-control-hover disabled:opacity-40 disabled:pointer-events-none";

/**
 * Moving in the 3D view with nothing but clicks or a finger: what dragging does (turn, slide, zoom or
 * select), arrows held to go on, closer and farther, everything, the selection, and going inside.
 */
export function NavControls() {
  const { t } = useI18n();
  const session = useEngineSession();
  const tool = useEngineState((s) => s.view3d?.tool ?? "turn");
  const selected = useEngineState((s) => s.selection.length > 0);
  const empty = useEngineState((s) => (s.view3d?.objects ?? 0) === 0);
  const tools: readonly { tool: Tool3d; icon: IconName; name: string; does: string }[] = [
    { tool: "turn", icon: "orbit", name: t("Turn"), does: t("Drag to turn the model") },
    { tool: "slide", icon: "pan", name: t("Slide"), does: t("Drag to slide the model") },
    { tool: "zoom", icon: "zoom-in", name: t("Zoom"), does: t("Drag up to come closer, down to go away") },
    { tool: "select", icon: "select-window", name: t("Select"), does: t("Drag a window to select") },
  ];
  const slides = tool === "slide";
  const arrow = (code: string) => ({ key: code, code });
  if (empty) return null;
  return (
    <fieldset
      aria-label={t("Move the view")}
      className="pointer-events-auto m-0 flex w-28 flex-col gap-1 rounded-bc border border-panel-border bg-chrome-alt/90 p-1 shadow-lg"
    >
      <fieldset aria-label={t("What dragging does")} className="m-0 grid grid-cols-2 gap-1 border-0 p-0">
        {tools.map((x) => (
          <button
            key={x.tool}
            type="button"
            aria-pressed={tool === x.tool}
            title={x.does}
            className={cx(
              CELL,
              "h-10 flex-col gap-0 text-xs leading-none aria-pressed:border-accent aria-pressed:bg-control aria-pressed:text-accent",
            )}
            onClick={() => void view3dRequest(session, "view3d.tool", { tool: x.tool })}
          >
            <Icon name={x.icon} size={18} />
            {x.name}
          </button>
        ))}
      </fieldset>
      <div className="grid grid-cols-3 gap-1">
        <HoldButton
          icon="minus"
          label={t("Zoom out")}
          hold={{ key: "-", code: "Minus" }}
          className="h-9 sm:h-8"
        />
        <HoldButton
          icon="chevron-up"
          label={slides ? t("Slide up") : t("Turn up")}
          hold={arrow("ArrowUp")}
          shift={slides}
          className="h-9 sm:h-8"
        />
        <HoldButton
          icon="plus"
          label={t("Zoom in")}
          hold={{ key: "+", code: "Equal" }}
          className="h-9 sm:h-8"
        />
        <HoldButton
          icon="chevron-left"
          label={slides ? t("Slide left") : t("Turn left")}
          hold={arrow("ArrowLeft")}
          shift={slides}
          className="h-9 sm:h-8"
        />
        <button
          type="button"
          aria-label={t("Show everything")}
          title={t("Show everything")}
          className={cx(CELL, "h-9 sm:h-8")}
          onClick={() => void session.executeCommand("view3d.fit", {})}
        >
          <Icon name="view-fit" size={18} />
        </button>
        <HoldButton
          icon="chevron-right"
          label={slides ? t("Slide right") : t("Turn right")}
          hold={arrow("ArrowRight")}
          shift={slides}
          className="h-9 sm:h-8"
        />
        <button
          type="button"
          aria-label={t("How to move in 3D")}
          title={t("How to move in 3D")}
          className={cx(CELL, "h-9 sm:h-8")}
          onClick={() => session.three.setState({ help: !session.three.getState().help })}
        >
          <Icon name="help" size={18} />
        </button>
        <HoldButton
          icon="chevron-down"
          label={slides ? t("Slide down") : t("Turn down")}
          hold={arrow("ArrowDown")}
          shift={slides}
          className="h-9 sm:h-8"
        />
        <button
          type="button"
          aria-label={t("Go to the selection")}
          title={t("Go to the selection")}
          disabled={!selected}
          className={cx(CELL, "h-9 sm:h-8")}
          onClick={() => void session.executeCommand("view3d.fit", { selection: true })}
        >
          <Icon name="zoom-window" size={18} />
        </button>
      </div>
      <button
        type="button"
        title={t("Stand in a room and walk")}
        className={cx(CELL, "h-10 gap-1.5 text-ui font-semibold sm:h-8")}
        onClick={() => void view3dRequest(session, "view3d.walk", { on: true })}
      >
        <Icon name="walk" size={18} />
        {t("Go inside")}
      </button>
    </fieldset>
  );
}
