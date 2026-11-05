import { Dialog as DialogPrimitive } from "radix-ui";
import type { CSSProperties, ReactNode } from "react";
import { cx } from "../cx.ts";
import { Icon } from "../icons/Icon.tsx";
import { usePortalContainer } from "../portal.tsx";
import { ModalOverlay } from "./ModalOverlay.tsx";
import { useOpenerFocus } from "./openerFocus.ts";

export type DrawerSide = "left" | "right" | "bottom";
export type DrawerSize = "sm" | "md" | "lg";

const SIZE_VARS: Record<DrawerSize, string> = {
  sm: "var(--bc-drawer-width-sm)",
  md: "var(--bc-drawer-width)",
  lg: "var(--bc-drawer-width-lg)",
};

export interface DrawerProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** The edge the drawer is attached to. */
  side?: DrawerSide;
  /** Accessible name and the header title (already translated), for example "Layers" or "Menu". */
  title: string;
  /** One sentence for assistive technology (already translated); never shown. Modal mode only. */
  description?: string;
  /**
   * Docked (the dock breakpoint and wider): rendered in place as a landmark, part of the layout, with no
   * overlay, focus trap or Esc handling. Modal (the default): overlays the canvas, traps focus, closes on
   * Esc and on a tap outside, and returns focus to the control that opened it.
   */
  docked?: boolean;
  /**
   * Width of a left or right drawer, or height of a bottom drawer. A preset (`sm` 280, `md` 320, `lg` 400
   * px) or a CSS length. Left and right drawers never exceed the viewport minus 40 px (70 % when short).
   * A bottom drawer is as tall as its content up to the viewport minus 24 px unless a size is given.
   */
  size?: DrawerSize | string;
  /** Hides the header (title and close button): the title still names the drawer for assistive technology. */
  hideHeader?: boolean;
  /** Accessible name of the close button (already translated). */
  closeLabel?: string;
  /** Pinned below the scrolling body (modal and docked). */
  footer?: ReactNode;
  className?: string;
  children?: ReactNode;
}

function sizeStyle(size: DrawerProps["size"]): CSSProperties | undefined {
  if (size === undefined) return undefined;
  const value = Object.hasOwn(SIZE_VARS, size) ? SIZE_VARS[size as DrawerSize] : size;
  return { "--bc-drawer-size": value } as CSSProperties;
}

/**
 * A panel attached to an edge of the workbench. The same component is a modal overlay on narrow
 * viewports (tool sets, palettes, the menu) and a docked region on wide ones: the shell picks the mode
 * with `docked`, for example `docked={useAtLeast("l")}`. It honours the safe-area insets and
 * `prefers-reduced-motion` (base.css shortens every animation).
 *
 * Switching between modes remounts the children, so keep their state outside the drawer.
 */
export function Drawer({
  open,
  onOpenChange,
  side = "right",
  title,
  description,
  docked = false,
  size,
  hideHeader = false,
  closeLabel = "Close",
  footer,
  className,
  children,
}: DrawerProps) {
  const container = usePortalContainer();
  const focus = useOpenerFocus();
  const style = sizeStyle(size);

  if (docked) {
    if (!open) return null;
    return (
      <aside
        aria-label={title}
        data-mode="docked"
        data-side={side}
        className={cx("bc-drawer", className)}
        {...(style === undefined ? {} : { style })}
      >
        <div className="bc-panel-body">{children}</div>
        {footer === undefined ? null : footer}
      </aside>
    );
  }

  return (
    <DialogPrimitive.Root open={open} onOpenChange={onOpenChange}>
      <DialogPrimitive.Portal container={container}>
        <ModalOverlay open={open} className="bc-drawer-overlay" />
        <DialogPrimitive.Content
          data-mode="modal"
          onEscapeKeyDown={focus.onEscapeKeyDown}
          onInteractOutside={focus.onInteractOutside}
          onOpenAutoFocus={focus.onOpenAutoFocus}
          onCloseAutoFocus={focus.onCloseAutoFocus}
          data-side={side}
          className={cx("bc-drawer", className)}
          {...(style === undefined ? {} : { style })}
          {...(description === undefined ? { "aria-describedby": undefined } : {})}
        >
          {hideHeader ? (
            <DialogPrimitive.Title className="bc-visually-hidden">{title}</DialogPrimitive.Title>
          ) : (
            <div className="bc-panel-header">
              <DialogPrimitive.Title className="bc-panel-title">{title}</DialogPrimitive.Title>
              <DialogPrimitive.Close className="bc-panel-close" aria-label={closeLabel}>
                <Icon name="close" size={16} />
              </DialogPrimitive.Close>
            </div>
          )}
          {description === undefined ? null : (
            <DialogPrimitive.Description className="bc-visually-hidden">
              {description}
            </DialogPrimitive.Description>
          )}
          <div className="bc-panel-body">{children}</div>
          {footer === undefined ? null : footer}
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}
