import { cx, IconButton, Splitter, Tabs, TabsContent, TabsList, TabsTrigger } from "@bidcad/ui-kit";
import { useState } from "react";
import { useI18n } from "../../i18n/index.ts";
import { LAYOUT_LIMITS, useUi } from "../../state/ui.ts";
import { BlocksPanel } from "../palettes/BlocksPanel.tsx";
import { LayersPanel } from "../palettes/LayersPanel.tsx";
import { PropertiesPanel } from "../palettes/PropertiesPanel.tsx";
import { useFocusTarget, useRegion } from "./regions.ts";
import { SectionBar } from "./SectionBar.tsx";

type DockTab = "layers" | "blocks";

/**
 * Right dock: the Layers and Blocks palettes (tabs) over the Properties panel, with a splitter between
 * them. When `closable` (docked) each of the two sections closes to its title bar and the whole dock closes
 * from its own button. In a drawer (`fit`) the Layers part is at most 55 % of the height so Properties keeps
 * room; a drawer opened for the layers (`layersOnly`) gives them all of it, so that a long list can be read.
 */
export function RightDock({
  className,
  fit = false,
  layersOnly = false,
  closable = false,
  onPick,
}: {
  className?: string;
  fit?: boolean;
  layersOnly?: boolean;
  closable?: boolean;
  /** An action that is finished in the drawing has started: an overlay over it should close. */
  onPick?: () => void;
}) {
  const { t } = useI18n();
  const layersHeight = useUi((state) => state.layersHeight);
  const setLayout = useUi((state) => state.setLayout);
  const layers = useRegion("layers");
  const properties = useRegion("properties");
  const [tab, setTab] = useState<DockTab>("layers");
  // A drawer has its own close button and always shows both.
  const showLayers = !closable || layers.open;
  const showProperties = !layersOnly && (!closable || properties.open);
  const closeDock = closable ? <CloseDockButton /> : null;
  return (
    <aside
      aria-label={t("Palettes")}
      className={`flex min-h-0 min-w-0 flex-1 flex-col${className === undefined ? "" : ` ${className}`}`}
    >
      {showLayers ? (
        <Tabs
          value={tab}
          onValueChange={(value) => setTab(value === "blocks" ? "blocks" : "layers")}
          // In a short window Properties still keeps its share.
          style={
            layersOnly || !showProperties
              ? {}
              : { height: layersHeight, maxHeight: fit ? "55%" : "calc(100% - 200px)" }
          }
          className={cx("flex min-h-0 flex-col", layersOnly || !showProperties ? "flex-1" : "shrink-0")}
        >
          <div className="flex shrink-0 items-center border-b border-panel-border bg-chrome-alt pe-1">
            {closable ? (
              <SectionToggle
                focusId="close:layers"
                label={t("Hide layers and blocks")}
                onClick={layers.close}
              />
            ) : null}
            <TabsList aria-label={t("Palette")} className="min-w-0 flex-1">
              {/* The tool sets have a Blocks tab too: the palettes are named apart for assistive technology. */}
              <TabsTrigger value="layers" aria-label={t("Layers palette")}>
                {t("Layers")}
              </TabsTrigger>
              <TabsTrigger value="blocks" aria-label={t("Blocks palette")}>
                {t("Blocks")}
              </TabsTrigger>
            </TabsList>
            {closeDock}
          </div>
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
      ) : (
        <SectionBar
          title={t("Layers and Blocks")}
          name={t("Show layers and blocks")}
          focusId="open:layers"
          onOpen={layers.reopen}
          trailing={closeDock}
        />
      )}
      {showLayers && showProperties ? (
        <Splitter
          orientation="horizontal"
          label={t("Resize layers panel")}
          value={layersHeight}
          min={LAYOUT_LIMITS.layersHeight.min}
          max={LAYOUT_LIMITS.layersHeight.max}
          onValueChange={(value) => setLayout("layersHeight", value)}
          onReset={() => setLayout("layersHeight", LAYOUT_LIMITS.layersHeight.initial)}
          {...(closable ? { onCollapse: layers.close } : {})}
        />
      ) : null}
      {showProperties ? (
        <div data-bc-context="properties" className="flex min-h-0 flex-1 flex-col">
          <PropertiesPanel
            className="min-h-0 flex-1"
            {...(closable
              ? {
                  headerStart: (
                    <SectionToggle
                      focusId="close:properties"
                      label={t("Hide properties")}
                      onClick={properties.close}
                    />
                  ),
                }
              : {})}
          />
        </div>
      ) : layersOnly ? null : (
        <div className="mt-auto">
          <SectionBar
            title={t("Properties")}
            name={t("Show properties")}
            focusId="open:properties"
            onOpen={properties.reopen}
          />
        </div>
      )}
    </aside>
  );
}

/** The button in a section's header that closes it to its title bar. */
function SectionToggle({ focusId, label, onClick }: { focusId: string; label: string; onClick: () => void }) {
  const ref = useFocusTarget(focusId);
  return <IconButton ref={ref} icon="chevron-down" label={label} aria-expanded onClick={onClick} />;
}

/** The dock's own close button, at the end of its first header. */
function CloseDockButton() {
  const { t } = useI18n();
  const dock = useRegion("dock");
  const ref = useFocusTarget("close:dock");
  return (
    <IconButton
      ref={ref}
      icon="close"
      label={t("Close the palettes")}
      className="shrink-0"
      onClick={dock.close}
    />
  );
}
