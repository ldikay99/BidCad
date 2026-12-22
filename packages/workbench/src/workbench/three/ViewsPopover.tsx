import { Button } from "@bidcad/ui-kit";
import { useEngineSession } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { ToolPopover } from "./ToolPopover.tsx";

/** The standard views, named (the view cube's keyboard-friendly companion). */
export function ViewsPopover() {
  const { t } = useI18n();
  const session = useEngineSession();
  const views: readonly { view: string; label: string }[] = [
    { view: "top", label: t("Top") },
    { view: "bottom", label: t("Bottom") },
    { view: "front", label: t("Front") },
    { view: "back", label: t("Back") },
    { view: "left", label: t("Left") },
    { view: "right", label: t("Right") },
    { view: "southWest", label: t("South-west corner") },
    { view: "southEast", label: t("South-east corner") },
    { view: "northWest", label: t("North-west corner") },
    { view: "northEast", label: t("North-east corner") },
  ];
  return (
    <ToolPopover icon="cube" label={t("Standard views")}>
      {(close) => (
        <div className="grid grid-cols-2 gap-1">
          {views.map(({ view, label }) => (
            <Button
              key={view}
              onClick={() => {
                close();
                void session
                  .executeCommand("view3d.standard", { view })
                  .then(() => session.executeCommand("view3d.fit", {}));
              }}
            >
              {label}
            </Button>
          ))}
        </div>
      )}
    </ToolPopover>
  );
}
