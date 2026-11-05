import { DropdownMenu } from "radix-ui";
import { cx } from "../cx.ts";
import { Icon, type IconName } from "../icons/Icon.tsx";
import { usePortalContainer } from "../portal.tsx";
import { IconButton } from "./IconButton.tsx";
import { MenuLayer } from "./MenuLayer.tsx";

export interface OverflowItem {
  /** Stable key. */
  id: string;
  /** Accessible name, tooltip and menu text (already translated). */
  label: string;
  /** Without an icon the item shows its label as text inline. */
  icon?: IconName;
  onSelect: () => void;
  disabled?: boolean;
  /** Present for a toggle: `aria-pressed` inline, a checkable menu item in the overflow. */
  checked?: boolean;
  /** Shortcut text shown in the overflow menu (already formatted). */
  shortcut?: string;
}

export interface OverflowMenuProps {
  items: readonly OverflowItem[];
  /**
   * How many items stay inline; the rest move into the "more" menu, in order. Everything is inline by
   * default. The shell derives it from the breakpoint (for example 6 at M, 2 at S).
   */
  maxInline?: number;
  /** Accessible name of the "more" button (already translated). */
  moreLabel?: string;
  /** Accessible name of the whole toolbar (already translated); when given the group is a `toolbar`. */
  label?: string;
  className?: string;
}

/**
 * A toolbar that collapses: the first `maxInline` items are buttons, the others live in a "more" menu
 * (keyboard operable, checkable items for toggles). Nothing is hidden by clipping, so no control is ever
 * cut off. The same pattern serves the quick access toolbar and the status-bar toggles.
 */
export function OverflowMenu({
  items,
  maxInline = Number.POSITIVE_INFINITY,
  moreLabel = "More",
  label,
  className,
}: OverflowMenuProps) {
  const container = usePortalContainer();
  const inlineCount = Math.max(0, Math.floor(Number.isNaN(maxInline) ? items.length : maxInline));
  const inline = items.slice(0, inlineCount);
  const overflow = items.slice(inlineCount);
  return (
    <div
      className={cx("bc-overflow", className)}
      {...(label === undefined ? {} : { role: "toolbar", "aria-label": label })}
    >
      {inline.map((item) =>
        item.icon === undefined ? (
          <button
            key={item.id}
            type="button"
            className="bc-overflow-button"
            disabled={item.disabled === true}
            {...(item.checked === undefined ? {} : { "aria-pressed": item.checked })}
            onClick={item.onSelect}
          >
            {item.label}
          </button>
        ) : (
          <IconButton
            key={item.id}
            icon={item.icon}
            label={item.label}
            disabled={item.disabled === true}
            {...(item.checked === undefined ? {} : { "aria-pressed": item.checked })}
            onClick={item.onSelect}
          />
        ),
      )}
      {overflow.length === 0 ? null : (
        <DropdownMenu.Root modal={false}>
          <DropdownMenu.Trigger className="bc-overflow-button" aria-label={moreLabel}>
            <Icon name="more" size={16} />
          </DropdownMenu.Trigger>
          <DropdownMenu.Portal container={container}>
            <MenuLayer>
              <DropdownMenu.Content
                align="end"
                sideOffset={4}
                collisionPadding={8}
                onFocusOutside={(event) => event.preventDefault()}
                className="bc-menu"
              >
                {overflow.map((item) => {
                  const body = (
                    <>
                      <span aria-hidden="true" className="bc-menu-item-mark">
                        {item.icon === undefined ? null : <Icon name={item.icon} size={16} />}
                      </span>
                      <span className="bc-menu-item-label">{item.label}</span>
                      {item.shortcut === undefined ? null : (
                        <span className="bc-menu-item-shortcut">{item.shortcut}</span>
                      )}
                    </>
                  );
                  if (item.checked === undefined) {
                    return (
                      <DropdownMenu.Item
                        key={item.id}
                        className="bc-menu-item"
                        disabled={item.disabled === true}
                        onSelect={item.onSelect}
                      >
                        {body}
                      </DropdownMenu.Item>
                    );
                  }
                  return (
                    <DropdownMenu.CheckboxItem
                      key={item.id}
                      className="bc-menu-item"
                      checked={item.checked}
                      disabled={item.disabled === true}
                      onCheckedChange={() => item.onSelect()}
                    >
                      <span aria-hidden="true" className="bc-menu-item-mark">
                        <DropdownMenu.ItemIndicator>
                          <Icon name="check" size={16} />
                        </DropdownMenu.ItemIndicator>
                      </span>
                      <span className="bc-menu-item-label">{item.label}</span>
                      {item.shortcut === undefined ? null : (
                        <span className="bc-menu-item-shortcut">{item.shortcut}</span>
                      )}
                    </DropdownMenu.CheckboxItem>
                  );
                })}
              </DropdownMenu.Content>
            </MenuLayer>
          </DropdownMenu.Portal>
        </DropdownMenu.Root>
      )}
    </div>
  );
}
