import { Input } from "@bidcad/ui-kit";
import { type KeyboardEvent, useId, useState } from "react";
import { parseNumber } from "../../dialogs/common/json.ts";

/**
 * A number of the chosen keys. Enter or leaving the field keeps it, Escape gives it up, the up and down
 * arrows go by `step`. `null`: the keys do not agree.
 */
export function Quantity({
  label,
  unit,
  value,
  step,
  digits = 2,
  min = Number.NEGATIVE_INFINITY,
  max = Number.POSITIVE_INFINITY,
  show,
  read = parseNumber,
  onKeep,
  className = "w-12!",
}: {
  label: string;
  unit?: string;
  value: number | null;
  step: number;
  digits?: number;
  min?: number;
  max?: number;
  /** How it is written; else with its digits. */
  show?: (v: number) => string;
  read?: (text: string) => number | null;
  onKeep: (v: number) => void;
  className?: string;
}) {
  const id = useId();
  const [draft, setDraft] = useState<string | null>(null);
  const write = show ?? ((v: number) => String(Number(v.toFixed(digits))));
  const valid = (text: string): number | null => {
    const n = read(text);
    return n === null || n < min || n > max ? null : n;
  };
  const keep = () => {
    if (draft !== null) {
      const n = valid(draft);
      if (n !== null && (value === null || write(n) !== write(value))) onKeep(n);
    }
    setDraft(null);
  };
  const handleKey = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter") keep();
    else if (e.key === "Escape" && draft !== null) setDraft(null);
    else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
      const now = (draft === null ? value : valid(draft)) ?? 0;
      const by = step * (e.shiftKey ? 10 : 1) * (e.key === "ArrowUp" ? 1 : -1);
      setDraft(write(Math.min(max, Math.max(min, now + by))));
    } else return;
    e.preventDefault();
    e.stopPropagation();
  };
  return (
    <span className="flex shrink-0 items-center gap-1.5">
      <label htmlFor={id} className="text-xs text-text-dim">
        {label}
      </label>
      <span className="relative">
        {/* The field of the kit fills its place. */}
        <Input
          id={id}
          inputMode="decimal"
          value={draft ?? (value === null ? "" : write(value))}
          placeholder="–"
          aria-invalid={draft !== null && valid(draft) === null ? true : undefined}
          onFocus={(e) => e.currentTarget.select()}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={handleKey}
          onBlur={keep}
          className={`${className} px-1.5! tabular-nums ${unit === undefined ? "" : "pe-6!"}`}
        />
        {unit === undefined ? null : (
          <span
            aria-hidden="true"
            className="pointer-events-none absolute inset-y-0 end-1.5 flex items-center text-xs text-text-faint"
          >
            {unit}
          </span>
        )}
      </span>
    </span>
  );
}
