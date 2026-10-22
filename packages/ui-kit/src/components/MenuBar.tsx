import { Menubar } from "radix-ui";
import type { ComponentProps, ReactNode } from "react";
import { cx } from "../cx.ts";
import { usePortalContainer } from "../portal.tsx";

export function MenuBar({ className, ...rest }: ComponentProps<typeof Menubar.Root>) {
  return <Menubar.Root className={cx("flex items-center gap-px", className)} {...rest} />;
}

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
          "h-6 rounded-bc px-3 text-ui text-text cursor-default select-none",
          "hover:bg-control-hover data-[state=open]:bg-control-active",
        )}
      >
        {label}
      </Menubar.Trigger>
      <Menubar.Portal container={container}>
        <Menubar.Content
          align="start"
          sideOffset={2}
          className={cx(
            "z-(--bc-z-menu) min-w-48 rounded-bc border border-field-border bg-chrome-alt p-1 shadow-lg",
            "text-ui text-text",
          )}
        >
          {children}
        </Menubar.Content>
      </Menubar.Portal>
    </Menubar.Menu>
  );
}

export function MenuBarItem({ className, ...rest }: ComponentProps<typeof Menubar.Item>) {
  return (
    <Menubar.Item
      className={cx(
        "flex h-6 items-center rounded-sm px-3 outline-none cursor-default select-none",
        "data-[highlighted]:bg-accent data-[highlighted]:text-text-on-accent",
        "data-[disabled]:text-text-faint data-[disabled]:pointer-events-none",
        className,
      )}
      {...rest}
    />
  );
}

export function MenuBarSeparator() {
  return <Menubar.Separator className="my-1 h-px bg-panel-border" />;
}
