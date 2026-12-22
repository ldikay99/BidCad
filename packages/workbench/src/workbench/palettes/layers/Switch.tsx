// biome-ignore-all lint/a11y/useSemanticElements: a virtualized grid cannot be a <table>: the ARIA grid roles carry the semantics.
// biome-ignore-all lint/a11y/useFocusableInteractive: the grid is the one tab stop (aria-activedescendant); cells are reached with the arrow keys.
import { cx, Icon, type IconName, Tooltip } from "@bidcad/ui-kit";
import type { PointerEvent } from "react";
import type { LayerField, SwitchState } from "./switches.ts";

const ICONS: Readonly<Record<LayerField, readonly [on: IconName, off: IconName]>> = {
  on: ["layer-on", "layer-off"],
  frozen: ["freeze", "thaw"],
  locked: ["lock", "unlock"],
  plot: ["print", "print"],
};

export interface SwitchProps {
  field: LayerField;
  state: SwitchState;
  /** What pressing it does (the accessible name and the tooltip). */
  label: string;
  /** Id of the grid cell, for `aria-activedescendant`. */
  cellId: string;
  /** The keyboard is on this cell. */
  focused: boolean;
  /** Finger-sized. */
  large: boolean;
  onPress: () => void;
  /** The pointer went down: a drag from here paints the column (`value` is what this press would set). */
  onPaintStart: (event: PointerEvent<HTMLButtonElement>, value: boolean) => void;
}

/**
 * One On, Freeze, Lock or Plot switch. A group row shows `mixed` when its layers disagree: the icon faded
 * with a dash under it, and pressing it sets them all.
 */
export function Switch({ field, state, label, cellId, focused, large, onPress, onPaintStart }: SwitchProps) {
  const [on, off] = ICONS[field];
  const value = state !== true;
  return (
    <div role="gridcell" id={cellId} className="flex justify-center">
      <Tooltip content={label}>
        <button
          type="button"
          tabIndex={-1}
          aria-label={label}
          data-state={state === "mixed" ? "mixed" : state ? "on" : "off"}
          data-field={field}
          // A finger dragging over a column of switches paints it instead of scrolling the list.
          style={{ touchAction: "none" }}
          // The grid keeps the keyboard focus: pressing a switch must not move it here.
          onMouseDown={(event) => event.preventDefault()}
          onPointerDown={(event) => onPaintStart(event, value)}
          onClick={(event) => {
            event.stopPropagation();
            onPress();
          }}
          onDoubleClick={(event) => event.stopPropagation()}
          className={cx(
            "relative inline-flex items-center justify-center rounded-sm hover:bg-control-hover",
            large ? "size-7" : "size-5",
            field === "plot" && state !== true ? "opacity-40" : null,
            state === "mixed" && field !== "plot" ? "opacity-60" : null,
            focused ? "outline-2 -outline-offset-1 outline-focus-ring" : null,
          )}
        >
          <Icon name={state === "mixed" ? on : state ? on : off} size={large ? 16 : 14} />
          {state === "mixed" ? (
            <span aria-hidden="true" className="absolute inset-x-1 bottom-0 h-0.5 rounded-full bg-current" />
          ) : null}
        </button>
      </Tooltip>
    </div>
  );
}
