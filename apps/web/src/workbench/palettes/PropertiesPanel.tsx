import { useI18n } from "../../i18n/index.ts";
import { PanelFrame } from "../shell/PanelFrame.tsx";

/** Placeholder for the properties palette (P4.8). The selection count will come from the engine mirror. */
export function PropertiesPanel({ className }: { className?: string }) {
  const { t, tp } = useI18n();
  return (
    <PanelFrame title={t("Properties")} {...(className === undefined ? {} : { className })}>
      <p>{tp("{n} object selected|{n} objects selected", 0)}</p>
      <p className="mt-2 text-text-dim">{t("Select objects to see their properties.")}</p>
    </PanelFrame>
  );
}
