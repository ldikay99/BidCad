import { Toggle, Tooltip } from "@bidcad/ui-kit";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { type ModeName, modeSpec } from "./modes.ts";
import { toggleMode } from "./toggleMode.ts";

export interface ModeToggleProps {
  /** Mode name as shown on the button (SNAP, GRID, ...). Mode names are not translated. */
  mode: ModeName;
  /** What the mode does, with its shortcut (already translated); shown as the tooltip. */
  description: string;
  className?: string;
}

/**
 * A drafting-mode toggle bound to the engine's settings: pressed while the engine reports the mode on,
 * and flipped through `settings.set` (the same as its function key). Disabled until the engine answers.
 */
export function ModeToggle({ mode, description, className }: ModeToggleProps) {
  const session = useEngineSession();
  const pressed = useEngineState((s) => (s.drafting === null ? null : modeSpec(mode).isOn(s.drafting)));
  return (
    <Tooltip content={description} side="top">
      <Toggle
        pressed={pressed ?? false}
        disabled={pressed === null}
        {...(className === undefined ? {} : { className })}
        onPressedChange={() => void toggleMode(session, mode)}
      >
        {mode}
      </Toggle>
    </Tooltip>
  );
}
