import type { HostBridge, HostContext } from "./types.ts";

/** Thrown by host operations that need the BidCad server, which does not exist yet. */
export class NotAvailableYet extends Error {
  readonly feature: string;

  constructor(feature: string) {
    super(`${feature} is not available yet`);
    this.name = "NotAvailableYet";
    this.feature = feature;
  }
}

/** The single local workspace of the standalone app: one fixed identity with every permission. */
export const LOCAL_CONTEXT: HostContext = {
  tenantId: "local",
  projectId: "local",
  userId: "local",
  displayName: "Local workspace",
  permissions: ["*"],
};

const localHosts = new WeakSet<HostBridge>();

/**
 * Standalone mode: a local single workspace with full permissions. Loading returns nothing and saving
 * throws `NotAvailableYet` until the server exists, so the workbench opens and saves files on the local
 * disk instead (see `isLocalHost`).
 */
export function createLocalHost(): HostBridge {
  const host: HostBridge = {
    getContext: () => Promise.resolve({ ...LOCAL_CONTEXT, permissions: [...LOCAL_CONTEXT.permissions] }),
    loadDrawing: () => Promise.resolve(null),
    saveDrawing: () => Promise.reject(new NotAvailableYet("Saving drawings")),
  };
  localHosts.add(host);
  return host;
}

/** The bridge is standalone mode's (`createLocalHost`): files come from and go to the local disk. */
export function isLocalHost(host: HostBridge): boolean {
  return localHosts.has(host);
}
