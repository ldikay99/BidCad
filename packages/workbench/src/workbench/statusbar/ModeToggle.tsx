import { Toggle, Tooltip } from "@bidcad/ui-kit";

export interface ModeToggleProps {
  /** Mode name as shown on the button (SNAP, GRID, ...). Mode names are not translated. */
  mode: string;
  /** What the mode does, with its shortcut (already translated); shown as the tooltip. */
  description: string;
  defaultPressed?: boolean;
}

/** A drafting-mode toggle. Visual only for now: it is bound to a system variable in P4.7. */
export function ModeToggle({ mode, description, defaultPressed = false }: ModeToggleProps) {
  return (
    <Tooltip content={description} side="top">
      <Toggle defaultPressed={defaultPressed}>{mode}</Toggle>
    </Tooltip>
  );
}
