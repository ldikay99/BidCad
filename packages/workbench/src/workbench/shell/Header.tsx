import { IconButton, type ShellLayout, type WidthClass } from "@bidcad/ui-kit";
import { useI18n } from "../../i18n/index.ts";
import { WorkbenchMenuBar } from "../menus/MenuBar.tsx";
import { DrawingsMenu } from "../tabs/DrawingsMenu.tsx";
import { QuickAccess } from "../toolbars/QuickAccess.tsx";
import { LanguageSwitch, ThemeToggle } from "./AppearanceControls.tsx";
import type { ShellPanel } from "./panels.ts";
import { Wordmark } from "./Wordmark.tsx";

export interface HeaderProps {
  layout: ShellLayout;
  width: WidthClass;
  /** The panel that is open now, to show which header button opened it. */
  panel: ShellPanel;
  onOpen: (panel: ShellPanel) => void;
}

/**
 * The top row. Wide screens: the logo, the menu bar and the appearance controls. Below the menu bar's
 * breakpoint the menu is one "Menu" button; where the tab strip does not fit the active drawing is a
 * "Drawings" dropdown; Undo and Redo join the header when the quick access row is gone; the tool sets and
 * the palettes that became drawers are opened by header buttons. Every control keeps its accessible name.
 */
export function Header({ layout, width, panel, onOpen }: HeaderProps) {
  const { t } = useI18n();
  const wide = width === "m" || width === "l" || width === "xl";
  const palettesInDrawer = layout.palettes === "drawer";
  return (
    <header className="flex h-(--bc-bar-height) min-w-0 items-center gap-1 border-b border-panel-border bg-chrome-alt ps-2 pe-2">
      {layout.menu === "button" ? (
        <IconButton
          icon="menu"
          label={t("Menu")}
          aria-haspopup="dialog"
          aria-expanded={panel === "menu"}
          onClick={() => onOpen("menu")}
        />
      ) : null}
      {wide ? <Wordmark /> : null}
      {layout.menu === "bar" ? <WorkbenchMenuBar /> : null}
      {layout.fileTabs === "dropdown" ? (
        <div className="flex min-w-0 flex-1 items-center">
          <DrawingsMenu />
        </div>
      ) : null}
      {layout.quickAccess === "header" ? <QuickAccess variant="header" /> : null}
      <div className="ms-auto flex shrink-0 items-center gap-1">
        {layout.tools === "drawer" ? (
          <IconButton
            icon="tool-palettes"
            label={t("Tools")}
            aria-haspopup="dialog"
            aria-expanded={panel === "tools"}
            onClick={() => onOpen("tools")}
          />
        ) : null}
        {palettesInDrawer ? (
          <>
            <IconButton
              icon="layers-panel"
              label={t("Layers")}
              aria-haspopup="dialog"
              aria-expanded={panel === "layers"}
              onClick={() => onOpen("layers")}
            />
            <IconButton
              icon="properties"
              label={t("Properties")}
              aria-haspopup="dialog"
              aria-expanded={panel === "properties"}
              onClick={() => onOpen("properties")}
            />
          </>
        ) : null}
        {layout.menu === "bar" || width === "m" ? (
          <>
            <LanguageSwitch />
            <ThemeToggle />
          </>
        ) : null}
      </div>
    </header>
  );
}
