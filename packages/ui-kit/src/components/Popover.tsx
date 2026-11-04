import { Popover as PopoverPrimitive, Slot } from "radix-ui";
import { type ReactElement, type ReactNode, useState } from "react";
import { cx } from "../cx.ts";
import { usePortalContainer } from "../portal.tsx";
import { useBreakpoint } from "../useBreakpoint.tsx";
import { keepEscapeForOpenList, keepPressOnList } from "./openerFocus.ts";
import { Sheet } from "./Sheet.tsx";

export type PopoverPresentation = "auto" | "popover" | "sheet";

export interface PopoverProps {
  /** The control that opens the popover. It must accept a ref and DOM props (a button). */
  trigger: ReactElement;
  /** Accessible name of the popover and title of the sheet (already translated), for example "Drafting aids". */
  title: string;
  /** One sentence for assistive technology when shown as a sheet (already translated). Defaults to the title. */
  description?: string;
  /**
   * `auto` (the default) anchors a popover to the trigger, and rises as a bottom sheet on XS and short
   * viewports where an anchored panel would not fit; `popover` and `sheet` force one.
   */
  presentation?: PopoverPresentation;
  open?: boolean;
  defaultOpen?: boolean;
  onOpenChange?: (open: boolean) => void;
  side?: "top" | "right" | "bottom" | "left";
  align?: "start" | "center" | "end";
  /** Accessible name of the close button of the sheet (already translated). */
  closeLabel?: string;
  className?: string;
  children?: ReactNode;
}

/**
 * A small panel anchored to its trigger (toggle lists, quick settings). Esc and a tap outside close it
 * and focus returns to the trigger. On narrow viewports it becomes a bottom sheet with the same content,
 * so a row of nine drafting toggles stays reachable with a thumb.
 */
export function Popover({
  trigger,
  title,
  description,
  presentation = "auto",
  open,
  defaultOpen = false,
  onOpenChange,
  side = "top",
  align = "end",
  closeLabel,
  className,
  children,
}: PopoverProps) {
  const container = usePortalContainer();
  const bp = useBreakpoint();
  const [inner, setInner] = useState(defaultOpen);
  const isOpen = open ?? inner;
  const setOpen = (next: boolean) => {
    setInner(next);
    onOpenChange?.(next);
  };
  const asSheet = presentation === "sheet" || (presentation === "auto" && (bp.width === "xs" || bp.short));

  if (asSheet) {
    return (
      <>
        <Slot.Root aria-haspopup="dialog" aria-expanded={isOpen} onClick={() => setOpen(!isOpen)}>
          {trigger}
        </Slot.Root>
        <Sheet
          open={isOpen}
          onOpenChange={setOpen}
          presentation="bottom"
          title={title}
          description={description ?? title}
          {...(closeLabel === undefined ? {} : { closeLabel })}
        >
          {children}
        </Sheet>
      </>
    );
  }

  return (
    <PopoverPrimitive.Root open={isOpen} onOpenChange={setOpen}>
      <PopoverPrimitive.Trigger asChild>{trigger}</PopoverPrimitive.Trigger>
      <PopoverPrimitive.Portal container={container}>
        <PopoverPrimitive.Content
          aria-label={title}
          onEscapeKeyDown={keepEscapeForOpenList}
          onInteractOutside={keepPressOnList}
          side={side}
          align={align}
          sideOffset={6}
          collisionPadding={8}
          className={cx("bc-popover", className)}
        >
          {children}
        </PopoverPrimitive.Content>
      </PopoverPrimitive.Portal>
    </PopoverPrimitive.Root>
  );
}
