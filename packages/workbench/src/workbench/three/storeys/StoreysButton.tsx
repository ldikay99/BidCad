import { useEngineState } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { ToolButton } from "../ToolPopover.tsx";
import { hasModel, useBuildingCheck } from "./building.ts";

/** The button of the storeys in the 3D view's tools, with how many things are wrong with the building. */
export function StoreysButton({ open, onClick }: { open: boolean; onClick: () => void }) {
  const { t } = useI18n();
  const model = useEngineState(hasModel);
  const { check } = useBuildingCheck(model, false);
  const count = check === null ? 0 : check.findings.length + check.more;
  return (
    <ToolButton
      icon="floor-slab"
      label={count === 0 ? t("Storeys and checks") : t("Storeys and checks, {count} to look at", { count })}
      aria-pressed={open}
      badge={count === 0 ? undefined : count}
      badgeDanger={(check?.errors ?? 0) > 0}
      onClick={onClick}
    />
  );
}
