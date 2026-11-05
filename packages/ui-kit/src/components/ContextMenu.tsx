import { ContextMenu as ContextMenuPrimitive } from "radix-ui";
import type { ComponentProps, ReactNode } from "react";
import { cx } from "../cx.ts";
import { Icon } from "../icons/Icon.tsx";
import { usePortalContainer } from "../portal.tsx";
import { MenuLayer } from "./MenuLayer.tsx";

/**
 * A shortcut menu opened with the secondary button (or the menu key). `ContextMenu` holds the open
 * state, `ContextMenuTrigger` marks the area that opens it, `ContextMenuContent` is the list (rendered in
 * the workbench scope's overlay container).
 */
export function ContextMenu(props: ComponentProps<typeof ContextMenuPrimitive.Root>) {
  // Non-modal: the modal form locks the page's scroll with an inline <style> element (see MenuBackdrop).
  return <ContextMenuPrimitive.Root modal={false} {...props} />;
}
export const ContextMenuTrigger = ContextMenuPrimitive.Trigger;

const CONTENT_CLASSES = cx(
  "z-(--bc-z-menu) min-w-52 max-h-(--radix-context-menu-content-available-height) overflow-y-auto",
  "rounded-bc border border-field-border bg-chrome-alt p-1 shadow-lg text-ui text-text",
);

export function ContextMenuContent({
  className,
  ...rest
}: ComponentProps<typeof ContextMenuPrimitive.Content>) {
  const container = usePortalContainer();
  return (
    <ContextMenuPrimitive.Portal container={container}>
      <MenuLayer>
        <ContextMenuPrimitive.Content
          collisionPadding={8}
          // As a modal menu does: focus moving elsewhere (the workbench hands it back to the canvas or the
          // command line) does not close the menu; a press outside, Esc or an item does.
          onFocusOutside={(event) => event.preventDefault()}
          className={cx(CONTENT_CLASSES, className)}
          {...rest}
        />
      </MenuLayer>
    </ContextMenuPrimitive.Portal>
  );
}

const ITEM_CLASSES = cx(
  "group flex h-(--bc-control-height) items-center gap-2 rounded-sm px-2 outline-none cursor-default select-none",
  "data-[highlighted]:bg-accent data-[highlighted]:text-text-on-accent",
  "data-[disabled]:text-text-faint data-[disabled]:pointer-events-none",
);

export interface ContextMenuItemProps extends ComponentProps<typeof ContextMenuPrimitive.Item> {
  /** A 16 px glyph before the label; `null` keeps the space free so labels line up. */
  icon?: ReactNode;
  /** The shortcut shown at the end (already formatted). */
  shortcut?: string | undefined;
}

export function ContextMenuItem({ className, icon, shortcut, children, ...rest }: ContextMenuItemProps) {
  return (
    <ContextMenuPrimitive.Item className={cx(ITEM_CLASSES, className)} {...rest}>
      {icon === undefined ? null : (
        <span aria-hidden="true" className="inline-flex size-4 shrink-0 items-center justify-center">
          {icon}
        </span>
      )}
      <span className="min-w-0 flex-1 truncate">{children}</span>
      {shortcut === undefined ? null : (
        <span
          aria-hidden="true"
          className="ps-6 text-text-faint group-data-[highlighted]:text-text-on-accent"
        >
          {shortcut}
        </span>
      )}
    </ContextMenuPrimitive.Item>
  );
}

export interface ContextMenuSubProps {
  /** Submenu title (already translated). */
  label: string;
  icon?: ReactNode;
  children?: ReactNode;
}

/** A nested menu: opens with Right or Enter, closes with Left. */
export function ContextMenuSub({ label, icon, children }: ContextMenuSubProps) {
  const container = usePortalContainer();
  return (
    <ContextMenuPrimitive.Sub>
      <ContextMenuPrimitive.SubTrigger
        className={cx(
          ITEM_CLASSES,
          "data-[state=open]:bg-control-hover data-[highlighted]:data-[state=open]:bg-accent",
        )}
      >
        {icon === undefined ? null : (
          <span aria-hidden="true" className="inline-flex size-4 shrink-0 items-center justify-center">
            {icon}
          </span>
        )}
        <span className="min-w-0 flex-1 truncate">{label}</span>
        <Icon name="chevron-right" size={12} className="ms-6 shrink-0" />
      </ContextMenuPrimitive.SubTrigger>
      <ContextMenuPrimitive.Portal container={container}>
        <ContextMenuPrimitive.SubContent alignOffset={-5} collisionPadding={8} className={CONTENT_CLASSES}>
          {children}
        </ContextMenuPrimitive.SubContent>
      </ContextMenuPrimitive.Portal>
    </ContextMenuPrimitive.Sub>
  );
}

export function ContextMenuSeparator() {
  return <ContextMenuPrimitive.Separator className="my-1 h-px bg-panel-border" />;
}
