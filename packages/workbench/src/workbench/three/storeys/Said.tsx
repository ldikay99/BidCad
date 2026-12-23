import { useState } from "react";
import { useI18n } from "../../../i18n/index.ts";
import type { Stated } from "./data.ts";
import type { Words } from "./words.ts";

/** A small text button under a value. */
export const LINK =
  "rounded-sm px-0.5 text-text-dim underline underline-offset-2 outline-none focus-visible:outline-2 focus-visible:outline-focus-ring hover:text-text disabled:opacity-50 cursor-default";

/** Who says a value and, on demand, why; a value somebody set can be read from the plan again. */
export function Said({
  stated,
  words,
  busy,
  onReset,
}: {
  stated: Stated | undefined;
  words: Words;
  busy: boolean;
  onReset?: () => void;
}) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  if (stated === undefined) return null;
  const reasons = words.reasons(stated.reasons, stated.why);
  const who =
    stated.by === "decided"
      ? t("You decided it")
      : stated.by === "accepted"
        ? t("Accepted as proposed")
        : stated.sure >= 0.995
          ? t("Read from the plan")
          : t("Read from the plan, {percent} % sure", { percent: Math.round(stated.sure * 100) });
  return (
    <div className="text-xs text-text-dim">
      <span className={stated.by === "plan" && stated.sure < 0.7 ? "text-warn" : undefined}>{who}</span>
      {reasons.length === 0 ? null : (
        <button type="button" className={`${LINK} ms-2`} aria-expanded={open} onClick={() => setOpen(!open)}>
          {t("Why?")}
        </button>
      )}
      {stated.by === "plan" || onReset === undefined ? null : (
        <button type="button" className={`${LINK} ms-2`} disabled={busy} onClick={onReset}>
          {t("Read it from the plan again")}
        </button>
      )}
      {open ? (
        <ul className="mt-0.5 list-disc ps-4">
          {reasons.map((r) => (
            <li key={r}>{r}</li>
          ))}
        </ul>
      ) : null}
    </div>
  );
}
