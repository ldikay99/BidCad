import type { ColorInfo } from "@bidcad/engine-client";
import { Checkbox, cx, Select, type SelectOption, Tooltip } from "@bidcad/ui-kit";
import { type KeyboardEvent, type ReactNode, useId, useState } from "react";
import { useI18n } from "../../../i18n/index.ts";
import { EngineColorSwatch } from "../../dialogs/pickers/EngineColorSwatch.tsx";
import { useValueText } from "../useValueText.ts";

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
      <Tooltip content={label} onlyWhenTruncated>
        <label htmlFor={htmlFor} className="truncate text-ui text-text-dim">
          {label}
        </label>
      </Tooltip>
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
export function ReadOnlyField({ label, value }: { label: string; value: string }) {
  return (
    <FieldRow label={label}>
      <Tooltip content={value} onlyWhenTruncated>
        <span className="block truncate text-ui text-text">{value}</span>
      </Tooltip>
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

/** The value of the disabled "Varies" entry (a real value is never this). */
const VARIES = "\u0000varies";

/** A list of values; picking one sends it to the engine at once. `varies` shows the "varies" entry. */
export function SelectField({
  label,
  value,
  options,
  varies,
  onCommit,
}: {
  label: string;
  /** The current value (one of `options`; if not, it is added so the list shows what is there). */
  value: string | null;
  options: readonly Option[];
  varies: boolean;
  onCommit: Commit;
}) {
  const { t } = useI18n();
  const id = useId();
  const [error, setError] = useState<string | null>(null);
  const known = value === null || options.some((o) => o.value === value);
  const items: SelectOption[] = [
    ...(varies ? [{ value: VARIES, label: t("Varies"), disabled: true }] : []),
    ...(known || value === null ? [] : [{ value, label: value }]),
    ...options,
  ];
  return (
    <FieldRow label={label} htmlFor={id} error={error}>
      <Select
        id={id}
        value={varies ? VARIES : (value ?? "")}
        options={items}
        onValueChange={(next) => {
          if (next === VARIES) return;
          void onCommit(next).then(setError);
        }}
        className="h-5 w-full"
      />
    </FieldRow>
  );
}

/**
 * A colour: a swatch that opens the colour picker, and its name. Choosing a colour sends it to the engine
 * once; the engine's refusal shows under the field. `color` is `null` while the selection varies.
 */
export function ColorField({
  label,
  color,
  rgb,
  allowByLayer = true,
  allowByBlock = true,
  onCommit,
}: {
  label: string;
  color: ColorInfo | null;
  /** `#rrggbb` that ByLayer and ByBlock resolve to, as the engine reported it. */
  rgb?: string | null | undefined;
  allowByLayer?: boolean;
  allowByBlock?: boolean;
  onCommit: (color: ColorInfo) => Promise<string | null>;
}) {
  const { t } = useI18n();
  const words = useValueText();
  const [error, setError] = useState<string | null>(null);
  return (
    <FieldRow label={label} error={error}>
      <span className="flex items-center gap-1">
        <EngineColorSwatch
          label={label}
          value={color ?? { kind: "byLayer" }}
          rgb={rgb}
          varies={color === null}
          size="sm"
          allowByLayer={allowByLayer}
          allowByBlock={allowByBlock}
          onApply={(chosen) => void onCommit(chosen).then(setError)}
        />
        <span className="block min-w-0 truncate text-ui text-text">
          {color === null ? t("Varies") : words.color(color)}
        </span>
      </span>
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
      <Checkbox
        id={id}
        aria-label={label}
        labelClassName="gap-0"
        checked={checked}
        onCheckedChange={(next) => void onCommit(next === true).then(setError)}
        onKeyDown={(event) => event.stopPropagation()}
      >
        {null}
      </Checkbox>
    </FieldRow>
  );
}
