import { WithTooltip } from "@bidcad/ui-kit";
import { useSyncExternalStore } from "react";
import { useI18n } from "../../i18n/index.ts";

function subscribe(onChange: () => void): () => void {
  window.addEventListener("online", onChange);
  window.addEventListener("offline", onChange);
  return () => {
    window.removeEventListener("online", onChange);
    window.removeEventListener("offline", onChange);
  };
}

const online = () => navigator.onLine;
// A page that is rendered without a window (never in the browser) counts as online.
const serverOnline = () => true;

/** Whether the browser says it has a connection (`false` after the `offline` event). */
export function useOnline(): boolean {
  return useSyncExternalStore(subscribe, online, serverOnline);
}

/**
 * "Offline" in the status bar while the browser has no connection. Drawing, editing and saving to the local
 * disk keep working; only what needs the server (opening DWG files) does not.
 */
export function OfflineIndicator() {
  const { t } = useI18n();
  if (useOnline()) return null;
  return (
    <WithTooltip label={t("No connection. Drawing and saving to this device keep working.")} side="top">
      <span
        role="status"
        data-testid="offline-indicator"
        className="shrink-0 rounded-sm border border-field-border px-2 text-xs text-text-dim"
      >
        {t("Offline")}
      </span>
    </WithTooltip>
  );
}
