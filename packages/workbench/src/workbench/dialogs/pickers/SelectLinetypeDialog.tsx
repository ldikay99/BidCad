import type { LinetypeInfo } from "@bidcad/engine-client";
import { Button, Radio, RadioGroup } from "@bidcad/ui-kit";
import { useState } from "react";
import type { EngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { useValueText } from "../../palettes/useValueText.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { Loaded } from "../common/Loaded.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import { LoadLinetypesDialog } from "./LoadLinetypesDialog.tsx";

async function loadLinetypes(session: EngineSession): Promise<readonly LinetypeInfo[]> {
  return (await session.call("query.tables")).value.linetypes;
}

export interface SelectLinetypeDialogProps {
  /** The linetype the list starts on. */
  value: string;
  /** ByLayer and ByBlock are offered (a layer's linetype is always a real one). */
  allowByLayer?: boolean;
  allowByBlock?: boolean;
  onSelect: (name: string) => void | Promise<void>;
  onClose: () => void;
}

/** Select Linetype: the linetypes the drawing has, with Load… for the library's. */
export function SelectLinetypeDialog(props: SelectLinetypeDialogProps) {
  const { t } = useI18n();
  const { state, reload } = useEngineLoad(loadLinetypes);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("Select Linetype"),
        description: t("Choose a linetype for the drawing."),
        onClose: props.onClose,
      }}
    >
      {(linetypes) => <LinetypeList {...props} linetypes={linetypes} reload={reload} />}
    </Loaded>
  );
}

function LinetypeList({
  value,
  allowByLayer = false,
  allowByBlock = false,
  onSelect,
  onClose,
  linetypes,
  reload,
}: SelectLinetypeDialogProps & {
  linetypes: readonly LinetypeInfo[];
  reload: () => void;
}) {
  const { t } = useI18n();
  const words = useValueText();
  const [name, setName] = useState(value);
  const [loading, setLoading] = useState(false);
  const shown = linetypes.filter((l) => {
    const key = l.name.toLowerCase();
    if (key === "bylayer") return allowByLayer;
    if (key === "byblock") return allowByBlock;
    return true;
  });
  return (
    <>
      <DialogFrame
        title={t("Select Linetype")}
        description={t("Choose a linetype for the drawing.")}
        bodyClassName="h-[300px] px-5 py-4"
        onClose={onClose}
        showApply={false}
        onApply={async () => {
          await onSelect(name);
        }}
        extraButtons={<Button onClick={() => setLoading(true)}>{t("Load…")}</Button>}
      >
        <RadioGroup
          aria-label={t("Loaded linetypes")}
          value={name}
          onValueChange={setName}
          className="gap-0.5"
        >
          {shown.map((l) => (
            <span key={l.name} className="flex items-baseline gap-3">
              <Radio value={l.name}>{words.engineName(l.name)}</Radio>
              <span className="truncate text-xs text-text-dim">
                {words.linetypeDescription(l.description)}
              </span>
            </span>
          ))}
        </RadioGroup>
      </DialogFrame>
      {loading ? (
        <LoadLinetypesDialog
          onClose={() => setLoading(false)}
          onLoaded={() => {
            reload();
          }}
        />
      ) : null}
    </>
  );
}
