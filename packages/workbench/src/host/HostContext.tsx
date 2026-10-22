import { createContext, useContext } from "react";
import type { HostBridge } from "./types.ts";

const HostBridgeContext = createContext<HostBridge | null>(null);

export const HostProvider = HostBridgeContext.Provider;

/** The host bridge of the workbench this component lives in. */
export function useHost(): HostBridge {
  const host = useContext(HostBridgeContext);
  if (host === null) throw new Error("useHost must be used inside <BidCadWorkbench>");
  return host;
}
