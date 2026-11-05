import { Dialog as DialogPrimitive } from "radix-ui";
import type { ReactNode } from "react";
import { cx } from "../cx.ts";
import { usePortalContainer } from "../portal.tsx";
import { useBreakpoint } from "../useBreakpoint.tsx";
import { ModalOverlay } from "./ModalOverlay.tsx";
import { useOpenerFocus } from "./openerFocus.ts";
import { Sheet } from "./Sheet.tsx";

export type DialogSize = "sm" | "md" | "lg" | "xl";

const SIZES: Record<DialogSize, string> = {
  sm: "w-[min(360px,calc(100vw-32px))]",
  md: "w-[min(520px,calc(100vw-32px))]",
  lg: "w-[min(720px,calc(100vw-32px))]",
  xl: "w-[min(940px,calc(100vw-32px))]",
};

/**
 * `auto` (the default) shows a centred dialog, and a full-screen sheet with a pinned footer on XS
 * (below 480 px wide) and short (below 480 px tall) viewports; `dialog` and `sheet` force one.
 */
export type DialogPresentation = "auto" | "dialog" | "sheet";

/** Fixed or capped heights of a dialog body make no sense in a full-screen sheet, whose body fills the space. */
function withoutHeights(classes: string | undefined): string | undefined {
  if (classes === undefined) return undefined;
  return classes
    .split(/\s+/)
    .filter((name) => name !== "" && !/^(?:h|min-h|max-h)-/.test(name))
    .join(" ");
}

export interface DialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** Dialog title (already translated). Always rendered: it names the dialog for assistive technology. */
  title: string;
  /** One-sentence description (already translated). */
  description: string;
  size?: DialogSize;
  presentation?: DialogPresentation;
  /** Replaces the default body classes (`max-h-[60vh] px-5 py-4`), for dialogs that need a fixed, taller area (give it padding too). */
  bodyClassName?: string;
  children?: ReactNode;
  /** Buttons row, usually OK / Cancel / Apply. Use `DialogFooter`. */
  footer?: ReactNode;
}

/**
 * A modal dialog sized like a desktop dialog. Esc closes it (same as Cancel), focus is trapped and
 * returns to the opener on close.
 */
export function Dialog({
  open,
  onOpenChange,
  title,
  description,
  size = "md",
  presentation = "auto",
  bodyClassName,
  children,
  footer,
}: DialogProps) {
  // Dialogs are opened from menus and commands, not only from a Trigger, so remember who had focus.
  const focus = useOpenerFocus();
  const container = usePortalContainer();
  const bp = useBreakpoint();
  const asSheet = presentation === "sheet" || (presentation === "auto" && (bp.width === "xs" || bp.short));
  if (asSheet) {
    const body = withoutHeights(bodyClassName);
    return (
      <Sheet
        open={open}
        onOpenChange={onOpenChange}
        title={title}
        description={description}
        // The footer's own buttons (OK, Cancel, Close) are the way out; Esc works too.
        closeButton={footer === undefined}
        {...(body === undefined ? {} : { bodyClassName: body })}
        {...(footer === undefined ? {} : { footer })}
      >
        {children}
      </Sheet>
    );
  }
  return (
    <DialogPrimitive.Root open={open} onOpenChange={onOpenChange}>
      <DialogPrimitive.Portal container={container}>
        <ModalOverlay
          open={open}
          className="pointer-events-auto fixed inset-0 z-(--bc-z-dialog) bg-overlay"
        />
        <DialogPrimitive.Content
          onEscapeKeyDown={focus.onEscapeKeyDown}
          onInteractOutside={focus.onInteractOutside}
          onOpenAutoFocus={focus.onOpenAutoFocus}
          onCloseAutoFocus={focus.onCloseAutoFocus}
          data-presentation="dialog"
          className={cx(
            "fixed top-1/2 left-1/2 z-(--bc-z-dialog) -translate-x-1/2 -translate-y-1/2",
            // Never taller than the viewport: the body scrolls, the title and the buttons stay in view.
            "flex max-h-[calc(100dvh-2rem)] flex-col",
            "rounded-lg border border-field-border bg-panel text-text shadow-2xl",
            SIZES[size],
          )}
        >
          <div className="shrink-0 border-b border-panel-border px-5 py-3">
            <DialogPrimitive.Title className="text-lg font-semibold">{title}</DialogPrimitive.Title>
            <DialogPrimitive.Description className="text-text-dim">{description}</DialogPrimitive.Description>
          </div>
          <div className={cx("min-h-0 overflow-auto", bodyClassName ?? "max-h-[60vh] px-5 py-4")}>
            {children}
          </div>
          {footer === undefined ? null : <div className="shrink-0">{footer}</div>}
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}

export function DialogFooter({ children }: { children: ReactNode }) {
  return <div className="flex justify-end gap-3 border-t border-panel-border px-5 py-3">{children}</div>;
}
