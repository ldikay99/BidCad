import type { DxfVersion } from "@bidcad/engine-client";
import { Button, Dialog, DialogFooter } from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { useI18n } from "../i18n/index.ts";
import { useEngineSession, useEngineState, useFileActions } from "./EngineProvider.tsx";
import { DXF_VERSIONS, dxfFileName } from "./files.ts";

const DRAWING_VERSION = "drawing";

/** File > Save As: the file name and the DXF version. */
export function SaveAsDialog() {
  const dialog = useEngineState((s) => (s.dialog?.kind === "saveAs" ? s.dialog : null));
  const doc = useEngineState((s) =>
    dialog === null ? null : (s.docs.find((d) => d.index === dialog.index) ?? null),
  );
  const session = useEngineSession();
  if (dialog === null || doc === null) return null;
  // Keyed by the document so the form starts from its title every time it opens.
  return (
    <SaveAsForm
      key={doc.uid}
      index={dialog.index}
      closeAfter={dialog.closeAfter}
      initialName={dxfFileName(doc.title)}
      onClose={() => session.store.setState({ dialog: null })}
    />
  );
}

interface SaveAsFormProps {
  index: number;
  closeAfter: boolean;
  initialName: string;
  onClose: () => void;
}

function SaveAsForm({ index, closeAfter, initialName, onClose }: SaveAsFormProps) {
  const { t } = useI18n();
  const files = useFileActions();
  const [name, setName] = useState(initialName);
  const [version, setVersion] = useState<DxfVersion | typeof DRAWING_VERSION>(DRAWING_VERSION);
  const [busy, setBusy] = useState(false);
  const formId = useId();

  const handleSave = async () => {
    if (name.trim() === "") return;
    setBusy(true);
    const ok = await files.saveAs(
      index,
      name.trim(),
      version === DRAWING_VERSION ? null : version,
      closeAfter,
    );
    setBusy(false);
    if (ok) onClose();
  };

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={t("Save Drawing As")}
      description={t("Save the drawing as a DXF file.")}
      size="sm"
      footer={
        <DialogFooter>
          <Button onClick={onClose}>{t("Cancel")}</Button>
          <Button variant="primary" type="submit" form={formId} disabled={busy || name.trim() === ""}>
            {t("Save")}
          </Button>
        </DialogFooter>
      }
    >
      <form
        id={formId}
        className="flex flex-col gap-3"
        onSubmit={(event) => {
          event.preventDefault();
          void handleSave();
        }}
      >
        <label className="flex flex-col gap-1">
          <span className="text-text-dim">{t("File name")}</span>
          <input
            className="h-6 rounded-bc border border-field-border bg-field px-2 text-text"
            value={name}
            onChange={(event) => setName(event.currentTarget.value)}
          />
        </label>
        <label className="flex flex-col gap-1">
          <span className="text-text-dim">{t("DXF version")}</span>
          <select
            className="h-6 rounded-bc border border-field-border bg-field px-1 text-text"
            value={version}
            onChange={(event) => {
              const value = event.currentTarget.value;
              setVersion(
                value === DRAWING_VERSION
                  ? DRAWING_VERSION
                  : (DXF_VERSIONS.find((v) => v === value) ?? DRAWING_VERSION),
              );
            }}
          >
            <option value={DRAWING_VERSION}>{t("Same as the drawing")}</option>
            {DXF_VERSIONS.map((v) => (
              <option key={v} value={v}>
                {v}
              </option>
            ))}
          </select>
        </label>
      </form>
    </Dialog>
  );
}
