import { Splitter } from "@bidcad/ui-kit";
import { useI18n } from "../../i18n/index.ts";
import { LAYOUT_LIMITS, useUi } from "../../state/ui.ts";
import { ErrorBoundary } from "../ErrorBoundary.tsx";
import { ClosedStrip } from "./ClosedStrip.tsx";
import { RightDock } from "./RightDock.tsx";
import { useRegion } from "./regions.ts";

/**
 * The right dock and what stays of it when closed: a strip at the right edge that opens it at the layers or
 * at the properties. Dragging its splitter past the smallest width closes it too.
 */
export function DockRegion({ splitter }: { splitter: boolean }) {
  const { t } = useI18n();
  const dock = useRegion("dock");
  const layers = useRegion("layers");
  const properties = useRegion("properties");
  const width = useUi((state) => state.dockWidth);
  const setLayout = useUi((state) => state.setLayout);
  if (!dock.open) {
    return (
      <ClosedStrip
        edge="right"
        tabs={[
          {
            label: t("Layers"),
            name: t("Open Layers"),
            icon: "layers-panel",
            focusIds: ["open:dock", "open:layers"],
            onOpen: layers.reopen,
          },
          {
            label: t("Properties"),
            name: t("Open Properties"),
            icon: "properties",
            focusIds: ["open:properties"],
            onOpen: properties.reopen,
          },
        ]}
      />
    );
  }
  return (
    <>
      {splitter ? (
        <Splitter
          orientation="vertical"
          invert
          label={t("Resize palettes")}
          value={width}
          min={LAYOUT_LIMITS.dockWidth.min}
          max={LAYOUT_LIMITS.dockWidth.max}
          onValueChange={(value) => setLayout("dockWidth", value)}
          onReset={() => setLayout("dockWidth", LAYOUT_LIMITS.dockWidth.initial)}
          onCollapse={dock.close}
        />
      ) : null}
      <div style={{ width }} className="flex max-w-[40%] min-h-0 shrink-0 flex-col">
        <ErrorBoundary>
          <RightDock closable />
        </ErrorBoundary>
      </div>
    </>
  );
}
