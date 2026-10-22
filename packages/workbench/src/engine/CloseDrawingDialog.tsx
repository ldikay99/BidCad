import { Button, Dialog, DialogFooter } from "@bidcad/ui-kit";
import { useI18n } from "../i18n/index.ts";
import { useEngineSession, useEngineState, useFileActions } from "./EngineProvider.tsx";

/** Closing a drawing with unsaved changes: Save, Don't Save or Cancel. */
export function CloseDrawingDialog() {
  const { t } = useI18n();
  const session = useEngineSession();
  const files = useFileActions();
  const dialog = useEngineState((s) => (s.dialog?.kind === "close" ? s.dialog : null));
  const title = useEngineState((s) =>
    dialog === null ? null : (s.docs.find((d) => d.index === dialog.index)?.title ?? null),
  );
  if (dialog === null || title === null) return null;
  const dismiss = () => session.store.setState({ dialog: null });
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) dismiss();
      }}
      title={t("Save changes?")}
      description={t("{name} has unsaved changes.", { name: title })}
      size="sm"
      footer={
        <DialogFooter>
          <Button onClick={dismiss}>{t("Cancel")}</Button>
          <Button
            onClick={() => {
              dismiss();
              void files.close(dialog.index);
            }}
          >
            {t("Don't Save")}
          </Button>
          <Button
            variant="primary"
            onClick={() => {
              dismiss();
              void files.saveAndClose(dialog.index);
            }}
          >
            {t("Save")}
          </Button>
        </DialogFooter>
      }
    />
  );
}
