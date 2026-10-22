import { MenuBar, MenuBarItem, MenuBarMenu } from "@bidcad/ui-kit";
import { useI18n } from "../../i18n/index.ts";

/**
 * The 11 top-level menus. They are empty until the command registry is available (P4.6), when the
 * items are generated from it plus the curated menu layout.
 */
export function WorkbenchMenuBar() {
  const { t } = useI18n();
  const menus = [
    t("File"),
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
      {menus.map((label) => (
        <MenuBarMenu key={label} label={label}>
          <MenuBarItem disabled>{t("No commands available yet")}</MenuBarItem>
        </MenuBarMenu>
      ))}
    </MenuBar>
  );
}
