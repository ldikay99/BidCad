import { type KeyboardEvent, useEffect, useId, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { cx } from "../cx.ts";
import { useFloatingPosition } from "../floating.ts";
import { Icon } from "../icons/Icon.tsx";
import { usePortalContainer } from "../portal.tsx";
import { INPUT_CLASSES } from "./Input.tsx";

export interface ComboboxOption {
  /** The text put into the field when the option is picked. */
  value: string;
  /** Shown in the list instead of `value` (already translated). */
  label?: string;
  /** A second, dimmer line (already translated). */
  description?: string;
  disabled?: boolean;
}

export interface ComboboxProps {
  /** The text in the field (free text: it does not have to match an option). */
  value: string;
  /** Every edit and every pick. */
  onValueChange: (value: string) => void;
  /**
   * The user finished: picked a suggestion, pressed Enter, or left the field after changing it. `option`
   * is the matching suggestion, or `null` for free text.
   */
  onCommit?: (value: string, option: ComboboxOption | null) => void;
  options: readonly ComboboxOption[];
  /** Replaces the default case-insensitive "contains" match on label and value. */
  filter?: (option: ComboboxOption, query: string) => boolean;
  /** Open the suggestions when the field gets focus (default: only when typing, with the arrow key or the button). */
  openOnFocus?: boolean;
  /** Text of the list when nothing matches (already translated). The list stays closed when omitted. */
  emptyText?: string;
  /** Accessible name of the "show suggestions" button (already translated). */
  toggleLabel?: string;
  id?: string;
  /** Accessible name when no `<label htmlFor>` points at the field. */
  "aria-label"?: string;
  /**
   * Called after the field's own key handling, so `event.defaultPrevented` tells whether the list used the
   * key (Enter that picks a suggestion, arrows, Esc that closes the list). Enter that the list did not use is
   * the host's to act on.
   */
  onKeyDown?: (event: KeyboardEvent<HTMLInputElement>) => void;
  /** Marks the text as not valid (the field shows the error style and says so to assistive technology). */
  "aria-invalid"?: boolean;
  placeholder?: string;
  disabled?: boolean;
  inputMode?: "text" | "numeric" | "decimal" | "search";
  className?: string;
}

const MAX_LIST_HEIGHT_PX = 288;

function defaultFilter(option: ComboboxOption, query: string): boolean {
  const needle = query.trim().toLowerCase();
  if (needle === "") return true;
  return option.value.toLowerCase().includes(needle) || (option.label ?? "").toLowerCase().includes(needle);
}

/**
 * A text field with a list of suggestions, the own replacement for the native `<datalist>`: free text is
 * always allowed, the list filters while typing, ArrowUp/ArrowDown move, Enter picks, Esc closes, and the list
 * stays inside the viewport (it flips above the field when there is no room below).
 */
export function Combobox({
  value,
  onValueChange,
  onCommit,
  options,
  filter = defaultFilter,
  openOnFocus = false,
  emptyText,
  toggleLabel = "Show suggestions",
  id,
  placeholder,
  disabled = false,
  inputMode,
  className,
  onKeyDown: onKeyDownProp,
  ...rest
}: ComboboxProps) {
  const generated = useId();
  const inputId = id ?? `${generated}-input`;
  const listId = `${generated}-list`;
  const container = usePortalContainer();
  const [open, setOpen] = useState(false);
  const [typed, setTyped] = useState(false);
  const [active, setActive] = useState(-1);
  const field = useRef<HTMLDivElement | null>(null);
  const input = useRef<HTMLInputElement | null>(null);
  const list = useRef<HTMLDivElement | null>(null);
  const atFocus = useRef(value);

  // Until the user types, the full list is offered (re-opening a filled field shows every suggestion).
  const visible = typed ? options.filter((option) => filter(option, value)) : options;
  const showList = open && !disabled && (visible.length > 0 || emptyText !== undefined);
  const activeOption = active >= 0 && active < visible.length ? visible[active] : undefined;

  useFloatingPosition({
    open: showList,
    anchor: field,
    floating: list,
    side: "bottom",
    align: "start",
    offset: 2,
    padding: 8,
    matchWidth: true,
    maxHeight: MAX_LIST_HEIGHT_PX,
  });

  useEffect(() => {
    if (!showList || active < 0) return;
    list.current?.querySelector(`[data-index="${active}"]`)?.scrollIntoView({ block: "nearest" });
  }, [showList, active]);

  const close = () => {
    setOpen(false);
    setActive(-1);
  };

  const pick = (option: ComboboxOption) => {
    if (option.disabled === true) return;
    onValueChange(option.value);
    atFocus.current = option.value;
    onCommit?.(option.value, option);
    setTyped(false);
    close();
  };

  const move = (delta: number) => {
    const enabled = visible.map((option, i) => (option.disabled === true ? -1 : i)).filter((i) => i >= 0);
    if (enabled.length === 0) return;
    const at = enabled.indexOf(active);
    const next =
      at === -1 ? (delta > 0 ? 0 : enabled.length - 1) : (at + delta + enabled.length) % enabled.length;
    setActive(enabled[next] ?? -1);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    handleKey(event);
    onKeyDownProp?.(event);
  };

  const handleKey = (event: KeyboardEvent<HTMLInputElement>) => {
    switch (event.key) {
      case "ArrowDown":
      case "ArrowUp": {
        event.preventDefault();
        if (!open) {
          setOpen(true);
          return;
        }
        move(event.key === "ArrowDown" ? 1 : -1);
        return;
      }
      case "Enter": {
        if (open && activeOption !== undefined) {
          event.preventDefault();
          pick(activeOption);
        } else {
          atFocus.current = value;
          onCommit?.(value, options.find((option) => option.value === value) ?? null);
          close();
        }
        return;
      }
      case "Escape": {
        if (open) {
          // Closing the list must not also close the dialog around it.
          event.preventDefault();
          event.stopPropagation();
          close();
        }
        return;
      }
      case "Tab":
        close();
        return;
      default:
    }
  };

  return (
    <div ref={field} className={cx("bc-combobox", className)}>
      <input
        ref={input}
        id={inputId}
        type="text"
        role="combobox"
        data-bc-combobox=""
        autoComplete="off"
        autoCapitalize="off"
        spellCheck={false}
        aria-autocomplete="list"
        aria-expanded={showList}
        aria-controls={showList ? listId : undefined}
        aria-activedescendant={showList && activeOption !== undefined ? `${listId}-${active}` : undefined}
        aria-label={rest["aria-label"]}
        aria-invalid={rest["aria-invalid"] === true ? true : undefined}
        className={cx(INPUT_CLASSES, "bc-combobox-input")}
        value={value}
        placeholder={placeholder}
        disabled={disabled}
        inputMode={inputMode}
        onChange={(event) => {
          onValueChange(event.target.value);
          setTyped(true);
          setOpen(true);
          setActive(-1);
        }}
        onKeyDown={onKeyDown}
        onFocus={() => {
          atFocus.current = value;
          if (openOnFocus) setOpen(true);
        }}
        onBlur={() => {
          close();
          setTyped(false);
          if (value !== atFocus.current) {
            atFocus.current = value;
            onCommit?.(value, options.find((option) => option.value === value) ?? null);
          }
        }}
      />
      <button
        type="button"
        tabIndex={-1}
        className="bc-combobox-toggle"
        aria-label={toggleLabel}
        aria-expanded={showList}
        disabled={disabled}
        // Keep the focus (and the caret) in the field: the button only opens the list.
        onPointerDown={(event) => event.preventDefault()}
        onClick={() => {
          input.current?.focus();
          setTyped(false);
          if (open) close();
          else setOpen(true);
        }}
      >
        <Icon name="chevron-down" size={12} />
      </button>
      {showList
        ? createPortal(
            <div
              ref={list}
              id={listId}
              role="listbox"
              aria-label={rest["aria-label"]}
              className="bc-listbox"
              style={{ visibility: "hidden" }}
              // The list never takes focus away from the field.
              onPointerDown={(event) => event.preventDefault()}
            >
              {visible.length === 0 ? (
                <div className="bc-listbox-empty">{emptyText}</div>
              ) : (
                visible.map((option, index) => (
                  <div
                    key={option.value}
                    id={`${listId}-${index}`}
                    role="option"
                    tabIndex={-1}
                    data-index={index}
                    aria-selected={index === active}
                    aria-disabled={option.disabled === true ? true : undefined}
                    data-highlighted={index === active ? "" : undefined}
                    className="bc-listbox-option"
                    onPointerMove={() => {
                      if (index !== active && option.disabled !== true) setActive(index);
                    }}
                    onClick={() => pick(option)}
                    onKeyDown={() => {}}
                  >
                    <span className="bc-listbox-label">{option.label ?? option.value}</span>
                    {option.description === undefined ? null : (
                      <span className="bc-listbox-description">{option.description}</span>
                    )}
                  </div>
                ))
              )}
            </div>,
            container ?? document.body,
          )
        : null}
    </div>
  );
}
