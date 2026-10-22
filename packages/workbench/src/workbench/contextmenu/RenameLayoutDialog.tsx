import { Field, Input } from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { useEngineSession } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { DialogFrame } from "../dialogs/index.ts";

/** Asks for a layout's new name; OK sends `layout.rename`, and the engine's refusal shows in the dialog. */
export function RenameLayoutDialog({ name, onClose }: { name: string; onClose: () => void }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const [to, setTo] = useState(name);
  const id = useId();
  const trimmed = to.trim();
  return (
    <DialogFrame
      title={t("Rename layout")}
      description={t("Type a new name for the layout {name}.", { name })}
      size="sm"
      showApply={false}
      onClose={onClose}
      unchanged={trimmed === name}
      disabled={trimmed === ""}
      onApply={async () => {
        await session.runCommand("layout.rename", { from: name, to: trimmed });
        await session.refreshTables();
      }}
    >
      <Field label={t("Layout name")} htmlFor={id}>
        <Input
          id={id}
          autoFocus
          value={to}
          onChange={(event) => setTo(event.target.value)}
          onFocus={(event) => event.target.select()}
        />
      </Field>
    </DialogFrame>
  );
}
