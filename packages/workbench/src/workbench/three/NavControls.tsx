import type { Tool3d } from "@bidcad/protocol";
import { cx, Icon, type IconName, Popover } from "@bidcad/ui-kit";
import { type ReactNode, useState } from "react";
import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { useOnboardingOptional } from "../onboarding/OnboardingProvider.tsx";
import { view3dRequest } from "./actions.ts";
import { HoldButton } from "./HoldButton.tsx";
import { OwnMovementSettings } from "./MovementSettings.tsx";
import type { MoveSize } from "./overlayRoom.ts";

const CELL =
  "inline-flex items-center justify-center rounded-bc border border-field-border bg-chrome-alt text-text cursor-default select-none hover:bg-control-hover disabled:opacity-40 disabled:pointer-events-none";

/**
 * How large the controls are. They start large, with names and arrows; once the person has closed the card
 * that explains them they are small, until asked for otherwise. Remembered with the other onboarding.
 * Where there is no room for the large ones they are small whatever was chosen, and in a low view (`flat`) wide.
 */
export function NavControls({ size = "large" }: { size?: MoveSize }) {
  const onboarding = useOnboardingOptional();
  if (size !== "large") return <Controls small flat={size === "flat"} onSmall={null} />;
  return onboarding === null ? <Forgetful /> : <Remembered store={onboarding.store} />;
}

function Remembered({ store }: { store: NonNullable<ReturnType<typeof useOnboardingOptional>>["store"] }) {
  const small = useStore(store, (s) => s.view3dControlsSmall);
  return <Controls small={small} onSmall={store.getState().setView3dControlsSmall} />;
}

function Forgetful() {
  const [small, setSmall] = useState(false);
  return <Controls small={small} onSmall={setSmall} />;
}

/**
 * Moving in the 3D view with nothing but clicks or a finger: what dragging does (turn, slide, zoom or
 * select), arrows held to go on, closer and farther, everything, the selection, and going inside.
 */
function Controls({
  small,
  flat = false,
  onSmall,
}: {
  small: boolean;
  flat?: boolean;
  onSmall: ((small: boolean) => void) | null;
}) {
  const { t } = useI18n();
  const session = useEngineSession();
  const tool = useEngineState((s) => s.view3d?.tool ?? "turn");
  const selected = useEngineState((s) => s.selection.length > 0);
  const empty = useEngineState((s) => (s.view3d?.objects ?? 0) === 0);
  const back = useEngineState((s) => s.view3d?.trail?.back ?? false);
  const forward = useEngineState((s) => s.view3d?.trail?.forward ?? false);
  const tools: readonly { tool: Tool3d; icon: IconName; name: string; does: string }[] = [
    { tool: "turn", icon: "orbit", name: t("Turn"), does: t("Drag to turn the model") },
    { tool: "slide", icon: "pan", name: t("Slide"), does: t("Drag to slide the model") },
    { tool: "zoom", icon: "zoom-in", name: t("Zoom"), does: t("Drag up to come closer, down to go away") },
    { tool: "select", icon: "select-window", name: t("Select"), does: t("Drag a window to select") },
  ];
  const slides = tool === "slide";
  const arrow = (code: string) => ({ key: code, code });
  if (empty) return null;

  const cell = small ? "h-9 sm:h-7 pointer-coarse:h-9" : "h-8";
  const action = (icon: IconName, label: string, run: () => void, disabled = false): ReactNode => (
    <button
      type="button"
      aria-label={label}
      title={label}
      disabled={disabled}
      className={cx(CELL, cell)}
      onClick={run}
    >
      <Icon name={icon} size={small ? 16 : 18} />
    </button>
  );
  const zoomOut = (
    <HoldButton icon="minus" label={t("Zoom out")} hold={{ key: "-", code: "Minus" }} className={cell} />
  );
  const zoomIn = (
    <HoldButton icon="plus" label={t("Zoom in")} hold={{ key: "+", code: "Equal" }} className={cell} />
  );
  const everything = action("view-fit", t("Show everything"), () => {
    void session.executeCommand("view3d.fit", {});
  });
  const help = action("help", t("How to move in 3D"), () =>
    session.three.setState({ help: !session.three.getState().help }),
  );
  const go = (to: "home" | "back" | "forward") => () => void view3dRequest(session, "view3d.go", { to });
  const views = (
    <>
      {action("undo", t("The view before"), go("back"), !back)}
      {action("redo", t("The view after"), go("forward"), !forward)}
    </>
  );
  const home = action("view-home", t("The view at the beginning"), go("home"));
  const feel = (
    <Popover
      title={t("How moving feels")}
      closeLabel={t("Close")}
      side="left"
      align="start"
      className="max-h-[min(70dvh,30rem)] w-64 overflow-auto"
      trigger={
        <button
          type="button"
          aria-label={t("How moving feels")}
          title={t("How moving feels")}
          className={cx(CELL, cell)}
        >
          <Icon name="settings" size={18} />
        </button>
      }
    >
      <OwnMovementSettings />
    </Popover>
  );
  const goInside = () => void view3dRequest(session, "view3d.walk", { on: true });
  const size = onSmall && (
    <button
      type="button"
      aria-expanded={!small}
      aria-label={small ? t("More ways to move") : t("Smaller controls")}
      title={small ? t("More ways to move") : t("Smaller controls")}
      className={cx(CELL, cell)}
      onClick={() => onSmall(!small)}
    >
      <Icon name={small ? "chevron-down" : "chevron-up"} size={16} />
    </button>
  );
  if (small)
    return (
      <fieldset
        aria-label={t("Move the view")}
        className={cx(
          "pointer-events-auto m-0 grid gap-0.5 rounded-bc border border-panel-border bg-chrome-alt/90 p-0.5 shadow-lg",
          flat
            ? "w-40 grid-cols-4 sm:w-32 pointer-coarse:w-40"
            : "w-20 grid-cols-2 sm:w-16 pointer-coarse:w-20",
        )}
      >
        {tools.map((x) => (
          <button
            key={x.tool}
            type="button"
            aria-label={x.name}
            aria-pressed={tool === x.tool}
            title={x.does}
            className={cx(
              CELL,
              cell,
              "aria-pressed:border-accent aria-pressed:bg-control aria-pressed:text-accent",
            )}
            onClick={() => void view3dRequest(session, "view3d.tool", { tool: x.tool })}
          >
            <Icon name={x.icon} size={16} />
          </button>
        ))}
        {zoomOut}
        {zoomIn}
        {everything}
        {home}
        {views}
        <button
          type="button"
          title={t("Stand in a room and walk")}
          aria-label={t("Go inside")}
          className={cx(
            CELL,
            flat ? cell : "col-span-2 h-10 flex-col text-[0.6875rem] leading-tight font-semibold",
          )}
          onClick={goInside}
        >
          <Icon name="walk" size={18} />
          {flat ? null : t("Go inside")}
        </button>
        {help}
        {size}
      </fieldset>
    );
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
        {zoomOut}
        <HoldButton
          icon="chevron-up"
          label={slides ? t("Slide up") : t("Turn up")}
          hold={arrow("ArrowUp")}
          shift={slides}
          className={cell}
        />
        {zoomIn}
        <HoldButton
          icon="chevron-left"
          label={slides ? t("Slide left") : t("Turn left")}
          hold={arrow("ArrowLeft")}
          shift={slides}
          className={cell}
        />
        {everything}
        <HoldButton
          icon="chevron-right"
          label={slides ? t("Slide right") : t("Turn right")}
          hold={arrow("ArrowRight")}
          shift={slides}
          className={cell}
        />
        {help}
        <HoldButton
          icon="chevron-down"
          label={slides ? t("Slide down") : t("Turn down")}
          hold={arrow("ArrowDown")}
          shift={slides}
          className={cell}
        />
        {action(
          "zoom-window",
          t("Go to the selection"),
          () => void session.executeCommand("view3d.fit", { selection: true }),
          !selected,
        )}
        {home}
        {views}
      </div>
      <button
        type="button"
        title={t("Stand in a room and walk")}
        className={cx(CELL, "h-10 gap-1.5 text-ui font-semibold sm:h-8")}
        onClick={goInside}
      >
        <Icon name="walk" size={18} />
        {t("Go inside")}
      </button>
      <div className="grid grid-cols-2 gap-1">
        {feel}
        {size}
      </div>
    </fieldset>
  );
}
