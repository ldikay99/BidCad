import { cx, Icon, type IconName, Tooltip } from "@bidcad/ui-kit";

export interface ToolButtonProps {
  icon: IconName;
  /** Accessible name and first line of the tooltip (already translated). */
  label: string;
  /** The command's id as typed at the command line (shown in the tooltip, never translated). */
  commandId?: string | undefined;
  shortcut?: string | undefined;
  enabled: boolean;
  /** Why the tool is disabled (shown in the tooltip). */
  reason?: string | null | undefined;
  /** A 24 px button with a 16 px icon (toolbars); the default is 32 px with a 20 px icon (tool sets). */
  compact?: boolean;
  onRun: () => void;
}

/**
 * An icon tool: runs its command when pressed. A disabled tool stays focusable (`aria-disabled`) so the
 * reason can be read; the tooltip carries the label, the command id and the shortcut.
 */
export function ToolButton({
  icon,
  label,
  commandId,
  shortcut,
  enabled,
  reason,
  compact = false,
  onRun,
}: ToolButtonProps) {
  return (
    <Tooltip
      content={
        <span className="flex flex-col gap-px">
          <span>{label}</span>
          {commandId === undefined ? null : (
            <span className="font-mono text-xs text-text-dim">{commandId.toUpperCase()}</span>
          )}
          {shortcut === undefined ? null : <span className="text-xs text-text-dim">{shortcut}</span>}
          {enabled || reason === null || reason === undefined ? null : (
            <span className="text-xs text-warn">{reason}</span>
          )}
        </span>
      }
    >
      <button
        type="button"
        aria-label={label}
        aria-disabled={enabled ? undefined : true}
        aria-keyshortcuts={shortcut === undefined ? undefined : shortcut.replaceAll("Ctrl", "Control")}
        data-command={commandId}
        className={cx(
          compact ? "size-6" : "size-8",
          "inline-flex items-center justify-center rounded-bc border border-transparent bg-transparent",
          "text-text cursor-default hover:bg-control-hover active:bg-control-active",
          "aria-disabled:opacity-50 aria-disabled:hover:bg-transparent",
        )}
        onClick={() => {
          if (enabled) onRun();
        }}
      >
        <Icon name={icon} size={compact ? 16 : 20} />
      </button>
    </Tooltip>
  );
}
