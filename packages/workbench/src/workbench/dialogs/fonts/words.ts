import { useI18n } from "../../../i18n/index.ts";
import type { FontRefusal } from "./addFonts.ts";

/** How a refused font file is explained. */
export function useRefusalText(): (r: FontRefusal) => string {
  const { t } = useI18n();
  return (r) => {
    if (r.reason === "notAFont") return t("{file} is not a font BidCad can read.", { file: r.file });
    if (r.reason === "tooLarge") return t("{file} is too large.", { file: r.file });
    if (r.reason === "tooMany") return t("Your font library is full; remove a font first.");
    if (r.reason === "storage") {
      return t("{file} could not be kept in this browser; it is used until the page is closed.", {
        file: r.file,
      });
    }
    return t("{file} could not be read: {reason}", { file: r.file, reason: r.message });
  };
}
