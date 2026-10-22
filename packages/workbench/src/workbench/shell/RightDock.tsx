import { Splitter } from "@bidcad/ui-kit";
import { useI18n } from "../../i18n/index.ts";
import { LAYOUT_LIMITS, useUi } from "../../state/ui.ts";
import { LayersPanel } from "../palettes/LayersPanel.tsx";
import { PropertiesPanel } from "../palettes/PropertiesPanel.tsx";

/** Right dock: the Layers panel over the Properties panel, with a splitter between them. */
export function RightDock() {
  const { t } = useI18n();
  const layersHeight = useUi((state) => state.layersHeight);
  const setLayout = useUi((state) => state.setLayout);
  return (
    <aside aria-label={t("Palettes")} className="flex min-h-0 min-w-0 flex-1 flex-col">
      <div data-bc-context="layers" style={{ height: layersHeight }} className="min-h-0 shrink-0">
        <LayersPanel className="h-full" />
      </div>
      <Splitter
        orientation="horizontal"
        label={t("Resize layers panel")}
        value={layersHeight}
        min={LAYOUT_LIMITS.layersHeight.min}
        max={LAYOUT_LIMITS.layersHeight.max}
        onValueChange={(value) => setLayout("layersHeight", value)}
      />
      <div data-bc-context="properties" className="flex min-h-0 flex-1 flex-col">
        <PropertiesPanel className="min-h-0 flex-1" />
      </div>
    </aside>
  );
}
