import { Icon, IconButton, type IconName, Popover } from "@bidcad/ui-kit";
import { useState } from "react";
import { useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";

/**
 * The quick actions that are done by pointing: they start the engine's own layer commands, which ask for
 * objects in the drawing. `onPick` lets a sheet over the drawing get out of the way.
 */
export function PickMenu({ onPick, className }: { onPick?: (() => void) | undefined; className?: string }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const [open, setOpen] = useState(false);
  const start = (id: "layoff" | "layiso") => {
    setOpen(false);
    void session.shortcutCommand(id, true);
    onPick?.();
  };
  const item = (id: "layoff" | "layiso", icon: IconName, label: string) => (
    <button
      type="button"
      className="flex w-full items-center gap-2 rounded-sm px-2 py-1 text-start hover:bg-control-hover pointer-coarse:py-2"
      onClick={() => start(id)}
    >
      <Icon name={icon} size={16} />
      {label}
    </button>
  );
  return (
    <Popover
      title={t("Pick in the drawing")}
      description={t("Choose layers by pointing at objects.")}
      closeLabel={t("Close")}
      side="bottom"
      align="start"
      open={open}
      onOpenChange={setOpen}
      className="max-w-[calc(100vw-16px)] p-1"
      trigger={
        <IconButton
          icon="select"
          label={t("Pick in the drawing")}
          {...(className === undefined ? {} : { className })}
        />
      }
    >
      <div className="flex flex-col text-ui text-text">
        {item("layoff", "layer-off", t("Hide the layer of an object"))}
        {item("layiso", "isolate", t("Only the layer of an object"))}
      </div>
    </Popover>
  );
}
