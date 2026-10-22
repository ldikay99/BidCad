import { useI18n } from "../../i18n/index.ts";
import { PanelFrame } from "../shell/PanelFrame.tsx";

/** Placeholder for the layers palette (P4.8). */
export function LayersPanel({ className }: { className?: string }) {
  const { t } = useI18n();
  return (
    <PanelFrame title={t("Layers")} {...(className === undefined ? {} : { className })}>
      <p className="text-text-dim">{t("Layers appear here once a drawing is open.")}</p>
    </PanelFrame>
  );
}
