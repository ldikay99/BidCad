import type { HandleMode } from "@bidcad/protocol";
import { Checkbox, Icon, type IconName, RadioGroup, RadioTile } from "@bidcad/ui-kit";
import { useStore } from "zustand";
import { useEngineSession } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { HANDLE_MODES, handlePrefsOf } from "./handlePrefs.ts";
import { ToolPopover } from "./ToolPopover.tsx";

const ICONS: Record<HandleMode, IconName> = {
  select: "select-window",
  move: "move",
  turn: "rotate",
  size: "scale",
  all: "move-3d",
};

/** What the handle on the selection is for, or that there is none; and whose axes it has. */
export function HandleSwitch() {
  const { t } = useI18n();
  const store = handlePrefsOf(useEngineSession());
  const { mode, ownAxes } = useStore(store);
  const names: Record<HandleMode, string> = {
    select: t("Only select"),
    move: t("Move"),
    turn: t("Turn"),
    size: t("Size"),
    all: t("Everything"),
  };
  return (
    <ToolPopover icon={ICONS[mode]} label={t("Handle on the selection: {mode}", { mode: names[mode] })}>
      {(close) => (
        <div className="flex flex-col gap-2">
          <RadioGroup
            value={mode}
            aria-label={t("Handle on the selection")}
            className="flex flex-col gap-1"
            onValueChange={(value: string) => {
              store.setState({ mode: HANDLE_MODES.find((m) => m === value) ?? "all" });
              close();
            }}
          >
            {HANDLE_MODES.map((m, i) => (
              <RadioTile
                key={m}
                value={m}
                aria-label={names[m]}
                aria-keyshortcuts={`Shift+${i + 1}`}
                className="h-(--bc-control-height-lg) w-full justify-start gap-2 px-2 text-ui"
              >
                <Icon name={ICONS[m]} size={18} />
                <span className="flex-1 text-start">{names[m]}</span>
                <kbd className="text-xs text-text-faint pointer-coarse:hidden">{`Shift+${i + 1}`}</kbd>
              </RadioTile>
            ))}
          </RadioGroup>
          <Checkbox checked={ownAxes} onCheckedChange={(v) => store.setState({ ownAxes: v === true })}>
            {t("Along the axes of the object")}
          </Checkbox>
        </div>
      )}
    </ToolPopover>
  );
}
