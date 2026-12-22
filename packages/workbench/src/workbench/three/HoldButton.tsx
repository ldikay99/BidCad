import { cx, Icon, type IconName } from "@bidcad/ui-kit";
import { useRef } from "react";
import { useEngineSession } from "../../engine/index.ts";
import { sendKey, type WalkKey } from "./walkKeys.ts";

export interface HoldButtonProps {
  icon: IconName;
  /** Accessible name (already translated). */
  label: string;
  /** The key it holds down: the engine moves the view as long as it is held. */
  hold: WalkKey;
  shift?: boolean;
  className?: string;
}

/**
 * A button that moves the 3D view while it is held (finger, mouse, or Space and Enter), as its key does.
 * It has the browser's plain title instead of a tooltip, which a long hold would open over the next arrow.
 */
export function HoldButton({ icon, label, hold, shift = false, className }: HoldButtonProps) {
  const session = useEngineSession();
  const held = useRef(false);
  const press = () => {
    if (held.current) return;
    held.current = true;
    sendKey(session, "down", hold, { shift, ctrl: false, alt: false, meta: false });
  };
  const release = () => {
    if (!held.current) return;
    held.current = false;
    sendKey(session, "up", hold);
  };
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      className={cx(
        "inline-flex cursor-default touch-none items-center justify-center rounded-bc border border-field-border bg-chrome-alt text-text select-none hover:bg-control-hover active:bg-control-active",
        className,
      )}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        press();
      }}
      onPointerUp={release}
      onPointerCancel={release}
      onContextMenu={(e) => e.preventDefault()}
      onKeyDown={(e) => {
        if ((e.key === " " || e.key === "Enter") && !e.repeat) {
          e.preventDefault();
          e.stopPropagation();
          press();
        }
      }}
      onKeyUp={(e) => {
        if (e.key === " " || e.key === "Enter") release();
      }}
      onBlur={release}
    >
      <Icon name={icon} size={20} />
    </button>
  );
}
