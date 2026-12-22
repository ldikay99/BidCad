import { Drawer, type ShellLayout, type WidthClass } from "@bidcad/ui-kit";
import { useI18n } from "../../i18n/index.ts";
import { MenuPanel } from "../menus/MenuPanel.tsx";
import { OfflineIndicator } from "../statusbar/OfflineIndicator.tsx";
import { ToolSets } from "../toolbars/ToolSets.tsx";
import { LanguageSwitch, ThemeToggle } from "./AppearanceControls.tsx";
import { isPalettes, type ShellPanel } from "./panels.ts";
import { RightDock } from "./RightDock.tsx";
import { useStatusSlot } from "./StatusSlot.tsx";

export interface ShellPanelsProps {
  layout: ShellLayout;
  width: WidthClass;
  panel: ShellPanel;
  onClose: () => void;
}

/**
 * The drawers and sheets of the small layouts: the menu, the tool sets and the palettes, each shown only
 * while its header button or bottom bar item has opened it. Each is a modal overlay (Esc, a tap outside
 * and the close button close it; focus returns to the opener) and none exists in the DOM while closed.
 */
export function ShellPanels({ layout, width, panel, onClose }: ShellPanelsProps) {
  const { t } = useI18n();
  const slot = useStatusSlot();
  const close = (open: boolean) => {
    if (!open) onClose();
  };
  const bottomTools = layout.tools === "bottom-bar";
  const bottomPalettes = layout.palettes === "bottom-drawer";
  // Language and theme leave the header below the tablet breakpoint; the status controls leave with the
  // status bar on a phone. They live at the bottom of the menu.
  const footer =
    width === "s" || width === "xs" ? (
      <>
        <LanguageSwitch />
        <ThemeToggle />
        {layout.statusBar === "bottom-bar" ? (
          <>
            <OfflineIndicator />
            {slot}
          </>
        ) : null}
      </>
    ) : undefined;
  return (
    <>
      {layout.menu === "button" ? (
        <MenuPanel open={panel === "menu"} onOpenChange={close} sheet={width === "xs"} footer={footer} />
      ) : null}
      {layout.tools === "drawer" || bottomTools ? (
        <Drawer
          open={panel === "tools"}
          onOpenChange={close}
          side={bottomTools ? "bottom" : "left"}
          size={bottomTools ? "60dvh" : "sm"}
          title={t("Tools")}
          description={t("The drawing and editing tools, grouped in sets.")}
          closeLabel={t("Close")}
        >
          <ToolSets onPick={onClose} />
        </Drawer>
      ) : null}
      {layout.palettes === "dock" ? null : (
        <Drawer
          open={isPalettes(panel)}
          onOpenChange={close}
          side={bottomPalettes ? "bottom" : "right"}
          size={bottomPalettes ? "75dvh" : "md"}
          title={panel === "properties" ? t("Properties") : t("Layers")}
          description={t("The layers, blocks and properties of the drawing.")}
          closeLabel={t("Close")}
        >
          <RightDock className="h-full" fit layersOnly={panel === "layers"} onPick={onClose} />
        </Drawer>
      )}
    </>
  );
}
