import { Input } from "@bidcad/ui-kit";
import { useState } from "react";
import { parseNumber } from "./json.ts";

export interface OptionalNumberInputProps {
  /** `null`: no value (the engine's default applies). */
  value: number | null;
  onValueChange: (value: number | null) => void;
  /** What an empty field stands for, already translated ("Automatic"). */
  placeholder: string;
  id?: string;
  /** Smallest value (exclusive when `exclusive`). */
  min?: number;
  disabled?: boolean;
}

/**
 * A number field that may be left empty: an empty text is `null`, a valid number is passed on as it is
 * typed, and an invalid text is marked and goes back to the last valid value when the field is left.
 */
export function OptionalNumberInput({
  value,
  onValueChange,
  placeholder,
  id,
  min,
  disabled,
}: OptionalNumberInputProps) {
  const [draft, setDraft] = useState<string | null>(null);
  const read = (text: string): number | null | undefined => {
    if (text.trim() === "") return null;
    const n = parseNumber(text);
    if (n === null || (min !== undefined && n <= min)) return undefined;
    return n;
  };
  return (
    <Input
      id={id}
      inputMode="decimal"
      disabled={disabled}
      placeholder={placeholder}
      value={draft ?? (value === null ? "" : String(value))}
      aria-invalid={draft !== null && read(draft) === undefined ? true : undefined}
      onChange={(event) => {
        const text = event.target.value;
        setDraft(text);
        const n = read(text);
        if (n !== undefined) onValueChange(n);
      }}
      onBlur={() => setDraft(null)}
    />
  );
}
