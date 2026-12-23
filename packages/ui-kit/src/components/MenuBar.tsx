import { Menubar } from "radix-ui";
import type { ComponentProps, ReactNode } from "react";
import { cx } from "../cx.ts";
import { Icon } from "../icons/Icon.tsx";
import { usePortalContainer } from "../portal.tsx";
import { Tooltip } from "./Tooltip.tsx";

export function MenuBar({ className, ...rest }: ComponentProps<typeof Menubar.Root>) {
  return <Menubar.Root className={cx("flex items-center gap-px", className)} {...rest} />;
}

const CONTENT_CLASSES = cx(
  "z-(--bc-z-menu) min-w-56 max-h-(--radix-menubar-content-available-height) overflow-y-auto",
  "rounded-bc border border-field-border bg-chrome-alt p-1 shadow-lg text-ui text-text",
);

export interface MenuBarMenuProps {
  /** Menu title shown in the bar (already translated). */
  label: string;
  children?: ReactNode;
}

export function MenuBarMenu({ label, children }: MenuBarMenuProps) {
  const container = usePortalContainer();
  return (
    <Menubar.Menu>
      <Menubar.Trigger
        className={cx(
          "h-(--bc-control-height) rounded-bc px-3 text-ui text-text cursor-default select-none",
          "hover:bg-control-hover data-[state=open]:bg-control-active",
        )}
      >
        {label}
      </Menubar.Trigger>
      <Menubar.Portal container={container}>
        <Menubar.Content align="start" sideOffset={2} collisionPadding={8} className={CONTENT_CLASSES}>
          {children}
        </Menubar.Content>
      </Menubar.Portal>
    </Menubar.Menu>
  );
}

const ITEM_CLASSES = cx(
  "group flex h-(--bc-control-height) items-center gap-2 rounded-sm px-2 outline-none cursor-default select-none",
  "data-[highlighted]:bg-accent data-[highlighted]:text-text-on-accent",
);

export interface MenuBarItemProps extends ComponentProps<typeof Menubar.Item> {
  /** A 16 px glyph shown before the label; `null` keeps the space free so labels line up. */
  icon?: ReactNode;
  /** The shortcut shown at the end (already formatted, for example `Ctrl+Z`). */
  shortcut?: string | undefined;
  /**
   * Why the item is disabled (already translated). A disabled item with a reason stays reachable by
   * pointer and keyboard so the reason can be read (tooltip); selecting it does nothing.
   */
  disabledReason?: string | null | undefined;
  /** An item that switches something: `menuitemcheckbox`, with a mark in the icon's place while it is on. */
  checked?: boolean | undefined;
}

export function MenuBarItem({
  className,
  icon,
  shortcut,
  disabledReason,
  disabled,
  checked,
  children,
  onSelect,
  ...rest
}: MenuBarItemProps) {
  const body = (
    <>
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
    </>
  );
  const keys = shortcut === undefined ? {} : { "aria-keyshortcuts": shortcut.replaceAll("Ctrl", "Control") };
  if (disabled === true && disabledReason !== undefined && disabledReason !== null && disabledReason !== "") {
    return (
      <Tooltip content={disabledReason} side="right">
        <Menubar.Item
          aria-disabled="true"
          data-disabled=""
          onSelect={(event) => event.preventDefault()}
          className={cx(ITEM_CLASSES, "text-text-faint data-[highlighted]:bg-control-hover", className)}
          {...keys}
          {...rest}
        >
          {body}
        </Menubar.Item>
      </Tooltip>
    );
  }
  if (checked !== undefined) {
    return (
      <Menubar.CheckboxItem
        checked={checked}
        disabled={disabled}
        {...(onSelect === undefined ? {} : { onSelect })}
        className={cx(
          ITEM_CLASSES,
          "data-[disabled]:text-text-faint data-[disabled]:pointer-events-none",
          className,
        )}
        {...keys}
        {...rest}
      >
        <span aria-hidden="true" className="inline-flex size-4 shrink-0 items-center justify-center">
          {checked ? <Icon name="check" size={16} /> : null}
        </span>
        <span className="min-w-0 flex-1 truncate">{children}</span>
        {shortcut === undefined ? null : (
          <span
            aria-hidden="true"
            className="ps-6 text-text-faint group-data-[highlighted]:text-text-on-accent"
          >
            {shortcut}
          </span>
        )}
      </Menubar.CheckboxItem>
    );
  }
  return (
    <Menubar.Item
      disabled={disabled}
      {...(onSelect === undefined ? {} : { onSelect })}
      className={cx(
        ITEM_CLASSES,
        "data-[disabled]:text-text-faint data-[disabled]:pointer-events-none",
        className,
      )}
      {...keys}
      {...rest}
    >
      {body}
    </Menubar.Item>
  );
}

export interface MenuBarSubProps {
  /** Submenu title (already translated). */
  label: string;
  icon?: ReactNode;
  children?: ReactNode;
}

/** A nested menu: opens with Right or Enter, closes with Left. */
export function MenuBarSub({ label, icon, children }: MenuBarSubProps) {
  const container = usePortalContainer();
  return (
    <Menubar.Sub>
      <Menubar.SubTrigger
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
      </Menubar.SubTrigger>
      <Menubar.Portal container={container}>
        <Menubar.SubContent alignOffset={-5} collisionPadding={8} className={CONTENT_CLASSES}>
          {children}
        </Menubar.SubContent>
      </Menubar.Portal>
    </Menubar.Sub>
  );
}

export function MenuBarSeparator() {
  return <Menubar.Separator className="my-1 h-px bg-panel-border" />;
}
