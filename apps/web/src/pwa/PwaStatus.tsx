import { useI18n } from "@bidcad/workbench/shell";
import { useSyncExternalStore } from "react";
import type { Pwa } from "./pwa.ts";

/**
 * The standalone app's controls at the end of the status bar: that the app works offline, the install
 * button (where the browser offers one) and the update button (when a newer build waits). Nothing shows
 * where there is nothing to say.
 */
export function PwaStatus({ pwa }: { pwa: Pwa }) {
  const { t } = useI18n();
  const state = useSyncExternalStore(pwa.store.subscribe, pwa.store.getState);
  if (!state.offlineReady && !state.updateReady && !state.installable) return null;
  return (
    <div className="shell-pwa" data-testid="pwa-status">
      {state.offlineReady ? (
        <span
          className="shell-pwa-text"
          title={t("BidCad is saved on this device and starts without a connection.")}
        >
          {t("Ready offline")}
        </span>
      ) : null}
      {state.installable ? (
        <button type="button" className="shell-pwa-button" onClick={() => void pwa.install()}>
          {t("Install BidCad")}
        </button>
      ) : null}
      {state.updateReady ? (
        <button
          type="button"
          className="shell-pwa-button shell-pwa-update"
          title={t("A new version is ready. Unsaved drawings can be restored after the reload.")}
          onClick={() => pwa.applyUpdate()}
        >
          {t("Update and reload")}
        </button>
      ) : null}
    </div>
  );
}
