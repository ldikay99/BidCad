import { Checkbox } from "@bidcad/ui-kit";
import { useState } from "react";
import { type EngineSession, useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { asArray, asObject, str } from "../common/json.ts";
import { Loaded } from "../common/Loaded.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";

async function loadLibrary(session: EngineSession): Promise<string[]> {
  // `linetype` with no parameters answers with the loaded linetypes and the names the library offers.
  const answer = asObject(await session.runCommand("linetype", {}));
  const loaded = new Set(asArray(answer.loaded).map((l) => str(asObject(l).name).toLowerCase()));
  return asArray(answer.library)
    .map((name) => str(name))
    .filter((name) => name !== "" && !loaded.has(name.toLowerCase()));
}

/** Load or Reload Linetypes: the library's linetypes that the drawing does not have yet. */
export function LoadLinetypesDialog({ onLoaded, onClose }: { onLoaded: () => void; onClose: () => void }) {
  const { t } = useI18n();
  const { state } = useEngineLoad(loadLibrary);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("Load Linetypes"),
        description: t("Choose the linetypes to load into this drawing."),
        size: "sm",
        onClose,
      }}
    >
      {(names) => <LoadForm names={names} onLoaded={onLoaded} onClose={onClose} />}
    </Loaded>
  );
}

function LoadForm({
  names,
  onLoaded,
  onClose,
}: {
  names: readonly string[];
  onLoaded: () => void;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const session = useEngineSession();
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());
  const toggle = (name: string, on: boolean) => {
    const next = new Set(chosen);
    if (on) next.add(name);
    else next.delete(name);
    setChosen(next);
  };
  return (
    <DialogFrame
      title={t("Load Linetypes")}
      description={t("Choose the linetypes to load into this drawing.")}
      size="sm"
      bodyClassName="h-[300px] px-5 py-4"
      onClose={onClose}
      showApply={false}
      unchanged={chosen.size === 0}
      onApply={async () => {
        // The `linetype` command loads one name at a time (or `*` for all).
        for (const name of names.filter((n) => chosen.has(n)))
          await session.runCommand("linetype", { load: name });
        onLoaded();
      }}
      extraButtons={
        <>
          <button
            type="button"
            className="text-ui text-accent hover:underline"
            onClick={() => setChosen(new Set(names))}
          >
            {t("Select All")}
          </button>
          <button
            type="button"
            className="text-ui text-accent hover:underline"
            onClick={() => setChosen(new Set())}
          >
            {t("Clear All")}
          </button>
        </>
      }
    >
      {names.length === 0 ? (
        <p className="text-text-dim">{t("Every linetype of the library is already loaded.")}</p>
      ) : (
        <ul aria-label={t("Library linetypes")} className="m-0 flex list-none flex-col gap-1 p-0">
          {names.map((name) => (
            <li key={name}>
              <Checkbox checked={chosen.has(name)} onCheckedChange={(c) => toggle(name, c === true)}>
                {name}
              </Checkbox>
            </li>
          ))}
        </ul>
      )}
    </DialogFrame>
  );
}
