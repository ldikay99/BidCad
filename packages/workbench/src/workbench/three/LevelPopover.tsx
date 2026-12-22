import { Button, Checkbox, cx } from "@bidcad/ui-kit";
import { useState } from "react";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { useEngineLoad } from "../dialogs/common/useEngineLoad.ts";
import { useDialogs } from "../dialogs/DialogsProvider.tsx";
import { view3dRequest } from "./actions.ts";
import { lengthText, units } from "./lengths.ts";
import { type Level, loadLevels } from "./queries.ts";
import { ToolPopover } from "./ToolPopover.tsx";

function Levels({ close }: { close: () => void }) {
  const { t, locale } = useI18n();
  const session = useEngineSession();
  const dialogs = useDialogs();
  const view = useEngineState((s) => s.view3d);
  const { state, reload } = useEngineLoad(loadLevels);
  const [cutAbove, setCutAbove] = useState(false);
  if (state.status !== "ready") {
    return (
      <p role={state.status === "error" ? "alert" : "status"} className="text-ui text-text-dim">
        {state.status === "loading" ? t("Loading…") : state.message}
      </p>
    );
  }
  const perUnit = view?.metresPerUnit ?? 1;
  const cut = (level: Level, on: boolean) => {
    if (view === null) return;
    const height = level.height ?? units(2.7, perUnit);
    void view3dRequest(session, "view3d.section", {
      box: view.sectionBox,
      plane: on
        ? { point: { x: 0, y: 0, z: level.elevation + height * 0.9 }, normal: { x: 0, y: 0, z: 1 } }
        : null,
    });
  };
  const choose = async (level: Level) => {
    await session.executeCommand("level", { name: level.name });
    if (cutAbove) cut(level, true);
    reload();
  };
  const current = state.data.levels.find((l) => l.name === state.data.current);
  return (
    <div className="flex flex-col gap-2">
      <ul aria-label={t("Levels")} className="flex flex-col gap-1">
        {state.data.levels.map((level) => (
          <li key={level.name}>
            <button
              type="button"
              aria-pressed={level.name === state.data.current}
              className={cx(
                "flex w-full cursor-default items-center justify-between gap-2 rounded-bc px-2 py-1 text-start text-ui",
                "hover:bg-control-hover aria-pressed:bg-control-active aria-pressed:text-accent",
              )}
              onClick={() => void choose(level)}
            >
              <span className="min-w-0 truncate">{level.name}</span>
              <span className="shrink-0 text-xs text-text-dim">
                {t("{n} m", { n: lengthText(level.elevation, perUnit, locale) })}
              </span>
            </button>
          </li>
        ))}
      </ul>
      <Checkbox
        checked={cutAbove}
        onCheckedChange={(v) => {
          setCutAbove(v === true);
          if (current !== undefined) cut(current, v === true);
        }}
      >
        {t("Cut away what is above this level")}
      </Checkbox>
      <Button
        onClick={() => {
          close();
          dialogs.open({ kind: "levels" });
        }}
      >
        {t("Manage levels…")}
      </Button>
    </div>
  );
}

export function LevelPopover() {
  const { t } = useI18n();
  const name = useEngineState((s) => s.view3d?.level.name ?? "");
  return (
    <ToolPopover icon="levels" label={t("Level")} {...(name === "" ? {} : { text: name })}>
      {(close) => <Levels close={close} />}
    </ToolPopover>
  );
}
