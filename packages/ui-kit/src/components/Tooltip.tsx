import { Slot } from "radix-ui";
import {
  type FocusEvent,
  type MouseEvent,
  type PointerEvent,
  type ReactElement,
  type ReactNode,
  type Ref,
  useCallback,
  useEffect,
  useId,
  useRef,
  useState,
} from "react";
import { createPortal } from "react-dom";
import { cx } from "../cx.ts";
import { type Side, useFloatingPosition } from "../floating.ts";
import { usePortalContainer } from "../portal.tsx";

/*
 * BidCad's own tooltip (R-40: no native `title` tooltips). Hover and keyboard focus show it after a short
 * delay, a long press shows it on touch screens, Esc dismisses it, and it never leaves the viewport (R-41).
 * Only one is open at a time. The trigger is described by it (`aria-describedby`) while it is open.
 */

/** Pointer hover delay, shortened right after another tooltip closed so a toolbar scans quickly. */
const HOVER_DELAY_MS = 500;
const WARM_DELAY_MS = 120;
const WARM_WINDOW_MS = 400;
const LEAVE_GRACE_MS = 90;
const LONG_PRESS_MS = 450;
const TOUCH_LINGER_MS = 2600;
const TOUCH_SLOP_PX = 10;
/** A focus this soon after a pointer press came from the press, not from the keyboard. */
const POINTER_FOCUS_MS = 100;

let closeActive: (() => void) | null = null;
let lastClosedAt = 0;

export interface UseTooltipOptions {
  /** Tooltip content (already translated). Nothing shows while it is empty. */
  content: ReactNode;
  /** Preferred side; it flips when it does not fit. Default `bottom`. */
  side?: Side;
  /** Milliseconds before a mouse hover shows it. Default 500. */
  delay?: number;
  /** Milliseconds of a touch press that shows it. Default 450. */
  longPressMs?: number;
  /** Show only when the trigger's text is cut off (labels that truncate). */
  onlyWhenTruncated?: boolean;
  disabled?: boolean;
  className?: string;
}

export interface UseTooltipResult {
  /** Spread on the trigger element together with `ref`. */
  triggerProps: {
    onPointerEnter: (event: PointerEvent<HTMLElement>) => void;
    onPointerLeave: (event: PointerEvent<HTMLElement>) => void;
    onPointerDown: (event: PointerEvent<HTMLElement>) => void;
    onPointerMove: (event: PointerEvent<HTMLElement>) => void;
    onPointerUp: () => void;
    onPointerCancel: () => void;
    onFocus: (event: FocusEvent<HTMLElement>) => void;
    onBlur: () => void;
    onClickCapture: (event: MouseEvent<HTMLElement>) => void;
    onContextMenu: (event: MouseEvent<HTMLElement>) => void;
    "aria-describedby"?: string;
  };
  ref: Ref<HTMLElement>;
  open: boolean;
  /** Render this anywhere (it portals itself); `null` while closed. */
  tooltip: ReactNode;
}

/**
 * The tooltip behaviour for a trigger you spread props on yourself. Prefer `<Tooltip>` / `<WithTooltip>`
 * unless the trigger is a component that cannot take a child element.
 */
export function useTooltip({
  content,
  side = "bottom",
  delay = HOVER_DELAY_MS,
  longPressMs = LONG_PRESS_MS,
  onlyWhenTruncated = false,
  disabled = false,
  className,
}: UseTooltipOptions): UseTooltipResult {
  const id = useId();
  const container = usePortalContainer();
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLElement | null>(null);
  const box = useRef<HTMLDivElement | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const press = useRef<{ x: number; y: number } | null>(null);
  const swallowClick = useRef(false);
  const lastPointerDown = useRef(Number.NEGATIVE_INFINITY);
  const empty = content === null || content === undefined || content === false || content === "";

  const clearTimer = useCallback(() => {
    if (timer.current !== undefined) clearTimeout(timer.current);
    timer.current = undefined;
  }, []);

  const hide = useCallback(() => {
    clearTimer();
    setOpen(false);
  }, [clearTimer]);

  const show = useCallback(() => {
    if (disabled || empty) return;
    const el = trigger.current;
    if (el === null || !el.isConnected) return;
    if (onlyWhenTruncated && el.scrollWidth <= el.clientWidth) return;
    if (closeActive !== null) closeActive();
    closeActive = hide;
    setOpen(true);
  }, [disabled, empty, onlyWhenTruncated, hide]);

  const later = useCallback(
    (ms: number, action: () => void) => {
      clearTimer();
      if (ms <= 0) action();
      else timer.current = setTimeout(action, ms);
    },
    [clearTimer],
  );

  // The open tooltip registers itself as the active one; closing releases it.
  useEffect(() => {
    if (!open) return undefined;
    lastClosedAt = 0;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") hide();
    };
    const onDown = (event: Event) => {
      const target = event.target;
      if (target instanceof Node && (trigger.current?.contains(target) || box.current?.contains(target)))
        return;
      hide();
    };
    document.addEventListener("keydown", onKey, true);
    document.addEventListener("pointerdown", onDown, true);
    return () => {
      document.removeEventListener("keydown", onKey, true);
      document.removeEventListener("pointerdown", onDown, true);
      lastClosedAt = performance.now();
      if (closeActive === hide) closeActive = null;
    };
  }, [open, hide]);

  useEffect(() => clearTimer, [clearTimer]);
  // A trigger that becomes disabled or loses its content cannot keep a tooltip open.
  useEffect(() => {
    if ((disabled || empty) && open) hide();
  }, [disabled, empty, open, hide]);

  const triggerProps: UseTooltipResult["triggerProps"] = {
    onPointerEnter: (event) => {
      if (event.pointerType === "touch") return;
      const warm = performance.now() - lastClosedAt < WARM_WINDOW_MS;
      later(warm ? Math.min(delay, WARM_DELAY_MS) : delay, show);
    },
    onPointerLeave: (event) => {
      if (event.pointerType === "touch") return;
      // Hoverable content (WCAG 1.4.13): a short grace lets the pointer travel onto the tooltip.
      later(LEAVE_GRACE_MS, hide);
    },
    onPointerDown: (event) => {
      swallowClick.current = false;
      lastPointerDown.current = performance.now();
      if (event.pointerType === "touch") {
        press.current = { x: event.clientX, y: event.clientY };
        later(longPressMs, () => {
          if (press.current === null) return;
          swallowClick.current = true;
          show();
        });
      } else {
        hide();
      }
    },
    onPointerMove: (event) => {
      const start = press.current;
      if (start === null) return;
      if (Math.hypot(event.clientX - start.x, event.clientY - start.y) > TOUCH_SLOP_PX) {
        press.current = null;
        clearTimer();
      }
    },
    onPointerUp: () => {
      press.current = null;
      if (swallowClick.current) later(TOUCH_LINGER_MS, hide);
      else clearTimer();
    },
    onPointerCancel: () => {
      press.current = null;
      clearTimer();
    },
    onFocus: (event) => {
      // Keyboard focus only: a click or tap focuses too, and must not summon a tooltip.
      if (performance.now() - lastPointerDown.current < POINTER_FOCUS_MS) return;
      let visible = true;
      try {
        visible = event.currentTarget.matches(":focus-visible");
      } catch {
        visible = true;
      }
      if (visible) later(0, show);
    },
    onBlur: () => hide(),
    onClickCapture: (event) => {
      // The press that opened the tooltip must not also run the command under the finger.
      if (swallowClick.current) {
        swallowClick.current = false;
        event.preventDefault();
        event.stopPropagation();
      }
    },
    onContextMenu: (event) => {
      if (press.current !== null || swallowClick.current) event.preventDefault();
    },
    ...(open ? { "aria-describedby": id } : {}),
  };

  const tooltip = open ? (
    <FloatingTip
      id={id}
      side={side}
      trigger={trigger}
      boxRef={box}
      container={container}
      className={className}
      onPointerEnter={clearTimer}
      onPointerLeave={() => later(LEAVE_GRACE_MS, hide)}
    >
      {content}
    </FloatingTip>
  ) : null;

  return { triggerProps, ref: trigger as Ref<HTMLElement>, open, tooltip };
}

function FloatingTip({
  id,
  side,
  trigger,
  boxRef,
  container,
  className,
  onPointerEnter,
  onPointerLeave,
  children,
}: {
  id: string;
  side: Side;
  trigger: { current: HTMLElement | null };
  boxRef: { current: HTMLDivElement | null };
  container: HTMLElement | null;
  className?: string | undefined;
  onPointerEnter: () => void;
  onPointerLeave: () => void;
  children: ReactNode;
}) {
  useFloatingPosition({
    open: true,
    anchor: trigger,
    floating: boxRef,
    side,
    align: "center",
    offset: 6,
    padding: 8,
  });
  return createPortal(
    <div
      ref={boxRef}
      id={id}
      role="tooltip"
      className={cx("bc-tooltip", className)}
      data-side={side}
      style={{ visibility: "hidden" }}
      onPointerEnter={onPointerEnter}
      onPointerLeave={onPointerLeave}
    >
      {children}
    </div>,
    container ?? document.body,
  );
}

export interface TooltipProps extends UseTooltipOptions {
  /** The element that triggers the tooltip; it must accept a ref and DOM props. */
  children: ReactElement;
}

/**
 * Wraps one element and gives it a tooltip. A disabled button cannot be hovered, so wrap it in a
 * `<span>` (`WithTooltip` does that for you).
 */
export function Tooltip({ children, ...options }: TooltipProps) {
  const { triggerProps, ref, tooltip } = useTooltip(options);
  return (
    <>
      <Slot.Root ref={ref} {...triggerProps}>
        {children}
      </Slot.Root>
      {tooltip}
    </>
  );
}

export interface WithTooltipProps extends Omit<UseTooltipOptions, "content" | "disabled"> {
  /** The text (already translated). */
  label: ReactNode;
  /** Optional key hint shown after the label, for example `L` or `Ctrl+Z` (already formatted). */
  shortcut?: string;
  /** The child is a disabled control: it cannot be hovered, so a wrapper carries the tooltip. */
  disabled?: boolean;
  children: ReactElement;
}

/**
 * The helper for icon buttons: label plus an optional shortcut hint. When `disabled` is true the child is
 * wrapped in a span so the tooltip still explains the control.
 */
export function WithTooltip({ label, shortcut, disabled, children, ...options }: WithTooltipProps) {
  const content: ReactNode =
    shortcut === undefined || shortcut === "" ? (
      label
    ) : (
      <>
        <span>{label}</span>
        <kbd className="bc-tooltip-key">{shortcut}</kbd>
      </>
    );
  return (
    <Tooltip content={content} {...options}>
      {disabled === true ? <span className="bc-tooltip-anchor">{children}</span> : children}
    </Tooltip>
  );
}
