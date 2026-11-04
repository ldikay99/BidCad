import { type KeyboardEvent, useId, useRef, useState } from "react";
import { INPUT_CLASSES } from "../components/Input.tsx";
import { cx } from "../cx.ts";

export interface ColorFieldProps {
  /** Visible short label ("R", "H", "#") and accessible name source. */
  label: string;
  /** Accessible name; defaults to `label`. */
  name?: string;
  /** The value as the field shows it when not being edited. */
  display: string;
  /**
   * Parses what the user typed. Returns the accepted value, or `null` for text that is not valid (the field
   * keeps showing it and reports `aria-invalid`).
   */
  parse: (text: string) => number | string | null;
  /** A valid edit, live (every keystroke). */
  onLive: (value: number | string) => void;
  /** The edit is finished (Enter, blur): apply it. */
  onEnd: () => void;
  /** Arrow keys step by this much (Shift: 10 times). Omit for text fields (hex). */
  step?: (current: string, direction: 1 | -1, large: boolean) => number | string | null;
  /** Characters per line of width, for sizing. */
  size?: number;
  className?: string;
}

/**
 * A short text field for one colour channel: it accepts what is typed while the text is valid, steps with the
 * arrow keys, and applies on Enter or blur. Numeric text, never `type="number"`: no native spin buttons.
 */
export function ColorField({
  label,
  name,
  display,
  parse,
  onLive,
  onEnd,
  step,
  size = 4,
  className,
}: ColorFieldProps) {
  const id = useId();
  const [text, setText] = useState<string | null>(null);
  const dirty = useRef(false);
  const finish = () => {
    setText(null);
    if (dirty.current) {
      dirty.current = false;
      onEnd();
    }
  };
  const editing = text !== null;
  const shown = editing ? text : display;
  const invalid = editing && parse(text) === null;

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Enter") {
      event.preventDefault();
      finish();
    } else if ((event.key === "ArrowUp" || event.key === "ArrowDown") && step !== undefined) {
      event.preventDefault();
      const next = step(shown, event.key === "ArrowUp" ? 1 : -1, event.shiftKey);
      if (next !== null) {
        setText(null);
        dirty.current = true;
        onLive(next);
      }
    }
  };

  return (
    <div className={cx("bc-color-field", className)}>
      <label htmlFor={id} className="bc-color-field-label">
        {label}
      </label>
      <input
        id={id}
        type="text"
        inputMode={step === undefined ? "text" : "numeric"}
        autoComplete="off"
        autoCapitalize="off"
        spellCheck={false}
        size={size}
        aria-label={name ?? label}
        aria-invalid={invalid ? true : undefined}
        className={cx(INPUT_CLASSES, "bc-color-input")}
        value={shown}
        onFocus={(event) => {
          setText(display);
          event.currentTarget.select();
        }}
        onChange={(event) => {
          const value = event.target.value;
          setText(value);
          const parsed = parse(value);
          if (parsed !== null) {
            dirty.current = true;
            onLive(parsed);
          }
        }}
        onBlur={finish}
        onKeyDown={onKeyDown}
      />
    </div>
  );
}
