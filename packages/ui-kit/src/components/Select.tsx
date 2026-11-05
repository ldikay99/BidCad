import { Popover as PopoverPrimitive } from "radix-ui";
import { type KeyboardEvent, useEffect, useId, useRef, useState } from "react";
import { cx } from "../cx.ts";
import { Icon } from "../icons/Icon.tsx";
import { usePortalContainer } from "../portal.tsx";

export interface SelectOption {
  /** Never an empty string (it stands for "nothing chosen"). */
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

/** How far PageUp and PageDown move the highlight. */
const PAGE = 10;
/** How long typed letters count as one search, ms. */
const TYPE_AHEAD_MS = 700;

/** The option the highlight starts on: the chosen one, else the first that can be picked. */
function startOption(options: readonly SelectOption[], value: string): string | null {
  const chosen = options.find((option) => option.value === value && option.disabled !== true);
  return (chosen ?? options.find((option) => option.disabled !== true))?.value ?? null;
}

/**
 * A dense drop-down list; keyboard: arrows, Home/End, PageUp/PageDown and type-ahead move, Enter or Space picks,
 * Esc closes. Fully custom: the closed control is a button (`role="combobox"`) and the list is a portaled,
 * collision-aware popup (never the native `<select>`). It is built on the Radix popover, not on Radix's select
 * primitive: that one wraps its list in `react-remove-scroll`, whose scroll lock injects an inline `<style>`
 * element a strict Content-Security-Policy blocks. Styles: controls.css.
 */
export function Select({ value, onValueChange, options, id, disabled, className, ...rest }: SelectProps) {
  const container = usePortalContainer();
  const listId = useId();
  const [open, setOpen] = useState(false);
  const [active, setActiveState] = useState<string | null>(null);
  // Keys can arrive faster than React renders: the handlers read the highlight from here, not from `active`.
  const activeNow = useRef<string | null>(null);
  const setActive = (next: string | null) => {
    activeNow.current = next;
    setActiveState(next);
  };
  const listRef = useRef<HTMLDivElement>(null);
  const items = useRef(new Map<string, HTMLElement>());
  const typed = useRef({ text: "", timer: 0 });
  const chosen = options.find((option) => option.value === value);
  const pickable = options.filter((option) => option.disabled !== true);

  useEffect(() => {
    const search = typed.current;
    return () => window.clearTimeout(search.timer);
  }, []);

  // Keeps the highlighted option in view while the keys move it through a long list.
  useEffect(() => {
    if (open && active !== null) items.current.get(active)?.scrollIntoView({ block: "nearest" });
  }, [open, active]);

  const change = (next: boolean) => {
    if (next) setActive(startOption(options, value));
    setOpen(next);
  };
  const pick = (next: string) => {
    onValueChange(next);
    setOpen(false);
  };
  const moveBy = (step: number | "first" | "last") => {
    if (pickable.length === 0) return;
    const at = pickable.findIndex((option) => option.value === activeNow.current);
    const to = step === "first" ? 0 : step === "last" ? pickable.length - 1 : at + step;
    setActive(pickable[Math.min(Math.max(to, 0), pickable.length - 1)]?.value ?? null);
  };
  const typeAhead = (letter: string) => {
    const search = typed.current;
    window.clearTimeout(search.timer);
    search.timer = window.setTimeout(() => {
      search.text = "";
    }, TYPE_AHEAD_MS);
    search.text += letter.toLowerCase();
    // The same letter pressed again walks through the options that start with it.
    const same = [...search.text].every((c) => c === search.text[0]);
    const needle = same ? (search.text[0] ?? "") : search.text;
    const from = pickable.findIndex((option) => option.value === activeNow.current) + (same ? 1 : 0);
    const ordered = [...pickable.slice(from), ...pickable.slice(0, from)];
    const hit = ordered.find((option) => option.label.toLowerCase().startsWith(needle));
    if (hit !== undefined) setActive(hit.value);
  };

  const onListKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    switch (event.key) {
      case "ArrowDown":
        event.preventDefault();
        moveBy(activeNow.current === null ? "first" : 1);
        return;
      case "ArrowUp":
        event.preventDefault();
        moveBy(activeNow.current === null ? "last" : -1);
        return;
      case "PageDown":
        event.preventDefault();
        moveBy(PAGE);
        return;
      case "PageUp":
        event.preventDefault();
        moveBy(-PAGE);
        return;
      case "Home":
        event.preventDefault();
        moveBy("first");
        return;
      case "End":
        event.preventDefault();
        moveBy("last");
        return;
      case "Tab":
        // Focus stays on the control: the list is a transient part of it.
        event.preventDefault();
        setOpen(false);
        return;
      case "Enter":
        event.preventDefault();
        if (activeNow.current !== null) pick(activeNow.current);
        return;
      case " ":
        event.preventDefault();
        // A space inside a search ("Block 2") is a letter; otherwise it picks.
        if (typed.current.text !== "") typeAhead(" ");
        else if (activeNow.current !== null) pick(activeNow.current);
        return;
      default:
        if (event.key.length === 1) typeAhead(event.key);
    }
  };

  const optionId = (index: number) => `${listId}-${index}`;
  const activeIndex = options.findIndex((option) => option.value === active);

  return (
    <PopoverPrimitive.Root open={open} onOpenChange={change}>
      <PopoverPrimitive.Trigger asChild>
        <button
          type="button"
          id={id}
          role="combobox"
          aria-label={rest["aria-label"]}
          aria-haspopup="listbox"
          aria-expanded={open}
          aria-controls={open ? listId : undefined}
          aria-autocomplete="none"
          disabled={disabled === true}
          data-disabled={disabled === true ? "" : undefined}
          className={cx("bc-select-trigger", className)}
          onKeyDown={(event) => {
            // Keys typed in the instant between the list opening and it taking focus still reach the list.
            if (open) onListKeyDown(event);
            else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
              event.preventDefault();
              change(true);
            }
          }}
        >
          {/* The value is the flex item itself (blockified), so its box is real: an inline wrapper has no
              client width in some engines, which hides real clipping in one and fakes it in another. The
              text sits in an inner span, as it did under the Radix select primitive. */}
          <span className="min-w-0 truncate">
            {/* Block, so its client width is real: an inline span reports none in Firefox and reads as clipped. */}
            <span className="block truncate">{chosen?.label}</span>
          </span>
          <Icon name="chevron-down" size={12} className="shrink-0" />
        </button>
      </PopoverPrimitive.Trigger>
      <PopoverPrimitive.Portal container={container}>
        <PopoverPrimitive.Content
          ref={listRef}
          id={listId}
          role="listbox"
          aria-label={rest["aria-label"]}
          aria-activedescendant={activeIndex < 0 ? undefined : optionId(activeIndex)}
          side="bottom"
          align="start"
          sideOffset={2}
          collisionPadding={8}
          className="bc-select-content"
          onOpenAutoFocus={(event) => {
            // The list takes the keys itself (the highlight follows `aria-activedescendant`).
            event.preventDefault();
            listRef.current?.focus({ preventScroll: true });
          }}
          onKeyDown={onListKeyDown}
        >
          <div role="presentation" className="bc-select-viewport">
            {options.map((option, index) => (
              <div
                key={option.value}
                id={optionId(index)}
                ref={(node) => {
                  if (node === null) return;
                  items.current.set(option.value, node);
                  return () => {
                    items.current.delete(option.value);
                  };
                }}
                role="option"
                tabIndex={-1}
                aria-selected={option.value === value}
                aria-disabled={option.disabled === true ? true : undefined}
                data-state={option.value === value ? "checked" : "unchecked"}
                data-highlighted={option.value === active ? "" : undefined}
                data-disabled={option.disabled === true ? "" : undefined}
                className="bc-select-item"
                onPointerMove={() => {
                  if (option.disabled !== true && option.value !== activeNow.current) setActive(option.value);
                }}
                onClick={() => {
                  if (option.disabled !== true) pick(option.value);
                }}
                // The keys are the list's (see `onKeyDown` on the content); this only keeps the role honest.
                onKeyDown={() => {}}
              >
                {option.label}
              </div>
            ))}
          </div>
        </PopoverPrimitive.Content>
      </PopoverPrimitive.Portal>
    </PopoverPrimitive.Root>
  );
}
