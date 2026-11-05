import { Dialog as DialogPrimitive } from "radix-ui";
import type { ReactNode } from "react";
import { cx } from "../cx.ts";
import { Icon } from "../icons/Icon.tsx";
import { usePortalContainer } from "../portal.tsx";
import { ModalOverlay } from "./ModalOverlay.tsx";
import { useOpenerFocus } from "./openerFocus.ts";

export type SheetPresentation = "full" | "bottom";

export interface SheetProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** Accessible name and header title (already translated). */
  title: string;
  /** One sentence for assistive technology (already translated); not shown. */
  description: string;
  /**
   * `full` fills the viewport (dialogs on a phone, the Menu); `bottom` rises from the bottom edge up to the
   * viewport minus 24 px and leaves the canvas visible above it (Drafting aids).
   */
  presentation?: SheetPresentation;
  /** Replaces the default body classes (`px-5 py-4`), for bodies that need no padding. */
  bodyClassName?: string;
  /** Accessible name of the close button (already translated). */
  closeLabel?: string;
  /**
   * Shows the close button in the header (default). A sheet whose footer already has Cancel or Close can
   * hide it; Esc closes the sheet either way.
   */
  closeButton?: boolean;
  /** Pinned below the scrolling body, above the home indicator and the on-screen keyboard. Use `DialogFooter`. */
  footer?: ReactNode;
  children?: ReactNode;
}

/**
 * A dialog presented as a sheet: a header with the title and a close button, a body that scrolls, and a
 * footer that stays pinned. Esc and the close button close it, focus is trapped and returns to the
 * opener. It respects the safe-area insets and the on-screen keyboard (`--bc-keyboard-inset`).
 *
 * `Dialog` renders itself as a sheet on XS and short viewports, so most callers never use this directly.
 */
export function Sheet({
  open,
  onOpenChange,
  title,
  description,
  presentation = "full",
  bodyClassName,
  closeLabel = "Close",
  closeButton = true,
  footer,
  children,
}: SheetProps) {
  const container = usePortalContainer();
  const focus = useOpenerFocus();
  return (
    <DialogPrimitive.Root open={open} onOpenChange={onOpenChange}>
      <DialogPrimitive.Portal container={container}>
        <ModalOverlay open={open} className="bc-sheet-overlay" />
        <DialogPrimitive.Content
          data-presentation={presentation}
          className="bc-sheet"
          onEscapeKeyDown={focus.onEscapeKeyDown}
          onInteractOutside={focus.onInteractOutside}
          onOpenAutoFocus={focus.onOpenAutoFocus}
          onCloseAutoFocus={focus.onCloseAutoFocus}
        >
          <div className="bc-panel-header">
            <DialogPrimitive.Title className="bc-panel-title">{title}</DialogPrimitive.Title>
            {closeButton ? (
              <DialogPrimitive.Close className="bc-panel-close" aria-label={closeLabel}>
                <Icon name="close" size={16} />
              </DialogPrimitive.Close>
            ) : null}
          </div>
          <DialogPrimitive.Description className="bc-visually-hidden">
            {description}
          </DialogPrimitive.Description>
          <div className={cx("bc-panel-body", bodyClassName ?? "px-5 py-4")}>{children}</div>
          <div className="bc-sheet-footer">{footer === undefined ? null : footer}</div>
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}
