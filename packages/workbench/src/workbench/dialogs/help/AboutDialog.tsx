import { BidCadLogo, Button, Dialog, DialogFooter } from "@bidcad/ui-kit";
import { useI18n } from "../../../i18n/index.ts";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import { loadAbout } from "./model.ts";

/**
 * About BidCad: the logo, the product's name and the version, both as `help.about` reports them. Nothing
 * else: no credits and no links.
 */
export function AboutDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const { state } = useEngineLoad(loadAbout);
  const about = state.status === "ready" ? state.data : null;
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={t("About BidCad")}
      description={t("The product and its version.")}
      size="sm"
      footer={
        <DialogFooter>
          <Button variant="primary" onClick={onClose}>
            {t("Close")}
          </Button>
        </DialogFooter>
      }
    >
      <div className="flex flex-col items-center gap-2 py-3 text-center">
        <BidCadLogo variant="mark" size={64} className="text-text" />
        <p className="text-2xl font-semibold">{about?.product ?? "BidCad"}</p>
        {state.status === "error" ? (
          <p role="alert" className="text-danger">
            {state.message}
          </p>
        ) : (
          <p className="text-text-dim" aria-live="polite">
            {about === null ? t("Loading…") : t("Version {version}", { version: about.version })}
          </p>
        )}
      </div>
    </Dialog>
  );
}
