import { LANGUAGES } from "@bidcad/i18n";
import { Button, IconButton, Tooltip } from "@bidcad/ui-kit";
import { useI18n, useLanguage } from "../../i18n/index.ts";
import { useEffectiveTheme } from "../../state/theme.ts";
import { useUi } from "../../state/ui.ts";

/** Switches between the dark and the light theme and remembers the choice. */
export function ThemeToggle() {
  const { t } = useI18n();
  const theme = useEffectiveTheme();
  const setTheme = useUi((state) => state.setTheme);
  return theme === "dark" ? (
    <IconButton icon="sun" label={t("Switch to light theme")} onClick={() => setTheme("light")} />
  ) : (
    <IconButton icon="moon" label={t("Switch to dark theme")} onClick={() => setTheme("dark")} />
  );
}

/** Cycles through the available languages and remembers the choice. */
export function LanguageSwitch() {
  const { t } = useI18n();
  const language = useLanguage();
  const setLanguage = useUi((state) => state.setLanguage);
  const index = LANGUAGES.findIndex((entry) => entry.code === language);
  const next = LANGUAGES[(index + 1) % LANGUAGES.length];
  return (
    <Tooltip content={t("Change language")}>
      <Button
        variant="ghost"
        aria-label={t("Change language")}
        onClick={() => next !== undefined && setLanguage(next.code)}
        className="font-mono uppercase"
      >
        {language}
      </Button>
    </Tooltip>
  );
}
