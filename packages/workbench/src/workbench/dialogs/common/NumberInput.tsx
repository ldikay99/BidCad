import { Input } from "@bidcad/ui-kit";
import { useState } from "react";
import { parseNumber } from "./json.ts";

export interface NumberInputProps {
  value: number;
  /** Called with every valid value as it is typed. */
  onValueChange: (value: number) => void;
  id?: string;
  min?: number;
  max?: number;
  /** Whole numbers only. */
  integer?: boolean;
  disabled?: boolean;
  "aria-label"?: string;
  className?: string;
}

/**
 * A number field that lets the text be half-typed ("1.", "-"): only valid values (finite, in range) reach
 * `onValueChange`, an invalid text is marked and goes back to the last valid value when the field is left.
 */
export function NumberInput({
  value,
  onValueChange,
  id,
  min,
  max,
  integer = false,
  disabled,
  className,
  ...rest
}: NumberInputProps) {
  const [draft, setDraft] = useState<string | null>(null);
  const valid = (text: string): number | null => {
    const n = parseNumber(text);
    if (n === null) return null;
    if (integer && !Number.isInteger(n)) return null;
    if (min !== undefined && n < min) return null;
    if (max !== undefined && n > max) return null;
    return n;
  };
  return (
    <Input
      id={id}
      inputMode={integer ? "numeric" : "decimal"}
      value={draft ?? String(value)}
      disabled={disabled}
      aria-label={rest["aria-label"]}
      aria-invalid={draft !== null && valid(draft) === null ? true : undefined}
      className={className}
      onChange={(event) => {
        const text = event.target.value;
        setDraft(text);
        const n = valid(text);
        if (n !== null) onValueChange(n);
      }}
      onBlur={() => setDraft(null)}
    />
  );
}
