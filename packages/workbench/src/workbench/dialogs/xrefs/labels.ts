import { useI18n } from "../../../i18n/index.ts";
import type { XrefAction, XrefRow } from "./model.ts";

/** The words of the External References dialog (every one a literal `t()` call, so the catalogs can find it). */
export function useXrefLabels(): {
  status: (status: XrefRow["status"]) => string;
  type: (type: XrefRow["type"]) => string;
  done: (action: XrefAction | "attach", name: string) => string;
} {
  const { t } = useI18n();
  return {
    status: (status) => {
      switch (status) {
        case "Loaded":
          return t("Loaded");
        case "Unloaded":
          return t("Unloaded");
        case "Not Found":
          return t("Not found");
        case "Unresolved":
          return t("Unresolved");
        case "Unreferenced":
          return t("Unreferenced");
        case "Not loaded":
          return t("Not loaded");
        case "Other":
          return t("Unknown");
      }
    },
    type: (type) => (type === "Overlay" ? t("Overlay") : t("Attachment")),
    done: (action, name) => {
      switch (action) {
        case "reload":
          return t("{name} was reloaded.", { name });
        case "unload":
          return t("{name} was unloaded.", { name });
        case "detach":
          return t("{name} was detached.", { name });
        case "bind":
        case "bindInsert":
          return t("{name} was bound to the drawing.", { name });
        case "path":
          return t("The path of {name} was changed.", { name });
        case "type":
          return t("The type of {name} was changed.", { name });
        case "attach":
          return t("{name} was attached.", { name });
      }
    },
  };
}
