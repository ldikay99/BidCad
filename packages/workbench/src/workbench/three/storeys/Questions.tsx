import type { JsonValue } from "@bidcad/engine-client";
import { Button, cx, Input } from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { useI18n } from "../../../i18n/index.ts";
import type { Question } from "./data.ts";
import type { Lengths } from "./lengths.ts";
import type { Words } from "./words.ts";

/** A height or a number of storeys the person knows better than the options. */
function Other({
  question,
  len,
  busy,
  onAnswer,
}: {
  question: Question;
  len: Lengths;
  busy: boolean;
  onAnswer: (value: JsonValue) => void;
}) {
  const { t } = useI18n();
  const id = useId();
  const [text, setText] = useState("");
  const count = question.about === "repeat";
  const value = count ? (/^\s*\d+\s*$/.test(text) ? Number(text) : null) : len.param(text);
  return (
    <form
      className="flex items-center gap-1"
      onSubmit={(e) => {
        e.preventDefault();
        if (value !== null && !busy) onAnswer(value);
      }}
    >
      <label htmlFor={id} className="shrink-0 text-xs text-text-dim">
        {count ? t("Another number") : t("Another height ({unit})", { unit: len.unit })}
      </label>
      <Input
        id={id}
        className="min-w-0 flex-1"
        inputMode={count ? "numeric" : "decimal"}
        value={text}
        onChange={(e) => setText(e.target.value)}
      />
      <Button type="submit" disabled={busy || value === null}>
        {t("Use it")}
      </Button>
    </form>
  );
}

/**
 * What the engine does not know from the plan: each question with its options, the proposed one marked,
 * and one button that takes all proposals. Nothing is built while one is open.
 */
export function Questions({
  questions,
  words,
  len,
  busy,
  onAnswer,
  onAcceptAll,
  onShow,
}: {
  questions: readonly Question[];
  words: Words;
  len: Lengths;
  busy: boolean;
  onAnswer: (id: string, value: JsonValue) => void;
  onAcceptAll: () => void;
  /** Shows the area of the plan a question is about. */
  onShow: (question: Question) => void;
}) {
  const { t, tp } = useI18n();
  const title = useId();
  if (questions.length === 0) return null;
  return (
    <section aria-labelledby={title} className="flex flex-col gap-2">
      <h3 id={title} className="font-semibold text-warn">
        {tp("{n} question before building|{n} questions before building", questions.length)}
      </h3>
      <p className="text-xs text-text-dim">
        {t("The plan does not say everything. Nothing is built until these are answered.")}
      </p>
      <Button variant="primary" className="self-start" disabled={busy} onClick={onAcceptAll}>
        {t("Accept the proposals")}
      </Button>
      <ul className="flex flex-col gap-2">
        {questions.map((q) => {
          const reasons = words.reasons(q.reasons, q.why);
          return (
            <li key={q.id} data-question={q.id} className="rounded-bc border border-warn/60 p-2">
              <fieldset className="m-0 flex min-w-0 flex-col gap-1 border-0 p-0">
                <legend className="p-0 font-semibold break-words">{words.question(q)}</legend>
                {reasons.length === 0 ? null : (
                  <ul className="text-xs text-text-dim">
                    {reasons.map((r) => (
                      <li key={r}>{r}</li>
                    ))}
                  </ul>
                )}
                <div className="flex flex-col gap-1">
                  {q.options.map((o, i) => (
                    <button
                      // biome-ignore lint/suspicious/noArrayIndexKey: an answer names the option by its place.
                      key={i}
                      type="button"
                      disabled={busy}
                      className={cx(
                        "flex cursor-default items-center justify-between gap-2 rounded-bc border px-2 py-1 text-start outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus-ring hover:bg-control-hover disabled:opacity-50",
                        o.proposed ? "border-accent" : "border-field-border",
                      )}
                      onClick={() => onAnswer(q.id, { option: i })}
                    >
                      <span className="min-w-0 break-words">{words.option(o)}</span>
                      {o.proposed ? (
                        <span className="shrink-0 text-xs font-semibold text-accent">{t("Proposed")}</span>
                      ) : null}
                    </button>
                  ))}
                </div>
                {q.about === "height" || q.about === "repeat" ? (
                  <Other question={q} len={len} busy={busy} onAnswer={(v) => onAnswer(q.id, v)} />
                ) : null}
                {q.area === null ? null : (
                  <Button variant="ghost" className="self-start" onClick={() => onShow(q)}>
                    {t("Show its plan")}
                  </Button>
                )}
              </fieldset>
            </li>
          );
        })}
      </ul>
    </section>
  );
}
