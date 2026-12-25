import type { View3dMode } from "@bidcad/protocol";
import { cx, Icon, type IconName, RadioGroup, RadioTile } from "@bidcad/ui-kit";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { MODES } from "./modes.ts";

const ICONS: Record<View3dMode, IconName> = {
  wireframe: "mode-wireframe",
  solid: "mode-solid",
  materials: "mode-materials",
  rendered: "mode-rendered",
};

/**
 * How much the computer works for the 3D view (the `view3d.mode` command): from lines only to a traced
 * picture. One tab stop, arrow keys between the four.
 */
export function ModeSwitch() {
  const { t } = useI18n();
  const session = useEngineSession();
  const mode = useEngineState((s) => s.view3d?.mode ?? "materials");
  const names: Record<View3dMode, [name: string, about: string]> = {
    wireframe: [t("Wireframe"), t("Lines only: the lightest for the computer")],
    solid: [t("Solid"), t("Plain volumes in a neutral light")],
    materials: [t("Materials"), t("Materials, sun and sky")],
    rendered: [t("Rendered"), t("A realistic picture that gets better while the view rests")],
  };
  return (
    <RadioGroup
      value={mode}
      aria-label={t("3D view mode")}
      orientation="horizontal"
      className="flex flex-row gap-0 overflow-hidden rounded-bc border border-field-border"
      onValueChange={(next: string) => void session.executeCommand("view3d.mode", { mode: next })}
    >
      {MODES.map((m) => (
        <RadioTile
          key={m}
          value={m}
          aria-label={names[m][0]}
          title={`${names[m][0]}: ${names[m][1]}`}
          className={cx(
            "h-(--bc-control-height-lg) w-auto min-w-(--bc-control-height-lg) gap-1.5 rounded-none border-0 px-1 @[52rem]:px-2",
            "bg-transparent not-first:border-s not-first:border-field-border data-[state=checked]:text-accent",
          )}
        >
          <Icon name={ICONS[m]} size={20} />
          <span
            aria-hidden="true"
            className={cx(
              "text-xs font-semibold",
              m === mode ? "hidden @[52rem]:inline" : "hidden @[69rem]:inline",
              // Fingers get no name under the pointer, and their buttons take two rows anyway.
              "pointer-coarse:@[52rem]:inline",
            )}
          >
            {names[m][0]}
          </span>
        </RadioTile>
      ))}
    </RadioGroup>
  );
}
