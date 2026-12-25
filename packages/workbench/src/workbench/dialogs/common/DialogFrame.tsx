import { Button, Dialog, DialogFooter, type DialogSize } from "@bidcad/ui-kit";
import { type FormEvent, type ReactNode, useId, useState } from "react";
import { wasStopped } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { LoadingLine } from "../../canvas/LoadingOverlay.tsx";
import { errorText } from "./errors.ts";

export interface DialogFrameProps {
  /** Dialog title (already translated). */
  title: string;
  /** One sentence for assistive technology (already translated). */
  description: string;
  size?: DialogSize;
  bodyClassName?: string;
  /** Closes the dialog (Cancel, Esc, and OK once the changes are applied). */
  onClose: () => void;
  /**
   * Sends the changes to the engine, as commands. It rejects with the engine's refusal, which the frame
   * shows above the buttons; the dialog stays open so the values can be corrected.
   */
  onApply: () => Promise<void>;
  /** Nothing to apply: OK only closes. */
  unchanged?: boolean;
  /** Show the Apply button (default). Dialogs that apply on their own turn it off. */
  showApply?: boolean;
  /** The dialog's actions run at once (each is its own command): the only button is Close. */
  closeOnly?: boolean;
  /** The values cannot be applied yet (a field is invalid, the engine has not answered). */
  disabled?: boolean;
  /** Extra buttons on the left of the footer (for example "Reset"). */
  extraButtons?: ReactNode;
  /** The text of OK when it says more than that. */
  okLabel?: string;
  /** Something to know before applying, above the buttons. */
  notice?: ReactNode;
  children: ReactNode;
}

/**
 * The shell every settings dialog shares: OK applies and closes, Apply applies and stays, Cancel and Esc
 * close without applying; Enter in a field is OK. The engine's refusal shows inline.
 */
export function DialogFrame({
  title,
  description,
  size = "md",
  bodyClassName,
  onClose,
  onApply,
  unchanged = false,
  showApply = true,
  closeOnly = false,
  disabled = false,
  extraButtons,
  okLabel,
  notice,
  children,
}: DialogFrameProps) {
  const { t } = useI18n();
  const formId = useId();
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const run = async (closeAfter: boolean) => {
    if (busy) return;
    setBusy(true);
    try {
      if (!unchanged) await onApply();
      setError(null);
      if (closeAfter) onClose();
    } catch (e) {
      setError(wasStopped(e) ? null : errorText(e));
    } finally {
      setBusy(false);
    }
  };

  const handleSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    // A dialog opened from another one sits inside its React tree: its submit is its own.
    event.stopPropagation();
    void run(true);
  };

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={title}
      description={description}
      size={size}
      {...(bodyClassName === undefined ? {} : { bodyClassName })}
      footer={
        <>
          {busy ? <LoadingLine /> : null}
          {error === null ? null : (
            <p role="alert" className="border-t border-panel-border px-5 py-2 text-ui text-danger">
              {error}
            </p>
          )}
          {notice}
          <DialogFooter>
            {extraButtons === undefined ? null : <div className="me-auto flex gap-2">{extraButtons}</div>}
            {closeOnly ? (
              <Button type="submit" form={formId} variant="primary">
                {t("Close")}
              </Button>
            ) : (
              <>
                <Button type="submit" form={formId} variant="primary" disabled={disabled || busy}>
                  {okLabel ?? t("OK")}
                </Button>
                <Button onClick={onClose}>{t("Cancel")}</Button>
                {showApply ? (
                  <Button disabled={disabled || busy || unchanged} onClick={() => void run(false)}>
                    {t("Apply")}
                  </Button>
                ) : null}
              </>
            )}
          </DialogFooter>
        </>
      }
    >
      <form id={formId} onSubmit={handleSubmit} className="flex h-full min-h-0 flex-col gap-3">
        {children}
      </form>
    </Dialog>
  );
}
