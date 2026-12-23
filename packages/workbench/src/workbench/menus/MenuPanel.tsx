import { cx, Drawer, Icon, Sheet } from "@bidcad/ui-kit";
import { type ReactNode, useEffect, useState } from "react";
import { useEngineSession } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import type { MenuEntryModel, MenuModel } from "./model.ts";
import { useMenus } from "./useMenus.ts";
import { useMenuText } from "./useMenuText.ts";
import { useRunAction } from "./useRunAction.ts";

export interface MenuPanelProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** A full-screen sheet (phones) instead of a drawer from the left edge (tablets). */
  sheet: boolean;
  /** Pinned below the menu: language, theme and the status controls that have no room in the header. */
  footer?: ReactNode;
}

/**
 * The menu below the large breakpoint: the same 11 menus as the menu bar, as a drill-down list in a
 * drawer (tablets) or a full-screen sheet (phones). The top-level entries are `menuitem`s named File to
 * Help; choosing one shows its entries, with a Back row; choosing a command runs it and closes the panel.
 */
export function MenuPanel({ open, onOpenChange, sheet, footer }: MenuPanelProps) {
  const { t } = useI18n();
  const title = t("Menu");
  const description = t("The drawing commands, grouped in menus.");
  const body = <MenuList onDone={() => onOpenChange(false)} />;
  const pinned =
    footer === undefined ? undefined : (
      <div className="flex flex-wrap items-center gap-2 border-t border-panel-border px-4 py-2">{footer}</div>
    );
  if (sheet) {
    return (
      <Sheet
        open={open}
        onOpenChange={onOpenChange}
        title={title}
        description={description}
        presentation="full"
        closeLabel={t("Close")}
        bodyClassName="p-0"
        footer={pinned}
      >
        {body}
      </Sheet>
    );
  }
  return (
    <Drawer
      open={open}
      onOpenChange={onOpenChange}
      side="left"
      size="sm"
      title={title}
      description={description}
      closeLabel={t("Close")}
      footer={pinned}
    >
      {body}
    </Drawer>
  );
}

interface Level {
  title: string;
  entries: readonly MenuEntryModel[];
}

/** The entries at `path` (a menu's name, then submenu keys), or `null` when the path no longer exists. */
function levelAt(
  menus: readonly MenuModel[],
  path: readonly string[],
  text: (label: string) => string,
): Level | null {
  const [name, ...rest] = path;
  if (name === undefined) return null;
  const menu = menus.find((m) => m.name === name);
  if (menu === undefined) return null;
  let level: Level = { title: text(menu.name), entries: menu.entries };
  for (const key of rest) {
    const sub = level.entries.find((e) => e.kind === "submenu" && e.key === key);
    if (sub === undefined || sub.kind !== "submenu") return null;
    level = { title: text(sub.label), entries: sub.entries };
  }
  return level;
}

const ROW = cx(
  "flex min-h-(--bc-control-height) w-full items-center gap-3 px-4 text-start text-ui",
  "text-text cursor-default select-none hover:bg-control-hover active:bg-control-active",
  "aria-disabled:text-text-faint aria-disabled:hover:bg-transparent",
);

function MenuList({ onDone }: { onDone: () => void }) {
  const { t } = useI18n();
  const text = useMenuText();
  const run = useRunAction();
  const session = useEngineSession();
  const menus = useMenus();
  const [path, setPath] = useState<readonly string[]>([]);

  // The registry's enabled flags are from when it was fetched: ask again as the menu opens.
  useEffect(() => {
    void session.refreshCommands();
  }, [session]);

  // A path that no longer exists (the registry changed under it) shows the top level again.
  const level = path.length === 0 ? null : levelAt(menus, path, text);

  return (
    <div
      role="menu"
      aria-label={level === null ? t("Main menu") : level.title}
      className="flex flex-col py-1"
    >
      {level === null ? (
        menus.map((menu) => (
          <button
            key={menu.name}
            type="button"
            role="menuitem"
            aria-haspopup="menu"
            className={ROW}
            onClick={() => setPath([menu.name])}
          >
            <span className="min-w-0 flex-1 truncate">{text(menu.name)}</span>
            <Icon name="chevron-right" size={12} className="shrink-0 text-text-dim" />
          </button>
        ))
      ) : (
        <>
          <button
            type="button"
            role="menuitem"
            className={cx(ROW, "border-b border-panel-border")}
            onClick={() => setPath((p) => p.slice(0, -1))}
          >
            <Icon name="chevron-left" size={12} className="shrink-0 text-text-dim" />
            <span className="min-w-0 flex-1 truncate">{t("Back")}</span>
          </button>
          <p className="m-0 px-4 py-1 text-xs font-semibold tracking-wide text-text-dim uppercase">
            {level.title}
          </p>
          {level.entries.map((entry) => {
            if (entry.kind === "separator") {
              return <hr key={entry.key} className="m-0 my-1 h-px border-0 bg-panel-border" />;
            }
            if (entry.kind === "submenu") {
              return (
                <button
                  key={entry.key}
                  type="button"
                  role="menuitem"
                  aria-haspopup="menu"
                  className={ROW}
                  onClick={() => setPath((p) => [...p, entry.key])}
                >
                  <span className="min-w-0 flex-1 truncate">{text(entry.label)}</span>
                  <Icon name="chevron-right" size={12} className="shrink-0 text-text-dim" />
                </button>
              );
            }
            const reason = !entry.enabled && entry.reason !== null ? text(entry.reason) : null;
            return (
              <button
                key={entry.key}
                type="button"
                {...(entry.checked === undefined
                  ? { role: "menuitem" }
                  : { role: "menuitemcheckbox", "aria-checked": entry.checked })}
                aria-disabled={entry.enabled ? undefined : true}
                aria-current={entry.current ? true : undefined}
                data-command={entry.id}
                className={cx(ROW, reason === null ? "" : "flex-wrap py-1")}
                onClick={() => {
                  if (!entry.enabled) return;
                  run(entry.run);
                  onDone();
                }}
              >
                <span aria-hidden="true" className="inline-flex size-4 shrink-0 items-center justify-center">
                  {entry.icon !== undefined ? (
                    <Icon name={entry.icon} size={16} />
                  ) : entry.current || entry.checked ? (
                    <Icon name="check" size={16} />
                  ) : null}
                </span>
                <span className="min-w-0 flex-1 truncate">
                  {entry.verbatim ? entry.label : text(entry.label)}
                </span>
                {entry.shortcut === undefined ? null : (
                  <span aria-hidden="true" className="shrink-0 text-text-faint">
                    {entry.shortcut}
                  </span>
                )}
                {reason === null ? null : (
                  <span className="basis-full ps-7 text-xs text-text-faint">{reason}</span>
                )}
              </button>
            );
          })}
        </>
      )}
    </div>
  );
}
