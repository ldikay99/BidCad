import { useMemo } from "react";
import { useI18n } from "../../i18n/index.ts";
import { menuText } from "./labels.ts";

/**
 * Translates what the registry and the layouts word in English (command labels, menu and submenu names,
 * disabled reasons the interface itself writes). A text the table does not know shows as it is, so a
 * command the engine adds later is never blank.
 */
export function useMenuText(): (source: string) => string {
  const { t } = useI18n();
  // One table per language (building it calls `t` for every label).
  const table = useMemo(() => menuText(t), [t]);
  return (source) => table[source] ?? source;
}
