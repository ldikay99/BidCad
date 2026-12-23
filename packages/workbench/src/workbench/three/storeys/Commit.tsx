import { Field, Input } from "@bidcad/ui-kit";
import { type KeyboardEvent, type ReactNode, useId, useState } from "react";

/**
 * A field whose value is sent when it is left or Enter is pressed, and put back with Esc. A new value of
 * the drawing replaces what was typed.
 */
export function CommitField({
  label,
  value,
  disabled,
  inputMode,
  onCommit,
  children,
}: {
  label: string;
  value: string;
  disabled: boolean;
  inputMode?: "decimal" | "numeric" | "text";
  onCommit: (text: string) => void;
  /** Who says the value. */
  children?: ReactNode;
}) {
  const id = useId();
  const [typed, setTyped] = useState<{ from: string; text: string } | null>(null);
  const text = typed !== null && typed.from === value ? typed.text : value;
  const commit = () => {
    if (text !== value && text.trim() !== "") onCommit(text);
    setTyped(null);
  };
  const handleKey = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Enter") {
      event.preventDefault();
      commit();
    } else if (event.key === "Escape" && text !== value) {
      event.preventDefault();
      setTyped(null);
    }
  };
  return (
    <div className="flex flex-col gap-0.5">
      <Field label={label} htmlFor={id}>
        <Input
          id={id}
          className="w-full min-w-0"
          inputMode={inputMode}
          value={text}
          disabled={disabled}
          onChange={(e) => setTyped({ from: value, text: e.target.value })}
          onBlur={commit}
          onKeyDown={handleKey}
        />
      </Field>
      {children}
    </div>
  );
}
