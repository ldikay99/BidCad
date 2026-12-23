import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { type ActionId, buildKeymap } from "./keymap.ts";
import { useShortcuts } from "./store.ts";

/** The keys that run an action now (the person may have changed them); `undefined` when none do. */
export function useShortcutChord(action: ActionId): string | undefined {
  const session = useEngineSession();
  const commands = useEngineState((s) => s.commands);
  const overrides = useShortcuts(session, (s) => s.overrides);
  for (const binding of buildKeymap(commands, overrides).values()) {
    if (binding.action === action) return binding.chord;
  }
  return undefined;
}
