import { MenuBar, MenuBarItem, MenuBarMenu, MenuBarSeparator } from "@bidcad/ui-kit";
import { activeDocument, useEngineState, useFileActions } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";

/**
 * The 11 top-level menus. File > New / Open / Save / Save As run the workbench's file actions; the
 * other menus stay empty until they are generated from the command registry (P4.6).
 */
export function WorkbenchMenuBar() {
  const { t } = useI18n();
  const menus = [
    t("Edit"),
    t("View"),
    t("Insert"),
    t("Format"),
    t("Tools"),
    t("Draw"),
    t("Dimension"),
    t("Modify"),
    t("Window"),
    t("Help"),
  ];
  return (
    <MenuBar aria-label={t("Main menu")}>
      <FileMenu />
      {menus.map((label) => (
        <MenuBarMenu key={label} label={label}>
          <MenuBarItem disabled>{t("No commands available yet")}</MenuBarItem>
        </MenuBarMenu>
      ))}
    </MenuBar>
  );
}

function FileMenu() {
  const { t } = useI18n();
  const files = useFileActions();
  const ready = useEngineState((s) => s.status === "ready");
  const hasDoc = useEngineState((s) => activeDocument(s) !== null);
  return (
    <MenuBarMenu label={t("File")}>
      <MenuBarItem
        disabled={!ready}
        aria-keyshortcuts="Control+N"
        onSelect={() => void files.newDrawing(true)}
      >
        {t("New Drawing (Metric)")}
        <span aria-hidden="true" className="ms-auto ps-6 text-text-faint">
          Ctrl+N
        </span>
      </MenuBarItem>
      <MenuBarItem disabled={!ready} onSelect={() => void files.newDrawing(false)}>
        {t("New Drawing (Imperial)")}
      </MenuBarItem>
      <MenuBarItem disabled={!ready} aria-keyshortcuts="Control+O" onSelect={() => void files.open()}>
        {t("Open…")}
        <span aria-hidden="true" className="ms-auto ps-6 text-text-faint">
          Ctrl+O
        </span>
      </MenuBarItem>
      <MenuBarSeparator />
      <MenuBarItem
        disabled={!ready || !hasDoc}
        aria-keyshortcuts="Control+S"
        onSelect={() => void files.save()}
      >
        {t("Save")}
        <span aria-hidden="true" className="ms-auto ps-6 text-text-faint">
          Ctrl+S
        </span>
      </MenuBarItem>
      <MenuBarItem
        disabled={!ready || !hasDoc}
        aria-keyshortcuts="Control+Shift+S"
        onSelect={() => files.requestSaveAs()}
      >
        {t("Save As…")}
        <span aria-hidden="true" className="ms-auto ps-6 text-text-faint">
          Ctrl+Shift+S
        </span>
      </MenuBarItem>
    </MenuBarMenu>
  );
}
