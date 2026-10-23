import { IconButton } from "@bidcad/ui-kit";
import { useI18n } from "../i18n/index.ts";
import { useEngineSession, useEngineState } from "./EngineProvider.tsx";
import { dismissNotice, type Notice, type NoticeCode } from "./store.ts";

function useNoticeText(): (code: NoticeCode) => string {
  const { t } = useI18n();
  const texts: Record<NoticeCode, string> = {
    dwgNeedsServer: t("Opening DWG files requires the server, which is available in a later version."),
    unsupportedFile: t("This file type cannot be opened. Open a DXF file."),
    openFailed: t("The drawing could not be opened."),
    saveFailed: t("The drawing could not be saved."),
    saved: t("Drawing saved."),
    hostLoadFailed: t("The drawing could not be loaded from the host application."),
    engineRestarted: t("The drawing engine stopped unexpectedly and was restarted; your work was restored."),
    engineRestartedSkipped: t("The drawing engine was restarted; commands that kept failing were left out."),
    fileWarnings: t("The drawing opened with warnings."),
    recentChooseAgain: t("The browser did not keep access to this file: choose it again to open it."),
    recentDenied: t("BidCad was not allowed to read this file."),
    recentMissing: t("This file is no longer there; it was removed from the recent files."),
  };
  return (code) => texts[code];
}

/** Short messages about files and the engine, newest last; errors are announced assertively. */
export function Notices() {
  const { t } = useI18n();
  const notices = useEngineState((s) => s.notices);
  const session = useEngineSession();
  const text = useNoticeText();
  return (
    <div className="pointer-events-none absolute inset-x-3 top-3 z-(--bc-z-overlay) flex flex-col items-end gap-2">
      <div role="alert" className="flex flex-col items-end gap-2">
        {notices
          .filter((n) => n.tone === "error")
          .map((n) => (
            <NoticeItem
              key={n.id}
              notice={n}
              text={text(n.code)}
              onDismiss={() => dismissNotice(session.store, n.id)}
              closeLabel={t("Dismiss")}
            />
          ))}
      </div>
      <div role="status" className="flex flex-col items-end gap-2">
        {notices
          .filter((n) => n.tone === "info")
          .map((n) => (
            <NoticeItem
              key={n.id}
              notice={n}
              text={text(n.code)}
              onDismiss={() => dismissNotice(session.store, n.id)}
              closeLabel={t("Dismiss")}
            />
          ))}
      </div>
    </div>
  );
}

interface NoticeItemProps {
  notice: Notice;
  text: string;
  closeLabel: string;
  onDismiss: () => void;
}

function NoticeItem({ notice, text, closeLabel, onDismiss }: NoticeItemProps) {
  return (
    <div
      className={
        notice.tone === "error"
          ? "pointer-events-auto flex max-w-[min(480px,100%)] items-start gap-2 rounded-bc border border-danger bg-chrome-alt px-3 py-2 text-text shadow-lg"
          : "pointer-events-auto flex max-w-[min(480px,100%)] items-start gap-2 rounded-bc border border-field-border bg-chrome-alt px-3 py-2 text-text shadow-lg"
      }
    >
      <p className="min-w-0 flex-1">
        {text}
        {notice.detail === undefined ? null : (
          <span className="block break-words text-text-dim">{notice.detail}</span>
        )}
      </p>
      <IconButton
        icon="close"
        label={closeLabel}
        iconSize={12}
        className="size-5 shrink-0"
        onClick={onDismiss}
      />
    </div>
  );
}
