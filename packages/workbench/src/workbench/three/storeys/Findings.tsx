import { Button, cx, Icon, INPUT_CLASSES } from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { useI18n } from "../../../i18n/index.ts";
import type { Check, Finding } from "./data.ts";
import type { Words } from "./words.ts";

export interface FindingDoes {
  show: (f: Finding) => void;
  correct: (f: Finding) => void;
  dismiss: (f: Finding, reason: string) => Promise<boolean>;
  restore: (finding: string) => void;
}

/** The engine takes a reason of at least this many characters. */
const REASON = 3;
const MOST = 1000;

/** The field where the reason to dismiss a finding is written. */
function Dismiss({
  busy,
  onDismiss,
  onCancel,
}: {
  busy: boolean;
  onDismiss: (reason: string) => void;
  onCancel: () => void;
}) {
  const { t } = useI18n();
  const id = useId();
  const [reason, setReason] = useState("");
  const ready = reason.trim().length >= REASON;
  return (
    <form
      className="flex flex-col gap-1"
      onSubmit={(e) => {
        e.preventDefault();
        if (ready && !busy) onDismiss(reason.trim());
      }}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.preventDefault();
          onCancel();
        }
      }}
    >
      <label htmlFor={id} className="text-xs text-text-dim">
        {t("Why is this not a problem? (at least 3 characters)")}
      </label>
      <textarea
        id={id}
        // The person asked to write a reason: the field is where they go on.
        // biome-ignore lint/a11y/noAutofocus: opened by their own action.
        autoFocus
        rows={2}
        maxLength={MOST}
        className={cx(INPUT_CLASSES, "h-auto py-1")}
        value={reason}
        onChange={(e) => setReason(e.target.value)}
      />
      <div className="flex justify-end gap-1">
        <Button type="submit" variant="primary" disabled={!ready || busy}>
          {t("Dismiss finding")}
        </Button>
        <Button onClick={onCancel}>{t("Cancel")}</Button>
      </div>
    </form>
  );
}

function Item({
  finding,
  words,
  busy,
  does,
}: {
  finding: Finding;
  words: Words;
  busy: boolean;
  does: FindingDoes;
}) {
  const { t } = useI18n();
  const [dismissing, setDismissing] = useState(false);
  const { message, suggestion } = words.finding(finding);
  const error = finding.severity === "error";
  return (
    <li
      data-finding={finding.code}
      className={cx(
        "flex flex-col gap-1 rounded-bc border border-s-4 border-panel-border p-2",
        error ? "border-s-danger" : "border-s-warn",
      )}
    >
      <p className={cx("flex items-center gap-1 text-xs font-semibold", error ? "text-danger" : "text-warn")}>
        <Icon name="problems" size={16} />
        {error ? t("Error") : t("Warning")}
      </p>
      <p className="break-words">{message}</p>
      <p className="text-xs break-words text-text-dim">{suggestion}</p>
      {dismissing ? (
        <Dismiss
          busy={busy}
          onCancel={() => setDismissing(false)}
          onDismiss={(reason) => void does.dismiss(finding, reason).then((done) => setDismissing(!done))}
        />
      ) : (
        <div className="flex flex-wrap justify-end gap-1">
          <Button onClick={() => does.show(finding)}>{t("Show")}</Button>
          {finding.command === null ? null : (
            <Button variant="primary" disabled={busy} onClick={() => does.correct(finding)}>
              {t("Correct")}
            </Button>
          )}
          <Button disabled={busy} onClick={() => setDismissing(true)}>
            {t("Dismiss…")}
          </Button>
        </div>
      )}
    </li>
  );
}

/** What is wrong with the building, the errors first, and what was dismissed with its reason. */
export function Findings({
  check,
  words,
  busy,
  does,
}: {
  check: Check;
  words: Words;
  busy: boolean;
  does: FindingDoes;
}) {
  const { t, tp } = useI18n();
  const sorted = [...check.findings].sort(
    (a, b) => Number(a.severity === "warning") - Number(b.severity === "warning"),
  );
  const warnings = check.findings.filter((f) => f.severity === "warning").length;
  return (
    <div className="flex flex-col gap-2">
      <p role="status" className="font-semibold">
        {check.findings.length === 0 && check.more === 0
          ? t("Nothing wrong was found.")
          : [tp("{n} error|{n} errors", check.errors), tp("{n} warning|{n} warnings", warnings)].join(", ")}
      </p>
      <ul className="flex flex-col gap-2">
        {sorted.map((f) => (
          <Item key={f.id} finding={f} words={words} busy={busy} does={does} />
        ))}
      </ul>
      {check.more > 0 ? (
        <p className="text-xs text-text-dim">
          {tp("{n} more finding is not listed.|{n} more findings are not listed.", check.more)}
        </p>
      ) : null}
      {check.dismissed.length === 0 ? null : (
        <details>
          <summary className="cursor-default font-semibold text-text-dim">
            {t("Dismissed ({count})", { count: check.dismissed.length })}
          </summary>
          <ul className="mt-1 flex flex-col gap-2">
            {check.dismissed.map((f) => (
              <li key={f.id} className="rounded-bc border border-panel-border p-2 text-xs">
                <p className="break-words">{words.finding(f).message}</p>
                <p className="break-words text-text-dim">{t("Reason: {reason}", { reason: f.reason })}</p>
                <div className="flex justify-end">
                  <Button disabled={busy} onClick={() => does.restore(f.id)}>
                    {t("Restore")}
                  </Button>
                </div>
              </li>
            ))}
          </ul>
        </details>
      )}
    </div>
  );
}
