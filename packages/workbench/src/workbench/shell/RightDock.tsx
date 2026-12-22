import { cx, Splitter, Tabs, TabsContent, TabsList, TabsTrigger } from "@bidcad/ui-kit";
import { useState } from "react";
import { useI18n } from "../../i18n/index.ts";
import { LAYOUT_LIMITS, useUi } from "../../state/ui.ts";
import { BlocksPanel } from "../palettes/BlocksPanel.tsx";
import { LayersPanel } from "../palettes/LayersPanel.tsx";
import { PropertiesPanel } from "../palettes/PropertiesPanel.tsx";

type DockTab = "layers" | "blocks";

/**
 * Right dock: the Layers and Blocks palettes (tabs) over the Properties panel, with a splitter between
 * them. In a drawer (`fit`) the Layers part is at most 55 % of the height so Properties keeps room; a
 * drawer opened for the layers (`layersOnly`) gives them all of it, so that a long list can be read.
 */
export function RightDock({
  className,
  fit = false,
  layersOnly = false,
  onPick,
}: {
  className?: string;
  fit?: boolean;
  layersOnly?: boolean;
  /** An action that is finished in the drawing has started: an overlay over it should close. */
  onPick?: () => void;
}) {
  const { t } = useI18n();
  const layersHeight = useUi((state) => state.layersHeight);
  const setLayout = useUi((state) => state.setLayout);
  const [tab, setTab] = useState<DockTab>("layers");
  return (
    <aside
      aria-label={t("Palettes")}
      className={`flex min-h-0 min-w-0 flex-1 flex-col${className === undefined ? "" : ` ${className}`}`}
    >
      <Tabs
        value={tab}
        onValueChange={(value) => setTab(value === "blocks" ? "blocks" : "layers")}
        // In a short window Properties still keeps its share.
        style={layersOnly ? {} : { height: layersHeight, maxHeight: fit ? "55%" : "calc(100% - 200px)" }}
        className={cx("flex min-h-0 flex-col", layersOnly ? "flex-1" : "shrink-0")}
      >
        <TabsList aria-label={t("Palette")} className="shrink-0 border-b border-panel-border bg-chrome-alt">
          {/* The tool sets have a Blocks tab too: the palettes are named apart for assistive technology. */}
          <TabsTrigger value="layers" aria-label={t("Layers palette")}>
            {t("Layers")}
          </TabsTrigger>
          <TabsTrigger value="blocks" aria-label={t("Blocks palette")}>
            {t("Blocks")}
          </TabsTrigger>
        </TabsList>
        <TabsContent value="layers" data-bc-context="layers" className="min-h-0 flex-1">
          {/* The drawer is titled "Layers" already: there the panel's own title is for screen readers only. */}
          <LayersPanel
            className={cx("h-full", layersOnly && "[&>h2]:sr-only")}
            {...(onPick === undefined ? {} : { onPick })}
          />
        </TabsContent>
        <TabsContent value="blocks" className="min-h-0 flex-1">
          <BlocksPanel className="h-full" />
        </TabsContent>
      </Tabs>
      {layersOnly ? null : (
        <>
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
        </>
      )}
    </aside>
  );
}
