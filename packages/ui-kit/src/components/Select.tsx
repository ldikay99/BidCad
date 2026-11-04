import { Select as SelectPrimitive } from "radix-ui";
import { cx } from "../cx.ts";
import { Icon } from "../icons/Icon.tsx";
import { usePortalContainer } from "../portal.tsx";

export interface SelectOption {
  /** Never an empty string (the primitive reserves it for "no value"). */
  value: string;
  /** Shown text (already translated). */
  label: string;
  disabled?: boolean;
}

export interface SelectProps {
  value: string;
  onValueChange: (value: string) => void;
  options: readonly SelectOption[];
  id?: string;
  /** Accessible name when no `<label htmlFor>` points at the trigger. */
  "aria-label"?: string;
  disabled?: boolean;
  className?: string;
}

/** A dense drop-down list; keyboard: arrows and type-ahead, Enter picks, Esc closes. */
export function Select({ value, onValueChange, options, id, disabled, className, ...rest }: SelectProps) {
  const container = usePortalContainer();
  return (
    <SelectPrimitive.Root value={value} onValueChange={onValueChange} disabled={disabled === true}>
      <SelectPrimitive.Trigger
        id={id}
        aria-label={rest["aria-label"]}
        className={cx(
          "inline-flex h-(--bc-control-height) w-full min-w-0 items-center justify-between gap-2 rounded-bc border border-field-border",
          "bg-field px-2 text-ui text-text outline-none cursor-default select-none",
          "focus:border-focus-ring data-[disabled]:opacity-60",
          className,
        )}
      >
        {/* The value is the flex item itself (blockified), so its box is real: an inline wrapper has no
            client width in some engines, which hides real clipping in one and fakes it in another. */}
        <SelectPrimitive.Value className="min-w-0 truncate" />
        <Icon name="chevron-down" size={12} className="shrink-0" />
      </SelectPrimitive.Trigger>
      <SelectPrimitive.Portal container={container}>
        <SelectPrimitive.Content
          position="popper"
          sideOffset={2}
          collisionPadding={8}
          className={cx(
            "z-(--bc-z-tooltip) max-h-(--radix-select-content-available-height) min-w-(--radix-select-trigger-width)",
            "overflow-hidden rounded-bc border border-field-border bg-chrome-alt p-1 text-ui text-text shadow-lg",
          )}
        >
          <SelectPrimitive.Viewport>
            {options.map((option) => (
              <SelectPrimitive.Item
                key={option.value}
                value={option.value}
                disabled={option.disabled === true}
                className={cx(
                  "flex h-(--bc-control-height) items-center rounded-sm px-2 outline-none cursor-default select-none",
                  "data-[highlighted]:bg-accent data-[highlighted]:text-text-on-accent data-[disabled]:text-text-faint",
                )}
              >
                <SelectPrimitive.ItemText>{option.label}</SelectPrimitive.ItemText>
              </SelectPrimitive.Item>
            ))}
          </SelectPrimitive.Viewport>
        </SelectPrimitive.Content>
      </SelectPrimitive.Portal>
    </SelectPrimitive.Root>
  );
}
