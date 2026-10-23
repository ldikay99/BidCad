import { cx } from "@bidcad/ui-kit";
import { type KeyboardEvent, type ReactNode, useId, useState } from "react";
import { useI18n } from "../../../i18n/index.ts";

/** What a field's commit answers: `null` when the engine took the value, else its refusal. */
export type Commit = (value: string) => Promise<string | null>;

const INPUT =
  "h-5 w-full min-w-0 rounded-sm border border-field-border bg-field px-1 text-ui text-text outline-none " +
  "focus:border-focus-ring aria-invalid:border-danger disabled:text-text-faint";

/** A label and its control on one line, with the engine's refusal under it. */
export function FieldRow({
  label,
  htmlFor,
  error,
  children,
}: {
  label: string;
  htmlFor?: string;
  error?: string | null;
  children: ReactNode;
}) {
  return (
    <div className="grid grid-cols-[minmax(72px,38%)_1fr] items-center gap-x-2 gap-y-px py-px">
      <label htmlFor={htmlFor} className="truncate text-ui text-text-dim" title={label}>
        {label}
      </label>
      <div className="min-w-0">{children}</div>
      {error === null || error === undefined ? null : (
        <p role="alert" className="col-start-2 text-xs text-danger">
          {error}
        </p>
      )}
    </div>
  );
}

/** A value that cannot be edited here. */
export function ReadOnlyField({
  label,
  value,
  swatch,
}: {
  label: string;
  value: string;
  /** A colour to show before the value (`#rrggbb`). */
  swatch?: string | null;
}) {
  return (
    <FieldRow label={label}>
      <span className="flex items-center gap-1">
        {swatch === undefined || swatch === null ? null : (
          <span
            role="img"
            aria-label={swatch}
            data-swatch={swatch}
            className="block size-3.5 shrink-0 rounded-sm border border-field-border"
            style={{ backgroundColor: swatch }}
          />
        )}
        <span className="block truncate text-ui text-text" title={value}>
          {value}
        </span>
      </span>
    </FieldRow>
  );
}

/**
 * A typed value, sent to the engine on Enter or when the field loses focus (Esc drops what was typed).
 * A refusal shows under the field and the field goes back to the value it had.
 */
export function ValueField({
  label,
  value,
  onCommit,
  placeholder,
  numeric = false,
}: {
  label: string;
  value: string;
  onCommit: Commit;
  /** Shown while the value is "varies". */
  placeholder?: string;
  numeric?: boolean;
}) {
  const id = useId();
  const [draft, setDraft] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const commit = async () => {
    if (draft === null) return;
    const typed = draft;
    setDraft(null);
    if (typed === value) return;
    setError(await onCommit(typed));
  };
  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    event.stopPropagation();
    if (event.key === "Enter") {
      event.preventDefault();
      void commit();
    } else if (event.key === "Escape") {
      event.preventDefault();
      setDraft(null);
      setError(null);
    }
  };
  return (
    <FieldRow label={label} htmlFor={id} error={error}>
      <input
        id={id}
        value={draft ?? value}
        placeholder={placeholder}
        inputMode={numeric ? "decimal" : undefined}
        spellCheck={false}
        aria-invalid={error === null ? undefined : true}
        onFocus={(event) => event.currentTarget.select()}
        onChange={(event) => {
          setError(null);
          setDraft(event.currentTarget.value);
        }}
        onKeyDown={handleKeyDown}
        onBlur={() => void commit()}
        className={cx(INPUT, numeric ? "text-end tabular-nums" : null)}
      />
    </FieldRow>
  );
}

export interface Option {
  value: string;
  label: string;
}

/** A list of values; picking one sends it to the engine at once. `varies` shows the "varies" entry. */
export function SelectField({
  label,
  value,
  options,
  varies,
  swatch,
  onCommit,
}: {
  label: string;
  /** The current value (one of `options`; if not, it is added so the list shows what is there). */
  value: string | null;
  options: readonly Option[];
  varies: boolean;
  /** A colour to show beside the list (`#rrggbb`, or any CSS colour), when the value is a colour. */
  swatch?: string | null;
  onCommit: Commit;
}) {
  const { t } = useI18n();
  const id = useId();
  const [error, setError] = useState<string | null>(null);
  const known = value === null || options.some((o) => o.value === value);
  return (
    <FieldRow label={label} htmlFor={id} error={error}>
      <div className="flex items-center gap-1">
        {swatch === undefined || swatch === null || varies ? null : (
          <span
            role="img"
            aria-label={swatch}
            data-swatch={swatch}
            className="block size-3.5 shrink-0 rounded-sm border border-field-border"
            style={{ backgroundColor: swatch }}
          />
        )}
        <select
          id={id}
          value={varies ? "" : (value ?? "")}
          aria-invalid={error === null ? undefined : true}
          onChange={(event) => {
            const next = event.currentTarget.value;
            void onCommit(next).then(setError);
          }}
          onKeyDown={(event) => event.stopPropagation()}
          className={INPUT}
        >
          {varies ? (
            <option value="" disabled>
              {t("Varies")}
            </option>
          ) : null}
          {known || value === null ? null : <option value={value}>{value}</option>}
          {options.map((o) => (
            <option key={o.value} value={o.value}>
              {o.label}
            </option>
          ))}
        </select>
      </div>
    </FieldRow>
  );
}

/** A yes/no value sent to the engine when toggled. */
export function CheckField({
  label,
  checked,
  onCommit,
}: {
  label: string;
  checked: boolean;
  onCommit: (value: boolean) => Promise<string | null>;
}) {
  const id = useId();
  const [error, setError] = useState<string | null>(null);
  return (
    <FieldRow label={label} htmlFor={id} error={error}>
      <input
        id={id}
        type="checkbox"
        checked={checked}
        onChange={(event) => void onCommit(event.currentTarget.checked).then(setError)}
        onKeyDown={(event) => event.stopPropagation()}
        className="size-3.5 accent-accent"
      />
    </FieldRow>
  );
}
