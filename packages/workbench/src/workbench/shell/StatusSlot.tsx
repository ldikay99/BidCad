import { createContext, type ReactNode, useContext } from "react";

const StatusSlotContext = createContext<ReactNode>(null);

/** What the embedding shell wants at the end of the status bar (the standalone app puts its install and update controls there). */
export function StatusSlotProvider({ slot, children }: { slot: ReactNode; children: ReactNode }) {
  return <StatusSlotContext value={slot}>{children}</StatusSlotContext>;
}

/** The shell's status bar content, or nothing. */
export function useStatusSlot(): ReactNode {
  return useContext(StatusSlotContext);
}
