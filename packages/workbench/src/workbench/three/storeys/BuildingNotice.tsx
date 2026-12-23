import { Button } from "@bidcad/ui-kit";
import type { ReactNode } from "react";
import { useEngineSession, useEngineState } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { buildingOf, hasModel, useBuildingCheck } from "./building.ts";

export interface BuildingNotice {
  /** The building is still being looked at: the file is not made before it is known. */
  waiting: boolean;
  /** Errors are open: the button that makes the file says "anyway". */
  open: boolean;
  notice: ReactNode;
}

/**
 * What a dialog that makes a file from the drawing says while the building has errors. It is said to the
 * person only: nothing about it is written into the file, and commands asked for by programs never open a
 * dialog.
 */
export function useBuildingNotice(onClose: () => void): BuildingNotice {
  const { t, tp } = useI18n();
  const session = useEngineSession();
  const model = useEngineState(hasModel);
  const { check, stale, error } = useBuildingCheck(model);
  const errors = check?.errors ?? 0;
  const waiting = model && (check === null || stale) && error === null;
  const see = () => {
    buildingOf(session).setState({ tab: "checks" });
    session.three.setState({ panel: "storeys" });
    onClose();
  };
  let notice: ReactNode = null;
  if (waiting) {
    notice = (
      <p role="status" className="border-t border-panel-border px-5 py-2 text-ui text-text-dim">
        {t("Checking the building…")}
      </p>
    );
  } else if (errors > 0) {
    notice = (
      <div
        role="status"
        className="flex flex-wrap items-center justify-between gap-2 border-t border-warn/60 px-5 py-2 text-ui"
      >
        <p className="min-w-0 text-warn">
          {tp("The building has {n} open error.|The building has {n} open errors.", errors)}
        </p>
        <Button onClick={see}>{t("See them")}</Button>
      </div>
    );
  } else if (model && check === null && error !== null) {
    notice = (
      <p role="status" className="border-t border-panel-border px-5 py-2 text-ui break-words text-warn">
        {t("The building could not be checked: {reason}", { reason: error })}
      </p>
    );
  }
  return { waiting, open: errors > 0, notice };
}
