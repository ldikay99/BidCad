import { activeDocument, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import type { FileActionName } from "../menus/layout.ts";
import { FILE_ICON, FILE_SHORTCUT, iconOf, shortcutText, startsInteractively } from "../menus/model.ts";
import { useRunAction } from "../menus/useRunAction.ts";
import { ToolButton } from "./ToolButton.tsx";
import { QUICK_ACCESS } from "./toolsets.ts";

/**
 * Quick-access toolbar: New, Open, Save, Save As (the workbench's file actions), Undo, Redo and Plot
 * (engine commands, enabled as the registry says).
 */
export function QuickAccess() {
  const { t } = useI18n();
  const run = useRunAction();
  const commands = useEngineState((s) => s.commands);
  const ready = useEngineState((s) => s.status === "ready");
  const hasDoc = useEngineState((s) => activeDocument(s) !== null);
  const byId = new Map(commands.map((c) => [c.id, c] as const));
  const fileLabel: Record<string, string> = {
    "new-metric": t("New"),
    open: t("Open"),
    save: t("Save"),
    "save-as": t("Save As"),
  };
  const commandLabel: Record<string, string> = { u: t("Undo"), redo: t("Redo"), plot: t("Plot") };
  return (
    <div
      role="toolbar"
      aria-label={t("Quick access toolbar")}
      className="flex h-8 items-center gap-1 border-b border-panel-border bg-chrome px-3"
    >
      {QUICK_ACCESS.map((entry, index) => {
        if (entry === "-") {
          // biome-ignore lint/suspicious/noArrayIndexKey: separators are static and carry no identity.
          return <span key={index} aria-hidden="true" className="mx-2 h-4 w-px bg-panel-border" />;
        }
        if ("file" in entry) {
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
      })}
    </div>
  );
}
