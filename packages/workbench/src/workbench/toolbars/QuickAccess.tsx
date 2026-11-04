import { activeDocument, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import type { FileActionName } from "../menus/layout.ts";
import { FILE_ICON, FILE_SHORTCUT, iconOf, shortcutText, startsInteractively } from "../menus/model.ts";
import { useRunAction } from "../menus/useRunAction.ts";
import { ToolButton } from "./ToolButton.tsx";
import { QUICK_ACCESS } from "./toolsets.ts";

/** Where the quick access toolbar lives: its own row, or only Undo and Redo merged into the header. */
export type QuickAccessVariant = "row" | "header";

/** Command ids kept in the header on small screens (the rest is in the menu). */
const HEADER_COMMANDS: ReadonlySet<string> = new Set(["u", "redo"]);

/**
 * Quick-access toolbar: New, Open, Save, Save As (the workbench's file actions), Undo, Redo and Plot
 * (engine commands, enabled as the registry says). On small screens only Undo and Redo stay, in the header.
 */
export function QuickAccess({ variant = "row" }: { variant?: QuickAccessVariant }) {
  const { t } = useI18n();
  const run = useRunAction();
  const commands = useEngineState((s) => s.commands);
  const ready = useEngineState((s) => s.status === "ready");
  const hasDoc = useEngineState((s) => activeDocument(s) !== null);
  const header = variant === "header";
  const byId = new Map(commands.map((c) => [c.id, c] as const));
  const fileLabel: Record<string, string> = {
    "new-metric": t("New"),
    open: t("Open"),
    save: t("Save"),
    "save-as": t("Save As"),
  };
  const commandLabel: Record<string, string> = { u: t("Undo"), redo: t("Redo"), plot: t("Plot") };
  const buttons = QUICK_ACCESS.map((entry, index) => {
    if (entry === "-") {
      if (header) return null;
      // biome-ignore lint/suspicious/noArrayIndexKey: separators are static and carry no identity.
      return <span key={index} aria-hidden="true" className="mx-2 h-4 w-px shrink-0 bg-panel-border" />;
    }
    if ("file" in entry) {
      if (header) return null;
      const action: FileActionName = entry.file;
      const needsDoc = action === "save" || action === "save-as";
      return (
        <ToolButton
          key={action}
          icon={FILE_ICON[action]}
          label={fileLabel[action] ?? action}
          shortcut={FILE_SHORTCUT[action]}
          enabled={ready && (!needsDoc || hasDoc)}
          reason={ready && needsDoc && !hasDoc ? t("No drawing is open.") : null}
          compact
          onRun={() => run({ type: "file", action })}
        />
      );
    }
    if (header && !HEADER_COMMANDS.has(entry.id)) return null;
    const info = byId.get(entry.id);
    const icon = iconOf(entry.id);
    if (info === undefined || icon === undefined) return null;
    return (
      <ToolButton
        key={info.id}
        icon={icon}
        label={commandLabel[info.id] ?? info.label}
        commandId={info.id}
        shortcut={shortcutText(info)}
        enabled={info.enabled}
        reason={info.disabledReason}
        compact
        onRun={() => run({ type: "command", id: info.id, interactive: startsInteractively(info) })}
      />
    );
  });
  if (header) return <>{buttons}</>;
  return (
    <div
      role="toolbar"
      aria-label={t("Quick access toolbar")}
      className="flex h-(--bc-bar-height) min-w-0 items-center gap-1 overflow-x-auto border-b border-panel-border bg-chrome px-3"
    >
      {buttons}
    </div>
  );
}
