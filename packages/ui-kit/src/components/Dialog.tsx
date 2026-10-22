import { Dialog as DialogPrimitive } from "radix-ui";
import { type ReactNode, useRef } from "react";
import { cx } from "../cx.ts";
import { usePortalContainer } from "../portal.tsx";

export type DialogSize = "sm" | "md" | "lg" | "xl";

const SIZES: Record<DialogSize, string> = {
  sm: "w-[min(360px,calc(100vw-32px))]",
  md: "w-[min(520px,calc(100vw-32px))]",
  lg: "w-[min(720px,calc(100vw-32px))]",
  xl: "w-[min(940px,calc(100vw-32px))]",
};

export interface DialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** Dialog title (already translated). Always rendered: it names the dialog for assistive technology. */
  title: string;
  /** One-sentence description (already translated). */
  description: string;
  size?: DialogSize;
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
  bodyClassName,
  children,
  footer,
}: DialogProps) {
  // Dialogs are opened from menus and commands, not only from a Trigger, so remember who had focus.
  const opener = useRef<HTMLElement | null>(null);
  const container = usePortalContainer();
  return (
    <DialogPrimitive.Root open={open} onOpenChange={onOpenChange}>
      <DialogPrimitive.Portal container={container}>
        <DialogPrimitive.Overlay className="fixed inset-0 z-(--bc-z-dialog) bg-overlay" />
        <DialogPrimitive.Content
          onOpenAutoFocus={() => {
            opener.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
          }}
          onCloseAutoFocus={(event) => {
            const target = opener.current;
            opener.current = null;
            if (target?.isConnected) {
              event.preventDefault();
              target.focus();
            }
          }}
          className={cx(
            "fixed top-1/2 left-1/2 z-(--bc-z-dialog) -translate-x-1/2 -translate-y-1/2",
            "rounded-lg border border-field-border bg-panel text-text shadow-2xl",
            SIZES[size],
          )}
        >
          <div className="border-b border-panel-border px-5 py-3">
            <DialogPrimitive.Title className="text-lg font-semibold">{title}</DialogPrimitive.Title>
            <DialogPrimitive.Description className="text-text-dim">{description}</DialogPrimitive.Description>
          </div>
          <div className={cx("overflow-auto", bodyClassName ?? "max-h-[60vh] px-5 py-4")}>{children}</div>
          {footer === undefined ? null : footer}
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}

export function DialogFooter({ children }: { children: ReactNode }) {
  return <div className="flex justify-end gap-3 border-t border-panel-border px-5 py-3">{children}</div>;
}
