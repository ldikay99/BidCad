import { Icon, MenuBar, MenuBarItem, MenuBarMenu, MenuBarSeparator, MenuBarSub } from "@bidcad/ui-kit";
import { activeDocument, useEngineSession, useEngineState, useRecentEntries } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { buildMenus, type MenuEntryModel } from "./model.ts";
import { useMenuText } from "./useMenuText.ts";
import { useRunAction } from "./useRunAction.ts";

/**
 * The 11 menus, generated from the engine's command registry and placed by the curated layout
 * (`layout.ts`). Every item shows its icon, label, shortcut and enabled state (with the engine's reason
 * as a tooltip when disabled); selecting one runs the command (`cmd.start`) or the workbench's file
 * action. Commands the layout does not place are under each menu's "More" submenu.
 */
export function WorkbenchMenuBar() {
  const { t } = useI18n();
  const text = useMenuText();
  const session = useEngineSession();
  const commands = useEngineState((s) => s.commands);
  const ready = useEngineState((s) => s.status === "ready");
  const docs = useEngineState((s) => s.docs);
  const activeDoc = useEngineState((s) => s.activeDoc);
  const hasDoc = useEngineState((s) => activeDocument(s) !== null);
  const recent = useRecentEntries();
  const menus = buildMenus(commands, {
    ready,
    hasDoc,
    docs,
    activeDoc,
    ...(recent === null ? {} : { recent }),
  });
  return (
    <MenuBar
      aria-label={t("Main menu")}
      // The registry's enabled flags are from when it was fetched: ask again as a menu opens.
      onValueChange={(open) => {
        if (open !== "") void session.refreshCommands();
      }}
    >
      {menus.map((menu) => (
        <MenuBarMenu key={menu.name} label={text(menu.name)}>
          {menu.entries.length === 0 ? (
            <MenuBarItem disabled>{t("Waiting for the drawing engine…")}</MenuBarItem>
          ) : (
            <MenuEntries entries={menu.entries} />
          )}
        </MenuBarMenu>
      ))}
    </MenuBar>
  );
}

function MenuEntries({ entries }: { entries: readonly MenuEntryModel[] }) {
  const text = useMenuText();
  const run = useRunAction();
  return entries.map((entry) => {
    if (entry.kind === "separator") return <MenuBarSeparator key={entry.key} />;
    if (entry.kind === "submenu") {
      return (
        <MenuBarSub key={entry.key} label={text(entry.label)} icon={null}>
          <MenuEntries entries={entry.entries} />
        </MenuBarSub>
      );
    }
    const name = entry.icon ?? (entry.current ? "make-current" : undefined);
    return (
      <MenuBarItem
        key={entry.key}
        icon={name === undefined ? null : <Icon name={name} size={16} />}
        shortcut={entry.shortcut}
        disabled={!entry.enabled}
        disabledReason={entry.reason === null ? null : text(entry.reason)}
        aria-current={entry.current ? true : undefined}
        data-command={entry.id}
        onSelect={() => run(entry.run)}
      >
        {entry.verbatim ? entry.label : text(entry.label)}
      </MenuBarItem>
    );
  });
}
