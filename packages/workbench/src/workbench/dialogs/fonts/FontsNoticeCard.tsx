import { Button, IconButton } from "@bidcad/ui-kit";
import { useEffect } from "react";
import { useI18n } from "../../../i18n/index.ts";
import type { FontsNotice } from "./FontsWatcher.tsx";
import { useRefusalText } from "./words.ts";

/** How long a "fonts added" message stays (the missing-fonts notice stays until dismissed). */
const ADDED_NOTICE_MS = 8000;

/**
 * The fonts message: the fonts a drawing names that nothing can draw (with a way to the Fonts manager),
 * or the fonts just added from a drop.
 */
export function FontsNoticeCard({
  notice,
  onOpenManager,
  onDismiss,
}: {
  notice: FontsNotice;
  onOpenManager: () => void;
  onDismiss: () => void;
}) {
  const { t } = useI18n();
  const refusal = useRefusalText();
  useEffect(() => {
    if (notice.kind !== "added" || notice.refused.length > 0) return;
    const timer = setTimeout(onDismiss, ADDED_NOTICE_MS);
    return () => clearTimeout(timer);
  }, [notice, onDismiss]);

  const names = notice.names.join(", ");
  return (
    <div className="pointer-events-none absolute inset-x-3 top-14 z-(--bc-z-overlay) flex justify-end">
      <section
        role="status"
        aria-label={t("Fonts")}
        data-testid="fonts-notice"
        className="pointer-events-auto flex w-full max-w-[min(480px,100%)] items-start gap-2 rounded-bc border border-field-border bg-chrome-alt px-3 py-2 text-text shadow-lg"
      >
        <div className="flex min-w-0 flex-1 flex-col gap-2">
          {notice.kind === "missing" ? (
            <>
              <p className="m-0">
                {notice.names.length === 1
                  ? t(
                      "This drawing uses a font that is not available: {names}. Its text is drawn with a substitute.",
                      {
                        names,
                      },
                    )
                  : t(
                      "This drawing uses fonts that are not available: {names}. Their text is drawn with substitutes.",
                      {
                        names,
                      },
                    )}
              </p>
              <div className="flex flex-wrap gap-2">
                <Button onClick={onOpenManager}>{t("Fonts...")}</Button>
              </div>
            </>
          ) : (
            <>
              {notice.names.length > 0 ? (
                <p className="m-0">{t("Fonts added: {names}.", { names })}</p>
              ) : null}
              {notice.refused.map((r) => (
                <p key={r.file} className="m-0 text-danger">
                  {refusal(r)}
                </p>
              ))}
            </>
          )}
        </div>
        <IconButton icon="close" label={t("Dismiss")} onClick={onDismiss} />
      </section>
    </div>
  );
}
