import { IconButton } from "@bidcad/ui-kit";
import { useI18n } from "../../i18n/index.ts";

/** Quick-access toolbar. The buttons stay disabled until the engine can run their commands. */
export function QuickAccess() {
  const { t } = useI18n();
  return (
    <div
      role="toolbar"
      aria-label={t("Quick access toolbar")}
      className="flex h-8 items-center gap-1 border-b border-panel-border bg-chrome px-3"
    >
      <IconButton icon="new" label={t("New")} disabled />
      <IconButton icon="open" label={t("Open")} disabled />
      <IconButton icon="save" label={t("Save")} disabled />
      <span aria-hidden="true" className="mx-2 h-4 w-px bg-panel-border" />
      <IconButton icon="undo" label={t("Undo")} disabled />
      <IconButton icon="redo" label={t("Redo")} disabled />
    </div>
  );
}
