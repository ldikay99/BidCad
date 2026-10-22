import { IconButton, Tabs, TabsList, TabsTrigger } from "@bidcad/ui-kit";
import { useI18n } from "../../i18n/index.ts";

/** File tabs strip. One placeholder drawing until documents are mirrored from the engine (P4.9). */
export function FileTabs() {
  const { t } = useI18n();
  return (
    <Tabs value="untitled" className="border-b border-panel-border bg-chrome-alt">
      <TabsList aria-label={t("Open drawings")} className="items-center gap-1 px-2">
        <TabsTrigger value="untitled">{t("Untitled")}</TabsTrigger>
        <IconButton icon="close" label={t("Close drawing")} iconSize={12} className="size-5" disabled />
        <IconButton icon="plus" label={t("New drawing")} iconSize={14} className="size-5" disabled />
      </TabsList>
    </Tabs>
  );
}
