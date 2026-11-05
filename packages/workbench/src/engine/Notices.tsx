import { IconButton } from "@bidcad/ui-kit";
import { useState } from "react";
import { useI18n } from "../i18n/index.ts";
import { useEngineSession, useEngineState } from "./EngineProvider.tsx";
import type { OpenFailure } from "./fileErrors.ts";
import { dismissNotice, type Notice, type NoticeCode } from "./store.ts";

/** What a person reads when a file cannot be opened: the reason, then what they can do about it. */
function useOpenFailureText(): (reason: OpenFailure) => { because: string; todo: string } {
  const { t } = useI18n();
  const texts: Record<OpenFailure, { because: string; todo: string }> = {
    empty: {
      because: t("This file could not be opened because it is empty."),
      todo: t("Open the original file again, or restore it from a backup."),
    },
    notDrawing: {
      because: t("This file could not be opened because it does not look like a DXF drawing."),
      todo: t("Check that it was saved as DXF from a drawing program, then open it again."),
    },
    truncated: {
      because: t("This file could not be opened because it ends too early; it may have been cut short."),
      todo: t("Copy it again from where it came from, or open a backup."),
    },
    tooBig: {
      because: t("This file could not be opened because it is larger than BidCad can read."),
      todo: t("Save a smaller drawing, or split it into several files."),
    },
    unreadable: {
      because: t("This file could not be opened because it is damaged or uses something BidCad cannot read."),
      todo: t("Open it in the program that made it and save it again as DXF."),
    },
  };
  return (reason) => texts[reason];
}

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
  const failure = useOpenFailureText();
  return (
    <div className="pointer-events-none absolute inset-x-3 top-3 z-(--bc-z-overlay) flex flex-col items-end gap-2">
      <div role="alert" className="flex flex-col items-end gap-2">
        {notices
          .filter((n) => n.tone === "error")
          .map((n) => (
            <NoticeItem
              key={n.id}
              notice={n}
              text={n.reason === undefined ? text(n.code) : failure(n.reason).because}
              hint={n.reason === undefined ? undefined : failure(n.reason).todo}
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
  /** What the person can do about it. */
  hint?: string | undefined;
  closeLabel: string;
  onDismiss: () => void;
}

function NoticeItem({ notice, text, hint, closeLabel, onDismiss }: NoticeItemProps) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  return (
    <div
      className={
        notice.tone === "error"
          ? "pointer-events-auto flex max-w-[min(480px,100%)] items-start gap-2 rounded-bc border border-danger bg-chrome-alt px-3 py-2 text-text shadow-lg"
          : "pointer-events-auto flex max-w-[min(480px,100%)] items-start gap-2 rounded-bc border border-field-border bg-chrome-alt px-3 py-2 text-text shadow-lg"
      }
    >
      <div className="min-w-0 flex-1">
        <p>
          {text}
          {hint === undefined ? null : <span className="block text-text-dim">{hint}</span>}
          {notice.detail === undefined ? null : (
            <span className="block break-words text-text-dim">{notice.detail}</span>
          )}
        </p>
        {notice.technical === undefined || notice.technical === "" ? null : (
          <>
            <button
              type="button"
              aria-expanded={open}
              onClick={() => setOpen((v) => !v)}
              className="mt-1 cursor-default text-xs text-text-dim underline hover:text-text focus-visible:outline-2 focus-visible:outline-focus-ring"
            >
              {t("Details")}
            </button>
            {/* The engine's own words appear only when asked for. */}
            {open ? (
              <p className="mt-1 max-h-24 overflow-auto font-mono text-xs break-words text-text-dim">
                {notice.technical}
              </p>
            ) : null}
          </>
        )}
      </div>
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
