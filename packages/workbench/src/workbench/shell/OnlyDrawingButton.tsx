import { Button, cx, WithTooltip } from "@bidcad/ui-kit";
import { useI18n } from "../../i18n/index.ts";
import { useUi } from "../../state/ui.ts";
import { useShortcutChord } from "../shortcuts/useShortcutChord.ts";
import { ONLY_DRAWING_ACTION } from "./onlyDrawing.ts";

/**
 * The button of "Only the drawing": in the status bar, and floating over the drawing while the status bar
 * is out of sight. Its tooltip says what it does and the key that does the same.
 */
export function OnlyDrawingButton({ floating = false }: { floating?: boolean }) {
  const { t } = useI18n();
  const on = useUi((state) => state.onlyDrawing);
  const setOnly = useUi((state) => state.setOnlyDrawing);
  const chord = useShortcutChord(ONLY_DRAWING_ACTION);
  return (
    <WithTooltip
      label={on ? t("Show the panels again (or Esc)") : t("Hide everything but the drawing")}
      {...(chord === undefined ? {} : { shortcut: chord })}
      side="top"
    >
      <Button
        variant={floating ? "default" : "ghost"}
        aria-pressed={on}
        aria-keyshortcuts={chord?.replaceAll("Ctrl", "Control")}
        data-bc-only={on ? "exit" : "enter"}
        className={cx("shrink-0", floating && "border-accent! shadow-lg")}
        onClick={() => setOnly(!on)}
      >
        {t("Only the drawing")}
      </Button>
    </WithTooltip>
  );
}
